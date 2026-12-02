//! The settings Logic's own (stock) plug-ins save in a project, decoded into our equivalents.
//!
//! A converted project used to get the right unit on its defaults: the importer reads the
//! plug-in's name and nothing else. This module carries the settings across for the four stock
//! effects of design round 3 (ticket X2). The reader hands us the insert's raw "GAMETSPP"
//! preset envelope ([`PluginInsert::native_state`]); [`StockState::decode`] turns it into the
//! engine's parameter arrays for Colour Verb, Silk Verb and Flanger, and into the app's
//! Arpeggiator MIDI-FX settings.
//!
//! The insert's **slot number never enters this decode**: the name and the native state are all
//! that is read. That matters because a real save's slot field (`UCuA +0x12`) is the 1-based
//! insert number plus one (the first insert reads 2 — a cross-team finding from
//! `lead-automation`), while the synthetic fixtures write 0; placing a unit on the strip is the
//! reader's job, not this module's.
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

/// Logic's Channel EQ state layout (the `GAMETSPP` preset with flags `0xec`), decoded into our
/// twelve-band Channel EQ.
///
/// ## The layout, and what proves it
///
/// Logic's Channel EQ has **eight** colour-coded bands — a low cut, a low shelf, four parametric
/// bands, a high shelf and a high cut ([Apple: Channel EQ parameters](https://support.apple.com/guide/logicpro/lgcef1edc1d7/mac))
/// — and the preset stores four floats per band, starting at index 2:
///
/// | band | state index | type | default |
/// |---|---|---|---|
/// | 1 | 2–5 | Low Cut | 20 Hz, slope 2, Q 0.71, on |
/// | 2 | 6–9 | Low Shelf | 75 Hz, 0 dB, Q 1, on |
/// | 3 | 10–13 | Parametric | 100 Hz, 0 dB, Q 0.6, on |
/// | 4 | 14–17 | Parametric | 250 Hz, 0 dB, Q 0.3, on |
/// | 5 | 18–21 | Parametric | 1040 Hz, 0 dB, Q 0.41, on |
/// | 6 | 22–25 | Parametric | 2500 Hz, 0 dB, Q 0.2, on |
/// | 7 | 26–29 | High Shelf | 7500 Hz, 0 dB, Q 1, **off** |
/// | 8 | 30–32 | High Cut | 20000 Hz, slope 4, Q 0.71, on/off **not located** |
///
/// The four floats are `frequency`, then `gain` (shelves and bells) or `slope` (the two cuts),
/// then `Q`, then `on/off`. Evidence, all real Logic writes: the untouched Channel EQ in two
/// channel-strip presets of the reference converter and in `test 3.logicx` carries exactly the
/// frequency sequence above; the reference capture that raised the ~100 Hz band by +6 dB moved
/// only index 11; the two other states in `test 3.logicx` move the frequency/gain/Q of bands 2–6
/// in exactly this grouping (e.g. index 14 = 226 Hz, 15 = −2.0 dB, 18 = 2620 Hz, 19 = +1.9 dB).
///
/// [`MASTER_GAIN`] is index 33, proven by the reference's CAP-L10 capture: automating Logic's
/// **Master Gain** to +4.3 dB wrote exactly that float (`docs/KNOWN-BUGS.md` §36). Band 8's
/// own fourth float would be 33, so it is *not* the high cut's on/off — that index is not
/// located yet (the candidate is 34), and the high cut is therefore decoded but left off and
/// reported, never guessed.
///
/// Not proven, and reported rather than applied: the high cut's on/off (30–32 are the frequency,
/// slope and Q), state slots 0–1 and 34–50 (a save is 51 floats; the 52-float channel-strip
/// presets add one), and the exact slope unit (`2` is stored for the 12 dB/oct default, so
/// `value × 6` is the reading used). The master gain (slot 33) is applied to our Output trim.
pub mod channel_eq {
    use prowave_engine::eq;
    use prowave_engine::{FxKind, MAX_FX_PARAMS};

    /// The state index of the first band's first float.
    pub const FIRST_BAND: usize = 2;
    /// Floats per band: frequency, gain/slope, Q, on/off.
    pub const BAND_STRIDE: usize = 4;
    /// Logic's Channel EQ has eight bands.
    pub const BANDS: usize = 8;
    /// The output **Master Gain** in dB. Proven by the CAP-L10 automation capture.
    pub const MASTER_GAIN: usize = 33;
    /// The candidate on/off float of the high cut (band 8). **Unproven** — not applied.
    /// The index once suspected for the high cut's on/off. It is **not** the flag: a real mix's
    /// 14 Channel EQ states all hold 1.0 there, including the ones whose high cut is left at
    /// the 20 kHz default. Kept for the record; [`decode`] decides from the frequency instead.
    pub const HIGH_CUT_ON_CANDIDATE: usize = 34;

