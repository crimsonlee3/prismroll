# Native Logic Quick Sampler donor research

No verified, lawfully distributable native Quick Sampler donor was found in this targeted check, so **no `.logicx`, `ProjectData`, `.pst`, or `.aupreset` has been copied into this directory**. The current integration cannot honestly claim a genuine Quick Sampler donor without receiving one made by a licensed Logic user or another lawful public source that can be inspected end-to-end.

Quick Sampler is the correct target only when a Logic project actually instantiates **Quick Sampler** and an audio file is loaded into its waveform. Apple documents creating a software-instrument track, selecting Quick Sampler, and dragging the audio file into it. [1] That distinguishes it from Sampler/EXS: Sampler's instrument files are `.exs`, whereas a saved Quick Sampler instrument is reported to use a `.pst` under `Music/Audio Music Apps/Plug-In Settings/Quick Sampler`. [2] An `.exs` is therefore not donor evidence for this task.

A `.logicx` can plausibly contain native state: reverse-engineering work reports that a ProjectData audio-channel plug-in block contains the plug-in name/IDs and complete AU preset state. It also warns that ProjectData is binary/encoded and not trivially interpretable. [3] This is evidence for a capture-and-inspect approach, not evidence for any FourCC, byte offset, sample-reference field, or synthetic state construction.

The MIT-licensed [LogicFiles](https://github.com/CraigStuntz/LogicFiles) repository is a useful generic parser/round-trip tool for `.logicx`, `.pst`, and `.aupreset`; its README explicitly says plug-in-specific parameter semantics are outside scope. [4] I cloned and checked its tracked example corpus at the repository head on 2026-10-27: it has generic `ProjectData`, `.pst`, and `.aupreset` fixtures but no filename or text explicitly identifying Quick Sampler. It is **not** a confirmed Quick Sampler donor and was not copied. The R-LOOPS page returned by the first search is likewise only a royalty-free WAV download, with no Logic project or Quick Sampler state, so it was rejected. [5]

## Viable routes

1. **Lawful third-party donor (works without the user's Mac).** A Logic license holder or public contributor can make a tiny, purpose-built project using Quick Sampler and a redistributable sample, then publish it with explicit permission. Acceptance must require: (a) the original `.logicx` bundle or its `Alternatives/.../ProjectData`; (b) the associated `.pst` or `.aupreset`, if supplied; (c) the original sample file; (d) the exact source/license URL for that sample; and (e) a short attestation or screenshot that the loaded instrument is *Quick Sampler*, not Sampler/EXS or AUSampler. Inspect the received binary and its adjacent sample before promoting it to a donor. This preserves the distinction between an authentic reference capture and a mock.

2. **One-time operator capture on any licensed Mac (fallback; not executed here).** Create a blank Logic project, add a Software Instrument track, select Quick Sampler, and drag in a known-lawful test WAV as Apple describes. [1] Save the project and also save the Quick Sampler setting, then deliver the saved project bundle, the saved Quick Sampler `.pst`, the exact WAV, Logic/macOS versions, and the sample’s license/source URL. This requires a Mac for capture but does **not** require access to the user's Mac. Do not infer field layout from the resulting binary; use it only as the native donor/reference fixture.

3. **Continue only with a labelled mock until route 1 or 2 succeeds.** The documented parsers support container inspection and byte-preserving round trips, but neither the parser nor public prose supplies verified Quick Sampler parameter semantics or a sample-reference mapping. [3] [4] A mock can exercise the integration shape, but it must remain clearly non-native and cannot validate Logic loading.

**References**

[1]: https://support.apple.com/en-gb/102041 "Edit and play single samples with Quick Sampler in Logic Pro for Mac"
[2]: https://www.soundonsound.com/techniques/logic-pro-housekeeping-tips "Logic Pro Housekeeping Tips"
[3]: https://www.logicprohelp.com/forums/topic/142769-find-projects-that-use-xyz-plugin/ "Find projects that use XYZ plugin"
[4]: https://github.com/CraigStuntz/LogicFiles "LogicFiles Swift library"
[5]: https://r-loops.com/sample-pack/file/180892 "VEDH2 Clap 094 -9ms WAV sample page"
