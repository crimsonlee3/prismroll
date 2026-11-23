//! Builds the synthetic `.logicx` fixtures the reader and importer tests use.
//!
//! The donor is `tests/fixtures/F4b_midinotes.logicx` (LogicProFormatWriter, MIT). The
//! synthetic fixtures are the donor with a handful of records cloned and patched:
//!
//! - `SYNTHETIC_strips.logicx`: three arrange tracks whose channel strips carry plug-ins and
//!   instruments (a Drum Kit Designer kit, a Quick Sampler single sample, two Audio Units and
//!   two native effects), and the kit's and the Quick Sampler's samples in `Media/Audio Files`
//!   (one kit sample deliberately missing). Its MIDI regions are the import fault's fixture:
//!   one-bar regions at bars 1, 2 and 3 (the bar-1 and bar-3 ones on the same track, so a
//!   region whose length is converted wrongly overlaps its neighbour), and a repeating region
//!   at bar 5 whose content is two bars long (its child carries one bar of notes and a two-bar
//!   span, as Logic keeps a looped region) placed twice, at bars 5 and 7, so one child sequence
//!   feeds two placements.
//! - `SYNTHETIC_34.logicx`: the donor in 3/4 with a region at bar 3 that is one bar long, to
//!   check the tick → bar conversion against a signature that is not 4/4.
//! - `SYNTHETIC_routing.logicx`: the routing graph — a track with two sends at different
//!   levels, a track that plays into the same bus, an Aux fed by both, an Aux that outputs to
//!   another bus, an Aux with no arrange track, and a side-chain-only send to a bus no Aux
//!   listens to. The record layout is the Logic 11 shape measured in the `fl2logic-ref`
//!   captures; no Logic project bytes are committed.
//! - `SYNTHETIC_automation.logicx`: the donor plus a hand-written automation event list on its
//!   one track's channel (fader and pan points, plus a two-point plug-in parameter lane on a
//!   Channel EQ insert), so the reader and the import's automation groups can be checked
//!   end to end from a project file.
//!
//! Run from the crate: `cargo run --example make_synthetic_fixtures --offline`.
//!
//! Record layouts are the ones the reader understands (see `src/song.rs` and
//! `LOGICX-FORMAT-SPEC.md`): 24-byte root header, then 36-byte-header records whose payload
//! size is a `u32` at +0x1c; `ivnE` environment channel at `idx = slot << 16`, name length at
//! raw 0xc2 and name at raw 0xc4, channel UUID at name-end + 0x11f; `OCuA` mixer strip with
//! the magic `0x1235` at payload + 0x0a, name at payload + 0x3c and the channel UUID at raw
//! 0xbd; `UCuA` insert grouped by `header ordinal >> 16` with the plug-in name at payload
//! + 0x78 and the identity (native `GAME` or an AudioUnit triple) at payload + 0x84.

use std::path::{Path, PathBuf};

const MAGIC: [u8; 4] = [0x23, 0x47, 0xc0, 0xab];
const ARRANGE_IDX: u32 = 0x40000;
const REGION_IDX: u32 = 0x1c0000;
const NEW_REGION_IDX: u32 = 0x200000;
/// Region placements count from bar 1 at 34560 ticks (9 bars of 4/4).
const REGION_ORIGIN: u32 = 34_560;

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn put_u16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn tag(raw: &[u8]) -> &[u8] {
    &raw[0..4]
}

/// Walks the donor into its root header and the raw bytes of every record.
fn parse(data: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    assert_eq!(&data[0..4], &MAGIC, "donor magic");
    let root_len = u32_at(data, 0x10) as usize;
    let end = 24 + root_len;
    assert_eq!(end, data.len(), "donor root length");
    let mut records = Vec::new();
    let mut pos = 24;
    while pos < end {
        let t = &data[pos..pos + 4];
        let size = if t == MAGIC {
            24 + u32_at(data, pos + 0x10) as usize
        } else {
            36 + u32_at(data, pos + 0x1c) as usize
        };
        assert!(pos + size <= end, "record at {pos:#x} runs past the end");
        records.push(data[pos..pos + size].to_vec());
        pos += size;
    }
    (data[0..24].to_vec(), records)
}

/// The record list back to a `ProjectData`, with the root length patched.
fn serialize(header: &[u8], records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.iter().flatten().copied().collect();
    let mut out = header.to_vec();
    put_u32(&mut out, 0x10, body.len() as u32);
    out.extend(body);
    out
}

fn find<'a>(records: &'a [Vec<u8>], wanted: &[u8], test: impl Fn(&[u8]) -> bool) -> &'a Vec<u8> {
    records
        .iter()
        .find(|r| tag(r) == wanted && test(r))
        .unwrap_or_else(|| panic!("donor has no {} record", String::from_utf8_lossy(wanted)))
}

fn payload(raw: &[u8]) -> &[u8] {
    &raw[36..]
}

/// The 16-byte UUID a full `OCuA` strip carries as its record's **last 16 bytes**. It sits at
/// raw 0xbd only while the record is the bare 205-byte shape; Logic grows the record for a strip
/// that carries inserts (253 or 257 bytes on real Logic 11 saves) and the UUID stays at the end.
fn strip_uuid(raw: &[u8]) -> [u8; 16] {
    let mut uuid = [0u8; 16];
    uuid.copy_from_slice(&raw[raw.len() - 16..]);
    uuid
}

/// Grow a strip record the way Logic's own save does when the strip carries inserts: `extra`
/// bytes go before the trailing `0xff` + UUID, the record's declared payload size grows with
/// them, and the UUID stays the record's last 16 bytes.
fn grow_strip(raw: &mut Vec<u8>, extra: usize) {
    let at = raw.len() - 17;
    raw.splice(at..at, std::iter::repeat(0u8).take(extra));
    let size = u32_at(raw, 0x1c) + extra as u32;
    put_u32(raw, 0x1c, size);
}

