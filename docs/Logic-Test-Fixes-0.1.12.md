# Mac octave shortcut follow-up — 0.1.12

The user reports two distinct failures: Control/Command-arrow combinations can be intercepted by macOS or Logic; a custom Command-Up binding also performed one octave jump and then subsequent keys edited Logic. Shift-arrow semitone changes worked. This second observation means system shortcut interception alone is not a complete diagnosis.

Both AU targets already request keyboard focus explicitly. Before this fix, the editor consumed recognized shortcut key-downs, but its keyStateChanged returned false when no typing-keyboard piano notes were held, forwarding ordinary edit-shortcut releases. A similar key-up leak is documented for another JUCE host; that report is a reference for the pattern, not proof that all Logic focus issues have the same cause.

The follow-up adds Option-Shift-Up/Down as an octave alternative in the FL profile while preserving its original mappings. Missing aliases must migrate into existing saved profiles only if the key is unoccupied, without overwriting custom bindings. Direct octave down/up controls must invoke the same selected-note command and undo transaction. They are a fallback when a host or operating system intercepts keys.

Handled shortcut releases should be consumed only for shortcuts that PrismRoll actually handled. Focus restoration is limited to plugin-owned interaction; no global event taps, operating-system shortcut changes, or timers that steal focus from Logic or another app. Regressions must cover repeated octave edits, selected versus all-channel notes, exactly twelve semitones, undo/redo, existing custom bindings, typing-note releases and unrelated key pass-through. Real Logic focus retention remains a user acceptance test.

The 0.1.11 helper-opening fix and its real cold/warm Launch Services regression remain included. Higher pitches stay above lower pitches; the verified grid is not inverted.

The native focused-window regression waits for real peer visibility and activation before asserting piano-roll focus. It does not fake focus or skip assertions. Mixed typing-note and command releases drain both ledgers in one callback. The migration fixture uses unique, non-persistent properties to avoid leaking its synthetic custom map into other tests; existing toolbar hit tests follow the actual octave-button bounds.

## References

[1]: https://forum.juce.com/t/texteditor-loses-focus-on-return-key-in-studio-one/53363 "JUCE forum: an unhandled key-up can return focus to a host"
[2]: https://melatonin.dev/blog/juce-component-mouse-and-keyboard/ "JUCE component keyboard focus and listening guidance"
[3]: https://forum.juce.com/t/bug-m1-apple-silicon-keyboard-focus-lost-permanently-in-logic-when-plugin-is-resized/51292 "Historical Logic AU focus-loss reports across several plugins"
