# FL Studio to Logic migration requirements

The purpose is to move existing FL Studio projects into Logic for mixing without opening every source project to manually render stems. Audio recordings and linked samples must be copied and relinked. Musical tempo, region placement, source start/trim offsets and drum-pattern placement are primary requirements. MIDI should remain editable, including note pitch, timing, length and velocity, with repeated source patterns represented at their actual arrangement positions.

Third-party plugins should instantiate in Logic when the compatible macOS Audio Unit version is installed. A missing plugin is acceptable but must not erase its notes or source audio. Preserving plugin identity and state is a separate requirement from preserving MIDI. VST-to-AU state translation must be tested per supported plugin; the same product name is not proof that its binary state is portable. Current daw2logic does not auto-embed even AU presets; its VST/CLAP handling is skipped and AU states are manual sidecars.

Loss of nonessential automation is acceptable. This does not waive tempo-map accuracy or correct audio and note placement. FL-native sampler drums require actual sample/instrument mapping or an equivalent audible region representation; merely copying the sample to a folder is not a successful drum migration. Audio stretching, crop offsets and sampler pitch/envelopes require explicit loss reports where unsupported.

Source originals must remain untouched. Test inputs are staged as independent copies, with file inventory and hashes; each run has a unique output directory. A standalone FLP may be inspected, but audio-complete conversion requires the linked recordings and samples. Folder copying/ZIP packaging does not require rendering. FL zipped loop packages can still omit third-party sampler library content.

First real-world trials should use two or three copied source projects: one audio-heavy fixed-tempo arrangement, one with repeated drum/sample and piano-roll patterns, and one with a third-party plugin also installed as an AU in Logic. Record source FL Studio and destination Logic versions and the relevant plugin versions. Structural output checks are not proof of opening or playback; the user must confirm the generated project in Logic on macOS.

## Preparation status

The isolated Python environment and both converter repositories are installed. Three supplied projects have been inspected: Behold, Buggie85 and Bigglockz. The default test_fl_project.py path now runs reusable intake, dependency, source-geometry, native-output and package-integrity guards. Its source adapter has completed an end-to-end Bigglockz partial test without project-specific recipes. Strict mode blocks missing active media and unimplemented mandatory plugin/sampler loading. See docs/guarded-pipeline.md and docs/conversion-incident-register.md for implemented repairs and boundaries; docs/sidebar-fl-plugin-organizer.md records a separate parked tool. No macOS Logic opening/playback or third-party automatic loading has been verified.

Sources: https://github.com/DawVert/DawVert ; https://github.com/audiohacking/daw2logic ; https://github.com/audiohacking/daw2logic/blob/main/docs/AU_EMBEDDING.md ; https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/fformats_project.htm

## Code inspection findings for the first real trials

At DawVert c6c8be9 and daw2logic 490aaa7, repeated FL pattern instances are expanded into independent MIDI regions, with basic pitch, timing, length and velocity conversion. They are not retained as linked reusable patterns. Cropped or offset pattern instances need a targeted comparison.

FL type-0 sampler channels are parsed with sample references, but the DAWproject device exporter writes external VST2/VST3/CLAP devices, not universal sampler instruments. Consequently drum MIDI hit data can survive while sample assignment is dropped. Reconstructing a Logic sample instrument or an equivalent audible clip representation is required; missing drum sample mapping is not an acceptable success.

Found FL Playlist recordings/audio can be embedded as real media in Logic when emitted in Warp-form DAWproject clips. Plain pass-through audio does not preserve source head trims in the current writer; its warnings explicitly state that the full source file is copied. FL sampler start/length is also omitted by the intermediate emitter. Thus correct source offsets are a confirmed implementation gap, not merely a possible limitation. Per-clip stretch processing may bake slices/resampling, but it is not a faithful general replacement for FL stretch algorithms. This is not full-song rendering, though processed files must be reported.

Fixed tempo and tempo-point maps have code paths into Logic, but FL tempo curve/instant shapes are simplified and remain unverified end to end with real FLP input. Same-plugin auto-loading remains unsupported: non-AU devices are skipped and even AU presets only become manual sidecars.

Two controlled intermediate-to-Logic smoke packages were generated at Logic-Conversion-Smoke-Tests.zip. One covers unchanged PCM audio and repeated MIDI placement at 120 BPM; the other covers a 120-to-140 BPM tempo map. Source WAV metadata changes in the Logic package but the PCM samples, rate, channels and length were verified identical. The package and native writer's 53-passed/4-skipped upstream checks do not prove FLP import or Logic playback. No user's external drive or originals have been accessed.

## Clarification: plugin loading is mandatory

The user clarified that a compatible installed plugin must instantiate automatically in the corresponding Logic instrument/insert slot; a default sound or default settings are acceptable for the initial loading milestone. Restoring the source project's exact serialized settings is separate work, not a prerequisite for testing plugin instantiation. A supported, installed plugin failing to load is a converter failure; it must not be relabeled as an acceptable missing-plugin case.

Required implementation layers are source plugin identity extraction, explicit VST2/VST3/CLAP-to-AU product/component mapping, valid native Logic slot serialization, and independent optional source-state translation. Track/instrument assignment and effects ordering must be retained. The plugin executable is not uploaded or copied as part of the project; Logic resolves its locally installed/licensed macOS AU. A product with no compatible Logic AU cannot meet exact same-plugin loading and must be explicitly reported, not substituted silently.

