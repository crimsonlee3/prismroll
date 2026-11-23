//! A channel strip's channel format — Logic's Mono / Stereo button at the foot of the strip —
//! and what decides it when the project saved none.
//!
//! Logic takes a strip's format from what is on it: an audio file's channels, an instrument's
//! samples. The user can change it, and the saved choice wins; the content decides only when
//! the project has no saved value (an older project, or a track whose content has just loaded).
//!
//! This module is the table and the rules, plus the guard that proves the default render does
//! not move. The engine route, the project file and the strip's button are wired to it in the
//! commits that follow (Q6 is deliberately split: engine, model/persistence, UI).
//!
//! A format is playback, not recording: `TrackDoc::input_stereo` still decides how an audio
//! track records. A **Mono** strip sums its signal to one channel and plays it centred
//! (`(L + R) * 0.5` into both outputs); a **Stereo** strip passes both channels untouched.
#![allow(dead_code)] // The table lands first; the strips, engine and project file use it next.

use crate::model::{Track, TrackKind};

/// A channel strip's format: Logic's Mono / Stereo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ChannelFormat {
    /// One channel, played centred (the strip sums its signal).
    Mono,
    /// Both channels, as they are.
    #[default]
    Stereo,
}

impl ChannelFormat {
    /// The project file's text for the format.
    pub fn name(self) -> &'static str {
        match self {
            Self::Mono => "mono",
            Self::Stereo => "stereo",
        }
    }

    /// The format a project file names, or `None` for an unknown text (a file from a later
    /// version, or a hand edit): the track then takes its format from its content.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "mono" => Some(Self::Mono),
            "stereo" => Some(Self::Stereo),
            _ => None,
        }
    }
}

/// What decides a track's format when the project saved none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatFrom {
    /// The channels of the audio file(s) on it: an audio track's regions, or a Quick Sampler's
    /// single sample.
    AudioFileChannels,
    /// The samples an instrument names (the Sampler's SFZ / EXS zones).
    SamplerSamples,
    /// Nothing to read: the strip is stereo. A synth, SoundFont, Electric Piano, drum kit or
    /// hosted Audio Unit has no file to inspect; a bus / Aux / Output strip is always stereo.
    Stereo,
    /// The kind has no channel strip at all (a folder, a VCA, an External MIDI track).
    NoStrip,
}

/// What decides `track`'s format when the project saved none.
pub fn format_source(track: &Track) -> FormatFrom {
    use crate::sampler_load::SamplerSource;
    match track.kind {
        TrackKind::Audio => FormatFrom::AudioFileChannels,
        TrackKind::Instrument => match track.sampler.as_ref().map(|use_| &use_.source) {
            // A Quick Sampler is one audio file: its channels are the source.
            Some(SamplerSource::Audio { .. }) => FormatFrom::AudioFileChannels,
            // A Sampler reads a mapped instrument: the rule is over all of its samples.
            Some(SamplerSource::Sfz(_) | SamplerSource::Exs(_)) => FormatFrom::SamplerSamples,
            // A synth, SoundFont, Electric Piano, drum kit or hosted Audio Unit: no file.
            None => FormatFrom::Stereo,
        },
        TrackKind::Drummer | TrackKind::Aux | TrackKind::Bus | TrackKind::Output => {
            FormatFrom::Stereo
        }
        TrackKind::ExternalMidi | TrackKind::Vca | TrackKind::Folder => FormatFrom::NoStrip,
    }
}

/// The format a set of source channel counts gives: any source with more than one channel makes
/// the strip stereo, all mono sources make it mono, and no source at all gives `None` (there is
/// nothing to read, so the strip keeps its saved or default format).
pub fn format_from_channels(channels: &[usize]) -> Option<ChannelFormat> {
    if channels.is_empty() {
        return None;
    }
    Some(if channels.iter().any(|&n| n > 1) {
        ChannelFormat::Stereo
    } else {
        ChannelFormat::Mono
    })
}

