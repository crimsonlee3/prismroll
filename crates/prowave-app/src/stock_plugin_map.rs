//! The Logic stock plug-in → Pro Wave mapping contract, as data.
//!
//! This is the **single place** a later session looks when it asks "which of our parameters does
//! this Logic control become, and what do we lose?". It covers the phase items this team owns:
//! Channel EQ, the Compressor's seven circuit types, and the Vintage Console / Graphic / Tube
//! EQ collection. The value ranges and conversion formulas behind each row are in
//! `claude/ANALOG-LOGIC-CONVERSION.md`; this table is the target side of that contract.
//!
//! ## Why a Rust constant, not a JSON or Markdown file
//!
//! Every target is an engine parameter that has to exist: `(FxKind, ParamInfo::name)`. As a Rust
//! constant the contract is checked by the compiler and by
//! [`tests::every_target_names_a_real_parameter`] against `FxKind::params()` — a renamed,
//! moved or removed engine parameter fails `cargo test`, and a typo in a kind fails to compile.
//! The Channel EQ indices are read from the same constants the decoder uses
//! ([`crate::stock_plugin_state::channel_eq`]), so the table and the importer cannot drift.
//! A data file would need its own schema and checker and could silently disagree with the
//! engine; a Markdown table cannot be tested at all.
//!
//! ## How to read a row
//!
//! * `logic` — the Logic control (the name `CAPTURE-X2B.md` saves a preset with, where one
//!   exists).
//! * `target` — our parameter, by the engine's `ParamInfo::name`; `None` for a lost control.
//! * `index` — the float index in Logic's saved state, when one is known. `None` means the X2B
//!   capture has not pinned it yet; the capture's `control -> index` table fills it in.
//! * `status` — [`Status::Proven`] (a real Logic state moved that index and the value names the
//!   control), [`Status::Unproven`] (the mapping is known but the index is not proven, or only
//!   the untouched default locates it), [`Status::Lost`] (Logic has it; we cannot express it).
//! * `note` — the unit/curve/range or the reason it is lost. These notes are what the Import
//!   Report prints, so they are user-facing prose, not just comments.
//!
//! ## What is proven today
//!
//! Only the Channel EQ state indices are proven (from `test 3.logicx` and the reference
//! converter's channel-strip presets plus the CAP-L10 automation capture; see
//! [`crate::stock_plugin_state::channel_eq`]). Every Compressor and vintage-EQ state index is
//! unproven — the capture Tier B/C presets (`X2B 01 type-*`, `X2B 02 threshold`, …) are what
//! turns `Unproven` into `Proven`. The Channel EQ's master gain is proven at index 33 but lost:
//! our Channel EQ has no output-gain parameter.
#![allow(dead_code)] // The importer applies decoded indices; this table is the contract + tests.

use prowave_engine::FxKind;

/// How sure the mapping is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// A real Logic state moved this index (or the automation capture proved it), and the
    /// value identifies the control. The importer may apply it.
    Proven,
    /// The mapping is known but the save index is not proven yet (the X2B capture fills it
    /// in). The importer does not apply it.
    Unproven,
    /// Logic has the control; our unit cannot express it. Always reported, never dropped
    /// silently.
    Lost,
}

/// Which kind of loss a control is, for the report wording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The engine has no parameter for it (yet).
    NoParameter,
    /// A second unit would be needed (e.g. Logic's MEQ section).
    NoUnit,
    /// The value is folded into another control.
    Folded,
    /// The control is a Logic-only setting with no equivalent.
    NoEquivalent,
}

/// One Logic control → one Pro Wave parameter.
#[derive(Clone, Copy, Debug)]
pub struct ParamMap {
    /// The Logic control's name.
    pub logic: &'static str,
    /// Our parameter, by `ParamInfo::name`; `None` when the control is lost.
    pub target: Option<&'static str>,
    /// The float index in Logic's saved state, when one is known.
    pub index: Option<usize>,
    /// Whether the index is proven, unproven, or the control is lost.
    pub status: Status,
    /// The unit/curve/range, or why it is lost.
    pub note: &'static str,
}

