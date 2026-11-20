// Copyright (C) 2026 ItsAlphaNeon, and the Pro Wave contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! FL Studio-style piano roll tools for Pro Wave, ported from Lemon Studio / ML Studio
//! (https://github.com/ItsAlphaNeon/Lemon-Studio, GPL-3.0-or-later): Arpeggiate, Chop, Claw machine,
//! Flip, LFO, Limit, Quantize, Randomize, Strum and the small note edits. Every tool is a function
//! from notes to notes, free of any window; times are ticks at a given PPQ.

pub mod arpeggiate;
pub mod chop;
pub mod chords;
pub mod claw;
pub mod edit;
pub mod flip;
pub mod flp;
pub mod lfo;
pub mod limit;
pub mod quantize;
pub mod randomize;
pub mod strum;

/// FL Studio's installed data folder: `$OPENSTUDIO_FACTORY`, else the newest FL Studio app on a
/// Mac (`/Applications/FL Studio*.app/Contents/Resources/FL`), else `C:\Program Files\Image-Line\FL Studio*`.
/// The Arpeggiate, Chop and Quantize patterns are read from its `Data/Patches/Scores`.
pub fn fl_dir() -> std::path::PathBuf {
    use std::path::PathBuf;
    if let Some(p) = std::env::var_os("OPENSTUDIO_FACTORY") {
        return PathBuf::from(p);
    }
    let newest = |root: PathBuf, inside: &str| -> Option<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("FL Studio"))
            })
            .map(|p| p.join(inside))
            .filter(|p| p.join("Data").is_dir())
            .collect();
        found.sort();
        found.pop()
    };
    newest(PathBuf::from("/Applications"), "Contents/Resources/FL")
        .or_else(|| {
            let pf = std::env::var_os("ProgramFiles")
                .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from);
            newest(pf.join("Image-Line"), "")
        })
        .unwrap_or_else(|| PathBuf::from("/Applications/FL Studio 2025.app/Contents/Resources/FL"))
}

/// Channel control-lane parameter numbers (FL's channel automation: pan, volume, pitch).
pub struct ControlPoint;
impl ControlPoint {
    pub const VOLUME: u16 = 0;
    pub const PAN: u16 = 1;
    pub const PITCH: u16 = 4;
}

/// The highest key the piano roll shows (B10).
pub const TOP_KEY: i32 = 131;

/// A note with FL Studio's per-note properties (spec: Lemon Studio flp/events/patterns.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Note {
    /// Independent Lemon Sampler voice drive, 0 (bypass) to 127.
    pub drive: u8,
    /// Immutable per-note expression record; zero means no expression.
    pub expression: u32,
    pub position: u32,
    /// 0 for a plain step.
    pub length: u32,
    pub channel: u16,
    /// MIDI-style key; 60 = C5.
    pub key: u16,
    /// 120 = centered.
    pub fine_pitch: u8,
    pub release: u8,
    /// 64 = centered.
    pub pan: u8,
    pub velocity: u8,
    pub mod_x: u8,
    pub mod_y: u8,
    /// Record flags (patterns.md: 0x4000 always, 0x0008 = slide); kept as read.
    pub flags: u16,
    /// Byte 19: colour group in the low nibble, `MUTED` bit; other bits kept as read.
    pub group: u8,
    /// Unknown record bytes 14–15, kept as read.
    pub unk14: u16,
    /// Note repeat index 0..=14 (byte 17; 0 = off; spec: flp/events/patterns.md).
    pub repeat: u8,
}

impl Note {
    /// Byte-19 bit of a muted note (spec: flp/events/patterns.md, note flags).
    pub const MUTED: u8 = 0x20;

    pub fn muted(&self) -> bool {
        self.group & Self::MUTED != 0
    }

    /// Flag of a slide note (spec: flp/events/patterns.md, note flags).
    pub const SLIDE: u16 = 0x0008;

    /// A slide note: it makes no sound and glides the channel's sounding voices (spec: audio/song-structure.md
    /// "Slide notes").
    pub fn slide(&self) -> bool {
        self.flags & Self::SLIDE != 0
    }

    /// Byte-19 value of a note's own portamento switch (spec: audio/note-rules.md, "A note's own portamento switch").
    pub const PORTA: u8 = 0x10;

    /// The note's own portamento switch: it inverts the channel's portamento for this note (spec: as above).
    pub fn porta(&self) -> bool {
        self.group & Self::PORTA != 0
    }

    pub fn set_slide(&mut self, on: bool) {
        if on {
            self.flags |= Self::SLIDE;
        } else {
            self.flags &= !Self::SLIDE;
        }
    }

    pub fn set_porta(&mut self, on: bool) {
        if on {
            self.group |= Self::PORTA;
        } else {
            self.group &= !Self::PORTA;
        }
    }

    /// Highest repeat index (spec: flp/events/patterns.md, note repeat table).
    pub const MAX_REPEAT: u8 = 14;

    /// Spacing of the repeat in ticks at `ppq`, `None` when the note doesn't repeat. The table is the
    /// interval of each repeat name at PPQ 96 (derived from the names; the audible spacing is unverified).
    pub fn repeat_ticks(&self, ppq: u16) -> Option<u32> {
        const AT_96: [u32; 15] = [0, 96, 72, 64, 48, 36, 32, 24, 18, 16, 12, 9, 8, 6, 4];
        let base = *AT_96.get(usize::from(self.repeat))?;
        (base > 0).then(|| (base * u32::from(ppq) / 96).max(1))
    }

