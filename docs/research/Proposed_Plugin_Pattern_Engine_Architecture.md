# Proposed plugin UI and pattern-engine architecture

Build one **host-neutral C++ pattern engine**, with the Piano Roll and Channel Rack as two editors of the same document. AU and VST3 should be adapters around that engine—not separate sequencers and not separate copies of the musical data.

The critical bridge is **edit commands → versioned document → immutable playback snapshot → render-thread scheduler → destination adapter**. MIDI is an input/output representation, not the editor’s database. This is a proposed design, not an implemented or tested plugin.

## 1. Component boundaries

```text
Piano Roll UI ───────┐
Channel Rack UI ─────┼─> Editor facade / edit commands
Tool dialogs ───────┘              │
                                  v
                        DocumentService + undo
                        Pattern / Channel / Note
                                  │
                      revision-aware compilation
                                  v
                       Immutable PlaybackSnapshot
                                  │
                    bounded ownership-transfer queue
                                  v
Host context ──> Format adapter ──> RealtimeScheduler
Incoming MIDI ───────────────────>      │
                                       v
                              DestinationAdapter
                              /                 
                     AU/VST3 MIDI output     Internal voice engine
                                               optional instrument mode

RealtimeScheduler ──> telemetry / recording queues ──> UI + DocumentService
Host save/restore ───> StateCodec ────────────────────> DocumentService
```

Use **C++20 and CMake**, with JUCE as the proposed plugin/UI framework. Keep the domain model, transformations, snapshot compiler and scheduler independently testable, ideally without JUCE or plugin-SDK types in their public interfaces. JUCE then supplies the platform integration, GUI components and format wrappers. Framework licensing must be chosen explicitly. [1] [2]

The plugin processor-side service owns the musical document even when the editor window is closed. UI objects are disposable views. A worker/control service must continue handling compilation, recording and state restoration without depending on an editor timer.

A native VST3 controller can be separate from its processor, and a host can instantiate the processor without a controller. Consequently, the UI facade must not assume it can access processor memory directly: use a local command bridge where the framework co-locates components, and serialized, revision-tagged messages where the format or deployment separates them. Bulk document synchronization belongs outside the render callback. [3]

## 2. The authoring model is richer than MIDI

The proposed document contains these typed records:

```text
PatternDocument
  schemaVersion, documentId, revision
  timebase, patterns, channels, routingBindings

Pattern
  patternId, name, length, loop settings
  sequences indexed by channelId

Channel
  channelId, name, color, instrument binding
  mute/solo, swing/timing settings, capabilities

PatternChannelSequence
  notes, step-origin metadata, event-automation lanes

Note
  noteId, start, duration, pitch, velocity, release velocity
  color group, selection-group ID, muted state
  fine pitch, pan, Mod X/Y, slide/portamento flags
```

These are our proposed records, not a reconstruction of Image-Line’s internal structures or file formats. FL’s manual documents notes, per-note properties, shared pattern/channel content and native slide behavior that cannot all be faithfully represented as ordinary MIDI messages. [4] [5]

Store musical positions in a documented **internal ticks-per-quarter-note timebase** with sufficient resolution. Do not reuse “PPQ” to mean both that resolution and the host’s floating-point position in quarter notes. Convert at the adapter boundary; bar labels additionally use the time signature.

The step grid and Piano Roll reference the same sequence. Turning a step on creates or updates a canonical note with step-origin metadata. Moving that note in the Piano Roll immediately updates the Rack projection. Notes that cannot be represented by the step grid remain intact; they must not disappear through destructive quantization when the user changes views. The exact step/score conversion rules still require reference-build tests. [4] [5]

Keep **pattern Event Automation** separate from note-attached properties. Also distinguish an editor color group, a logical Rack channel, a MIDI channel and a destination port. Those are related mappings, not interchangeable identifiers.

## 3. UI editing goes through commands and transactions

The UI sends typed operations such as `InsertNote`, `MoveNotes`, `ResizeNotes`, `SetNoteProperty`, `ToggleStep`, `SetChannelMute` and `ApplyTransform`. Each carries stable target IDs and an expected document revision where necessary. The command service validates it, records before/after state, commits a new revision and notifies all views.

A drag is one undo transaction, not hundreds of individual undo entries. Display its provisional position immediately; publish coalesced playback updates while dragging, then finalize the transaction on release. Chop, quantize and strum operate on a captured selection and produce a batch edit. Their preview state is separate from the committed document; accepting commits the batch, and cancelling restores the original.

Heavy transformations, waveform work and script execution run outside the render callback. A result computed from an old revision must be rejected or deliberately rebased, never applied blindly after a newer edit or state restore. Randomized tools use stored seeds when repeatable preview, undo or offline rendering requires them.

