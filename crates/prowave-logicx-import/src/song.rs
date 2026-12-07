//! Reading the musical content of a Logic `ProjectData`: tempo and signature maps, the marker
//! track, the cycle locators, the arrange tracks, MIDI regions with their notes and controllers,
//! and audio regions with the files they play.
//!
//! The layout follows Jon Kubis's LogicProFormatWriter (MIT), `PROJECTDATA_FORMAT.md`:
//! a 24-byte root header, then a flat list of records (`tag`, 36-byte header, payload size at
//! +0x1c). Everything placed in time is a typed event in an event sequence (`qSvE`):
//! tempo points (`0x60`), signature changes (`0x30`), markers (`0x12`), region placements
//! (`0x20` MIDI, `0x24` audio, 80 bytes, track number at +0x14) and the notes of a region
//! (`0x90`, 32 bytes, in the sequence that shares the region's cluster index). Positions are
//! 960 PPQ ticks: regions count from 34560, tempo points, signature changes, markers and notes
//! from 38400.
//!
//! A sequence payload is 16-byte lines: a line whose byte 7 has its top bit clear starts an
//! event (kind `u16` at +0, tick `u32` at +4, flags at +15); a line whose byte 7 has it set
//! continues the event before it (a `0x88` data line, a tempo curve's `0xb4` line), and a
//! `0xf1` event ends the sequence. Reading one event per fixed stride (the old 32-byte tempo
//! walk) drops every point after the first.
//!
//! The file is untrusted: every read is bounds-checked, counts are capped, and a record walk
//! that goes out of step stops with an error instead of guessing.

use std::fmt;

/// Ticks per quarter note.
pub const PPQ: u32 = 960;
const MAGIC: [u8; 4] = [0x23, 0x47, 0xC0, 0xAB];
const ROOT_HEADER: usize = 24;
const RECORD_HEADER: usize = 0x24;
/// Region placements count from here (bar 1 = 34560 = 9 bars of 4/4).
const REGION_ORIGIN: u32 = 34_560;
/// Tempo points, signature changes and notes count from here.
const EVENT_ORIGIN: u32 = 38_400;
/// The arrange folder's cluster: its event sequence holds the region placements.
const ARRANGE: u32 = 0x40000;
const MAX_TRACKS: usize = 2000;
const MAX_REGIONS: usize = 100_000;
const MAX_EVENTS: usize = 2_000_000;

/// Why a `ProjectData` could not be read.
#[derive(Clone, Debug, PartialEq)]
pub enum SongError {
    /// The first four bytes are not Logic's.
    BadMagic,
    /// The record walk went out of step at this offset.
    Corrupt(usize),
}

impl fmt::Display for SongError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SongError::BadMagic => write!(f, "not a Logic ProjectData file"),
            SongError::Corrupt(at) => write!(f, "ProjectData is damaged near byte {at}"),
        }
    }
}

/// A note in a MIDI region: start (ticks from the region's start), pitch, velocity, length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub tick: u32,
    pub pitch: u8,
    pub velocity: u8,
    pub length: u32,
}

/// A tempo point (Logic: a node of the Tempo track): ticks from bar 1, quarter notes per
/// minute, and whether Logic generated it for a ramp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TempoPoint {
    /// Ticks from bar 1 (the first point is at 0).
    pub tick: u32,
    pub bpm: f64,
    /// Head byte 15 bit 0x40: a point Logic generated for a ramp, not one the user placed.
    /// Logic stores a tempo *curve* as a run of these sampled points, not as a slope.
    pub ramp: bool,
}

/// A marker on the Marker track (Logic: Global Tracks > Marker).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    /// Ticks from bar 1.
    pub tick: u32,
    pub name: String,
    /// The length Logic stores, in ticks; 1 is its "to the next marker" length (shown as ∞).
    pub length: u32,
}

/// The cycle (left/right locators) and whether Cycle mode is on, in ticks from bar 1.
///
/// Logic stores the two locators swapped when the Skip Cycle button moved them (there is no
/// skip flag): `right < left` is a project saved in that state, kept as stored here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cycle {
    pub left: u32,
    pub right: u32,
    pub on: bool,
}

/// A controller, pitch bend or channel pressure event in a MIDI region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Controller number and value.
    Cc {
        tick: u32,
        number: u8,
        value: u8,
    },
    /// 0..=16383, centre 8192.
    PitchBend {
        tick: u32,
        value: u16,
    },
    ChannelPressure {
        tick: u32,
        value: u8,
    },
}

/// A MIDI region.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MidiRegion {
    pub name: String,
    /// Ticks from bar 1.
    pub start: u32,
    /// Length in ticks.
    pub length: u32,
    /// Logic's region colour, as the palette index it stores (never RGB). A colour chosen in
    /// Logic's Color window is `24 + swatch`; Logic's automatic colours are below 24 (9 on a
    /// MIDI region, 16 on an audio region, measured on real saves). 0 when the record carries
    /// no colour byte.
    pub color: u8,
    pub notes: Vec<Note>,
    pub controls: Vec<Control>,
    /// Logic's region Mute (Ctrl+M): the byte 0x4e past the region record's padded name is
    /// 1. Measured on `PR-Mute` (one region muted between two saves); across Carey Cupid and
    /// My Sins it is only ever 0 or 1 there.
    pub muted: bool,
}

/// An audio region: where it sits and the part of its file it plays.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AudioRegion {
    pub name: String,
    /// Ticks from bar 1.
    pub start: u32,
    /// Logic's region colour palette index (see [`MidiRegion::color`]); 16 is Logic's
    /// automatic audio-region colour.
    pub color: u8,
    /// The file's name and the folder Logic recorded for it (relative `Audio Files`, or a
    /// path).
    pub file_name: String,
    pub folder: String,
    /// The first sample of the file the region plays, and how many.
    pub trim_in: u32,
    pub frames: u32,
    /// The file's sample rate.
    pub sample_rate: u32,
}

/// What kind of track: one with MIDI regions (or none), or one with audio regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Instrument,
    Audio,
}

/// The kind of mixer channel a channel strip is (`OCuA`'s type byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripKind {
    Audio,
    Input,
    Aux,
    Instrument,
    Output,
    Bus,
    Master,
    Rewire,
}

impl StripKind {
    fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            0x40 => Self::Audio,
            0x41 | 0x49 => Self::Input,
            0x42 => Self::Aux,
            0x43 => Self::Instrument,
            0x44 | 0x4c => Self::Output,
            0x45 => Self::Bus,
            0x46 => Self::Master,
            0x4b => Self::Rewire,
            _ => return None,
        })
    }
}

/// What a channel strip's insert plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginKind {
    /// One of Logic's own plug-ins: only its display name is stored (the `GAME` tag).
    Native,
    /// A third-party Audio Unit, stored as its `type`/`subtype`/`manufacturer` four-character
    /// codes (in the file byte-reversed; here they are the readable codes, e.g. `aufx`).
    AudioUnit {
        type_code: String,
        subtype: String,
        manufacturer: String,
    },
}

impl PluginKind {
    /// The id the plug-in host knows an Audio Unit by: its three codes as hexadecimal, which
    /// is the `id` a scanned Audio Unit gets in `prowave-plugin-host`.
    pub fn audio_unit_id(&self) -> Option<String> {
        let Self::AudioUnit {
            type_code,
            subtype,
            manufacturer,
        } = self
        else {
            return None;
        };
        let code = |text: &str| -> Option<String> {
            let bytes = text.as_bytes();
            (bytes.len() == 4).then(|| bytes.iter().map(|b| format!("{b:02x}")).collect())
        };
        Some(format!(
            "{}:{}:{}",
            code(type_code)?,
            code(subtype)?,
            code(manufacturer)?
        ))
    }

    /// The identity in one line, for a report.
    pub fn describe(&self) -> String {
        match self {
            Self::Native => "Logic plug-in".to_string(),
            Self::AudioUnit {
                type_code,
                subtype,
                manufacturer,
            } => format!("Audio Unit {type_code}/{subtype}/{manufacturer}"),
        }
    }
}

/// One send of a channel strip (Logic: a "Bus N" send with its level knob).
///
/// Logic stores every send as its own `UCuA` record of 80 bytes with class 0 (a plug-in insert
/// has class 1 or 2 and a `0x1235` magic in the same place), owned by the strip's ordinal. The
/// destination is `0x21 + bus`; the level is Logic's fader byte in two places (`0 = -inf`,
/// `0x5a = 0 dB`, `0x7f = +6 dB`). See `docs/logic-import/ROUTING-FORMAT.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Send {
    /// The send slot, 0 first, as Logic orders them.
    pub slot: u16,
    /// Destination bus, 1..=256.
    pub bus: u16,
    /// Logic's fader byte for the send level: 0 is -inf, `0x5a` is 0 dB, `0x7f` is +6 dB.
    /// [`Send::level_db`] turns it into decibels.
    pub level_byte: u8,
    /// Whether the send is pre-fader. Logic's save carries a byte that differs by nothing but
    /// the destination in every capture measured, so the pre/post flag is **not decoded**: this
    /// is `None`, and the importer places the send post-fader and says so in the report.
    pub pre: Option<bool>,
}

