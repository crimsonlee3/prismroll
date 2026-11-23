//! Black-box measurement of an installed Audio Unit effect, through Pro Wave's own host.
//!
//! The sound goes through [`prowave_plugin_host::load`] and its [`Processor`] (48 kHz, blocks of
//! 1024 frames, as the engine plays a plug-in slot). A second, un-rendered instance of the same
//! unit is opened with AudioToolbox directly only to read what the public AU API publishes and
//! the host crate does not pass on yet: each parameter's raw range, unit and flags, the
//! unit's own value text (`kAudioUnitProperty_ParameterStringFromValue`), the names of indexed
//! values (`kAudioUnitProperty_ParameterValueStrings`) and text-to-value
//! (`kAudioUnitProperty_ParameterValueFromString`). Nothing is read from inside the bundle.
//!
//! ```text
//! measure_au list [filter]
//! measure_au params   <name> <out.csv>
//! measure_au response <name> <out.csv> [--set NAME=VALUE]...      impulse -> dB vs Hz, 1/24 oct
//! measure_au static   <name> <out.csv> [--freq HZ] [--hold S] [--from DB --to DB --step DB] [--set ...]
//! measure_au timing   <name> <out.csv> [--lo -40] [--hi -10] [--freq HZ] [--set ...]
//! measure_au delay    <name> <out.csv> [--seconds 8] [--set ...]
//! measure_au ir       <name> <out.csv> [--samples 4096] [--amp 1] [--set ...]
//! measure_au multitone <name> <out.csv> [--tone-level -35] [--set ...]     1/3 oct, 20 Hz-20 k
//! ```
//! `VALUE` is the unit's own text (`1000 Hz`, `Bell`, `-6 dB`), `n:0.25` (position along the
//! raw range) or `r:123` (raw AU value). Levels are dBFS of a sine's peak (0 dBFS = a full
//! scale sine). Every command prints what it set, as the unit wrote it back.
//!
//! `ir` writes the raw impulse response (latency not removed) so the onset and the look-ahead
//! shape of a limiter can be read; its header carries the host-reported latency and the first
//! sample above -120 dBFS. `multitone` plays one tone per 1/3 octave and reports the level of
//! each at the output after the last 65536 samples, so a band-limited dynamics processor (a
//! multiband compressor, a dynamic EQ band, a de-esser) shows which parts of the spectrum it
//! moved. `static` accepts a negative `--step` for a descending level sweep (gate hysteresis).
//! `static` and `timing` also report sample peaks, which is how the limiter's ceiling and its
//! attack overshoot are read.

use prowave_plugin_host::{load, scan_audio_units, Format, Instance, PluginInfo, Processor};
use std::ffi::c_void;
use std::fmt::Write as _;

const RATE: f64 = 48_000.0;
const PLUGIN_BLOCK: usize = 1024;

// ---------------------------------------------------------------- AudioToolbox, read side only

type OsStatus = i32;
type CfRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Description {
    kind: u32,
    sub_kind: u32,
    manufacturer: u32,
    flags: u32,
    flags_mask: u32,
}

#[repr(C)]
struct RawParam {
    name: [u8; 52],
    unit_name: CfRef,
    clump: u32,
    cf_name: CfRef,
    unit: u32,
    min: f32,
    max: f32,
    default: f32,
    flags: u32,
}

#[repr(C)]
struct StringFromValue {
    param: u32,
    value: *const f32,
    out: CfRef,
}

#[repr(C)]
struct ValueFromString {
    param: u32,
    string: CfRef,
    value: f32,
}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioComponentFindNext(after: *mut c_void, desc: *const Description) -> *mut c_void;
    fn AudioComponentInstanceNew(component: *mut c_void, out: *mut *mut c_void) -> OsStatus;
    fn AudioComponentInstanceDispose(unit: *mut c_void) -> OsStatus;
    fn AudioUnitGetPropertyInfo(
        unit: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        size: *mut u32,
        writable: *mut u8,
    ) -> OsStatus;
    fn AudioUnitGetProperty(
        unit: *mut c_void,
        id: u32,
        scope: u32,
        element: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CfRef);
    fn CFStringGetCString(string: CfRef, buffer: *mut u8, size: isize, encoding: u32) -> u8;
    fn CFStringCreateWithCString(alloc: CfRef, text: *const u8, encoding: u32) -> CfRef;
    fn CFArrayGetCount(array: CfRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CfRef, index: isize) -> CfRef;
}

const CF_UTF8: u32 = 0x0800_0100;
const PROP_PARAMETER_LIST: u32 = 3;
const PROP_PARAMETER_INFO: u32 = 4;
const PROP_VALUE_STRINGS: u32 = 16;
const PROP_STRING_FROM_VALUE: u32 = 33;
const PROP_VALUE_FROM_STRING: u32 = 38;
const FLAG_CF_NAME_RELEASE: u32 = 1 << 4;
const FLAG_VALUES_HAVE_STRINGS: u32 = 1 << 21;
const FLAG_DISPLAY_LOG: u32 = 1 << 22;
const FLAG_HAS_CF_NAME: u32 = 1 << 27;
const FLAG_WRITABLE: u32 = 1 << 31;