Use JUCE’s `AudioProcessorValueTreeState` for the small, stable set of host-facing parameters—not one automatable host parameter per note. Notes and patterns belong in the typed document. JUCE explicitly says `copyState()` and `replaceState()` use locks and are **not real-time-safe**, even though they are thread-safe. [6]

Host automation is another input path. The adapter consumes the host’s timed parameter changes during processing; the UI receives a non-real-time mirror later. Do not send every audio-rate or sample-timed change through the authoring command queue. Preserve distinctions among host automation, stored pattern automation and editing gestures.

## 4. Compile a playback representation, then transfer ownership safely

A revision-aware compiler prepares an immutable `PlaybackSnapshot`: sorted note/expression events, per-channel loop/swing rules, routing bindings and indices for seeking. It stores musical timing rather than a permanently baked tempo, so changing host tempo does not require rebuilding the whole score.

The authoring model is the source of truth. A playback snapshot is a derived representation of one identified revision, not a second independently editable document.

Use a bounded **single-producer/single-consumer queue** to publish prepared snapshots to the render thread. Serialize UI commands, worker results and restores through the control service before publication; do not put multiple writers into an SPSC queue. JUCE’s `AbstractFifo` provides SPSC position management, not the queue’s actual storage or an overflow policy. [7]

Snapshot lifetime needs an explicit protocol:

1. The non-real-time side finishes a snapshot and transfers its ownership through the publish queue.
2. The render thread adopts a ready revision at a block boundary and holds it stable for that whole block.
3. Superseded snapshots go into a retirement queue; only the non-real-time side destroys or recycles them.
4. If publication or retirement capacity is exhausted, defer adoption and coalesce pending work. Never overwrite a snapshot still in use, spin-wait, or destroy a large document on the render thread.

Do not assume that an atomic pointer or `shared_ptr` alone makes this safe. Reference counting, final destruction and implementation-dependent locking can still happen on the render thread. Preallocated ownership slots or a carefully designed immutable-object retirement protocol are preferable.

The real-time callback does not edit the document, serialize state, run scripts, allocate normal heap objects, lock a mutex, perform file/network I/O or call UI/message functions. Snapshot preparation belongs on the control/worker side. These restrictions also apply to indirect library calls. [8]

## 5. Playback uses host timing—not the screen refresh rate

Each AU/VST3 callback is normalized into a `HostBlockContext` containing frame count, sample rate, project sample position, musical position, tempo, meter, transport state and any valid loop information. Every optional field has a validity flag. Missing host information must trigger an explicit fallback or disabled sync state, not fabricated “valid” timing. [9] [10] [11]

The scheduler selects events inside the current block, accounts for each channel’s loop length and swing, converts their musical positions into sample offsets, and emits ordered events. An event at the block’s exclusive end belongs in the following block. Support variable block sizes, large blocks containing multiple repeats, sample-rate changes and parameter-flush calls.

For a constant-tempo segment, the conceptual mapping is:

```text
sampleOffset = round(
    deltaQuarterNotes × sampleRate × 60 / tempoBPM
)
```

Apply this within a coherent transport segment, not across a seek or loop discontinuity. Use finer tempo information when the host supplies it; block-level tempo alone is not evidence of perfect within-block tempo-ramp fidelity. Steinberg warns that hosts need not split processing exactly at timeline loops or jumps. Reconcile discontinuities using the available context and report the tested timing guarantees honestly. [10] [11]

Maintain an active-note ledger keyed by logical note instance and output endpoint. This handles note-offs after editing a sounding note, overlapping equal pitches, pattern switches, loop wrap, seek, stop, mute, bypass and route changes. Define whether notes already sounding are retained, stopped or chased when adopting a new snapshot; do not accidentally retrigger everything on every edit. Same-time event ordering must be deterministic.

Audition requests also enter the scheduler through a bounded queue. Their timing is immediate at the next available processing opportunity, with paired note-off cleanup. Audition while stopped depends on whether the host continues servicing the MIDI processor; a UI click cannot guarantee an output callback in a suspended host.

The scheduler publishes lightweight playhead, active-pattern and meter telemetry. The UI polls or consumes it for drawing; delayed rendering never changes musical timing. Incoming recorded MIDI goes into a separate bounded capture queue. A processor-owned non-real-time service pairs events and commits recording batches, even with the window closed. Capture overflow must be visible rather than silently losing notes.

## 6. AU and VST3 are thin but not identical adapters

### Logic: Audio Unit MIDI effect

The proposed first Logic target is an **AU MIDI FX build**, placed before an instrument:

```text
Logic MIDI region / keyboard
          ↓
Our AU MIDI FX: Piano Roll + Channel Rack + engine
          ↓
Downstream software instrument
          ↓
Logic audio path
```

