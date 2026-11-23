//! What a drop does to an audio file's raw material: time-stretch it to the project tempo and
//! convert it to the project's sample rate (Q21).
//!
//! The file on disk is never rewritten. When a choice needs a converted file, it is written to
//! the app's cache (`<config>/prowave/imported/<key>/<name>`) at the project's sample rate, and
//! the region points at that copy; "keep original" points at the user's file, untouched. A file
//! already at the project rate and tempo is used as it is.
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// What the import question found out about a file, to decide whether it has anything to ask.
#[derive(Clone, Debug, PartialEq)]
pub struct Inspection {
    pub file_rate: u32,
    /// The tempo the file's own analysis found, if it found one.
    pub file_bpm: Option<f64>,
    /// The sample rate the project plays at.
    pub session_rate: u32,
    /// The project tempo at the drop's bar.
    pub project_bpm: f64,
}

impl Inspection {
    /// Whether converting the sample rate would change anything.
    pub fn convert_applies(&self) -> bool {
        self.file_rate != self.session_rate
    }

    /// Whether stretching to the project tempo would change anything: the file has a detected
    /// tempo and it is not already the project's.
    pub fn stretch_applies(&self) -> bool {
        self.stretch_factor().is_some()
    }

    /// The factor that makes the file's beats the project's beats: its tempo over the
    /// project's (a 100 BPM loop in a 120 BPM project is 100/120 = 0.83, shorter).
    pub fn stretch_factor(&self) -> Option<f64> {
        let bpm = self.file_bpm?;
        if !(bpm.is_finite() && bpm > 0.0 && self.project_bpm.is_finite() && self.project_bpm > 0.0)
        {
            return None;
        }
        let factor = bpm / self.project_bpm;
        ((factor - 1.0).abs() > 0.0005).then_some(factor)
    }
}

/// Reads a file and decides what the import could ask. `Err` when the file cannot be opened;
/// the caller names it and leaves the others to land.
pub fn inspect(path: &Path, session_rate: u32, project_bpm: f64) -> Result<Inspection, String> {
    let file = prowave_engine::AudioFile::open(path).map_err(|e| e.to_string())?;
    // The tempo is expensive (it decodes the file once); only ask when the rate alone would
    // not be enough to make the file match the project.
    let file_bpm = file.analyze().ok().and_then(|a| a.tempo.map(|t| t.bpm));
    Ok(Inspection {
        file_rate: file.sample_rate,
        file_bpm,
        session_rate,
        project_bpm,
    })
}

/// The file the region should use: the original when neither choice needs work, else a
/// converted copy at `session_rate` (and the stretched length).
pub fn prepare(
    path: &Path,
    session_rate: u32,
    project_bpm: f64,
    stretch: bool,
    convert: bool,
    cache: &Path,
) -> Result<PathBuf, String> {
    let inspection = inspect(path, session_rate, project_bpm)?;
    let factor = if stretch {
        inspection.stretch_factor()
    } else {
        None
    };
    let rate_work = convert && inspection.convert_applies();
    if factor.is_none() && !rate_work {
        return Ok(path.to_path_buf());
    }
    render(path, session_rate, factor, cache)
}

/// Writes a copy of `path` at `rate`, time-stretched by `factor` first when one is given.
/// Returns the copy; the source is only read. Exposed for the tests and the import question.
pub fn render(
    path: &Path,
    rate: u32,
    factor: Option<f64>,
    cache: &Path,
) -> Result<PathBuf, String> {
    let file = prowave_engine::AudioFile::open(path).map_err(|e| e.to_string())?;
    let (mut samples, source_rate) = file.decode_stereo().map_err(|e| e.to_string())?;
    if let Some(factor) = factor {
        samples = prowave_stretch::stretch(&samples, 2, factor).map_err(|e| e.to_string())?;
    }
    let in_frames = samples.len() / 2;
    let target_rate = rate.max(1);
    let target_frames = if source_rate == target_rate {
        in_frames
    } else {
        ((in_frames as f64) * f64::from(target_rate) / f64::from(source_rate.max(1))).round() as usize
    };
    let resampled = if source_rate == target_rate {
        samples
    } else {
        linear_resample(&samples, in_frames, target_frames)
    };
    let dir = cache_dir(cache, path, factor);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("import.wav");
    let out = dir.join(name);
    prowave_engine::write_wav(&out, &resampled, target_rate).map_err(|e| e.to_string())?;
    Ok(out)
}

