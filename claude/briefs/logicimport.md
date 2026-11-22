# Next major phase — his Logic projects open and actually work

Traven: "then we'll get to making sure my logic projects open up and work, from that aspect." This is
phase 2 of the programme; the queue (picker/gain/pianoroll/ogtheme + QC) finishes first.

## Reported on a real project (2026-11-22, build 42) — fix these first

Traven opened one of his projects and got three faults. Each is a bug to reproduce and fix before the
fidelity work:
1. **"the plugins didnt load on correct strips"** — plug-ins either absent or on the wrong channel. If the
   reader returns strips per channel but we ignore that and use a positional index, every strip shifts;
   check the strip's channel identity against the track it belongs to (channel strip index / track number
   in ProjectData), not the order we happen to create tracks in.
2. **"drums didnt load in quick sampler"** — a drum instrument track arrives with no instrument, so it plays
   the default synth (the sine we saw before). Map instrument tracks that name a drum kit / Sampler / Quick
   Sampler to our equivalent: Drum Machine for kits, Quick Sampler for a single sample instrument, and put
   the mapped samples on the zone pads. When the sample files cannot be found, say so per track.
3. **"some weird midi pattern overlap"** — regions overlapping or duplicated on import. Check the region start
   conversion (ticks → beats → our region start in bars) for a double conversion or an off-by-one bar, and
   check whether a region with a loop/repeat flag is being expanded twice.

Add a diagnostic report to the status line (or a log): tracks created, regions per track, notes per region,
plug-ins matched/unmatched, instruments substituted — so a real project says what it did.

What exists today (verified earlier, build 22+): `crates/prowave-app/src/logic_project.rs` +
`prowave-logicx-import` open a `.logicx`, read tempo and signature, tracks (instrument/audio), MIDI
regions with notes at 960 PPQ, and audio regions with their files resolved from the bundle and given a
length from frames/rate; missing files are reported in the status line instead of being dropped. File >
Open accepts a `.logicx` bundle or a folder containing one.

What is missing, in the order that matters for "works":
1. **Plug-ins.** The reader does not expose the channel-strip plug-in list, so a converted project opens
   with empty strips. Read the AU list from ProjectData (type/subtype/manufacturer triple per insert,
   with bypass state), load the matching AU through our host by subtype+manufacturer, and restore its
   saved state if the reader can give it. Report unmatched plug-ins by name in the status line rather
   than silently dropping them — an unmatched plug-in is exactly the kind of thing his projects are full of.
2. **Automation.** Volume/pan/send lanes and plug-in parameter lanes, with their curves: read them, map
   them to our automation targets, and preserve the shape (beziers → points with interpolation).
3. **Regions and arrangement fidelity**: region names and colours, markers, time signature changes across
   the song, tempo curves (ramps), cycle/locators, take folders (or a clear report that takes are merged).
4. **Instruments**: Logic's own instruments are not loadable; map them to our named equivalents
   (`claude/ANALOG-LOGIC-CONVERSION.md` has the table for the analog set; the stock names are in
   `claude/NAMES.md`) and say what was substituted.
5. **A real acceptance test**: a copy of one of Traven's projects, opened, compared side by side with
   Logic — track count, region count/positions, tempo map, then play it and listen. Never his original;
   never `soulrise`.

Rules: work on copies; report every substitution and every unknown block rather than guessing; keep the
reader's unknown-block log so a real project tells us what it could not read.