impl Send {
    /// The send level in dB, from Logic's fader byte. The calibration points are the ones the
    /// reference converter measured against Logic saves (0x1B = -20.5 dB, 0x26 = -14.7,
    /// 0x29 = -13.4, 0x3F = -6.0, 0x4B = -3.0, 0x5A = 0, 0x6A = +3, 0x7F = +6); between two
    /// points the byte moves in a straight line, as the writer assumes. Below the first point
    /// the line is extended (the taper is steeper there, so a very low send is approximated).
    pub fn level_db(&self) -> f32 {
        const POINTS: [(u8, f32); 8] = [
            (0x1b, -20.5),
            (0x26, -14.7),
            (0x29, -13.4),
            (0x3f, -6.0),
            (0x4b, -3.0),
            (0x5a, 0.0),
            (0x6a, 3.0),
            (0x7f, 6.0),
        ];
        let byte = self.level_byte;
        if byte == 0 {
            return f32::NEG_INFINITY;
        }
        let first = POINTS[0];
        let last = POINTS[POINTS.len() - 1];
        if byte <= first.0 {
            let (_, db0) = first;
            let (b1, db1) = POINTS[1];
            let slope = (db1 - db0) / f32::from(b1 - first.0);
            return db0 + slope * f32::from(first.0 - byte);
        }
        if byte >= last.0 {
            return last.1;
        }
        for pair in POINTS.windows(2) {
            let ((b0, db0), (b1, db1)) = (pair[0], pair[1]);
            if (b0..=b1).contains(&byte) {
                let t = f32::from(byte - b0) / f32::from(b1 - b0);
                return db0 + (db1 - db0) * t;
            }
        }
        last.1
    }
}

/// One plug-in on a channel strip's insert rack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInsert {
    /// The insert slot, 0 first.
    pub slot: u16,
    /// The display name Logic shows ("Channel EQ", "Pro-Q 4").
    pub name: String,
    pub plugin: PluginKind,
    /// The preset file the strip has loaded (`.pst`, `.aupreset`, `.exs`), when there is one.
    pub preset: String,
    /// Audio files the plug-in's saved state names (an instrument's samples), as written: a
    /// file name inside the bundle or a path. Best effort: only an XML `.aupreset` or a
    /// printable file name is recovered; an opaque state gives none.
    pub samples: Vec<String>,
    /// An Audio Unit's saved state — the `.aupreset` property list Logic keeps after the
    /// insert's fixed fields — so the importer can give the plug-in its saved settings. `None`
    /// for Logic's own plug-ins and for an AU saved without one.
    pub state: Option<Vec<u8>>,
    /// A Logic stock plug-in's state: the "GAMETSPP" preset envelope (24-byte header — file
    /// size, version, parameter count, magic, flags — then little-endian float32 parameter
    /// values) that a `GAME` insert carries at payload +0xAC. `None` for Audio Units, for a
    /// native insert that carries no preset envelope, and when the envelope's header does not
    /// add up. The bytes are kept whole so the importer decodes the same bytes Logic wrote;
    /// the stock plug-in map lives in the app (ticket X2).
    pub native_state: Option<Vec<u8>>,
}

/// One mixer channel strip: its identity, the plug-ins in its insert rack, and where its audio
/// goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    /// The strip's own ordinal in the mixer strip pool — the key `UCuA` inserts use.
    pub ordinal: u32,
    /// The Environment channel the strip belongs to (`ivnE` slot), when the strip's UUID
    /// matches an Environment object. This is what an arrange track points at, so it is the
    /// strip identity to match a track on — not the strip's position in the file.
    pub channel: Option<u32>,
    pub name: String,
    pub kind: StripKind,
    pub inserts: Vec<PluginInsert>,
    /// Whether Logic has the strip in use (`OCuA` payload +0x18 is non-zero). The mixer
    /// pre-allocates Aux 1/Aux 2, Inputs and Outputs inactive; an inactive strip is not part of
    /// the project's mixer.
    pub active: bool,
    /// Where the strip's signal goes: `0` is Stereo Out, `1..=256` is that bus number, and
    /// `0xffff` is "No Output" (an Input or Bus strip). [`Strip::output_bus`] reads it.
    pub output: u16,
    /// For an Aux strip, the bus it listens to, as a bus number. `None` for every other strip,
    /// and for an Aux with no input (`0` or `0xffff`, the inactive pre-allocated ones).
    pub aux_bus: Option<u16>,
    /// The strip's sends, strongest slot first (Logic's own slot order).
    pub sends: Vec<Send>,
    /// The strip's Mute button (`OCuA` payload +0x5a, bit 0). Measured by saving one project
    /// twice in Logic 11.2, the second time with one track's M on: that byte alone flipped
    /// 0 -> 1 on that track's strip (`PR-Mute`).
    pub muted: bool,
}

impl Strip {
    /// The bus this strip plays into (`0` is Stereo Out), or why the code is not understood.
    ///
    /// Logic 11 stores the bus **number** directly (`5` is Bus 5). The `0x10 + N` / `0x0f + N` /
    /// `0x21 + N` forms in `docs/logic-import/ROUTING-FORMAT.md` came from the reference
    /// converter's captures, not from a save Logic wrote: across the 33 projects in
    /// `~/Music/Logic` every output, Aux input and send destination is a plain bus number
    /// (outputs 5/6/7/8, Aux inputs 8/9/18/11, sends 10..21). Reading those as `N - base`
    /// dropped every send and left every Aux listening to no bus.
    pub fn output_bus(&self) -> Result<u16, String> {
        match self.output {
            0 => Ok(0),
            1..=256 => Ok(self.output),
            0xffff => Err("No Output".to_string()),
            other => Err(format!("unknown output code 0x{other:04x}")),
        }
    }
}

/// An arrange track, in the order Logic shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    /// The Environment channel slot this track's channel points at (`karT` channel index
    /// `>> 16`), matched against [`Strip::channel`]. 0 when the row names no channel.
    pub channel: u32,
    pub midi: Vec<MidiRegion>,
    pub audio: Vec<AudioRegion>,
    /// Hidden with Logic's Hide (H) button: arrange row byte 0x27, bit 0x04. Measured on
    /// `PR-Mute`: hiding one track between two saves set that bit on its row alone (0x26, 0x4c
    /// and 0x4f moved with the track selection).
    pub hidden: bool,
}

/// The musical content of a project.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Song {
    /// Tempo points: (ticks from bar 1, quarter notes per minute). The first is at 0; a
    /// tempo curve is a run of points, each holding until the next (Logic stores the curve
    /// sampled, not as a slope).
    pub tempos: Vec<TempoPoint>,
    /// Time signatures: (ticks from bar 1, numerator, denominator). The first is at 0.
    pub signatures: Vec<(u32, u8, u8)>,
    /// The Marker track, in time order.
    pub markers: Vec<Marker>,
    /// The cycle locators and whether Cycle is on; `None` when the project has no cycle
    /// range stored (or no song record to read it from).
    pub cycle: Option<Cycle>,
    pub tracks: Vec<Track>,
    /// The mixer's channel strips, one per channel, with their insert racks. Matched to the
    /// tracks by [`Strip::channel`], not by their order here.
    pub strips: Vec<Strip>,
    /// The automation lanes, by the Environment channel of the strip that owns them.
    pub automation: crate::automation::Automation,
}

/// One record: its tag and its whole bytes (header + payload). The automation reader
/// ([`crate::automation`]) walks the same records.
pub(crate) struct Record<'a> {
    pub(crate) tag: [u8; 4],
    pub(crate) raw: &'a [u8],
}

pub(crate) fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

pub(crate) fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

impl<'a> Record<'a> {
    fn idx(&self) -> u32 {
        u32_at(self.raw, 0x08).unwrap_or(0)
    }
    fn role(&self) -> u16 {
        u16_at(self.raw, 0x06).unwrap_or(0)
    }
    pub(crate) fn payload(&self) -> &'a [u8] {
        let size = u32_at(self.raw, 0x1c).unwrap_or(0) as usize;
        let end = (RECORD_HEADER + size).min(self.raw.len());
        self.raw.get(RECORD_HEADER..end).unwrap_or(&[])
    }
}

/// Walks the records of a `ProjectData`.
pub(crate) fn records(data: &[u8]) -> Result<Vec<Record<'_>>, SongError> {
    if data.get(..4) != Some(&MAGIC[..]) {
        return Err(SongError::BadMagic);
    }
    let root_len = u32_at(data, 0x10).ok_or(SongError::Corrupt(0x10))? as usize;
    // The root declares its own length: if the file is shorter than that, it was cut short.
    let end = ROOT_HEADER
        .checked_add(root_len)
        .filter(|end| *end <= data.len())
        .ok_or(SongError::Corrupt(data.len()))?;
    let mut out = Vec::new();
    let mut pos = ROOT_HEADER;
    while pos + RECORD_HEADER <= end {
        let tag: [u8; 4] = data[pos..pos + 4]
            .try_into()
            .map_err(|_| SongError::Corrupt(pos))?;
        let size = if tag == MAGIC {
            ROOT_HEADER + u32_at(data, pos + 0x10).ok_or(SongError::Corrupt(pos))? as usize
        } else {
            if !tag.iter().all(|c| (0x20..0x7f).contains(c)) {
                return Err(SongError::Corrupt(pos));
            }
            RECORD_HEADER + u32_at(data, pos + 0x1c).ok_or(SongError::Corrupt(pos))? as usize
        };
        if size < RECORD_HEADER.min(ROOT_HEADER) || pos + size > end {
            return Err(SongError::Corrupt(pos));
        }
        out.push(Record {
            tag,
            raw: &data[pos..pos + size],
        });
        pos += size;
    }
    // A record walk that stops short of the root's end means the file is cut short (a truncated
    // download, say), not that the project simply holds fewer records.
    if pos != end {
        return Err(SongError::Corrupt(pos));
    }
    Ok(out)
}

