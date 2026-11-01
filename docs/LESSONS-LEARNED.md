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

## 4. Plugins
- Logic hosts **AU only**. Match VST2/VST3 → installed AU by product and vendor; Waves: use the shell child name
  and newest version; never substitute another maker's plugin silently — report it as a substitute.
- **Settings live in FL's wrapper state.** JUCE plugins (Valhalla, soothe2) carry a portable "VC2!" block that the AU
  reads as `jucePluginState`. Other vendors (FabFilter FFBS, Waves setA, Soundtoys text, UAD) each need one
  Logic capture to learn their AU format — do them one vendor at a time, verify by ear.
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

## 7. To bring to the Settings tab (things currently automatic for Traven)
Folders to search for samples (and the inside-out order), drives/volumes to skip, drive-letter mapping
(C:/D:/E: → volumes), packages folder, output folder, sample rate (done), plugin skip list, settings-transfer on/off,
which plugin substitutes are allowed, missing-sample behaviour (empty Quick Sampler vs stop), keep-failed-logs,
cache location/cleanup.

## 8. Studio One (Team S1, 2026-11-01)
- **Read the real files before planning.** All three of Traven's songs turned out to be audio-only mixing
  sessions (stems from FL, vocals, a 19-bus mix tree): no instrument tracks at all. Audio first was the right
  order; the MIDI path waits for a real instrument song instead of guessing the format.
- **A .song does not contain its audio.** Pocket Rocket points at 21 files on `F:/KARDEAA IMPORTANT/...`; the two
  files in its Media folder are unused recordings. Always ask for the song *with* its media (Studio One:
  File > Save To New Folder collects everything) and list every missing file in the report.
- **Check units against the media pool.** `timeFormat="2"` = beats was proven by event length x tempo = file
  length; `timeFormat="0"` (seconds) appeared in the next song. The reader refuses any unknown unit
  (`S1_TIME_FORMAT_UNKNOWN`) instead of assuming beats.
- **Build the proof from the source, then reuse FL2Logic's guards unchanged.** The S1 reader produces the
  same "proof" FL's repair step does, so `validate_and_patch_native`, the channel-strip guard and the AU
  loader work without edits. No shared code was changed for Studio One.
- **Plugin identity is better in Studio One than in FL.** The VST2 ID inside the class ID equals the AU subtype
  for most installed plugins; match by ID first, name second. Prefer the "(s)" variant on stereo tracks.
- **Studio One built-ins and buses are where the mix lives.** In Pocket Rocket most of the sound is on buses
  (Virtual Mix Rack, Neve, Pro-MB...), which Logic output does not build yet. Say so loudly in the report;
  buses/auxes are the shared next milestone for FL2Logic and S1.
- **Version matters for the reverse direction.** DAWproject import is Studio One 6.5 Professional or later;
  Traven's songs are from 5.5.2. Ask which version he has before building the Logic -> Studio One output.
- **Logic has system channels.** Preview and Click have channel strips and `ivnE` names; the template's unused
  "Inst 1" is moved to the end of the arrange list. Track-name checks must skip them by name.
- **Placeholders are a test tool, not a feature.** Silent same-length WAVs made a full layout check possible
  without the stems. They are opt-in (`--placeholder-missing`), labelled TEST MODE, and marked partial.