/// The format a strip plays at: the user's saved choice wins, then what the content gave, then
/// Stereo. `format_source` says whether the kind has a strip at all.
pub fn strip_format(
    saved: Option<ChannelFormat>,
    from_content: Option<ChannelFormat>,
) -> ChannelFormat {
    saved.or(from_content).unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Note, Project, Track, TrackKind};
    use crate::sampler_load::SamplerSource;

    fn track(kind: TrackKind) -> Track {
        Track::new("T", kind)
    }

    fn with_sampler(source: SamplerSource) -> Track {
        let mut t = track(TrackKind::Instrument);
        t.sampler = Some(crate::model::SamplerUse::new(source));
        t
    }

    /// One assertion per row of the table: what decides each kind's format.
    #[test]
    fn the_table_says_what_decides_each_kind() {
        assert_eq!(
            format_source(&track(TrackKind::Audio)),
            FormatFrom::AudioFileChannels,
            "an audio track: the files in its regions"
        );
        assert_eq!(
            format_source(&with_sampler(SamplerSource::Audio {
                path: "a.wav".into(),
                root: 60,
                looped: false,
            })),
            FormatFrom::AudioFileChannels,
            "a Quick Sampler: its one audio file"
        );
        assert_eq!(
            format_source(&with_sampler(SamplerSource::Sfz("kit.sfz".into()))),
            FormatFrom::SamplerSamples,
            "an SFZ Sampler: all of its zones"
        );
        assert_eq!(
            format_source(&with_sampler(SamplerSource::Exs("kit.exs".into()))),
            FormatFrom::SamplerSamples,
            "an EXS Sampler: all of its zones"
        );
        assert_eq!(
            format_source(&track(TrackKind::Instrument)),
            FormatFrom::Stereo,
            "a synth, SoundFont, Electric Piano, drum kit or Audio Unit has no file to read"
        );
        assert_eq!(
            format_source(&track(TrackKind::Drummer)),
            FormatFrom::Stereo
        );
        for kind in [TrackKind::Aux, TrackKind::Bus, TrackKind::Output] {
            assert_eq!(
                format_source(&track(kind)),
                FormatFrom::Stereo,
                "{kind:?} is a stereo strip"
            );
        }
        for kind in [
            TrackKind::Folder,
            TrackKind::Vca,
            TrackKind::ExternalMidi,
        ] {
            assert_eq!(
                format_source(&track(kind)),
                FormatFrom::NoStrip,
                "{kind:?} has no channel strip"
            );
        }
    }

    /// The mixed-zone rule: any stereo source makes the strip stereo; all mono makes it mono;
    /// nothing to read is `None`.
    #[test]
    fn any_stereo_source_makes_the_strip_stereo_and_all_mono_makes_it_mono() {
        assert_eq!(format_from_channels(&[]), None, "nothing to read");
        assert_eq!(format_from_channels(&[1]), Some(ChannelFormat::Mono));
        assert_eq!(format_from_channels(&[2]), Some(ChannelFormat::Stereo));
        assert_eq!(
            format_from_channels(&[1, 2]),
            Some(ChannelFormat::Stereo),
            "one stereo zone is enough"
        );
        assert_eq!(
            format_from_channels(&[1, 1, 1]),
            Some(ChannelFormat::Mono)
        );
        assert_eq!(format_from_channels(&[2, 2]), Some(ChannelFormat::Stereo));
    }

    /// The saved choice wins and is what persists; the content decides only without one.
    #[test]
    fn the_saved_choice_wins_over_what_the_content_says() {
        use ChannelFormat::{Mono, Stereo};
        assert_eq!(strip_format(Some(Mono), Some(Stereo)), Mono);
        assert_eq!(strip_format(Some(Stereo), Some(Mono)), Stereo);
        assert_eq!(strip_format(None, Some(Mono)), Mono);
        assert_eq!(strip_format(None, Some(Stereo)), Stereo);
        assert_eq!(strip_format(None, None), Stereo, "the default");
    }

    #[test]
    fn the_project_file_names_the_format() {
        assert_eq!(ChannelFormat::Mono.name(), "mono");
        assert_eq!(ChannelFormat::Stereo.name(), "stereo");
        assert_eq!(ChannelFormat::from_name("mono"), Some(ChannelFormat::Mono));
        assert_eq!(
            ChannelFormat::from_name("stereo"),
            Some(ChannelFormat::Stereo)
        );
        assert_eq!(ChannelFormat::from_name("quad"), None, "unknown: derive");
        assert_eq!(ChannelFormat::from_name(""), None);
        assert_eq!(ChannelFormat::default(), ChannelFormat::Stereo);
    }

    // ---------------------------------------------------------------- the no-change guard

    /// Two synth tracks, a phrase each, panned apart: deterministic, no audio files, nothing
    /// outside the process. This is the project the guard renders.
    fn guard_project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.tempo = 120.0;
        p.position_beats = 0.0;
        for (i, (pitch, pan, volume)) in
            [(60u8, -0.5f32, -6.0f32), (67, 0.5, -9.0)].into_iter().enumerate()
        {
            let ti = p.add_track(TrackKind::Instrument);
            p.tracks[ti].name = format!("Synth {}", i + 1);
            p.tracks[ti].pan = pan;
            p.tracks[ti].volume_db = volume;
            let ri = p.add_empty_region(ti, 1.0).expect("a MIDI region");
            p.tracks[ti].regions[ri].len_bars = 2.0;
            for k in 0..4 {
                p.tracks[ti].regions[ri].notes.push(Note {
                    start: k as f32,
                    len: 0.9,
                    pitch,
                    vel: 100,
                    muted: false,
                });
            }
        }
        p
    }

    const RENDER_RATE: u32 = 48_000;
    const RENDER_BLOCK: usize = 256;

    /// Renders `p` offline into interleaved stereo, the way the app sends a song to the engine
    /// (see `bench::render`; this returns the samples so the guard can compare them).
    fn render_interleaved(p: &Project, secs: f64) -> Vec<f32> {
        use prowave_engine::{Command, EngineCore, Shared};
        use std::sync::Arc;

        let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(1024);
        let (trash_tx, mut trash_rx) = rtrb::RingBuffer::new(64);
        let shared = Arc::new(Shared::new());
        let mut core = EngineCore::new(RENDER_RATE, rx, trash_tx, shared.clone());
        let mut commands = vec![
            Command::SetSong(Box::new(crate::engine_sync::offline_song(p))),
            Command::SetTempoMap(Box::new(p.tempo_map())),
            Command::SetCycle {
                on: true,
                start_beat: 0.0,
                end_beat: p.bar_to_beats(12.0),
            },
        ];
        for (i, t) in p.tracks.iter().enumerate() {
            commands.push(Command::SetTrackPatch {
                track: i as u16,
                patch: crate::patches::synth_patch(t),
            });
        }
        commands.push(Command::SetPosition { beat: 0.0 });
        commands.push(Command::Play);
        for cmd in commands {
            assert!(tx.push(cmd).is_ok(), "the engine command queue is full");
        }
        let blocks = (secs * f64::from(RENDER_RATE) / RENDER_BLOCK as f64).ceil() as usize;
        let mut out = vec![0.0f32; RENDER_BLOCK * 2];
        let mut all = Vec::with_capacity(blocks * RENDER_BLOCK * 2);
        for _ in 0..blocks {
            core.process(&mut out);
            all.extend_from_slice(&out);
            while trash_rx.pop().is_ok() {}
        }
        all
    }

    /// (peak left bits, peak right bits, checksum of every sample). Bits, so a value compares
    /// exactly; the checksum folds every sample in order.
    fn fingerprint(x: &[f32]) -> (u32, u32, u64) {
        let mut peak = [0.0f32; 2];
        let mut sum = 0u64;
        for (i, s) in x.iter().enumerate() {
            peak[i % 2] = peak[i % 2].max(s.abs());
            sum = sum
                .wrapping_mul(1_000_000_007)
                .wrapping_add(u64::from(s.to_bits()));
        }
        (peak[0].to_bits(), peak[1].to_bits(), sum)
    }

    /// Captured on base `18316a2` (see the commit message). If this fails, the default render
    /// moved: recapture it on the current base and record the sha, rather than adjusting the
    /// number by hand.
    const PEAK_LEFT: u32 = 1_038_438_915;
    const PEAK_RIGHT: u32 = 1_037_638_033;
    const CHECKSUM: u64 = 9_450_291_299_144_186_156;

    /// A project with no saved format renders exactly as it does today: the render is finite,
    /// a save/reload with no format in the file is sample-for-sample identical, and the
    /// fingerprint is the one captured on the Q6 base.
    #[test]
    fn a_project_with_no_saved_format_renders_exactly_as_it_does_today() {
        let p = guard_project();
        let before = render_interleaved(&p, 0.5);
        assert!(
            before.iter().any(|s| s.abs() > 0.01),
            "the guard project played"
        );
        assert!(
            before.iter().all(|s| s.is_finite()),
            "the guard render is finite"
        );

        // Saved with no format field in it, loaded again: the same samples, in order.
        let (doc, media) = crate::project_io::to_doc(&p);
        assert!(media.is_empty(), "the synth project writes no media");
        let dir = tempfile::tempdir().unwrap();
        let (loaded, _warnings) =
            crate::project_io::from_doc(&doc, dir.path(), &egui::Context::default());
        let after = render_interleaved(&loaded, 0.5);
        assert_eq!(
            after, before,
            "a project with no saved format renders exactly as it did"
        );

        let got = fingerprint(&before);
        assert_eq!(
            got,
            (PEAK_LEFT, PEAK_RIGHT, CHECKSUM),
            "the default render changed (got {got:?}); recapture it on the current base and \
             record that sha in the commit"
        );
    }
}
