//! Reading the musical content of a Logic `ProjectData`: tempo and signature maps, the
//! arrange tracks, MIDI regions with their notes and controllers, and audio regions with the
//! files they play.
//!
//! The layout follows Jon Kubis's LogicProFormatWriter (MIT), `PROJECTDATA_FORMAT.md`:
//! a 24-byte root header, then a flat list of records (`tag`, 36-byte header, payload size at
//! +0x1c). Everything placed in time is a typed event in an event sequence (`qSvE`):
//! tempo points (`0x60`), signature changes (`0x30`), region placements (`0x20` MIDI, `0x24`
//! audio, 80 bytes, track number at +0x14) and the notes of a region (`0x90`, 32 bytes, in the
//! sequence that shares the region's cluster index). Positions are 960 PPQ ticks: regions
//! count from 34560, tempo points, signature changes and notes from 38400.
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
    pub notes: Vec<Note>,
    pub controls: Vec<Control>,
}

/// An audio region: where it sits and the part of its file it plays.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AudioRegion {
    pub name: String,
    /// Ticks from bar 1.
    pub start: u32,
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
    /// Where the strip's signal goes: `0` is Stereo Out, `0x10 + N` is Bus N, `0xffff` is "No
    /// Output" (an Input or Bus strip). [`Strip::output_bus`] turns it into a bus number.
    pub output: u16,
    /// For an Aux strip, the bus it listens to (`0x0f + N`), as a bus number. `None` for every
    /// other strip, and for an Aux with no input (`0xffff`, the inactive pre-allocated ones).
    pub aux_bus: Option<u16>,
    /// The strip's sends, strongest slot first (Logic's own slot order).
    pub sends: Vec<Send>,
}

impl Strip {
    /// The bus this strip plays into (`0` is Stereo Out), or why the code is not understood.
    /// Logic stores `0x10 + N` for Bus N and `0xffff` for "No Output", which Pro Wave has no
    /// strip kind for.
    pub fn output_bus(&self) -> Result<u16, String> {
        match self.output {
            0 => Ok(0),
            0x10..=0x110 => Ok(self.output - 0x10),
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
}

/// The musical content of a project.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Song {
    /// Tempo points: (ticks from bar 1, quarter notes per minute). The first is at 0.
    pub tempos: Vec<(u32, f64)>,
    /// Time signatures: (ticks from bar 1, numerator, denominator). The first is at 0.
    pub signatures: Vec<(u32, u8, u8)>,
    pub tracks: Vec<Track>,
    /// The mixer's channel strips, one per channel, with their insert racks. Matched to the
    /// tracks by [`Strip::channel`], not by their order here.
    pub strips: Vec<Strip>,
}

/// One record: its tag and its whole bytes (header + payload).
struct Record<'a> {
    tag: [u8; 4],
    raw: &'a [u8],
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

impl<'a> Record<'a> {
    fn idx(&self) -> u32 {
        u32_at(self.raw, 0x08).unwrap_or(0)
    }
    fn role(&self) -> u16 {
        u16_at(self.raw, 0x06).unwrap_or(0)
    }
    fn payload(&self) -> &'a [u8] {
        let size = u32_at(self.raw, 0x1c).unwrap_or(0) as usize;
        let end = (RECORD_HEADER + size).min(self.raw.len());
        self.raw.get(RECORD_HEADER..end).unwrap_or(&[])
    }
}

/// Walks the records of a `ProjectData`.
fn records(data: &[u8]) -> Result<Vec<Record<'_>>, SongError> {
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
        s if matches!(s & 0xF0, 0x80 | 0xA0 | 0xB0 | 0xD0 | 0xE0) || (0x50..=0x57).contains(&s) => {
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
        let Some(size) = event_size(body, i).filter(|s| i + s <= body.len()) else {
            break;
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
    if payload.get(0x84..0x88) != Some(&b"GAME"[..]) {
        return None;
    }
    let pst = payload.get(0xAC..)?;
    if pst.get(0x0C..0x14) != Some(&b"GAMETSPP"[..]) {
        return None;
    }
    let file_size = u32_at(pst, 0x00)? as usize;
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
/// is at `+0x12`, the destination is `+0x38 = 0x21 + N` (Bus N), and the level is Logic's fader
/// byte at `+0x35` (repeated at `+0x3f`). This is the layout the reference converter measured
/// against Logic 11 saves (`bus_writer.py`, KNOWN-BUGS 18) and it matches the one send in
/// `CAP-L2`/`CAP-L3` and the `routing-donors.bin` capture: strip 2, slot 0, destination 0x23
/// (Bus 2), level 0x00 (-inf, before it was turned up) then 0x5a (0 dB).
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
        let Some(bus) = u16_at(r.raw, 0x38).and_then(|code| code.checked_sub(0x21)) else {
            continue;
        };
        // A send to no bus (0x21 - 0x21) is an empty slot, not a destination.
        if !(1..=256).contains(&bus) {
            continue;
        }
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
            let mut uuid = [0u8; 16];
            if let Some(bytes) = r.raw.get(0xbd..0xbd + 16) {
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
            // An Aux strip's input is `0x0f + N` for Bus N; `0xffff` is the inactive
            // pre-allocated Aux, which is not part of the mixer.
            let aux_bus = (kind == StripKind::Aux)
                .then(|| u16_at(payload, 0x5e))
                .flatten()
                .and_then(|code| code.checked_sub(0x0f))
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
            })
        })
        .collect();
    strips.sort_by_key(|strip| strip.ordinal);
    strips
}