Existing code references establish that state transfer is not categorically impossible. JUCE's public AU wrapper SaveState/RestoreState calls the processor getStateInformation/setStateInformation through a property-list payload. Its VST3 wrapper calls the same processor methods but adds wrapper-private state, which a translator must handle deliberately. This is evidence for investigating plugin-specific shared core state, not a guarantee for arbitrary JUCE or proprietary plugins. Surge XT's public build defines manufacturer VmbA and plugin code SgXT with AU music-device type, offering an open-code identity-mapping example. No Surge or other third-party plugin has been instantiated in a generated Logic project during this task.

References:
https://juce.com/tutorials/tutorial_audio_processor_value_tree_state/
https://raw.githubusercontent.com/juce-framework/JUCE/master/modules/juce_audio_plugin_client/juce_audio_plugin_client_AU_1.mm
https://raw.githubusercontent.com/juce-framework/JUCE/master/modules/juce_audio_plugin_client/juce_audio_plugin_client_VST3.cpp
https://raw.githubusercontent.com/surge-synthesizer/surge/main/src/surge-xt/CMakeLists.txt

## Native default-plugin insertion implementation path

Read-only inspection found daw2logic/eq_logic.py graft_channel_eq() as a direct ProjectData plugin insertion precedent: it applies captured nCuA/OCuA container changes and a UCuA record cluster. This is evidence for a donor-based third-party AU implementation, not proof that Channel EQ's fixed byte offsets generalize to other plugins. Existing LPW instrument_infrastructure() and _set_instrument_ucua() create shared track infrastructure; _set_instrument_ucua() is not a per-track plugin setter and must not be misused as one.

The first proof should use an exact source-plugin-to-AU identity registry and paired saved Logic projects from the user's Logic/AU version: an empty control and a matching project with only the target plugin loaded at default settings. Capture instrument and effect cases separately. Extract plugin-specific added/replaced record clusters and explicit tested channel/slot-dependent fields, apply those fragments to generated native output, and validate opening, actual AU instantiation, audio/MIDI routing, and save/reopen on the Mac. Capturing this reference is a development-time task, not a requirement to open or render every migrated FL project.

Preserve plugin chain order before insertion: parser._parse_plugins() currently loops grouped AuPlugin/Vst3Plugin/Vst2Plugin tags and can lose document order. Extend PluginInfo with original ordinal and stable source identity. Add a native plugin graft API and separate plugins_embedded, unresolved, and state_restored reporting. For unsupported or mismatched identities, retain an explicit unresolved record; do not silently replace products.

No third-party AU graft has been implemented or runtime-validated in this task. A curated per-plugin default-loading proof is the next step. Preset/settings translation remains independent and may use compatible core state or per-plugin parameter adapters, with careful handling of wrapper-private data.

Code references: https://github.com/audiohacking/daw2logic/blob/main/daw2logic/eq_logic.py ; https://github.com/jonkubis/LogicProFormatWriter ; https://github.com/CraigStuntz/LogicFiles

## User Logic checkpoint — 2026-10-19

The user reports that the generated project opens, recorded WAV/melody loops play, and visible timing looks correct. The supplied photo shows the expected green MIDI arrangement and blue audio regions. Instrument tracks are silent and the user reports their instrument slots are empty. This is evidence of audio/arrangement progress, not full instrument/routing/playback acceptance; the photo itself does not show plugin-inspector slots.

The next required implementation is one native Logic Quick Sampler instance per supported FL sampler channel, with the exact supplied sample loaded and the existing MIDI routed to it. The user explicitly chose Optimized import as the starting default for drum samples. Check/restore intended numeric MIDI root note/tuning, one-shot versus note-gated/envelope behavior, sample range/loop settings and level where supported so optimization does not silently transpose the source 808. Source third-party instruments such as Kontakt must still target their same compatible AU; Quick Sampler is the bridge for FL sample channels, not a substitute for every synthesizer.

Until native sampler insertion and sample references are captured and Mac-tested, the sampler capability remains unimplemented and strict guards must continue to block full conversion sign-off. See docs/quick-sampler-milestone.md for the minimal one-time reference capture and acceptance requirements.

Each source plugin must be classified as AU/VST3/VST2 (or explicitly unsupported/unknown). Source AU targets the same compatible installed AU; VST3/VST2 targets the same product's registered AU counterpart. Preserve role, slot ordering and Waves child-product identity. Do not guess counterpart equivalence by filename or treat binary preset translation as a prerequisite for default plugin loading. Future vocals/plugin trials must include macOS FL AU sources as well as VST sources.

## No-Mac prototype checkpoint — 2026-10-27

A read-only source sampler planner, explicit mock assignment backend, MIDI-only native shell builder and read-only native-reference comparator are now implemented. The Bigglockz development fixture derives 12 active sampler assignments/assets, 189 MIDI regions and 2,368 normal notes at 143 BPM. The source 808 recommends Classic due to its enabled volume envelope; the clap recommends One Shot. Both request Optimized import but optimization is not executed in Linux.

The guarded runner now records sampler-plan.json for preflight-approved attempts and includes it inside successful explicitly partial packages. The full guarded Bigglockz conversion with this plan-export stage completed as partial_structurally_verified; source/media/package checks remain in force. New/existing safeguard and prototype tests report 44 passed. Mock assets/JSON do not constitute native Logic plugin state; sampler-instantiated, sample-loaded and full-playback claims remain false. The strict sampler/plugin capability gate remains unchanged.

No verified publicly distributed native Quick Sampler donor was found in the targeted search. An authentic capture may come from any consenting licensed Logic user rather than requiring direct access to Traven's Mac. See docs/quick-sampler-without-mac.md and README-QUICKSAMPLER-PROTOTYPE.md for the prototype and boundaries. Native insertion/state/sample-link semantics and Mac audition/save-reopen are still the next required milestone.
