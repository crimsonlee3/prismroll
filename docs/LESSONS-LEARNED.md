# FL2Logic — Lessons Learned

_Started 2026-11-01. Every team adds to this after a fix. KNOWN-BUGS.md = the exact bug + guard; this file = the
lesson behind it, so the next tool (Studio One output, PrismRoll, Space Helper, AL installer) doesn't repeat it._

## 1. Testing and verification
- **Only a real Logic open counts.** "Structurally verified" files still played wrong several times (shared channel
  strips, 48 kHz audio, default plugins). Every release note says what was heard on Traven's Mac and what wasn't.
- **Test with the user's real projects across FL versions.** FL 12, 20, 21 and 24/25 each broke something different
  (stretch units, playlist numbering, offsets). Keep a small regression set: Bigglockz (FL24), My Sins (FL21),
  Insomnia_2 (FL12), Sad Boi (FL20, mixed sample rates, VST3 plugins), About Last night + bad_2 (FL12).
- **Reproduce locally before guessing.** Stage the package (FLP + samples) and run the same pipeline here; most
  fixes were found in minutes once reproduced (Sad Boi sample rate, bad_2 track numbering).
- **Run the existing tests before and after.** Two tests were already failing (PyAV→ffmpeg); compare
  before/after so "still 2 failures" isn't mistaken for a new break.

## 2. File formats and assumptions
- **Never hard-code a number that depends on the FL version.** FL 12 has 200 playlist lines, newer FL 500;
  `stretchingtime` is float-bits on FL 24/25 but a plain integer on some FL 21 builds; FL 12 writes "no cut" as
  4294967295. Read version-specific values through one helper, matched to what DawVert does.
- **Logic plays audio at the project rate.** Mixed 44.1/48 kHz files must be converted to one rate (now a setting,
  48 kHz default). Quick Sampler samples are the exception — the sampler handles their rate.
- **Offsets in Logic records move with name length.** Track names are variable-length; every field after a name is
  name-relative. Fixed offsets caused garbled names, misplaced faders and linked channels.
- **Old sample formats exist.** ADPCM WAVs, odd text encodings in plugin data: convert/decode tolerantly in the run's
  own copy, never the user's original, and never fail a whole song for one bad sample.
- **FL's pitch knob ≠ always speed.** Only Resample mode couples pitch and speed; stretch modes keep time.

## 3. Logic project writing
- Learn each new record type from a **minimal Logic capture** (empty project + one change, saved by Logic itself)
  and diff it. This is how AU loading, Quick Sampler and sample-rate fields were solved. Buses/sends and
  automation need the same approach.
- **Guards for every fixed bug** (`SHARED_CHANNEL_STRIP`, audio_sample_rate_unified …) so a regression fails loudly
  instead of shipping a broken project.
- Prefer copying a known-good donor record and patching fields over building records from scratch.
- **Logic renumbers when it inserts.** Channel strips are one dense array (`+12 = position << 16`); a new aux is
  *inserted* and every later strip, its plug-in records and its ivnE ordinal move by one. Diff tools that align by
  index then show "hundreds of changed strips" - align by content first (KNOWN-BUGS 18).
- **Validate the writer against the capture itself**: run it on the seed (CAP-B0) with the same change Logic made and
  diff record-by-record with Logic's save. Only writer-format differences Logic rewrites on every save may remain.
- **One capture = one data point.** The send layout is known for ONE send per strip; a second send would be a guess,
  so extra sends are listed for the user instead. Ask for the next capture rather than guessing.
- **Gain before plugins stays before plugins.** FL channel/clip volume act pre-insert; a Logic fader is post-plugin.
  Bake pre-plugin gain into the audio, put only FL mixer faders on Logic faders (KNOWN-BUGS 19).

## 4. Plugins
- Logic hosts **AU only**. Match VST2/VST3 → installed AU by product and vendor; Waves: use the shell child name
  and newest version; never substitute another maker's plugin silently — report it as a substitute.
- **Settings live in FL's wrapper state.** JUCE plugins (Valhalla, soothe2) carry a portable "VC2!" block that the AU
  reads as `jucePluginState`. Other vendors (FabFilter FFBS, Waves setA, Soundtoys text, UAD) each need one
  Logic capture to learn their AU format — do them one vendor at a time, verify by ear.
