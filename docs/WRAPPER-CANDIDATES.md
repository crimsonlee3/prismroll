# Plugins FL uses that have no Audio Unit on Traven's Mac

Logic Pro only loads Audio Units (AU). These plugins are used in converted FL projects (Sad Boi 3_2,
Do you still dmin 123_3, 2026-11-04) but no matching AU was found in the Mac's Components folders.
For each one there are three ways forward:

1. **Install the Mac AU** (best). Most of these makers ship a Mac AU; it may just not be installed.
2. **Map to another installed version** (FL2Logic does this when it can, e.g. Ozone 5 Imager -> Ozone 12 Imager).
3. **Wrapper plugin** (future project): an AU that hosts a VST2/VST3 inside Logic, similar to Blue Cat PatchWork.
   Only worth building for plugins that exist on the Mac as VST/VST3 but **not** as AU.

| Times used | FL plugin (maker, FL format) | Note |
|---:|---|---|
| 61 | mvMeter2 (TBProAudio, VST3) | Meter on every insert of the template; not needed for the sound |
| 4 | CrispyTuner (CrispyAudio, VST3) | Pitch correction |
| 4 | Auto-Tune VST (Antares, VST2) | Old Auto-Tune; UAD Auto-Tune Realtime AUs are installed (different product) |
| 3 | SSL Native Channel Strip 2 (SSL, VST3) | |
| 2 | SSL Native Bus Compressor 2 (SSL, VST3) | |
| 1 | SSL Native Channelstrip v6 (SSL, VST3) | |
| 3 | Renaissance Vox (Waves) | FIXED v1.28: Waves calls it "RVox" as an AU |
| 1 | Renaissance Bass (Waves) | FIXED v1.28: "RBass" |
| 2 | iZotope Ozone 5 Imager (VST3) | Ozone 12 Imager is installed |
| 1 | Neutron 3 (iZotope, VST3) | |
| 2 | Virtual Tape Machines (Slate Digital, VST3) | |
| 2 | Auto-Tune EFX (Antares, VST3) | |
| 1 | Auto-Tune Artist / Auto-Tune Evo / Auto-Key (Antares) | |
| 2 | Ample Guitar L II (Ample Sound, VST2) | Instrument |
| 1 | Keyscape (Spectrasonics, VST2) | Instrument - Sad Boi piano is silent without it |
| 1 | ElectraX (Tone2, VST2) | Instrument |
| 1 | TAN (Acqua, VST2) | TAN2 is installed (newer product) |
| 1 | TITANIUM3EQT (Acqua, VST2) | Only TITANIUM3BASSTARD is installed |
| 1 | N4 (Acustica, VST3) | Acustica's host, not an effect |
| 1 | Rev PLATE-140, Comp VCA-65, Comp TUBE-STA (Arturia, VST2) | Arturia FX AUs not installed |
| 1 | RC-20 Retro Color (XLN Audio, VST2) | |
| 1 | Pitchwheel (QuikQuak, VST3) | |
| 1 | OVC-128 (Voxengo, VST3) | |
| 1 | LALA (Analog Obsession, VST2) | |
| 1 | Glitch2 (Illformed, VST2) | |
| 1 | Container (ordiBBXS, VST2) | |
| 1 | ScaleFinder (CrispyAudio, VST3) | Analysis tool on the master |

Next step for the wrapper idea: check /Library/Audio/Plug-Ins/VST and VST3 on the Mac (not a connected folder
yet) to see which of these exist there without an AU - those are the real wrapper candidates.