/// Give a strip record the channel UUID `uuid`, written where Logic keeps it: the record's last
/// 16 bytes. A save has one UUID per strip, so a fixture that reuses a donor strip as another
/// channel must change it, or two environment objects would claim the same strip.
fn set_strip_uuid(raw: &mut [u8], uuid: &[u8; 16]) {
    let at = raw.len() - 16;
    raw[at..].copy_from_slice(uuid);
}

/// A new environment channel-strip object (`ivnE`) for `slot`, named `name`, bound to the
/// mixer strip with `uuid`.
fn environment(template: &[u8], slot: u32, name: &str, uuid: &[u8; 16]) -> Vec<u8> {
    assert!(name.len() < 40, "name fits the fixed field");
    let mut raw = template.to_vec();
    put_u32(&mut raw, 0x08, slot << 16);
    put_u32(&mut raw, 0x34, slot); // payload + 0x10: the slot, as ivnE keeps it
    let len = name.len() as u16;
    put_u16(&mut raw, 0xc2, len);
    raw[0xc4..0xc4 + name.len()].copy_from_slice(name.as_bytes());
    for b in &mut raw[0xc4 + name.len()..0xc4 + name.len() + 8] {
        *b = 0;
    }
    let name_end = 0xc4 + name.len() + (name.len() & 1);
    let at = name_end + 0x11f;
    raw[at..at + 16].copy_from_slice(uuid);
    raw
}

/// An arrange row (`karT`, 93 bytes) placed at `ordinal` and pointing at environment `slot`.
fn arrange_row(template: &[u8], ordinal: u16, slot: u32) -> Vec<u8> {
    let mut raw = template.to_vec();
    put_u16(&mut raw, 0x12, ordinal);
    put_u16(&mut raw, 0x14, 0); // populated
    put_u32(&mut raw, 0x2a, slot << 16); // environment channel index
    put_u32(&mut raw, 0x2c, slot); // the same channel as a slot number
    raw[0x24] = 1; // a normal arrange track
    raw
}

/// A `UCuA` insert record on strip `strip`, slot `slot`.
fn insert(
    header_template: &[u8],
    strip: u32,
    slot: u16,
    preset: &str,
    name: &str,
    identity: Identity,
    samples: &[&str],
) -> Vec<u8> {
    insert_with_state(
        header_template,
        strip,
        slot,
        preset,
        name,
        identity,
        samples,
        None,
    )
}

/// An insert with the Audio Unit's saved state (an `.aupreset` XML property list carrying the
/// `marker`), the way a real Logic 11 save stores an AU's settings after the fixed fields.
fn insert_with_state(
    header_template: &[u8],
    strip: u32,
    slot: u16,
    preset: &str,
    name: &str,
    identity: Identity,
    samples: &[&str],
    marker: Option<&str>,
) -> Vec<u8> {
    let mut pay = vec![0u8; 0x90];
    put_u32(&mut pay, 0x00, 0x90);
    put_u16(&mut pay, 0x04, 2); // KIND 2: native plugin-setting blob
    put_u16(&mut pay, 0x06, slot);
    put_u16(&mut pay, 0x0a, 0x1235);
    pay[0x0e..0x0e + preset.len()].copy_from_slice(preset.as_bytes());
    pay[0x78..0x78 + name.len()].copy_from_slice(name.as_bytes());
    match identity {
        Identity::Native => pay[0x84..0x88].copy_from_slice(b"GAME"),
        // Logic 11's Quick Sampler carries its own 4CC (`MELC`), not `GAME`.
        Identity::QuickSampler => pay[0x84..0x88].copy_from_slice(b"MELC"),
        Identity::AudioUnit {
            kind,
            subtype,
            manufacturer,
        } => {
            pay[0x84..0x88].copy_from_slice(&reversed(manufacturer));
            pay[0x88..0x8c].copy_from_slice(&reversed(kind));
            pay[0x8c..0x90].copy_from_slice(&reversed(subtype));
        }
    }
    if !samples.is_empty() || marker.is_some() {
        pay.extend_from_slice(aupreset(samples, marker).as_bytes());
    }
    let mut raw = header_template.to_vec();
    put_u32(&mut raw, 0x1c, pay.len() as u32);
    raw.extend(pay);
    put_u32(&mut raw, 0x0c, strip << 16); // owning channel strip
    put_u16(&mut raw, 0x12, slot);
    put_u32(&mut raw, 0x08, 0x240000); // the shared channel-strip pool
    raw
}

/// An insert of one of Logic's own plug-ins (`GAME`) carrying its "GAMETSPP" state envelope:
/// a fixed 24-byte header, then `values` as little-endian float32, beginning 40 bytes after the
/// `GAME` tag (payload +0xAC). This is the shape a real Logic 11 save stores for ChromaVerb and
/// friends; the fixture is hand-written so the reader's extraction is pinned down.
fn insert_with_stock_state(
    header_template: &[u8],
    strip: u32,
    slot: u16,
    name: &str,
    values: &[f32],
) -> Vec<u8> {
    let mut pay = vec![0u8; 0xAC];
    put_u32(&mut pay, 0x00, 0x90);
    put_u16(&mut pay, 0x04, 2); // KIND 2: native plugin-setting blob
    put_u16(&mut pay, 0x06, slot);
    put_u16(&mut pay, 0x0a, 0x1235);
    pay[0x78..0x78 + name.len()].copy_from_slice(name.as_bytes());
    pay[0x84..0x88].copy_from_slice(b"GAME");
    pay.extend_from_slice(&((24 + 4 * values.len()) as u32).to_le_bytes());
    pay.extend_from_slice(&1u32.to_le_bytes());
    pay.extend_from_slice(&(values.len() as u32).to_le_bytes());
    pay.extend_from_slice(b"GAMETSPP");
    pay.extend_from_slice(&0x11Fu32.to_le_bytes()); // ChromaVerb's flags value
    for value in values {
        pay.extend_from_slice(&value.to_le_bytes());
    }
    let mut raw = header_template.to_vec();
    put_u32(&mut raw, 0x1c, pay.len() as u32);
    raw.extend(pay);
    put_u32(&mut raw, 0x0c, strip << 16); // owning channel strip
    put_u16(&mut raw, 0x12, slot);
    put_u32(&mut raw, 0x08, 0x240000); // the shared channel-strip pool
    raw
}

