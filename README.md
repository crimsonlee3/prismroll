# PrismRoll — 0.1.5 development build

PrismRoll is a native C++20/JUCE piano-roll and Channel Rack targeting Logic Audio Units and VST3 hosts. FL Studio's familiar piano-roll and Rack interaction is the design target; this is **not a completed or 99%-parity FL recreation**. The independently drawn graphics do not contain Image-Line code or artwork. The full feature inventory and design contract remain in `docs/manual-feature-inventory.json` and `docs/Core-Requirements.md`.

## Mac installation

Use the compiled **PrismRoll-v0.1.5-macOS-Installer.pkg**. Quit Logic, double-click the package and follow Apple's Installer wizard. No Terminal commands are needed. The package installs both Audio Units system-wide in `/Library/Audio/Plug-Ins/Components`, requesting normal administrator approval and backing up existing system-wide PrismRoll components first.

The package is not Developer ID-signed or notarized. Its plugin binaries have ad-hoc signatures; downloaded development software may require normal macOS security approval or be blocked by device policy. The installer does not disable security, delete caches, or quit Logic automatically.

In Logic, use **AU Instruments → PrismRoll Project → PrismRoll** in an Instrument slot. For a Logic-native instrument, insert **PrismRoll MIDI FX** in the MIDI FX slot before that instrument. Use Plug-in Manager to rescan if the entries are not detected.

## First opening and controls

A new instance starts with a blank pattern and one Sampler channel. A quiet original sine preview is available for note/key audition. Open **Rack** to load a sample or instrument. The optional **Load slide demo** Rack-menu action loads three sample channels and is undoable; the demo no longer occupies every new instance by default. Existing saved sessions retain their own contents.

Click the right edge of a note to resize; the pointer changes there. Option/Alt temporarily bypasses snap and permits sub-grid lengths. The last resized length is reused for newly drawn notes. Channel names can be renamed from the context menu or by double-clicking, and Rack header labels align with their controls. The Snap menu and toolbar use musical labels. Horizontal plus/minus controls fit whole 1/2/4/8/16-bar spans; first opening shows four complete bars excluding the keyboard. Vertical plus/minus glyphs change pitch-row zoom; Cmd/Ctrl-wheel changes vertical zoom and adding Shift changes horizontal zoom. Hold left-click and sweep across the velocity lane to paint crossed notes; Shift retains selected-group stem adjustment. Existing-note previews use the stored note velocity. One gesture is one undo transaction.

In Local mode, type BPM and press Return; values from 20–400 are accepted. In Host mode, BPM is read-only and follows the host. Local Play does not control Logic's transport. The piano-roll root menu groups File/Edit/Tools/View/Helpers/Select/Options. Visible Undo, Redo and Quantize controls accompany the tools. Export contains MIDI export and internal-sampler stems, not instrument loading. Dialogs are contained within the plugin editor rather than separate desktop windows.

## MIDI keyboard recording

**REC arms PrismRoll's own overdub recording.** In Host mode arm it and start Logic transport; arming does not press Logic's Record button. In Local mode arming can start local transport. Incoming MIDI records into the selected Rack channel, with held notes retaining their onset channel. Notes appear after release/stop; capture includes sample-offset timing, velocity, MIDI channel/color and sustain-pedal releases. A recorded take is undoable as one transaction. COUNT selects Off/4/8 quarter beats. With the Rack AU, COUNT 4 → REC → Logic Play emits four internal audio-only clicks, holds the pattern, and begins capture at pattern beat zero. Turn off Logic's audible click if using the internal one. MIDI FX has no audio output and uses Logic's metronome with its visual pre-count. Logic's own playhead keeps advancing; this does not implement DAW-wide pre-roll. New take notes stay out of pattern replay until REC is turned off. MIDI input defaults to channel 1; Options can choose another channel or All.

Incoming MIDI may come from Logic regions as well as a hardware keyboard. Recording in Logic alone writes a Logic region, not this plugin's internal notes. Recording into PrismRoll requires its own REC arm. Use Logic Play/cycle and metronome with PrismRoll REC, leaving Logic Record off to avoid duplicate recording/playback. Recording and GUI focus still need testing with the actual keyboard and Logic setup.

## Samples, instruments and native slides

The Rack's Instrument menu lists registered AU instruments by name/vendor on macOS. Browse paths start in conventional AU or VST3 locations. Only trusted compatible instrument plugins should be loaded; discovery reads the AU registry but actual child instantiation is not isolated from the host process. A failing child can still hang/crash Logic. Loading occurs outside the audio callback. Show plugin window opens the native instrument editor inside PrismRoll rather than a detached desktop window; closing/reopening recreates its view without unloading the instrument.

Logic's private built-in instruments cannot be hosted inside the Rack. Use the MIDI FX target on their Logic track. The MIDI FX UI disables internal audio-instrument hosting; that belongs to the PrismRoll instrument AU.

A native slide note does not start/restart a voice. It moves held sample voices in the same Rack channel and color group toward its target over its length. Chords preserve intervals relative to their topmost voice. Note-off ends slide eligibility while one-shot audio can finish. Native slides are not ordinary MIDI and are not transmitted as equivalent slides to arbitrary third-party or Logic instruments.

