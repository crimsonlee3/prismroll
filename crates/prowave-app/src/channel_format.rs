//! A channel strip's channel format — Logic's Mono / Stereo button at the foot of the strip —
//! and what decides it when the project saved none.
//!
//! Logic takes a strip's format from what is on it: an audio file's channels, an instrument's
//! samples. The user can change it, and the saved choice wins; the content decides only when
//! the project has no saved value (an older project, or a track whose content has just loaded).
//!
//! This module is the table and the rules, plus the guard that proves the default render does
//! not move. `ChannelFormat` itself lives in the engine's routing (the route carries it, see
//! [`prowave_engine::ChannelFormat`]); the project file and the strip's button are
//! wired to it in the commits that follow (Q6 is deliberately split: engine, model, UI).
//!
//! A format is playback, not recording: `TrackDoc::input_stereo` still decides how an audio
//! track records. A **Mono** strip sums its signal to one channel and plays it centred
//! (`(L + R) * 0.5` into both outputs); a **Stereo** strip passes both channels untouched.

use crate::model::{Track, TrackKind};

/// The project file's text for the format, and the engine's route format, are one type: the
/// engine folds the strip and the project file names it, so they cannot drift apart.
pub use prowave_engine::ChannelFormat;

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

/// What is on `track` says its format is, or `None` when there is nothing to read yet.
///
/// An audio track (and a Quick Sampler) is the files' channel counts: any stereo file makes
/// the strip stereo. A mapped Sampler's channels are read when its zones are decoded — the
/// engine sync sets `source_format` when the instrument lands. Anything with no file to read
/// is stereo; a kind with no strip has none.
pub fn derive_from_content(track: &Track) -> Option<ChannelFormat> {
    match format_source(track) {
        FormatFrom::AudioFileChannels => {
            let mut channels: Vec<usize> = track
                .regions
                .iter()
                .filter_map(|r| r.audio.as_ref())
                .map(|audio| audio.file.channels)
                .collect();
            // A Quick Sampler's single file (an audio track's regions are counted above).
            if let Some(crate::sampler_load::SamplerSource::Audio { path, .. }) =
                track.sampler.as_ref().map(|use_| &use_.source)
            {
                if let Ok(file) = prowave_engine::AudioFile::open(path) {
                    channels.push(file.channels);
                }
            }
            format_from_channels(&channels)
        }
        FormatFrom::SamplerSamples => None,
        FormatFrom::Stereo => Some(ChannelFormat::Stereo),
        FormatFrom::NoStrip => None,
    }
}

/// Reads the content and stores what it says in `track.source_format`, returning it. Used
/// where content arrives (an import, a new sample, a project load); `None` means there is
/// nothing to read yet, and the strip keeps its saved or default format.
pub fn set_source_format(track: &mut Track) -> Option<ChannelFormat> {
    let found = derive_from_content(track);
    track.source_format = found;
    found
}