Apple documents that Logic MIDI plugins process or generate standard MIDI events and are inserted in series before the instrument’s audio path. [12] Use JUCE’s AU wrapper for the initial build, with appropriate MIDI-effect and MIDI input/output configuration. Validate that exact build in Logic rather than assuming a VST3 build flag is interchangeable with AU registration.

An AUv3 build is a separate packaging/lifecycle choice, not a synonym for AU. If selected, its adapter maps `internalRenderBlock`, musical/transport callbacks, MIDI output callbacks and document state into the same core interfaces. AUv3 process separation must not depend on a shared UI pointer. [9] [11] [13]

### Other hosts: VST3

The VST3 adapter normalizes input events, sample-timed parameter changes and valid `ProcessContext` fields. It emits generated note/controller events through the relevant `ProcessData` output event interface and SDK mappings. VST3 events are not simply an unrestricted raw MIDI-byte stream. [3] [10] [14]

The musical document belongs in processor state; controller state is for presentation. A processor must restore and play without an open UI. Do not send processor/controller messages from `process()`. Different hosts expose generated MIDI and event buses differently, so the adapter needs a tested host support matrix. [3] [8]

Use separate format/build targets where required, linked to the same engine library. Stochas is a concrete reference: its build enables MIDI input/output and produces AU, VST3 and standalone targets, while its comments document differing MIDI-effect/synth configuration needs across hosts. These historical comments are a warning to test packaging, not proof that every current host has the same issue. [15]

## 7. Channel Rack routing is the main product decision

A **logical Rack channel is not automatically a DAW track**. In the basic Logic MIDI-FX configuration, all Rack streams leave through the plugin’s downstream MIDI path. Distinct MIDI channels can address parts of a compatible multitimbral instrument, but do not magically open or control separate Logic synth instances. That setup requires destination configuration and validation. AU virtual cables likewise are not a promise of arbitrary track routing. [12] [13]

A single ordinary MIDI endpoint has a limited channel address space. Rack-lane assignments and FL-style note-color-to-channel behavior must be mapped explicitly; do not assume every Rack lane gets its own independent set of color channels on one output.

The proposed architecture supports two destination types without conflating them:

**MIDI sequencing mode** sends events to host-managed instruments. It is the direct AU MIDI-FX/VST3 sequencer path, but independent multi-instrument Rack behavior depends on host routing or a compatible multitimbral destination.

**Instrument Rack mode** uses an AU/VST3 *instrument* build with an internal sampler/voice engine and audio outputs. That is the more self-contained path if each Rack row must load a sample and provide voice-level slide, choke, envelope and pan behavior. Hosting third-party child plugins would be an additional instrument-hosting subsystem with its own compatibility, lifecycle and state work—not an automatic feature of the MIDI-FX build.

Both modes share the editor/document/compiler. Their destination capabilities differ. Preserve full native note fields in the document and expose unsupported mappings visibly. FL’s documented slide/portamento behavior is instrument-native; MIDI pitch bend or MPE may approximate some behavior but does not establish complete parity, particularly for per-note parameter slides. [4]

## 8. Saving, restoring and multiple instances

The state codec saves a schema-versioned document containing all patterns, channels, routing assignments, native note fields and reproducibility settings. Persist view preferences separately from musical state; do not save active voices, transient audition requests or queued note-offs.

Save the **latest committed authoring revision**, even if playback is still using an older compiled snapshot. Capture a coherent document revision and serialize without sharing a mutex with rendering. State restoration must validate/migrate the document, invalidate stale compiler results, prepare a new snapshot and reconcile the active-note ledger. It must work before an editor exists. The format-specific hooks are VST3 processor state, JUCE state-information callbacks, and AU document state where applicable. [3] [6] [16]

Do not assume state callbacks always run on the GUI thread. Steinberg describes different lifecycle/thread arrangements, including offline processing. State handling must follow those contracts without putting serialization inside the real-time callback or waiting synchronously for a UI that may not exist. [3] [8]

Start with **one Rack document per plugin instance**. Piano Roll and Rack inside that instance share it; unrelated instances do not silently share a process-global singleton. An external project-wide engine or cross-instance broker would need explicit document identity, ownership, synchronization and persistence protocols, including out-of-process hosts. It is not required for the initial UI/engine bridge.

Ordinary AU/VST3 processing APIs do not provide general access to the host’s region database. MIDI import/export and live capture are separate from direct editing of Logic regions or drawing ghosts from every host track. Those would require additional host-specific integrations. [10] [12]

## 9. Existing codebases informing this design

