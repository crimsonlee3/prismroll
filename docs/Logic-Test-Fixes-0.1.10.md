# PrismRoll 0.1.10 — grouped Rack steps and third-party Audio Unit transfer

This follow-up leaves the overall FL-familiar GUI unchanged. A default four-bar Rack must show four sets of sixteen switches, with visible space between bars and smaller subdivisions between four-step beats. Switches shrink to fit; eight-bar patterns retain paging when all eight cannot be legibly displayed.

The channel menu puts Load Sample and Load Instrument first, followed by Rename, Duplicate, Delete, and Pitch Settings. Existing callbacks and undo behavior remain intact.

The user tested the guided sample-first, MIDI-second Quick Sampler path in 0.1.9 and accepts it as the fallback. Preserve it. Add the equivalent third-party path using the exact installed Audio Unit and captured native preset, with MIDI carried separately. A MIDI file alone does not assign a Logic instrument. No VST3-to-AU state conversion is claimed.

Apple documents loading a plug-in setting through the host plug-in window's Settings pop-up → Load Setting. Use that route for captured native AU ClassInfo presets; do not present an unverified preset-file drag onto the arrangement as automatic track creation. [1] Existing same-AU .aupreset use is corroborated by Logic users. [2]

Both the guided route and the opt-in automatic action must validate matching numeric AU component identity, asset hashes, bounded local paths, and sounding-pitch MIDI before acting. Native slides and private note modulation cannot silently become ordinary MIDI. Sound-library dependencies remain installed on the user's Mac; they are not exported as third-party binaries. Any automatic test is restricted to a new Untitled English Logic test project, reports partial stages, and never saves or deletes existing tracks.

Status: implementation in progress. Native compilation and real Logic acceptance will be reported separately. Do not label payload generation or a visible settings-name change as proof of correct restored sound.

## References

[1]: https://support.apple.com/guide/logicpro/work-with-plug-in-settings-lgcp4dcb0092/mac "Apple — Work with plug-in settings in Logic Pro for Mac"
[2]: https://www.logicprohelp.com/forums/topic/144603-is-there-a-fastdirect-way-to-convert-au-presets-to-the-instrument-patch-format/ "Logic Pro Help — Loading third-party Audio Unit presets"

## Latest user priorities

Keep the two-step sample transfer that the user has now tested as the fallback. Focus this version on third-party AU identity and chosen-preset transfer. One user drag that performs both setup and MIDI placement remains the intended later refinement, not a claim about this build.

The Slice preview must remain movable before mouse release. Shift constrains it to a vertical cut on the current snap grid, allowing precise repeatable chops; Alt remains the free-snap override. Preserve the existing diagonal drag-to-cut gesture and one-step Undo.

## Slice gesture follow-up

The Slice tool keeps a live, movable cut preview until mouse-up and commits no processor edit before release. Normal drags retain their diagonal cut line. Holding **Shift** during a held drag replaces it with a vertical guide at the **current** pointer X, snapped only to the selected `snapBeats` grid; releasing and re-holding Shift toggles this live. A Shift-click remains a full-height vertical cut. **Alt** remains free placement even with Shift, and when Snap is off the Shift guide remains vertical at the pointer with no invented fallback grid. The Slice tooltip is: `Shift vertical/grid-lock; Alt free`.

This follows the FL Studio Piano Roll documentation: Slice uses a dragged cut line, Shift slices without dragging, and Shift+Alt performs that shortcut with snap set to none. [FL Studio Piano Roll manual](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll.htm)

## Real captured host shapes

The supplied Logic capture uses the track name (for example `Inst 1`) as the plug-in window title. The AU receiver accepts only its newly minted token-track title after the exact installed-AU menu path is traversed, rather than demanding an instrument-name title that Logic does not supply. The same capture exposes the host Settings control as an unlabeled direct-child AXPopUpButton with text value `Default Preset`; the receiver scopes its fallback to that host level and refuses ambiguous candidates or View/percentage controls. Native Settings Load commands and the Open panel still require independent readback.

## Modal ownership correction

An old canceled dialog's queued callback could cancel a newly opened dialog. Modal callbacks now carry the exact dialog SafePointer and act only when it is still the current owned dialog. The pitch regression cancels/reopens, commits a typed value with Return, verifies the dialog stays open, then checks Apply/Undo. The older Rack fixture now includes measured beat/bar gaps and explicitly widens the editor before demanding 128 visible cells; the new grouping suite checks the default four-bar viewport and boundary hit tests.