    /// The state index of `band`'s (0-based) frequency float.
    pub const fn band_at(band: usize) -> usize {
        FIRST_BAND + band * BAND_STRIDE
    }

    /// The state index of `band`'s frequency.
    pub const fn freq(band: usize) -> usize {
        band_at(band)
    }

    /// The state index of `band`'s gain (shelves/bells) or slope (the cuts).
    pub const fn gain_or_slope(band: usize) -> usize {
        band_at(band) + 1
    }

    /// The state index of `band`'s Q.
    pub const fn q(band: usize) -> usize {
        band_at(band) + 2
    }

    /// The state index of `band`'s on/off, for the seven bands where it is proven. The high cut
    /// (band 7, 0-based) has no proven on/off slot: its fourth float would be [`MASTER_GAIN`],
    /// which the automation capture proved is the master gain.
    pub const fn on(band: usize) -> Option<usize> {
        if band + 1 < BANDS {
            Some(band_at(band) + 3)
        } else {
            None
        }
    }

    /// The Pro Wave band type for `band`: 0 bell, 1 low shelf, 2 high shelf, 3 low cut, 4 high
    /// cut (the values of [`eq::field::TYPE`]).
    pub const fn kind(band: usize) -> f32 {
        match band {
            0 => 3.0, // Low Cut
            1 => 1.0, // Low Shelf
            6 => 2.0, // High Shelf
            7 => 4.0, // High Cut
            _ => 0.0, // Parametric bell
        }
    }

    /// The slope in dB/octave Logic stores for a cut band. `2` is the default 12 dB/oct and the
    /// captures use `3` and `8`, so the float is in 6 dB/octave steps; the exact menu is
    /// unproven but this is the only reading that fits `8` (= 48 dB/oct).
    pub fn slope_db(stored: f32) -> f32 {
        (stored.clamp(1.0, 8.0) * 6.0).clamp(6.0, 48.0)
    }

