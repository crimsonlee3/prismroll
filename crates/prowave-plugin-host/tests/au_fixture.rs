//! A **real Audio Unit** in a process of its own: it plays, and when it dies mid-block the
//! host survives.
//!
//! `fixture_au.cpp` is an `ausdk::AUEffectBase` built as a `.component` by `build.rs` (the
//! AudioUnitSDK it needs is vendored under `tests/AudioUnitSDK`). It is not installed in the
//! system's registry, so `au::register_bundle` registers it in the process that loads it — the
//! test's, and the plug-in's own sandboxed process. That registration is the piece this test
//! exists for: until now the crash safety was proved with the CLAP fixture only, which is the
//! *mechanism* and not an Audio Unit.
#![cfg(target_os = "macos")]

use prowave_plugin_host::{load_sandboxed, Format, Instance, PluginInfo};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The fixture's identity, as its `Info.plist` declares it (`aufx`/`pwfx`/`PwAv`, hex).
const ID: &str = "61756678:70776678:50774176";

/// The fixture as the app would list it — except that its path is the built bundle, which is
/// what the host registers.
fn fixture_info() -> Option<PluginInfo> {
    let bundle = PathBuf::from(option_env!("AU_FIXTURE")?);
    if !bundle.is_dir() {
        return None;
    }
    Some(PluginInfo {
        format: Format::AudioUnit,
        id: ID.to_string(),
        name: "CrashFixture".to_string(),
        vendor: "ProWave".to_string(),
        path: bundle,
        instrument: false,
    })
}

fn sandboxed() -> Option<Instance> {
    let info = fixture_info()?;
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    Some(load_sandboxed(&info, 48_000.0, 64, program).expect("the process starts"))
}

fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < until, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_fixture_is_a_real_audio_unit_the_host_can_play() {
    let Some(info) = fixture_info() else {
        return;
    };
    // Bypassed in-process proves the registry lookup and the render path; the crash below is
    // the sandboxed one, because an abort takes its process (and would take the test's).
    let instance = prowave_plugin_host::load(&info, 48_000.0, 64).expect("the fixture loads");
    let mut processor = instance.processor();
    let (mut l, mut r) = ([0.5f32; 64], [-0.25f32; 64]);
    processor.process(&mut l, &mut r);
    assert_eq!((l[0], r[63]), (0.5, -0.25), "the fixture passes the sound through");
    assert!(l.iter().all(|x| x.is_finite()));
    // The host synthesises an AU state (the component's identity), so there is one; this only
    // holds it to something finite and small.
    let state = instance.save_state().expect("an AU always has a state");
    assert!(state.len() < 4_096);
}

#[test]
fn an_audio_unit_that_crashes_while_playing_leaves_the_sound_dry() {
    let Some(instance) = sandboxed() else {
        return;
    };
    let mut processor = instance.processor();
    // A good block first: the sandboxed AU is alive and passing sound.
    eventually("the fixture is passing sound", || {
        let (mut l, mut r) = ([0.5f32; 64], [0.25f32; 64]);
        processor.process(&mut l, &mut r);
        l[0] == 0.5 && r[63] == 0.25
    });
    assert!(!instance.crashed());
    // The magic sample makes the fixture abort in its own process.
    let (mut l, mut r) = ([0.75f32; 64], [0.25f32; 64]);
    processor.process(&mut l, &mut r);
    eventually("the crash is noticed", || instance.crashed());
    let (mut l, mut r) = ([0.5f32; 64], [0.25f32; 64]);
    let started = Instant::now();
    processor.process(&mut l, &mut r);
    assert!(
        started.elapsed() < Duration::from_millis(5),
        "no waiting on a dead process"
    );
    assert_eq!(
        (l[0], r[63]),
        (0.5, 0.25),
        "the sound passes through the slot"
    );
    assert_eq!(instance.save_state(), None, "a dead one answers nothing");
    assert!(!instance.has_editor());
}
