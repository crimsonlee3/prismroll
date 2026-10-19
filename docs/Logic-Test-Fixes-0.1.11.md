# Logic test fixes — 0.1.11

## Reported helper opening error

The user's installed 0.1.10 showed macOS's generic “PrismRoll Logic Transfer cannot open the specified document or URL” alert. The native plugin uses NSWorkspace openURLs to hand a JSON manifest to the app. The app currently constructs its window only in applicationDidFinishLaunching, but its open-file handler immediately touches uninitialized controls; it also reports payload-validation failures back to macOS as an unhandled document, hiding the useful rejection reason. Info.plist has no document-type registration.

Apple documents that a cold-launch open-file callback occurs before applicationDidFinishLaunching. The correction must accept and queue document requests until UI initialization completes, report payload errors inside the helper, register JSON as an alternate-role viewer without taking over normal JSON associations, and handle already-running app requests and reopening a closed window. Neither opening nor testing this document path may automatically mutate Logic.

Validation must include the actual Launch Services cold and warm open paths, not only the existing headless payload tests. A received document is not proof that Logic instrument creation succeeds.

## Piano-roll ordering

The user requires higher pitches at the top and lower pitches at the bottom. Check the actual pitch-to-Y, Y-to-pitch, note placement, piano-key MIDI output, zoom and scroll relationships. Do not reverse an already-correct display merely on assumption; isolate any emitted-pitch or gesture mismatch and add a native regression.

## Source

[1]: https://developer.apple.com/documentation/appkit/nsapplicationdelegate/applicationdidfinishlaunching%28_%3A%29 "Apple: applicationDidFinishLaunching and document-opening order"
