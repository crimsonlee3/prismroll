//! The third-party plug-ins of the session (Logic: Audio Units): the list of what is installed,
//! and the ones a channel strip uses.
//!
//! `prowave-plugin-host` does the hosting. This module keeps what the app needs around it:
//!
//! - The **catalog**: every installed CLAP, VST3 and Audio Unit effect, for the Audio FX picker
//!   and the Plug-in Manager. Listing a CLAP or VST3 file runs its code, so each file is scanned
//!   in a child process (`prowave --scan-plugin`): a plug-in that crashes or hangs there costs
//!   one file, not the session. The result is kept in the configuration folder and a file is
//!   scanned again only when it changes. Every start reads that cache at once, so the menus
//!   list the last run's plug-ins before the scan has looked at anything, then the scan adds
//!   the new files, redoes the changed ones and drops the removed ones.
//! - A plug-in runs in a **process of its own** (`prowave --plugin-host`, served by the host
//!   crate): one that crashes while playing leaves its slot passing the sound, and [`again`]
//!   starts it afresh with the state put aside a few seconds before.
//! - The **rack**: the plug-ins in use. An `Insert` holds a number; the rack holds the loaded
//!   plug-in behind it. A plug-in is loaded the first time the engine needs it (the engine
//!   knows the sample rate) and stays loaded while the app runs, so Undo can bring a removed
//!   plug-in back with its settings.
use prowave_engine::{BlockEffect, Fx, PLUGIN_BLOCK};
use prowave_plugin_host as host;
pub use prowave_plugin_host::{Format, Instance, PluginInfo};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The command-line flag of the scanning child process: `--scan-plugin <format> <path>`.
pub const SCAN_ARG: &str = "--scan-plugin";
/// How long a plug-in's start may take before its slot says it did not start. The load keeps
/// going in its thread (a stuck plug-in cannot be killed safely); the project is open and the
/// slot says which plug-in it is instead of the frame waiting for it.
const LOAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The longest one file may take to list its plug-ins.
#[cfg(not(test))]
const SCAN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// One plug-in a channel strip uses (or used: see the module comment).
struct Slot {
    info: PluginInfo,
    /// The name the Mixer shows, kept for the life of the app (an `Insert` gives its name as
    /// `&'static str`, like the built-in effects).
    name: &'static str,
    instance: Option<Instance>,
    /// The sample rate `instance` was loaded at.
    rate: f32,
    /// When the load in flight started. The load runs on its own thread: a plug-in whose start
    /// blocks (Purity scans 2,134 patches and then hangs on a user-file path) must not hold the
    /// frame that asked for it. `None` when nothing is being loaded.
    loading: Option<std::time::Instant>,
    /// The state from a project file, until the plug-in is loaded (and for good if it is not
    /// installed here, so saving the project keeps it).
    saved: Option<Vec<u8>>,
    /// Why the plug-in could not be loaded.
    error: Option<String>,
    /// A window asked for before the plug-in was loaded (Q32): an instrument is loaded when the
    /// engine first plays it, but choosing it must still open its editor. The request is title
    /// and bypass state, and [`poll_pending_editors`] opens it on the UI thread once the
    /// plug-in exists.
    pending_editor: Option<(String, bool)>,
    /// The load was tried and refused: the slot is not tried again on its own. A plug-in that
    /// cannot start used to be re-loaded on every frame it was asked for, and each attempt
    /// costs enough (a file open, a sandbox start) that the engine's command queue filled up
    /// and the disk thread starved: `lead-performance` measured 1,565 `refused` warnings in
    /// 15 s on `Unlimited 134`. It is now tried once per activation (a new slot, a project open,
    /// a rescan, or [`retry_refused`]), and logged once.
    refused: bool,
    /// How many times a load was attempted, for the tests that hold a refused plug-in to one.
    attempts: u32,
    /// The catalog generation (see [`Rack::generation`]) at which a missing plug-in was last
    /// found installed and tried: it is not tried again until the catalog changes.
    checked: Option<u64>,
    /// Disabled (Q17): the user turned the plug-in off so its memory goes back. The instance is
    /// dropped and the slot will not load again until it is enabled (a chain build that asks
    /// for it gets a pass-through), while `saved` keeps its settings for the day it comes back.
    disabled: bool,
    /// Whether the plug-in accepted the state the project saved (`None` when it had none). A
    /// plug-in that refuses it runs on its defaults, which is invisible in the mixer unless it
    /// is looked at: the Plug-in Status window (Window menu) lists it.
    state_applied: Option<bool>,
    /// Run this plug-in inside Pro Wave, as Logic does. In-process is the default because that
    /// is what gives a plug-in its GPU path and avoids a process round-trip per 128-frame
    /// block; the price is that a crash takes Pro Wave with it, so a plug-in can be put in a
    /// process of its own instead (the "Sandbox" switch).
    in_process: bool,
}

/// How far the scan of the installed plug-ins is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scan {
    #[default]
    NotStarted,
    /// Files done, files in all.
    Running(usize, usize),
    Done,
}

#[derive(Default)]
struct Rack {
    slots: Vec<Slot>,
    /// The installed plug-ins the menus list, sorted (see [`Rack::rebuild`]).
    catalog: Vec<PluginInfo>,
    /// The plug-in files the catalog is built from: the cache's, then each one as it is scanned.
    files: Vec<Scanned>,
    /// The Audio Units of the system's own list, as the last scan found them.
    audio_units: Vec<PluginInfo>,
    /// Counts the changes to `catalog`: a missing plug-in is looked for again after one.
    generation: u64,
    /// Counts the slots that became loadable again: the engine rebuilds the chains that use
    /// them (see [`revision`]).
    revision: u64,
    scan: Scan,
    /// Asks for a new picture when the catalog changes, since the scan runs on another thread.
    repaint: Option<egui::Context>,
    /// The plug-ins whose crash has already been reported, so the app-wide notice says it once.
    reported_crashes: Vec<u32>,
    /// Notices for the status line that come from a path without the UI at hand (a plug-in
    /// moved In-process because its window needs it), drained once a frame by the app.
    notices: Vec<String>,
    /// The CLAP and VST3 plug-ins that are Intel-only (an x86_64 slice and no arm64 one), by
    /// format and id: they cannot load on an Apple-silicon Mac, and the menus and the Plugin
    /// Manager say so. Read from the scan, cached with it.
    intel_only: HashSet<(Format, String)>,
    /// The Audio Units that are Intel-only, by identity (`type:subtype:manufacturer`). They are
    /// not files of the scan: the host reads each component's bundle (`audio_unit_intel_units`),
    /// and the cache carries the answer so a start before the scan finishes still marks them.
    au_intel: std::collections::BTreeSet<String>,
    /// `--layout-shots` pictures of the plug-in menus list these stand-ins for third-party
    /// plug-ins after the real catalog, so the picture is the same on a machine with none
    /// installed (see [`install_shot_catalog`]). Empty in the app.
    shot_catalog: Vec<PluginInfo>,
}

impl Rack {
    /// Puts the catalog together again from the Audio Units and the files, and when it changed,
    /// counts the change and asks for a new picture.
    fn rebuild(&mut self) {
        let mut catalog = self.audio_units.clone();
        catalog.extend(self.files.iter().flat_map(|f| f.plugins.iter().map(|p| p.info.clone())));
        self.intel_only = self
            .files
            .iter()
            .flat_map(|f| f.plugins.iter())
            .filter(|p| p.intel)
            .map(|p| (p.info.format, p.info.id.clone()))
            .collect();
        // The Audio Units come from their bundles, not from the scanned files: keep them.
        for id in &self.au_intel {
            self.intel_only
                .insert((Format::AudioUnit, id.clone()));
        }
        // The shot stand-ins outlive the scan's rebuilds, so a picture does not change under it.
        catalog.extend(self.shot_catalog.iter().cloned());
        sort(&mut catalog);
        if catalog != self.catalog {
            self.catalog = catalog;
            self.generation += 1;
            self.wake();
        }
    }

    fn wake(&self) {
        if let Some(ctx) = &self.repaint {
            ctx.request_repaint();
        }
    }

    /// Whether `slot` is in use but not installed here. Only once the scan has finished: while it
    /// still looks, a plug-in that is about to be found is not shown as missing.
    fn is_missing(&self, slot: &Slot) -> bool {
        self.scan == Scan::Done
            && slot.error.is_some()
            && installed_in(&self.catalog, &slot.info).is_none()
    }

    /// Finds again the missing plug-ins that are installed now: such a slot takes the installed
    /// entry and is loaded afresh by the engine, with the state the project gave it. A plug-in
    /// that was found but would not load is not tried again until the catalog changes, so that
    /// a broken one is not loaded at every frame.
    fn retry(&mut self) {
        let generation = self.generation;
        let mut resolved = false;
        for slot in &mut self.slots {
            if slot.instance.is_some() || slot.error.is_none() || slot.checked == Some(generation) {
                continue;
            }
            let Some(found) = installed_in(&self.catalog, &slot.info) else {
                continue;
            };
            slot.checked = Some(generation);
            slot.info = found;
            slot.error = None;
            resolved = true;
        }
        if resolved {
            self.revision += 1;
            self.wake();
        }
    }
}

/// Serializes the tests that use the one shared rack: the rack is global, so a test that
/// marks or clears it must not run while another reads it.
#[cfg(test)]
pub(crate) fn test_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn rack() -> MutexGuard<'static, Rack> {
    static RACK: OnceLock<Mutex<Rack>> = OnceLock::new();
    RACK.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The installed plug-in that `info` names: the catalog's entry with the same format and id,
/// else (for a CLAP or VST3 file) the file itself when it is still at its path. An Audio Unit
/// is only found in the catalog: the system finds it, not a path.
fn installed_in(catalog: &[PluginInfo], info: &PluginInfo) -> Option<PluginInfo> {
    catalog
        .iter()
        .find(|c| c.format == info.format && c.id == info.id)
        .cloned()
        .or_else(|| (info.format != Format::AudioUnit && info.path.exists()).then(|| info.clone()))
}

/// A hosted plug-in as the engine's effect: the engine's trait on the host's processor.
struct Hosted(host::Processor);

impl BlockEffect for Hosted {
    fn set_param(&mut self, index: usize, norm: f32) {
        self.0.set_param_norm(index, norm);
    }

    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        // The plug-in works in place.
        out_l.copy_from_slice(in_l);
        out_r.copy_from_slice(in_r);
        self.0.process(out_l, out_r);
    }

    /// The engine's transport becomes the host's: the plug-in sees the song's tempo, playhead,
    /// bar and signature with its next block (VST3's process context, an Audio Unit's host
    /// callbacks, a sandboxed plug-in's shared memory).
    fn set_transport(&mut self, transport: prowave_engine::Transport) {
        self.0.set_transport(host::Transport {
            tempo: transport.tempo,
            ppq: transport.ppq,
            bar_start: transport.bar_start,
            signature_num: transport.signature_num,
            signature_den: transport.signature_den,
            playing: transport.playing,
        });
    }

    fn latency_samples(&self) -> usize {
        self.0.latency_samples()
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    /// A hosted plug-in keeps its own settings; only automation moves them.
    fn takes_settings(&self) -> bool {
        false
    }

    fn boxed_clone(&self) -> Option<Box<dyn BlockEffect>> {
        Some(Box::new(Hosted(self.0.clone())))
    }
}

