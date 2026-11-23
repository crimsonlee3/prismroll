//! The settings Logic's own (stock) plug-ins save in a project, decoded into our equivalents.
//!
//! A converted project used to get the right unit on its defaults: the importer reads the
//! plug-in's name and nothing else. This module carries the settings across for the four stock
//! effects of design round 3 (ticket X2). The reader hands us the insert's raw "GAMETSPP"
//! preset envelope ([`PluginInsert::native_state`]); [`StockState::decode`] turns it into the
//! parameter shapes `claude/round3-dsp/` defines for our versions.
//!
//! ## The envelope
//!
//! Fixed 24-byte header, then little-endian float32 values:
//!
//! | offset | size | field |
//! |---|---|---|
//! | 0x00 | 4 | file size in bytes |
//! | 0x04 | 4 | format version (1) |
//! | 0x08 | 4 | parameter count (`dataSize`) |
//! | 0x0C | 8 | magic `GAMETSPP` |
//! | 0x14 | 4 | flags (a plug-in constant: ChromaVerb 0x11f, SilverVerb 0x96, Flanger 0x92, Arpeggiator 0x12c) |
//! | 0x18 | … | `dataSize` values |
//!
//! The values start 12 bytes after the magic, which is why the payload never lines up with a
//! 4-byte boundary from the marker (measured on a real save; decoder in
//! `claude/round3-dsp/tools/decode_stock_state.py`).
//!
//! ## What is mapped, and how sure it is
//!
//! One real capture (Traven's test copy) has exactly one non-default value per plug-in, so an
//! index is proven when the blob holds that one known value: the changed control is where it
//! appears, because every other value is that plug-in's default.
//!
//! | plug-in | proven | evidence |
//! |---|---|---|
//! | ChromaVerb (Colour Verb) | **decay = index 6** (seconds) | the only `2.5` in the 81 floats; the save has Decay = 2.5 s |
//! | SilverVerb (Silk Verb) | **size = index 4** (percent) | the only `40.0` in the 14 floats; the save has Size = 40 % |
//! | Flanger | **rate = index 3** (Hz) | the only frequency-typed value (`0.5`) in the 8 floats; the save has Rate = 0.5 Hz |
//! | Arpeggiator | none yet | all 65 floats equal the factory `#default.pst` (identical PST flags/headers) — the saved rate 1/16 and direction Up *are* the defaults, so nothing identifies their indices |
//!
//! Everything else stays at our default; assigning more indices needs a capture per parameter
//! (one control changed per save) — see `claude/round3-dsp/tools/STOCK-STATE-FINDINGS.md`.
//!
//! The parameter structs mirror `claude/round3-dsp/src/{verb,flanger,arp}.rs` field for field.
//! When that DSP moves into `prowave-engine` and hangs off the `FxKind` registry these decode
//! into the same types; keeping the shapes here lets the importer carry the settings now.

use prowave_logicx_import::song::PluginInsert;

/// The shared reverb core's parameters (`claude/round3-dsp/src/verb.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VerbParams {
    pub pre_delay_ms: f32,
    pub rt60_s: f32,
    pub crossover_hz: f32,
    pub low_ratio: f32,
    pub high_ratio: f32,
    pub size: f32,
    pub early: f32,
    pub spread: f32,
    pub mix: f32,
    pub dry: f32,
    pub wet: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub mod_phase_deg: f32,
    pub early_late: f32,
    pub distance: f32,
    pub mono_maker_hz: f32,
    pub attack_ms: f32,
    pub distort: f32,
    pub mod_depth: f32,
    pub mod_rate_hz: f32,
    pub freeze: bool,
}

impl Default for VerbParams {
    fn default() -> Self {
        Self {
            pre_delay_ms: 20.0,
            rt60_s: 1.8,
            crossover_hz: 720.0,
            low_ratio: 1.1,
            high_ratio: 0.7,
            size: 0.7,
            early: 0.6,
            spread: 1.0,
            mix: 0.24,
            dry: 1.0,
            wet: 0.24,
            low_cut_hz: 20.0,
            high_cut_hz: 20000.0,
            mod_phase_deg: 90.0,
            early_late: 0.5,
            distance: 0.0,
            mono_maker_hz: 0.0,
            attack_ms: 0.0,
            distort: 0.0,
            mod_depth: 0.1,
            mod_rate_hz: 0.6,
            freeze: false,
        }
    }
}