Host playback conditions rounded musical-position readings against a continuous sample timeline where available and clears stale voices on real scheduling rebuilds. Mouse/key releases work independently of scheduled drum one-shot tails. Compatible live edits preserve sample position and latency history; velocity/pan edits ramp. Sample replacement and structural graph changes are not seamless crossfades. Seeking into a held note still chases from the source beginning rather than reconstructing all historical slide/sample state. Mod X/Y mappings are early native mappings, not exact FL filter behavior. Prototype native-sampler portamento glides a flagged played note from the prior same-color pitch; the Rack channel menu sets glide time. It preserves ordinary polyphony and does not yet provide mono/no-retrigger legato envelopes.

## Shortcuts and mixing

Shift-drag clones; Cmd/Ctrl+B duplicates; Cmd/Ctrl+U performs immediate Quick Chop; Cmd/Ctrl+L performs Quick Legato. Option/Alt+A/U/S/Q opens Arpeggiate/Chopper/Strum/Quantizer. P/B/C/D/E/T/Y/Z select Draw/Paint/Slice/Delete/Select/Mute/Playback/Zoom. S and O toggle slide and native-sampler portamento modes. The sixteen Rack steps represent one bar of sixteenths. Menu → Helpers → Configure shortcuts provides press-to-assign bindings; Reset keyboard mappings restores defaults after confirmation.

The instrument AU advertises the main stereo output and fifteen additional stereo pairs. Assign Rack outputs and create/enable the corresponding Logic Aux strips for separate mixing; the plugin does not create Logic tracks automatically. Inactive output buses fall back to main.

DRAG MIDI creates a temporary current-channel note file and uses an OS drag straight into Logic, without a save dialog; it omits tempo changes. Load the matching instrument on the destination track, then avoid double playback from Rack and imported region. File export writes named tracks and notes, not instrument presets. Native slide/expression loss is reported; render audio to preserve native sampler slides. Stem export currently renders internal-sampler rows only, aligned to pattern origin, at the local tempo with a tail. Hosted instruments and Logic-native instruments require Logic bounce. The MIDI FX target is a track-local editor/generator, not a finished central-Rack-to-many-receivers implementation.

## Test status and remaining work

See `docs/Logic-Test-Fixes-0.1.5.md` for current Logic test feedback and targeted regressions. Source tests cover engine/recording safety, edit continuity, velocity dragging, dialog containment, recording/document integration, state, MIDI, sampler stems and logical outputs. The added audio-routing suite checks sequenced source PCM, timing jitter, graph freshness, hosted chord note-ons, editor reopening, keyboard/pedal release and rename. Mac build/test and AU validation results must be checked for the particular installer build; Linux builds do not prove AU loading in Logic.

Full FL tool algorithms/presets, scale/chord features, advanced channel swing/looping, envelopes/choke/stretch/slicing, automation, score/script compatibility, central receivers, comprehensive hosted-plugin support, sample-accurate historical seek reconstruction and exact visual/interaction parity remain requirements—not claimed features. Real Logic playback, audio quality, host focus and bounce still require hands-on acceptance.

## Developer build

JUCE is pinned to 8.0.12, commit `29396c22c93392d6738e021b83196283d6e4d850`, with a bundled checksum-pinned source archive. On a Mac, `Build-Mac.command` provides a source-build path for developers; end users should use the PKG instead.

On Linux with CMake/Ninja and the required native GUI/audio development packages:

```bash
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel 3
ctest --test-dir build --output-on-failure
```

Engine/recording-only builds use `-DPRISM_BUILD_PLUGINS=OFF`. Native UI tests use xvfb on headless Linux. A Linux plugin cannot be installed into Logic on macOS.

JUCE licensing terms apply. Select an appropriate commercial/open-source distribution path before release. This project is not affiliated with Image-Line, Apple or Steinberg. Stochas and Helio informed earlier architecture research; no code from them was copied into this implementation.

## Version 0.1.5 local workflow

Drag supported audio files from Finder or a compatible Logic Files file drag onto an existing Rack row to replace its sample, or onto +ADD/empty Rack space to create a new sample row. The Rack uses a subtly warmer surface and a contrasted +ADD control. Transposition uses FL-style Shift+Up/Down for semitones and Ctrl/Cmd+Up/Down for octaves; the optional Logic-style profile uses Option+Up/Down and Shift+Option+Up/Down. Tool grid controls use musical straight/triplet divisions instead of raw decimal beat values. See docs/Logic-Test-Fixes-0.1.5.md for actual acceptance results and limitations.

## Loop and Rack controls in 0.1.5

`LOOP DAW` follows declared Logic cycle locators, so a two-bar host loop does not wait through a four-bar authored pattern. Use the roll-header Loop menu for whole-pattern or custom score ranges. Internal range selection does not move Logic's locators. The slim horizontal position slider and Shift-wheel pan the roll without changing notes.

