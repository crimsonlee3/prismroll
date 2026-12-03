//! Renders a fixed scene through the engine and writes the raw f32 output, for the
//! bit-identity gate of the block-strip refactor (`docs/engine/BLOCK-STRIPS.md`).
//!
//! `cargo run --release -p prowave-engine --example bounce_probe -- /tmp/bounce.f32`
//!
//! The scene touches every path a strip takes: voices as sources, built-in inserts, a send
//! into an Aux strip with its own reverb, delay compensation before and after a fader, a Mono
//! fold, automation on the fader and on an effect parameter, a fader ramp and a master-fader
//! ramp started mid-render, and a master limiter. Two callback sizes are used, so the batches
//! and the callback boundaries do not line up.

use prowave_engine::{
    AutoLane, AutoPoint, AutoTarget, Chain, ChannelFormat, Command, EngineCore, Fx, FxKind,
    Garbage, NoteEvent, Pdc, Route, SendSpec, Shared, Song, SynthPatch, TempoMap, TrackMix,
    MAX_FX_PARAMS,
};
use std::sync::Arc;

const SR: u32 = 48_000;

fn chain(kinds: &[FxKind]) -> Chain {
    Chain::new(
        kinds
            .iter()
            .map(|kind| Fx::new(*kind, [0.5; MAX_FX_PARAMS], false, SR as f32))
            .collect(),
    )
}

fn main() {
    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/bounce.f32".to_string());
    let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(1024);
    let (gtx, mut grx) = rtrb::RingBuffer::<Garbage>::new(64);
    let shared = Arc::new(Shared::new());
    let mut core = EngineCore::new(SR, rx, gtx, shared);
    // `bounce_probe <out> [threads]`: the strips' chains on that many threads (default 1).
    let threads: usize = std::env::args()
        .nth(2)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    core.set_processing_threads(threads);
    let _state = core.take_state_reader().expect("one reader");

    let mut notes = Vec::new();
    for (i, (track, pitch)) in [(0u16, 57u8), (1, 64), (2, 69), (3, 72)]
        .into_iter()
        .enumerate()
    {
        notes.push(NoteEvent {
            start_beat: i as f64 * 0.25,
            end_beat: 3.5,
            pitch,
            vel: 80 + i as u8 * 5,
            track,
        });
    }
    let mut mixes = vec![TrackMix::default(); 5];
    mixes[2].gain_db = -3.0;
    mixes[2].pan = 0.25;
    mixes[3].pan = -0.4;
    let song = Song::new(notes, mixes);

    let mut commands = vec![
        Command::SetSong(Box::new(song)),
        Command::SetTempoMap(Box::new(TempoMap::constant(120.0, (4, 4)))),
        Command::SetMasterGain { linear: 0.8 },
        Command::SetPosition { beat: 0.0 },
        Command::Play,
    ];
    for track in 0..4u16 {
        commands.push(Command::SetTrackPatch {
            track,
            patch: SynthPatch::default(),
        });
    }
    let mut mono = Route {
        format: ChannelFormat::Mono,
        ..Route::default()
    };
    mono.bus_in = 0;
    commands.push(Command::SetRoute { track: 0, route: mono });
    let mut sent = Route::default();
    sent.sends[0] = SendSpec {
        bus: 1,
        level: 0.4,
        pre: false,
    };
    commands.push(Command::SetRoute {
        track: 1,
        route: sent,
    });
    let mut aux = Route::default();
    aux.bus_in = 1;
    commands.push(Command::SetRoute { track: 4, route: aux });
    commands.push(Command::SetInserts {
        track: 0,
        chain: Box::new(chain(&[FxKind::ChannelEq, FxKind::DeEsser])),
    });
    commands.push(Command::SetInserts {
        track: 1,
        chain: Box::new(chain(&[FxKind::Compressor])),
    });
    commands.push(Command::SetInserts {
        track: 2,
        chain: Box::new(chain(&[FxKind::Delay])),
    });
    commands.push(Command::SetInserts {
        track: 4,
        chain: Box::new(chain(&[FxKind::Reverb])),
    });
    commands.push(Command::SetMasterInserts(Box::new(chain(&[FxKind::Limiter]))));
    commands.push(Command::SetPdc {
        track: 2,
        pdc: Box::new(Pdc::new(64, 32)),
    });
    commands.push(Command::SetAutomation(vec![
        AutoLane {
            track: 1,
            target: AutoTarget::Volume,
            follow: true,
            offset_db: 0.0,
            points: vec![AutoPoint::new(0.0, -8.0), AutoPoint::new(4.0, 0.0)],
        },
        AutoLane {
            track: 2,
            target: AutoTarget::Fx { slot: 0, param: 0 },
            follow: true,
            offset_db: 0.0,
            points: vec![AutoPoint::new(0.0, 0.2), AutoPoint::new(4.0, 0.8)],
        },
    ]));
    for cmd in commands {
        assert!(tx.push(cmd).is_ok(), "the command queue has room");
    }

    let mut out = Vec::new();
    let mut render = |core: &mut EngineCore, frames: usize, out: &mut Vec<f32>| {
        let mut buf = vec![0.0f32; frames * 2];
        core.process(&mut buf);
        out.extend_from_slice(&buf);
        while grx.pop().is_ok() {}
    };

    // 2 s at the device's 512 frames, then a fader ramp and a master ramp start mid-render.
    for _ in 0..188 {
        render(&mut core, 512, &mut out);
    }
    assert!(tx
        .push(Command::SetTrackMix {
            track: 2,
            mix: TrackMix {
                gain_db: -12.0,
                pan: 0.5,
                ..TrackMix::default()
            },
        })
        .is_ok());
    assert!(tx.push(Command::SetMasterGain { linear: 0.4 }).is_ok());
    for _ in 0..188 {
        render(&mut core, 512, &mut out);
    }
    // A callback size that does not divide the batch, for the batch boundaries.
    for _ in 0..40 {
        render(&mut core, 300, &mut out);
    }

    let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
    // FNV-1a over the bytes: one number to compare between builds.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for b in &bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    println!(
        "threads={threads} frames={} bytes={} fnv1a={:016x}",
        out.len() / 2,
        bytes.len(),
        hash
    );
    std::fs::write(&out_path, &bytes).expect("the output file is written");
}