    /// A decoded Channel EQ: our parameter array plus what could not be carried.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Decoded {
        /// The parameters for [`FxKind::ChannelEq`]: Logic's eight bands on our first eight,
        /// our four spare bands off.
        pub params: [f32; MAX_FX_PARAMS],
        /// Logic's Master Gain, if the state held it (dB). Not expressible by our unit.
        pub master_gain_db: Option<f32>,
        /// How many of Logic's eight bands are on in this state.
        pub bands_on: usize,
        /// What was found but not carried, with the reason (for the Import Report).
        pub notes: Vec<String>,
    }

    /// Decode a Channel EQ `GAMETSPP` parameter vector. `None` when it is too short to hold the
    /// first band (the caller then keeps our default Channel EQ and the importer reports the
    /// unit by name).
    pub fn decode(values: &[f32]) -> Option<Decoded> {
        values.get(FIRST_BAND).copied().filter(|v| v.is_finite())?;
        let mut params = FxKind::ChannelEq.defaults();
        // Logic has eight bands; ours has twelve. The four spare bands stay off so the window
        // shows the four Logic never had, and nothing is filtered twice.
        for band in BANDS..eq::BANDS {
            params[eq::index(band, eq::field::ON)] = 0.0;
        }
        let mut notes = Vec::new();
        let mut on_count = 0usize;
        for band in 0..BANDS {
            let Some(&frequency) = values.get(freq(band)) else {
                notes.push(format!("band {} missing from the state", band + 1));
                continue;
            };
            if !frequency.is_finite() || frequency <= 0.0 {
                notes.push(format!("band {} has no usable frequency", band + 1));
                continue;
            }
            params[eq::index(band, eq::field::FREQ)] = frequency.clamp(20.0, 20_000.0);
            params[eq::index(band, eq::field::TYPE)] = kind(band);
            if let Some(&second) = values.get(gain_or_slope(band)) {
                if band == 0 || band + 1 == BANDS {
                    // The two cuts: the second float is the slope, not a gain.
                    params[eq::index(band, eq::field::SLOPE)] = eq::slope_of(slope_db(second));
                } else if second.is_finite() {
                    params[eq::index(band, eq::field::GAIN)] =
                        second.clamp(eq::GAIN_MIN_DB, eq::GAIN_MAX_DB);
                }
            }
            if let Some(&value) = values.get(q(band)) {
                if value.is_finite() {
                    params[eq::index(band, eq::field::Q)] = value.clamp(0.1, 40.0);
                }
            }
            match on(band) {
                Some(index) => {
                    let enabled = values.get(index).copied().unwrap_or(1.0) >= 0.5;
                    params[eq::index(band, eq::field::ON)] = if enabled { 1.0 } else { 0.0 };
                    if enabled {
                        on_count += 1;
                    }
                }
                None => {
                    // The high cut: frequency, slope and Q are known (30/31/32); the on/off
                    // float is not one of the indices the captures prove (`34` is 1.0 in all
                    // 14 Channel EQs of a real mix, including the ones left at the default).
                    // Logic's default high cut is 20 kHz, where it filters nothing: a frequency
                    // below that is a cut the user set, so it is applied; the default one stays
                    // off. The note says which reading was used.
                    let set = frequency < 19_999.0;
                    params[eq::index(band, eq::field::ON)] = if set { 1.0 } else { 0.0 };
                    if set {
                        on_count += 1;
                        notes.push(format!(
                            "high cut at {frequency:.0} Hz applied (the state stores no on/off \
                             flag for it; its frequency is below the 20 kHz default, so it is \
                             taken as on)"
                        ));
                    }
                }
            }
        }
        let master_gain_db = values
            .get(MASTER_GAIN)
            .copied()
            .filter(|value| value.is_finite());
        // Logic's Master Gain is our Output trim (Q27 appended it for exactly this): carried
        // as a parameter instead of being reported as missing. Its range is -20..=+20 dB, so a
        // value outside it is clamped and said so.
        if let Some(gain) = master_gain_db.filter(|gain| gain.abs() > 1e-6) {
            let info = &eq::info()[eq::OUTPUT];
            params[eq::OUTPUT] = gain.clamp(info.min, info.max);
            if (params[eq::OUTPUT] - gain).abs() > 1e-3 {
                notes.push(format!(
                    "master gain {gain:+.2} dB clamped to {:+.2} dB (our Output range)",
                    params[eq::OUTPUT]
                ));
            }
        }
        Some(Decoded {
            params,
            master_gain_db,
            bands_on: on_count,
            notes,
        })
    }
}


/// A stock plug-in whose saved state was decoded into our equivalent.
#[derive(Clone, Debug, PartialEq)]
pub enum StockPlugin {
    /// ChromaVerb → Colour Verb: the engine's parameters with the proven settings applied.
    ColourVerb([f32; MAX_FX_PARAMS]),
    /// SilverVerb → Silk Verb.
    SilkVerb([f32; MAX_FX_PARAMS]),
    /// Logic Flanger → our Flanger.
    Flanger([f32; MAX_FX_PARAMS]),
    /// Logic Channel EQ → our twelve-band Channel EQ: Logic's eight bands on our first eight,
    /// our four spare bands off, and everything that did not fit in [`channel_eq::Decoded`].
    ChannelEq(channel_eq::Decoded),
    /// Logic Arpeggiator → our Arpeggiator MIDI effect (the state is read; no index is proven,
    /// so the settings stay at our defaults).
    Arpeggiator(Box<crate::midi_fx::ArpSettings>),
    /// Logic DeEsser 2 → our De-esser. No state index is proven yet, so the unit is mapped by
    /// name and starts at our defaults (a working de-esser in place of an unmatched plug-in).
    DeEsser([f32; MAX_FX_PARAMS]),
    /// Logic Stereo Spread (Spreader) → our Spreader, mapped by name like the DeEsser.
    Spreader([f32; MAX_FX_PARAMS]),
}

impl StockPlugin {
    /// The audio effect kind, or `None` for the Arpeggiator (a MIDI effect, so it goes into the
    /// track's MIDI FX chain, not the audio insert rack).
    pub fn kind(&self) -> Option<FxKind> {
        match self {
            Self::ColourVerb(_) => Some(FxKind::ColourVerb),
            Self::SilkVerb(_) => Some(FxKind::SilkVerb),
            Self::Flanger(_) => Some(FxKind::Flanger),
            Self::ChannelEq(_) => Some(FxKind::ChannelEq),
            Self::Arpeggiator(_) => None,
            Self::DeEsser(_) => Some(FxKind::DeEsser),
            Self::Spreader(_) => Some(FxKind::Spreader),
        }
    }