Rack `1B / 2B / 4B / 8B` selects its step scope; the arrows page through one bar at a time. Selecting a longer scope extends the authored pattern if needed; choosing a shorter view does not delete existing notes. Right-click a row for Fill every 2 steps, which creates an eighth-note hat pattern across that scope, or Fill each step. Sample channels also have an undoable Cut itself toggle. Newly loaded filenames containing 808 default to self-cut; existing saved projects retain their prior setting. Other samples remain polyphonic.

Cmd/Ctrl-click Rack names to select multiple MIDI export rows. Click the top-right drag handle to choose current-channel MIDI, selected-row MIDI, or source-sample audio; then drag the handle itself into the host. MIDI goes onto the intended instrument track. Sample audio can create a Quick Sampler track through Logic's native sample-drop menu, followed by a MIDI drag onto that track. No Finder save is required. These portable drags do not automatically migrate a nested AU/preset; a Logic-specific complete-channel bridge is being evaluated separately and must be proven in Logic before it is called automatic.

## Tool previews and hosted-instrument fixes in 0.1.5

Option/Alt+U opens the Chopper with a live, non-cumulative note preview; Command/Control+U remains immediate Quick Chop. Chopper and quantize previews are visual only until Apply. Cancel restores the original view; Apply is one undoable edit and refuses to overwrite a pattern changed by recording while the dialog was open. Visible toolbar tools use distinct cursors, with note-edge resize cursors retained for pencil-style editing.

Right-click a Rack row and choose Delete channel to remove it and its sequences. Undo/Redo preserve neighboring row mappings and the original runtime instrument owner. Fresh instrument replacements no longer inherit a previous plugin’s state; matching project recall is a separate path, with output-bus negotiation and prepared block capacity checked before playback.

Automatic Logic instrument-plus-MIDI track creation is still not enabled: this build adds a typed, state-preserving transfer payload foundation, not a proven Logic receiver. Existing direct MIDI and source-sample dragging remain available.

## Quick Sampler receiver milestone 0.1.6

A separate sample-plus-MIDI package copies the loaded in-memory PCM into durable bundle storage and includes hashes, root/mode requirements and pattern duration. The Rack's **Send sample + MIDI to Logic helper...** entry opens the installed companion. Its first build validates packages and captures bounded, read-only Logic Accessibility fixtures; real automatic Quick Sampler track creation is still disabled pending target-build calibration. The companion is installed through the normal PKG in Applications. It has no watcher, network service or automatic permission grant. See `docs/Mac-Installation.md` for calibration steps.

## 0.1.7 editor and channel-pitch fixes

Right-click a Rack row and choose **Pitch settings...** for integer-semitone transpose (-24 to +24) and optional white-key Major/Natural-minor mapping. Example: target B Natural minor with transpose zero maps a C-based white-key shape into B minor. Ordinary transpose alone changes the key, not major into minor. Mapping Off is the compatibility default; mapped mode ignores black keys explicitly. This does not change sample rate or the instrument's tuning reference. Authored/captured notes remain raw; channel pitch is applied once on playback, and ordinary MIDI drag exports sounding pitches.

Paint now sweeps a snapped brush using the last note duration. Slice shows its line and splits intersected notes on release, without drawing into blank space. Mute is a one-toggle-per-gesture sweep; Audition changes preview notes as you cross them. Clicking a template note preserves even sub-snap duration for the next pencil/paint note. Rack 2/4-bar settings expose the full expanded cells; 8 bars fit when the window is wide enough, with navigation retained on narrower widths.

The pre-count aligns to host quarter-note phase on each start, including a fractional initial lead when armed mid-beat, and its audio click shares Rack latency alignment. COUNT 4/8 means beats, not bars. Real Logic focus and DAW metronome/hardware timing still require local testing. Automatic Quick Sampler or third-party track creation remains unfinished; the calibration helper is not that receiver.

## 0.1.10: grouped Rack and third-party AU handoff

The Rack separates four-step beats and 16-step bars rather than flattening a multi-bar pattern into one line. The default four-bar viewport remains editable as 64 cells; longer authored patterns retain paging. Load Sample / Load Instrument lead the channel menu.

For a hosted Audio Unit, **Send instrument + MIDI to Logic helper** captures its native ClassInfo as an identity-checked `.aupreset`, hashes durable assets, and writes sounding-pitch MIDI without changing the raw score or Logic tempo. The companion resolves the same installed numeric AU identity without instantiating it during validation. Its opt-in blank-project action creates a matching AU track and invokes the native Settings loader, then the user drags MIDI onto that track. A preset file alone is not an instrument-track assignment, and VST3 state is not converted to AU. External sound libraries must remain installed.

This path is experimental in the captured English Logic Pro 11.0.1 interface. `restoreAppliedNeedsUserAudioCheck` is dispatch evidence, not proof of audible preset restoration. Missing or ambiguous controls stop with stage diagnostics and preserve any new track for inspection. No existing track is overwritten or deleted and no project is saved. Sample-first/MIDI-second Quick Sampler dragging remains the fallback; one-drag combined setup is a later refinement. Rack gain/pan/output assignments are not copied by the basic AU receiver.