- **Compare, don't guess (v1.23).** Most vendors keep the SAME bytes in FL and in their AU, just under another plist key
  or wrapper (PA "data", Arturia "Controller State", Soundtoys "soundtoys-data", UAD "uapw" UBJSON around the VST2
  bank). Prove it on a Logic save (same length/tags, or byte-identical round trip) and gate each rule on AU code +
  data layout; all rules live in settings_rules.py.
- Some AUs misbehave at default state (ADA Flanger) → skip list the user can edit.
- Effects only auto-load where one channel feeds one mixer insert; shared inserts need buses (next milestone).

## 5. The user's machine and workflow
- **Disk space is tight.** Failed runs once filled the Mac (14 GB); keep only logs for failures, work in a cache
  folder, clean up after. The Space Helper exists because of this.
- **External drives are NTFS (Paragon/Tuxera).** No symlinks inside copies, no Mac-only bundles (Photos library),
  watch Windows-illegal names, copy → verify → delete; always eject before unplugging.
- **System folders need the password** (/Library/Arturia). Background shells can't do it; ship a small app that asks
  once via the macOS admin prompt.
- **Background jobs die when a remote command ends.** Long copies belong in Finder or the user's own app, not in a
  remote shell.
- **Never touch originals.** Packages, conversions and installers write new files; deletions only with consent and
  preferably to the Trash.
- **No Terminal for the user.** Everything ships as an app with a GUI, progress %, clear reports.

## 6. Process
- **Small releases, each testable.** v1.12 → v1.16 each fixed one class of problem the user could hear.
- **Write the report for a musician.** Conversion Report says what loaded, what to fix by hand, and why.
- **Document while fixing.** KNOWN-BUGS.md entry + guard + this lesson in the same commit.
- **Keep sidebar projects on the Team Board** until Traven drops them.
- **Make test FL projects instead of waiting for real ones.** ML Studio's os-flp (Rust, GPL) writes valid .flp files
  from a model: one generated project proved channel automation end to end without touching Traven's music
  (generator: fl-logic-tests/tools/make_auto_test.rs, built inside an ML-Studio checkout). Write them as FL 25 - the guard blocks FL 26.
- **Automation must be relative when a fader carries more than one FL level** (channel volume + insert fader):
  move from the strip's own fader by the change in dB, never write the FL value as an absolute fader position.
- **FL has many gain stages; Logic has few.** Clip gain, channel volume, sampler Normalize/Amp, gain plug-ins
  (mvMeter2 PreGain!) all act before the insert's plug-ins in FL: add them all into the audio's own level and leave
  the Logic fader = the FL fader. A "meter" can be a gain stage - read every plug-in's state before skipping it.
- **When a part is inaudible, measure the source file first.** Sad Boi's renders peaked at -34 dBFS: the level lived
  in a plug-in, not in the file or the fader.
- **Check where a step is nested.** Automation sat inside the bus block for weeks: songs without buses silently got
  none. A one-line source guard (test_automation_runs_without_buses) now stops that coming back.

## 7. To bring to the Settings tab (things currently automatic for Traven)
Folders to search for samples (and the inside-out order), drives/volumes to skip, drive-letter mapping
(C:/D:/E: → volumes), packages folder, output folder, sample rate (done), plugin skip list, settings-transfer on/off,
which plugin substitutes are allowed, missing-sample behaviour (empty Quick Sampler vs stop), keep-failed-logs,
cache location/cleanup.

- **Read the source file, not the intermediate, for anything the intermediate does not model** (KNOWN-BUGS 39): DawVert's
  DAWproject silently dropped 9 of 10 FL automation clips in Sad Boi. Check what an automation clip TARGETS before
  calling it a "plug-in knob": FL's slot mix knob is automated just as often, and needs the plug-in's own Mix.
- **A packaged Mac app is never a runtime workspace** (KNOWN-BUGS 41). App Translocation mounts quarantined apps
  read-only, and installed app bundles should be treated as immutable too. Before importing libraries that create
  relative databases or caches, change to a per-run folder under the application's writable cache.