/// `<cache>/<hash of the source, rate and stretch>`: a converted copy is reused for the same
/// source and choices instead of being written again.
fn cache_dir(cache: &Path, path: &Path, factor: Option<f64>) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    factor.map(f64::to_bits).hash(&mut hasher);
    cache.join(format!("{:016x}", hasher.finish()))
}

/// The app's conversion cache: `<config>/prowave/imported`. Tests never write to the user's
/// settings: they get a temporary cache instead.
pub fn cache_root() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join("prowave-test-imported"));
    }
    Some(crate::recent_files::config_dir()?.join("prowave").join("imported"))
}

/// Linear resampling, the same interpolation the disk thread uses for playback: the import's
/// copy is at the project rate so streaming it needs no resampler at all.
fn linear_resample(input: &[f32], in_frames: usize, out_frames: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(out_frames * 2);
    if in_frames == 0 || out_frames == 0 {
        return out;
    }
    let ratio = in_frames as f64 / out_frames as f64;
    for i in 0..out_frames {
        let src = i as f64 * ratio;
        let i0 = src.floor() as usize;
        let i1 = (i0 + 1).min(in_frames - 1);
        let t = (src - i0 as f64) as f32;
        for ch in 0..2 {
            let a = input[i0 * 2 + ch];
            let b = input[i1 * 2 + ch];
            out.push(a + (b - a) * t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stereo WAV of `secs` seconds at `rate`, a quiet sine so the analysis has something.
    fn wav(dir: &Path, name: &str, rate: u32, secs: f64) -> PathBuf {
        let frames = (secs * f64::from(rate)).round() as usize;
        let mut v = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin() * 0.2;
            v.push(s);
            v.push(s);
        }
        let path = dir.join(name);
        prowave_engine::write_wav(&path, &v, rate).unwrap();
        path
    }

    #[test]
    fn a_44_1_file_into_a_48_project_lines_up_sample_accurately_when_converted() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let src = wav(dir.path(), "loop.wav", 44_100, 1.0);
        let before = std::fs::read(&src).unwrap();
        let out = prepare(&src, 48_000, 120.0, false, true, &cache).unwrap();
        assert_ne!(out, src, "a converted copy is used");
        assert_eq!(
            std::fs::read(&src).unwrap(),
            before,
            "keep-original's source is not rewritten"
        );
        let file = prowave_engine::AudioFile::open(&out).unwrap();
        assert_eq!(file.sample_rate, 48_000);
        assert_eq!(
            file.frames,
            48_000,
            "one second at the project rate is 48000 frames exactly"
        );
    }

    #[test]
    fn keeping_the_original_returns_the_source_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let src = wav(dir.path(), "loop.wav", 44_100, 1.0);
        let before = std::fs::read(&src).unwrap();
        let out = prepare(&src, 48_000, 120.0, false, false, &cache).unwrap();
        assert_eq!(out, src);
        assert_eq!(std::fs::read(&src).unwrap(), before);
        assert!(!cache.exists(), "nothing was written");
    }

    #[test]
    fn a_100_bpm_loop_in_a_120_bpm_project_is_stretched_shorter_by_five_sixths() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let src = wav(dir.path(), "loop.wav", 48_000, 2.0);
        let out = render(&src, 48_000, Some(100.0 / 120.0), &cache).unwrap();
        let file = prowave_engine::AudioFile::open(&out).unwrap();
        assert_eq!(file.sample_rate, 48_000);
        let ratio = file.duration_secs() / 2.0;
        assert!(
            (ratio - 100.0 / 120.0).abs() < 0.01,
            "the stretched copy is {ratio:.3} of the original"
        );
    }

    #[test]
    fn the_inspection_offers_only_what_would_change_the_file() {
        let at_48 = Inspection {
            file_rate: 48_000,
            file_bpm: Some(120.0),
            session_rate: 48_000,
            project_bpm: 120.0,
        };
        assert!(!at_48.convert_applies() && !at_48.stretch_applies());
        let at_44 = Inspection {
            file_rate: 44_100,
            ..at_48.clone()
        };
        assert!(at_44.convert_applies());
        let half = Inspection {
            file_bpm: Some(60.0),
            ..at_48
        };
        assert_eq!(half.stretch_factor(), Some(0.5));
    }
}