/// Puts `info` in the rack, with the state a project file had for it, and returns its number
/// for an `Insert`. The plug-in is loaded when the engine first plays it.
pub fn add(info: &PluginInfo, saved: Option<Vec<u8>>) -> u32 {
    let mut rack = rack();
    rack.slots.push(Slot {
        // Q30: the policy is a process of its own, so a plug-in that dies takes its slot, not
        // the session. Only a plug-in the user explicitly asked for runs inside Pro Wave.
        in_process: crate::plugin_products::in_process_asked(info),
        info: info.clone(),
        name: Box::leak(info.name.clone().into_boxed_str()),
        instance: None,
        rate: 0.0,
        loading: None,
        disabled: false,
        state_applied: None,
        saved,
        error: None,
        pending_editor: None,
        refused: false,
        attempts: 0,
        checked: None,
    });
    rack.slots.len() as u32
}

fn with_slot<T>(plugin: u32, f: impl FnOnce(&mut Slot) -> T) -> Option<T> {
    let index = (plugin as usize).checked_sub(1)?;
    rack().slots.get_mut(index).map(f)
}

/// The name of plug-in `plugin` ("Plug-in" for a number the rack does not have).
pub fn name(plugin: u32) -> &'static str {
    with_slot(plugin, |slot| slot.name).unwrap_or("Plug-in")
}

pub fn info(plugin: u32) -> Option<PluginInfo> {
    with_slot(plugin, |slot| slot.info.clone())
}

/// The loaded plug-in, for its window (none until the engine played it, or if it failed).
pub fn instance(plugin: u32) -> Option<Instance> {
    with_slot(plugin, |slot| slot.instance.clone()).flatten()
}

/// Why plug-in `plugin` could not be loaded, if it could not.
pub fn error(plugin: u32) -> Option<String> {
    with_slot(plugin, |slot| slot.error.clone()).flatten()
}

/// The plug-in's state for a project file: from the plug-in when it is loaded, else what the
/// project file it came from had.
pub fn state(plugin: u32) -> Option<Vec<u8>> {
    // A plug-in that crashed has no answer: what was last put aside stands in.
    let (instance, saved) = with_slot(plugin, |slot| (slot.instance.clone(), slot.saved.clone()))?;
    instance.and_then(|i| i.save_state()).or(saved)
}

/// Whether plug-in `plugin` is loaded now: its instance is in the session and its memory is
/// taken. A disabled plug-in, one that is missing, and one that has not been played yet are not.
pub fn is_loaded(plugin: u32) -> bool {
    with_slot(plugin, |slot| slot.instance.is_some()).unwrap_or(false)
}

/// Whether plug-in `plugin` is **disabled** (Q17): turned off so it leaves memory, rather than
/// bypassed, which keeps it loaded.
pub fn is_disabled(plugin: u32) -> bool {
    with_slot(plugin, |slot| slot.disabled).unwrap_or(false)
}

/// Disables plug-in `plugin` (Q17, Studio One's Deactivate): its state is put aside, the
/// instance is dropped — the memory goes back as soon as the engine's chain that held a handle
/// on it is rebuilt, which the caller's chain change does next frame — and the slot keeps the
/// plug-in, its number and its settings. Returns false for a number the rack does not have.
pub fn disable(plugin: u32) -> bool {
    let index = match (plugin as usize).checked_sub(1) {
        Some(index) => index,
        None => return false,
    };
    // The state is read before the instance goes: a disabled plug-in that is enabled again,
    // or a project saved while it is disabled, has to come back exactly as it was.
    let saved = {
        let rack = rack();
        let Some(slot) = rack.slots.get(index) else {
            return false;
        };
        slot.instance
            .as_ref()
            .and_then(Instance::save_state)
            .or_else(|| slot.saved.clone())
    };
    let mut rack = rack();
    let Some(slot) = rack.slots.get_mut(index) else {
        return false;
    };
    slot.instance = None;
    slot.loading = None;
    slot.rate = 0.0;
    slot.error = None;
    slot.disabled = true;
    if saved.is_some() {
        slot.saved = saved;
    }
    true
}

/// Enables plug-in `plugin` again (Q17): the slot is no longer disabled, so the next chain build
/// loads it at the engine's sample rate with the state [`disable`] kept. Returns false for a
/// number the rack does not have.
pub fn enable(plugin: u32) -> bool {
    let mut rack = rack();
    let index = match (plugin as usize).checked_sub(1) {
        Some(index) => index,
        None => return false,
    };
    let Some(slot) = rack.slots.get_mut(index) else {
        return false;
    };
    if !slot.disabled {
        return true;
    }
    slot.disabled = false;
    slot.refused = false;
    slot.checked = None;
    slot.error = None;
    rack.revision += 1;
    rack.wake();
    true
}

/// The delay plug-in `plugin` puts on the sound, in samples: its own and the block the engine
/// feeds it in (the block counts before the plug-in is loaded, and when it cannot be). This is
/// the background-track block; a live track's block is the device callback size, see
/// [`latency_samples_with_block`].
pub fn latency_samples(plugin: u32) -> usize {
    latency_samples_with_block(plugin, PLUGIN_BLOCK)
}

/// The delay plug-in `plugin` puts on the sound when the engine feeds it `block`-frame blocks:
/// the live track's device callback size, or [`PLUGIN_BLOCK`] on every other track. The
/// mixer's delay compensation needs this so a live chain's shorter latency is made up for.
pub fn latency_samples_with_block(plugin: u32, block: usize) -> usize {
    let own = with_slot(plugin, |slot| {
        slot.instance.as_ref().map_or(0, |i| i.latency_samples())
    })
    .unwrap_or(0);
    // A background track's plug-in renders ahead on a helper (two blocks); the live track's
    // works in place (one): the engine's own rule.
    prowave_engine::slot_delay(block).saturating_add(own)
}

/// Plug-in `plugin` as an effect the engine can run at `sample_rate`, loading it the first time
/// (and again, keeping its settings, when the sample rate changed). A plug-in that cannot be
/// loaded gives an effect that passes the sound through.
pub fn fx(plugin: u32, bypass: bool, sample_rate: f32) -> Fx {
    let loaded = processor(plugin, sample_rate);
    let mut fx = Fx::new(
        prowave_engine::FxKind::Plugin,
        [0.0; prowave_engine::MAX_FX_PARAMS],
        bypass,
        sample_rate,
    );
    if let Some(processor) = loaded {
        fx.set_plugin(Box::new(Hosted(processor)));
    }
    fx
}

/// Our DAW: an instrument plug-in as the engine's player for a track (loaded on first use,
/// with the state the project gave it), or `None` when it cannot be loaded (the track is
/// silent and the error shows where the plug-in's name does).
pub fn instrument(plugin: u32, sample_rate: f32) -> Option<prowave_engine::SfPlayer> {
    let processor = processor(plugin, sample_rate)?;
    Some(prowave_engine::SfPlayer::hosted(
        Box::new(HostedInstrument {
            processor,
            events: Vec::with_capacity(host::MAX_EVENTS),
        }),
        sample_rate,
    ))
}

/// Our DAW: a hosted instrument as the engine's: notes in, the plug-in's sound out.
struct HostedInstrument {
    processor: host::Processor,
    events: Vec<host::MidiEvent>,
}

impl prowave_engine::BlockInstrument for HostedInstrument {
    fn process(&mut self, events: &[(u32, [u8; 3])], out_l: &mut [f32], out_r: &mut [f32]) {
        self.events.clear();
        for (frame, data) in events.iter().take(host::MAX_EVENTS) {
            self.events.push(host::MidiEvent {
                frame: *frame,
                data: *data,
            });
        }
        out_l.fill(0.0);
        out_r.fill(0.0);
        self.processor.process_events(out_l, out_r, &self.events);
    }

    fn reset(&mut self) {
        self.processor.reset();
    }
}

/// The plug-in in rack slot `plugin`, loaded at `sample_rate` if it is not yet, for the audio
/// thread; `None` if it cannot be loaded.
/// What a call to [`processor`] found its slot needs.
enum Load {
    /// The plug-in is loaded: its processor.
    Ready(host::Processor),
    /// Nothing to do: no plug-in, or one that is refused or still starting.
    Nothing,
    /// Start it: the rack slot, what to start, whether in process, and the state the project
    /// gave it.
    Start(usize, PluginInfo, bool, Option<Vec<u8>>),
}

fn processor(plugin: u32, sample_rate: f32) -> Option<host::Processor> {
    let next = {
        let mut rack = rack();
        let index = (plugin as usize).checked_sub(1)?;
        let generation = rack.generation;
        // Counted before the slot is borrowed mutably, from the same lock.
        let fresh = fresh_loads(&rack);
        let slot = rack.slots.get_mut(index)?;
        // Disabled (Q17): nothing is loaded and nothing is started, whoever asks.
        if slot.disabled {
            return None;
        }
        // Refused once, and asked for again by a frame that is building its chain: no second
        // attempt. There is nothing to load, and trying again here is what made the storm.
        if slot.refused && slot.instance.is_none() {
            return None;
        }
        // A plug-in is loaded at one sample rate only: a new rate starts it again.
        if slot.instance.is_some() && slot.rate != sample_rate {
            slot.instance = None;
            slot.loading = None;
        }
        if let Some(instance) = &slot.instance {
            Some(Load::Ready(instance.processor()))
        } else if let Some(started) = slot.loading {
            // Its start is in flight. Waiting for it here is what hung the first frame of
            // `All Angels C#min` (Purity scans its library, then hangs on a user-file path):
            // the frame gets a slot that passes the sound through, and after `LOAD_TIMEOUT`
            // the slot says the plug-in did not start. The thread is left to finish or not.
            if started.elapsed() > LOAD_TIMEOUT && !slot.refused {
                tracing::warn!(
                    plugin = %slot.info.name,
                    "plug-in did not start in {} s",
                    LOAD_TIMEOUT.as_secs()
                );
                slot.error = Some(format!("did not start in {} s", LOAD_TIMEOUT.as_secs()));
                slot.refused = true;
                slot.checked = Some(generation);
            }
            Some(Load::Nothing)
        } else if fresh >= load_threads() {
            // Settings > Audio > Processing: how many plug-ins may start at once. A project
            // with fifty inserts asked for fifty starts in one block, and the run of sandboxed
            // child processes starved the audio thread (the underruns Traven heard). A slot
            // that cannot start this block is deferred, not failed: the next block asks again.
            //
            // Only *fresh* starts are counted: a plug-in whose start hangs (a Waves shell, a
            // plug-in waiting on a licence server) keeps its thread alive past the timeout, and
            // counting it forever meant two hung plug-ins blocked every other plug-in in the
            // project from ever loading — the whole rack passing the sound through.
            Some(Load::Nothing)
        } else {
            slot.attempts = slot.attempts.saturating_add(1);
            slot.loading = Some(std::time::Instant::now());
            Some(Load::Start(
                index,
                slot.info.clone(),
                slot.in_process,
                slot.saved.clone(),
            ))
        }
    };
    match next? {
        Load::Ready(processor) => Some(processor),
        Load::Nothing => None,
        Load::Start(index, info, in_process, saved) => {
            // An **in-process** plug-in is made here, on the thread that asked for it — the UI
            // thread, since chain builds and `preload` run in the frame. Audio Units create
            // AppKit views and run licence checks, and many of them crash or hang when made on
            // a worker thread (the 0.5.6 crashes). Before it starts, the guard file names the
            // plug-in: if this is the load that takes the process down, the next start
            // sandboxes it (see [`recover_load_guard`]).
            //
            // A **sandboxed** plug-in starts in its own process, off this thread: that is a
            // `fork`/`exec` of this app, which cannot touch the session.
            //
            // Tests load here too, so a test can assert what a load does.
            if in_process || cfg!(test) {
                write_load_guard(&info);
                let outcome = load_as(&info, sample_rate, in_process);
                finish_load(index, &info, sample_rate, saved, outcome);
                clear_load_guard();
                let mut rack = rack();
                rack.slots
                    .get_mut(index)
                    .and_then(|slot| slot.instance.as_ref().map(Instance::processor))
            } else {
                std::thread::spawn(move || {
                    // A panic in a plug-in's own loader must not leave the slot "loading"
                    // forever (it would then stop counting after the timeout anyway, but the
                    // slot would never say why): mark it as failed.
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        load_as(&info, sample_rate, in_process)
                    }))
                    .unwrap_or_else(|_| Err(host::Error::Refused("load panicked")));
                    finish_load(index, &info, sample_rate, saved, outcome);
                });
                None
            }
        }
    }
}