/// One Logic stock unit → one Pro Wave effect.
#[derive(Clone, Copy, Debug)]
pub struct UnitMap {
    /// The Logic plug-in name as it appears in the insert.
    pub logic: &'static str,
    /// The Pro Wave effect the importer creates (`None` for a table with no single target).
    pub kind: Option<FxKind>,
    /// The controls of this unit, in Logic's window order.
    pub params: &'static [ParamMap],
}

/// One Logic Compressor circuit type → the Pro Wave unit that carries it.
#[derive(Clone, Copy, Debug)]
pub struct CircuitMap {
    /// The Logic circuit type (the Compressor's Type menu).
    pub logic: &'static str,
    /// The Pro Wave effect the importer loads for it.
    pub kind: FxKind,
    /// How the analog unit's faceplate drives the same values.
    pub note: &'static str,
}

const fn mapped(
    logic: &'static str,
    target: &'static str,
    index: Option<usize>,
    status: Status,
    note: &'static str,
) -> ParamMap {
    ParamMap {
        logic,
        target: Some(target),
        index,
        status,
        note,
    }
}

const fn unproven(logic: &'static str, target: &'static str, note: &'static str) -> ParamMap {
    mapped(logic, target, None, Status::Unproven, note)
}

const fn lost(logic: &'static str, note: &'static str) -> ParamMap {
    ParamMap {
        logic,
        target: None,
        index: None,
        status: Status::Lost,
        note,
    }
}

// ---------------------------------------------------------------------------------------------
// Channel EQ
// ---------------------------------------------------------------------------------------------