/// Silk Verb's controls (`claude/round3-dsp/src/verb.rs`); fractions are 0..1, times are ms/Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SilkParams {
    pub predelay_ms: f32,
    pub reflectivity: f32,
    pub size: f32,
    pub density_time: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub mod_on: bool,
    pub mod_rate_hz: f32,
    pub mod_phase_deg: f32,
    pub mod_intensity: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for SilkParams {
    fn default() -> Self {
        Self {
            predelay_ms: 20.0,
            reflectivity: 0.7,
            size: 0.6,
            density_time: 0.8,
            low_cut_hz: 80.0,
            high_cut_hz: 9000.0,
            mod_on: true,
            mod_rate_hz: 0.5,
            mod_phase_deg: 90.0,
            mod_intensity: 0.3,
            dry: 1.0,
            wet: 0.24,
        }
    }
}

/// Our Flanger (`claude/round3-dsp/src/flanger.rs`). Defaults are ours, not Logic's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlangerParams {
    pub rate_hz: f32,
    pub depth: f32,
    pub delay_ms: f32,
    pub feedback: f32,
    pub stereo_deg: f32,
    pub low_cut_hz: f32,
    pub mix: f32,
    pub out_db: f32,
}

impl Default for FlangerParams {
    fn default() -> Self {
        Self {
            rate_hz: 0.42,
            depth: 0.62,
            delay_ms: 1.4,
            feedback: 0.55,
            stereo_deg: 90.0,
            low_cut_hz: 120.0,
            mix: 0.5,
            out_db: 0.0,
        }
    }
}

impl FlangerParams {
    /// Logic's five controls, with our advanced controls left neutral so an imported project
    /// keeps Logic's behaviour: `rate_hz` Hz, `intensity`/`mix` 0..1, `feedback` -1..1.
    pub fn from_logic(rate_hz: f32, intensity: f32, feedback: f32, mix: f32) -> Self {
        Self {
            rate_hz,
            depth: intensity,
            feedback: feedback.clamp(-0.95, 0.95),
            mix,
            ..Self::default()
        }
    }
}

/// Logic's note order; ours spells the same list. The decode maps an index to these once a
/// one-change capture proves the Arpeggiator's order/rate indices, so the whole list is kept.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpOrder {
    Up,
    Down,
    UpDown,
    OutsideIn,
    Random,
    AsPlayed,
}

/// Our Arpeggiator's settings (`claude/round3-dsp/src/arp.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArpParams {
    pub order: ArpOrder,
    /// 0.25 = 1/16, 0.5 = 1/8, multiplying by 2/3 for triplet and 1.5 for dotted.
    pub rate_beats: f64,
    pub octaves: u8,
    pub gate: f32,
    pub swing: f32,
    pub latch: bool,
}

impl Default for ArpParams {
    fn default() -> Self {
        Self {
            order: ArpOrder::UpDown,
            rate_beats: 0.25,
            octaves: 2,
            gate: 0.8,
            swing: 0.12,
            latch: false,
        }
    }
}

/// A stock plug-in whose saved state was decoded into our equivalent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StockPlugin {
    /// ChromaVerb → Colour Verb.
    ColourVerb(VerbParams),
    /// SilverVerb → Silk Verb.
    SilkVerb(SilkParams),
    /// Logic Flanger → our Flanger.
    Flanger(FlangerParams),
    /// Logic Arpeggiator → our Arpeggiator (state found, index map unproven: defaults).
    Arpeggiator(ArpParams),
}

/// One decoded insert: the plug-in and what the preset envelope held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StockState {
    pub plugin: StockPlugin,
    /// How many parameter floats the envelope declared.
    pub parameter_count: usize,
}

impl StockState {
    /// Decode a stock plug-in's saved state from its insert. `None` for anything this module
    /// does not know or for a blob that is not a well-formed "GAMETSPP" envelope.
    pub fn from_insert(insert: &PluginInsert) -> Option<Self> {
        let state = insert.native_state.as_deref()?;
        Self::decode(&insert.name, state)
    }