    pub fn set_muted(&mut self, on: bool) {
        if on {
            self.group |= Self::MUTED;
        } else {
            self.group &= !Self::MUTED;
        }
    }

    /// A step-sequencer step with default parameters.
    pub fn step(channel: u16, position: u32) -> Self {
        Note {
            drive: 0,
            expression: 0,
            position,
            length: 0,
            channel,
            key: 60,
            fine_pitch: 120,
            release: 64,
            pan: 64,
            velocity: 100,
            mod_x: 128,
            mod_y: 128,
            flags: 0x4000,
            group: 0,
            unk14: 0,
            repeat: 0,
        }
    }
}

/// What the event panel edits (spec: ui/piano-roll.md §7a, §7b). The first seven are note properties, the
/// last three edit the pattern's channel control points.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    Drive,
    Velocity,
    Pan,
    Release,
    Cutoff,
    Resonance,
    FinePitch,
    Repeat,
    ChanPan,
    ChanVolume,
    ChanPitch,
}

impl Lane {
    /// Menu order: note properties (the first `NOTE_LANES`), then channel controls.
    pub const ALL: [Lane; 11] = [
        Lane::Pan,
        Lane::Velocity,
        Lane::Release,
        Lane::Cutoff,
        Lane::Resonance,
        Lane::FinePitch,
        Lane::Repeat,
        Lane::Drive,
        Lane::ChanPan,
        Lane::ChanVolume,
        Lane::ChanPitch,
    ];
    pub const NOTE_LANES: usize = 8;
    /// Dimmed name over the panel.
    pub fn name(self) -> &'static str {
        match self {
            Lane::Drive => "Note drive",
            Lane::Velocity => "Velocity",
            Lane::Pan => "Pan",
            Lane::Release => "Release",
            Lane::Cutoff => "Filter cutoff",
            Lane::Resonance => "Filter resonance",
            Lane::FinePitch => "Fine pitch",
            Lane::Repeat => "Repeat",
            Lane::ChanPan => "Channel panning",
            Lane::ChanVolume => "Channel volume",
            Lane::ChanPitch => "Channel pitch",
        }
    }
    /// Entry in the Control menu.
    pub fn menu_name(self) -> &'static str {
        match self {
            Lane::Drive => "Note drive (Sampler)",
            Lane::Velocity => "Note velocity",
            Lane::Pan => "Note pan",
            Lane::Release => "Note release",
            Lane::Cutoff => "Note filter cutoff frequency",
            Lane::Resonance => "Note filter resonance (Q)",
            Lane::FinePitch => "Note fine pitch",
            Lane::Repeat => "Note repeat",
            Lane::ChanPan => "Channel panning",
            Lane::ChanVolume => "Channel volume",
            Lane::ChanPitch => "Channel pitch",
        }
    }
    /// Edits control points of the channel instead of note properties.
    pub fn is_channel(self) -> bool {
        matches!(self, Lane::ChanPan | Lane::ChanVolume | Lane::ChanPitch)
    }
    /// Parameter id of a channel lane in event 223 (spec: flp/events/patterns.md).
    pub fn param(self) -> Option<u16> {
        match self {
            Lane::ChanVolume => Some(ControlPoint::VOLUME),
            Lane::ChanPan => Some(ControlPoint::PAN),
            Lane::ChanPitch => Some(ControlPoint::PITCH),
            _ => None,
        }
    }
    pub fn get(self, n: &Note) -> u8 {
        match self {
            Lane::Velocity => n.velocity,
            Lane::Pan => n.pan,
            Lane::Release => n.release,
            Lane::Cutoff => n.mod_x,
            Lane::Resonance => n.mod_y,
            Lane::FinePitch => n.fine_pitch,
            Lane::Drive => n.drive,
            Lane::Repeat => n.repeat,
            _ => 0,
        }
    }
    pub fn set(self, n: &mut Note, v: u8) {
        match self {
            Lane::Velocity => n.velocity = v,
            Lane::Pan => n.pan = v,
            Lane::Release => n.release = v,
            Lane::Cutoff => n.mod_x = v,
            Lane::Resonance => n.mod_y = v,
            Lane::FinePitch => n.fine_pitch = v,
            Lane::Drive => n.drive = v.min(127),
            Lane::Repeat => n.repeat = v,
            _ => {}
        }
    }
    /// Value at the top of the panel: the property's full scale.
    pub fn scale(self) -> f32 {
        match self {
            Lane::Velocity | Lane::Pan | Lane::Release => 128.0,
            Lane::Cutoff | Lane::Resonance => 256.0,
            Lane::FinePitch => 240.0,
            Lane::Drive => 127.,
            Lane::Repeat => 14.0,
            _ => 1.0,
        }
    }
    pub fn max(self) -> f32 {
        self.scale().min(255.0)
    }
    /// Bipolar lanes draw their stem from the centre line.
    pub fn center(self) -> Option<u8> {
        match self {
            Lane::Pan => Some(64),
            Lane::Cutoff | Lane::Resonance => Some(128),
            Lane::FinePitch => Some(120),
            _ => None,
        }
    }
}