/// Logic's Channel EQ: eight bands, four floats each from state index 2 (`freq`, `gain`/`slope`,
/// `Q`, `on`), then the Master Gain at 33. Proven indices are proven by a real save moving them;
/// the notes say what the evidence was. The decoder in
/// [`crate::stock_plugin_state::channel_eq`] applies the eight bands, leaves the high cut off
/// until its on/off slot is proven, and reports the master gain.
pub const CHANNEL_EQ: UnitMap = UnitMap {
    logic: "Channel EQ",
    kind: Some(FxKind::ChannelEq),
    params: &[
        // Band 1: Low Cut.
        mapped(
            "Low Cut Frequency",
            "Band 1 Freq (Hz)",
            Some(2),
            Status::Proven,
            "state moved 20 Hz → 31.8/216/68.5/42.2 Hz across saves",
        ),
        mapped(
            "Low Cut Slope",
            "Band 1 Slope (dB/oct)",
            Some(3),
            Status::Proven,
            "stored 2 (12 dB/oct default) → 3, 8; value x 6 = 12/18/48 dB/oct",
        ),
        mapped(
            "Low Cut Q",
            "Band 1 Q",
            Some(4),
            Status::Proven,
            "0.71 → 2.8 in a real save",
        ),
        mapped(
            "Low Cut On/Off",
            "Band 1 On",
            Some(5),
            Status::Unproven,
            "always 1 in the evidence",
        ),
        // Band 2: Low Shelf.
        mapped(
            "Band 2 Frequency",
            "Band 2 Freq (Hz)",
            Some(6),
            Status::Unproven,
            "75 Hz untouched default only; no capture has moved it",
        ),
        unproven("Band 2 Gain", "Band 2 Gain (dB)", "no capture has moved it"),
        unproven("Band 2 Q", "Band 2 Q", "1.0 in every save seen"),
        unproven("Band 2 On/Off", "Band 2 On", "always 1 in the evidence"),
        // Band 3: parametric.
        mapped(
            "Band 3 Frequency",
            "Band 3 Freq (Hz)",
            Some(10),
            Status::Unproven,
            "100 Hz untouched default only",
        ),
        mapped(
            "Band 3 Gain",
            "Band 3 Gain (dB)",
            Some(11),
            Status::Proven,
            "+6 dB capture moved exactly index 11",
        ),
        unproven("Band 3 Q", "Band 3 Q", "0.6 in every save seen"),
        unproven("Band 3 On/Off", "Band 3 On", "always 1 in the evidence"),
        // Band 4: parametric.
        mapped(
            "Band 4 Frequency",
            "Band 4 Freq (Hz)",
            Some(14),
            Status::Proven,
            "250 Hz → 226 Hz in a real save",
        ),
        mapped(
            "Band 4 Gain",
            "Band 4 Gain (dB)",
            Some(15),
            Status::Proven,
            "0 → -2.0/-3.1 dB in real saves",
        ),
        mapped(
            "Band 4 Q",
            "Band 4 Q",
            Some(16),
            Status::Proven,
            "0.3 → 1.7 in a real save",
        ),
        unproven("Band 4 On/Off", "Band 4 On", "always 1 in the evidence"),
        // Band 5: parametric.
        mapped(
            "Band 5 Frequency",
            "Band 5 Freq (Hz)",
            Some(18),
            Status::Proven,
            "1040 Hz → 830/2620 Hz in real saves",
        ),
        mapped(
            "Band 5 Gain",
            "Band 5 Gain (dB)",
            Some(19),
            Status::Proven,
            "0 → 1.7/1.9 dB in real saves",
        ),
        mapped(
            "Band 5 Q",
            "Band 5 Q",
            Some(20),
            Status::Proven,
            "0.41 → 0.54 in a real save",
        ),
        unproven("Band 5 On/Off", "Band 5 On", "always 1 in the evidence"),
        // Band 6: parametric.
        mapped(
            "Band 6 Frequency",
            "Band 6 Freq (Hz)",
            Some(22),
            Status::Proven,
            "2500 Hz → 2280 Hz in a real save",
        ),
        mapped(
            "Band 6 Gain",
            "Band 6 Gain (dB)",
            Some(23),
            Status::Proven,
            "0 → -1.9 dB in a real save",
        ),
        mapped(
            "Band 6 Q",
            "Band 6 Q",
            Some(24),
            Status::Proven,
            "0.2 → 1.4 in a real save",
        ),
        unproven("Band 6 On/Off", "Band 6 On", "always 1 in the evidence"),
        // Band 7: High Shelf.
        mapped(
            "Band 7 Frequency",
            "Band 7 Freq (Hz)",
            Some(26),
            Status::Proven,
            "7500 Hz → 5000 Hz in a real save",
        ),
        mapped(
            "Band 7 Gain",
            "Band 7 Gain (dB)",
            Some(27),
            Status::Proven,
            "0 → 4.0 dB in a real save",
        ),
        unproven("Band 7 Q", "Band 7 Q", "1.0 in every save seen"),
        mapped(
            "Band 7 On/Off",
            "Band 7 On",
            Some(29),
            Status::Proven,
            "0 → 1 in a real save (the high shelf can be enabled)",
        ),
        // Band 8: High Cut.
        mapped(
            "High Cut Frequency",
            "Band 8 Freq (Hz)",
            Some(30),
            Status::Proven,
            "20000 Hz → 605 Hz in a real save",
        ),
        mapped(
            "High Cut Slope",
            "Band 8 Slope (dB/oct)",
            Some(31),
            Status::Unproven,
            "stored 4 (24 dB/oct by x 6); no capture has moved it",
        ),
        unproven("High Cut Q", "Band 8 Q", "0.71 in every save seen"),
        ParamMap {
            logic: "High Cut On/Off",
            target: Some("Band 8 On"),
            index: None,
            status: Status::Unproven,
            // Index 33 is the master gain, so the high cut's on/off is not the band's fourth
            // float. 34 is the candidate. Until a capture proves it, the importer leaves the
            // high cut off and reports a non-default one.
            note: "on/off slot not located (33 is the master gain; 34 is the candidate) - \
                   the importer leaves the high cut off and reports it",
        },
        // The output stage.
        ParamMap {
            logic: "Master Gain",
            target: None,
            index: Some(33),
            status: Status::Lost,
            note: "proven at index 33 by the CAP-L10 automation capture (+4.3 dB); our Channel \
                   EQ has no output-gain parameter",
        },
    ],
};