    /// Decode one stock plug-in's state. Only the indices proven by the real capture are
    /// applied; every other field keeps our default.
    pub fn decode(name: &str, state: &[u8]) -> Option<Self> {
        let values = preset_values(state)?;
        let name = name.trim().to_ascii_lowercase();
        let plugin = match name.as_str() {
            "chromaverb" => {
                let decay = values
                    .get(6)
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.0)?;
                StockPlugin::ColourVerb(VerbParams {
                    rt60_s: decay.clamp(0.1, 20.0),
                    ..VerbParams::default()
                })
            }
            "silververb" => {
                let size = values.get(4).copied().filter(|v| v.is_finite())?;
                StockPlugin::SilkVerb(SilkParams {
                    size: (size / 100.0).clamp(0.0, 1.0),
                    ..SilkParams::default()
                })
            }
            "flanger" => {
                let rate = values
                    .get(3)
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.0)?;
                // Only Rate is proven; intensity, feedback and mix are left at our defaults.
                let defaults = FlangerParams::default();
                StockPlugin::Flanger(FlangerParams::from_logic(
                    rate.clamp(0.05, 10.0),
                    defaults.depth,
                    defaults.feedback,
                    defaults.mix,
                ))
            }
            // The saved Arpeggiator state equals the factory default in all 65 floats, so no
            // index is proven. The state is still reported (it was read), and the settings stay
            // at our defaults until a one-change capture identifies rate and direction.
            "arpeggiator" => StockPlugin::Arpeggiator(ArpParams::default()),
            _ => return None,
        };
        Some(Self {
            plugin,
            parameter_count: values.len(),
        })
    }

    /// One line for the import report: what was carried over, and what was not.
    pub fn describe(&self) -> String {
        match &self.plugin {
            StockPlugin::ColourVerb(p) => format!(
                "ChromaVerb → Colour Verb: decay {:.3} s (state index 6); other controls at \
                 default (index map unproven)",
                p.rt60_s
            ),
            StockPlugin::SilkVerb(p) => format!(
                "SilverVerb → Silk Verb: size {:.0} % (state index 4); other controls at \
                 default (index map unproven)",
                p.size * 100.0
            ),
            StockPlugin::Flanger(p) => format!(
                "Flanger → Flanger: rate {:.3} Hz (state index 3); intensity/feedback/mix at \
                 default (index map unproven)",
                p.rate_hz
            ),
            StockPlugin::Arpeggiator(_) => format!(
                "Arpeggiator → Arpeggiator: {} parameters read but the index map is unproven \
                 (saved rate/direction equal the factory defaults); settings left at default",
                self.parameter_count
            ),
        }
    }
}

