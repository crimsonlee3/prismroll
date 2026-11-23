//! The settings Logic's own (stock) plug-ins save in a project, decoded into our equivalents.
//!
//! A converted project used to get the right unit on its defaults: the importer reads the
//! plug-in's name and nothing else. This module carries the settings across for the four stock
//! effects of design round 3 (ticket X2). The reader hands us the insert's raw "GAMETSPP"
//! preset envelope ([`PluginInsert::native_state`]); [`StockState::decode`] turns it into the
//! engine's parameter arrays for Colour Verb, Silk Verb and Flanger, and into the app's
//! Arpeggiator MIDI-FX settings.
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
//! | plug-in | proven | evidence | wired into |
//! |---|---|---|---|
//! | ChromaVerb (Colour Verb) | **decay = index 6** (seconds) | the only `2.5` in the 81 floats; the save has Decay = 2.5 s | `FxKind::ColourVerb` Decay (seconds) |
//! | SilverVerb (Silk Verb) | **size = index 4** (percent) | the only `40.0` in the 14 floats; the save has Size = 40 % | `FxKind::SilkVerb` Size (percent) |
//! | Flanger | **rate = index 3** (Hz) | the only frequency-typed value (`0.5`) in the 8 floats; the save has Rate = 0.5 Hz | `FxKind::Flanger` Rate (Hz, Sync off) |
//! | Arpeggiator | none yet | all 65 floats equal the factory `#default.pst` (identical PST flags/headers) — the saved rate 1/16 and direction Up *are* the defaults, so nothing identifies their indices | the track's MIDI FX Arpeggiator, at our defaults |
//!
//! Everything else stays at our default; assigning more indices needs a capture per parameter
//! (one control changed per save) — see `claude/round3-dsp/tools/STOCK-STATE-FINDINGS.md`.
//!
//! The proven indices write into the *same units* the engine's parameters carry, so no curve is
//! guessed in the import: ChromaVerb's decays are seconds, SilverVerb's Size is a percentage and
//! the Flanger's Rate is Hz in both products.
use prowave_engine::flanger as fl;
use prowave_engine::verb::{colour_idx, silk_idx};
use prowave_engine::{FxKind, MAX_FX_PARAMS};
use prowave_logicx_import::song::PluginInsert;

/// A stock plug-in whose saved state was decoded into our equivalent.
#[derive(Clone, Debug, PartialEq)]
pub enum StockPlugin {
    /// ChromaVerb → Colour Verb: the engine's parameters with the proven settings applied.
    ColourVerb([f32; MAX_FX_PARAMS]),
    /// SilverVerb → Silk Verb.
    SilkVerb([f32; MAX_FX_PARAMS]),
    /// Logic Flanger → our Flanger.
    Flanger([f32; MAX_FX_PARAMS]),
    /// Logic Arpeggiator → our Arpeggiator MIDI effect (the state is read; no index is proven,
    /// so the settings stay at our defaults).
    Arpeggiator(Box<crate::midi_fx::ArpSettings>),
}

impl StockPlugin {
    /// The audio effect kind, or `None` for the Arpeggiator (a MIDI effect, so it goes into the
    /// track's MIDI FX chain, not the audio insert rack).
    pub fn kind(&self) -> Option<FxKind> {
        match self {
            Self::ColourVerb(_) => Some(FxKind::ColourVerb),
            Self::SilkVerb(_) => Some(FxKind::SilkVerb),
            Self::Flanger(_) => Some(FxKind::Flanger),
            Self::Arpeggiator(_) => None,
        }
    }

    /// The audio effect's parameters (`None` for the Arpeggiator).
    pub fn params(&self) -> Option<[f32; MAX_FX_PARAMS]> {
        match self {
            Self::ColourVerb(p) | Self::SilkVerb(p) | Self::Flanger(p) => Some(*p),
            Self::Arpeggiator(_) => None,
        }
    }
}