// ---------------------------------------------------------------------------------------------
// Compressor: the seven circuit types
// ---------------------------------------------------------------------------------------------

/// The seven Compressor circuit types and the Pro Wave unit each one becomes. Four load a
/// modelled analog unit; the other three stay on our stock Compressor with the matching style.
pub const COMPRESSOR_CIRCUITS: [CircuitMap; 7] = [
    CircuitMap {
        logic: "Platinum Digital",
        kind: FxKind::Compressor,
        note: "stock Compressor, Clean behaviour (the circuit type is the model)",
    },
    CircuitMap {
        logic: "Studio VCA",
        kind: FxKind::Compressor,
        note: "stock Compressor, Studio VCA behaviour",
    },
    CircuitMap {
        logic: "Studio FET",
        kind: FxKind::Compressor,
        note: "stock Compressor, Studio FET behaviour",
    },
    CircuitMap {
        logic: "Classic VCA",
        kind: FxKind::ClassicVca,
        note: "the dbx-160-style unit; knee becomes OverEasy, no attack/release",
    },
    CircuitMap {
        logic: "Vintage VCA",
        kind: FxKind::BusVca,
        note: "the SSL-bus-style unit; stepped ratio/attack/release, 100 Hz side-chain HP",
    },
    CircuitMap {
        logic: "Vintage FET",
        kind: FxKind::Fet76,
        note: "the 1176-style unit; fixed threshold, Input/Output carry the level",
    },
    CircuitMap {
        logic: "Vintage Opto",
        kind: FxKind::Opto2a,
        note: "the LA-2A-style unit; Peak Reduction is the threshold, Gain the make-up",
    },
];

/// The Compressor controls our **stock** Compressor carries (Platinum Digital, Studio VCA and
/// Studio FET). Ranges differ from Logic's, so every row notes the clamp.
pub const COMPRESSOR_STOCK: UnitMap = UnitMap {
    logic: "Compressor (Platinum Digital / Studio VCA / Studio FET)",
    kind: Some(FxKind::Compressor),
    params: &[
        unproven(
            "Threshold",
            "Threshold",
            "Logic -50..0 dB; ours -60..0 dB (clamped)",
        ),
        unproven("Ratio", "Ratio", "Logic 1..30; ours 1..20 (clamped)"),
        unproven("Attack", "Attack", "Logic 0..200 ms; ours 0.1..100 ms (clamped)"),
        unproven(
            "Release",
            "Release",
            "Logic 5 ms..5 s; ours 10..1000 ms (clamped)",
        ),
        unproven(
            "Make Up",
            "Make-up",
            "Logic -20..+50 dB; ours 0..24 dB (negative make-up clamped, reported)",
        ),
        mapped(
            "Auto Gain",
            "Auto Gain",
            None,
            Status::Unproven,
            "Logic Off / 0 dB / -12 dB; ours is on/off, so the 0 vs -12 choice is lost",
        ),
        lost("Knee", "our Compressor has no Knee parameter yet"),
        lost("Auto Release", "our Compressor has no Auto Release parameter yet"),
        lost("Input Gain", "our Compressor has no input-gain parameter yet"),
        lost(
            "Limiter",
            "our Compressor has no limiter; the importer inserts a Limiter after the unit and \
             reports it",
        ),
        lost("Limiter Threshold", "no limiter in our Compressor"),
        lost("Distortion", "our Compressor has no output-stage distortion choice"),
        lost("Mix", "our Compressor has no dry/wet mix parameter yet"),
        lost("Output Gain", "our Compressor has no separate output trim"),
        lost("Side Chain Detection (Max/Sum)", "our Compressor has no stereo-link choice"),
        lost(
            "Side Chain Filter",
            "our Compressor has no side-chain EQ yet",
        ),
        lost("External Side Chain", "our Compressor has no side-chain input yet"),
    ],
};