fn cf_text(s: CfRef) -> String {
    if s.is_null() {
        return String::new();
    }
    let mut buf = [0u8; 512];
    // SAFETY: `s` is a CFString the caller holds; the buffer is writable for its length.
    if unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, CF_UTF8) } == 0 {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

fn unit_name(unit: u32) -> &'static str {
    match unit {
        0 => "generic",
        1 => "indexed",
        2 => "boolean",
        3 => "percent",
        4 => "seconds",
        5 => "samples",
        6 => "phase",
        7 => "rate",
        8 => "Hz",
        9 => "cents",
        10 => "semitones",
        11 => "midi-note",
        12 => "midi-cc",
        13 => "dB",
        14 => "linear-gain",
        15 => "degrees",
        16 => "eq-power-xfade",
        17 => "fader",
        18 => "pan",
        19 => "meters",
        20 => "abs-cents",
        21 => "octaves",
        22 => "BPM",
        23 => "beats",
        24 => "ms",
        25 => "ratio",
        26 => "custom",
        _ => "?",
    }
}

/// One parameter as the AU publishes it.
#[derive(Clone, Debug)]
struct Meta {
    id: u32,
    name: String,
    unit: u32,
    unit_label: String,
    min: f32,
    max: f32,
    default: f32,
    flags: u32,
    strings: Vec<String>,
    /// The index the host crate gives it (writable, finite range), if it lists it.
    host_index: Option<usize>,
}

/// An un-rendered instance used only to ask the unit questions about its parameters.
struct Probe {
    unit: *mut c_void,
    params: Vec<Meta>,
}

fn parse_id(id: &str) -> Option<Description> {
    let mut codes = id.split(':').map(|c| u32::from_str_radix(c, 16).ok());
    Some(Description {
        kind: codes.next()??,
        sub_kind: codes.next()??,
        manufacturer: codes.next()??,
        flags: 0,
        flags_mask: 0,
    })
}

impl Probe {
    fn open(info: &PluginInfo) -> Result<Probe, String> {
        let desc = parse_id(&info.id).ok_or("bad id")?;
        // SAFETY: plain AudioToolbox calls with valid pointers; every CF object copied out is
        // released.
        unsafe {
            let component = AudioComponentFindNext(std::ptr::null_mut(), &desc);
            if component.is_null() {
                return Err("component not found".into());
            }
            let mut unit = std::ptr::null_mut();
            let status = AudioComponentInstanceNew(component, &mut unit);
            if status != 0 || unit.is_null() {
                return Err(format!("AudioComponentInstanceNew -> OSStatus {status}"));
            }
            let mut size = 0u32;
            let mut ids = Vec::new();
            if AudioUnitGetPropertyInfo(unit, PROP_PARAMETER_LIST, 0, 0, &mut size, std::ptr::null_mut()) == 0 && size >= 4 {
                ids = vec![0u32; size as usize / 4];
                let mut bytes = size;
                if AudioUnitGetProperty(unit, PROP_PARAMETER_LIST, 0, 0, ids.as_mut_ptr().cast(), &mut bytes) != 0 {
                    ids.clear();
                }
                ids.truncate(bytes as usize / 4);
            }
            let mut params = Vec::new();
            let mut host = 0usize;
            for id in ids {
                let mut raw: RawParam = std::mem::zeroed();
                let mut rs = std::mem::size_of::<RawParam>() as u32;
                if AudioUnitGetProperty(unit, PROP_PARAMETER_INFO, 0, id, std::ptr::from_mut(&mut raw).cast(), &mut rs) != 0 {
                    continue;
                }
                let name = if raw.flags & FLAG_HAS_CF_NAME != 0 && !raw.cf_name.is_null() {
                    let t = cf_text(raw.cf_name);
                    if raw.flags & FLAG_CF_NAME_RELEASE != 0 {
                        CFRelease(raw.cf_name);
                    }
                    t
                } else {
                    let end = raw.name.iter().position(|b| *b == 0).unwrap_or(52);
                    String::from_utf8_lossy(&raw.name[..end]).trim().to_string()
                };
                let unit_label = if raw.unit == 26 { cf_text(raw.unit_name) } else { String::new() };
                let mut strings = Vec::new();
                if raw.unit == 1 || raw.flags & FLAG_VALUES_HAVE_STRINGS != 0 {
                    let mut arr: CfRef = std::ptr::null();
                    let mut sz = std::mem::size_of::<CfRef>() as u32;
                    if AudioUnitGetProperty(unit, PROP_VALUE_STRINGS, 0, id, std::ptr::from_mut(&mut arr).cast(), &mut sz) == 0 && !arr.is_null() {
                        for i in 0..CFArrayGetCount(arr) {
                            strings.push(cf_text(CFArrayGetValueAtIndex(arr, i)));
                        }
                        CFRelease(arr);
                    }
                }
                // The host crate's filter (au.rs): writable, finite, max > min.
                let usable = raw.flags & FLAG_WRITABLE != 0 && raw.min.is_finite() && raw.max.is_finite() && raw.max > raw.min;
                let host_index = usable.then(|| {
                    host += 1;
                    host - 1
                });
                params.push(Meta {
                    id,
                    name,
                    unit: raw.unit,
                    unit_label,
                    min: raw.min,
                    max: raw.max,
                    default: raw.default,
                    flags: raw.flags,
                    strings,
                    host_index,
                });
            }
            Ok(Probe { unit, params })
        }
    }