    /// The audio effect's parameters (`None` for the Arpeggiator).
    pub fn params(&self) -> Option<[f32; MAX_FX_PARAMS]> {
        match self {
            Self::ColourVerb(p) | Self::SilkVerb(p) | Self::Flanger(p) => Some(*p),
            Self::ChannelEq(state) => Some(state.params),
            Self::Arpeggiator(_) => None,
            Self::DeEsser(p) => Some(*p),
            Self::Spreader(p) => Some(*p),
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

impl StockPlugin {
    /// The units mapped by name alone (no proven state indices).
    fn by_name(name: &str) -> Option<Self> {
        match name {
            "deesser" | "de-esser" | "deesser 2" | "de-esser 2" | "de esser 2" | "deesser2" => {
                Some(Self::DeEsser(FxKind::DeEsser.defaults()))
            }
            "spreader" | "stereo spread" | "stereo spreader" => {
                Some(Self::Spreader(FxKind::Spreader.defaults()))
            }
            _ => None,
        }
    }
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
        let name = name.trim().to_ascii_lowercase();
        // Two units are mapped by name alone: they are ones we can replace, and no index of
        // their saved state is proven, so there is nothing the state would add today.
        if let Some(plugin) = StockPlugin::by_name(&name) {
            return Some(Self {
                plugin,
                parameter_count: 0,
            });
        }
        let values = preset_values(state)?;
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
            // Logic's Channel EQ: eight bands, four floats each from index 2; the master gain
            // is index 33 (see [`channel_eq`] for the evidence).
            "channel eq" | "eq" => StockPlugin::ChannelEq(channel_eq::decode(&values)?),
            // The saved Arpeggiator state equals the factory default in all 65 floats, so no
            // index is proven. The state is still read and the unit is carried into the track's
            // MIDI FX chain with our default settings.
            "arpeggiator" => {
                StockPlugin::Arpeggiator(Box::new(crate::midi_fx::ArpSettings::default()))
            }
            // DeEsser 2: no index of its saved state is proven, so the unit is mapped by name
            // and starts at our defaults — a working de-esser where Logic's was unmatched.
            "deesser" | "de-esser" | "deesser 2" | "de-esser 2" | "de esser 2" | "deesser2" => {
                StockPlugin::DeEsser(FxKind::DeEsser.defaults())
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
            StockPlugin::DeEsser(p) => format!(
                "DeEsser 2 → De-esser: our defaults (frequency {:.0} Hz, depth {:.0} dB, \
                 threshold {:.0} dB); no state index is proven yet",
                p[prowave_engine::deesser::idx::FREQUENCY],
                p[prowave_engine::deesser::idx::DEPTH],
                p[prowave_engine::deesser::idx::THRESHOLD]
            ),
            StockPlugin::Spreader(p) => format!(
                "Stereo Spread → Spreader: our defaults (split {:.0} Hz, width {:.0} %); no \
                 state index is proven yet",
                p[prowave_engine::spreader::idx::FREQ],
                p[prowave_engine::spreader::idx::WIDTH]
            ),
            StockPlugin::ChannelEq(state) => {
                let mut line = format!(
                    "Channel EQ → Channel EQ: {} of 8 bands on; our 4 spare bands off",
                    state.bands_on
                );
                for note in &state.notes {
                    line.push_str("; ");
                    line.push_str(note);
                }
                line
            }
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

    /// An untouched Logic Channel EQ state, 51 floats: the shape `test 3.logicx` and the
    /// reference converter's channel-strip presets carry (band 1 = low cut 20 Hz, band 2 = low
    /// shelf 75 Hz, four bells, high shelf 7500 Hz off, high cut 20000 Hz).
    fn channel_eq_default_state() -> Vec<f32> {
        vec![
            0.0, 0.0, // 0-1: not decoded
            20.0, 2.0, 0.71, 1.0, // band 1 low cut
            75.0, 0.0, 1.0, 1.0, // band 2 low shelf
            100.0, 0.0, 0.6, 1.0, // band 3 bell
            250.0, 0.0, 0.3, 1.0, // band 4 bell
            1040.0, 0.0, 0.41, 1.0, // band 5 bell
            2500.0, 0.0, 0.2, 1.0, // band 6 bell
            7500.0, 0.0, 1.0, 0.0, // band 7 high shelf, off
            20000.0, 4.0, 0.71, 0.0, // band 8 high cut (on/off not located)
            1.0, 12.2, 0.0, 2.0, 0.0, 2.0, 0.0, 10.0, // 34-41: unproven tail
            1.0, -1.0, 0.0, 1.0, 0.0, 1.0, 30.0, 0.0, 60.0, // 42-50: unproven tail
        ]
    }

    /// The eight Logic bands land on our first eight in the layout the real states show: band 1
    /// low cut, band 2 low shelf, bands 3-6 bells, band 7 high shelf (off), band 8 high cut. Our
    /// four spare bands are left off.
    #[test]
    fn channel_eq_eight_bands_are_carried_into_our_eq() {
        use prowave_engine::eq;
        let state = StockState::decode("Channel EQ", &preset(&channel_eq_default_state()))
            .expect("decoded");
        let StockPlugin::ChannelEq(decoded) = &state.plugin else {
            panic!("not a Channel EQ: {:?}", state.plugin);
        };
        let p = decoded.params;
        let at = |band: usize, field: usize| p[eq::index(band, field)];
        // Band 1: low cut 20 Hz, 12 dB/oct (stored 2 x 6), Q 0.71, on.
        assert_eq!(at(0, eq::field::TYPE), 3.0);
        assert_eq!(at(0, eq::field::FREQ), 20.0);
        assert_eq!(at(0, eq::field::SLOPE), 12.0);
        assert_eq!(at(0, eq::field::Q), 0.71);
        assert_eq!(at(0, eq::field::ON), 1.0);
        // Band 2: low shelf 75 Hz on.
        assert_eq!(at(1, eq::field::TYPE), 1.0);
        assert_eq!(at(1, eq::field::FREQ), 75.0);
        assert_eq!(at(1, eq::field::ON), 1.0);
        // Bands 3-6: bells at 100 / 250 / 1040 / 2500 Hz.
        for (band, frequency) in [(2, 100.0), (3, 250.0), (4, 1040.0), (5, 2500.0)] {
            assert_eq!(at(band, eq::field::TYPE), 0.0, "band {}", band + 1);
            assert_eq!(at(band, eq::field::FREQ), frequency, "band {}", band + 1);
            assert_eq!(at(band, eq::field::ON), 1.0, "band {}", band + 1);
        }
        // Band 7: high shelf 7500 Hz, off in Logic's default.
        assert_eq!(at(6, eq::field::TYPE), 2.0);
        assert_eq!(at(6, eq::field::FREQ), 7500.0);
        assert_eq!(at(6, eq::field::ON), 0.0);
        // Band 8: high cut found (20000 Hz), but not applied: its on/off index is unproven.
        assert_eq!(at(7, eq::field::TYPE), 4.0);
        assert_eq!(at(7, eq::field::FREQ), 20_000.0);
        assert_eq!(at(7, eq::field::ON), 0.0);
        // Our four spare bands are off, not hidden defaults.
        for band in 8..eq::BANDS {
            assert_eq!(at(band, eq::field::ON), 0.0, "spare band {}", band + 1);
        }
        assert_eq!(decoded.bands_on, 6);
        assert_eq!(state.plugin.kind(), Some(FxKind::ChannelEq));
        assert_eq!(state.parameter_count, 51);
        assert!(state.describe().contains("Channel EQ → Channel EQ"), "{}", state.describe());
    }

    /// A real moved band from `test 3.logicx` (insert 3): 226 Hz / -2.0 dB on band 4 and
    /// 2620 Hz / +1.9 dB on band 5, with the low cut at 68.5 Hz. The decoded EQ must carry them
    /// and must not shift them into another band.
    #[test]
    fn channel_eq_a_saved_move_lands_on_the_same_band() {
        use prowave_engine::eq;
        let mut values = channel_eq_default_state();
        values[2] = 68.5;
        values[3] = 2.0;
        values[4] = 0.71;
        values[14] = 226.0;
        values[15] = -2.0;
        values[18] = 2620.0;
        values[19] = 1.9;
        let decoded = channel_eq::decode(&values).expect("decoded");
        assert_eq!(decoded.params[eq::index(0, eq::field::FREQ)], 68.5);
        assert_eq!(decoded.params[eq::index(3, eq::field::FREQ)], 226.0);
        assert_eq!(decoded.params[eq::index(3, eq::field::GAIN)], -2.0);
        assert_eq!(decoded.params[eq::index(4, eq::field::FREQ)], 2620.0);
        assert_eq!(decoded.params[eq::index(4, eq::field::GAIN)], 1.9);
    }

    /// Logic's Master Gain is applied to our Output trim (index 33 is the master gain, proven by
    /// the CAP-L10 automation capture), and a high cut at a real frequency is applied with a
    /// note (its on/off slot is unproven).
    #[test]
    fn channel_eq_master_gain_is_the_output_trim_and_high_cut_is_applied() {
        use prowave_engine::eq;
        let mut values = channel_eq_default_state();
        values[33] = 4.3; // Master Gain +4.3 dB (the CAP-L10 capture)
        values[30] = 605.0; // a real high cut at 605 Hz
        let decoded = channel_eq::decode(&values).expect("decoded");
        assert_eq!(decoded.master_gain_db, Some(4.3));
        assert_eq!(
            decoded.params[eq::OUTPUT],
            4.3,
            "the master gain is carried as Output: {:?}",
            decoded.notes
        );
        assert_eq!(decoded.params[eq::index(7, eq::field::FREQ)], 605.0);
        assert_eq!(
            decoded.params[eq::index(7, eq::field::ON)],
            1.0,
            "a high cut below the 20 kHz default is a cut the user set: applied"
        );
        assert!(
            !decoded.notes.iter().any(|n| n.contains("master gain")),
            "it is applied, not reported missing: {:?}",
            decoded.notes
        );
        assert!(
            decoded
                .notes
                .iter()
                .any(|n| n.contains("high cut at 605 Hz applied")),
            "{:?}",
            decoded.notes
        );
        // The default 20 kHz high cut filters nothing and stays off, with no note.
        let mut untouched = channel_eq_default_state();
        untouched[30] = 20_000.0;
        let decoded = channel_eq::decode(&untouched).expect("decoded");
        assert_eq!(decoded.params[eq::index(7, eq::field::ON)], 0.0);
        assert!(!decoded.notes.iter().any(|n| n.contains("high cut")));
    }

    /// Logic's DeEsser 2 becomes our De-esser, by name, with working defaults: the unit that
    /// used to arrive unmatched now arrives as an insert that does something.
    #[test]
    fn deesser_2_becomes_our_de_esser() {
        let state = StockState::from_insert(&insert(
            "DeEsser 2",
            Some(preset(&channel_eq_default_state())),
        ))
        .expect("mapped");
        assert_eq!(state.plugin.kind(), Some(prowave_engine::FxKind::DeEsser));
        let params = state.plugin.params().expect("parameters");
        assert!(params[prowave_engine::deesser::idx::DEPTH] > 0.0);
        assert!(state.describe().contains("DeEsser 2 → De-esser"), "{}", state.describe());
    }

    /// Logic's Stereo Spread becomes our Spreader by name, with working defaults.
    #[test]
    fn stereo_spread_becomes_our_spreader() {
        let state = StockState::from_insert(&insert(
            "Stereo Spread",
            Some(preset(&channel_eq_default_state())),
        ))
        .expect("mapped");
        assert_eq!(state.plugin.kind(), Some(prowave_engine::FxKind::Spreader));
        let params = state.plugin.params().expect("parameters");
        assert!(params[prowave_engine::spreader::idx::WIDTH] > 0.0);
        assert!(state.describe().contains("Spreader"), "{}", state.describe());
    }

    /// Through the insert path the importer actually takes: a Channel EQ insert arrives as our
    /// Channel EQ with the saved band frequencies, not a default unit.
    #[test]
    fn channel_eq_is_applied_through_the_insert_path() {
        use prowave_engine::eq;
        let state = StockState::from_insert(&insert(
            "Channel EQ",
            Some(preset(&channel_eq_default_state())),
        ))
        .expect("decoded");
        let params = state.plugin.params().expect("an audio effect");
        assert_eq!(params[eq::index(1, eq::field::FREQ)], 75.0);
        assert_eq!(state.plugin.kind(), Some(FxKind::ChannelEq));
    }

    /// A state too short to hold the first band is refused, so the importer keeps the default
    /// Channel EQ by name instead of pretending to have settings.
    #[test]
    fn channel_eq_a_truncated_state_is_refused() {
        assert_eq!(StockState::decode("Channel EQ", &preset(&[0.0, 0.0])), None);
        assert_eq!(StockState::decode("Channel EQ", b"not a preset"), None);
    }    #[test]
    fn another_plug_in_or_a_broken_envelope_is_ignored() {
        assert_eq!(StockState::decode("Compressor", &preset(&[1.0; 10])), None);
        assert_eq!(StockState::decode("ChromaVerb", b"not a preset"), None);
    }
}
