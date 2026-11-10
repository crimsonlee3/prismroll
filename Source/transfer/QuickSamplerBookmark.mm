#include "QuickSamplerTrackLoop.h"
#import <Foundation/Foundation.h>

namespace prism::transfer {

// The bookmark chunk body Logic writes for a Quick Sampler sample: a binary plist with the file's NSURL bookmark,
// its file index and its URL (see QuickSamplerTrackLoop.swift on claude/logic-track-loop-0.1.16).
juce::MemoryBlock makeQuickSamplerBookmarkPlist(const juce::File& sampleFile)
{
    @autoreleasepool {
        NSURL* url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:sampleFile.getFullPathName().toRawUTF8()]];
        NSError* error = nil;
        NSData* bookmark = [url bookmarkDataWithOptions:0 includingResourceValuesForKeys:nil relativeToURL:nil error:&error];
        if (bookmark == nil) return {};
        NSDictionary* plist = @{ @"CFileRef_Bookmark": bookmark, @"CSFPS_FileIndex": @0, @"CFileRef_URL": url.absoluteString };
        NSData* data = [NSPropertyListSerialization dataWithPropertyList:plist format:NSPropertyListBinaryFormat_v1_0
                                                                 options:0 error:&error];
        if (data == nil) return {};
        return juce::MemoryBlock(data.bytes, data.length);
    }
}

} // namespace prism::transfer