    /// The unit's own text for raw value `v` of `m`.
    fn text(&self, m: &Meta, v: f32) -> String {
        let mut q = StringFromValue {
            param: m.id,
            value: &v,
            out: std::ptr::null(),
        };
        let mut sz = std::mem::size_of::<StringFromValue>() as u32;
        // SAFETY: `q` is writable for its size; the string returned is ours to release.
        let ok = unsafe {
            AudioUnitGetProperty(self.unit, PROP_STRING_FROM_VALUE, 0, 0, std::ptr::from_mut(&mut q).cast(), &mut sz)
        } == 0;
        if ok && !q.out.is_null() {
            let t = cf_text(q.out);
            // SAFETY: as above.
            unsafe { CFRelease(q.out) };
            return t;
        }
        if !m.strings.is_empty() {
            let i = (v - m.min).round() as isize;
            if i >= 0 && (i as usize) < m.strings.len() {
                return m.strings[i as usize].clone();
            }
        }
        String::new()
    }

    /// The raw value the unit parses `text` as, if it implements text-to-value.
    fn value(&self, m: &Meta, text: &str) -> Option<f32> {
        let c = std::ffi::CString::new(text).ok()?;
        // SAFETY: `c` is NUL-terminated; the string is released below.
        let s = unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr().cast(), CF_UTF8) };
        if s.is_null() {
            return None;
        }
        let mut q = ValueFromString {
            param: m.id,
            string: s,
            value: f32::NAN,
        };
        let mut sz = std::mem::size_of::<ValueFromString>() as u32;
        // SAFETY: `q` is writable for its size.
        let ok = unsafe {
            let r = AudioUnitGetProperty(self.unit, PROP_VALUE_FROM_STRING, 0, 0, std::ptr::from_mut(&mut q).cast(), &mut sz);
            CFRelease(s);
            r == 0
        };
        (ok && q.value.is_finite()).then_some(q.value)
    }

    fn find(&self, name: &str) -> Result<&Meta, String> {
        let lower = name.to_lowercase();
        if let Some(m) = self.params.iter().find(|m| m.name.to_lowercase() == lower) {
            return Ok(m);
        }
        let hits: Vec<&Meta> = self.params.iter().filter(|m| m.name.to_lowercase().contains(&lower)).collect();
        match hits.len() {
            1 => Ok(hits[0]),
            0 => Err(format!("no parameter named like '{name}'")),
            _ => Err(format!(
                "'{name}' is ambiguous: {}",
                hits.iter().take(8).map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")
            )),
        }
    }

    /// The raw value for a `--set` value: `n:x`, `r:x`, an indexed name, the unit's own
    /// text-to-value, or a bisection on the number in the unit's text. A text-to-value answer is
    /// only trusted when the unit then writes it back as a number close to the one asked for
    /// (some units return their current value when they cannot parse a string, and then the
    /// setting would silently not happen).
    fn resolve(&self, m: &Meta, value: &str) -> Result<f32, String> {
        if let Some(n) = value.strip_prefix("n:") {
            let n: f32 = n.parse().map_err(|_| format!("bad position {n}"))?;
            return Ok(m.min + (m.max - m.min) * n);
        }
        if let Some(r) = value.strip_prefix("r:") {
            return r.parse().map_err(|_| format!("bad raw value {r}"));
        }
        let want = value.trim().to_lowercase();
        // Small integer ranges (switches, menus): match the text of each step. This is read
        // back from the unit, so it is authoritative; the `ParameterValueStrings` array of some
        // units (FabFilter's "Dynamics Auto" is one) is not in raw-value order.
        if m.max - m.min <= 64.0 && (m.max - m.min).fract() == 0.0 && m.unit != 13 && m.unit != 8 {
            let mut v = m.min;
            while v <= m.max {
                if self.text(m, v).to_lowercase() == want {
                    return Ok(v);
                }
                v += 1.0;
            }
        }
        if !m.strings.is_empty() {
            if let Some(i) = m.strings.iter().position(|s| s.to_lowercase() == want) {
                return Ok(m.min + i as f32);
            }
        }
        let target = number(value);
        let text = |v: f32| self.text(m, v).to_lowercase();
        // 1) The unit's own text-to-value, only when it lands on the asked value.
        if let Some(v) = self.value(m, value) {
            let agrees = match target {
                Some(t) => number(&text(v)).is_some_and(|g| (g - t).abs() <= (t.abs() * 0.002).max(0.01)),
                None => text(v) == want,
            };
            if agrees {
                return Ok(v);
            }
        }
        // 2) Bisection on the number in the unit's text. An end whose text is not numeric
        // ("Auto", "Brickwall") is stepped inside by a fraction of the range first.
        let target = target.ok_or_else(|| format!("cannot read a number in '{value}'"))?;
        let at = |v: f32| number(&self.text(m, v));
        let span = m.max - m.min;
        let inside = |from_max: bool| -> Option<f32> {
            let steps = [1e-2f32, 1e-3, 1e-4, 1e-5];
            for k in steps {
                let c = if from_max { m.max - span * k } else { m.min + span * k };
                if at(c).is_some() {
                    return Some(c);
                }
            }
            None
        };
        if at(m.min).is_none() || at(m.max).is_none() {
            let lo = if at(m.min).is_some() { Some(m.min) } else { inside(false) };
            let hi = if at(m.max).is_some() { Some(m.max) } else { inside(true) };
            match (lo, hi) {
                (Some(lo), Some(hi)) => {
                    let (Some(lo_t), Some(hi_t)) = (at(lo), at(hi)) else {
                        return Err(format!("'{}' text is not numeric", m.name));
                    };
                    let rising = hi_t > lo_t;
                    let (mut a, mut b) = (lo, hi);
                    for _ in 0..80 {
                        let mid = 0.5 * (a + b);
                        let t = at(mid).unwrap_or(target);
                        if (t < target) == rising {
                            a = mid;
                        } else {
                            b = mid;
                        }
                    }
                    let found = 0.5 * (a + b);
                    return match at(found) {
                        Some(g) if (g - target).abs() <= (target.abs() * 0.002).max(0.01) => Ok(found),
                        Some(g) => Err(format!("'{}' cannot be set to {value} (the unit gives {g})", m.name)),
                        None => Ok(found),
                    };
                }
                _ => return Err(format!("'{}' text is not numeric at its ends", m.name)),
            }
        }
        let (Some(lo_t), Some(hi_t)) = (at(m.min), at(m.max)) else {
            return Err(format!("'{}' text is not numeric at its ends", m.name));
        };
        let rising = hi_t > lo_t;
        let (mut lo, mut hi) = (m.min, m.max);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            let t = at(mid).unwrap_or(target);
            if (t < target) == rising {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let found = 0.5 * (lo + hi);
        match at(found) {
            Some(g) if (g - target).abs() <= (target.abs() * 0.002).max(0.01) => Ok(found),
            Some(g) => Err(format!("'{}' cannot be set to {value} (the unit gives {g})", m.name)),
            None => Ok(found),
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        // SAFETY: our own instance, never rendered.
        unsafe { AudioComponentInstanceDispose(self.unit) };
    }
}

/// The first number in a text ("1.00 kHz" -> 1000, "-6.0 dB" -> -6, "1:4.0" -> 4 for ratios
/// written n:1 the first number is kept).
fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    let mut start = None;
    let b = t.as_bytes();
    for (i, c) in b.iter().enumerate() {
        if c.is_ascii_digit() || ((*c == b'-' || *c == b'+' || *c == b'.') && b.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == b'.')) {
            start = Some(i);
            break;
        }
    }
    let s = start?;
    let mut e = s + 1;
    while e < b.len() && (b[e].is_ascii_digit() || b[e] == b'.') {
        e += 1;
    }
    let mut v: f64 = t[s..e].parse().ok()?;
    let rest = t[e..].trim_start().to_lowercase();
    if rest.starts_with('k') {
        v *= 1000.0;
    }
    Some(v)
}