**Stochas:** inspect `SeqDataBuffer`, `SeqProcessorNotifier`, the scheduler and build configuration for practical sequencer boundaries. Its code separates UI-facing sequence data from audio reads and uses atomic/FIFO notification paths. Importantly, `SeqDataBuffer::swap()` itself acknowledges a possible torn-read problem if the UI swaps twice during an audio read. Our bridge should therefore use explicit ownership/retirement, not copy that unacknowledged-buffer-reuse pattern. The inspected revision is `7de0c02bf149184e71f5917d32591fd0dd2d5094`. [15] [17] [18]

**Helio:** `PianoSequence` offers typed insert/remove/change and group operations, serialization and explicit undoable editing. `NoteActions` implements command objects with perform/undo and coalescing. This is a useful reference for editor/model/undo boundaries—not evidence that Helio is a Logic MIDI-FX plugin. The inspected revision is `5a21fbc862af349234d51008f75844e943f80603`. [19] [20]

Both projects are GPL-licensed. They are architectural references, not unrestricted code sources for a proprietary product. Any direct reuse needs a compatible licensing decision. [15] [19]

## 10. First architecture acceptance tests

Before filling out the entire feature inventory, prove the bridge itself: create a note in the Piano Roll and observe the same note in the Rack; edit during playback without races or stuck notes; close the editor while playback and recording continue; undo a multi-note edit as one transaction; save and restore a running pattern without the editor; and obtain consistent event timing across tested block sizes.

Also test loops and seeks, queued-state overflow, stale compiler results, muted channels, note-color routing collisions and unsupported expression reporting. Use headless scheduler tests with simulated host contexts, race/memory-safety tests for the snapshot bridge, and real AU/VST3 host tests for the behaviors that mocks cannot establish. These are proposed tests, not completed validation.

**Recommended direction:** retain one common document/engine and make the routing mode explicit. The foundational implementation order is document and commands, safe snapshot bridge, headless scheduler, then a small AU/VST3 routing proof. The full Piano Roll and Rack feature target remains intact; proving the bridge early reduces the risk of building a polished editor around an unusable host route.

## References

[1]: https://github.com/juce-framework/JUCE "JUCE framework repository"
[2]: https://juce.com/legal/juce-8-licence/ "JUCE 8 licensing terms"
[3]: https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/API+Documentation/Index.html "VST3 API architecture, state and threading"
[4]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/pianoroll.htm "FL Studio Piano Roll manual"
[5]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/channelrack.htm "FL Studio Channel Rack and Step Sequencer manual"
[6]: https://docs.juce.com/master/classAudioProcessorValueTreeState.html "JUCE AudioProcessorValueTreeState"
[7]: https://docs.juce.com/master/classjuce_1_1AbstractFifo.html "JUCE AbstractFifo single-reader single-writer queue management"
[8]: https://steinbergmedia.github.io/vst3_dev_portal/pages/FAQ/Processing.html "VST3 processing FAQ"
[9]: https://developer.apple.com/documentation/audiotoolbox/auinternalrenderblock "Apple Audio Unit internal render block"
[10]: https://steinbergmedia.github.io/vst3_doc/vstinterfaces/structSteinberg_1_1Vst_1_1ProcessContext.html "Steinberg VST3 ProcessContext"
[11]: https://developer.apple.com/documentation/audiotoolbox/auhostmusicalcontextblock "Apple Audio Unit host musical context callback"
[12]: https://support.apple.com/guide/logicpro/use-midi-plug-ins-lgcef1c11e8f/mac "Use MIDI plugins in Logic Pro for Mac"
[13]: https://developer.apple.com/documentation/audiotoolbox/aumidioutputeventblock "Apple Audio Unit MIDI output event callback"
[14]: https://steinbergmedia.github.io/vst3_doc/vstinterfaces/structSteinberg_1_1Vst_1_1ProcessData.html "Steinberg VST3 ProcessData"
[15]: https://github.com/surge-synthesizer/stochas "Stochas open-source MIDI sequencer"
[16]: https://developer.apple.com/documentation/audiotoolbox/auaudiounit/fullstatefordocument "Apple Audio Unit document state"
[17]: https://github.com/surge-synthesizer/stochas/blob/7de0c02bf149184e71f5917d32591fd0dd2d5094/src/SequenceData.h "Stochas sequence buffer and processor notifier"
[18]: https://github.com/surge-synthesizer/stochas/blob/7de0c02bf149184e71f5917d32591fd0dd2d5094/src/SequenceData.cpp "Stochas sequence-buffer swap implementation"
[19]: https://github.com/helio-fm/helio-sequencer/blob/5a21fbc862af349234d51008f75844e943f80603/Source/Core/Midi/Sequences/PianoSequence.h "Helio typed piano sequence and undoable editing"
[20]: https://github.com/helio-fm/helio-sequencer/blob/5a21fbc862af349234d51008f75844e943f80603/Source/Core/Undo/Actions/NoteActions.h "Helio note command objects and undo coalescing"