/// Reads the format of every track whose content has not been read yet: after a project
/// loads, or after a Logic project is imported. Tracks with a saved choice still derive
/// their content's format (it is only used when no choice is saved, but it is kept true).
pub fn derive_missing_formats(p: &mut crate::model::Project) {
    for track in &mut p.tracks {
        if track.source_format.is_none() {
            track.source_format = derive_from_content(track);
        }
    }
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

    // ---------------------------------------------------------------- the model wiring

    /// A 48 kHz 32-bit float WAV with `channels` (1 or 2) and a tone in each.
    fn write_wav(path: &std::path::Path, channels: u16, frames: usize) {
        let data = u32::from(channels) * 4 * frames as u32;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&3u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&48_000u32.to_le_bytes());
        v.extend_from_slice(&(48_000u32 * u32::from(channels) * 4).to_le_bytes());
        v.extend_from_slice(&(channels * 4).to_le_bytes());
        v.extend_from_slice(&32u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            for c in 0..channels {
                let s = ((i as f32 * 0.01 + f32::from(c) * 0.2).sin()) * 0.4;
                v.extend_from_slice(&s.to_le_bytes());
            }
        }
        std::fs::write(path, v).unwrap();
    }

    #[test]
    fn an_audio_import_takes_the_files_channel_format() {
        let dir = tempfile::tempdir().unwrap();
        let mono = dir.path().join("mono.wav");
        let stereo = dir.path().join("stereo.wav");
        write_wav(&mono, 1, 4_800);
        write_wav(&stereo, 2, 4_800);
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &mono, &ctx).unwrap();
        let ti = p.tracks.len() - 1;
        assert_eq!(
            p.tracks[ti].channel_format(),
            Some(ChannelFormat::Mono),
            "a mono file makes a mono track"
        );
        assert_eq!(p.tracks[ti].format, None, "derived, not chosen by the user");
        crate::import::import_audio(&mut p, &stereo, &ctx).unwrap();
        let ti = p.tracks.len() - 1;
        assert_eq!(
            p.tracks[ti].channel_format(),
            Some(ChannelFormat::Stereo),
            "a stereo file makes a stereo track"
        );
    }

    #[test]
    fn a_stereo_file_on_a_mono_track_is_reported_and_keeps_the_strip_mono() {
        let dir = tempfile::tempdir().unwrap();
        let mono = dir.path().join("mono.wav");
        let stereo = dir.path().join("stereo.wav");
        write_wav(&mono, 1, 4_800);
        write_wav(&stereo, 2, 4_800);
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        crate::import::import_audio(&mut p, &mono, &ctx).unwrap();
        let ti = p.tracks.len() - 1;
        let target = crate::drag_drop::DropTarget {
            track: ti,
            bar: 3,
            beat: p.bar_to_beats(2.0),
        };
        let (status, select) = crate::drop_import::import(&mut p, std::slice::from_ref(&stereo), Some(target), &ctx);
        assert!(
            status.contains("stereo") && status.contains("summed"),
            "the drop says it is summed: {status}"
        );
        assert_eq!(
            p.tracks[ti].channel_format(),
            Some(ChannelFormat::Mono),
            "the drop does not rewrite the strip"
        );
        assert_eq!(
            select.first().map(|(t, _)| *t),
            Some(ti),
            "it landed on that track"
        );
        assert_eq!(p.tracks[ti].regions.len(), 2, "both regions are there");
        assert!(
            p.tracks[ti].regions.iter().any(|r| r.start_bar == 3.0),
            "the dropped region landed at bar 3"
        );
    }

    #[test]
    fn a_drop_that_cannot_be_read_leaves_the_track_alone() {
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        let ti = p.add_track(TrackKind::Audio);
        p.tracks[ti].source_format = Some(ChannelFormat::Mono);
        let target = crate::drag_drop::DropTarget {
            track: ti,
            bar: 3,
            beat: p.bar_to_beats(2.0),
        };
        let (status, select) = crate::drop_import::import(
            &mut p,
            &[std::path::PathBuf::from("/nonexistent/nope.wav")],
            Some(target),
            &ctx,
        );
        assert!(status.contains("cannot import"), "{status}");
        assert!(select.is_empty(), "nothing was added");
        assert!(
            p.tracks[ti].regions.is_empty(),
            "a failed drop inserts nothing"
        );
        assert_eq!(
            p.tracks[ti].channel_format(),
            Some(ChannelFormat::Mono),
            "and it does not touch the strip's format"
        );
    }

    #[test]
    fn a_quick_sampler_takes_its_samples_channels() {
        let dir = tempfile::tempdir().unwrap();
        let mono = dir.path().join("mono.wav");
        write_wav(&mono, 1, 4_800);
        let mut p = Project::empty();
        let ti = p.add_track(TrackKind::Instrument);
        crate::inspector::use_sampler(
            &mut p,
            ti,
            crate::sampler_load::SamplerSource::Audio {
                path: mono,
                root: 60,
                looped: false,
            },
        );
        assert_eq!(p.tracks[ti].channel_format(), Some(ChannelFormat::Mono));
    }

    #[test]
    fn a_track_with_nothing_to_read_is_stereo() {
        let p = Project::empty();
        assert_eq!(
            p.tracks[0].channel_format(),
            Some(ChannelFormat::Stereo),
            "a synth track has no file to read"
        );
    }

    #[test]
    fn the_saved_format_survives_saving_and_reopening() {
        let mut p = Project::empty();
        p.tracks[0].format = Some(ChannelFormat::Mono);
        let (doc, _media) = crate::project_io::to_doc(&p);
        assert_eq!(
            doc.tracks[0].format.as_deref(),
            Some("mono"),
            "the project file names the choice"
        );
        let dir = tempfile::tempdir().unwrap();
        let (loaded, _warnings) =
            crate::project_io::from_doc(&doc, dir.path(), &egui::Context::default());
        assert_eq!(loaded.tracks[0].format, Some(ChannelFormat::Mono));
        assert_eq!(
            loaded.tracks[0].channel_format(),
            Some(ChannelFormat::Mono),
            "the saved choice wins after a reload"
        );
    }
}