/// Vintage FET → FET 76 (`ANALOG-LOGIC-CONVERSION.md` table 1b).
pub const FET76: UnitMap = UnitMap {
    logic: "Compressor (Vintage FET)",
    kind: Some(FxKind::Fet76),
    params: &[
        unproven("Input Gain", "Input", "dB → INPUT gain dB"),
        unproven("Make Up / Output", "Output", "dB → OUTPUT dB"),
        unproven(
            "Ratio",
            "Ratio",
            "steps 4/8/12/20/All; the five buttons, nearest step",
        ),
        unproven(
            "Attack",
            "Attack",
            "dial 1..7, 0.8 ms..0.02 ms, log mapping",
        ),
        unproven(
            "Release",
            "Release",
            "dial 1..7, 1.1 s..50 ms, log mapping",
        ),
        ParamMap {
            logic: "Threshold",
            target: None,
            index: None,
            status: Status::Lost,
            note: "fixed threshold on the FET; the importer folds the difference into \
                   Input/Output and reports it",
        },
        lost("Knee", "the FET has no knee control"),
        lost("Auto Release", "the FET has no auto release"),
        lost("Auto Gain", "no auto gain on the analog unit"),
        lost("Limiter", "no limiter on the analog unit"),
        lost("Limiter Threshold", "no limiter on the analog unit"),
        lost("Distortion", "no output-stage distortion choice"),
        lost("Mix", "the round-3 hidden MIX is not an engine parameter yet"),
        lost("Output Gain", "only one output stage (Make Up / Output already uses it)"),
        lost("Side Chain Detection", "no stereo-link choice"),
        lost("Side Chain Filter", "no side-chain EQ"),
        lost("External Side Chain", "no side-chain input"),
    ],
};

/// Vintage Opto → Opto 2A (table 1c).
pub const OPTO2A: UnitMap = UnitMap {
    logic: "Compressor (Vintage Opto)",
    kind: Some(FxKind::Opto2a),
    params: &[
        unproven(
            "Threshold",
            "Peak Reduction",
            "Peak Reduction = 100 x (0 - threshold) / 50, clamped 0..100",
        ),
        unproven(
            "Ratio",
            "Mode",
            "<= 4 is Compress, > 4 is Limit",
        ),
        unproven(
            "Make Up",
            "Gain",
            "Gain 0..100 = 0..+40 dB, linear in dB (x 2.5)",
        ),
        lost("Attack", "the opto cell sets its own attack (10 ms)"),
        lost(
            "Release",
            "the opto cell sets its own two-stage release (60 ms, then 1..15 s)",
        ),
        lost("Knee", "the opto cell has no knee"),
        lost("Auto Release", "the opto cell's release is the cell's own"),
        lost("Auto Gain", "no auto gain"),
        lost("Input Gain", "no separate input gain on the unit"),
        lost("Limiter", "no limiter"),
        lost("Limiter Threshold", "no limiter"),
        lost("Distortion", "no distortion choice"),
        lost("Mix", "the round-3 hidden MIX is not an engine parameter yet"),
        lost("Output Gain", "only one gain stage (Make Up already uses it)"),
        lost("Side Chain Detection", "no stereo-link choice"),
        lost("Side Chain HS Filter", "the R37 high-shelf emphasis is not modelled yet"),
        lost("External Side Chain", "no side-chain input"),
    ],
};