/// Puts the result of a load in `index` of the rack (from the loading thread), and asks for a
/// new picture and a chain rebuild when the plug-in is loaded at last. A slot that was replaced
/// while its last load ran keeps its own.
fn finish_load(
    index: usize,
    info: &PluginInfo,
    sample_rate: f32,
    state: Option<Vec<u8>>,
    outcome: Result<Instance, host::Error>,
) {
    let mut rack = rack();
    let generation = rack.generation;
    let Some(slot) = rack.slots.get_mut(index) else {
        return;
    };
    if slot.info != *info || slot.loading.is_none() {
        return;
    }
    slot.loading = None;
    slot.rate = sample_rate;
    match outcome {
        Ok(instance) => {
            slot.state_applied = state
                .as_ref()
                .map(|state| instance.load_state(state));
            slot.instance = Some(instance);
            slot.error = None;
            slot.refused = false;
            rack.revision += 1;
            rack.wake();
        }
        Err(error) => {
            // Logged once per activation: the frame that builds a chain asks for a refused
            // plug-in every time it is built, and the log was part of the cost.
            if !slot.refused {
                tracing::warn!(plugin = %slot.info.name, %error, "plug-in not loaded");
            }
            slot.instance = None;
            slot.saved = state;
            slot.error = Some(error.to_string());
            slot.refused = true;
            slot.checked = Some(generation);
        }
    }
}

/// Loads a plug-in in a process of its own, started from this program (`main` hands such a
/// start to the host first thing), so that a plug-in that crashes while playing takes its
/// process with it and not Pro Wave. Tests have no app program to start: they load in-process.
#[allow(dead_code)]
fn load(info: &PluginInfo, sample_rate: f32) -> Result<Instance, host::Error> {
    load_as(info, sample_rate, false)
}

/// Loads a plug-in in its own process unless `in_process` asks for this one. A sandboxed
/// plug-in's window is drawn by its own process (`Instance::open_editor` →
/// `sandbox::Remote::open_editor`); one without an editor there says so in its window
/// ("Its window needs In-process") and the switch beside it is the way to get one.
fn load_as(info: &PluginInfo, sample_rate: f32, in_process: bool) -> Result<Instance, host::Error> {
    let rate = f64::from(sample_rate);
    #[cfg(not(test))]
    if !in_process {
        if let Ok(program) = std::env::current_exe() {
            return host::load_sandboxed(info, rate, PLUGIN_BLOCK, &program);
        }
    }
    let _ = in_process;
    host::load(info, rate, PLUGIN_BLOCK)
}

/// Opens plug-in `plugin`'s window. A sandboxed plug-in draws it in its own process
/// (`sandbox::Remote::open_editor`); one that has **no** editor there is moved In-process —
/// visibly, once — because a missing window is worse than the trade-off, and a silent fallback
/// would lose crash protection without saying so (Q30). Returns whether the plug-in was moved.
pub fn open_editor(plugin: u32, title: &str, bypassed: bool) -> bool {
    let Some(instance) = instance(plugin) else {
        // The plug-in is loaded when the engine first plays it. Choosing it must still open a
        // window, so the request waits for the load (Q32) instead of being dropped.
        with_slot(plugin, |slot| {
            slot.pending_editor = Some((title.to_string(), bypassed));
        });
        return false;
    };
    with_slot(plugin, |slot| slot.pending_editor = None);
    if instance.has_editor() || in_process(plugin) {
        instance.open_editor(title, bypassed);
        return false;
    }
    // Its own process cannot draw the window: say which plug-in, and put it where it can.
    let Some(info) = info(plugin) else {
        return false;
    };
    set_in_process_now(&info, true);
    rack().notices.push(crate::i18n::trf(
        "{} needs In-process to show its window; it is now running in-process",
        &[&info.name],
    ));
    true
}

/// Opens the windows waiting for a plug-in that has since loaded (Q32). The load happens on its
/// own thread, so the request is opened here, on the UI thread, once the instance exists.
pub fn poll_pending_editors() {
    let ready: Vec<(u32, String, bool)> = {
        let mut rack = rack();
        let mut ready = Vec::new();
        for (index, slot) in rack.slots.iter_mut().enumerate() {
            if slot.instance.is_some() {
                if let Some((title, bypassed)) = slot.pending_editor.take() {
                    ready.push((index as u32 + 1, title, bypassed));
                }
            }
        }
        ready
    };
    for (plugin, title, bypassed) in ready {
        open_editor(plugin, &title, bypassed);
    }
}

/// Drops a window request for a plug-in the track no longer plays (Q32).
pub fn cancel_pending_editor(plugin: u32) {
    with_slot(plugin, |slot| slot.pending_editor = None);
}

/// Whether `plugin` has a window waiting for it to load (Q32's test of the request).
#[cfg(test)]
pub fn editor_pending(plugin: u32) -> bool {
    with_slot(plugin, |slot| slot.pending_editor.is_some()).unwrap_or(false)
}

/// The notices waiting for the status line (see [`open_editor`]), drained once a frame by the app.
pub fn take_notices() -> Vec<String> {
    std::mem::take(&mut rack().notices)
}

/// Records whether `info` runs inside Pro Wave, saves the choice, and puts it on the slots of
/// that plug-in that are loaded now: the next chain build starts it the new way. This is the
/// Plugin Manager's In-process switch (Q30): ticking it takes that one plug-in out of its
/// process; unticking it puts the plug-in back on the policy (sandboxed).
pub fn set_in_process_now(info: &PluginInfo, on: bool) {
    crate::plugin_products::set_in_process_asked(info, on);
    for number in slot_numbers(info) {
        set_in_process(number, on);
    }
}

/// The rack numbers of the slots that are `info` (the same format and id).
fn slot_numbers(info: &PluginInfo) -> Vec<u32> {
    rack()
        .slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.info.format == info.format && slot.info.id == info.id)
        .map(|(index, _)| index as u32 + 1)
        .collect()
}

/// Applies the Settings > Audio > Processing switch now: every loaded slot is reloaded the
/// way the new policy says (in-process inside the app, or in its own process), so the switch
/// does not wait for the project to be reopened. A slot keeps its state, so it comes back with
/// its settings.
pub fn apply_policy_now() {
    let numbers: Vec<(u32, bool)> = {
        let rack = rack();
        rack.slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                (
                    index as u32 + 1,
                    crate::plugin_products::in_process_asked(&slot.info),
                )
            })
            .collect()
    };
    for (number, inside) in numbers {
        set_in_process(number, inside);
    }
}

/// The Plugin Manager's "Sandbox all": every plug-in follows the policy again — the explicit
/// in-process choices are cleared and the loaded slots go back into their own process.
pub fn sandbox_all() {
    crate::plugin_products::clear_in_process_choices();
    // The numbers are taken before any `set_in_process` call: a `for` keeps its iterator's
    // temporaries alive for the whole loop, and that temporary is the rack's lock.
    let numbers: Vec<u32> = {
        let rack = rack();
        (1..=rack.slots.len() as u32).collect()
    };
    for number in numbers {
        set_in_process(number, false);
    }
}

/// The Plugin Manager's "In-process all": every plug-in in `catalog` is asked to run inside
/// Pro Wave, and the loaded slots follow. For a vendor whose editors are broken across many
/// plug-ins, this is one click instead of one per row.
pub fn in_process_all(catalog: &[PluginInfo]) {
    crate::plugin_products::ask_all_in_process(catalog);
    // The numbers first, for the same reason: no rack lock may be held inside the loop.
    let numbers: Vec<u32> = {
        let rack = rack();
        (1..=rack.slots.len() as u32).collect()
    };
    for number in numbers {
        let asked = with_slot(number, |slot| {
            crate::plugin_products::in_process_asked(&slot.info)
        })
        .unwrap_or(false);
        if asked {
            set_in_process(number, true);
        }
    }
}

/// Whether `plugin` runs inside Pro Wave (needed for plug-in windows), and sets that. Changing
/// it drops the loaded plug-in so the next frame loads it the new way.
pub fn in_process(plugin: u32) -> bool {
    // Slot numbers are 1-based (see `add` and `with_slot`): `get(plugin)` read the *next* slot,
    // so the plug-in window's switch showed and changed a different plug-in's state.
    with_slot(plugin, |slot| slot.in_process).unwrap_or(false)
}

pub fn set_in_process(plugin: u32, on: bool) {
    // The window belongs to the instance that made it: close it before the instance goes, or
    // the window outlives its plug-in and leaks (QC P1).
    if let Some(instance) = instance(plugin) {
        instance.close_editor();
    }
    let mut rack = rack();
    if let Some(slot) = (plugin as usize)
        .checked_sub(1)
        .and_then(|index| rack.slots.get_mut(index))
    {
        if slot.in_process != on {
            slot.in_process = on;
            // Its state is kept, so it comes back with its settings.
            slot.instance = None;
            slot.rate = 0.0;
        }
    }
}

/// How often a running plug-in's state is put aside, so that one that crashes can be loaded
/// again with nearly the settings it had.
const KEEP_STATE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);
/// How often the missing plug-ins are looked for again (see [`retry_missing`]).
const RETRY_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Whether `every` has passed since `last` last said yes; a yes starts the wait again.
fn due(last: &Mutex<Option<std::time::Instant>>, every: std::time::Duration) -> bool {
    last.lock().is_ok_and(|mut last| {
        let due = last.is_none_or(|at| at.elapsed() >= every);
        if due {
            *last = Some(std::time::Instant::now());
        }
        due
    })
}

/// Looks again at the plug-ins that were not installed: one that is installed now is loaded by
/// the engine at its next rebuild (see [`revision`]), with the state the project gave it.
pub fn retry_missing() {
    rack().retry();
}

/// Asks the refused plug-ins to try again **once**. A refused plug-in is otherwise left alone:
/// it passes the sound through and keeps its name, and the reason is on its slot. This is the
/// "explicit action" the retry waits for — a Rescan in the Plugin Manager, or a project reload
/// (which opens fresh slots anyway).
pub fn retry_refused() {
    let mut rack = rack();
    let mut again = false;
    for slot in &mut rack.slots {
        if slot.refused {
            slot.refused = false;
            slot.error = None;
            slot.attempts = 0;
            again = true;
        }
    }
    if again {
        rack.revision += 1;
        rack.wake();
    }
}

