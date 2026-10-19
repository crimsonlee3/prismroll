# Receiver implementation priority

The user explicitly confirmed that the main workflow milestone is one initiated transfer that creates the matching sound AND editable MIDI in Logic, without manually selecting an instrument, finding its preset, and importing notes in separate steps. Work continues here alongside Codex; this is not a documentation-only handoff.

First deliver Quick Sampler + copied sample + MIDI; then exact matching installed third-party AU + current native preset + MIDI. Logic stock instruments remain MIDI-only/manual destinations. VST3 remains a same-format PrismRoll-hosted fallback rather than an invented AU state conversion. Multi-row transfer must create separate token-proven new tracks and avoid double playback. Logic acceptance and a week of user workflow testing come before expanding to Studio One, which is the next requested host; other hosts are later.

## Concrete work split

`manus/fixes-0.1.7` is the tested editor/pitch/count-in fix line (24 Linux native suites passed); its complete universal Mac build is running separately. `manus/receiver-0.1.8` implements the native sound-state capture and actual profile-backed Accessibility action backend. Do not make the next incomplete receiver silently active in the current fix installer.

The real Logic AX fixture is still missing. The code can implement supported action/set/read-back calls and its token/new-track transaction today, but no static selectors or approved host profile may be invented. The installed helper's read-only inspection can supply that fixture on the user's actual Logic/macOS build. Default receiver admission stays closed until a proven profile exists; no hidden global keys, blind clicks, project overwrite, save, deletion, or fallback to an existing selected track is allowed.

## Native AU preset evidence

Apple TN2157 requires negative-numbered `PresentPreset` for saving a custom user preset, then reading the actual `ClassInfo` property list. Restoring uses `AudioUnitSetProperty` for ClassInfo and parameter-listener notification. Native state capture must preserve the actual source sound; do not restore a positive factory preset as a metadata cleanup if that could reset parameters. [1]

The pinned JUCE 8.0.12 AU wrapper exposes its actual AudioUnit via `getPlatformSpecificData()` and serializes native ClassInfo in `getCurrentProgramStateInformation()`. Reuse that concrete host implementation and verify the live component's numeric type/subtype/manufacturer before producing a matching AU artifact. No VST3 blob may be renamed to `.aupreset`.

Apple's Accessibility API sets supported attributes via `AXUIElementSetAttributeValue`, with explicit errors for unsupported attributes, invalid elements and failed messaging. Receiver code must check settable/action support, uniqueness, exact target identity and read-back on every operation. [2]

## References

[1]: https://developer.apple.com/library/archive/technotes/tn2157/_index.html "Apple technical note on correctly saving and restoring Audio Unit presets"
[2]: https://developer.apple.com/documentation/applicationservices/1460434-axuielementsetattributevalue "Apple Accessibility attribute mutation API"