/// One decoded insert: the plug-in and what the preset envelope held.
#[derive(Clone, Debug, PartialEq)]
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
            "chromaverb" | "colour verb" | "color verb" => {
                let decay = values
                    .get(6)
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.0)?;
                let mut params = FxKind::ColourVerb.defaults();
                params[colour_idx::DECAY] = decay.clamp(0.1, 20.0);
                StockPlugin::ColourVerb(params)
            }
            "silververb" | "silk verb" => {
                let size = values.get(4).copied().filter(|v| v.is_finite())?;
                let mut params = FxKind::SilkVerb.defaults();
                params[silk_idx::SIZE] = size.clamp(0.0, 100.0);
                StockPlugin::SilkVerb(params)
            }
            "flanger" => {
                let rate = values
                    .get(3)
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.0)?;
                let mut params = FxKind::Flanger.defaults();
                // Only Rate is proven; intensity, feedback and mix are left at our defaults,
                // and the advanced controls stay neutral (the engine's defaults) so the import
                // keeps Logic's behaviour.
                params[fl::idx::RATE] = rate.clamp(0.05, 10.0);
                params[fl::idx::SYNC] = 0.0;
                StockPlugin::Flanger(params)
            }
            // The saved Arpeggiator state equals the factory default in all 65 floats, so no
            // index is proven. The state is still read and the unit is carried into the track's
            // MIDI FX chain with our default settings.
            "arpeggiator" => {
                StockPlugin::Arpeggiator(Box::new(crate::midi_fx::ArpSettings::default()))
            }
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
                p[colour_idx::DECAY]
            ),
            StockPlugin::SilkVerb(p) => format!(
                "SilverVerb → Silk Verb: size {:.0} % (state index 4); other controls at \
                 default (index map unproven)",
                p[silk_idx::SIZE]
            ),
            StockPlugin::Flanger(p) => format!(
                "Flanger → Flanger: rate {:.3} Hz (state index 3); intensity/feedback/mix at \
                 default (index map unproven)",
                p[fl::idx::RATE]
            ),
            StockPlugin::Arpeggiator(_) => format!(
                "Arpeggiator → Arpeggiator (MIDI effect): {} parameters read but the index map \
                 is unproven (saved rate/direction equal the factory defaults); settings at \
                 default",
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
            panic!("not a ColourVerb: {:?}", state.plugin);
        };
        assert_eq!(params[colour_idx::DECAY], 2.5);
        assert_eq!(state.parameter_count, 81);
        assert_eq!(state.plugin.kind(), Some(FxKind::ColourVerb));
        let applied = state.plugin.params().expect("an audio effect");
        assert_eq!(applied[colour_idx::DECAY], 2.5);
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
    /// is a percentage, exactly the unit our Size parameter carries.
    #[test]
    fn silververb_size_is_carried_over_from_index_four() {
        let mut values = [0.0f32; 14];
        values[4] = 40.0;
        let state = StockState::decode("SilverVerb", &preset(&values)).expect("decoded");
        let StockPlugin::SilkVerb(params) = state.plugin else {
            panic!("not a SilkVerb: {:?}", state.plugin);
        };
        assert!((params[silk_idx::SIZE] - 40.0).abs() < f32::EPSILON);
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
        assert_eq!(params[fl::idx::RATE], 0.5);
        // The advanced controls stay neutral, so an imported project hears Logic's flanger.
        assert_eq!(params[fl::idx::SYNC], 0.0);
        assert_eq!(params[fl::idx::STEREO], 0.0);
        assert_eq!(params[fl::idx::THRU_ZERO], 0.0);
        assert!(
            state.describe().contains("rate 0.500 Hz"),
            "{}",
            state.describe()
        );
    }

    /// The Arpeggiator's state is recognised and carried into the MIDI FX chain, but no index is
    /// applied because the saved values are the factory defaults: the settings stay at ours
    /// until a one-change capture proves rate and direction.
    #[test]
    fn the_arpeggiator_state_is_read_and_carried_as_a_midi_effect() {
        let state = StockState::decode("Arpeggiator", &preset(&[1.0; 65])).expect("decoded");
        let StockPlugin::Arpeggiator(settings) = &state.plugin else {
            panic!("not the Arpeggiator: {:?}", state.plugin);
        };
        assert_eq!(**settings, crate::midi_fx::ArpSettings::default());
        assert_eq!(state.parameter_count, 65);
        assert_eq!(state.plugin.kind(), None);
        assert_eq!(state.plugin.params(), None);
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