/// Whether plug-in `plugin` was tried and refused: it passes the sound through and is not tried
/// again until someone asks ([`retry_refused`]). Its reason is in [`error`].
pub fn refused(plugin: u32) -> bool {
    with_slot(plugin, |slot| slot.refused).unwrap_or(false)
}

/// How many plug-in starts run at once: Settings > Audio > Processing > Processing Threads.
static LOAD_THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(2);

/// The most plug-in starts that may run at once (1..=8).
pub fn load_threads() -> usize {
    LOAD_THREADS
        .load(std::sync::atomic::Ordering::Relaxed)
        .clamp(1, 8)
}

/// Sets how many plug-in starts may run at once.
pub fn set_load_threads(n: usize) {
    LOAD_THREADS.store(n.clamp(1, 8), std::sync::atomic::Ordering::Relaxed);
}

/// Plug-in starts in flight (for tests and the settings window).
pub fn active_loads() -> usize {
    fresh_loads(&rack())
}

/// Starts that are still within [`LOAD_TIMEOUT`], counted from an already-taken rack lock: a
/// hung thread stops counting after the timeout, so it cannot hold the whole rack's loading
/// behind it. Takes the rack it is called with, because the caller already holds it.
fn fresh_loads(rack: &Rack) -> usize {
    rack.slots
        .iter()
        .filter(|slot| {
            slot.loading
                .is_some_and(|started| started.elapsed() < LOAD_TIMEOUT)
        })
        .count()
}

/// Where the load guard goes: `<config>/prowave/loading_plugin.txt`, the same folder as the
/// recent list.
fn load_guard_file() -> Option<std::path::PathBuf> {
    Some(crate::recent_files::config_dir()?.join("loading_plugin.txt"))
}

/// Names the plug-in being made in-process. A process that dies here leaves the file behind,
/// and [`recover_load_guard`] turns it into "sandbox this one" on the next start.
fn write_load_guard(info: &PluginInfo) {
    let Some(path) = load_guard_file() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("{}\t{}\n", format_tag(info.format), info.id));
}

fn clear_load_guard() {
    if let Some(path) = load_guard_file() {
        let _ = std::fs::remove_file(path);
    }
}

/// Reads the load guard at startup: a plug-in named there killed the previous run while it was
/// being made in-process, so it is put back on the sandbox and never tried that way again
/// until the user asks. Returns what to tell the user (nothing when the last run was clean).
pub fn recover_load_guard() -> Option<String> {
    let path = load_guard_file()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let (tag, id) = text.trim().split_once('\t')?;
    let format = match tag {
        "CLAP" => Format::Clap,
        "VST3" => Format::Vst3,
        "AU" => Format::AudioUnit,
        _ => return None,
    };
    let info = PluginInfo {
        format,
        id: id.to_string(),
        name: id.to_string(),
        vendor: String::new(),
        path: std::path::PathBuf::new(),
        instrument: false,
    };
    crate::plugin_products::force_sandbox(&info);
    Some(crate::i18n::trf(
        "The plug-in that was loading ({}) ended the last run; it now runs in its own process.",
        &[&id],
    ))
}

/// The guard's four-letter format tag (the same text `plugin_products` keys its lines with).
fn format_tag(format: Format) -> &'static str {
    match format {
        Format::Clap => "CLAP",
        Format::Vst3 => "VST3",
        Format::AudioUnit => "AU",
    }
}

/// Starts loading the project's plug-ins in the background, so the rack is ready when playback
/// reaches them. Only **sandboxed** ones start here: an in-process load would hold the frame,
/// and those are made when a chain asks for them (which is the point of that switch). Called
/// from the frame loop while [`pending`] is above zero, at most ten times a second.
pub fn preload(sample_rate: f32) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
        let now = std::time::Instant::now();
        if last.is_some_and(|at| now.duration_since(at) < std::time::Duration::from_millis(100)) {
            return;
        }
        *last = Some(now);
    }
    let rate = if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        48_000.0
    };
    let numbers: Vec<u32> = {
        let rack = rack();
        rack.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| {
                !slot.in_process
                    && slot.instance.is_none()
                    && !slot.disabled
                    && slot.error.is_none()
                    && slot.loading.is_none()
            })
            .map(|(index, _)| index as u32 + 1)
            .collect()
    };
    for number in numbers {
        let _ = processor(number, rate);
    }
}

/// How many rack slots still have to load (not ready, not disabled, not failed, not started).
pub fn pending() -> usize {
    let rack = rack();
    rack.slots
        .iter()
        .filter(|slot| {
            slot.instance.is_none()
                && !slot.disabled
                && slot.error.is_none()
                && slot.loading.is_none()
        })
        .count()
}

/// One plug-in in the rack, as the Plug-in Status window shows it.
#[derive(Clone, Debug)]
pub struct SlotStatus {
    /// The number the project's inserts use.
    pub plugin: u32,
    pub name: String,
    pub vendor: String,
    pub format: crate::hosted_plugins::Format,
    pub instrument: bool,
    pub in_process: bool,
    pub loaded: bool,
    pub loading: bool,
    pub disabled: bool,
    pub attempts: u32,
    pub error: Option<String>,
    /// `Some(true)` the saved state was accepted, `Some(false)` refused, `None` no state.
    pub state_applied: Option<bool>,
}

/// Every plug-in in the rack, in slot order (the Plug-in Status window).
pub fn status() -> Vec<SlotStatus> {
    let rack = rack();
    rack.slots
        .iter()
        .enumerate()
        .map(|(i, slot)| SlotStatus {
            plugin: i as u32 + 1,
            name: slot.info.name.clone(),
            vendor: slot.info.vendor.clone(),
            format: slot.info.format,
            instrument: slot.info.instrument,
            in_process: slot.in_process,
            loaded: slot.instance.is_some(),
            loading: slot.loading.is_some(),
            disabled: slot.disabled,
            attempts: slot.attempts,
            error: slot.error.clone(),
            state_applied: slot.state_applied,
        })
        .collect()
}

/// Whether a start of plug-in `plugin` is still in flight: its thread has not finished, so it is
/// still running (and may be using a CPU core) although the slot already says it did not start.
pub fn loading(plugin: u32) -> bool {
    with_slot(plugin, |slot| slot.loading.is_some()).unwrap_or(false)
}

/// The plug-ins whose own process has ended, once each, for the notice the app shows: a plug-in
/// that crashed must be **named** where the user can see it — a session died from one whose
/// window was never opened (Q19). The slot keeps its place and passes the sound through; it is
/// reported here, not removed.
pub fn take_crashed() -> Vec<String> {
    let mut rack = rack();
    let fresh = fresh_crashes(&rack.slots, &rack.reported_crashes, |slot| {
        slot.instance.as_ref().is_some_and(Instance::crashed)
    });
    let mut names = Vec::with_capacity(fresh.len());
    for (number, name) in fresh {
        rack.reported_crashes.push(number);
        names.push(name);
    }
    names
}

/// The crashes that have not been reported yet: each slot's number (the rack's number for the
/// plug-in) and its name. Split out so "reported once" is testable without a plug-in that really
/// dies.
fn fresh_crashes(
    slots: &[Slot],
    reported: &[u32],
    crashed: impl Fn(&Slot) -> bool,
) -> Vec<(u32, String)> {
    slots
        .iter()
        .enumerate()
        .map(|(index, slot)| (index as u32 + 1, slot))
        .filter(|(number, slot)| !reported.contains(number) && crashed(slot))
        .map(|(number, slot)| (number, slot.info.name.clone()))
        .collect()
}

/// Counts the slots that became loadable again. The engine compares it with the last value it
/// built its chains for, and rebuilds the strips that use hosted plug-ins when it changed.
pub fn revision() -> u64 {
    rack().revision
}

/// Whether plug-in `plugin` is in use but not installed here: the scan has finished, it is not
/// in the catalog nor at its file, and it could not be loaded. It keeps its slot and passes the
/// sound through.
pub fn missing(plugin: u32) -> bool {
    let rack = rack();
    (plugin as usize)
        .checked_sub(1)
        .and_then(|index| rack.slots.get(index))
        .is_some_and(|slot| rack.is_missing(slot))
}

/// The frame to ask for a new picture when the catalog changes during the scan. The app gives
/// it once at start.
pub fn set_repaint(ctx: &egui::Context) {
    rack().repaint = Some(ctx.clone());
}

/// Once a frame, on the UI thread: the main-thread work the loaded plug-ins asked for, and now
/// and then a copy of their state.
pub fn idle() {
    static LAST_KEPT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static LAST_RETRY: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if due(&LAST_RETRY, RETRY_EVERY) {
        retry_missing();
    }
    let instances: Vec<(usize, Instance)> = rack()
        .slots
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| Some((i, slot.instance.clone()?)))
        .collect();
    for (_, instance) in &instances {
        instance.idle();
    }
    if due(&LAST_KEPT, KEEP_STATE_EVERY) {
        // Asked without the rack's lock held: the answer comes from another process.
        for (index, instance) in instances {
            if let Some(state) = instance.save_state() {
                if let Some(slot) = rack().slots.get_mut(index) {
                    slot.saved = Some(state);
                }
            }
        }
    }
}

/// Whether plug-in `plugin`'s process ended on its own: it crashed while it was loaded.
pub fn crashed(plugin: u32) -> bool {
    with_slot(plugin, |slot| {
        slot.instance.as_ref().is_some_and(Instance::crashed)
    })
    .unwrap_or(false)
}

/// A new place in the rack for the plug-in of `plugin`, with the state last put aside for it:
/// the number to put in the `Insert` instead, which makes the engine load it afresh. This is
/// how a plug-in that crashed is started again.
pub fn again(plugin: u32) -> Option<u32> {
    let (info, saved) = with_slot(plugin, |slot| (slot.info.clone(), slot.saved.clone()))?;
    Some(add(&info, saved))
}

/// The number of parameters of plug-in `plugin` (none before it is loaded).
pub fn param_count(plugin: u32) -> usize {
    instance(plugin).map_or(0, |i| i.params().len())
}

/// The Audio Unit parameter id at `index` of plug-in `plugin`: the id the plug-in itself
/// handed out, which is what a Logic project stores for plug-in automation. `None` before the
/// plug-in is loaded, for a format without ids, and for a sandboxed instance.
pub fn param_id(plugin: u32, index: usize) -> Option<u32> {
    instance(plugin).and_then(|i| i.param_id(index))
}

/// The name of parameter `index` of plug-in `plugin` ("?" when there is none).
pub fn param_name(plugin: u32, index: usize) -> String {
    instance(plugin)
        .and_then(|i| i.params().get(index).map(|p| p.name.clone()))
        .unwrap_or_else(|| "?".to_string())
}

/// The position (0..=1) of parameter `index` of plug-in `plugin`.
pub fn param(plugin: u32, index: usize) -> f32 {
    instance(plugin).map_or(0.0, |i| i.param(index))
}

/// Parameter `index` as the plug-in holds it *now* — for meter parameters, which only the
/// plug-in changes (gain reduction, level).
pub fn param_live(plugin: u32, index: usize) -> f32 {
    instance(plugin).map_or(0.0, |i| i.read_param(index))
}

