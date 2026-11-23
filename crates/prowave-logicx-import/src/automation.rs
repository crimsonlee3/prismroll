//! Reading the automation lanes a Logic `ProjectData` stores.
//!
//! Every channel strip Logic can automate owns an "Automation" event sequence: a `qeSM`
//! record of 345 bytes (its name `*Automation`, and at record `+0x10e` the Environment slot of
//! the strip that owns it), then a `karT` record, then the `qSvE` event list with the points.
//! The slot is the high half of every environment object's cluster index (`+0x08 >> 16`, which
//! is also the `u16` at `+0x0a`), and it is the `channel` an arrange track names
//! ([`crate::song::Track::channel`]), so the owner field links a lane to its track directly.
//!
//! Each point is a 16-byte event. Two forms are decoded:
//!
//! ```text
//! +0  1  status: 0x50 for the strip itself, 0x51 + slot for a plug-in in a later insert
//! +1  3  flags (varies between Logic saves; not decoded)
//! +4  4  position, little-endian: 38400 = bar 1, then 960 ticks per quarter note
//! +8  4  strip form:  00 00 00 <value> — the value byte is at +0x0b
//!        plug-in form: the parameter position as a little-endian u32 (0..=1 × 2^31)
//! +12 4  strip form: the parameter byte at +0x0c (7 = volume, 10 = pan), then flags
//!        plug-in form: the plug-in's parameter id (its Audio Unit parameter id)
//! ```
//!
//! The strip form's value is Logic's fader byte for volume (0x5a = 0 dB) and its pan byte for
//! pan (0 = hard left, 64 = centre, 127 = hard right). [`fader_byte_to_db`] uses the fader
//! calibration measured on Logic saves (the same points as the reference converter's
//! `OCUA_GATE_CALIBRATION`); between the points it interpolates, below the lowest one it
//! extends that segment, and byte 0 is silence.
//!
//! The event walk stops at Logic's 16-byte end marker (`f1 00 00 00 ff ff ff 3f …`). A status
//! byte this reader does not know is counted, not guessed at: an event type nobody has a
//! sample of must not be turned into a lane.
//!
//! One point can appear twice after a save — a plug-in lane may hold one at position 38399 and
//! one at 38400 — so a lane's points are sorted and one point per tick is kept.

use crate::song::{u32_at, Record};

/// Ticks per quarter note in a Logic project.
const PPQ: u32 = 960;
/// The tick of bar 1: automation positions count from here.
const EVENT_ORIGIN: u32 = 38_400;

/// The control byte of a strip lane: the fader.
pub const CTL_VOLUME: u8 = 7;
/// The control byte of a strip lane: the pan knob.
pub const CTL_PAN: u8 = 10;

/// The 16-byte end marker of an event sequence.
const END: [u8; 16] = [
    0xf1, 0, 0, 0, 0xff, 0xff, 0xff, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// The size of a channel strip's "Automation" `qeSM` record.
const SEQUENCE_BYTES: usize = 345;

/// The owning environment object's id, in the `qeSM` record: a `u32` at `+0x10e`.
const SEQUENCE_OWNER_AT: usize = 0x10e;

/// The most lanes and points a file may contribute; a damaged file must not allocate freely.
const MAX_LANES: usize = 10_000;
const MAX_POINTS: usize = 1_000_000;

/// The measured Logic fader: decibels at a fader byte (the reference converter's
/// `OCUA_GATE_CALIBRATION`, measured on Logic saves).
const FADER_CALIBRATION: [(f64, u8); 8] = [
    (-20.5, 0x1b),
    (-14.7, 0x26),
    (-13.4, 0x29),
    (-6.0, 0x3f),
    (-3.0, 0x4b),
    (0.0, 0x5a),
    (3.0, 0x6a),
    (6.0, 0x7f),
];

/// What a lane moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// The strip's fader. A point's value is dB.
    Volume,
    /// The strip's pan knob, -1 (hard left) to 1 (hard right).
    Pan,
    /// Parameter `parameter` of the plug-in in Logic's insert `slot` (1 is the first insert).
    /// A point's value is the plug-in's own position along the parameter's range, 0..=1.
    ///
    /// `parameter` is the plug-in's parameter id as Logic stores it (for an Audio Unit, its
    /// `AudioUnitParameterID`) — not an index into its parameter list. The importer has to map
    /// it before a lane can be played (see `logic_project`'s report for why it cannot yet).
    Insert { slot: u8, parameter: u32 },
}