/// The size of the event at `i` in an event sequence (Logic's stride table), or None for one
/// that cannot be stepped over (System Exclusive, unknown).
fn event_size(body: &[u8], i: usize) -> Option<usize> {
    let status = *body.get(i)?;
    match status {
        s if s & 0xF0 == 0x90 => {
            // A note, plus any extension words after it.
            let mut n = 32;
            while body
                .get(i + n + 7)
                .is_some_and(|b| matches!(b, 0xa3 | 0xa4 | 0xa7))
                && i + n + 16 <= body.len()
            {
                n += 16;
            }
            Some(n)
        }
        0x20 | 0x24 => Some(80),
        // `0xC0` is a program change: Logic writes one at the head of a region played on a
        // channel with a patch (Carey Cupid's keys, choir and guitar), 16 bytes like the rest.
        s if matches!(s & 0xF0, 0x80 | 0xA0 | 0xB0 | 0xC0 | 0xD0 | 0xE0)
            || (0x50..=0x57).contains(&s) =>
        {
            Some(16)
        }
        _ => None,
    }
}

const TAIL: [u8; 16] = [
    0xf1, 0, 0, 0, 0xff, 0xff, 0xff, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// The events of a region's sequence.
fn region_content(body: &[u8]) -> (Vec<Note>, Vec<Control>) {
    let (mut notes, mut controls) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < body.len() && notes.len() + controls.len() < MAX_EVENTS {
        if body.get(i..i + 16) == Some(&TAIL[..]) {
            break;
        }
        // A line with no known size is stepped over, one 16-byte line at a time: stopping
        // there emptied every region that held one before its notes.
        let Some(size) = event_size(body, i).filter(|s| i + s <= body.len()) else {
            i += 16;
            continue;
        };
        let status = body[i];
        let tick = u32_at(body, i + 4)
            .unwrap_or(0)
            .saturating_sub(EVENT_ORIGIN);
        let (d1, d2) = (body[i + 0x0c], body[i + 0x0b]);
        match status & 0xF0 {
            0x90 => notes.push(Note {
                tick,
                pitch: d1.min(127),
                velocity: d2.clamp(1, 127),
                length: u32_at(body, i + 0x1c).unwrap_or(0),
            }),
            0xB0 => controls.push(Control::Cc {
                tick,
                number: d1.min(127),
                value: d2.min(127),
            }),
            0xE0 => controls.push(Control::PitchBend {
                tick,
                value: ((u16::from(d2.min(127)) << 7) | u16::from(d1.min(127))).min(16383),
            }),
            0xD0 => controls.push(Control::ChannelPressure {
                tick,
                value: d2.min(127),
            }),
            _ => {}
        }
        i += size;
    }
    (notes, controls)
}

/// A length-prefixed name (`u16` length, then the bytes) at `o`, and where the field ends
/// (padded to even).
fn name_at(b: &[u8], o: usize) -> Option<(String, usize)> {
    let len = u16_at(b, o)? as usize;
    if len > 512 {
        return None;
    }
    let bytes = b.get(o + 2..o + 2 + len)?;
    let text = String::from_utf8_lossy(bytes)
        .trim_end_matches('\0')
        .to_string();
    let end = o + 2 + len;
    Some((text, end + (end & 1)))
}

/// A NUL-terminated string of at most `max` bytes at `o`.
fn cstr_at(b: &[u8], o: usize, max: usize) -> String {
    let s = b.get(o..(o + max).min(b.len())).unwrap_or(&[]);
    let s = s.split(|c| *c == 0).next().unwrap_or(&[]);
    String::from_utf8_lossy(s).to_string()
}

/// A four-character code stored byte-reversed in the file, as the readable text.
fn reversed_code(b: &[u8]) -> Option<String> {
    let bytes = b.get(..4)?;
    if !bytes.iter().all(|c| (0x20..0x7f).contains(c)) {
        return None;
    }
    Some(bytes.iter().rev().map(|c| *c as char).collect())
}

/// The AudioUnit type codes a third-party plug-in insert can carry.
const AU_TYPES: [&str; 12] = [
    "aufx", "aumu", "aumf", "augn", "aumi", "auol", "aupn", "aufc", "aumx", "avol", "adsp", "aunt",
];

/// The instruments Logic's own plug-ins are, so a strip's instrument slot can be told from its
/// effects by name alone (a `GAME` insert carries no type code).
pub const NATIVE_INSTRUMENT_NAMES: [&str; 16] = [
    "drum kit",
    "drum machine",
    "drummer",
    "sampler",
    "quick sampl",
    "alchemy",
    "es1",
    "es2",
    "retro synth",
    "ultrabeat",
    "sculpture",
    "piano",
    "vintage b3",
    "vintage electric piano",
    "studio strings",
    "studio horns",
];

/// The sample-file extensions an instrument's saved state may name.
fn is_audio_file_name(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    [
        ".wav", ".aif", ".aiff", ".caf", ".mp3", ".m4a", ".aac", ".flac",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext) && lower.len() > ext.len())
}

/// Every audio file name an XML property list inside `payload` holds, in order, without
/// duplicates. An AudioUnit's saved state (`.aupreset`) is an XML plist; a native plug-in's
/// state is opaque, so a name simply spelled in the payload is taken too.
fn sample_refs(payload: &[u8]) -> Vec<String> {
    fn push(out: &mut Vec<String>, text: &str) {
        let text = text.trim().to_string();
        if is_audio_file_name(&text) && !out.contains(&text) {
            out.push(text);
        }
    }
    fn collect(value: &plist::Value, out: &mut Vec<String>) {
        match value {
            plist::Value::String(text) => push(out, text),
            plist::Value::Array(items) => {
                for item in items {
                    collect(item, out);
                }
            }
            plist::Value::Dictionary(dictionary) => {
                for (_, item) in dictionary {
                    collect(item, out);
                }
            }
            _ => {}
        }
    }
    let mut out: Vec<String> = Vec::new();
    if let Some(start) = payload.windows(5).position(|w| w == b"<?xml") {
        if let Some(rel) = payload[start..].windows(8).position(|w| w == b"</plist>") {
            let xml = &payload[start..start + rel + 8];
            if let Ok(plist::Value::Dictionary(dictionary)) = plist::from_bytes::<plist::Value>(xml)
            {
                collect(&plist::Value::Dictionary(dictionary), &mut out);
            }
        }
    }
    if out.is_empty() {
        // No XML state: take printable runs that end in an audio extension.
        for run in payload.split(|b| !(0x20..0x7f).contains(b)) {
            if run.len() > 4 && run.len() <= 1024 {
                push(&mut out, &String::from_utf8_lossy(run));
            }
        }
    }
    out
}

/// The end of a binary property list (`bplist00…`) from its 32-byte trailer: the offset table's
/// offset plus one offset per object plus the trailer. `None` when the trailer does not add up.
fn binary_plist_len(bytes: &[u8]) -> Option<usize> {
    let trailer = bytes.get(bytes.len().checked_sub(32)?..)?;
    let offset_size = usize::from(*trailer.get(6)?);
    let objects = u64::from_be_bytes(trailer.get(8..16)?.try_into().ok()?);
    let table = u64::from_be_bytes(trailer.get(24..32)?.try_into().ok()?) as usize;
    let len = table
        .checked_add(usize::try_from(objects).ok()?.checked_mul(offset_size)?)?
        .checked_add(32)?;
    (offset_size > 0 && len <= bytes.len()).then_some(len)
}

/// An Audio Unit's saved state inside a `UCuA` payload: Logic writes the AU's `.aupreset`
/// property list (XML in the saves seen so far; a binary plist is taken to the end its trailer
/// declares) after the record's fixed fields. `None` when the insert carries none — a fresh
/// instance, or a state in a form that cannot be delimited.
fn saved_state(payload: &[u8]) -> Option<Vec<u8>> {
    if let Some(start) = payload.windows(5).position(|window| window == b"<?xml") {
        let end = payload[start..]
            .windows(8)
            .position(|window| window == b"</plist>")?;
        return Some(payload[start..start + end + 8].to_vec());
    }
    let start = payload
        .windows(8)
        .position(|window| window == b"bplist00")?;
    let len = binary_plist_len(&payload[start..])?;
    Some(payload[start..start + len].to_vec())
}