/// Moves parameter `index` of plug-in `plugin` to position `norm` (0..=1).
pub fn set_param(plugin: u32, index: usize, norm: f32) {
    if let Some(instance) = instance(plugin) {
        instance.set_param(index, norm);
    }
}

/// The plug-ins in use that are loaded, for the Plug-in Manager: name, format, delay in
/// samples.
pub fn loaded() -> Vec<(String, Format, usize)> {
    rack()
        .slots
        .iter()
        .filter_map(|slot| {
            let instance = slot.instance.as_ref()?;
            Some((
                slot.info.name.clone(),
                slot.info.format,
                PLUGIN_BLOCK + instance.latency_samples(),
            ))
        })
        .collect()
}

/// Whether `info` can only run as Intel on this Mac. True for a CLAP or VST3 file whose binary
/// is x86_64 with no arm64 slice — it refuses to load on Apple silicon, and the menus and the
/// Plugin Manager say so instead of leaving it to a failed load. Audio Units are not marked:
/// their catalog entries carry no file, and a plug-in is never labelled on a guess.
pub fn is_intel_only(info: &PluginInfo) -> bool {
    rack().intel_only.contains(&(info.format, info.id.clone()))
}

/// `info` marked Intel-only, for the tests (the scan is what marks a real one).
#[cfg(test)]
pub fn mark_intel_only_for_tests(info: &PluginInfo) {
    rack().intel_only.insert((info.format, info.id.clone()));
}

/// The installed plug-ins found so far, sorted by vendor and name.
pub fn catalog() -> Vec<PluginInfo> {
    rack().catalog.clone()
}

/// The catalog for a project import that has to match the plug-ins a project names *now*. The
/// background scan may not have published the system's Audio Units yet (a project can be
/// opened in the first second after start, and in tests there is no app scan at all); listing
/// the system's AUs runs no plug-in code, so it is done here rather than leaving the import
/// without a single AU to match against. A catalog that already has Audio Units is used as is.
pub fn catalog_for_import() -> Vec<PluginInfo> {
    let mut catalog = catalog();
    if !catalog.iter().any(|info| info.format == Format::AudioUnit) {
        catalog.extend(host::scan_audio_units());
        sort(&mut catalog);
    }
    catalog
}

/// Fills the catalog as if the menu tests' computer had these plug-ins installed, and holds a
/// lock until the returned guard drops so two menu tests cannot overwrite each other's catalog.
/// Only the tests that drive the plug-in menus with a real third-party list call this; no other
/// test depends on the catalog being empty.
#[cfg(test)]
pub fn install_catalog_for_menu_tests(
    catalog: Vec<PluginInfo>,
) -> std::sync::MutexGuard<'static, ()> {
    static MENU_TESTS: Mutex<()> = Mutex::new(());
    let guard = MENU_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut rack = rack();
    rack.catalog = catalog;
    sort(&mut rack.catalog);
    rack.scan = Scan::Done;
    // The Intel-only table belongs to the previous test's catalog: a test starts with none.
    rack.intel_only.clear();
    rack.au_intel.clear();
    drop(rack);
    guard
}

/// The `--layout-shots` scenes need a plug-in menu with many entries on any machine: this puts
/// four dozen stand-ins for third-party plug-ins at the end of the catalog (only a shot scene
/// calls it). The scan's own rebuilds keep them, so a picture taken a few frames after the scene
/// ran is stable.
pub fn install_shot_catalog() {
    let mut catalog = Vec::new();
    let mut add = |format: Format, vendor: &str, name: &str, instrument: bool| {
        catalog.push(PluginInfo {
            format,
            id: format!("org.shot.{name}").to_lowercase().replace(' ', "-"),
            name: name.to_string(),
            vendor: vendor.to_string(),
            path: std::path::PathBuf::from("/plug-ins/shot.plugin"),
            instrument,
        });
    };
    for n in 1..=12 {
        add(
            Format::AudioUnit,
            "Eventide",
            &format!("H9 Algorithm {n:02}"),
            false,
        );
        add(
            Format::Clap,
            "FabFilter-ish Audio",
            &format!("Pro-Test {n:02}"),
            false,
        );
        add(
            Format::Vst3,
            "Zeta Sound",
            &format!("Zeta Space {n:02}"),
            false,
        );
    }
    for n in 1..=8 {
        add(
            Format::AudioUnit,
            "Zeta Instruments",
            &format!("Zeta Pad {n:02}"),
            true,
        );
    }
    let mut rack = rack();
    rack.shot_catalog = catalog;
    rack.rebuild();
    rack.scan = Scan::Done;
}

pub fn scan_status() -> Scan {
    rack().scan
}

/// The catalog entry of a plug-in a project file names: the same format and id.
pub fn find(format: Format, id: &str) -> Option<PluginInfo> {
    rack()
        .catalog
        .iter()
        .find(|info| info.format == format && info.id == id)
        .cloned()
}

fn sort(catalog: &mut [PluginInfo]) {
    catalog.sort_by_cached_key(|info| {
        (
            info.vendor.to_lowercase(),
            info.name.to_lowercase(),
            info.format.name(),
        )
    });
}

/// Whether the binary at `path` can only run as Intel (an x86_64 slice and no arm64 one). The
/// reader is the host's, so the Audio Unit side (which resolves a component to its bundle) and
/// this side (which has the file path already) agree on one implementation.
fn intel_only(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return host::arch::intel_only(path);
    #[cfg(not(target_os = "macos"))]
    { let _ = path; false }
}

/// One line of the scan's output and of the cache: tabs and line ends in a name become spaces.
fn field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

fn plugin_line(info: &PluginInfo, intel: bool) -> String {
    let mut line = format!(
        "plugin\t{}\t{}\t{}\t{}",
        field(&info.id),
        field(&info.name),
        field(&info.vendor),
        if info.instrument {
            "instrument"
        } else {
            "effect"
        }
    );
    if intel {
        line.push_str("\tintel");
    }
    line
}

fn parse_plugin_line(line: &str, format: Format, path: &Path) -> Option<ScannedPlugin> {
    let mut parts = line.split('\t');
    if parts.next() != Some("plugin") {
        return None;
    }
    let info = PluginInfo {
        format,
        id: parts.next()?.to_string(),
        name: parts.next()?.to_string(),
        vendor: parts.next().unwrap_or_default().to_string(),
        path: path.to_path_buf(),
        // Our DAW: older caches have no fifth field (all effects then).
        instrument: parts.next() == Some("instrument"),
    };
    // Older caches have no sixth field: nothing is Intel-only until a scan says so.
    Some(ScannedPlugin {
        info,
        intel: parts.next() == Some("intel"),
    })
}

/// The scanning child process: when the arguments are `--scan-plugin <format> <path>`, lists
/// that file's plug-ins on standard output and returns true (the caller then exits).
pub fn run_scan_if_requested(args: &[std::ffi::OsString]) -> bool {
    let Some(at) = args.iter().position(|a| a == SCAN_ARG) else {
        return false;
    };
    let format = args
        .get(at + 1)
        .and_then(|f| Format::from_name(&f.to_string_lossy()));
    if let (Some(format), Some(path)) = (format, args.get(at + 2)) {
        match host::scan_file(format, Path::new(path)) {
            Ok(found) => {
                // One read of the file's binary: every plug-in in a file has the same arches.
                let intel = intel_only(Path::new(path));
                for info in &found {
                    println!("{}", plugin_line(info, intel));
                }
                println!("done");
            }
            Err(error) => eprintln!("{error}"),
        }
    }
    true
}

#[cfg(not(test))]
/// When `path` was last changed, in seconds (0 when unknown), to tell a new version of a
/// plug-in from the one in the cache. A bundle is a folder: its program is what changes.
fn stamp(path: &Path) -> u64 {
    let of = |p: &Path| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs())
    };
    let inner = path.join("Contents");
    of(path).max(if inner.is_dir() { of(&inner) } else { 0 })
}

/// One plug-in a scan found, and whether its file is Intel-only.
#[derive(Clone, Debug, PartialEq)]
struct ScannedPlugin {
    info: PluginInfo,
    intel: bool,
}

/// One scanned file as the cache keeps it.
#[derive(Clone, Debug, PartialEq)]
struct Scanned {
    format: Format,
    path: PathBuf,
    stamp: u64,
    plugins: Vec<ScannedPlugin>,
}

/// A plug-in file on disk now, with the stamp that tells whether it changed.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    format: Format,
    path: PathBuf,
    stamp: u64,
}

/// What a scan does with the cache and the files on disk: the files to list anew (the new ones,
/// and those whose stamp changed, or all of them for a rescan) and the cached files that are gone.
#[derive(Debug, Default, PartialEq)]
struct Plan {
    scan: Vec<Found>,
    forget: Vec<(Format, PathBuf)>,
}

fn plan(known: &[Scanned], on_disk: &[Found], rescan_all: bool) -> Plan {
    let scan = on_disk
        .iter()
        .filter(|f| {
            rescan_all
                || !known
                    .iter()
                    .any(|k| k.format == f.format && k.path == f.path && k.stamp == f.stamp)
        })
        .cloned()
        .collect();
    let forget = known
        .iter()
        .filter(|k| {
            !on_disk
                .iter()
                .any(|f| f.format == k.format && f.path == k.path)
        })
        .map(|k| (k.format, k.path.clone()))
        .collect();
    Plan { scan, forget }
}

fn cache_text(files: &[Scanned], au_intel: &std::collections::BTreeSet<String>) -> String {
    let mut out = String::new();
    for file in files {
        out.push_str(&format!(
            "file\t{}\t{}\t{}\n",
            file.format.name(),
            file.stamp,
            field(&file.path.to_string_lossy())
        ));
        for plugin in &file.plugins {
            out.push_str(&plugin_line(&plugin.info, plugin.intel));
            out.push('\n');
        }
    }
    for id in au_intel {
        out.push_str(&format!("au_intel\t{}\n", field(id)));
    }
    out
}

/// The cache: the scanned files, and the Audio Units that are Intel-only.
#[derive(Default)]
struct Cache {
    files: Vec<Scanned>,
    au_intel: std::collections::BTreeSet<String>,
}

fn parse_cache(text: &str) -> Cache {
    let mut cache = Cache::default();
    let files = &mut cache.files;
    for line in text.lines() {
        let mut parts = line.split('\t');
        if parts.next() == Some("file") {
            let format = parts.next().and_then(Format::from_name);
            let stamp = parts.next().and_then(|s| s.parse().ok());
            if let (Some(format), Some(stamp), Some(path)) = (format, stamp, parts.next()) {
                files.push(Scanned {
                    format,
                    path: PathBuf::from(path),
                    stamp,
                    plugins: Vec::new(),
                });
            }
        } else if let Some(id) = line.strip_prefix("au_intel\t") {
            if !id.is_empty() {
                cache.au_intel.insert(id.to_string());
            }
        } else if let Some(file) = files.last_mut() {
            if let Some(plugin) = parse_plugin_line(line, file.format, &file.path) {
                file.plugins.push(plugin);
            }
        }
    }
    cache
}

#[cfg(not(test))]
fn cache_file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("plugins.txt"))
}

/// The cache of the last scan, as far as it reads. Tests never touch the configuration folder.
#[cfg(not(test))]
fn read_cache() -> Cache {
    cache_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| parse_cache(&text))
        .unwrap_or_default()
}

