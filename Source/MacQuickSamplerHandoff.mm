#include "PluginProcessor.h"
#import <AppKit/AppKit.h>

namespace prism {
void launchQuickSamplerTransferHelper(const juce::File& manifest, std::function<void(juce::String)> completed) {
    // This only launches the companion with a local document. Logic automation is
    // separately permissioned and started only by an explicit helper UI action.
    @autoreleasepool {
        const juce::File app("/Applications/PrismRoll Logic Transfer.app");
        if (!app.isDirectory() || !manifest.existsAsFile()) {
            completed("Install the PrismRoll Logic Transfer companion with the matching PKG before sending a sample or Audio Unit.");
            return;
        }
        NSString* appPath = [NSString stringWithUTF8String:app.getFullPathName().toRawUTF8()];
        NSString* manifestPath = [NSString stringWithUTF8String:manifest.getFullPathName().toRawUTF8()];
        NSURL* appURL = [NSURL fileURLWithPath:appPath isDirectory:YES];
        NSURL* manifestURL = [NSURL fileURLWithPath:manifestPath];
        NSWorkspaceOpenConfiguration* configuration = [NSWorkspaceOpenConfiguration configuration];
        configuration.activates = YES;
        configuration.createsNewApplicationInstance = NO;
        const auto callback = std::make_shared<std::function<void(juce::String)>>(std::move(completed));
        [[NSWorkspace sharedWorkspace] openURLs:@[manifestURL]
                            withApplicationAtURL:appURL
                                  configuration:configuration
                              completionHandler:^(NSRunningApplication*, NSError* error) {
            const juce::String message = error == nil ? juce::String{} :
                "Could not open the Logic Transfer companion: " + juce::String::fromUTF8([[error localizedDescription] UTF8String])
                + " (" + juce::String::fromUTF8([[error domain] UTF8String]) + " " + juce::String(static_cast<int>([error code]))
                + "). Quit the companion and install the matching hotfix PKG, then resend.";
            juce::MessageManager::callAsync([callback, message] { (*callback)(message); });
        }];
    }
}
} // namespace prism