/// Vintage VCA → Bus VCA (table 1d).
pub const BUS_VCA: UnitMap = UnitMap {
    logic: "Compressor (Vintage VCA)",
    kind: Some(FxKind::BusVca),
    params: &[
        unproven(
            "Threshold",
            "Threshold",
            "dBFS + 20 → faceplate 0..40, clamped, reported",
        ),
        unproven("Ratio", "Ratio", "2/4/10 stepped; nearest"),
        unproven("Attack", "Attack", "0.1/.3/1/3/10/30 ms stepped; nearest"),
        unproven(
            "Release",
            "Release",
            "0.1/.3/.6/1.2 s or Auto stepped; nearest",
        ),
        unproven("Make Up", "Make-up", "0..+15 dB; clamp and report"),
        mapped(
            "Auto Release",
            "Release",
            None,
            Status::Unproven,
            "the A position is Release value 4",
        ),
        unproven(
            "Side Chain HP Filter",
            "SC HPF",
            "Logic's HP on at 100 Hz → the fixed 100 Hz side-chain HP on/off",
        ),
        lost("Knee", "the bus VCA has no knee control"),
        lost("Auto Gain", "no auto gain"),
        lost("Input Gain", "no separate input gain"),
        lost("Limiter", "no limiter"),
        lost("Limiter Threshold", "no limiter"),
        lost("Distortion", "no distortion choice"),
        lost("Mix", "no dry/wet mix parameter yet"),
        lost("Output Gain", "one make-up gain only"),
        lost("Side Chain Detection", "no stereo-link choice"),
        lost("Side Chain Filter (other types)", "only the HP filter maps"),
        lost("External Side Chain", "no side-chain input"),
    ],
};

/// Classic VCA → Classic VCA (table 1e).
pub const CLASSIC_VCA: UnitMap = UnitMap {
    logic: "Compressor (Classic VCA)",
    kind: Some(FxKind::ClassicVca),
    params: &[
        unproven("Threshold", "Threshold", "dB → dB"),
        unproven(
            "Ratio",
            "Compression",
            "ratio → ratio; >= 30 becomes infinity (our top)",
        ),
        unproven("Knee", "OverEasy", "knee > 0.5 → OverEasy on"),
        unproven("Make Up", "Output", "Output Gain ±20 dB; clamp and report"),
        lost("Attack", "program-dependent on the dbx 160"),
        lost("Release", "program-dependent on the dbx 160"),
        lost("Auto Release", "program-dependent on the dbx 160"),
        lost("Auto Gain", "no auto gain"),
        lost("Input Gain", "no separate input gain"),
        lost("Limiter", "no limiter"),
        lost("Limiter Threshold", "no limiter"),
        lost("Distortion", "no distortion choice"),
        lost("Mix", "no dry/wet mix parameter yet"),
        lost("Output Gain", "Make Up / Output already use the one output stage"),
        lost("Side Chain Detection", "no stereo-link choice"),
        lost("Side Chain Filter", "no side-chain EQ"),
        lost("External Side Chain", "no side-chain input"),
    ],
};

// ---------------------------------------------------------------------------------------------
// The Vintage EQ collection
// ---------------------------------------------------------------------------------------------

/// Vintage Console EQ → Console 73 (table 2a).
pub const CONSOLE_EQ: UnitMap = UnitMap {
    logic: "Vintage Console EQ",
    kind: Some(FxKind::ConsoleEq),
    params: &[
        unproven(
            "Output › Drive",
            "Input",
            "Logic 0..11 dial → our -20..+20 dB Input; curve not measured",
        ),
        unproven(
            "Low Cut",
            "High Pass",
            "50/80/160/300 Hz steps → our 0..4 selector (with off)",
        ),
        unproven("Low Frequency", "Low Freq", "35/60/110/220 Hz stepped"),
        unproven("Low Shape", "Low Shape", "shelf / peak selector"),
        unproven("Low Gain", "Low Gain", "±16 dB (Logic and ours)"),
        unproven(
            "Mid Frequency",
            "Mid Freq",
            "0.36/0.7/1.6/3.2/4.8/7.2 kHz stepped",
        ),
        unproven("Mid Gain", "Mid Gain", "±18 dB (Logic and ours)"),
        unproven("High Gain", "High Gain", "±16 dB; shelf fixed at 12 kHz"),
        unproven("Phase", "Phase", "Natural / Linear"),
        unproven("Volume", "Output", "dB → our Output"),
        unproven("IN", "EQ In", "the unit's EQ in/out"),
        lost(
            "Output Model (Smooth / Punchy / Silky)",
            "our Console EQ has no output-model parameter yet",
        ),
    ],
};