/// AudioUnit OSTypes are stored byte-reversed.
fn reversed(code: &str) -> [u8; 4] {
    let b = code.as_bytes();
    assert_eq!(b.len(), 4, "a 4CC");
    [b[3], b[2], b[1], b[0]]
}

/// A send record: a `UCuA` of 80 bytes (44-byte payload) whose class (`payload + 0x04`) is 0.
/// The layout is the one measured in Logic 11 saves (`CAP-L2`: destination 0x23 = Bus 2, level
/// 0x00 = -inf; `CAP-L3`: the same send turned up to 0x5a = 0 dB) and in the reference
/// converter's `routing-donors.bin`. Record offsets: `+0x0c` owning strip (`ordinal << 16`),
/// `+0x12` slot, `+0x35` level, `+0x38` destination (`0x21 + N` for Bus N), `+0x3f` the level
/// repeated, `+0x40` (payload + 0x1c) the constant 0x40 every capture carries.
fn send_record(strip: u32, slot: u16, bus: u16, level: u8) -> Vec<u8> {
    let mut raw = vec![0u8; 36];
    raw[0..4].copy_from_slice(b"UCuA");
    put_u16(&mut raw, 0x04, 2);
    put_u16(&mut raw, 0x06, 0x000e);
    put_u32(&mut raw, 0x08, 0x24_0000);
    put_u32(&mut raw, 0x0c, strip << 16);
    put_u16(&mut raw, 0x12, slot);
    put_u32(&mut raw, 0x18, 2 << 16);
    let mut pay = vec![0u8; 44];
    put_u32(&mut pay, 0x00, 0x30);
    put_u16(&mut pay, 0x0a, 0x1235);
    pay[0x10] = 1;
    pay[0x11] = level;
    pay[0x14] = 0x21 + bus as u8;
    pay[0x1b] = level;
    pay[0x1c] = 0x40;
    put_u32(&mut raw, 0x1c, pay.len() as u32);
    raw.extend(pay);
    raw
}

/// Sets a strip's routing the way Logic 11 stores it: `output` at payload + 0x5c (`0` = Stereo
/// Out, `0x10 + N` = Bus N, `0xffff` = No Output), an Aux's input at payload + 0x5e
/// (`0x0f + N` = Bus N), and the active flags at payload + 0x18/+0x19.
fn route_strip(strip: &mut [u8], output: u16, aux_in: Option<u16>, active: bool) {
    put_u16(strip, 36 + 0x5c, output);
    if let Some(bus) = aux_in {
        put_u16(strip, 36 + 0x5e, 0x0f + bus);
    }
    strip[36 + 0x18] = u8::from(active);
    strip[36 + 0x19] = u8::from(active);
}

/// A `UCuA` insert of one of Logic's own plug-ins (`GAME`), for the routing fixture.
fn native_insert(header_template: &[u8], strip: u32, slot: u16, name: &str) -> Vec<u8> {
    insert(
        header_template,
        strip,
        slot,
        "",
        name,
        Identity::Native,
        &[],
    )
}

#[derive(Clone, Copy)]
enum Identity {
    Native,
    QuickSampler,
    AudioUnit {
        kind: &'static str,
        subtype: &'static str,
        manufacturer: &'static str,
    },
}

/// The embedded `.aupreset`: an XML property list naming the instrument's samples, the way an
/// AudioUnit's saved state carries them (the reader scans the strings of an XML plist). An AU
/// `marker` is written as a state key too, so a test can tell the saved state was kept.
fn aupreset(samples: &[&str], marker: Option<&str>) -> String {
    let mut items = String::new();
    for s in samples {
        items.push_str(&format!("<string>{s}</string>"));
    }
    let state = marker
        .map(|marker| format!("<key>pro-wave-test-state</key><string>{marker}</string>"))
        .unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict><key>samples</key><array>{items}</array>{state}</dict></plist>"
    )
}

/// A cloned MIDI region (`qeSM` + notes `qSvE`) at `idx`.
fn region(records: &[Vec<u8>], idx: u32, length: Option<u32>) -> [Vec<u8>; 2] {
    let seq = find(records, b"qeSM", |r| u32_at(r, 0x08) == REGION_IDX);
    let notes = find(records, b"qSvE", |r| {
        u32_at(r, 0x08) == REGION_IDX && u16_at(r, 0x06) == 0x17
    });
    let mut seq = seq.clone();
    let mut notes = notes.clone();
    put_u32(&mut seq, 0x08, idx);
    put_u32(&mut notes, 0x08, idx);
    if let Some(length) = length {
        // The name is at payload + 0x34; the region length follows it at +0x3c.
        let len = u16_at(&seq, 0x34) as usize;
        let mut end = 0x34 + 2 + len;
        end += end & 1;
        put_u32(&mut seq, end + 0x3c, length);
    }
    [seq, notes]
}

/// The arrange placement event (`0x20`) for a MIDI region at `tick`, on track `track`,
/// content cluster `child`.
fn placement(template: &[u8], tick: u32, track: u16, child: u32) -> Vec<u8> {
    let mut ev = template[0..80].to_vec();
    put_u32(&mut ev, 0x04, REGION_ORIGIN.wrapping_add(tick));
    put_u16(&mut ev, 0x14, track);
    put_u32(&mut ev, 0x20, child * 4);
    // Logic's cached arrangement counter moves with the bar.
    let add = (tick / 3840) * 0x100;
    let counter = u32_at(&ev, 0x30).wrapping_add(add);
    put_u32(&mut ev, 0x30, counter);
    ev
}