#[cfg(test)]
fn read_cache() -> Cache {
    Cache::default()
}

/// The CLAP and VST3 files on disk now, with their stamps. Audio Units are not files.
#[cfg(not(test))]
fn on_disk_files() -> Vec<Found> {
    [Format::Clap, Format::Vst3]
        .into_iter()
        .flat_map(|format| {
            host::installed(format).into_iter().map(move |path| Found {
                format,
                stamp: stamp(&path),
                path,
            })
        })
        .collect()
}

/// Lists one file's plug-ins in a child process. A crash, a refusal or a file that takes
/// longer than [`SCAN_TIMEOUT`] gives no plug-ins.
#[cfg(not(test))]
fn scan_in_child(format: Format, path: &Path) -> Vec<ScannedPlugin> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let child = Command::new(exe)
        .arg(SCAN_ARG)
        .arg(format.name())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Vec::new();
    };
    // The output is read on its own thread so a chatty plug-in cannot fill the pipe and stall.
    let reader = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = out.read_to_string(&mut text);
            text
        })
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < SCAN_TIMEOUT => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                tracing::warn!(file = %path.display(), "plug-in scan timed out");
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    let text = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    // Without the last line the child did not finish: what it listed is not trusted.
    if !text.lines().any(|line| line == "done") {
        tracing::warn!(file = %path.display(), "plug-in scan failed");
        return Vec::new();
    }
    text.lines()
        .filter_map(|line| parse_plugin_line(line, format, path))
        .collect()
}

/// Starts the scan of the installed plug-ins on a background thread, unless one runs or (without
/// `again`) one has finished. Without `again` the cache of the last run is read here first, so
/// the menus list its plug-ins at once. With `again`, every file is scanned anew (the Plug-in
/// Manager's Rescan), and the catalog stays as it is until each file is done.
pub fn scan(again: bool) {
    {
        let mut rack = rack();
        match rack.scan {
            Scan::Running(..) => return,
            Scan::Done if !again => return,
            _ => rack.scan = Scan::Running(0, 0),
        }
    }
    if again {
        // The Plugin Manager's Rescan is the explicit ask: a plug-in that was refused gets one
        // more try (a plug-in installed since, or one that has been fixed).
        retry_refused();
    }
    if !again {
        // The cache is small, so reading it here is quick. A file that is gone is left out now.
        let mut cached = read_cache();
        cached.files.retain(|f| f.path.exists());
        let mut rack = rack();
        rack.files = cached.files;
        // The Intel-only Audio Units are known before the scan runs again.
        rack.au_intel = cached.au_intel;
        rack.rebuild();
    }
    // Tests have no app program to run as the scanning child; they see an empty catalog.
    #[cfg(test)]
    {
        rack().scan = Scan::Done;
    }
    #[cfg(not(test))]
    std::thread::spawn(move || run_scan(again));
}