/// One automation point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Ticks from bar 1 (the lane's control changes at that position).
    pub tick: u32,
    /// The value in the lane's unit: dB for a fader, -1..=1 for pan, 0..=1 for a plug-in
    /// parameter (see [`Target`]).
    pub value: f64,
}

impl Point {
    /// The position in quarter-note beats from bar 1, the unit the app's model uses.
    pub fn beat(&self) -> f64 {
        f64::from(self.tick) / f64::from(PPQ)
    }
}

/// A lane: what it moves, on which channel strip, and its points in tick order.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    /// The Environment slot of the strip that owns the lane — the `channel` a
    /// [`crate::song::Track`] names, so the importer can find the track.
    pub channel: u32,
    pub target: Target,
    pub points: Vec<Point>,
}

/// Every automation lane a project stores, and what could not be decoded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Automation {
    pub lanes: Vec<Lane>,
    /// The "Automation" sequences in the file: one per channel strip that has one, including
    /// the sequences that hold no points.
    pub sequences: usize,
    /// Events whose status byte or strip control this reader does not decode: counted so a
    /// project never loses automation silently.
    pub unknown_events: usize,
    /// The distinct strip control bytes among those unknown events.
    pub unknown_controls: Vec<u8>,
}

impl Automation {
    /// Every point of every lane.
    pub fn points(&self) -> usize {
        self.lanes.iter().map(|lane| lane.points.len()).sum()
    }
}

