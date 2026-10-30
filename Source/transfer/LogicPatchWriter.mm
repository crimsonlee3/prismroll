#include "LogicPatchWriter.h"
#include "LogicPatchTemplate.h"
#import <Foundation/Foundation.h>

namespace prism::transfer {

LogicPatchResult writeLogicInstrumentPatch(const juce::MemoryBlock& aupresetXml,
                                           const juce::String& pluginName,
                                           std::uint32_t type, std::uint32_t subtype,
                                           std::uint32_t manufacturer,
                                           const juce::String& patchName,
                                           const juce::File& directory) {
    LogicPatchResult result;
    const auto cst = buildLogicInstrumentRootCst(aupresetXml, pluginName, type, subtype, manufacturer, result.error);
    if (cst.isEmpty()) return result;

    @autoreleasepool {
        NSData* templateData = [NSData dataWithBytes:logic_patch_template::dataPlist length:sizeof(logic_patch_template::dataPlist)];
        NSError* err = nil;
        NSMutableDictionary* plist = [NSPropertyListSerialization propertyListWithData:templateData
                                        options:NSPropertyListMutableContainersAndLeaves format:nil error:&err];
        NSMutableArray* channels = [plist isKindOfClass:[NSDictionary class]] ? plist[@"channels"] : nil;
        if (channels.count != 1 || ! [channels[0] isKindOfClass:[NSMutableDictionary class]]) {
            result.error = "Patch data template is corrupt."; return result;
        }
        auto safeName = juce::File::createLegalFileName(patchName.trim());
        if (safeName.isEmpty()) safeName = "PrismRoll Instrument";
        NSMutableDictionary* channel = channels[0];
        channel[@"Channel_name"] = [NSString stringWithUTF8String:safeName.toRawUTF8()];
        channel[@"UUID"] = [[NSUUID UUID] UUIDString];
        NSData* dataPlist = [NSPropertyListSerialization dataWithPropertyList:plist
                                format:NSPropertyListBinaryFormat_v1_0 options:0 error:&err];
        if (dataPlist == nil) { result.error = "Could not encode the patch data."; return result; }

        if (! directory.createDirectory()) { result.error = "Cannot create the patch folder."; return result; }
        auto bundle = directory.getChildFile(safeName + ".patch");
        if (bundle.exists()) bundle = directory.getNonexistentChildFile(safeName, ".patch", true);
        if (! bundle.createDirectory()) { result.error = "Cannot create the patch bundle."; return result; }
        if (! bundle.getChildFile("#Root.cst").replaceWithData(cst.getData(), cst.getSize())
            || ! bundle.getChildFile("data.plist").replaceWithData(dataPlist.bytes, static_cast<size_t>(dataPlist.length))) {
            bundle.deleteRecursively();
            result.error = "Cannot write the patch files."; return result;
        }
        result.ok = true;
        result.patchBundle = bundle;
    }
    return result;
}

} // namespace prism::transfer