/// The scan on its thread: the plug-in files on disk that are new or changed since the cache was
/// written are listed in child processes, and the catalog follows as each one is done. The
/// cache is written at the end, without the files that are gone.
#[cfg(not(test))]
fn run_scan(again: bool) {
    let found = on_disk_files();
    let known = rack().files.clone();
    let plan = plan(&known, &found, again);
    // Audio Units come from the system's own list: no plug-in code runs. Which of them can only
    // run as Intel comes from each component's bundle (host::intel_only_audio_units, read in
    // process: measured at ~0.6 s for 1,008 components, where `plutil` over the same took 4.86 s).
    let audio_units = host::scan_audio_units();
    let au_intel: std::collections::BTreeSet<String> = host::intel_only_audio_units()
        .into_iter()
        .filter(|(_, intel)| *intel)
        .map(|(id, _)| id)
        .collect();
    {
        let mut rack = rack();
        rack.audio_units = audio_units;
        rack.au_intel = au_intel;
        rack.files
            .retain(|f| !plan.forget.contains(&(f.format, f.path.clone())));
        rack.rebuild();
    }
    let total = plan.scan.len();
    for (done, file) in plan.scan.into_iter().enumerate() {
        // Listed outside the rack's lock: a child process can take a while.
        let plugins = scan_in_child(file.format, &file.path);
        let entry = Scanned {
            format: file.format,
            path: file.path,
            stamp: file.stamp,
            plugins,
        };
        let mut rack = rack();
        match rack
            .files
            .iter()
            .position(|f| f.format == entry.format && f.path == entry.path)
        {
            Some(at) => rack.files[at] = entry,
            None => rack.files.push(entry),
        }
        rack.rebuild();
        rack.scan = Scan::Running(done + 1, total);
    }
    let files = rack().files.clone();
    let au_intel = rack().au_intel.clone();
    if let Some(file) = cache_file() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, cache_text(&files, &au_intel));
    }
    let mut rack = rack();
    rack.scan = Scan::Done;
    // A plug-in that was missing may be installed now, and the menus show the final list.
    rack.retry();
    rack.wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serialises the tests that put a refused plug-in in the shared rack: [`retry_refused`] is a
    /// whole-rack ask, so one test must not clear another's slot.
    fn slot_tests() -> std::sync::MutexGuard<'static, ()> {
        test_lock()
    }

    /// How many times a load was attempted for `plugin`, wherever its slot is in the shared rack.
    fn attempts(plugin: u32) -> u32 {
        with_slot(plugin, |slot| slot.attempts).unwrap_or(0)
    }

    fn info(name: &str) -> PluginInfo {
        PluginInfo {
            format: Format::Clap,
            id: format!("org.test.{name}"),
            name: name.to_string(),
            vendor: "Test\tVendor".to_string(),
            path: PathBuf::from("/plug-ins/test.clap"),
            instrument: false,
        }
    }

    /// A start whose thread hangs must stop counting once its timeout has passed: counting it
    /// forever let two hung plug-ins block every other plug-in in a project from loading, so
    /// the whole rack passed the sound through (the "nothing processes" report).
    #[test]
    fn a_hung_load_does_not_hold_the_rack_behind_it() {
        let _guard = slot_tests();
        let hung = |name: &str| {
            let plugin = add(&info(name), None);
            with_slot(plugin, |slot| {
                slot.loading =
                    Some(std::time::Instant::now() - LOAD_TIMEOUT - std::time::Duration::from_secs(1));
            });
            plugin
        };
        let (a, b) = (hung("Hung A"), hung("Hung B"));
        assert_eq!(
            active_loads(),
            0,
            "both are past the timeout, so neither holds a start"
        );
        let fresh = add(&info("Fresh"), None);
        with_slot(fresh, |slot| slot.loading = Some(std::time::Instant::now()));
        assert_eq!(active_loads(), 1, "a start inside the timeout counts");
        // The hung slots are not forgotten: they still say they did not start.
        with_slot(a, |slot| slot.error = Some("did not start in time".into()));
        with_slot(b, |slot| slot.error = Some("did not start in time".into()));
        assert_eq!(active_loads(), 1);
    }

    #[test]
    fn the_cache_reads_back_what_it_wrote() {
        let files = vec![
            Scanned {
                format: Format::Clap,
                path: PathBuf::from("/plug-ins/test.clap"),
                stamp: 42,
                plugins: vec![
                    ScannedPlugin {
                        info: info("One"),
                        intel: true,
                    },
                    ScannedPlugin {
                        info: info("Two"),
                        intel: false,
                    },
                ],
            },
            Scanned {
                format: Format::Vst3,
                path: PathBuf::from("/plug-ins/broken.vst3"),
                stamp: 7,
                plugins: Vec::new(),
            },
        ];
        let read = parse_cache(&cache_text(&files, &std::collections::BTreeSet::new()));
        assert_eq!(read.files.len(), 2);
        assert!(read.au_intel.is_empty(), "no Audio Units in this cache");
        let read = &read.files;
        assert_eq!(read[0].plugins.len(), 2);
        assert_eq!(read[0].plugins[1].info.name, "Two");
        assert_eq!(
            read[0].plugins[0].info.vendor, "Test Vendor",
            "a tab becomes a space"
        );
        assert_eq!(read[0].plugins[0].info.path, files[0].path);
        assert_eq!((read[1].format, read[1].stamp), (Format::Vst3, 7));
        assert!(read[1].plugins.is_empty(), "a file that failed stays known");
    }

    #[test]
    fn a_damaged_cache_is_read_as_far_as_it_makes_sense() {
        let read = parse_cache("plugin\tlost\tLost\n\nfile\tNo Format\t1\t/x\nfile\tCLAP\tx\t/y\n");
        assert!(read.files.is_empty());
    }

    #[test]
    fn a_plugin_that_is_not_installed_passes_the_sound_and_keeps_its_state() {
        let _slot_tests = slot_tests();
        let mut missing = info("Missing");
        missing.path = PathBuf::from("/nonexistent/missing.clap");
        let plugin = add(&missing, Some(vec![1, 2, 3]));
        assert_eq!(name(plugin), "Missing");
        let mut fx = fx(plugin, false, 48_000.0);
        // Without its plug-in the slot passes the sound, as late as a loaded one (a background
        // slot renders ahead: two blocks).
        let last = (0..=2 * PLUGIN_BLOCK).map(|_| fx.process(0.5, -0.5)).last();
        assert_eq!(last, Some((0.5, -0.5)));
        assert_eq!(fx.latency_samples(), prowave_engine::slot_delay(PLUGIN_BLOCK));
        assert!(error(plugin).is_some());
        assert!(instance(plugin).is_none());
        assert_eq!(
            state(plugin),
            Some(vec![1, 2, 3]),
            "saving keeps what was loaded"
        );
        assert_eq!(latency_samples(plugin), prowave_engine::slot_delay(PLUGIN_BLOCK));
    }

    /// The CLAP fixture this repository builds (`prowave_plugin_host::test_fixture_path`), or
    /// `None` on a build without a C compiler: the test then has no real plug-in to unload.
    fn real_plug_in() -> Option<PluginInfo> {
        let path = prowave_plugin_host::test_fixture_path()?;
        let found = prowave_plugin_host::scan_file(Format::Clap, std::path::Path::new(path)).ok()?;
        found.into_iter().next()
    }

    #[test]
    fn a_disabled_plug_in_leaves_memory_and_comes_back_with_its_settings() {
        let _slot_tests = slot_tests();
        let Some(fixture) = real_plug_in() else {
            return;
        };
        let plugin = add(&fixture, None);
        // The engine asks for it while building a chain: in tests that loads it here.
        let loaded = fx(plugin, false, 48_000.0);
        assert!(is_loaded(plugin), "the fixture loaded");
        assert!(loaded.latency_samples() > 0);
        let kept = state(plugin);
        assert!(kept.as_ref().is_some_and(|s| !s.is_empty()), "it has a state");

        // Q17: disabling drops the instance (the memory goes back) and keeps the settings.
        assert!(disable(plugin));
        assert!(is_disabled(plugin));
        assert!(!is_loaded(plugin), "the instance is gone");
        assert_eq!(state(plugin), kept, "what the plug-in was is kept");
        // Asking for it while it is disabled starts nothing, whoever asks.
        let passthrough = fx(plugin, false, 48_000.0);
        assert!(!is_loaded(plugin), "a disabled plug-in is not loaded by a chain build");
        assert_eq!(passthrough.latency_samples(), prowave_engine::slot_delay(PLUGIN_BLOCK), "a pass-through");

        // Enabling it lets the next chain build load it again, with the state it had.
        assert!(enable(plugin));
        assert!(!is_disabled(plugin));
        let _ = fx(plugin, false, 48_000.0);
        assert!(is_loaded(plugin), "enabled, it loads again");
        assert_eq!(state(plugin), kept, "with the settings it had");
    }

    #[test]
    fn disable_and_enable_ignore_a_number_the_rack_does_not_have() {
        assert!(!disable(0));
        assert!(!disable(u32::MAX));
        assert!(!enable(0));
        assert!(!is_loaded(0));
        assert!(!is_disabled(0));
    }

    #[test]
    fn an_unknown_number_is_a_plain_plug_in() {
        assert_eq!(name(0), "Plug-in");
        assert_eq!(name(u32::MAX), "Plug-in");
        assert!(info_of_none());
    }

    fn info_of_none() -> bool {
        super::info(u32::MAX).is_none() && state(0).is_none()
    }

    fn found(format: Format, path: &str, stamp: u64) -> Found {
        Found {
            format,
            path: PathBuf::from(path),
            stamp,
        }
    }

    fn cached(format: Format, path: &str, stamp: u64, plugins: Vec<PluginInfo>) -> Scanned {
        Scanned {
            format,
            path: PathBuf::from(path),
            stamp,
            plugins: plugins
                .into_iter()
                .map(|info| ScannedPlugin { info, intel: false })
                .collect(),
        }
    }

    /// A rack as the app has it after a scan: the given slots and the catalog they are built from.
    fn rack_with(slots: Vec<Slot>, catalog: Vec<PluginInfo>) -> Rack {
        Rack {
            slots,
            catalog,
            scan: Scan::Done,
            ..Rack::default()
        }
    }

    fn slot_for(info: PluginInfo, error: Option<&str>) -> Slot {
        Slot {
            info,
            name: "Test",
            instance: None,
            rate: 0.0,
            loading: None,
            disabled: false,
            state_applied: None,
            saved: Some(vec![9]),
            error: error.map(str::to_string),
            pending_editor: None,
            refused: error.is_some(),
            attempts: 0,
            checked: None,
            in_process: true,
        }
    }



    /// A plug-in whose start never finishes (`All Angels C#min`, Purity) must not hold the
    /// frame: the slot passes the sound through while it starts, and after the timeout it says
    /// the plug-in did not start, with the plug-in's name on the slot.
    #[test]
    fn a_start_that_never_finishes_is_reported_instead_of_waited_for() {
        let _slot_tests = slot_tests();
        let mut slow = info("Purity");
        slow.path = PathBuf::from("/nonexistent/purity.component");
        let plugin = add(&slow, None);
        // As if its start had been in flight since before the timeout.
        with_slot(plugin, |slot| {
            slot.loading = Some(std::time::Instant::now() - LOAD_TIMEOUT - std::time::Duration::from_secs(1));
        });
        let mut fx = fx(plugin, false, 48_000.0);
        // Passes the sound through, as late as an unloaded plug-in.
        let last = (0..=2 * PLUGIN_BLOCK).map(|_| fx.process(0.25, -0.25)).last();
        assert_eq!(last, Some((0.25, -0.25)));
        assert!(refused(plugin), "the slot says the plug-in did not start");
        let reason = error(plugin).unwrap_or_default();
        assert!(
            reason.contains("did not start"),
            "the reason names the timeout: {reason:?}"
        );
        assert_eq!(
            name(plugin),
            "Purity",
            "and the slot still says which plug-in it is"
        );
    }



    /// The Intel-only flag rides the scan line and the cache: a plug-in whose file is x86_64
    /// with no arm64 slice is the one that refuses to load on his M1 (his TH5/TH8), and the
    /// menus must not have to guess it again after a restart.
    #[test]
    fn the_intel_only_flag_rides_the_scan_line_and_the_cache() {
        let native = info("Native");
        let mut intel = info("IntelOnly");
        intel.format = Format::Vst3;
        intel.path = PathBuf::from("/plug-ins/intel.vst3");
        let file = Scanned {
            format: Format::Vst3,
            path: PathBuf::from("/plug-ins/intel.vst3"),
            stamp: 5,
            plugins: vec![
                ScannedPlugin {
                    info: intel.clone(),
                    intel: true,
                },
                ScannedPlugin {
                    info: native.clone(),
                    intel: false,
                },
            ],
        };
        let text = cache_text(std::slice::from_ref(&file), &std::collections::BTreeSet::new());
        assert!(
            text.contains("\tintel"),
            "the line says it: {text:?}"
        );
        let read = parse_cache(&text);
        assert!(read.files[0].plugins[0].intel, "and it reads back");
        assert!(!read.files[0].plugins[1].intel);
        // A cache from before this change has no sixth field: nothing is marked.
        let old = parse_cache("file\tVST3\t5\t/plug-ins/intel.vst3\nplugin\ta\tA\tV\teffect\n");
        assert_eq!(old.files.len(), 1);
        assert!(!old.files[0].plugins[0].intel, "an old cache marks nothing");
    }

    /// The reader behind the mark: an Intel-only binary is marked, a universal or arm64 one is
    /// not, and an unreadable file is not guessed at.
    #[test]
    fn the_mach_o_reader_marks_only_intel_only_binaries() {
        let dir = std::env::temp_dir().join(format!("prowave-arch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let thin_x86 = {
            let mut v = vec![0xcf, 0xfa, 0xed, 0xfe];
            v.extend(0x0100_0007u32.to_le_bytes());
            v
        };
        let thin_arm = {
            let mut v = vec![0xcf, 0xfa, 0xed, 0xfe];
            v.extend(0x0100_000cu32.to_le_bytes());
            v
        };
        let fat = |cpus: &[u32]| {
            let mut v = 0xcafe_babeu32.to_be_bytes().to_vec();
            v.extend((cpus.len() as u32).to_be_bytes());
            for cpu in cpus {
                v.extend(cpu.to_be_bytes());
                v.extend(0u32.to_be_bytes());
                v.extend(0u32.to_be_bytes());
                v.extend(0u32.to_be_bytes());
                v.extend(0u32.to_be_bytes());
            }
            v
        };
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        assert!(intel_only(&write("intel", &thin_x86)), "x86_64 only");
        assert!(!intel_only(&write("native", &thin_arm)), "arm64 only");
        assert!(
            !intel_only(&write("universal", &fat(&[0x0100_0007, 0x0100_000c]))),
            "universal runs natively"
        );
        assert!(
            intel_only(&write("two-intel", &fat(&[0x0100_0007, 0x0100_0007]))),
            "a fat file of x86_64 slices is still Intel-only"
        );
        assert!(!intel_only(&write("garbage", b"not a mach-o")), "not a guess");
        assert!(!intel_only(&dir.join("missing")), "a file that is not there");
        // A bundle: the executable inside it is what is read.
        let bundle = dir.join("Thing.vst3");
        std::fs::create_dir_all(bundle.join("Contents").join("MacOS")).unwrap();
        std::fs::write(bundle.join("Contents").join("MacOS").join("Thing"), &thin_x86).unwrap();
        assert!(intel_only(&bundle), "a VST3 bundle's executable");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The table the menus ask
    #[test]
    fn only_the_plug_ins_a_scan_marked_are_intel_only() {
        let native = info("Native");
        let mut intel = info("IntelOnly");
        intel.format = Format::Vst3;
        intel.id = "org.test.intel".to_string();
        assert!(!is_intel_only(&native), "a fresh test rack marks none");
        mark_intel_only_for_tests(&intel);
        assert!(is_intel_only(&intel), "the marked one");
        assert!(!is_intel_only(&native), "and not its neighbour");
    }

    /// A crash is reported once, by name, and only for a plug-in that really ended — the app-wide
    /// notice must not repeat itself every frame, and must not name a plug-in that is fine.
    #[test]
    fn a_crash_is_reported_once_by_name() {
        let mut dead = slot_for(info("NUW"), None);
        dead.name = "NUW";
        let mut alive = slot_for(info("Purity"), None);
        alive.name = "Purity";
        let mut reported = Vec::new();
        // An Audio Unit dies the same way once it is sandboxed: the notice names it, not only a
        // CLAP or VST3 one.
        let mut au = slot_for(info("NUW x64"), None);
        au.name = "NUW x64";
        au.info.format = Format::AudioUnit;
        let crashed = |slot: &Slot| slot.name == "NUW" || slot.name == "NUW x64";
        let first = fresh_crashes(&[dead, alive, au], &reported, crashed);
        assert_eq!(
            first,
            [(1, "NUW".to_string()), (3, "NUW x64".to_string())],
            "the dead plug-ins are named, one of them an Audio Unit"
        );
        reported.extend(first.iter().map(|(number, _)| *number));
        let (mut dead, alive) = (slot_for(info("NUW"), None), slot_for(info("Purity"), None));
        dead.name = "NUW";
        let mut alive = alive;
        alive.name = "Purity";
        let again = fresh_crashes(&[dead, alive], &reported, crashed);
        assert!(again.is_empty(), "and not named a second time: {again:?}");
    }


    /// Q30: asking for a plug-in's own process puts it there — the slot made afterwards takes the
    /// choice, and the slots loaded now follow it.
    #[test]
    fn a_plug_in_is_sandboxed_by_default_and_only_an_explicit_choice_moves_it() {
        let _prefs = crate::plugin_products::prefs_for_tests(crate::plugin_products::Prefs::default());
        let mut vst = info("bx_crispytuner");
        vst.format = Format::Vst3;
        vst.id = "org.test.bx-crispytuner".to_string();
        let loaded = add(&vst, None);
        assert!(
            !in_process(loaded),
            "the policy is a process of its own: a new insert is sandboxed"
        );
        crate::plugin_products::set_in_process_asked(&vst, true);
        let later = add(&vst, None);
        assert!(
            in_process(later),
            "a slot made after the explicit choice runs in-process"
        );
        set_in_process_now(&vst, true);
        assert!(
            in_process(loaded),
            "and the slot that was already loaded follows it"
        );
        set_in_process_now(&vst, false);
        assert!(
            !in_process(loaded),
            "clearing the choice puts the plug-in back on the policy: sandboxed"
        );
        crate::plugin_products::set_in_process_asked(&vst, false);
    }

    /// The policy change re-applies to what is already loaded: "Sandbox all" clears every
    /// explicit choice and puts the loaded slots back into their own process; "In-process all"
    /// moves the catalog's plug-ins in, for a vendor whose windows do not draw in a child.
    #[test]
    fn the_policy_reapplies_to_the_plug_ins_already_loaded() {
        let _prefs = crate::plugin_products::prefs_for_tests(crate::plugin_products::Prefs::default());
        let mut a = info("bx_crispytuner");
        a.format = Format::Vst3;
        a.id = "org.test.a".to_string();
        let mut b = info("NUW x64");
        b.format = Format::AudioUnit;
        b.id = "aumu:NUW :Snic".to_string();
        let first = add(&a, None);
        let second = add(&b, None);
        assert!(!in_process(first) && !in_process(second), "sandboxed by default");

        in_process_all(&[a.clone(), b.clone()]);
        assert!(
            in_process(first) && in_process(second),
            "In-process all moves the loaded slots in"
        );
        assert!(
            crate::plugin_products::in_process_asked(&a)
                && crate::plugin_products::in_process_asked(&b),
            "and records the choice"
        );

        sandbox_all();
        assert!(
            !in_process(first) && !in_process(second),
            "Sandbox all puts them back on the policy"
        );
        assert!(
            !crate::plugin_products::in_process_asked(&a)
                && !crate::plugin_products::in_process_asked(&b),
            "and forgets the choices"
        );
    }

    /// The Audio Unit half of the Intel table (Q30 follow-up): the flags ride the cache beside the
    /// file flags, and a rebuild keeps them, because Audio Units are not files of the scan.
    #[test]
    fn the_audio_unit_arch_rides_the_cache_and_survives_a_rebuild() {
        let mut au_intel = std::collections::BTreeSet::new();
        au_intel.insert("aufx:ZnT2:iZtp".to_string());
        let text = cache_text(&[], &au_intel);
        assert!(
            text.contains("au_intel\taufx:ZnT2:iZtp"),
            "the Audio Unit is cached beside the files: {text:?}"
        );
        let read = parse_cache(&text);
        assert_eq!(read.au_intel, au_intel, "and reads back");
        assert!(read.files.is_empty(), "with no files in this cache");

        // A rebuild draws the file flags from the scanned files and keeps the Audio Unit ones.
        let rack = Rack {
            au_intel: au_intel.clone(),
            ..Rack::default()
        };
        let mut rack = rack;
        rack.rebuild();
        assert!(
            rack.intel_only
                .contains(&(Format::AudioUnit, "aufx:ZnT2:iZtp".to_string())),
            "the Audio Unit stays marked through a rebuild"
        );
        // And the menus ask the same table for an Audio Unit.
        let mut au = info("iZTrash2AUHook");
        au.format = Format::AudioUnit;
        au.id = "aufx:ZnT2:iZtp".to_string();
        mark_intel_only_for_tests(&au);
        assert!(is_intel_only(&au), "the Audio Unit is marked for the menus");
    }
    /// `lead-performance`, `Unlimited 134`: 1,565 `refused` warnings in 15 s (~104/s) and
    /// `disk_load` pinned at 1.0000. A chain is built every frame while the engine cannot take
    /// it, and every one of those builds tried to load the plug-in again. A refused plug-in is
    /// now tried **once** per activation: the count does not grow across frames, and it still
    /// passes the sound through with the state the project gave it.
    #[test]
    fn a_refused_plug_in_is_tried_once_and_not_again_across_frames() {
        let _slot_tests = slot_tests();
        let mut broken = info("HalfTime");
        broken.path = PathBuf::from("/nonexistent/halftime.clap");
        let plugin = add(&broken, Some(vec![7, 8]));
        for frame in 0..20 {
            let _ = fx(plugin, false, 48_000.0);
            let attempts = attempts(plugin);
            assert_eq!(
                attempts, 1,
                "the plug-in was attempted {attempts} times by frame {frame}, not once"
            );
        }
        assert!(refused(plugin), "the slot is marked refused");
        assert!(error(plugin).is_some(), "and keeps the reason");
        assert_eq!(
            state(plugin),
            Some(vec![7, 8]),
            "and the state the project gave it"
        );
    }

    /// A refused plug-in tries once more on an explicit ask — and only once.
    #[test]
    fn an_explicit_ask_tries_a_refused_plug_in_once_more() {
        let _slot_tests = slot_tests();
        let mut broken = info("HalfTime");
        broken.path = PathBuf::from("/nonexistent/halftime.clap");
        let plugin = add(&broken, None);
        let _ = fx(plugin, false, 48_000.0);
        assert_eq!(attempts(plugin), 1);
        assert!(refused(plugin), "the first attempt refused it");

        retry_refused();
        assert!(!refused(plugin), "the explicit ask clears the mark");
        assert!(error(plugin).is_none(), "and the reason");
        let _ = fx(plugin, false, 48_000.0);
        assert_eq!(
            attempts(plugin),
            1,
            "one attempt after the ask, then refused again"
        );
        assert!(refused(plugin));
        for _ in 0..5 {
            let _ = fx(plugin, false, 48_000.0);
        }
        assert_eq!(
            attempts(plugin),
            1,
            "the frames after that do not try again"
        );
    }

    /// The once-a-second look for missing plug-ins must not resurrect an installed plug-in that
    /// refused to start: that would be one load attempt a second, forever.
    #[test]
    fn a_refused_plug_in_is_not_resurrected_by_the_missing_plug_in_look() {
        let mut installed = info("HalfTime");
        installed.path = PathBuf::from("/plug-ins/halftime.clap");
        let mut slot = slot_for(installed.clone(), Some("not a plug-in that can start"));
        slot.refused = true;
        slot.checked = Some(0);
        let mut test_rack = rack_with(vec![slot], vec![installed]);
        assert_eq!(test_rack.scan, Scan::Done);
        test_rack.retry();

        assert_eq!(test_rack.revision, 0, "nothing to rebuild");
        assert!(
            test_rack.slots[0].error.is_some() && test_rack.slots[0].refused,
            "still refused: an installed plug-in that would not start waits for an explicit ask"
        );
        assert_eq!(test_rack.slots[0].attempts, 0, "and was not tried again");
    }

    #[test]
    fn a_launch_lists_new_and_changed_files_and_forgets_removed_ones() {
        let known = vec![
            cached(Format::Clap, "/plug-ins/same.clap", 1, vec![info("Same")]),
            cached(Format::Clap, "/plug-ins/changed.clap", 2, vec![info("Old")]),
            cached(Format::Vst3, "/plug-ins/gone.vst3", 3, vec![info("Gone")]),
        ];
        let on_disk = vec![
            found(Format::Clap, "/plug-ins/same.clap", 1),
            found(Format::Clap, "/plug-ins/changed.clap", 5),
            found(Format::Clap, "/plug-ins/new.clap", 4),
        ];
        let plan = plan(&known, &on_disk, false);
        assert_eq!(
            plan.scan,
            vec![
                found(Format::Clap, "/plug-ins/changed.clap", 5),
                found(Format::Clap, "/plug-ins/new.clap", 4),
            ],
            "the unchanged file is read from the cache"
        );
        assert_eq!(
            plan.forget,
            vec![(Format::Vst3, PathBuf::from("/plug-ins/gone.vst3"))]
        );
    }

    #[test]
    fn a_rescan_lists_every_file_again_and_still_forgets_removed_ones() {
        let known = vec![
            cached(Format::Clap, "/plug-ins/a.clap", 1, vec![info("A")]),
            cached(Format::Clap, "/plug-ins/b.clap", 2, vec![info("B")]),
        ];
        let on_disk = vec![found(Format::Clap, "/plug-ins/a.clap", 1)];
        let plan = plan(&known, &on_disk, true);
        assert_eq!(plan.scan, on_disk);
        assert_eq!(
            plan.forget,
            vec![(Format::Clap, PathBuf::from("/plug-ins/b.clap"))]
        );
    }

    #[test]
    fn an_empty_cache_and_an_empty_folder_plan_nothing() {
        assert_eq!(plan(&[], &[], false), Plan::default());
    }

    #[test]
    fn the_catalog_lists_the_cache_and_the_audio_units_and_counts_its_changes() {
        let mut rack = Rack {
            scan: Scan::Running(0, 2),
            ..Rack::default()
        };
        rack.files = vec![cached(
            Format::Clap,
            "/plug-ins/a.clap",
            1,
            vec![info("Zed")],
        )];
        rack.rebuild();
        assert_eq!(rack.catalog.len(), 1, "the cache is listed before any scan");
        let generation = rack.generation;
        rack.rebuild();
        assert_eq!(rack.generation, generation, "no change, no new generation");
        rack.audio_units = vec![info("Alpha")];
        rack.rebuild();
        assert_eq!(rack.generation, generation + 1);
        let names: Vec<&str> = rack.catalog.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Zed"], "sorted by name within a vendor");
    }

    #[test]
    fn a_plug_in_is_missing_only_after_the_scan_and_when_it_is_not_installed() {
        let missing = info("Missing");
        let mut rack = rack_with(vec![slot_for(missing.clone(), Some("no file"))], Vec::new());
        assert!(rack.is_missing(&rack.slots[0]));
        rack.scan = Scan::Running(1, 3);
        assert!(
            !rack.is_missing(&rack.slots[0]),
            "not yet: the scan may still find it"
        );
        rack.scan = Scan::Done;
        rack.catalog = vec![missing.clone()];
        assert!(!rack.is_missing(&rack.slots[0]), "listed: installed");
        rack.catalog.clear();
        rack.slots[0].error = None;
        assert!(
            !rack.is_missing(&rack.slots[0]),
            "a plug-in that loads is not missing"
        );
    }

    #[test]
    fn a_plug_in_whose_file_is_still_there_is_not_missing() {
        // The crate's own manifest is a file that is certainly there.
        let mut here = info("Here");
        here.path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let rack = rack_with(vec![slot_for(here, Some("not listed"))], Vec::new());
        assert!(!rack.is_missing(&rack.slots[0]));
    }

    #[test]
    fn a_missing_plug_in_is_found_again_once_and_loaded_with_its_state() {
        let mut rack = rack_with(vec![slot_for(info("Back"), Some("no file"))], Vec::new());
        rack.retry();
        assert_eq!(rack.revision, 0, "still not installed: nothing to rebuild");
        assert!(rack.slots[0].error.is_some());

        // Reinstalled: the catalog lists it and the next look takes it over.
        let mut back = info("Back");
        back.path = PathBuf::from("/plug-ins/reinstalled.clap");
        rack.catalog = vec![back.clone()];
        rack.generation = 1;
        rack.retry();
        assert_eq!(rack.revision, 1, "the engine must rebuild its chains");
        assert!(rack.slots[0].error.is_none());
        assert_eq!(rack.slots[0].info, back, "the installed entry is used");
        assert_eq!(
            rack.slots[0].saved,
            Some(vec![9]),
            "the state from the project is kept for the load"
        );

        // Loading failed again (it is in the catalog but would not start): no retry at the same
        // catalog, so no rebuild loop.
        rack.slots[0].error = Some("would not start".into());
        rack.retry();
        assert_eq!(rack.revision, 1);
        // A new catalog gives it another try.
        rack.generation = 2;
        rack.retry();
        assert_eq!(rack.revision, 2);
    }

    #[test]
    fn a_plug_in_that_is_loaded_is_never_retried() {
        let mut rack = rack_with(vec![slot_for(info("Loaded"), None)], vec![info("Loaded")]);
        rack.retry();
        assert_eq!(rack.revision, 0);
    }
}

/// How far the project's plug-ins have got: (started or given up, all that will load, the one
/// starting now). The loading panel shows it, as Logic's does while a project's plug-ins load.
pub fn load_progress() -> (usize, usize, Option<String>) {
    let rack = rack();
    let live: Vec<&_> = rack.slots.iter().filter(|slot| !slot.disabled).collect();
    let done = live
        .iter()
        .filter(|slot| slot.instance.is_some() || slot.error.is_some() || slot.refused)
        .count();
    let now = live
        .iter()
        .find(|slot| slot.loading.is_some() && slot.instance.is_none())
        .or_else(|| live.iter().find(|slot| slot.instance.is_none() && slot.error.is_none()))
        .map(|slot| slot.info.name.clone());
    (done, live.len(), now)
}