/// The "GAMETSPP" preset envelope a Logic stock plug-in (`GAME` insert) carries: a fixed
/// 24-byte header (file size, format version, parameter count, magic, flags — all little-endian)
/// followed by the plug-in's parameter values. The envelope starts 40 bytes after the `GAME`
/// tag (payload +0xAC); its own file-size field is the length, because Logic pads it to the
/// record's 4-byte boundary (the Arpeggiator's 586-byte preset sits in 588 record bytes).
///
/// `None` when the bytes do not add up: a real insert always has the magic, a version of at
/// least 1, a parameter count whose floats fit in the record, and a file size that does.
fn native_pst(payload: &[u8]) -> Option<Vec<u8>> {
    // Logic 11's Quick Sampler is `MELC`, not `GAME`: its state is a Quick Sampler `.pst`
    // (the envelope below, with `MELCPMASTRRP` where the others have `GAMETSPP`), so the same
    // length-delimited reader applies. Without this a converted project's Quick Samplers had
    // no native state at all, and the importer had to guess their root, tuning and play mode.
    let code = payload.get(0x84..0x88)?;
    let pst = payload.get(0xAC..)?;
    let file_size = u32_at(pst, 0x00)? as usize;
    match code {
        b"GAME" => {
            if pst.get(0x0C..0x14) != Some(&b"GAMETSPP"[..]) {
                return None;
            }
            let version = u32_at(pst, 0x04)?;
            let floats = u32_at(pst, 0x08)? as usize;
            if version < 1 || file_size < 0x18 || file_size > pst.len() {
                return None;
            }
            if 0x18usize.checked_add(4usize.checked_mul(floats)?)? > file_size {
                return None;
            }
            Some(pst[..file_size].to_vec())
        }
        // A Quick Sampler `.pst`: the size at +0, the format's own magic at +0x0C, and (unlike
        // the GAMETSPP envelope) no version or float count there.
        b"MELC" => {
            if pst.get(0x0C..0x18) != Some(&b"MELCPMASTRRP"[..]) {
                return None;
            }
            if file_size < 0x20 || file_size > pst.len() {
                return None;
            }
            Some(pst[..file_size].to_vec())
        }
        _ => None,
    }
}

