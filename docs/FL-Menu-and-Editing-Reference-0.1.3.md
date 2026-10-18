# FL piano-roll menus and editing reference for PrismRoll 0.1.3

Image-Line's piano-roll menu groups File, Edit, Tools, View, Helpers and Select actions, with local snap and channel controls alongside them. File includes score load/save and MIDI import/export. Edit includes cut, copy, paste, duplicate and delete. Tools includes quick and dialog quantize, quick chop/chopper, arpeggiate, strum and legato, alongside additional tools not yet implemented in PrismRoll. The Tools icon and main-menu Tools submenu share the same actions. [1]

FL Draw and Paint allow right-click deletion and right-click dragging across multiple notes. Ctrl-click or Ctrl-drag selects notes; Ctrl+Shift extends/removes selection. Shift-drag copies a selection, while Alt temporarily bypasses snap. The visible slide toggle changes newly drawn notes into slide notes; clicking it again turns slide mode off. A slide needs an overlapping ordinary note and does not generate a separate sound on its own. Native FL slides are not ordinary third-party-instrument MIDI notes. [2]

FL's shortcut reference explicitly maps Windows Ctrl to macOS Command. Single-key tools require Typing keyboard to piano to be off. PrismRoll should therefore have an explicit typing-keyboard mode, off by default, rather than playing lower preview notes unconditionally when editing. The user also wants Control aliases on their Mac. Recognized local edit shortcuts must be consumed synchronously in the focused plugin; text fields must retain their ordinary text editing. Absolute guarantees against host-owned global shortcuts require testing in the real host. [3]

The user supplied a Logic screenshot with one PrismRoll Rack row labelled UADx Ravel Grand Piano, green chord notes and additional purple low notes/velocity markers. The current source assigns note colors from recorded MIDI channels. This establishes that the purple notes are editable data in that one channel, not ghosts from another Rack row. It does not establish the originating MIDI device or prove a metronome source. MIDI input-channel selection and explicit recorded-channel display should expose the cause rather than merely recoloring the notes.

Enabled menu entries must perform real implemented actions. Unsupported FL tools and proprietary .fsc interoperability must not be presented as functional. Native PrismRoll scores and standard MIDI interchange should be named honestly; saving a score must not unexpectedly reload the hosted instrument.

## References

[1]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll_menu.htm "Image-Line: Piano roll Menu"
[2]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll.htm "Image-Line: Piano roll controls, mouse gestures and slide notes"
[3]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/basics_shortcuts.htm "Image-Line: Keyboard and Mouse Shortcuts"
