# Third-party AU transfer — 0.1.10

## Implemented path

The Rack action captures the live instance's native AU ClassInfo, validates numeric type/subtype/manufacturer identity, and copies it as `instrument.aupreset`. A separate writer emits `notes.mid` using the channel's sounding pitches and MIDI-color channels without changing raw authored notes or exporting a tempo change. The manifest binds both fixed files by size and SHA-256.

The Mac companion validates the same installed Audio Unit through the component registry without instantiating one. It stages a durable copy and rechecks it before an action or drag. The test-only C++ fixture route accepts only its pinned fake component, never arbitrary components in the normal UI.

The enabled experimental button uses the captured English Logic Pro 11.0.1 controls to create one fresh software-instrument track, give it a unique token name, select the installed AU's exact menu path, and load the captured preset through the host Settings menu. It refuses ambiguous controls and does not save, delete, overwrite or close an existing project. Only a stopped Untitled test project at bar 1 is admitted. The returned state `restoreAppliedNeedsUserAudioCheck` reports dispatch completion, not verified sound restoration. The user then drags the companion's MIDI tile onto that track.

The real capture names plug-in windows after the track and exposes the host preset pop-up without a Settings label. The receiver supports those shapes while staying scoped to its newly created token track and the host-level pop-up. It does not infer a plug-in identity from a window name alone: numeric registry identity and the exact insert-menu path are independently required.

## Limits kept explicit

- This is **same-AU** transfer. A VST3 instance cannot silently restore its opaque state into an AU edition. Use the AU edition for this test.
- Third-party binaries and external sample libraries are not copied. The matching instrument and library must remain installed.
- Native sampler slide, portamento and per-note expression are not ordinary MIDI. A flagged bundle disables the basic transfer rather than silently losing its sound.
- Rack gain, pan and output routing are not applied by this basic destination setup. Verify them separately.
- The first automatic setup targets the ordinary Stereo menu entry. Alternative mono/multi-output/plugin-menu layouts remain host acceptance work.
- Automatic MIDI placement is not part of the default third-party path in this build. One drag that recognizes the whole channel, creates the matching destination and places MIDI remains the later refinement. Keep the working sample-first/MIDI-second Quick Sampler fallback.

## Verification records

The portable AU writer regression passed on Linux. The new universal Swift helper compiled on the private Mac runner and passed its safety self-tests in run `39245872026`; later capture-shape corrections are included in the upcoming full package checkpoint and require its final compile/test result. These are build checks, not a real Logic or chosen-sound test. Full package tests and Apple AU validation must pass before delivering the PKG.

The user should test one Skykeys or Scorch **AU** channel with a distinctive preset, check the newly created Logic track's inserted instrument and restored sound, then test MIDI placement. Report the setup result separately from drag success. Use a fresh Untitled project for another automatic attempt after a partial failure.