/// A tiny valid 16-bit mono WAV of `frames` samples at 44.1 kHz.
fn wav(frames: u32, hz: f32) -> Vec<u8> {
    let mut data = Vec::new();
    for i in 0..frames {
        let t = i as f32 / 44_100.0;
        let v = (f32::sin(std::f32::consts::TAU * hz * t) * 8000.0) as i16;
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&44_100u32.to_le_bytes());
    out.extend_from_slice(&88_200u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// The tick of bar 1 in an automation position (960 ticks a quarter note).
const AUTOMATION_ORIGIN: u32 = 38_400;
/// The end marker of an automation event list.
const AUTOMATION_END: [u8; 16] = [
    0xf1, 0, 0, 0, 0xff, 0xff, 0xff, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// A channel-strip automation point (fader byte for volume, pan byte for pan).
fn strip_automation(tick: u32, value: u8, ctl: u8) -> Vec<u8> {
    let mut event = vec![0u8; 16];
    event[0] = 0x50;
    put_u32(&mut event, 4, AUTOMATION_ORIGIN + tick);
    event[0x0b] = value;
    event[0x0c] = ctl;
    event
}

/// A plug-in parameter automation point: `slot` is Logic's 1-based insert slot, `value` the
/// parameter's normalized position and `parameter` the plug-in's parameter id.
fn insert_automation(tick: u32, slot: u8, value: f32, parameter: u32) -> Vec<u8> {
    let mut event = vec![0u8; 16];
    event[0] = 0x50 + slot;
    event[3] = 0x80;
    put_u32(&mut event, 4, AUTOMATION_ORIGIN + tick);
    put_u32(&mut event, 8, (f64::from(value) * 2_147_483_648.0) as u32);
    put_u32(&mut event, 12, parameter);
    event
}

/// Replaces the event list of the "Automation" sequence owned by environment object `owner`
/// with `events` (the way a save with automation drawn holds them): the `qeSM` + `karT` +
/// `qSvE` trio keeps its ids, the event list gets the points and the end marker, and the
/// sequence is marked as holding automation.
fn set_automation(records: &mut [Vec<u8>], owner: u32, events: &[Vec<u8>]) {
    let at = (0..records.len().saturating_sub(2))
        .find(|&i| {
            tag(&records[i]) == b"qeSM"
                && records[i].len() == 345
                && u32_at(&records[i], 0x10e) == owner
                && tag(&records[i + 1]) == b"karT"
                && tag(&records[i + 2]) == b"qSvE"
        })
        .unwrap_or_else(|| panic!("donor has no automation sequence for owner {owner:#x}"));
    let mut body: Vec<u8> = events.iter().flatten().copied().collect();
    body.extend_from_slice(&AUTOMATION_END);
    let old = records[at + 2].clone();
    let mut sequence = old[0..36].to_vec();
    put_u32(&mut sequence, 0x1c, body.len() as u32);
    sequence.extend_from_slice(&body);
    records[at + 2] = sequence;
    // The flags a save with automation drawn carries (measured on the reference capture
    // CAP-L5); the reader does not depend on them, but a fixture should look like a save.
    let id = u32_at(&records[at], 0x0a);
    put_u16(&mut records[at], 0xbd, 0x0454);
    records[at][0xc1] = 1;
    put_u32(&mut records[at], 0xee, id);
    records[at][0x102] = 1;
}

struct Bundle {
    out: PathBuf,
}

impl Bundle {
    fn new(root: &Path, name: &str) -> Self {
        let out = root.join(name);
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(out.join("Alternatives/000")).expect("fixture folder");
        std::fs::create_dir_all(out.join("Media/Audio Files")).expect("media folder");
        Self { out }
    }

    fn project_data(&self, header: &[u8], records: &[Vec<u8>]) {
        std::fs::write(
            self.out.join("Alternatives/000/ProjectData"),
            serialize(header, records),
        )
        .expect("ProjectData");
    }

    fn metadata(&self, donor: &Path) {
        let src = donor.join("Alternatives/000/MetaData.plist");
        std::fs::copy(src, self.out.join("Alternatives/000/MetaData.plist"))
            .expect("MetaData.plist");
    }

    fn sample(&self, name: &str, hz: f32) {
        std::fs::write(self.out.join("Media/Audio Files").join(name), wav(4410, hz))
            .expect("sample");
    }

    fn done(&self) -> PathBuf {
        println!("wrote {}", self.out.display());
        self.out.clone()
    }
}

/// A marker event (48 bytes): a `0x12` head with its tick, one `0x88` data line (text slot at
/// +0, kind at +8, length at +12) and a second all-zero `0x88` line.
fn marker_event(tick: u32, slot: u32, length: u32, flags: u8) -> Vec<u8> {
    let mut ev = vec![0u8; 48];
    put_u16(&mut ev, 0, 0x12);
    put_u32(&mut ev, 4, tick);
    ev[15] = flags;
    ev[16 + 7] = 0x88;
    put_u32(&mut ev, 16, slot);
    put_u32(&mut ev, 16 + 12, length);
    ev[32 + 7] = 0x88;
    ev
}

/// A text record (`qSxT`): its slot in the header at +10, the text NUL-terminated from
/// payload +98 (where Logic's saves put it; a name Logic renamed is an RTF document there).
fn text_record(template: &[u8], slot: u16, text: &str) -> Vec<u8> {
    let mut raw = template[0..36].to_vec();
    raw[0..4].copy_from_slice(b"qSxT");
    put_u16(&mut raw, 0x0a, slot);
    let mut pay = vec![0u8; 98];
    pay.extend_from_slice(text.as_bytes());
    pay.push(0);
    put_u32(&mut raw, 0x1c, pay.len() as u32);
    raw.extend(pay);
    raw
}

/// The position of the `OCuA` strip whose mixer ordinal is `ordinal`.
fn strip_index(records: &[Vec<u8>], ordinal: u32) -> usize {
    records
        .iter()
        .position(|r| tag(r) == b"OCuA" && r.len() >= 36 + 0x5e && u32_at(r, 0x0c) >> 16 == ordinal)
        .unwrap_or_else(|| panic!("no mixer strip {ordinal}"))
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let donor = root.join("F4b_midinotes.logicx");
    let data = std::fs::read(donor.join("Alternatives/000/ProjectData")).expect("donor");
    let (header, records) = parse(&data);

    // ---- the donor's records our fixtures clone -----------------------------------------
    let env_template = find(&records, b"ivnE", |r| u32_at(r, 0x08) >> 16 == 0x58).clone();
    let audio1_strip = find(&records, b"OCuA", |r| {
        u16_at(r, 0x24 + 0x0a) == 0x1235 && payload(r)[4] == 0x40 && {
            let name = &payload(r)[0x3c..0x4c];
            name.starts_with(b" Audio 1")
        }
    })
    .clone();
    let track_row = find(&records, b"karT", |r| {
        u32_at(r, 0x08) == ARRANGE_IDX && u16_at(r, 0x14) == 0 && r[0x24] == 1
    })
    .clone();
    let master_row = find(&records, b"karT", |r| {
        u32_at(r, 0x08) == ARRANGE_IDX && u16_at(r, 0x14) == 0 && r[0x24] == 3
    })
    .clone();
    let insert_header = find(&records, b"UCuA", |r| u32_at(r, 0x08) == 0x240000)[0..36].to_vec();
    // The donor's metronome instrument sits on the Inst 2 strip; the fixture reuses that strip
    // as the Keys track's channel, so drop the metronome from it (a synthetic simplification).
    let records: Vec<Vec<u8>> = records
        .into_iter()
        .filter(|r| {
            !(tag(r) == b"UCuA"
                && payload(r)
                    .get(0x78..0x84)
                    .is_some_and(|n| n.split(|b| *b == 0).next() == Some(&b"Klopfgeist"[..])))
        })
        .collect();

    // ---- SYNTHETIC_strips: three tracks, strips with plug-ins, two one-bar regions -------
    // Track 0 keeps the donor's `Inst 1` channel (environment 0x58, mixer strip 37).
    // Tracks 1 and 2 get new environment objects bound by UUID to the donor's Inst 2 (38) and
    // Audio 1 (0) strips, so a positional strip list would attach their plug-ins wrongly.
    let audio1_uuid = strip_uuid(&audio1_strip);
    let mut strips_records = records.clone();
    // The donor's `Inst 2` strip is the metronome's channel: its UUID is the Click environment
    // object's. Give the reused strip its own UUID (as Logic has one per strip), so the new Keys
    // object is the only one a UUID match can find.
    let keys_uuid = [0x4bu8; 16];
    let keys_at = strip_index(&strips_records, 38);
    set_strip_uuid(&mut strips_records[keys_at], &keys_uuid);
    strips_records.push(environment(&env_template, 0x5c, "Keys", &keys_uuid));
    strips_records.push(environment(&env_template, 0x60, "GTR", &audio1_uuid));
    strips_records.push(arrange_row(&track_row, 1, 0x5c));
    strips_records.push(arrange_row(&track_row, 2, 0x60));
    let mut master = master_row.clone();
    put_u16(&mut master, 0x12, 3);
    strips_records.push(master);
    // Plug-ins: strip 37 (Drums) gets the kit and a FabFilter effect; strip 38 (Keys) gets the
    // Quick Sampler and a Compressor; strip 0 (Audio 1) gets an unofficial UAD effect (no
    // catalog entry: it must be reported, not dropped) and a Channel EQ.
    strips_records.push(insert(
        &insert_header,
        37,
        0,
        "SoCal Kit.pst",
        "Drum Kit Designer",
        Identity::Native,
        &[
            "kick.wav",
            "snare.wav",
            "hat.wav",
            "tom.wav", // not in the bundle: reported as missing
        ],
    ));
    strips_records.push(insert_with_state(
        &insert_header,
        37,
        1,
        "",
        "Pro-Q 4",
        Identity::AudioUnit {
            kind: "aufx",
            subtype: "FQ4p",
            manufacturer: "FabF",
        },
        &[],
        Some("ProQ4 saved settings"),
    ));
    strips_records.push(insert(
        &insert_header,
        38,
        0,
        "vox.aupreset",
        "Quick Sampler",
        Identity::AudioUnit {
            kind: "aumu",
            subtype: "QSam",
            manufacturer: "appl",
        },
        &["vox.wav"],
    ));
    strips_records.push(insert(
        &insert_header,
        38,
        1,
        "",
        "Compressor",
        Identity::Native,
        &[],
    ));
    strips_records.push(insert(
        &insert_header,
        0,
        0,
        "",
        "Fairchild 660",
        Identity::AudioUnit {
            kind: "aufx",
            subtype: "Fair",
            manufacturer: "UADx",
        },
        &[],
    ));
    strips_records.push(insert(
        &insert_header,
        0,
        1,
        "",
        "Channel EQ",
        Identity::Native,
        &[],
    ));
    // A stock plug-in with a hand-written state envelope on the Keys strip: its decay (index 6
    // of 81 values) is 2.5 s, the value a real capture proved, so the import test can check the
    // settings decode end to end from a project file.
    let mut chromaverb = [0.0f32; 81];
    chromaverb[6] = 2.5;
    strips_records.push(insert_with_stock_state(
        &insert_header,
        38,
        2,
        "ChromaVerb",
        &chromaverb,
    ));
    // More MIDI regions, each a clone of the donor's bar-1 region at a new child index:
    // child 8 is the bar-2 region on track 1; child 9 the bar-3 region on track 0 (the same
    // track as the bar-1 region); child 10 is the repeating region, whose stored length is two
    // bars while its notes still cover one, as a looped region's content is kept once. Child
    // 10 is placed twice (bars 5 and 7) so one child sequence feeds two arrangements.
    let [seq8, notes8] = region(&records, NEW_REGION_IDX, None);
    let [seq9, notes9] = region(&records, NEW_REGION_IDX + 0x40000, None);
    let [seq10, notes10] = region(&records, NEW_REGION_IDX + 0x80000, Some(7680));
    for part in [seq8, notes8, seq9, notes9, seq10, notes10] {
        strips_records.push(part);
    }
    {
        let pos = strips_records
            .iter()
            .position(|r| {
                tag(r) == b"qSvE" && u32_at(r, 0x08) == ARRANGE_IDX && u16_at(r, 0x06) == 0x17
            })
            .expect("arrange sequence");
        let old = strips_records[pos].clone();
        let body = &old[36..];
        let events = &body[..body.len() - 16]; // everything before the 16-byte tail
        let tail = &body[body.len() - 16..];
        let template = &events[0..80];
        let mut payload = events.to_vec();
        // 960 ticks a beat, 3840 a 4/4 bar.
        // A placement's track field is 1-based (the reader subtracts one). Everything goes on
        // track 1 so the bar-1 and bar-3 regions share a track: a length converted wrongly makes
        // one run over the other, which is the overlap this fixture pins down.
        payload.extend(placement(template, 3840, 1, 8)); // bar 2
        payload.extend(placement(template, 7680, 1, 9)); // bar 3, same track as bar 1
        payload.extend(placement(template, 15_360, 1, 10)); // bar 5, the two-bar repeat
        payload.extend(placement(template, 23_040, 1, 10)); // bar 7, its repeated placement
        payload.extend_from_slice(tail);
        let mut raw = old[0..36].to_vec();
        put_u32(&mut raw, 0x1c, payload.len() as u32);
        raw.extend(payload);
        strips_records[pos] = raw;
    }
    let strips = Bundle::new(&root, "SYNTHETIC_strips.logicx");
    strips.metadata(&donor);
    strips.project_data(&header, &strips_records);
    for (name, hz) in [
        ("kick.wav", 60.0),
        ("snare.wav", 180.0),
        ("hat.wav", 900.0),
        ("vox.wav", 440.0),
    ] {
        strips.sample(name, hz);
    }
    strips.done();

    // ---- SYNTHETIC_arrangement: a tempo curve, markers, the cycle and a region colour ----
    // Built on the strips fixture so the app can import it whole (tracks and regions). The
    // donor's marker triple is empty; this fills it, adds a tempo point run, turns Cycle on
    // with a locator range that is not the donor's default (bar 2 to bar 6) and gives the
    // bar-1 region the colour index (24 + 12) a Logic Color-window swatch writes.
    let mut arrangement = strips_records.clone();
    // The cycle locators: payload +400/+408 (and Logic's mirror at +1100/+1108) in ticks from
    // bar 1 at 38400; byte +194 is the Cycle switch.
    {
        let pos = arrangement
            .iter()
            .position(|r| tag(r) == b"gnoS")
            .expect("song record");
        let at = 36;
        put_u32(&mut arrangement[pos], at + 194, 1);
        put_u32(&mut arrangement[pos], at + 894, 1);
        for (mirror, value) in [(0, 42_240u64), (8, 57_600), (700, 42_240), (708, 57_600)] {
            arrangement[pos][at + 400 + mirror..at + 400 + mirror + 8]
                .copy_from_slice(&value.to_le_bytes());
        }
    }
    // The tempo track: 120 at bar 1, 60 at bar 2 (beat 4), 90 at bar 3 (beat 8). A Logic
    // tempo curve is a run of these points, so three prove none after the first is dropped.
    {
        let pos = arrangement
            .iter()
            .position(|r| tag(r) == b"qSvE" && &payload(r)[..2] == [0x60, 0])
            .expect("tempo sequence");
        let old = arrangement[pos].clone();
        let body = &old[36..];
        let head = body[0..16].to_vec();
        let data = body[16..32].to_vec();
        let mut pay = Vec::new();
        for (tick, bpm) in [(38_400u32, 120.0f64), (42_240, 60.0), (46_080, 90.0)] {
            let mut ev = head.clone();
            put_u32(&mut ev, 4, tick);
            ev[15] = 0;
            let mut line = data.clone();
            put_u32(&mut line, 0, (bpm * 10_000.0) as u32);
            put_u32(&mut line, 8, 0);
            pay.extend_from_slice(&ev);
            pay.extend_from_slice(&line);
        }
        pay.extend_from_slice(&body[body.len() - 16..]); // the 0xf1 end line
        let mut raw = old[0..36].to_vec();
        put_u32(&mut raw, 0x1c, pay.len() as u32);
        raw.extend(pay);
        arrangement[pos] = raw;
    }
    // The marker track: the donor's triple after the 0x11 one, empty until now. Two markers:
    // "Intro" at bar 1 (a plain text record) and "Chorus" at bar 3 (the RTF record a Logic
    // rename writes).
    {
        let pos = arrangement
            .iter()
            .position(|r| {
                tag(r) == b"qSvE" && u32_at(r, 0x08) == 0x40000 && u16_at(r, 0x06) == 0x16
            })
            .expect("marker sequence");
        let old = arrangement[pos].clone();
        let mut pay = Vec::new();
        for (tick, slot, length, flags) in [(38_400u32, 4u16, 0u32, 0u8), (46_080, 8, 1, 0x80)] {
            pay.extend_from_slice(&marker_event(tick, u32::from(slot), length, flags));
        }
        pay.extend_from_slice(&[
            0xf1, 0, 0, 0, 0xff, 0xff, 0xff, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        let mut raw = old[0..36].to_vec();
        put_u32(&mut raw, 0x1c, pay.len() as u32);
        raw.extend(pay);
        arrangement[pos] = raw;
    }
    let text_header = arrangement
        .iter()
        .find(|r| tag(r) == b"qSvE")
        .expect("a header template")[0..36]
        .to_vec();
    arrangement.push(text_record(&text_header, 4, "Intro"));
    arrangement.push(text_record(
        &text_header,
        8,
        r"{\rtf1\ansi\ansicpg1252{\fonttbl\f0\fnil HelveticaNeue;}{\colortbl;\red255\green255\blue255;}\pard\f0\fs24 Chorus}",
    ));
    // The bar-1 region's colour: the ninth byte past the padded name of its `qeSM`.
    {
        let pos = arrangement
            .iter()
            .position(|r| {
                tag(r) == b"qeSM" && u32_at(r, 0x08) == REGION_IDX && u16_at(r, 0x06) == 0x17
            })
            .expect("region sequence header");
        let len = u16_at(&arrangement[pos], 0x34) as usize;
        let mut end = 0x34 + 2 + len;
        end += end & 1;
        arrangement[pos][end + 9] = 36;
    }
    let arr = Bundle::new(&root, "SYNTHETIC_arrangement.logicx");
    arr.metadata(&donor);
    arr.project_data(&header, &arrangement);
    for (name, hz) in [
        ("kick.wav", 60.0),
        ("snare.wav", 180.0),
        ("hat.wav", 900.0),
        ("vox.wav", 440.0),
    ] {
        arr.sample(name, hz);
    }
    arr.done();

    // ---- SYNTHETIC_34: 3/4, a one-bar region at bar 3 ------------------------------------
    let mut threefour = records.clone();
    let at = threefour
        .iter()
        .position(|r| tag(r) == b"qSvE" && &payload(r)[0..4] == [0x30, 0, 0, 0])
        .expect("signature sequence");
    put_u16(&mut threefour[at], 36 + 0x0c, 3); // numerator 3: 3/4
    let [seq, notes] = region(&records, NEW_REGION_IDX, Some(2880));
    threefour.push(seq);
    threefour.push(notes);
    {
        let pos = threefour
            .iter()
            .position(|r| {
                tag(r) == b"qSvE" && u32_at(r, 0x08) == ARRANGE_IDX && u16_at(r, 0x06) == 0x17
            })
            .expect("arrange sequence");
        let old = threefour[pos].clone();
        let body = &old[36..];
        let events = &body[..body.len() - 16];
        let tail = &body[body.len() - 16..];
        let mut payload = events.to_vec();
        // Bar 3 starts 2 bars in: 2 × 3 beats × 960 ticks.
        payload.extend(placement(&events[0..80], 5760, 1, 8));
        payload.extend_from_slice(tail);
        let mut raw = old[0..36].to_vec();
        put_u32(&mut raw, 0x1c, payload.len() as u32);
        raw.extend(payload);
        threefour[pos] = raw;
    }
    let tf = Bundle::new(&root, "SYNTHETIC_34.logicx");
    tf.metadata(&donor);
    tf.project_data(&header, &threefour);
    tf.done();

    // ---- SYNTHETIC_logic11: the real Logic 11 shape — channel-number link, no ivnE UUID ----
    let mut logic11 = records.clone();
    // Real Logic 11 stores no channel-strip UUID in the environment objects: the strip is
    // found by the 1-based channel number the `ivnE` carries right after its name (the donor's
    // `Inst 1` already has 38 = strip 37 + 1). Drop the fixture's UUIDs so the reader links by
    // the channel number.
    for r in logic11
        .iter_mut()
        .filter(|r| tag(r) == b"ivnE" && u16_at(r, 0x06) == 0x14)
    {
        let len = u16_at(r, 0xc2) as usize;
        let at = 0xc4 + len + (len & 1) + 0x11f;
        if at + 16 <= r.len() {
            r[at..at + 16].fill(0);
        }
    }
    // A Quick Sampler on the first strip, named the way Logic 11 names its insert (`Q-Sampler`,
    // identified by its own `MELC` 4CC rather than `GAME`).
    logic11.push(insert(
        &insert_header,
        37,
        0,
        "default.pst",
        "Q-Sampler",
        Identity::QuickSampler,
        &["100 clip kick.wav"],
    ));
    let l11 = Bundle::new(&root, "SYNTHETIC_logic11.logicx");
    l11.metadata(&donor);
    l11.project_data(&header, &logic11);
    l11.sample("100 clip kick.wav", 60.0);
    l11.done();

    // ---- SYNTHETIC_uuidstrip: the shape the converted project has — a strip record Logic
    // grew for its insert rack, with the environment object still linking by the strip's UUID.
    // A real Logic 11 save grows the `OCuA` record for a strip carrying inserts (205 bytes
    // bare, 253/257 measured) and keeps the channel UUID as the record's last 16 bytes; a
    // reader that reads it at a fixed 0xbd (right only on the bare record) links no strip, and
    // every instrument slot on one of these strips then reads as empty. The Q-Sampler is the
    // Logic 11 shape (`Q-Sampler`, its `MELC` 4CC), and the project has no effect inserts, so
    // the report says so in words instead of `plug-ins 0 matched, 0 unmatched`.
    let mut uuidstrip: Vec<Vec<u8>> = records
        .iter()
        .filter(|r| tag(r) != b"UCuA")
        .cloned()
        .collect();
    let at = strip_index(&uuidstrip, 37);
    grow_strip(&mut uuidstrip[at], 48);
    uuidstrip.push(insert(
        &insert_header,
        37,
        2,
        "#default.pst",
        "Q-Sampler",
        Identity::QuickSampler,
        &["hat.wav"],
    ));
    let us = Bundle::new(&root, "SYNTHETIC_uuidstrip.logicx");
    us.metadata(&donor);
    us.project_data(&header, &uuidstrip);
    us.sample("hat.wav", 60.0);
    us.done();

    // ---- SYNTHETIC_routing: outputs, sends, an Aux fed by two tracks, a side-chain feed ----
    // The donor's own plug-ins are dropped so the routing stands alone. Track 0 (Inst 1) has
    // two sends at different levels (Bus 1 at 0 dB, Bus 3 at -6 dB); track 1 (Keys) outputs to
    // Bus 1, so Aux 1 (fed by Bus 1) is fed by both tracks. Aux 1 outputs to Bus 3, where Aux 2
    // listens: a nested bus. Aux 2 has no arrange row, so the importer has to create it from its
    // strip. Track 2 (GTR) sends to Bus 7 at 0 dB with no Aux listening: a side-chain-only feed,
    // which Pro Wave cannot connect to a plug-in side-chain input. The strip bytes are the
    // Logic 11 shape measured in the `fl2logic-ref` captures (see
    // `docs/logic-import/ROUTING-FORMAT.md`); the file itself is written here, no Logic project
    // bytes are committed.
    let mut routing: Vec<Vec<u8>> = records
        .iter()
        .filter(|r| tag(r) != b"UCuA")
        .cloned()
        .collect();
    let aux1_uuid = [0x52u8; 16];
    let aux2_uuid = [0x44u8; 16];
    // The reused `Inst 2` strip gets its own UUID (see SYNTHETIC_strips): the donor's is the
    // Click object's, so leaving it would let the Click object claim the Keys channel.
    let keys_uuid = [0x4bu8; 16];
    routing.push(environment(&env_template, 0x5c, "Keys", &keys_uuid));
    routing.push(environment(&env_template, 0x60, "GTR", &audio1_uuid));
    routing.push(environment(&env_template, 0x64, "Reverb", &aux1_uuid));
    routing.push(environment(&env_template, 0x68, "Delay", &aux2_uuid));
    routing.push(arrange_row(&track_row, 1, 0x5c));
    routing.push(arrange_row(&track_row, 2, 0x60));
    routing.push(arrange_row(&track_row, 3, 0x64));
    let mut routing_master = master_row.clone();
    put_u16(&mut routing_master, 0x12, 4);
    routing.push(routing_master);
    // Track 0: Stereo Out, two sends (slots 0 and 1) with 0 dB and -6 dB.
    let inst1 = strip_index(&routing, 37);
    route_strip(&mut routing[inst1], 0, None, true);
    // Track 1: plays into Bus 1, so the Bus-1 Aux hears it as well as track 0's send.
    let keys = strip_index(&routing, 38);
    set_strip_uuid(&mut routing[keys], &keys_uuid);
    route_strip(&mut routing[keys], 0x10 + 1, None, true);
    // Track 2: Stereo Out, one side-chain feed to Bus 7 (0 dB, no Aux on Bus 7).
    let gtr = strip_index(&routing, 0);
    route_strip(&mut routing[gtr], 0, None, true);
    // Aux 1: listens to Bus 1 and outputs to Bus 3. Aux 2: listens to Bus 3, Stereo Out.
    let aux1 = strip_index(&routing, 35);
    routing[aux1][..4].copy_from_slice(b"OCuA");
    route_strip(&mut routing[aux1], 0x10 + 3, Some(1), true);
    routing[aux1][0xbd..0xbd + 16].copy_from_slice(&aux1_uuid);
    let aux2 = strip_index(&routing, 36);
    route_strip(&mut routing[aux2], 0, Some(3), true);
    routing[aux2][0xbd..0xbd + 16].copy_from_slice(&aux2_uuid);
    routing.push(send_record(37, 0, 1, 0x5a)); // track 0 -> Bus 1, 0 dB
    routing.push(send_record(37, 1, 3, 0x3f)); // track 0 -> Bus 3, -6 dB
    routing.push(send_record(0, 1, 7, 0x5a)); // track 2 -> Bus 7, side-chain feed
    // One native effect on the Aux so the importer puts an insert on a strip that is not an
    // arrange track, and one on GTR.
    routing.push(native_insert(&insert_header, 35, 0, "Channel EQ"));
    routing.push(native_insert(&insert_header, 0, 0, "Channel EQ"));
    let rt = Bundle::new(&root, "SYNTHETIC_routing.logicx");
    rt.metadata(&donor);
    rt.project_data(&header, &routing);
    rt.done();

    // ---- SYNTHETIC_automation: the donor's one track with fader, pan and plug-in lanes ----
    // The donor's track drives Environment channel 0x58 and strip 37. A Channel EQ goes on
    // that strip at Logic's raw slot field 2 (a real save numbers the first insert 2; the
    // plug-in lane's event type 0x51 is the 1-based slot 1). Points: the fader 0 dB → -3 dB →
    // 0 dB over bars 1–3, pan centre → hard left, Channel EQ parameter 32 (Logic's "Master
    // Gain") 50 % → 75 %, and Pro-Q 4 parameter 315 (its "Output Level") 50 % → 75 %.
    let mut automation = records.clone();
    automation.push(insert(
        &insert_header,
        37,
        2,
        "",
        "Channel EQ",
        Identity::Native,
        &[],
    ));
    // A hosted Audio Unit in the next insert, so a plug-in lane has an insert the importer can
    // hold the lane against until the AU is loaded (the reader and the importer's deferred
    // binding are tested on it).
    automation.push(insert(
        &insert_header,
        37,
        3,
        "",
        "Pro-Q 4",
        Identity::AudioUnit {
            kind: "aufx",
            subtype: "FQ4p",
            manufacturer: "FabF",
        },
        &[],
    ));
    let events = [
        strip_automation(0, 0x5a, 7),
        strip_automation(960, 0x4b, 7),
        strip_automation(1920, 0x5a, 7),
        strip_automation(0, 64, 10),
        strip_automation(1920, 0, 10),
        insert_automation(0, 1, 0.5, 32),
        insert_automation(960, 1, 0.75, 32),
        insert_automation(0, 2, 0.5, 315),
        insert_automation(960, 2, 0.75, 315),
    ];
    set_automation(&mut automation, 0x58, &events);
    let auto_fixture = Bundle::new(&root, "SYNTHETIC_automation.logicx");
    auto_fixture.metadata(&donor);
    auto_fixture.project_data(&header, &automation);
    auto_fixture.done();
}