/// The parameter values of a "GAMETSPP" preset envelope: the 24-byte header is validated, then
/// `dataSize` little-endian float32 values are read. `dataSize` is the parameter count for the
/// effects (and exactly fills the envelope); the metronome declares more than it stores, so the
/// count is clamped to the bytes the envelope holds.
pub fn preset_values(state: &[u8]) -> Option<Vec<f32>> {
    if state.len() < 24 || &state[0x0C..0x14] != b"GAMETSPP" {
        return None;
    }
    let file_size = u32::from_le_bytes(state[0x00..0x04].try_into().ok()?);
    let version = u32::from_le_bytes(state[0x04..0x08].try_into().ok()?);
    let declared = u32::from_le_bytes(state[0x08..0x0C].try_into().ok()?) as usize;
    let available = (state.len() - 24) / 4;
    let end = (file_size as usize).min(state.len());
    let in_envelope = (end.saturating_sub(24)) / 4;
    if version < 1 || declared == 0 {
        return None;
    }
    let count = declared.min(available).min(in_envelope);
    (count > 0).then(|| {
        (0..count)
            .map(|i| {
                let at = 24 + 4 * i;
                // `count` is clamped to the whole floats the envelope holds, so this is safe.
                f32::from_le_bytes([state[at], state[at + 1], state[at + 2], state[at + 3]])
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_logicx_import::song::PluginKind;

    /// A hand-written "GAMETSPP" envelope holding `values` (for tests only).
    fn preset(values: &[f32]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&((24 + 4 * values.len()) as u32).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(values.len() as u32).to_le_bytes());
        out.extend_from_slice(b"GAMETSPP");
        out.extend_from_slice(&0x11Fu32.to_le_bytes());
        for value in values {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out
    }

    fn insert(name: &str, native_state: Option<Vec<u8>>) -> PluginInsert {
        PluginInsert {
            slot: 0,
            name: name.to_string(),
            plugin: PluginKind::Native,
            preset: String::new(),
            samples: Vec::new(),
            state: None,
            native_state,
        }
    }

    #[test]
    fn the_envelope_decodes_its_parameter_floats() {
        let values = [0.0, 50.0, 2.5];
        assert_eq!(preset_values(&preset(&values)).unwrap(), values);
        // Not a preset: wrong magic, cut short, or an empty payload.
        let mut wrong = preset(&values);
        wrong[0x0C..0x14].copy_from_slice(b"GAMETSPX");
        assert_eq!(preset_values(&wrong), None);
        assert_eq!(preset_values(&preset(&values)[..24]), None);
        assert_eq!(preset_values(&[]), None);
    }

    /// The one real capture changed ChromaVerb's Decay to 2.5 s: index 6 is decay, so a
    /// converted project gets our Colour Verb with that decay instead of the default.
    #[test]
    fn chromaverb_decay_is_carried_over_from_index_six() {
        let mut values = [0.0f32; 81];
        values[6] = 2.5;
        let state = StockState::decode("ChromaVerb", &preset(&values)).expect("decoded");
        let StockPlugin::ColourVerb(params) = state.plugin else {
            panic!("not a ChromaVerb: {:?}", state.plugin);
        };
        assert_eq!(params.rt60_s, 2.5);
        assert_eq!(state.parameter_count, 81);
        assert!(
            state.describe().contains("decay 2.500 s"),
            "{}",
            state.describe()
        );
        // Through an insert, i.e. the path the importer actually takes.
        let decoded =
            StockState::from_insert(&insert("ChromaVerb", Some(preset(&values)))).expect("decoded");
        assert_eq!(decoded.plugin, StockPlugin::ColourVerb(params));
        // No state on the insert: nothing to decode.
        assert_eq!(StockState::from_insert(&insert("ChromaVerb", None)), None);
    }

    /// The capture's SilverVerb Size = 40 % sits at index 4 of its 14 values; the stored value
    /// is a percentage, our `SilkParams::size` is a fraction.
    #[test]
    fn silververb_size_is_carried_over_from_index_four() {
        let mut values = [0.0f32; 14];
        values[4] = 40.0;
        let state = StockState::decode("SilverVerb", &preset(&values)).expect("decoded");
        let StockPlugin::SilkVerb(params) = state.plugin else {
            panic!("not a SilverVerb: {:?}", state.plugin);
        };
        assert!((params.size - 0.4).abs() < f32::EPSILON);
        assert!(
            state.describe().contains("size 40 %"),
            "{}",
            state.describe()
        );
    }

    /// The capture's Flanger Rate = 0.5 Hz sits at index 3 of its 8 values.
    #[test]
    fn flanger_rate_is_carried_over_from_index_three() {
        let mut values = [0.0f32; 8];
        values[3] = 0.5;
        let state = StockState::decode("Flanger", &preset(&values)).expect("decoded");
        let StockPlugin::Flanger(params) = state.plugin else {
            panic!("not a Flanger: {:?}", state.plugin);
        };
        assert_eq!(params.rate_hz, 0.5);
        assert!(
            state.describe().contains("rate 0.500 Hz"),
            "{}",
            state.describe()
        );
    }

    /// The Arpeggiator's state is recognised and reported, but no index is applied because the
    /// saved values are the factory defaults: the settings stay at our defaults until a
    /// one-change capture proves rate and direction.
    #[test]
    fn the_arpeggiator_state_is_read_but_not_mapped() {
        let state = StockState::decode("Arpeggiator", &preset(&[1.0; 65])).expect("decoded");
        assert_eq!(state.plugin, StockPlugin::Arpeggiator(ArpParams::default()));
        assert_eq!(state.parameter_count, 65);
        assert!(
            state.describe().contains("unproven"),
            "{}",
            state.describe()
        );
    }

    #[test]
    fn another_plug_in_or_a_broken_envelope_is_ignored() {
        assert_eq!(StockState::decode("Compressor", &preset(&[1.0; 10])), None);
        assert_eq!(StockState::decode("ChromaVerb", b"not a preset"), None);
    }
}
