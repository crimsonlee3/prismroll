//! Which architectures a plug-in's binary holds.
//!
//! A CLAP or VST3 file is a bundle whose executable can be read directly; an Audio Unit is the
//! same, once its component bundle is known (see `au::intel_only_audio_units`). A binary that is
//! x86_64 with no arm64 slice cannot run natively on an Apple-silicon Mac, and the app says so
//! instead of letting a refusal be the first sign (`is_intel_only` in the app).
//!
//! Only the Mach-O header and a fat file's table are read — a plug-in binary can be hundreds of
//! megabytes — and a file whose header cannot be read is **not** marked: a plug-in is never
//! labelled Intel on a guess.
use std::path::Path;

/// Whether the binary at `path` can only run as Intel: it holds an x86_64 slice and no arm64 one.
/// `path` is a plug-in file, or a bundle (its `Contents/MacOS` executable is read).
pub fn intel_only(path: &Path) -> bool {
    let binary = if path.is_dir() {
        let macos = path.join("Contents").join("MacOS");
        let Ok(entries) = std::fs::read_dir(&macos) else {
            return false;
        };
        let Some(file) = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .find(|path| path.is_file())
        else {
            return false;
        };
        file
    } else {
        path.to_path_buf()
    };
    let mut head = [0u8; 4096];
    let read = std::fs::File::open(&binary)
        .and_then(|mut file| std::io::Read::read(&mut file, &mut head))
        .unwrap_or(0);
    head_intel_only(&head[..read])
}

/// Whether a Mach-O file's header says Intel-only: (x86_64 slice, no arm64 slice). Unrecognised
/// bytes are `false` — not a guess.
pub fn head_intel_only(head: &[u8]) -> bool {
    let (x86_64, arm64) = arches(head);
    x86_64 && !arm64
}

/// The architectures a Mach-O file holds: (x86_64, arm64). Only the header and a fat file's table
/// are looked at; anything unrecognised is (false, false).
pub fn arches(head: &[u8]) -> (bool, bool) {
    const CPU_X86_64: u32 = 0x0100_0007;
    const CPU_ARM64: u32 = 0x0100_000c;
    let be = |at: usize| -> Option<u32> {
        head.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let le = |at: usize| -> Option<u32> {
        head.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    // A thin file: MH_MAGIC_64 / MH_MAGIC, little-endian on disk, with its one CPU type.
    if matches!(le(0), Some(0xfeed_facf) | Some(0xfeed_face)) {
        let cpu = le(4).unwrap_or(0);
        return (cpu == CPU_X86_64, cpu == CPU_ARM64);
    }
    // A fat (universal) file: FAT_MAGIC (or FAT_MAGIC_64), big-endian, then one entry per
    // architecture with its CPU type first.
    let stride = match be(0) {
        Some(0xcafe_babe) => 20,
        Some(0xcafe_babf) => 32,
        _ => return (false, false),
    };
    let mut x86_64 = false;
    let mut arm64 = false;
    for index in 0..be(4).unwrap_or(0).min(64) as usize {
        match be(8 + index * stride) {
            Some(CPU_X86_64) => x86_64 = true,
            Some(CPU_ARM64) => arm64 = true,
            _ => {}
        }
    }
    (x86_64, arm64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reader behind the Intel-only mark: an x86_64-only binary is marked, a universal or
    /// arm64 one is not, and an unreadable file is not guessed at.
    #[test]
    fn only_an_x86_64_binary_without_arm64_is_intel_only() {
        let dir = std::env::temp_dir().join(format!("prowave-arch-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let thin = |cpu: u32| {
            let mut v = vec![0xcf, 0xfa, 0xed, 0xfe];
            v.extend(cpu.to_le_bytes());
            v
        };
        let fat = |cpus: &[u32]| {
            let mut v = 0xcafe_babeu32.to_be_bytes().to_vec();
            v.extend((cpus.len() as u32).to_be_bytes());
            for cpu in cpus {
                v.extend(cpu.to_be_bytes());
                v.extend([0u8; 16]);
            }
            v
        };
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        assert!(intel_only(&write("intel", &thin(0x0100_0007))), "x86_64 only");
        assert!(!intel_only(&write("native", &thin(0x0100_000c))), "arm64 only");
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
        let bundle = dir.join("Thing.component");
        std::fs::create_dir_all(bundle.join("Contents").join("MacOS")).unwrap();
        std::fs::write(bundle.join("Contents").join("MacOS").join("Thing"), thin(0x0100_0007)).unwrap();
        assert!(intel_only(&bundle), "an Audio Unit bundle's executable");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