/// Vintage Graphic EQ → Graphic 560 (table 2b).
pub const GRAPHIC_EQ: UnitMap = UnitMap {
    logic: "Vintage Graphic EQ",
    kind: Some(FxKind::GraphicEq),
    params: &[
        unproven("Band 31 Hz", "31 Hz", "±12 dB"),
        unproven("Band 63 Hz", "63 Hz", "±12 dB"),
        unproven("Band 125 Hz", "125 Hz", "±12 dB"),
        unproven("Band 250 Hz", "250 Hz", "±12 dB"),
        unproven("Band 500 Hz", "500 Hz", "±12 dB"),
        unproven("Band 1 kHz", "1 kHz", "±12 dB"),
        unproven("Band 2 kHz", "2 kHz", "±12 dB"),
        unproven("Band 4 kHz", "4 kHz", "±12 dB"),
        unproven("Band 8 kHz", "8 kHz", "±12 dB"),
        unproven("Band 16 kHz", "16 kHz", "±12 dB"),
        unproven("IN", "In", "the unit's in/out"),
        lost("Tune", "our Graphic EQ has no Tune parameter yet"),
        lost("Drive", "our Graphic EQ has no Drive parameter yet"),
        lost("Output Model", "our Graphic EQ has no output-model parameter yet"),
        lost("Phase", "our Graphic EQ has no phase parameter yet"),
        lost("Volume", "our Graphic EQ has no output-gain parameter yet"),
    ],
};

/// Vintage Tube EQ → Tube EQP (table 2c). Logic's MEQ-5 half of the same plug-in has no unit
/// here yet, so all of it is lost and reported; the EQP half maps one-to-one.
pub const TUBE_EQ: UnitMap = UnitMap {
    logic: "Vintage Tube EQ",
    kind: Some(FxKind::PultEq),
    params: &[
        unproven("Low Frequency", "Low Freq", "20/30/60/100 Hz stepped"),
        unproven("Low Boost", "Low Boost", "0..10 dial"),
        unproven("Low Atten", "Low Atten", "0..10 dial"),
        unproven("High Frequency", "High Freq", "1..16 kHz stepped"),
        unproven("High Boost", "High Boost", "0..10 dial"),
        unproven("High Bandwidth", "Bandwidth", "0..10 dial"),
        unproven("High Atten Select", "Atten Freq", "5/10/20 kHz stepped"),
        unproven("High Atten", "High Atten", "0..10 dial"),
        unproven("Drive", "Drive", "0..10 dial"),
        unproven("Volume", "Output", "dB → our Output"),
        unproven("IN", "Input", "the EQP section's in/out"),
        lost(
            "Output Model (Silky / Punchy)",
            "our Tube EQ's Mode is a stereo mode selector, not Logic's output model",
        ),
        lost("Phase (Natural / Linear)", "our Tube EQ has no phase parameter"),
        lost(
            "MEQ section (IN, low peak, dip, high peak)",
            "there is no Tube MEQ unit or parameter in the engine yet; the importer reports \
             the MEQ section by name",
        ),
    ],
};

