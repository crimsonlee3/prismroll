# Codex task brief — continue PrismRoll, do not restart it

## What the user is building

Traven uses Logic Pro on a Mac with a physical MIDI keyboard. The product is an independently implemented native plug-in bringing the FL Studio piano roll, Channel Rack and step sequencer into Logic and other DAWs. Its appearance and interaction should be as close to FL as practical—user target roughly 99% familiar—not a redesign. Logic remains responsible for its normal arrangement, mixing and bouncing.

One rack must support several samples and third-party instruments. Logic's proprietary built-in instruments stay on Logic tracks and receive MIDI through an appropriate bridge/MIDI FX path; they are not presumed externally hostable AUs. The existing JUCE Rack hosts installed third-party AU/VST3 instruments. Logic itself uses AU, not VST3.

The attached manual-derived inventory and core requirements define the long-term parity goal. Not every item is finished. Keep visible gaps tracked rather than deleting requirements. FL proprietary binaries, source, logos and extracted assets are not part of this independently written code.

## Main task to complete now

The user wants to move a channel from PrismRoll into Logic **with its correct sound AND editable notes**, without saving files, opening Finder, choosing a default Studio Grand and reconstructing the instrument by hand. An ordinary SMF drop currently imports notes and may cause Logic to choose Studio Grand. That is the problem to solve, not an acceptable final result.

First repair the blocking tool behavior in `Codex-Blocking-Tool-Bugs.md`; these reports arrived while this handoff was being prepared. Then work in this order, with the full roadmap retained:

1. **Sample -> new Quick Sampler track + MIDI.** Copy the loaded sample, create a new software-instrument track, load it into Quick Sampler, map root/playback/gain/pan settings that have been proved on the target Logic build, and place the authored MIDI at the intended playhead location with the correct pattern length and velocities. No browser/folder detour for the user.
2. **Hosted third-party AU -> new track with the same AU, exact current preset and MIDI.** Resolve exact component identity, validate real native AU state, instantiate the same installed plug-in on a new Logic track, restore the chosen sound, then insert the matching MIDI. Test known Skykeys and Scorch paths with their actual installed formats; names alone are not identity proof.
3. **VST3 source handling.** Do not relabel a VST3 state as an AU preset. When direct same-AU transfer is impossible, either give a precise unsupported-state message or create a new PrismRoll-backed destination preserving that SAME VST3/preset and accepting Logic's MIDI without also replaying an embedded sequence. A source VST3 being installed does not imply an AU variant or shared cross-format preset schema.
4. **Multiple selected channels -> separate tracks.** Recognize each row's sample/AU/VST3 destination, carry only its authored sequence and sound state, create and verify separate token-tagged tracks, keep alignment, avoid empty/misassigned tracks and preserve mixer-ready routing. Existing selected-row notes-only MIDI drag must remain available.
5. **Fast native drag UX where proved.** Keep one clear transfer handle and accurate modes. Prefer a real drag that the helper can recognize if the host route is verified. A clearly disclosed one-click Send-to-Logic helper is an acceptable implementation bridge while native drop behavior is being tested; do not mislabel it as a working one-drop native contract.
6. **Host safety and bounce.** Source/destination double playback must be prevented by explicit user choice or a verified handoff state, not hidden deletion. Verify playback when selecting other Logic tracks, normal instrument-track mixer assignment, reopen/preset recall, offline and real-time bounce, save/reopen and sample durability.

Full implementation and failure gates are in `Codex-Transfer-Implementation-Plan.md` and `Logic-Instrument-and-Notes-Transfer-Architecture.md`. The older architecture's implementation order is superseded by the user's sample-first priority above; its identity/safety/state rules still apply.

## Existing work to build on

- Native C++20/JUCE project with AU instrument, AU MIDI FX on macOS, VST3/standalone Rack and a host-neutral shared pattern/sample/recording engine.
- FL-familiar notes, ghost notes, selection, velocity lane, slide/portamento controls, tool icons/cursors, contained tool dialogs, local undo/redo, configurable shortcut profiles, transposition and live Chopper/quantize preview.
- Rack samples and hosted instruments, installed AU catalog, embedded child-editor windows, multi-output audio, project state, MIDI/stem exports and sample/selected-row MIDI drag.
- Bounded keyboard recording, channel-filtered input, four-beat internal count-in, loop modes and range controls, first-downbeat/loop timing regressions, long Rack pages and hi-hat two-step fills, Cut itself for samples, runtime-aware delete/undo.
- Generic channel-transfer exporter/recognizer under `Source/transfer/ChannelTransfer.*` with source distinction and state validation.
- New sample-specific immutable-PCM/MIDI writer under `QuickSamplerTransfer.*`, processor/menu entry and a separate Swift/AppKit companion under `MacHelper`. The companion validates, performs read-only inspection and has a transaction protocol with fake-adapter tests. Its production adapter currently returns **requires calibration** BEFORE mutation.

These are code capabilities and automated regression coverage, not proof that every third-party preset or every Logic UI path is correct. The current status file and validation evidence label that distinction.

## User interaction requirements and reported regressions

Preserve and test all of these while completing transfer:

- Clicking an existing note must set the insertion length for subsequent drawn notes, including below-snap durations; the user uses notes as length templates.
- Click a note or piano key: audition the selected row's actual instrument/sample at the note's real velocity. No harsh fallback sine instead of a loaded clap, no repeated keyboard note, no double live monitoring or stuck release/pedal.
- Chords must play polyphonically. Sample-sequencer playback must match click audition; no rounded PPQ retrigger noise. Cut itself is a sample-row option for short self-choking 808s, not a global mono switch on all instruments.
- Right-click-hold sweep erases notes, left-drag through velocity stems paints velocities, edge dragging clearly resizes short notes, rectangle selection works in any drag direction, selection stretching scales a phrase (two bars to four or one).
- FL-oriented defaults, editable mappings and a Logic profile: select/copy/cut/paste/delete/duplicate/undo/redo, Shift-arrow semitone moves, Ctrl/Cmd-arrow octave moves, modifier-safe note cloning and snap bypass. Do not let an edit hotkey become a typing-keyboard note or unintentionally edit Logic's arrangement.
- **Alt/Option+U = configurable Chopper with visual live preview; Ctrl/Cmd+U = Quick Chop.** Preview the original selection non-destructively, Apply is one undoable transaction, Cancel preserves it. Keep menus AND a visible centered tool-icon strip with distinct cursors.
- FL-like piano-roll menu structure: File, Edit, Tools, Select, View, Helpers and relevant options. Musical snap labels, clear quantize divisions/strength, numeric BPM entry, horizontal/vertical zoom and a horizontal scrollbar.
- Highlight/selection must never suppress playback. Exact-zero first chords must replay on every DAW cycle without a gap/pop or an extra pause. Count one-two-three-four, then capture on the downbeat, including normal early-key pickup. Recording must not replay a just-recorded note as feedback or capture a metronome as unexplained colored notes.
- Rack tint slightly distinct from piano roll; Add discoverable; knobs aligned under labels; step grids must visibly extend across two/four bars (smaller cells where appropriate), with eight-bar fit/scroll policy; one-bar paging alone does not meet the latest request. Row rename and delete belong in the context menu. Tool dialogs and nested instrument windows must stay in the Logic/PrismRoll window hierarchy, reopen correctly and never hide elsewhere behind the app.
- Native FL slide notes do not trigger new samples: they slide eligible voices. Native sampler portamento and legato work and persist. Arbitrary hosted instruments need proven pitch-bend/MPE/native mappings; normal MIDI export cannot silently preserve FL-native slide semantics.
- Logic Note Repeater upstream input should remain recordable without duplication. The plugin cannot force Logic to process an inactive/empty track; account for host suspension in the tested user workflow instead of inventing a plug-in keepalive API.

## Visual and audio boundaries

The user's explicit FL visual direction overrides any unrelated style memory. They explicitly said **nothing about Acoustica/Acustica**. Keep the existing independently drawn FL-familiar layout. Reference publicly available comparable sequencer/host code when useful; do not replace the architecture on aesthetic grounds.

Preserve sample PCM and intentional gain/velocity mappings. The user prefers professional headroom (roughly -18 dBFS where configuring processing), but that is NOT authorization to normalize samples or alter copied sound state. Do not introduce compressors, limiters or other processing as a workaround for MIDI routing/timing bugs.

## Delivery expected

Implement and test, do not return only a proposal. Keep a feature branch and clear milestone status. Build a universal Mac development PKG (double-click installation; user does not run shell commands), retain AU validator/native-test logs and list the exact real-Logic scenarios observed. Keep all user source, presets and samples private. Request only the smallest real-Mac permission/fixture needed; do not repeat the full project discovery or ask the user to explain this brief again.

## Native-expression transfer nuance

The instrument-only PrismRoll fallback with its native sequencer disabled is appropriate for portable MIDI driving the same VST3/AU or sampler with supported settings. It does NOT recreate private FL-native slide/portamento control notes merely because the sidecar contains their flags. For non-portable notes, implement and prove a bounded pitch-bend/MPE conversion where compatible, or offer a separately labeled sound-preserving native-pattern fallback (edit those attributes in PrismRoll; avoid also sounding the duplicated Logic MIDI). Do not claim exact private-note editing in Logic without an actual representation and test. This distinction applies to multi-row exports and offline bounce too.

## Quick Sampler Optimized request

The original attached feedback specifically asks for Quick Sampler **Optimized** when transferring a drum sample. Current sample-schema v1 accepts only Original import to preserve tuning, loudness and duration; that is a first-stage constraint, not permission to omit the requested option. Add a proved Original/Optimized choice in a versioned contract/UI. Document and test how Optimized changes tuning/gain/length and therefore root mapping, note pitch and audible comparison. Do not advertise Optimized as sound-identical without testing, or silently change the user's authored notes. The original verbatim attachment is included as `User-Feedback-Original.txt`.

## New per-channel pitch feature

Implement a Logic-inspector-like **per-Rack-channel transpose** control for keyboard input, audition and sequence playback without rewriting authored notes. Keep it separate from selected-note octave/semitone editing, tuning frequency, audio sample rate and sample root. The user's white-key-to-B-minor example also needs optional degree-based scale mapping: chromatic C-major-to-B transposition alone produces B major. Follow `Codex-Channel-Transpose-and-Scale-Mapping.md` for signal-flow, held-key/pedal safety, serialization and transfer/export tests. This is newly requested, not present in the current installed plug-in.