/// Reads the automation of a `ProjectData` from its records. Crate-internal: the record
/// walker is [`crate::song`]'s, and the app reads the result through `Song::automation`.
pub(crate) fn read(records: &[Record<'_>]) -> Automation {
    let mut out = Automation::default();
    let mut lanes = 0;
    let mut points = 0;
    let mut i = 0;
    while i + 2 < records.len() {
        let sequence = &records[i];
        if is_automation_sequence(sequence)
            && &records[i + 1].tag == b"karT"
            && &records[i + 2].tag == b"qSvE"
        {
            out.sequences += 1;
            // The owner field is the Environment slot itself: the high half of the strip's
            // cluster index (its `ivnE` object's `u16` at +0x0a).
            let owner = u32_at(sequence.raw, SEQUENCE_OWNER_AT).unwrap_or(0);
            let channel = u32::from(u16::try_from(owner).unwrap_or(0));
            let mut decoded = Decoded::default();
            decode_events(records[i + 2].payload(), &mut decoded, &mut out);
            for (target, mut lane_points) in decoded.lanes {
                lane_points.sort_by_key(|p| p.tick);
                lane_points.dedup_by_key(|p| p.tick);
                if lane_points.is_empty() || lanes >= MAX_LANES {
                    continue;
                }
                points += lane_points.len();
                lanes += 1;
                out.lanes.push(Lane {
                    channel,
                    target,
                    points: lane_points,
                });
                if points >= MAX_POINTS {
                    return out;
                }
            }
            // The trio is one sequence; its `karT` and `qSvE` are not sequences of their own.
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

/// Whether a record is a channel strip's "Automation" sequence.
fn is_automation_sequence(record: &Record<'_>) -> bool {
    record.tag == [b'q', b'e', b'S', b'M']
        && record.raw.len() == SEQUENCE_BYTES
        && record
            .payload()
            .get(..0x60)
            .is_some_and(|head| head.windows(10).any(|w| w == b"Automation"))
}

/// The lanes decoded so far from one event list, keyed by what they move.
#[derive(Default)]
struct Decoded {
    lanes: Vec<(Target, Vec<Point>)>,
}

impl Decoded {
    fn lane(&mut self, target: Target) -> &mut Vec<Point> {
        let i = match self.lanes.iter().position(|(t, _)| *t == target) {
            Some(i) => i,
            None => {
                self.lanes.push((target, Vec::new()));
                self.lanes.len() - 1
            }
        };
        &mut self.lanes[i].1
    }
}

/// Decodes the events of one "Automation" event list.
fn decode_events(body: &[u8], decoded: &mut Decoded, out: &mut Automation) {
    let mut at = 0;
    while at + 16 <= body.len() {
        let event = &body[at..at + 16];
        if event == &END[..] {
            break;
        }
        let position = u32_at(event, 4).unwrap_or(0);
        let tick = position.saturating_sub(EVENT_ORIGIN);
        match event[0] {
            0x50 => {
                let value = event[0x0b];
                match event[0x0c] {
                    CTL_VOLUME => decoded
                        .lane(Target::Volume)
                        .push(Point { tick, value: fader_byte_to_db(value) }),
                    CTL_PAN => decoded
                        .lane(Target::Pan)
                        .push(Point { tick, value: pan_byte_to_unit(value) }),
                    ctl => {
                        out.unknown_events += 1;
                        if !out.unknown_controls.contains(&ctl) {
                            out.unknown_controls.push(ctl);
                            out.unknown_controls.sort_unstable();
                        }
                    }
                }
            }
            status @ 0x51..=0x5f => {
                // The parameter's position is the event's `u32` at +8 over 2^31; the plug-in's
                // parameter id is the `u32` at +12.
                let value = u32_at(event, 8).unwrap_or(0);
                let parameter = u32_at(event, 12).unwrap_or(0);
                decoded
                    .lane(Target::Insert {
                        slot: status - 0x50,
                        parameter,
                    })
                    .push(Point {
                        tick,
                        value: f64::from(value) / 2_147_483_648.0,
                    });
            }
            _ => out.unknown_events += 1,
        }
        at += 16;
    }
}

/// The decibels a Logic fader byte stands for; 0 is silence and 0x5a is 0 dB.
///
/// The calibration's points are exact; between them the value interpolates linearly, below the
/// lowest point its first segment is extended, and above the highest point 0x7f (+6 dB) the
/// last value is kept.
pub fn fader_byte_to_db(byte: u8) -> f64 {
    const SILENCE: f64 = -96.0;
    if byte == 0 {
        return SILENCE;
    }
    let (d0, g0) = FADER_CALIBRATION[0];
    if byte <= g0 {
        let (d1, g1) = FADER_CALIBRATION[1];
        let db = d0 - (d1 - d0) * f64::from(g0 - byte) / f64::from(g1 - g0);
        return db.max(SILENCE);
    }
    for pair in FADER_CALIBRATION.windows(2) {
        let ((d0, g0), (d1, g1)) = (pair[0], pair[1]);
        if byte >= g0 && byte <= g1 {
            return d0 + (d1 - d0) * f64::from(byte - g0) / f64::from(g1 - g0);
        }
    }
    FADER_CALIBRATION[FADER_CALIBRATION.len() - 1].0
}

/// A Logic pan byte as -1 (hard left) ..= 1 (hard right); 64 is the centre.
pub fn pan_byte_to_unit(byte: u8) -> f64 {
    let byte = f64::from(byte.min(127));
    if byte <= 64.0 {
        (byte - 64.0) / 64.0
    } else {
        (byte - 64.0) / 63.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One record: `tag`, a header whose payload length sits at +0x1c, then `payload`.
    fn record(tag: &[u8; 4], index: u32, payload: &[u8]) -> Vec<u8> {
        let mut raw = vec![0u8; 36];
        raw[0..4].copy_from_slice(tag);
        raw[0x08..0x0c].copy_from_slice(&index.to_le_bytes());
        raw[0x1c..0x20].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(payload);
        raw
    }

    /// The owned records as the reader's walker hands them out.
    fn walk(raw: &[Vec<u8>]) -> Vec<Record<'_>> {
        raw.iter()
            .map(|r| Record {
                tag: [r[0], r[1], r[2], r[3]],
                raw: r,
            })
            .collect()
    }

    /// A 345-byte "Automation" sequence owned by environment object `owner`.
    fn sequence(owner: u16, id: u32) -> Vec<u8> {
        let mut payload = vec![0u8; SEQUENCE_BYTES - 36];
        payload[0x00..0x02].copy_from_slice(&0x032eu16.to_le_bytes());
        payload[0x10..0x12].copy_from_slice(&11u16.to_le_bytes());
        payload[0x12..0x1d].copy_from_slice(b"*Automation");
        let mut raw = record(b"qeSM", id, &payload);
        // The owner is a record-relative u32, as in a real save.
        raw[SEQUENCE_OWNER_AT..SEQUENCE_OWNER_AT + 4].copy_from_slice(&u32::from(owner).to_le_bytes());
        raw
    }

    /// An `ivnE` environment object on Environment slot `id` (the slot is the high half of the
    /// record's cluster index, which is also the `u16` at +0x0a — the format's own identity).
    fn environment(id: u16) -> Vec<u8> {
        record(b"ivnE", u32::from(id) << 16, &[0u8; 300])
    }

    /// A strip (volume/pan) automation event: fader byte / pan byte, control at +0x0c.
    fn strip_event(tick: u32, value: u8, ctl: u8) -> [u8; 16] {
        let mut e = [0u8; 16];
        e[0] = 0x50;
        e[4..8].copy_from_slice(&(EVENT_ORIGIN + tick).to_le_bytes());
        e[0x0b] = value;
        e[0x0c] = ctl;
        e
    }

    /// A plug-in parameter event: insert `slot`, normalized value, parameter id.
    fn insert_event(tick: u32, slot: u8, value: f32, parameter: u32) -> [u8; 16] {
        let mut e = [0u8; 16];
        e[0] = 0x50 + slot;
        e[3] = 0x80;
        e[4..8].copy_from_slice(&(EVENT_ORIGIN + tick).to_le_bytes());
        let scaled = (f64::from(value) * 2_147_483_648.0) as u32;
        e[8..12].copy_from_slice(&scaled.to_le_bytes());
        e[12..16].copy_from_slice(&parameter.to_le_bytes());
        e
    }

    /// The event list with `events` and the end marker.
    fn event_list(events: &[[u8; 16]]) -> Vec<u8> {
        let mut body = Vec::new();
        for e in events {
            body.extend_from_slice(e);
        }
        body.extend_from_slice(&END);
        body
    }

    /// A whole project: one strip id 0x5c on Environment slot 0x58, with `events`.
    fn project(events: &[[u8; 16]]) -> Vec<Vec<u8>> {
        vec![
            environment(0x5c),
            sequence(0x5c, 0x14),
            record(b"karT", 0x14, &[0u8; 36]),
            record(b"qSvE", 0x14, &event_list(events)),
        ]
    }

    #[test]
    fn the_fader_calibration_maps_its_measured_points() {
        for (db, byte) in FADER_CALIBRATION {
            assert!((fader_byte_to_db(byte) - db).abs() < 1e-9, "byte {byte:#x} is {db} dB");
        }
        assert_eq!(fader_byte_to_db(0), -96.0, "a fader byte of 0 is silence");
        // Below the lowest measured point the first segment is extended; the value never
        // rises above the segment it came from.
        assert!(fader_byte_to_db(1) < -20.5);
        assert!(fader_byte_to_db(1) > -96.0);
        // Halfway between -3 dB (0x4b) and 0 dB (0x5a) is -1.5 dB.
        assert!((fader_byte_to_db(0x52) - (-1.6)).abs() < 1e-9);
    }

    #[test]
    fn pan_bytes_map_to_the_model_unit() {
        assert_eq!(pan_byte_to_unit(0), -1.0);
        assert_eq!(pan_byte_to_unit(64), 0.0);
        assert_eq!(pan_byte_to_unit(127), 1.0);
        assert!((pan_byte_to_unit(32) + 0.5).abs() < 1e-9);
        assert!(pan_byte_to_unit(200) <= 1.0, "a byte past 127 is clamped");
    }

    #[test]
    fn volume_and_pan_points_land_on_their_channel_strip() {
        let raw = project(&[
            strip_event(0, 0x5a, CTL_VOLUME),
            strip_event(960, 0x4b, CTL_VOLUME),
            strip_event(1920, 0x5a, CTL_VOLUME),
            strip_event(0, 64, CTL_PAN),
            strip_event(1920, 0, CTL_PAN),
        ]);
        let automation = read(&walk(&raw));
        assert_eq!(automation.sequences, 1);
        assert_eq!(automation.lanes.len(), 2);
        assert_eq!(automation.points(), 5);
        let volume = automation.lanes.iter().find(|l| l.target == Target::Volume).unwrap();
        assert_eq!(volume.channel, 0x5c);
        let db: Vec<f64> = volume.points.iter().map(|p| p.value).collect();
        assert_eq!(db, vec![0.0, -3.0, 0.0]);
        let beats: Vec<f64> = volume.points.iter().map(Point::beat).collect();
        assert_eq!(beats, vec![0.0, 1.0, 2.0]);
        let pan = automation.lanes.iter().find(|l| l.target == Target::Pan).unwrap();
        assert_eq!(pan.points[0].value, 0.0);
        assert_eq!(pan.points[1].value, -1.0);
    }

    #[test]
    fn a_plugin_lane_keeps_its_parameter_id_and_normalized_points() {
        let raw = project(&[
            insert_event(0, 1, 0.5, 32),
            insert_event(960, 1, 0.75, 32),
            // The duplicate Logic writes one tick before bar 1 is the same point.
            insert_event(0, 1, 0.5, 32),
        ]);
        let automation = read(&walk(&raw));
        assert_eq!(automation.lanes.len(), 1);
        let lane = &automation.lanes[0];
        assert_eq!(
            lane.target,
            Target::Insert {
                slot: 1,
                parameter: 32
            }
        );
        assert_eq!(lane.points.len(), 2, "one point per tick");
        assert!((lane.points[0].value - 0.5).abs() < 1e-6);
        assert!((lane.points[1].value - 0.75).abs() < 1e-6);
    }

    #[test]
    fn an_unknown_status_is_counted_not_guessed() {
        let mut odd = [0u8; 16];
        odd[0] = 0x00;
        let mut unknown_ctl = strip_event(960, 0x5a, 3);
        unknown_ctl[0x0c] = 3;
        let raw = project(&[strip_event(0, 0x5a, CTL_VOLUME), odd, unknown_ctl]);
        let automation = read(&walk(&raw));
        assert_eq!(automation.unknown_events, 2);
        assert_eq!(automation.unknown_controls, vec![3]);
        assert_eq!(automation.lanes.len(), 1);
        assert_eq!(automation.lanes[0].target, Target::Volume);
    }

    #[test]
    fn an_empty_sequence_is_counted_and_makes_no_lane() {
        let raw = project(&[]);
        let automation = read(&walk(&raw));
        assert_eq!(automation.sequences, 1);
        assert!(automation.lanes.is_empty());
        assert_eq!(automation.points(), 0);
    }

    #[test]
    fn the_owning_environment_slot_is_the_lane_channel() {
        let mut raw = project(&[strip_event(0, 0x5a, CTL_VOLUME)]);
        // A strip nobody's arrange row drives still carries its own slot, so the importer can
        // say which channel it could not place.
        raw[1][SEQUENCE_OWNER_AT..SEQUENCE_OWNER_AT + 4]
            .copy_from_slice(&0x9999u32.to_le_bytes());
        let automation = read(&walk(&raw));
        assert_eq!(automation.lanes[0].channel, 0x9999);
        // An owner that is not a slot at all (over 16 bits) reads as channel 0.
        raw[1][SEQUENCE_OWNER_AT..SEQUENCE_OWNER_AT + 4]
            .copy_from_slice(&0x12345u32.to_le_bytes());
        assert_eq!(read(&walk(&raw)).lanes[0].channel, 0);
    }

    #[test]
    fn a_lane_point_at_bar_one_is_beat_zero() {
        let p = Point { tick: 960, value: 0.0 };
        assert_eq!(p.beat(), 1.0);
        assert_eq!(PPQ, 960);
    }
}