/// The plugin inserts of every channel strip, grouped by the strip ordinal the record names.
fn plugin_inserts(records: &[Record<'_>]) -> std::collections::HashMap<u32, Vec<PluginInsert>> {
    let mut out: std::collections::HashMap<u32, Vec<PluginInsert>> =
        std::collections::HashMap::new();
    for r in records.iter().filter(|r| &r.tag == b"UCuA") {
        let payload = r.payload();
        if payload.len() < 0x90 || u16_at(payload, 0x0a) != Some(0x1235) {
            continue;
        }
        // KIND 1 and 2 are the native plugin-setting forms; the others are reserved slots,
        // Smart Controls (kind 7, an NSKeyedArchiver bplist) or unknown.
        if !matches!(u16_at(payload, 0x04), Some(1 | 2)) {
            continue;
        }
        let strip = u32_at(r.raw, 0x0c).unwrap_or(0) >> 16;
        let name = cstr_at(payload, 0x78, 12);
        if name.is_empty() {
            continue;
        }
        // A native Logic plug-in carries a `GAME` tag (effects, ES1, Klopfgeist) or its own
        // 4CC — Logic 11's Quick Sampler is `MELC`, not `GAME`. An Audio Unit carries its
        // type/subtype/manufacturer triple with the type at +0x88; anything else is read as a
        // native plug-in named at +0x78, so an instrument is never dropped for want of a code.
        let plugin = if payload.get(0x84..0x88) == Some(&b"GAME"[..]) {
            PluginKind::Native
        } else if let (Some(type_code), Some(subtype), Some(manufacturer)) = (
            reversed_code(payload.get(0x88..0x8c).unwrap_or(&[])),
            reversed_code(payload.get(0x8c..0x90).unwrap_or(&[])),
            reversed_code(payload.get(0x84..0x88).unwrap_or(&[])),
        ) {
            if AU_TYPES.contains(&type_code.as_str()) {
                PluginKind::AudioUnit {
                    type_code,
                    subtype,
                    manufacturer,
                }
            } else {
                PluginKind::Native
            }
        } else {
            PluginKind::Native
        };
        // An Audio Unit's `.aupreset` and a stock plug-in's `GAMETSPP` envelope are the two
        // forms of saved state a reader can delimit today; the importer decodes them.
        let state = match &plugin {
            PluginKind::AudioUnit { .. } => saved_state(payload),
            PluginKind::Native => None,
        };
        let native_state = match &plugin {
            PluginKind::Native => native_pst(payload),
            PluginKind::AudioUnit { .. } => None,
        };
        out.entry(strip).or_default().push(PluginInsert {
            slot: u16_at(r.raw, 0x12).unwrap_or(0),
            name,
            plugin,
            preset: cstr_at(payload, 0x0e, 0x78 - 0x0e),
            samples: sample_refs(payload),
            state,
            native_state,
        });
    }
    for inserts in out.values_mut() {
        inserts.sort_by_key(|insert| insert.slot);
    }
    out
}

/// The sends of every channel strip, grouped by the strip ordinal the record names.
///
/// A send is a `UCuA` record of exactly 80 bytes whose class (`payload + 0x04`) is 0, where a
/// plug-in insert has class 1 or 2. The owning strip is the record's `+0x0c` ordinal, the slot
/// is at `+0x12`, the destination bus is at `+0x38` (the number itself), and the level is
/// Logic's fader byte at `+0x35` (repeated at `+0x3f`). The reference converter's captures
/// (`bus_writer.py`) wrote `0x21 + N` there; a save Logic actually wrote does not — 142 send
/// records across the 33 projects in `~/Music/Logic` all carry the plain bus number (2, 10, 12,
/// 21, …), which the old base arithmetic turned into "no send".
fn strip_sends(records: &[Record<'_>]) -> std::collections::HashMap<u32, Vec<Send>> {
    let mut out: std::collections::HashMap<u32, Vec<Send>> = std::collections::HashMap::new();
    for r in records.iter().filter(|r| &r.tag == b"UCuA") {
        if r.raw.len() != 80 {
            continue;
        }
        let payload = r.payload();
        if u16_at(payload, 0x04) != Some(0) || u16_at(payload, 0x0a) != Some(0x1235) {
            continue;
        }
        let strip = u32_at(r.raw, 0x0c).unwrap_or(0) >> 16;
        let Some(slot) = u16_at(r.raw, 0x12) else {
            continue;
        };
        let Some(bus) = u16_at(r.raw, 0x38).filter(|code| (1..=256).contains(code)) else {
            continue;
        };
        // The destination is the bus number itself (`2` is Bus 2); `0`/`0xffff` is an empty
        // slot, not a destination. See [`Strip::output_bus`] for why the old `0x21 + N` base
        // does not appear in a save Logic wrote.
        let Some(level) = r.raw.get(0x35).copied() else {
            continue;
        };
        out.entry(strip).or_default().push(Send {
            slot,
            bus,
            level_byte: level,
            pre: None,
        });
    }
    for sends in out.values_mut() {
        sends.sort_by_key(|send| send.slot);
    }
    out
}

/// A channel strip's Environment link: the slot it belongs to, the channel number Logic gives
/// the strip, and the UUID shared with its `ivnE` object.
struct EnvironmentLink {
    slot: u32,
    name: String,
    /// Logic's 1-based mixer channel number, stored right after the `ivnE` name. The strip's
    /// `OCuA` ordinal is this minus one.
    channel: u32,
    uuid: [u8; 16],
}

/// The UUID of an `ivnE` channel-strip object: at its name field's end + 0x11f (the offset
/// that holds whatever the name's length is; a fixed offset only works for `Inst N`). This is
/// the LogicProFormatWriter fixture's link; real Logic 11 files store no UUID here and link by
/// [`environment_channel`] instead.
fn environment_uuid(raw: &[u8]) -> Option<[u8; 16]> {
    let len = u16_at(raw, 0xc2)? as usize;
    if len >= 256 {
        return None;
    }
    let name_end = 0xc4 + len + (len & 1);
    let at = name_end + 0x11f;
    let uuid = raw.get(at..at + 16)?;
    let mut out = [0u8; 16];
    out.copy_from_slice(uuid);
    Some(out)
}

/// The 1-based mixer channel number of an `ivnE` channel-strip object: a `u16` right after the
/// name field (the name is a length-prefixed string padded to even). This is how Logic 11 ties
/// an Environment channel object to the mixer strip whose `OCuA` ordinal is one less.
fn environment_channel(raw: &[u8]) -> u32 {
    let len = u16_at(raw, 0xc2).unwrap_or(0) as usize;
    if len == 0 || len >= 256 {
        return 0;
    }
    let at = 0xc4 + len + (len & 1);
    u32::from(u16_at(raw, at).unwrap_or(0))
}

/// The mixer's channel strips, with their Environment slot and insert rack filled in from
/// the `ivnE` objects (identity link: the channel UUID for the fixture, or the channel number
/// for real Logic 11) and the `UCuA` inserts.
fn read_strips(records: &[Record<'_>]) -> Vec<Strip> {
    let links: Vec<EnvironmentLink> = records
        .iter()
        .filter(|r| &r.tag == b"ivnE")
        .filter(|r| u16_at(r.raw, 0x06) == Some(0x14))
        .filter_map(|r| {
            let kind = u16_at(r.raw, 0x24 + 0x5a)?;
            if !matches!(kind, 4 | 5) {
                return None;
            }
            let slot = r.idx() >> 16;
            let len = u16_at(r.raw, 0xc2)? as usize;
            let name = if len > 0 && len < 256 {
                cstr_at(r.raw, 0xc4, len)
            } else {
                String::new()
            };
            Some(EnvironmentLink {
                slot,
                channel: environment_channel(r.raw),
                name,
                uuid: environment_uuid(r.raw).unwrap_or([0u8; 16]),
            })
        })
        .collect();
    // A LogicProFormatWriter fixture links an `ivnE` object to its strip by UUID; a real
    // Logic 11 file stores no `ivnE` UUID and links by the 1-based channel number instead. The
    // two are mutually exclusive: the fixture's records still carry their donor channel
    // numbers (stale), so mixing the two links would attach the wrong strip.
    let by_uuid = links.iter().any(|link| link.uuid != [0u8; 16]);
    let inserts = plugin_inserts(records);
    let sends = strip_sends(records);
    let mut strips: Vec<Strip> = records
        .iter()
        .filter(|r| &r.tag == b"OCuA")
        .filter_map(|r| {
            let payload = r.payload();
            let kind = StripKind::from_byte(*payload.get(0x04)?)?;
            if u16_at(payload, 0x0a) != Some(0x1235) || payload.len() < 0x5a {
                return None;
            }
            let ordinal = u32_at(r.raw, 0x0c)? >> 16;
            let name = cstr_at(payload, 0x3c, 16).trim().to_string();
            // The strip's UUID is the record's **last 16 bytes**, not a fixed offset: Logic
            // grows the `OCuA` record for a strip that carries inserts (measured on Logic 11
            // saves: 205 bytes bare, 253 or 257 with an insert rack) and the id stays at the
            // end, after the `0xff` byte that precedes it. A fixed 0xbd is right only for the
            // bare 205-byte record, which is why a converted project whose strips each carried
            // one insert linked no strip at all and read every instrument slot as empty.
            let mut uuid = [0u8; 16];
            if let Some(bytes) = r.raw.len().checked_sub(16).and_then(|at| r.raw.get(at..)) {
                uuid.copy_from_slice(bytes);
            }
            // Match the strip to its Environment object by UUID (the fixture) or by channel
            // number (real Logic 11), whichever the file actually uses.
            let linked = if by_uuid {
                links
                    .iter()
                    .find(|link| link.uuid != [0u8; 16] && link.uuid == uuid)
            } else {
                links.iter().find(|link| {
                    link.channel != 0
                        && ordinal
                            .checked_add(1)
                            .is_some_and(|channel| channel == link.channel)
                })
            };
            // An Aux strip's input is the bus number itself; `0` and `0xffff` are the
            // inactive pre-allocated Aux, which is not part of the mixer.
            let aux_bus = (kind == StripKind::Aux)
                .then(|| u16_at(payload, 0x5e))
                .flatten()
                .filter(|bus| (1..=256).contains(bus));
            Some(Strip {
                ordinal,
                channel: linked.map(|link| link.slot),
                name: linked
                    .map(|link| link.name.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or(name),
                kind,
                inserts: inserts.get(&ordinal).cloned().unwrap_or_default(),
                active: payload.get(0x18).is_some_and(|byte| *byte != 0),
                output: u16_at(payload, 0x5c).unwrap_or(0),
                aux_bus,
                sends: sends.get(&ordinal).cloned().unwrap_or_default(),
                muted: payload.get(0x5a).is_some_and(|byte| byte & 1 != 0),
            })
        })
        .collect();
    strips.sort_by_key(|strip| strip.ordinal);
    normalize_buses(&mut strips);
    strips
}

/// Turns the saved routing codes into bus numbers.
///
/// Logic writes buses with an offset per field — output `0x10 + N`, Aux input `0x0F + N`,
/// send `0x21 + N` — measured on real saves by the FL→Logic converter (`bus_writer.py`), and it
/// holds on My Sins: sends 34..39 and Aux inputs 16..21 are both Buses 1..6, and the Sum 5
/// stack's input 19 and its tracks' output 20 are both Bus 4. Projects whose codes are all
/// below those bases (Teflon, Carey Cupid) keep the plain numbers. Read as plain numbers, every
/// send in an offset project went to a bus no Aux listened to and the reverbs fell silent.
///
/// Last, an output bus nothing listens to and an Aux nothing feeds are paired when that is
/// the only reading left (one of each): Logic never saves a track playing into a dead bus.
fn normalize_buses(strips: &mut [Strip]) {
    let offset = strips.iter().any(|s| {
        s.aux_bus.is_some_and(|b| b >= 0x10)
            || (1..=256).contains(&s.output) && s.output >= 0x11 && s.kind != StripKind::Aux
            || s.sends.iter().any(|send| send.bus >= 0x22)
    });
    if offset {
        for s in strips.iter_mut() {
            if (0x11..=0x10 + 256).contains(&s.output) {
                s.output -= 0x10;
            }
            s.aux_bus = s.aux_bus.and_then(|b| b.checked_sub(0x0F)).filter(|b| *b >= 1);
            for send in &mut s.sends {
                if send.bus > 0x21 {
                    send.bus -= 0x21;
                }
            }
        }
    }
    // An output bus nothing listens to and an Aux nothing feeds: pair the one with the other.
    let listened: Vec<u16> = strips.iter().filter_map(|s| s.aux_bus).collect();
    let fed: Vec<u16> = strips
        .iter()
        .filter(|s| s.kind != StripKind::Aux || s.aux_bus.is_some())
        .flat_map(|s| {
            let out = (1..=256).contains(&s.output).then_some(s.output);
            out.into_iter().chain(s.sends.iter().map(|send| send.bus))
        })
        .collect();
    let mut dead: Vec<u16> = strips
        .iter()
        .filter(|s| s.kind != StripKind::Aux && s.kind != StripKind::Input && s.kind != StripKind::Bus)
        .filter_map(|s| (1..=256).contains(&s.output).then_some(s.output))
        .filter(|b| !listened.contains(b))
        .collect();
    dead.sort_unstable();
    dead.dedup();
    let idle: Vec<usize> = strips
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == StripKind::Aux && s.active)
        .filter(|(_, s)| s.aux_bus.is_some_and(|b| !fed.contains(&b)))
        .map(|(i, _)| i)
        .collect();
    if dead.len() == 1 && idle.len() == 1 {
        strips[idle[0]].aux_bus = Some(dead[0]);
    }
}

/// The 16-byte filler a sequence event has when it carries no `0x88` data line.
const ZERO_LINE: [u8; 16] = [0u8; 16];

/// One event of a sequence payload (`qSvE`).
#[derive(Clone, Copy)]
struct SeqEvent<'a> {
    kind: u16,
    tick: u32,
    /// The event's first 16-byte line (kind at +0, tick at +4, flags at +15).
    head: &'a [u8],
    /// The first `0x88` continuation line (the event's data), or zeros when it has none.
    data: &'a [u8],
}

/// The events of a sequence payload, in order. A 16-byte line whose byte 7 has its top bit
/// clear starts an event (kind `u16` at +0, tick `u32` at +4); a line whose top bit is set
/// continues the event before it (the `0x88` data line, a tempo curve's `0xb4` line, the
/// all-zero `0xb1` line); a `0xf1` event ends the sequence.
fn sequence_events(body: &[u8]) -> Vec<SeqEvent<'_>> {
    let mut out = Vec::new();
    let mut head: Option<&[u8]> = None;
    let mut data: Option<&[u8]> = None;
    for line in body.chunks_exact(16) {
        if line[7] & 0x80 != 0 {
            if head.is_some() && data.is_none() && line[7] == 0x88 {
                data = Some(line);
            }
            continue;
        }
        if let Some(head) = head.take() {
            out.push(SeqEvent {
                kind: u16_at(head, 0).unwrap_or(0),
                tick: u32_at(head, 4).unwrap_or(0),
                head,
                data: data.take().unwrap_or(&ZERO_LINE),
            });
        }
        if u16_at(line, 0) == Some(0xF1) {
            break;
        }
        head = Some(line);
    }
    if let Some(head) = head {
        out.push(SeqEvent {
            kind: u16_at(head, 0).unwrap_or(0),
            tick: u32_at(head, 4).unwrap_or(0),
            head,
            data: data.unwrap_or(&ZERO_LINE),
        });
    }
    out
}

/// The tempo track: the sequence whose first event is a tempo point (kind `0x60`). Every point
/// is kept, in time order — a Logic tempo curve is a run of points (see [`TempoPoint::ramp`]).
fn read_tempos(recs: &[Record<'_>]) -> Vec<TempoPoint> {
    let Some(body) = recs
        .iter()
        .filter(|r| &r.tag == b"qSvE")
        .map(Record::payload)
        .find(|body| {
            body.len() >= 32
                && u16_at(body, 0) == Some(0x60)
                && (5_000..=9_900_000).contains(&u32_at(body, 0x10).unwrap_or(0))
        })
    else {
        return Vec::new();
    };
    let mut out: Vec<TempoPoint> = sequence_events(body)
        .into_iter()
        .filter(|e| e.kind == 0x60)
        .filter_map(|e| {
            let bpm = f64::from(u32_at(e.data, 0)?) / 10_000.0;
            (5.0..=990.0).contains(&bpm).then(|| TempoPoint {
                tick: e.tick.saturating_sub(EVENT_ORIGIN),
                bpm,
                ramp: e.head.get(15).is_some_and(|flags| flags & 0x40 != 0),
            })
        })
        .collect();
    out.sort_by_key(|t| t.tick);
    out
}

/// The Signature track: the sequence whose first event is a meter change (kind `0x30`). The
/// numerator is the byte at head +0x0c, the denominator is 2^the byte at head +0x0b. The first
/// event's tick is 0; later ones count from 38400 (bar 1). A `0x32` event beside them is the
/// key signature, not a meter.
fn read_signatures(recs: &[Record<'_>]) -> Vec<(u32, u8, u8)> {
    let Some(body) = recs
        .iter()
        .filter(|r| &r.tag == b"qSvE")
        .map(Record::payload)
        .find(|body| body.len() >= 16 && u16_at(body, 0) == Some(0x30))
    else {
        return Vec::new();
    };
    let mut out: Vec<(u32, u8, u8)> = sequence_events(body)
        .into_iter()
        .filter(|e| e.kind == 0x30)
        .filter_map(|e| {
            let exp = *e.head.get(0x0b)?;
            let num = *e.head.get(0x0c)?;
            (exp <= 6 && (1..=64).contains(&num))
                .then(|| (e.tick.saturating_sub(EVENT_ORIGIN), num, 1u8 << exp))
        })
        .collect();
    out.sort_by_key(|s| s.0);
    out.dedup_by_key(|s| s.0);
    out
}

/// The marker track: the sequence triple right after the one whose first event is kind
/// `0x11` (every project Logic makes carries both; the marker one is empty until a marker is
/// made). Markers are `0x12` events: the head's tick, then the text record's slot at data +0,
/// the kind at +8 and the length at +12. Names are `qSxT` records: the slot in the record
/// header, the text at payload +98 (plain, or an RTF document Logic's rename writes).
fn read_markers(recs: &[Record<'_>]) -> Vec<Marker> {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, r) in recs.iter().enumerate() {
        match &r.tag {
            b"qeSM" => start = Some(i),
            b"qSvE" => {
                if let Some(s) = start.take() {
                    pairs.push((s, i));
                }
            }
            _ => {}
        }
    }
    let first_kind = |pair: &(usize, usize)| -> Option<u16> { u16_at(recs[pair.1].payload(), 0) };
    let marker = pairs
        .iter()
        .position(|pair| first_kind(pair) == Some(0x11))
        .and_then(|i| pairs.get(i + 1));
    let Some(&(_, seq)) = marker else {
        return Vec::new();
    };
    let mut names: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    for r in recs.iter().filter(|r| &r.tag == b"qSxT") {
        let slot = u32::from(u16_at(r.raw, 0x0a).unwrap_or(0));
        names.insert(slot, rtf_text(&marker_text(r.payload())));
    }
    let mut out: Vec<Marker> = sequence_events(recs[seq].payload())
        .into_iter()
        .filter(|e| e.kind == 0x12)
        .map(|e| {
            let slot = u32_at(e.data, 0).unwrap_or(0);
            Marker {
                tick: e.tick.saturating_sub(EVENT_ORIGIN),
                name: names.get(&slot).cloned().unwrap_or_default(),
                length: u32_at(e.data, 12).unwrap_or(0),
            }
        })
        .collect();
    out.sort_by_key(|m| m.tick);
    out
}

/// A marker's text record: the NUL-terminated text at payload +98, decoded as UTF-8 when it
/// is valid and as Latin-1 (the RTF's `ansicpg1252` range) when it is not.
fn marker_text(payload: &[u8]) -> String {
    let bytes = payload
        .get(98..)
        .unwrap_or(&[])
        .split(|c| *c == 0)
        .next()
        .unwrap_or(&[]);
    std::str::from_utf8(bytes).map_or_else(
        |_| bytes.iter().map(|b| char::from(*b)).collect(),
        str::to_string,
    )
}

/// Logic's text for a `qSxT` record: the plain string, or the visible text of the RTF document
/// its rename writes (font and colour tables, control words and escapes dropped).
fn rtf_text(text: &str) -> String {
    let text = text.trim_end_matches('\0');
    if !text.starts_with("{\\rtf") {
        return text.to_string();
    }
    // Groups whose content is not the document's text.
    const SKIP: [&str; 8] = [
        "fonttbl",
        "colortbl",
        "expandedcolortbl",
        "stylesheet",
        "info",
        "pict",
        "header",
        "footer",
    ];
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    // One entry per open group: the control word that opened it, when it is one whose content
    // is skipped.
    let mut skip: Vec<bool> = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                skip.push(false);
                i += 1;
            }
            b'}' => {
                if skip.pop().is_some_and(|s| s) {
                    // Leaving a skipped group; nothing to emit.
                }
                i += 1;
            }
            b'\\' => {
                // A control word, a control symbol or a hex escape.
                let rest = &bytes[i + 1..];
                match rest.first() {
                    Some(b'\'') => {
                        let hex = |b: u8| (b as char).to_digit(16);
                        if let (Some(h), Some(l)) = (
                            rest.get(1).and_then(|b| hex(*b)),
                            rest.get(2).and_then(|b| hex(*b)),
                        ) {
                            // 'hh is one byte of the document's code page (Logic writes
                            // ansicpg1252); the Latin-1 range it shares covers the accents.
                            let byte = (h * 16 + l) as u8;
                            if !skip.contains(&true) {
                                out.push(char::from(byte));
                            }
                            i += 4;
                            continue;
                        }
                        i += 2;
                    }
                    Some(b'u') => {
                        // \uNNNN? — a signed 16-bit code unit, then an ignorable character.
                        let neg = rest.get(1) == Some(&b'-');
                        let mut j = if neg { 2 } else { 1 };
                        let mut value: i32 = 0;
                        while let Some(d) = rest.get(j).and_then(|b| (*b as char).to_digit(10)) {
                            value = value * 10 + d as i32;
                            j += 1;
                        }
                        let signed = if neg { -value } else { value };
                        let value = signed as i16 as i32;
                        if !skip.contains(&true) {
                            if let Some(c) = char::from_u32(value as u32) {
                                out.push(c);
                            }
                        }
                        while rest.get(j) == Some(&b'?') {
                            j += 1;
                        }
                        i += 1 + j;
                    }
                    Some(b'\\' | b'{' | b'}') => {
                        if !skip.contains(&true) {
                            out.push(rest[0] as char);
                        }
                        i += 2;
                    }
                    _ => {
                        // A control word: letters, then an optional number, then a space.
                        let mut j = 1;
                        while rest.get(j).is_some_and(|b| b.is_ascii_alphabetic()) {
                            j += 1;
                        }
                        let word = std::str::from_utf8(&rest[..j]).unwrap_or("");
                        if SKIP.contains(&word) {
                            if let Some(last) = skip.last_mut() {
                                *last = true;
                            }
                        }
                        if rest.get(j) == Some(&b'-') {
                            j += 1;
                        }
                        while rest.get(j).is_some_and(|b| b.is_ascii_digit()) {
                            j += 1;
                        }
                        if rest.get(j) == Some(&b' ') {
                            j += 1;
                        }
                        // \par and \line are line breaks; other words are formatting.
                        if matches!(word, "par" | "line") && !skip.contains(&true) {
                            out.push('\n');
                        }
                        i += 1 + j;
                    }
                }
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            c => {
                if !skip.contains(&true) {
                    out.push(c as char);
                }
                i += 1;
            }
        }
    }
    out.trim().to_string()
}

/// The cycle locators and the Cycle switch, from the song record (`gnoS`). The locators are
/// stored as absolute ticks at payload +400/+408 (Logic mirrors them at +1100/+1108) and are
/// returned as ticks from bar 1 (38400 subtracted); the Cycle switch
/// is byte +194 (mirrored at +894); +416/+424 are the punch in/out locators, +432 the project
/// start. Those are the measured Logic 12 positions (the same in Logic 11 saves).
fn read_cycle(recs: &[Record<'_>]) -> Option<Cycle> {
    let pay = recs
        .iter()
        .find(|r| &r.tag == b"gnoS")
        .map(Record::payload)?;
    if pay.len() < 416 {
        return None;
    }
    let left = u64_at(pay, 400)?;
    let right = u64_at(pay, 408)?;
    // A project that never had a cycle range stores zeros; a real locator is an absolute tick
    // (bar 1 is 38400), so anything past a day of ticks is not one.
    let limit = 960u64 * 60 * 60 * 24 * 4;
    if (left == 0 && right == 0) || left > limit || right > limit {
        return None;
    }
    let from_bar_one = |tick: u64| {
        tick.saturating_sub(u64::from(EVENT_ORIGIN))
            .min(u64::from(u32::MAX)) as u32
    };
    Some(Cycle {
        left: from_bar_one(left),
        right: from_bar_one(right),
        on: pay[194] != 0,
    })
}

/// A MIDI region's length in ticks, from its `qeSM` record whose name ends at `name_end`.
///
/// The field the record usually carries is 0x3c bytes past the name. Some projects — every
/// `ZENOLOGY` region of the daw2logic-converted `NOTHING NEW 140` — leave that one at 0 and
/// carry the length in the record's early length slot instead (offset 0x78, where a normal
/// Logic save has 0). Reading only the first gave those regions a length of 0, and their notes
/// were imported onto a region with no span. The first non-zero of the two is the length; a
/// region really has one, and a region with both zero keeps 0 (a folder record, which the
/// caller never places).
fn region_length(raw: &[u8], name_end: usize) -> Option<u32> {
    const EARLY_LENGTH: usize = 0x78;
    let after_name = u32_at(raw, name_end + 0x3c);
    let early = u32_at(raw, EARLY_LENGTH);
    match (after_name, early) {
        (Some(length), _) if length > 0 => Some(length),
        (_, Some(length)) if length > 0 => Some(length),
        (Some(length), _) => Some(length),
        (None, _) => None,
    }
}

/// Reads the musical content of a `ProjectData` file.
pub fn read_song(data: &[u8]) -> Result<Song, SongError> {
    let recs = records(data)?;
    let mut song = Song::default();
    song.tempos = read_tempos(&recs);
    song.signatures = read_signatures(&recs);
    song.markers = read_markers(&recs);
    song.cycle = read_cycle(&recs);

    // Channel-strip objects of the environment: their names are the tracks' names.
    let mut strip_names = std::collections::HashMap::new();
    for r in recs.iter().filter(|r| &r.tag == b"ivnE") {
        let pay = r.payload();
        let len = u16_at(pay, 0x9e).unwrap_or(0) as usize;
        if len > 0 && len < 256 {
            strip_names.insert(r.idx() >> 16, cstr_at(pay, 0xa0, len));
        }
    }
    // The arrange rows, in order (row type 1 = a track; 3 = the master track, skipped).
    // The row's channel index (`u32` at +0x2a) is the Environment channel the track drives;
    // its slot is that index >> 16. It is the track's identity against the mixer strips.
    let mut rows: Vec<(u16, u8, u32, bool)> = recs
        .iter()
        .filter(|r| &r.tag == b"karT" && r.idx() == ARRANGE)
        .filter(|r| u16_at(r.raw, 0x14) == Some(0))
        .filter_map(|r| {
            let channel = u32_at(r.raw, 0x2a)
                .map(|index| index >> 16)
                .filter(|slot| *slot != 0)
                .or_else(|| u32_at(r.raw, 0x2c).map(|slot| slot & 0xffff))?;
            let hidden = r.raw.get(0x27).is_some_and(|byte| byte & 0x04 != 0);
            Some((u16_at(r.raw, 0x12)?, *r.raw.get(0x24)?, channel, hidden))
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    rows.truncate(MAX_TRACKS);
    let mut tracks: Vec<Option<Track>> = rows
        .iter()
        .map(|&(ordinal, row_type, channel, hidden)| {
            (row_type == 1).then(|| Track {
                name: strip_names
                    .get(&channel)
                    .cloned()
                    .unwrap_or_else(|| format!("Track {}", ordinal + 1)),
                kind: TrackKind::Instrument,
                channel,
                midi: Vec::new(),
                audio: Vec::new(),
                hidden,
            })
        })
        .collect();
    let strips = read_strips(&recs);

    // MIDI region records by their cluster index: the placement names the index, not an id.
    // The region's colour is a palette index nine bytes past the padded name.
    let mut region_by_idx = std::collections::HashMap::new();
    for r in recs
        .iter()
        .filter(|r| &r.tag == b"qeSM" && r.role() == 0x17)
    {
        let Some((name, end)) = name_at(r.raw, 0x34) else {
            continue;
        };
        let Some(length) = region_length(r.raw, end) else {
            continue;
        };
        let color = r.raw.get(end + 9).copied().unwrap_or(0);
        let muted = r.raw.get(end + 0x4e) == Some(&1);
        region_by_idx
            .entry(r.idx())
            .or_insert((name, length, color, muted));
    }
    let content_of = |idx: u32| {
        recs.iter()
            .find(|r| &r.tag == b"qSvE" && r.role() == 0x17 && r.idx() == idx)
            .map(|r| region_content(r.payload()))
            .unwrap_or_default()
    };
    // Audio regions and their files by region number (id = number × 0x40000).
    let audio_record = |tag: &[u8; 4], number: u32| {
        recs.iter()
            .find(|r| &r.tag == tag && r.idx() == number.saturating_mul(0x40000))
    };

    // The placements in the arrange folder's sequence.
    let mut regions = 0;
    for r in recs
        .iter()
        .filter(|r| &r.tag == b"qSvE" && r.role() == 0x17 && r.idx() == ARRANGE)
    {
        let body = r.payload();
        let mut i = 0;
        while i + 80 <= body.len() && regions < MAX_REGIONS {
            if body.get(i..i + 16) == Some(&TAIL[..]) {
                break;
            }
            // A line this reader has no size for (Logic writes a `0xef` event and its `0x88`
            // data lines between placements in some saves — `Carey Cupid`) is stepped over one
            // 16-byte line at a time. Stopping there dropped every region placed after it.
            let Some(size) = event_size(body, i) else {
                i += 16;
                continue;
            };
            let status = body[i];
            if matches!(status, 0x20 | 0x24) {
                regions += 1;
                let start = u32_at(body, i + 4)
                    .unwrap_or(0)
                    .saturating_sub(REGION_ORIGIN);
                let number = u16_at(body, i + 0x14).unwrap_or(0) as usize;
                let track = number
                    .checked_sub(1)
                    .and_then(|t| tracks.get_mut(t))
                    .and_then(|t| t.as_mut());
                if let Some(track) = track {
                    if status == 0x20 {
                        // `+0x20 / 4` is the child sequence index; its records carry
                        // `idx = child << 18`. (`+0x10` is the channel object, not a link.)
                        let child = u32_at(body, i + 0x20).unwrap_or(0) / 4;
                        if let Some(idx) = child.checked_mul(0x40000) {
                            if let Some((name, length, color, muted)) = region_by_idx.get(&idx) {
                                let (notes, controls) = content_of(idx);
                                track.midi.push(MidiRegion {
                                    name: name.clone(),
                                    start,
                                    length: *length,
                                    color: *color,
                                    notes,
                                    controls,
                                    muted: *muted,
                                });
                            }
                        }
                    } else {
                        let number = u32_at(body, i + 0x2c).unwrap_or(0) / 4;
                        if let Some(audio) = audio_region(
                            audio_record(b"gRuA", number),
                            audio_record(b"lFuA", number),
                            start,
                        ) {
                            track.kind = TrackKind::Audio;
                            track.audio.push(audio);
                        }
                    }
                }
            }
            i += size;
        }
    }
    song.tracks = tracks.into_iter().flatten().collect();
    for t in &mut song.tracks {
        // The mixer strip says whether the channel is an instrument or an audio channel; a
        // track whose strip was not found keeps the kind the regions gave it.
        if let Some(strip) = strips.iter().find(|strip| strip.channel == Some(t.channel)) {
            match strip.kind {
                StripKind::Instrument => t.kind = TrackKind::Instrument,
                StripKind::Audio => t.kind = TrackKind::Audio,
                _ => {}
            }
        }
        t.midi.sort_by_key(|r| r.start);
        t.audio.sort_by_key(|r| r.start);
    }
    song.strips = strips;
    // The automation sequences reference the Environment slots the tracks name, so they are
    // read after the strips (which the environment links above already resolved).
    song.automation = crate::automation::read(&recs);
    Ok(song)
}

/// An audio region from its region record (`gRuA`) and its file record (`lFuA`).
fn audio_region(region: Option<&Record>, file: Option<&Record>, start: u32) -> Option<AudioRegion> {
    let pay = region?.payload();
    let trim_in = u32_at(pay, 0x06)?;
    let frames = u32_at(pay, 0x16)?;
    let name = name_at(pay, 0x4a).map(|n| n.0).unwrap_or_default();
    let fpay = file?.payload();
    // The file's name: UTF-16, its length in characters at +0x08.
    let count = u16_at(fpay, 0x08)? as usize;
    let units: Vec<u16> = (0..count.min(1024))
        .filter_map(|k| u16_at(fpay, 0x0a + 2 * k))
        .collect();
    let file_name = String::from_utf16_lossy(&units);
    // The format descriptor (`EVAW`, `ffac`, `FFIA`, ` A4M`: the container's code reversed).
    let raw = file?.raw;
    let d = [b"EVAW", b"ffac", b"FFIA", b" A4M"]
        .iter()
        .find_map(|tag| raw.windows(4).position(|w| w == *tag))?;
    let sample_rate = u32_at(raw, d + 0x14).unwrap_or(44_100);
    let folder = if d >= 0x13e {
        cstr_at(raw, d - 0x13e, 220)
    } else {
        String::new()
    };
    if file_name.is_empty() || frames == 0 {
        return None;
    }
    Some(AudioRegion {
        name,
        start,
        color: *pay.get(3).unwrap_or(&0),
        file_name,
        folder,
        trim_in,
        frames,
        sample_rate,
    })
}

#[cfg(test)]
mod tests {
    /// A region whose first event is a program change (`0xC0`, Logic writes one at the head
    /// of a region on a channel with a patch) keeps its notes: the reader stopped at it and
    /// Carey Cupid's keys, choir and guitar regions arrived empty.
    #[test]
    fn a_program_change_at_the_head_of_a_region_keeps_its_notes() {
        let mut body = vec![0u8; 16];
        body[0] = 0xC0;
        let mut note = vec![0u8; 32];
        note[0] = 0x90;
        note[0x0c] = 60;
        note[0x0b] = 100;
        body.extend_from_slice(&note);
        let mut unknown = vec![0u8; 16];
        unknown[0] = 0x07; // a line this reader has no size for: stepped over
        body.extend_from_slice(&unknown);
        let mut second = note.clone();
        second[0x0c] = 64;
        body.extend_from_slice(&second);
        body.extend_from_slice(&TAIL);
        let (notes, _) = region_content(&body);
        assert_eq!(notes.iter().map(|n| n.pitch).collect::<Vec<_>>(), vec![60, 64]);
    }

    use super::*;

    /// A hand-written stock-plug-in `UCuA` payload: name at +0x78, `GAME` at +0x84, and a
    /// "GAMETSPP" envelope at +0xAC holding `floats` as little-endian float32 values.
    fn stock_insert_payload(name: &str, floats: &[f32]) -> Vec<u8> {
        let mut payload = vec![0u8; 0xAC];
        payload[0x04..0x06].copy_from_slice(&2u16.to_le_bytes());
        payload[0x0A..0x0C].copy_from_slice(&0x1235u16.to_le_bytes());
        payload[0x78..0x78 + name.len()].copy_from_slice(name.as_bytes());
        payload[0x84..0x88].copy_from_slice(b"GAME");
        payload.extend_from_slice(&((24 + 4 * floats.len()) as u32).to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&(floats.len() as u32).to_le_bytes());
        payload.extend_from_slice(b"GAMETSPP");
        payload.extend_from_slice(&0x11Fu32.to_le_bytes());
        for value in floats {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        payload
    }

    #[test]
    fn a_native_insert_exposes_its_preset_envelope() {
        let floats = [0.0f32, 50.0, 2.5];
        let payload = stock_insert_payload("ChromaVerb", &floats);
        let Some(state) = native_pst(&payload) else {
            panic!("the preset envelope should be read");
        };
        assert_eq!(u32_at(&state, 0x00), Some(24 + 12));
        assert_eq!(u32_at(&state, 0x04), Some(1));
        assert_eq!(u32_at(&state, 0x08), Some(3));
        assert_eq!(&state[0x0C..0x14], b"GAMETSPP");
        assert_eq!(&state[0x14..0x18], &0x11Fu32.to_le_bytes());
        let (words, rest) = state[0x18..].as_chunks::<4>();
        assert!(rest.is_empty());
        let values: Vec<f32> = words.iter().map(|word| f32::from_le_bytes(*word)).collect();
        assert_eq!(values, floats);
    }

    /// Logic 11's Quick Sampler is a `MELC` insert holding a `.pst`; its state used to be
    /// dropped (the reader only knew `GAME`), which left the importer guessing its root key,
    /// tuning and play mode.
    #[test]
    fn a_quick_sampler_exposes_its_pst_state() {
        let mut payload = vec![0u8; 0xAC];
        payload[0x04..0x06].copy_from_slice(&1u16.to_le_bytes());
        payload[0x0A..0x0C].copy_from_slice(&0x1235u16.to_le_bytes());
        payload[0x78..0x81].copy_from_slice(b"Q-Sampler");
        payload[0x84..0x88].copy_from_slice(b"MELC");
        let mut pst = vec![0u8; 0x40];
        pst[0x00..0x04].copy_from_slice(&0x40u32.to_le_bytes());
        pst[0x0C..0x18].copy_from_slice(b"MELCPMASTRRP");
        payload.extend_from_slice(&pst);
        let state = native_pst(&payload).expect("the Quick Sampler state is read");
        assert_eq!(state.len(), 0x40);
        assert_eq!(&state[0x0C..0x18], b"MELCPMASTRRP");
        // A `MELC` insert whose bytes are not a preset is still refused.
        let mut broken = payload.clone();
        broken[0xAC + 0x0C..0xAC + 0x0C + 12].copy_from_slice(b"not-a-preset");
        assert_eq!(native_pst(&broken), None);
    }

    #[test]
    fn an_insert_without_a_games_envelope_carries_no_native_state() {
        // An Audio Unit: the four bytes after the name are its type/product codes, not `GAME`.
        let mut payload = stock_insert_payload("Pro-Q 4", &[1.0]);
        payload[0x84..0x88].copy_from_slice(b"xfua");
        assert_eq!(native_pst(&payload), None);
        // A `GAME` insert whose envelope is cut short, or whose count does not fit its size,
        // is refused rather than read out of bounds.
        let payload = stock_insert_payload("ChromaVerb", &[0.0; 81]);
        assert_eq!(native_pst(&payload[..0xB0]), None);
        let mut short = payload.clone();
        short[0xAC..0xB0].copy_from_slice(&28u32.to_le_bytes()); // 24 + one float
        assert_eq!(native_pst(&short), None);
    }

    /// A sequence whose tempo points carry Logic's generated-for-a-ramp flag (head byte 15,
    /// 0x40) and a drawn curve's `0xb4` line: both points are read, the flag with them.
    #[test]
    fn a_tempo_ramp_point_and_a_curve_line_are_read() {
        let mut payload = Vec::new();
        for (tick, bpm, flags) in [(38_400u32, 1_200_000u32, 0u8), (42_240, 1_300_000, 0x40)] {
            let mut head = vec![0u8; 16];
            head[0..2].copy_from_slice(&0x60u16.to_le_bytes());
            head[4..8].copy_from_slice(&tick.to_le_bytes());
            head[15] = flags;
            let mut data = vec![0u8; 16];
            data[0..4].copy_from_slice(&bpm.to_le_bytes());
            data[7] = 0x88;
            payload.extend_from_slice(&head);
            payload.extend_from_slice(&data);
        }
        // A `0xb4` line (a drawn curve's four undecoded fields) is a continuation, not an event.
        let mut curve = vec![0u8; 16];
        curve[7] = 0xb4;
        payload.extend_from_slice(&curve);
        let mut raw = vec![0u8; 36];
        raw[0x1c..0x20].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
        let record = Record {
            tag: *b"qSvE",
            raw: &raw,
        };
        let tempos = read_tempos(&[record]);
        assert_eq!(tempos.len(), 2, "the curve line is not a third point");
        assert_eq!(tempos[0].tick, 0);
        assert!(!tempos[0].ramp);
        assert_eq!(tempos[1].tick, 3840);
        assert!((tempos[1].bpm - 130.0).abs() < 1e-9);
        assert!(tempos[1].ramp, "head byte 15 bit 0x40");
    }

    /// A marker's name is a `qSxT` text record: plain, or the RTF document a Logic rename
    /// writes. Only the RTF's visible text is the name.
    #[test]
    fn an_rtf_marker_name_is_read_as_its_text() {
        assert_eq!(rtf_text("Intro"), "Intro");
        assert_eq!(
            rtf_text(
                r"{\rtf1\ansi{\fonttbl\f0\fnil HelveticaNeue;}{\colortbl;\red255\green255\blue255;}\pard\f0\fs24 Marker 1}"
            ),
            "Marker 1"
        );
        // A hex escape is one byte of UTF-8 (é here), and a Unicode escape is a code unit.
        assert_eq!(rtf_text(r"{\rtf1 caf\'e9}"), "café");
        assert_eq!(rtf_text(r"{\rtf1 \u8232?two}"), "two");
    }

    /// A MIDI region's length comes from the field after its name; when a converted project
    /// leaves that one at 0 (daw2logic's `ZENOLOGY` regions) the record's early length slot
    /// has it, and reading only the first put the whole track on zero-length regions.
    #[test]
    fn a_region_length_falls_back_when_the_field_after_the_name_is_empty() {
        // A `qeSM` record: a 36-byte header, the name at 0x34 (`u16` length + text, padded to
        // an even offset), then the length 0x3c bytes past the name.
        let build = |name: &str, after_name: Option<u32>, early: u32| {
            let mut raw = vec![0u8; 0x100];
            let payload_len = (raw.len() - 36) as u32;
            raw[0x1c..0x20].copy_from_slice(&payload_len.to_le_bytes());
            raw[0x34..0x36].copy_from_slice(&(name.len() as u16).to_le_bytes());
            raw[0x36..0x36 + name.len()].copy_from_slice(name.as_bytes());
            let mut end = 0x34 + 2 + name.len();
            end += end & 1;
            if let Some(value) = after_name {
                raw[end + 0x3c..end + 0x40].copy_from_slice(&value.to_le_bytes());
            }
            raw[0x78..0x7c].copy_from_slice(&early.to_le_bytes());
            (raw, end)
        };
        // A normal save: the field after the name, and the early slot empty.
        let (raw, end) = build("AlteredZayHat", Some(15_360), 0);
        assert_eq!(region_length(&raw, end), Some(15_360));
        // The converted save: the field after the name is empty, the early slot has it.
        let (raw, end) = build("ZENOLOGY", Some(0), 30_720);
        assert_eq!(region_length(&raw, end), Some(30_720));
        // Neither: a folder record, whose length stays 0.
        let (raw, end) = build("Track Alternatives", Some(0), 0);
        assert_eq!(region_length(&raw, end), Some(0));
    }

    /// The cycle locators are ticks from bar 1 at the song record's +400/+408, and Skip Cycle
    /// stores the pair swapped rather than a flag: the reader keeps the order as stored.
    #[test]
    fn a_swapped_cycle_pair_is_kept_as_stored() {
        let mut pay = vec![0u8; 1200];
        pay[194] = 1;
        pay[400..408].copy_from_slice(&57_600u64.to_le_bytes());
        pay[408..416].copy_from_slice(&42_240u64.to_le_bytes());
        let mut raw = vec![0u8; 36];
        raw[0x1c..0x20].copy_from_slice(&(pay.len() as u32).to_le_bytes());
        raw.extend_from_slice(&pay);
        let record = Record {
            tag: *b"gnoS",
            raw: &raw,
        };
        // Bar 1 is 38400 ticks: the pair comes back as ticks from bar 1, order as stored.
        assert_eq!(
            read_cycle(&[record]),
            Some(Cycle {
                left: 19_200,
                right: 3_840,
                on: true,
            })
        );
    }
}