/// Every unit table in the contract, in the order a session should read them.
pub static UNITS: &[UnitMap] = &[
    CHANNEL_EQ,
    COMPRESSOR_STOCK,
    FET76,
    OPTO2A,
    BUS_VCA,
    CLASSIC_VCA,
    CONSOLE_EQ,
    GRAPHIC_EQ,
    TUBE_EQ,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_target_names_a_real_engine_parameter() {
        for unit in UNITS {
            let kind = unit
                .kind
                .unwrap_or_else(|| panic!("{} has no FxKind", unit.logic));
            for row in unit.params {
                match row.target {
                    Some(target) => assert!(
                        kind.params().iter().any(|info| info.name == target),
                        "{} / {}: target {target:?} is not a parameter of {}",
                        unit.logic,
                        row.logic,
                        kind.name()
                    ),
                    None => assert_eq!(
                        row.status,
                        Status::Lost,
                        "{} / {}: no target but not marked Lost",
                        unit.logic,
                        row.logic
                    ),
                }
                if row.status == Status::Lost {
                    assert!(
                        !row.note.is_empty(),
                        "{} / {}: lost without a reason",
                        unit.logic,
                        row.logic
                    );
                }
                if let Some(index) = row.index {
                    assert!(
                        index < 128,
                        "{} / {}: implausible state index {index}",
                        unit.logic,
                        row.logic
                    );
                }
            }
        }
    }

    #[test]
    fn the_compressor_has_seven_circuit_types() {
        assert_eq!(COMPRESSOR_CIRCUITS.len(), 7);
        for circuit in COMPRESSOR_CIRCUITS {
            assert!(
                FxKind::ALL.contains(&circuit.kind),
                "{} → {:?} is not an FxKind",
                circuit.logic,
                circuit.kind
            );
            assert!(!circuit.note.is_empty());
        }
        // Four types load an analog unit; the other three stay on the stock Compressor.
        let analog = COMPRESSOR_CIRCUITS
            .iter()
            .filter(|c| c.kind != FxKind::Compressor)
            .count();
        assert_eq!(analog, 4);
    }

    /// The Channel EQ rows and the decoder read the same constants; this test is the link that
    /// stops the table and `stock_plugin_state.rs` from drifting apart.
    #[test]
    fn channel_eq_indices_are_the_decoders_indices() {
        use crate::stock_plugin_state::channel_eq as ceq;
        let row = |name: &str| {
            CHANNEL_EQ
                .params
                .iter()
                .find(|r| r.logic == name)
                .unwrap_or_else(|| panic!("no row {name}"))
        };
        assert_eq!(row("Low Cut Frequency").index, Some(ceq::freq(0)));
        assert_eq!(row("Low Cut Slope").index, Some(ceq::gain_or_slope(0)));
        assert_eq!(row("Low Cut Q").index, Some(ceq::q(0)));
        assert_eq!(row("Low Cut On/Off").index, ceq::on(0));
        assert_eq!(row("Band 2 Frequency").index, Some(ceq::freq(1)));
        assert_eq!(row("Band 7 On/Off").index, ceq::on(6));
        assert_eq!(row("High Cut Frequency").index, Some(ceq::freq(7)));
        assert_eq!(row("High Cut On/Off").index, None);
        assert_eq!(row("Master Gain").index, Some(ceq::MASTER_GAIN));
        // Master Gain is proven but cannot be expressed: no target, marked Lost.
        assert_eq!(row("Master Gain").target, None);
        assert_eq!(row("Master Gain").status, Status::Lost);
        // Every band row's target names our same-numbered band.
        for band in 1..=7 {
            let name = match band {
                1 => "Low Cut Frequency".to_string(),
                _ => format!("Band {band} Frequency"),
            };
            let target = row(&name).target.unwrap();
            assert!(
                target.starts_with(&format!("Band {band} ")),
                "{name} targets {target}"
            );
        }
    }

    #[test]
    fn the_table_covers_the_units_the_phase_owns() {
        for name in [
            "Channel EQ",
            "Vintage Console EQ",
            "Vintage Graphic EQ",
            "Vintage Tube EQ",
        ] {
            assert!(
                UNITS.iter().any(|unit| unit.logic == name),
                "missing unit {name}"
            );
        }
        // The four analog compressor units are represented by name.
        let names: Vec<&str> = UNITS.iter().map(|u| u.logic).collect();
        for name in [
            "Compressor (Vintage FET)",
            "Compressor (Vintage Opto)",
            "Compressor (Vintage VCA)",
            "Compressor (Classic VCA)",
        ] {
            assert!(names.contains(&name), "missing {name}: {names:?}");
        }
    }
}