// ---------------------------------------------------------------- the unit, through our host

struct Dut {
    info: PluginInfo,
    instance: Instance,
    processor: Processor,
    probe: Probe,
}

fn find(name: &str) -> Result<PluginInfo, String> {
    let lower = name.to_lowercase();
    let all: Vec<PluginInfo> = scan_audio_units().into_iter().filter(|p| p.format == Format::AudioUnit).collect();
    if let Some(p) = all.iter().find(|p| p.name.to_lowercase() == lower) {
        return Ok(p.clone());
    }
    let hits: Vec<&PluginInfo> = all.iter().filter(|p| p.name.to_lowercase().contains(&lower)).collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => Err(format!("no Audio Unit named like '{name}'")),
        _ => Err(format!("'{name}' matches: {}", hits.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

fn open(name: &str) -> Result<Dut, String> {
    let info = find(name)?;
    eprintln!("# {} / {} ({})", info.vendor, info.name, info.id);
    let instance = load(&info, RATE, PLUGIN_BLOCK).map_err(|e| format!("prowave_plugin_host::load failed: {e}"))?;
    let processor = instance.processor();
    let probe = Probe::open(&info).map_err(|e| format!("probe instance failed: {e}"))?;
    let host_listed = probe.params.iter().filter(|m| m.host_index.is_some()).count();
    if host_listed != instance.params().len() {
        return Err(format!(
            "parameter lists disagree: probe {host_listed} usable vs host {}",
            instance.params().len()
        ));
    }
    eprintln!(
        "# loaded: {} AU parameters ({} writable through the host), latency {} samples",
        probe.params.len(),
        instance.params().len(),
        instance.latency_samples()
    );
    Ok(Dut {
        info,
        instance,
        processor,
        probe,
    })
}

impl Dut {
    fn set(&mut self, name: &str, value: &str) -> Result<String, String> {
        let m = self.probe.find(name)?.clone();
        let index = m.host_index.ok_or_else(|| format!("'{}' is not writable through the host", m.name))?;
        let raw = self.probe.resolve(&m, value)?.clamp(m.min, m.max);
        let norm = (raw - m.min) / (m.max - m.min);
        self.instance.set_param(index, norm);
        // One silent block so the change reaches the unit, then read what it now reports: some
        // units ignore a write (e.g. a parameter that is automatic in the current mode).
        let (mut zl, mut zr) = ([0.0f32; PLUGIN_BLOCK], [0.0f32; PLUGIN_BLOCK]);
        self.processor.process(&mut zl, &mut zr);
        let read = self.instance.param(index);
        let read_raw = m.min + (m.max - m.min) * read;
        let echo = format!(
            "{} = {} (raw {raw}; read back raw {read_raw:.6})",
            m.name,
            self.probe.text(&m, raw)
        );
        eprintln!("# set {echo}");
        Ok(echo)
    }

    /// Plays `l`/`r` through the unit in PLUGIN_BLOCK blocks; returns the output.
    fn run(&mut self, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let n = l.len();
        let (mut ol, mut or) = (vec![0.0; n], vec![0.0; n]);
        let (mut bl, mut br) = ([0.0f32; PLUGIN_BLOCK], [0.0f32; PLUGIN_BLOCK]);
        let mut at = 0;
        while at < n {
            let k = PLUGIN_BLOCK.min(n - at);
            bl[..k].copy_from_slice(&l[at..at + k]);
            br[..k].copy_from_slice(&r[at..at + k]);
            self.processor.process(&mut bl[..k], &mut br[..k]);
            ol[at..at + k].copy_from_slice(&bl[..k]);
            or[at..at + k].copy_from_slice(&br[..k]);
            at += k;
            if at % (PLUGIN_BLOCK * 16) == 0 {
                self.instance.idle();
            }
        }
        (ol, or)
    }

    /// Lets parameter glides finish and clears tails: silence, then a reset, then silence.
    fn settle(&mut self) {
        let z = vec![0.0f32; 48_000];
        self.run(&z, &z);
        self.processor.reset();
        self.run(&z[..12_000], &z[..12_000]);
    }

    fn latency(&self) -> usize {
        self.instance.latency_samples()
    }
}

// ---------------------------------------------------------------- measurements

fn csv_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn header(dut: &Dut, sets: &[String], what: &str) -> String {
    let mut h = format!("# {} / {} ({}), {what}, 48000 Hz, block {PLUGIN_BLOCK}, latency {} samples\n", dut.info.vendor, dut.info.name, dut.info.id, dut.latency());
    for s in sets {
        let _ = writeln!(h, "# set {s}");
    }
    h
}

/// The unit's own text for every integer raw value of a switch or menu ("0:Dynamics Manual|...").
fn steps(p: &Probe, m: &Meta) -> String {
    let span = m.max - m.min;
    if !(span <= 40.0 && span.fract() == 0.0 && m.unit != 8 && m.unit != 13) {
        return String::new();
    }
    let mut out = Vec::new();
    let mut v = m.min;
    while v <= m.max {
        out.push(format!("{}:{}", v as i64, p.text(m, v)));
        v += 1.0;
    }
    out.join("|")
}

fn params_csv(dut: &Dut) -> String {
    let p = &dut.probe;
    let mut out = String::from("index,au_id,host_index,name,unit,min,max,default,default_text,flags_hex,log_display,writable,text_0,text_0.25,text_0.5,text_0.75,text_1,value_strings,steps\n");
    for (i, m) in p.params.iter().enumerate() {
        let at = |n: f32| p.text(m, m.min + (m.max - m.min) * n);
        let unit = if m.unit_label.is_empty() { unit_name(m.unit).to_string() } else { format!("custom:{}", m.unit_label) };
        let _ = writeln!(
            out,
            "{i},{},{},{},{},{},{},{},{},{:08x},{},{},{},{},{},{},{},{},{}",
            m.id,
            m.host_index.map(|h| h.to_string()).unwrap_or_default(),
            csv_quote(&m.name),
            csv_quote(&unit),
            m.min,
            m.max,
            m.default,
            csv_quote(&p.text(m, m.default)),
            m.flags,
            m.flags & FLAG_DISPLAY_LOG != 0,
            m.flags & FLAG_WRITABLE != 0,
            csv_quote(&at(0.0)),
            csv_quote(&at(0.25)),
            csv_quote(&at(0.5)),
            csv_quote(&at(0.75)),
            csv_quote(&at(1.0)),
            csv_quote(&m.strings.join("|")),
            csv_quote(&steps(p, m)),
        );
    }
    out
}

/// 1/24-octave points from 20 Hz to 20 kHz.
fn frequencies() -> Vec<f64> {
    let mut f = Vec::new();
    let mut i = 0;
    loop {
        let v = 20.0 * 2f64.powf(i as f64 / 24.0);
        if v > 20_000.0 * 1.0001 {
            break;
        }
        f.push(v);
        i += 1;
    }
    f
}

/// |H(f)| and phase of `h` (delay `lat` removed from the phase).
fn dft(h: &[f32], f: f64, lat: usize) -> (f64, f64) {
    let w = 2.0 * std::f64::consts::PI * f / RATE;
    let (c, s) = (w.cos(), -w.sin());
    let (mut re, mut im) = (0.0f64, 0.0f64);
    let (mut pr, mut pi) = (1.0f64, 0.0f64);
    for (n, x) in h.iter().enumerate() {
        let x = f64::from(*x);
        re += x * pr;
        im += x * pi;
        let nr = pr * c - pi * s;
        pi = pr * s + pi * c;
        pr = nr;
        if n % 4096 == 4095 {
            let norm = (pr * pr + pi * pi).sqrt();
            pr /= norm;
            pi /= norm;
        }
    }
    let mag = (re * re + im * im).sqrt();
    let phase = im.atan2(re) + w * lat as f64;
    let phase = (phase + std::f64::consts::PI).rem_euclid(2.0 * std::f64::consts::PI) - std::f64::consts::PI;
    (mag, phase.to_degrees())
}

fn response(dut: &mut Dut, sets: &[String], amp: f32) -> String {
    dut.settle();
    let n = 1 << 17;
    let mut x = vec![0.0f32; n];
    x[0] = amp;
    let (l, r) = dut.run(&x, &x);
    let lat = dut.latency();
    let mut out = header(dut, sets, &format!("impulse response, amplitude {amp}, {n} samples"));
    out.push_str("hz,db_l,db_r,phase_l_deg,phase_r_deg\n");
    for f in frequencies() {
        let (ml, pl) = dft(&l, f, lat);
        let (mr, pr) = dft(&r, f, lat);
        let db = |m: f64| 20.0 * (m / f64::from(amp)).max(1e-12).log10();
        let _ = writeln!(out, "{f:.3},{:.4},{:.4},{pl:.2},{pr:.2}", db(ml), db(mr));
    }
    out
}

fn sine(level_db: f64, freq: f64, n: usize, phase0: usize) -> Vec<f32> {
    let a = 10f64.powf(level_db / 20.0);
    (0..n).map(|i| (a * (2.0 * std::f64::consts::PI * freq * (i + phase0) as f64 / RATE).sin()) as f32).collect()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

struct Opts {
    freq: f64,
    hold: f64,
    from: f64,
    to: f64,
    step: f64,
    lo: f64,
    hi: f64,
    seconds: f64,
    amp: f32,
    /// Samples of `timing`'s envelope (12 = every quarter millisecond).
    hop: usize,
    /// Peak level of each tone in `multitone`, dBFS.
    tone_level: f64,
    /// Samples of raw impulse response `ir` writes.
    samples: usize,
    sets: Vec<(String, String)>,
}

fn static_curve(dut: &mut Dut, sets: &[String], o: &Opts) -> String {
    dut.settle();
    let hold = (o.hold * RATE) as usize;
    let win = (0.1 * RATE) as usize;
    let mut out = header(
        dut,
        sets,
        &format!(
            "static curve, {} Hz sine held {} s per level, {} sweep, measured over the last 100 ms",
            o.freq,
            o.hold,
            if o.step < 0.0 { "descending" } else { "ascending" }
        ),
    );
    out.push_str("in_dbfs,out_dbfs_l,out_dbfs_r,gain_db_l,gain_db_r,in_peak_dbfs,out_peak_dbfs_l,out_peak_dbfs_r\n");
    let mut level = o.from;
    let mut phase = 0;
    let step = if o.step == 0.0 { 1.0 } else { o.step };
    loop {
        if (step > 0.0 && level > o.to + 1e-9) || (step < 0.0 && level < o.to - 1e-9) {
            break;
        }
        let x = sine(level, o.freq, hold, phase);
        phase += hold;
        let (l, r) = dut.run(&x, &x);
        let rin = rms(&x[hold - win..]);
        let to_db = |v: f64| 20.0 * v.max(1e-12).log10();
        let peak = |v: &[f32]| v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let (gl, gr) = (rms(&l[hold - win..]) / rin, rms(&r[hold - win..]) / rin);
        let _ = writeln!(
            out,
            "{level:.2},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
            level + to_db(gl),
            level + to_db(gr),
            to_db(gl),
            to_db(gr),
            20.0 * f64::from(peak(&x[hold - win..])).max(1e-12).log10(),
            20.0 * f64::from(peak(&l[hold - win..])).max(1e-12).log10(),
            20.0 * f64::from(peak(&r[hold - win..])).max(1e-12).log10(),
        );
        level += step;
    }
    out
}

fn timing(dut: &mut Dut, sets: &[String], o: &Opts) -> String {
    dut.settle();
    let pre = (2.0 * RATE) as usize;
    let on = (o.hold.max(2.0) * RATE) as usize;
    let post = ((o.hold.max(2.0) + 1.0) * RATE) as usize;
    let mut x = sine(o.lo, o.freq, pre, 0);
    x.extend(sine(o.hi, o.freq, on, pre));
    x.extend(sine(o.lo, o.freq, post, pre + on));
    let (l, r) = dut.run(&x, &x);
    let lat = dut.latency();
    // Envelope over one period of the test tone (48 samples at 1 kHz), every 0.25 ms.
    let period = (RATE / o.freq).round() as usize;
    let hop = o.hop.max(1);
    let mut out = header(dut, sets, &format!("timing, {} Hz sine {} dBFS -> {} dBFS at t=0 (held {} s) -> {} dBFS at t_release, envelope = rms over {period} samples, latency removed", o.freq, o.lo, o.hi, on as f64 / RATE, o.lo));
    let _ = writeln!(out, "# t_release_ms = {}", on as f64 / RATE * 1000.0);
    out.push_str("t_ms,in_dbfs,in_peak_dbfs,gain_db_l,gain_db_r,out_peak_dbfs_l,out_peak_dbfs_r\n");
    let peak = |v: &[f32]| 20.0 * f64::from(v.iter().fold(0.0f32, |m, x| m.max(x.abs()))).max(1e-12).log10();
    let mut i = pre - (0.05 * RATE) as usize;
    while i + period + lat < x.len() {
        let rin = rms(&x[i..i + period]);
        let gl = rms(&l[i + lat..i + lat + period]) / rin;
        let gr = rms(&r[i + lat..i + lat + period]) / rin;
        let t = (i as f64 - pre as f64) / RATE * 1000.0;
        let _ = writeln!(
            out,
            "{t:.3},{:.2},{:.3},{:.3},{:.3},{:.3},{:.3}",
            20.0 * (rin * 2f64.sqrt()).log10(),
            peak(&x[i..i + period]),
            20.0 * gl.max(1e-12).log10(),
            20.0 * gr.max(1e-12).log10(),
            peak(&l[i + lat..i + lat + period]),
            peak(&r[i + lat..i + lat + period]),
        );
        i += hop;
    }
    out
}

/// Peaks of |x| above -70 dB, at least 1 ms apart, each the largest within ±1 ms.
fn taps(x: &[f32], lat: usize) -> Vec<(f64, f64, f32)> {
    let mut out = Vec::new();
    let guard = (0.001 * RATE) as usize;
    let floor = 10f32.powf(-70.0 / 20.0);
    let mut i = 0;
    while i < x.len() {
        let a = x[i].abs();
        if a > floor {
            let lo = i.saturating_sub(guard);
            let hi = (i + guard).min(x.len() - 1);
            let peak = x[lo..=hi].iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            if a >= peak {
                let t = (i as f64 - lat as f64) / RATE * 1000.0;
                out.push((t, 20.0 * f64::from(a).log10(), x[i].signum()));
                i += guard;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn delay(dut: &mut Dut, sets: &[String], o: &Opts) -> String {
    let n = (o.seconds * RATE) as usize;
    let lat = dut.latency();
    let mut out = header(dut, sets, &format!("impulse into the delay, {} s captured, peaks above -70 dB at least 1 ms apart, time after the impulse with latency removed", o.seconds));
    out.push_str("input,channel,t_ms,level_db,sign\n");
    for (label, il, ir) in [("L", 1.0f32, 0.0f32), ("R", 0.0, 1.0), ("LR", 1.0, 1.0)] {
        dut.settle();
        let mut l = vec![0.0f32; n];
        let mut r = vec![0.0f32; n];
        l[0] = il * o.amp;
        r[0] = ir * o.amp;
        let (ol, or) = dut.run(&l, &r);
        for (ch, y) in [("L", &ol), ("R", &or)] {
            for (t, db, s) in taps(y, lat) {
                let _ = writeln!(out, "{label},{ch},{t:.3},{:.2},{s}", db - 20.0 * f64::from(o.amp).log10());
            }
        }
    }
    out
}

/// Amplitude of a sine at `f` in `h`, by a single-bin DFT over the whole slice. Used by
/// [`multitone`], whose tones sit exactly on this DFT's bins.
fn tone_amp(h: &[f32], f: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / RATE;
    let (c, s) = (w.cos(), -w.sin());
    let (mut re, mut im) = (0.0f64, 0.0f64);
    let (mut pr, mut pi) = (1.0f64, 0.0f64);
    for x in h {
        let x = f64::from(*x);
        re += x * pr;
        im += x * pi;
        let nr = pr * c - pi * s;
        pi = pr * s + pi * c;
        pr = nr;
        if (re * re + im * im) > 1e12 {
            // Keep the rotation's magnitude from drifting away on long windows.
            let n = (pr * pr + pi * pi).sqrt();
            pr /= n;
            pi /= n;
        }
    }
    2.0 * (re * re + im * im).sqrt() / h.len().max(1) as f64
}

/// The raw impulse response: where the sound comes out (the unit's latency), the shape the
/// look-ahead gives a peak, and whether a limiter keeps the peak under its ceiling. Latency is
/// NOT removed here, so the onset column is the unit's real delay in samples.
fn impulse(dut: &mut Dut, sets: &[String], o: &Opts) -> String {
    dut.settle();
    let n = o.samples.max(1);
    let mut x = vec![0.0f32; n];
    x[0] = o.amp;
    let (l, r) = dut.run(&x, &x);
    let lat = dut.latency();
    let onset = |y: &[f32]| {
        y.iter()
            .position(|v| v.abs() > 1e-6 * o.amp)
            .map(|i| i as i64)
            .unwrap_or(-1)
    };
    let peak_db = |y: &[f32]| {
        20.0 * f64::from(y.iter().fold(0.0f32, |m, x| m.max(x.abs()))).max(1e-12).log10()
            - 20.0 * f64::from(o.amp).log10()
    };
    let mut out = header(
        dut,
        sets,
        &format!("raw impulse response, amplitude {}, {n} samples, latency not removed", o.amp),
    );
    let _ = writeln!(out, "# latency_samples = {lat}");
    let _ = writeln!(
        out,
        "# onset_l_sample = {} onset_r_sample = {} (first sample above -120 dBFS)",
        onset(&l),
        onset(&r)
    );
    let _ = writeln!(out, "# peak_l_db = {:.3} peak_r_db = {:.3}", peak_db(&l), peak_db(&r));
    out.push_str("n,t_ms,l,r\n");
    for i in 0..n {
        let _ = writeln!(out, "{i},{:.5},{:.9},{:.9}", i as f64 / RATE * 1000.0, l[i], r[i]);
    }
    out
}

/// One tone per 1/3 octave from 20 Hz to 20 kHz: which parts of the spectrum the unit moved
/// while that steady tone field played. The tones sit exactly on a 65536-point DFT's bins; the
/// last window is analysed, after 1.5 s of settle. A band-limited dynamics processor (multiband
/// compressor, a dynamic EQ band, a de-esser) shows as gain in the part of the spectrum it acts
/// on. Levels are the amplitude of each tone (dBFS of its peak); the input peak is in the header.
fn multitone(dut: &mut Dut, sets: &[String], o: &Opts) -> String {
    const N: usize = 65536;
    let mut tones = Vec::new();
    let mut i = 0;
    loop {
        let f = 20.0 * 2f64.powf(i as f64 / 3.0);
        if f > 20_000.0 * 1.0001 {
            break;
        }
        let k = (f * N as f64 / RATE).round();
        tones.push(k * RATE / N as f64);
        i += 1;
    }
    let m = tones.len();
    let amp = 10f64.powf(o.tone_level / 20.0);
    let pre = (1.5 * RATE) as usize;
    let total = pre + N;
    // Schroeder phases: a low crest factor, so the field is loud without big sample peaks.
    let phases: Vec<f64> = (0..m)
        .map(|k| -std::f64::consts::PI * (k * k) as f64 / m as f64)
        .collect();
    let tau = std::f64::consts::TAU;
    let mut x = vec![0.0f32; total];
    for (i, s) in x.iter_mut().enumerate() {
        let t = i as f64 / RATE;
        let mut v = 0.0;
        for (tone, ph) in tones.iter().zip(phases.iter()) {
            v += amp * (tau * tone * t + ph).sin();
        }
        *s = v as f32;
    }
    let (l, r) = dut.run(&x, &x);
    let win = |h: &[f32]| -> Vec<f64> { tones.iter().map(|f| tone_amp(&h[pre..], *f)).collect() };
    let (al, ar) = (win(&l), win(&r));
    let peak_db =
        |v: &[f32]| 20.0 * f64::from(v.iter().fold(0.0f32, |m, x| m.max(x.abs()))).max(1e-12).log10();
    let mut out = header(
        dut,
        sets,
        &format!(
            "multitone steady field, {} tones 1/3 oct 20 Hz-20 kHz at {} dBFS each, Schroeder phases, 1.5 s settle, last {N} samples analysed",
            m, o.tone_level
        ),
    );
    let _ = writeln!(
        out,
        "# peak_dbfs in = {:.2}, out_l = {:.2}, out_r = {:.2}",
        peak_db(&x[pre..]),
        peak_db(&l[pre..]),
        peak_db(&r[pre..])
    );
    out.push_str("hz,in_dbfs,gain_db_l,gain_db_r,out_dbfs_l,out_dbfs_r\n");
    for (i, f) in tones.iter().enumerate() {
        let db = |v: f64| 20.0 * (v / amp).max(1e-12).log10();
        let _ = writeln!(
            out,
            "{f:.1},{:.2},{:.3},{:.3},{:.3},{:.3}",
            20.0 * amp.max(1e-12).log10(),
            db(al[i]),
            db(ar[i]),
            20.0 * al[i].max(1e-12).log10(),
            20.0 * ar[i].max(1e-12).log10(),
        );
    }
    out
}

// ---------------------------------------------------------------- command line

fn main() {
    if let Err(e) = run() {
        eprintln!("measure_au: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    if cmd == "list" {
        let filter = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
        for p in scan_audio_units() {
            if format!("{} {}", p.vendor, p.name).to_lowercase().contains(&filter) {
                println!("{}\t{}\t{}", p.id, p.vendor, p.name);
            }
        }
        return Ok(());
    }
    if args.len() < 3 {
        return Err("usage: measure_au <list|params|response|static|timing|delay|ir|multitone> <name> <out.csv> [options]; see the source header".into());
    }
    let (name, path) = (&args[1], &args[2]);
    let mut o = Opts {
        freq: 1000.0,
        hold: 1.0,
        from: -60.0,
        to: 0.0,
        step: 1.0,
        lo: -40.0,
        hi: -10.0,
        seconds: 8.0,
        amp: 1.0,
        hop: 12,
        tone_level: -35.0,
        samples: 4096,
        sets: Vec::new(),
    };
    let mut i = 3;
    while i < args.len() {
        let key = args[i].as_str();
        let val = args.get(i + 1).ok_or_else(|| format!("{key} needs a value"))?;
        let num = || val.parse::<f64>().map_err(|_| format!("{key}: bad number {val}"));
        match key {
            "--set" => {
                let (k, v) = val.split_once('=').ok_or("--set wants NAME=VALUE")?;
                o.sets.push((k.to_string(), v.to_string()));
            }
            "--freq" => o.freq = num()?,
            "--hold" => o.hold = num()?,
            "--from" => o.from = num()?,
            "--to" => o.to = num()?,
            "--step" => o.step = num()?,
            "--lo" => o.lo = num()?,
            "--hi" => o.hi = num()?,
            "--seconds" => o.seconds = num()?,
            "--amp" => o.amp = num()? as f32,
            "--hop" => o.hop = num()? as usize,
            "--tone-level" => o.tone_level = num()?,
            "--samples" => o.samples = num()? as usize,
            _ => return Err(format!("unknown option {key}")),
        }
        i += 2;
    }
    let mut dut = open(name)?;
    let mut echoes = Vec::new();
    for (k, v) in &o.sets {
        echoes.push(dut.set(k, v)?);
    }
    let csv = match cmd {
        "params" => params_csv(&dut),
        "response" => response(&mut dut, &echoes, o.amp),
        "static" => static_curve(&mut dut, &echoes, &o),
        "timing" => timing(&mut dut, &echoes, &o),
        "delay" => delay(&mut dut, &echoes, &o),
        "ir" => impulse(&mut dut, &echoes, &o),
        "multitone" => multitone(&mut dut, &echoes, &o),
        _ => return Err(format!("unknown command {cmd}")),
    };
    if let Some(dir) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, csv).map_err(|e| format!("writing {path}: {e}"))?;
    eprintln!("# wrote {path}");
    Ok(())
}
