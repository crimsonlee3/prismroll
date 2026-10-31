# FL → Logic converter: fixed bugs that must never come back

Each entry has a permanent fix in the converter **and** an automatic check that fails the conversion if it reappears.

## 1. Shared channel strip (linked faders, audio cutting out)

**Symptoms seen in Logic**
- Moving one fader moves every instrument track; solo doesn't work (Bigglockz, 2026-10-30).
- Audio tracks play, go silent while the meter still moves, then play again; verse starts missing (Bad Things, 2026-10-31).
  Logic plays only one region at a time per audio channel strip, so tracks sharing a strip cut each other off.

**Cause**: the daw2logic writer gives every converted track the same channel-strip ordinal (instruments → 103, audio → 2).
In ProjectData, a track's environment object (`ivnE`) stores its strip ordinal 0x11F bytes before the strip UUID;
Logic's own saves use `(strip index >> 16) + 1`.

**Fix**: `graft_quick_sampler.graft()` rewrites the ordinal for every instrument (OCuA config `0x29f5`) **and**
audio (`0xf7ab`) strip. `test_fl_project.py` runs it on *every* conversion, even projects with no samplers.

**Guard**: `graft_quick_sampler.shared_channel_strips(bundle)` must return `[]`; otherwise the run stops with
`SHARED_CHANNEL_STRIP`. A passing run records `CHANNEL_STRIPS_UNIQUE`.

## 2. Sampler matched to the wrong track by name prefix

"Batmans DarkSoul Perc 1" grabbed the "Perc 17" track. Fix: exact names first, then longest prefix, and a strip is never reused.

## 3. Clip parked at the end of the FL Playlist

A clip at position ~2^31 ticks made the song look ~4,000 hours long and blocked the run (NOTHING NEW 140).
Fix: such clips are skipped and reported as `PARKED_CLIP_SKIPPED`.

## 4. Importer audio lane suffix

The importer may name an audio lane `track__N_audio_K` (K ≠ 0). The converter now accepts the single matching lane.

## Not fixed yet
- FL clip fade-in/out (vocal comp fades) are not carried to Logic region fades.
- Plugins: VST/VST3 → same-vendor AU loading not implemented; listed in the Conversion Report instead.