/// Reads the musical content of a `ProjectData` file.
pub fn read_song(data: &[u8]) -> Result<Song, SongError> {
    let recs = records(data)?;
    let mut song = Song::default();

    // Tempo: the event sequence whose payload starts with a tempo point.
    for r in recs.iter().filter(|r| &r.tag == b"qSvE") {
        let body = r.payload();
        if body.get(..4) != Some(&[0x60, 0, 0, 0][..]) {
            continue;
        }
        let mut i = 0;
        while body.get(i..i + 4) == Some(&[0x60, 0, 0, 0][..]) && i + 32 <= body.len() {
            let pos = u32_at(body, i + 4).unwrap_or(EVENT_ORIGIN);
            let bpm = f64::from(u32_at(body, i + 0x10).unwrap_or(1_200_000)) / 10_000.0;
            if (5.0..=999.0).contains(&bpm) {
                song.tempos.push((pos.saturating_sub(EVENT_ORIGIN), bpm));
            }
            i += 32;
        }
        break;
    }
    // Signatures: an 80-byte header with the first, then one 48-byte record per change.
    for r in recs.iter().filter(|r| &r.tag == b"qSvE") {
        let body = r.payload();
        if body.get(..4) != Some(&[0x30, 0, 0, 0][..]) || body.len() < 80 {
            continue;
        }
        let sig = |b: &[u8], o: usize| -> Option<(u8, u8)> {
            let exp = *b.get(o + 0x0b)?;
            let num = *b.get(o + 0x0c)?;
            (exp <= 6 && (1..=64).contains(&num)).then(|| (num, 1u8 << exp))
        };
        if let Some((num, den)) = sig(body, 0) {
            song.signatures.push((0, num, den));
        }
        let mut i = 80;
        while body.get(i..i + 4) == Some(&[0x30, 0, 0, 0][..]) && i + 48 <= body.len() {
            if let (Some(pos), Some((num, den))) = (u32_at(body, i + 4), sig(body, i)) {
                song.signatures
                    .push((pos.saturating_sub(EVENT_ORIGIN), num, den));
            }
            i += 48;
        }
        break;
    }
    song.tempos.sort_by_key(|t| t.0);
    song.signatures.sort_by_key(|s| s.0);
    song.signatures.dedup_by_key(|s| s.0);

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
    let mut rows: Vec<(u16, u8, u32)> = recs
        .iter()
        .filter(|r| &r.tag == b"karT" && r.idx() == ARRANGE)
        .filter(|r| u16_at(r.raw, 0x14) == Some(0))
        .filter_map(|r| {
            let channel = u32_at(r.raw, 0x2a)
                .map(|index| index >> 16)
                .filter(|slot| *slot != 0)
                .or_else(|| u32_at(r.raw, 0x2c).map(|slot| slot & 0xffff))?;
            Some((u16_at(r.raw, 0x12)?, *r.raw.get(0x24)?, channel))
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    rows.truncate(MAX_TRACKS);
    let mut tracks: Vec<Option<Track>> = rows
        .iter()
        .map(|&(ordinal, row_type, channel)| {
            (row_type == 1).then(|| Track {
                name: strip_names
                    .get(&channel)
                    .cloned()
                    .unwrap_or_else(|| format!("Track {}", ordinal + 1)),
                kind: TrackKind::Instrument,
                channel,
                midi: Vec::new(),
                audio: Vec::new(),
            })
        })
        .collect();
    let strips = read_strips(&recs);

    // MIDI region records by their cluster index: the placement names the index, not an id.
    let mut region_by_idx = std::collections::HashMap::new();
    for r in recs
        .iter()
        .filter(|r| &r.tag == b"qeSM" && r.role() == 0x17)
    {
        let Some((name, end)) = name_at(r.raw, 0x34) else {
            continue;
        };
        let Some(length) = u32_at(r.raw, end + 0x3c) else {
            continue;
        };
        region_by_idx.entry(r.idx()).or_insert((name, length));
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
            let Some(size) = event_size(body, i) else {
                break;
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
                            if let Some((name, length)) = region_by_idx.get(&idx) {
                                let (notes, controls) = content_of(idx);
                                track.midi.push(MidiRegion {
                                    name: name.clone(),
                                    start,
                                    length: *length,
                                    notes,
                                    controls,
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
        file_name,
        folder,
        trim_in,
        frames,
        sample_rate,
    })
}

#[cfg(test)]
mod tests {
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
}
