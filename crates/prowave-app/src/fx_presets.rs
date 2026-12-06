//! Presets and A/B/C/D snapshots for the stock plug-in windows.
//!
//! Two kinds of preset:
//!
//! * **Factory presets** are data in this file ([`factory_presets`]): a small, curated set per
//!   [`FxKind`] that Logic's own library would have (Channel EQ "Vocal · Air and Body",
//!   Compressor "Drum Punch", Limiter "Master -1 dB"…). They cannot be overwritten or deleted.
//! * **User presets** are one small JSON file per preset under
//!   `<config folder>/prowave/fx-presets/` (the folder [`crate::recent_files::config_dir`]
//!   names). A preset name is validated before it becomes a file name, and the file name is
//!   built only from ASCII letters, digits, `_`, `-`, spaces and a hash of the display name, so
//!   a name such as `../../evil` is refused rather than written outside the folder.
//!
//! The plug-in window also has four snapshots per insert (Logic's A/B/C/D). Those are not
//! presets: they live in memory here, keyed by the strip and the insert slot the window already
//! knows (`(track, slot)`; [`crate::mixer::MASTER_STRIP`] is the Stereo Out strip). The project
//! file keeps the chosen preset name, the four snapshots and which one is active, so reopening
//! a project brings the window back as it was (see `crate::project_io`).
//!
//! The window wires this module as:
//!
//! * preset field: [`list`], [`load`], [`save`], [`delete`], [`rename`], [`next`], [`previous`],
//!   then [`set_preset_name`];
//! * A/B/C/D buttons: [`ab_active`], [`ab_store`], [`ab_switch`], [`ab_copy`], [`ab_params`].
// The consumers are the plug-in windows (`fx_ui.rs`) and the project loader; the window half of
// the seam lands with that file, so not every entry point has a caller in a build without it.
#![allow(dead_code)]
use prowave_engine::{FxKind, MAX_FX_PARAMS};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// How many snapshots an insert keeps: A, B, C and D.
pub const SNAPSHOT_COUNT: usize = 4;
/// Longest preset name accepted (Logic's field has room for about this much text).
pub const MAX_PRESET_NAME: usize = 64;
/// Folder under the app's config folder that holds the user presets.
pub const PRESET_DIR: &str = "fx-presets";
/// Largest user-preset file read (the files are a handful of numbers each).
const MAX_PRESET_BYTES: u64 = 64 << 10;

/// A preset's display name, and whether it is a factory one (which cannot be deleted or
/// overwritten) or a user one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetName {
    pub name: String,
    pub factory: bool,
}

impl PresetName {
    pub fn is_factory(&self) -> bool {
        self.factory
    }

    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Display for PresetName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// What [`load`] returns: the effect kind the preset belongs to and its parameter values in the
/// effect's own units (dB, Hz, ms, 0..1), clamped to the kind's ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsertParams {
    pub kind: FxKind,
    pub params: [f32; MAX_FX_PARAMS],
}

/// Why a preset operation was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetError {
    /// The name is empty, too long, or could name a path instead of a preset.
    BadName,
    /// A factory preset cannot be overwritten, renamed or deleted.
    Factory,
    /// A user preset with the new name already exists (rename does not overwrite it).
    Exists,
    /// No config folder is known, so there is nowhere to keep user presets.
    NoConfigDir,
    /// The preset file could not be read or written.
    Io(String),
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadName => f.write_str("invalid preset name"),
            Self::Factory => f.write_str("factory presets cannot be changed"),
            Self::Exists => f.write_str("a preset with that name already exists"),
            Self::NoConfigDir => f.write_str("no config folder for user presets"),
            Self::Io(e) => write!(f, "preset file error: {e}"),
        }
    }
}

impl std::error::Error for PresetError {}

// ---------------------------------------------------------------------------------------------
// Factory presets: data in code, one small set per effect.
// ---------------------------------------------------------------------------------------------

/// One factory preset: its name and the parameters it sets, as `(index, value)` overrides of
/// the kind's defaults. Storing overrides rather than full arrays keeps the data readable and
/// means a default the effect gains later is inherited by every preset that did not touch it.
struct FactoryPreset {
    name: &'static str,
    values: &'static [(usize, f32)],
}

const EQ_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal · Air and Body",
        values: &[(0, -2.0), (1, 1.5), (2, 2_500.0), (3, 1.0), (4, 3.0)],
    },
    FactoryPreset {
        name: "Drum Bus",
        values: &[(0, 2.5), (1, -2.0), (2, 400.0), (3, 1.4), (4, 1.5)],
    },
    FactoryPreset {
        name: "Acoustic Guitar",
        values: &[(0, -1.0), (1, 2.0), (2, 3_200.0), (3, 1.2), (4, 1.5)],
    },
    FactoryPreset {
        name: "Podcast Voice",
        values: &[(0, -4.0), (1, 2.5), (2, 1_800.0), (3, 0.8), (4, 2.0)],
    },
];

const COMP_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal Level",
        values: &[(0, -24.0), (1, 3.0), (2, 8.0), (3, 140.0), (4, 4.0)],
    },
    FactoryPreset {
        name: "Drum Punch",
        values: &[(0, -18.0), (1, 5.0), (2, 20.0), (3, 80.0), (4, 3.0)],
    },
    FactoryPreset {
        name: "Bass Control",
        values: &[(0, -22.0), (1, 4.0), (2, 15.0), (3, 150.0), (4, 3.0)],
    },
    FactoryPreset {
        name: "Mix Glue",
        values: &[(0, -14.0), (1, 2.0), (2, 30.0), (3, 250.0), (4, 1.5)],
    },
];

const MULTICOMP_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Master Glue",
        values: &[
            (0, -20.0),
            (1, 2.0),
            (2, 1.0),
            (4, -20.0),
            (5, 2.0),
            (6, 0.5),
            (8, -18.0),
            (9, 2.0),
            (10, 0.5),
            (11, 25.0),
            (12, 250.0),
        ],
    },
    FactoryPreset {
        name: "Drum Bus",
        values: &[
            (0, -18.0),
            (1, 4.0),
            (2, 2.0),
            (4, -20.0),
            (5, 3.0),
            (6, 1.0),
            (8, -22.0),
            (9, 3.0),
            (10, 1.0),
            (11, 15.0),
            (12, 120.0),
        ],
    },
    FactoryPreset {
        name: "Vocal Balance",
        values: &[
            (0, -24.0),
            (1, 3.0),
            (2, 1.0),
            (4, -20.0),
            (5, 3.5),
            (6, 2.0),
            (8, -24.0),
            (9, 2.0),
            (10, 0.0),
            (11, 8.0),
            (12, 140.0),
        ],
    },
];

const REVERB_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Small Room",
        values: &[
            (0, 8.0),
            (1, 0.8),
            (2, 40.0),
            (6, -6.0),
            (7, -12.0),
            (11, 0.8),
            (13, 12.0),
        ],
    },
    FactoryPreset {
        name: "Vocal Plate",
        values: &[
            (0, 25.0),
            (1, 2.4),
            (2, 70.0),
            (6, -9.0),
            (7, -12.0),
            (11, 2.4),
        ],
    },
    FactoryPreset {
        name: "Hall",
        values: &[
            (0, 25.0),
            (1, 4.5),
            (2, 100.0),
            (6, -12.5),
            (7, -7.0),
            (11, 4.5),
        ],
    },
    FactoryPreset {
        name: "Ambient Cloud",
        values: &[
            (0, 50.0),
            (1, 8.0),
            (2, 150.0),
            (6, -18.0),
            (7, -9.0),
            (11, 8.0),
            (16, 1.0),
        ],
    },
    FactoryPreset {
        name: "Reverse Swell",
        values: &[
            (0, 15.0),
            (1, 3.5),
            (2, 80.0),
            (6, -14.0),
            (7, -10.0),
            (11, 3.5),
            (15, 1.0),
        ],
    },
];

const DELAY_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Quarter Note",
        values: &[(0, 500.0), (1, 0.35), (2, 6_000.0), (3, 0.0), (4, 0.28)],
    },
    FactoryPreset {
        name: "Slapback",
        values: &[(0, 90.0), (1, 0.12), (2, 4_500.0), (4, 0.22)],
    },
    FactoryPreset {
        name: "Dub Echo",
        values: &[(0, 750.0), (1, 0.6), (2, 2_500.0), (3, 1.0), (4, 0.4)],
    },
    FactoryPreset {
        name: "Ping-Pong 1/8",
        values: &[(0, 250.0), (1, 0.4), (2, 7_000.0), (3, 1.0), (4, 0.3)],
    },
];

const CHORUS_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Lush",
        values: &[(0, 0.45), (1, 5.0), (2, 0.5)],
    },
    FactoryPreset {
        name: "Subtle Width",
        values: &[(0, 0.3), (1, 1.5), (2, 0.3)],
    },
    FactoryPreset {
        name: "Ensemble",
        values: &[(0, 1.2), (1, 4.0), (2, 0.55)],
    },
];

const PHASER_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Slow Sweep",
        values: &[(0, 0.12), (1, 0.8), (2, 0.45), (3, 0.5)],
    },
    FactoryPreset {
        name: "Jet Flange",
        values: &[(0, 0.3), (1, 0.95), (2, 0.75), (3, 0.5)],
    },
    FactoryPreset {
        name: "Gentle Movement",
        values: &[(0, 0.25), (1, 0.4), (2, 0.2), (3, 0.35)],
    },
];

const DRIVE_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Warm Drive",
        values: &[(0, 5.0), (1, 7_000.0), (2, -2.0), (3, 0.6)],
    },
    FactoryPreset {
        name: "Crunch",
        values: &[(0, 14.0), (1, 6_000.0), (2, -4.0), (3, 0.8)],
    },
    FactoryPreset {
        name: "Fuzz Edge",
        values: &[(0, 28.0), (1, 5_000.0), (2, -6.0), (3, 0.9)],
    },
];

const FILTER_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Low-Pass 800 Hz",
        values: &[(0, 800.0), (1, 1.2), (2, 0.0)],
    },
    FactoryPreset {
        name: "High-Pass 120 Hz",
        values: &[(0, 120.0), (1, 0.8), (2, 1.0)],
    },
    FactoryPreset {
        name: "Resonant Sweep",
        values: &[(0, 2_500.0), (1, 6.0), (2, 0.0)],
    },
];

const GATE_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Tight Drums",
        values: &[(0, -40.0), (1, -80.0), (2, 0.3), (3, 20.0), (4, 80.0)],
    },
    FactoryPreset {
        name: "Vocal Cleanup",
        values: &[(0, -55.0), (1, -60.0), (2, 2.0), (3, 80.0), (4, 200.0)],
    },
];

const LIMITER_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Master -1 dB",
        values: &[(0, 4.0), (1, -1.0), (2, 80.0)],
    },
    FactoryPreset {
        name: "Master -0.3 dB",
        values: &[(0, 3.0), (1, -0.3), (2, 100.0)],
    },
    FactoryPreset {
        name: "Loud Master",
        values: &[(0, 8.0), (1, -0.1), (2, 50.0)],
    },
];

const MULTIEQ_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Smiley",
        values: &[
            (0, 60.0),
            (1, 3.0),
            (5, 800.0),
            (6, -2.0),
            (11, 6_000.0),
            (12, 2.0),
            (14, 12_000.0),
            (15, 4.0),
        ],
    },
    FactoryPreset {
        name: "Vocal Presence",
        values: &[
            (0, 100.0),
            (1, -2.0),
            (2, 250.0),
            (3, -1.0),
            (5, 3_000.0),
            (6, 2.0),
            (9, 5_500.0),
            (12, 1.5),
            (14, 10_000.0),
            (15, 1.0),
        ],
    },
    FactoryPreset {
        name: "Drum Tilt",
        values: &[
            (0, 80.0),
            (1, 2.0),
            (5, 3_000.0),
            (6, 1.0),
            (9, 8_000.0),
            (12, -1.0),
            (14, 12_000.0),
            (15, -2.0),
        ],
    },
];

const AMP_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Clean Combo",
        values: &[
            (0, 0.0),
            (1, 8.0),
            (2, 1.0),
            (3, 0.0),
            (4, 1.0),
            (5, 5.0),
            (6, -6.0),
            (7, 0.0),
            (8, 0.5),
        ],
    },
    FactoryPreset {
        name: "British Crunch",
        values: &[
            (0, 2.0),
            (1, 18.0),
            (2, 0.0),
            (3, -1.0),
            (4, 2.0),
            (5, 6.0),
            (6, -8.0),
            (7, 1.0),
            (8, 0.5),
        ],
    },
    FactoryPreset {
        name: "Plexi Lead",
        values: &[
            (0, 3.0),
            (1, 26.0),
            (2, -1.0),
            (3, 1.0),
            (4, 3.0),
            (5, 7.0),
            (6, -9.0),
            (7, 1.0),
            (8, 0.4),
        ],
    },
    FactoryPreset {
        name: "Bass Amp",
        values: &[
            (0, 4.0),
            (1, 10.0),
            (2, 3.0),
            (3, -2.0),
            (4, 0.0),
            (5, 3.0),
            (6, -6.0),
            (7, 2.0),
            (8, 0.5),
        ],
    },
];

const PULT_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal Air",
        values: &[
            (0, 1.0),
            (1, 0.0),
            (3, 0.0),
            (4, 0.0),
            (5, 4.0),
            (6, 4.0),
            (7, 6.0),
            (8, 0.0),
            (9, 1.0),
            (10, 2.0),
            (11, 0.0),
        ],
    },
    FactoryPreset {
        name: "Bass Warmth",
        values: &[
            (0, 1.0),
            (1, 1.0),
            (2, 1.0),
            (3, 5.0),
            (4, 0.0),
            (5, 0.0),
            (6, 3.0),
            (7, 5.0),
            (8, 0.0),
            (9, 0.0),
            (10, 3.0),
            (11, 1.0),
        ],
    },
    FactoryPreset {
        name: "Bus Glue",
        values: &[
            (0, 1.0),
            (1, 0.0),
            (2, 2.0),
            (3, 3.0),
            (4, 1.0),
            (5, 2.0),
            (6, 4.0),
            (7, 5.0),
            (8, 1.0),
            (9, 1.0),
            (10, 4.0),
            (11, -0.5),
        ],
    },
];

const FET_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal Level",
        values: &[(0, 10.0), (1, -4.0), (2, 2.0), (3, 2.0), (4, 0.0)],
    },
    FactoryPreset {
        name: "Drum Punch",
        values: &[(0, 14.0), (1, -6.0), (2, 6.0), (3, 1.0), (4, 0.0)],
    },
    FactoryPreset {
        name: "Bass Control",
        values: &[(0, 12.0), (1, -5.0), (2, 3.0), (3, 0.0), (4, 1.0)],
    },
    FactoryPreset {
        name: "Crush",
        values: &[(0, 22.0), (1, -10.0), (2, 6.0), (3, 6.0), (4, 3.0)],
    },
];

const OPTO_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal Level",
        values: &[(0, 60.0), (1, 62.0), (2, 0.0)],
    },
    FactoryPreset {
        name: "Bass Squeeze",
        values: &[(0, 75.0), (1, 66.0), (2, 0.0)],
    },
    FactoryPreset {
        name: "Limit Ceiling",
        values: &[(0, 85.0), (1, 55.0), (2, 1.0)],
    },
];

const BUS_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Mix Glue",
        values: &[(0, -6.0), (1, 0.0), (2, 4.0), (3, 4.0), (4, 3.0), (5, 0.0)],
    },
    FactoryPreset {
        name: "Drum Bus",
        values: &[(0, -10.0), (1, 1.0), (2, 3.0), (3, 3.0), (4, 4.0), (5, 1.0)],
    },
    FactoryPreset {
        name: "Vocal Bus",
        values: &[(0, -12.0), (1, 0.0), (2, 4.0), (3, 4.0), (4, 2.5), (5, 1.0)],
    },
];

const DBX_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal Level",
        values: &[(0, -22.0), (1, 3.0), (2, 3.0), (3, 1.0), (4, 1.0)],
    },
    FactoryPreset {
        name: "Drum Punch",
        values: &[(0, -18.0), (1, 4.0), (2, 4.0), (3, 0.0), (4, 1.0)],
    },
    FactoryPreset {
        name: "Bass Control",
        values: &[(0, -24.0), (1, 2.5), (2, 5.0), (3, 1.0), (4, 1.0)],
    },
    FactoryPreset {
        name: "Guitar Squeeze",
        values: &[(0, -20.0), (1, 8.0), (2, 6.0), (3, 0.0), (4, 1.0)],
    },
];

const CONSOLE_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Vocal Presence",
        values: &[
            (0, 0.0),
            (1, 2.0),
            (2, 1.5),
            (3, 3.0),
            (4, 2.5),
            (5, 2.0),
            (6, 2.0),
            (7, 1.0),
            (8, 0.0),
            (9, 0.0),
        ],
    },
    FactoryPreset {
        name: "Bass Warmth",
        values: &[
            (0, 2.0),
            (1, 1.0),
            (2, 3.5),
            (3, 1.0),
            (4, -1.5),
            (5, -1.0),
            (6, 1.0),
            (7, 1.0),
            (8, 0.0),
            (9, -1.0),
        ],
    },
    FactoryPreset {
        name: "Drum Punch",
        values: &[
            (0, 4.0),
            (1, 3.0),
            (2, 2.0),
            (3, 4.0),
            (4, 3.0),
            (5, 3.0),
            (6, 3.0),
            (7, 1.0),
            (8, 0.0),
            (9, -1.0),
        ],
    },
];

const GRAPHIC_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Smiley",
        values: &[
            (0, 6.0),
            (1, 5.0),
            (2, 3.0),
            (3, 1.0),
            (4, 0.0),
            (5, -1.0),
            (6, 0.0),
            (7, 2.0),
            (8, 4.0),
            (9, 5.0),
        ],
    },
    FactoryPreset {
        name: "Vocal Air",
        values: &[
            (0, -2.0),
            (1, -1.0),
            (2, 0.0),
            (3, 0.0),
            (4, 1.0),
            (5, 2.0),
            (6, 1.0),
            (7, 2.0),
            (8, 3.0),
            (9, 4.0),
        ],
    },
    FactoryPreset {
        name: "Drum Bus",
        values: &[
            (0, 5.0),
            (1, 3.0),
            (2, 1.0),
            (3, -1.0),
            (4, -2.0),
            (5, 0.0),
            (6, 2.0),
            (7, 3.0),
            (8, 4.0),
            (9, 3.0),
        ],
    },
];

/// Colour Verb's factory set: the board's Large Hall · Velvet (the one the design picture
/// shows), a bright plate and a small dark room. Indices are `verb::colour_idx`.
const COLOUR_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Large Hall · Velvet",
        values: &[
            (0, 2.0),   // Room Type: Concert Hall
            (1, 30.0),  // Attack %
            (2, 70.0),  // Size %
            (3, 65.0),  // Density %
            (4, 40.0),  // Distance %
            (5, 24.0),  // Predelay ms
            (7, 2.4),   // Decay s
            (10, 100.0),// Dry %
            (11, 28.0), // Wet %
            (12, 1.1),  // Damping Low
            (13, 0.7),  // Damping High
            (14, 100.0),// Width %
            (15, 50.0), // Early / Late
            (16, 1.0),  // Mono Maker on
            (17, 120.0),// Mono Maker 120 Hz
            (18, 2.0),  // Quality: High
            (19, 0.6),  // Mod Rate Hz
            (20, 18.0), // Mod Depth %
            (22, 2.0),  // Output EQ: +2 dB at 300 Hz
            (23, -2.5), // -2.5 dB at 900 Hz
            (24, 1.5),  // +1.5 dB at 3 kHz
            (25, -3.0), // -3 dB at 8 kHz
        ],
    },
    FactoryPreset {
        name: "Bright Plate",
        values: &[
            (0, 1.0),   // Chamber
            (1, 8.0),
            (2, 45.0),
            (3, 80.0),
            (4, 10.0),
            (5, 12.0),
            (7, 1.2),
            (10, 100.0),
            (11, 32.0),
            (12, 1.0),
            (13, 1.2),
            (14, 100.0),
            (15, 60.0),
            (16, 0.0),
            (18, 2.0),
            (19, 0.8),
            (20, 25.0),
            (21, 2.0),  // +2 dB at 100 Hz
            (25, 3.0),  // +3 dB at 8 kHz
            (26, 2.0),  // +2 dB at 14 kHz
        ],
    },
    FactoryPreset {
        name: "Small Dark Room",
        values: &[
            (0, 5.0),   // Dark Room
            (1, 0.0),
            (2, 30.0),
            (3, 35.0),
            (4, 55.0),
            (5, 4.0),
            (7, 0.55),
            (10, 100.0),
            (11, 18.0),
            (12, 1.6),  // the lows ring longer
            (13, 0.45), // the top dies early
            (14, 80.0),
            (15, 25.0),
            (16, 1.0),
            (17, 160.0),
            (19, 0.3),
            (20, 10.0),
            (22, -4.0),
            (26, -6.0),
        ],
    },
];

/// Silk Verb's factory set: the board's Smooth Plate, a bright room and a long hall. Indices
/// are `verb::silk_idx`.
const SILK_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Smooth Plate",
        values: &[
            (0, 20.0),   // Predelay ms
            (1, 70.0),   // Reflectivity %
            (2, 60.0),   // Size %
            (3, 80.0),   // Density / Time %
            (4, 80.0),   // Low Cut Hz
            (5, 9000.0), // High Cut Hz
            (6, 1.0),    // Modulation on
            (7, 0.5),    // Rate Hz
            (8, 90.0),   // Phase °
            (9, 30.0),   // Intensity %
            (10, 100.0), // Dry %
            (11, 24.0),  // Wet %
        ],
    },
    FactoryPreset {
        name: "Bright Room",
        values: &[
            (0, 8.0),
            (1, 55.0),
            (2, 35.0),
            (3, 65.0),
            (4, 120.0),
            (5, 14000.0),
            (6, 1.0),
            (7, 0.7),
            (8, 45.0),
            (9, 20.0),
            (10, 100.0),
            (11, 20.0),
        ],
    },
    FactoryPreset {
        name: "Long Hall",
        values: &[
            (0, 30.0),
            (1, 95.0),
            (2, 95.0),
            (3, 100.0),
            (4, 60.0),
            (5, 7000.0),
            (6, 1.0),
            (7, 0.35),
            (8, 120.0),
            (9, 40.0),
            (10, 100.0),
            (11, 30.0),
        ],
    },
];

/// Flanger's factory set, with the proven Logic Rate index mapping (the imported Rate is the
/// Rate control). Indices are `flanger::idx`.
const FLANGER_FACTORY: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Jet Sweep",
        values: &[
            (0, 0.0),
            (1, 0.42),
            (2, 62.0),
            (3, 55.0),
            (4, 50.0),
            (5, 0.0),  // Sine
            (6, 1.4),
            (7, 90.0),
            (8, 20.0),
            (9, 0.0),
            (10, 4.0), // 1/16 when synced
        ],
    },
    FactoryPreset {
        name: "Slow Tape Flange",
        values: &[
            (0, 0.0),
            (1, 0.12),
            (2, 45.0),
            (3, 80.0), // strong feedback, the hollow tape sound
            (4, 45.0),
            (5, 1.0),  // Triangle
            (6, 3.5),
            (7, 30.0),
            (8, 120.0),
            (9, 0.0),
        ],
    },
    FactoryPreset {
        name: "Through-Zero Rush",
        values: &[
            (0, 0.0),
            (1, 0.9),
            (2, 85.0),
            (3, -70.0), // negative feedback inverts the comb
            (4, 55.0),
            (5, 0.0),
            (6, 1.0),
            (7, 180.0),
            (8, 20.0),
            (9, 1.0), // through-zero on
        ],
    },
];

/// The De-esser's factory set: a gentle split, a vocal setting and the hard one for a loud
/// sibilant take. Values are (parameter index, value), as the control names imply.
static DEESSER_FACTORY: [FactoryPreset; 3] = [
    FactoryPreset {
        name: "Gentle",
        values: &[
            (prowave_engine::deesser::idx::FREQUENCY, 7_500.0),
            (prowave_engine::deesser::idx::DEPTH, 6.0),
            (prowave_engine::deesser::idx::THRESHOLD, -26.0),
        ],
    },
    FactoryPreset {
        name: "Vocal",
        values: &[
            (prowave_engine::deesser::idx::FREQUENCY, 6_500.0),
            (prowave_engine::deesser::idx::DEPTH, 9.0),
            (prowave_engine::deesser::idx::THRESHOLD, -24.0),
        ],
    },
    FactoryPreset {
        name: "Hard",
        values: &[
            (prowave_engine::deesser::idx::FREQUENCY, 5_500.0),
            (prowave_engine::deesser::idx::DEPTH, 15.0),
            (prowave_engine::deesser::idx::THRESHOLD, -30.0),
        ],
    },
];

/// Pitch Correction's factory set: natural to hard, and one for tracking.
static PITCH_FACTORY: [FactoryPreset; 4] = [
    FactoryPreset {
        name: "Natural Vocal",
        values: &[
            (prowave_engine::pitch_correct::idx::RESPONSE, 60.0),
            (prowave_engine::pitch_correct::idx::HUMANIZE, 40.0),
            (prowave_engine::pitch_correct::idx::FLEX, 30.0),
        ],
    },
    FactoryPreset {
        name: "Hard Tune",
        values: &[
            (prowave_engine::pitch_correct::idx::RESPONSE, 0.0),
            (prowave_engine::pitch_correct::idx::HUMANIZE, 0.0),
            (prowave_engine::pitch_correct::idx::FLEX, 0.0),
        ],
    },
    FactoryPreset {
        name: "Subtle",
        values: &[
            (prowave_engine::pitch_correct::idx::RESPONSE, 140.0),
            (prowave_engine::pitch_correct::idx::HUMANIZE, 60.0),
            (prowave_engine::pitch_correct::idx::FLEX, 60.0),
        ],
    },
    FactoryPreset {
        name: "Tracking (Low Latency)",
        values: &[
            (prowave_engine::pitch_correct::idx::RESPONSE, 25.0),
            (prowave_engine::pitch_correct::idx::LOW_LATENCY, 1.0),
        ],
    },
];

/// The Spreader's factory set: a gentle widening and the two ends of its use.
static SPREADER_FACTORY: [FactoryPreset; 3] = [
    FactoryPreset {
        name: "Gentle",
        values: &[
            (prowave_engine::spreader::idx::FREQ, 1_500.0),
            (prowave_engine::spreader::idx::WIDTH, 35.0),
        ],
    },
    FactoryPreset {
        name: "Wide Vocal",
        values: &[
            (prowave_engine::spreader::idx::FREQ, 1_200.0),
            (prowave_engine::spreader::idx::WIDTH, 60.0),
        ],
    },
    FactoryPreset {
        name: "Hard Spread",
        values: &[
            (prowave_engine::spreader::idx::FREQ, 900.0),
            (prowave_engine::spreader::idx::WIDTH, 100.0),
        ],
    },
];

/// The factory presets of `kind`, in the order the preset field lists them.
fn factory_presets(kind: FxKind) -> &'static [FactoryPreset] {
    match kind {
        FxKind::ChannelEq => EQ_FACTORY,
        FxKind::Compressor => COMP_FACTORY,
        FxKind::MultiComp => MULTICOMP_FACTORY,
        FxKind::Reverb => REVERB_FACTORY,
        FxKind::Delay => DELAY_FACTORY,
        FxKind::Chorus => CHORUS_FACTORY,
        FxKind::Phaser => PHASER_FACTORY,
        FxKind::Overdrive => DRIVE_FACTORY,
        FxKind::Filter => FILTER_FACTORY,
        FxKind::Gate => GATE_FACTORY,
        FxKind::DeEsser => &DEESSER_FACTORY,
        FxKind::Spreader => &SPREADER_FACTORY,
        FxKind::PitchCorrection => &PITCH_FACTORY,
        FxKind::Limiter => LIMITER_FACTORY,
        FxKind::MultiEq => MULTIEQ_FACTORY,
        FxKind::Amp => AMP_FACTORY,
        FxKind::PultEq => PULT_FACTORY,
        FxKind::Fet76 => FET_FACTORY,
        FxKind::Opto2a => OPTO_FACTORY,
        FxKind::BusVca => BUS_FACTORY,
        FxKind::ClassicVca => DBX_FACTORY,
        FxKind::ConsoleEq => CONSOLE_FACTORY,
        FxKind::GraphicEq => GRAPHIC_FACTORY,
        FxKind::ColourVerb => COLOUR_FACTORY,
        FxKind::SilkVerb => SILK_FACTORY,
        FxKind::Flanger => FLANGER_FACTORY,
        // A hosted plug-in has its own settings and its own preset format; none of ours.
        FxKind::Plugin => &[],
    }
}

/// The pre-twelve-band parameter defaults of an EQ, so the factory data above (written in the
/// old 5-parameter Channel EQ / 16-parameter Multi-Band EQ layout) can be handed to the engine's
/// migration exactly as the old windows wrote it.
fn legacy_eq_defaults(kind: FxKind) -> Option<Vec<f32>> {
    match kind {
        FxKind::ChannelEq => Some(vec![0.0, 0.0, 1_000.0, 1.0, 0.0]),
        FxKind::MultiEq => Some(vec![
            80.0, 0.0, 250.0, 0.0, 1.0, 800.0, 0.0, 1.0, 2_500.0, 0.0, 1.0, 6_000.0, 0.0, 1.0,
            10_000.0, 0.0,
        ]),
        _ => None,
    }
}

/// The parameter array of a factory preset: the kind's defaults with the preset's overrides,
/// clamped to the kind's ranges. Unused slots stay zero, as everywhere else. The EQ presets are
/// written in the old layout and go through the engine's migration, so they sound the same on
/// the twelve-band engine.
fn factory_params(kind: FxKind, preset: &FactoryPreset) -> [f32; MAX_FX_PARAMS] {
    if let Some(mut legacy) = legacy_eq_defaults(kind) {
        for &(index, value) in preset.values {
            if let Some(slot) = legacy.get_mut(index) {
                *slot = value;
            }
        }
        return kind.migrate_params(&legacy);
    }
    let mut params = kind.defaults();
    for &(index, value) in preset.values {
        if let Some(slot) = params.get_mut(index) {
            *slot = value;
        }
    }
    kind.clamp_params(params)
}

// ---------------------------------------------------------------------------------------------
// Preset names and files.
// ---------------------------------------------------------------------------------------------

/// Whether `name` may be a preset name. Names are refused, never repaired, when they could
/// name a path or a hidden file; a refused name is a [`PresetError::BadName`] on save and a
/// `None` from [`load`] (an unknown name never falls back to a default sound).
pub fn is_valid_preset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PRESET_NAME
        && name == name.trim()
        && name != "."
        && name != ".."
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// The file name of the user preset `name` of `kind`: the kind, the name reduced to ASCII
/// letters, digits, `_`, `-` and spaces, and a hash of the exact name so two names that reduce
/// alike never share a file. A refused name never reaches here (see [`is_valid_preset_name`]).
fn preset_file_stem(kind: FxKind, name: &str) -> String {
    let mut stem = String::with_capacity(96);
    for c in kind.name().chars() {
        stem.push(if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '_'
        });
    }
    stem.push_str("--");
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            stem.push(c.to_ascii_lowercase());
        } else if matches!(c, ' ' | '-' | '_') {
            stem.push(c);
        } else {
            stem.push('_');
        }
    }
    stem.push_str(&format!("--{:08x}.json", fnv1a(name.as_bytes())));
    stem
}

/// FNV-1a, so a preset's file name is the same across runs and machines.
fn fnv1a(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c_9dc5u32;
    for byte in bytes {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// The content of one user preset file: which effect it belongs to, its display name and its
/// parameter values. (The app crate has `serde_json` but not `serde`'s derive, so the tiny file
/// is read and written as a JSON value.)
struct PresetFile {
    kind: String,
    name: String,
    params: Vec<f32>,
    /// The file's `version` (1 when it has none).
    version: u32,
}

/// The preset file version where an EQ's dynamics changed to the Pro-Q convention (negative
/// range compresses, the top threshold is Auto). Older EQ presets are migrated when read.
const PRESET_DYNAMICS_VERSION: u32 = 2;

/// Reads and checks one preset file; `None` for anything unreadable, oversized, or not a preset.
fn read_preset(path: &Path) -> Option<PresetFile> {
    let too_big = std::fs::metadata(path)
        .map(|meta| meta.len() > MAX_PRESET_BYTES)
        .unwrap_or(true);
    if too_big {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let kind = value.get("kind")?.as_str()?.to_string();
    let name = value.get("name")?.as_str()?.to_string();
    let params = value
        .get("params")?
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_f64)
        .map(|value| value as f32)
        .take(MAX_FX_PARAMS)
        .collect();
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .map_or(1, |v| v.min(u64::from(u32::MAX)) as u32);
    Some(PresetFile {
        kind,
        name,
        params,
        version,
    })
}

/// The JSON text of one user preset file.
fn preset_json(kind: FxKind, name: &str, params: &[f32]) -> Vec<u8> {
    let value = serde_json::json!({
        "version": PRESET_DYNAMICS_VERSION,
        "kind": kind.name(),
        "name": name,
        "params": params,
    });
    // A value made of a string, a number and an array of numbers always serialises.
    serde_json::to_vec_pretty(&value).unwrap_or_default()
}

/// A saved preset's parameter list, put into the engine's current layout: a preset written with
/// the pre-twelve-band EQ layout (or any other effect's older layout) is migrated, and the
/// result is clamped to the kind's ranges.
fn params_from_values(kind: FxKind, values: &[f32], version: u32) -> [f32; MAX_FX_PARAMS] {
    let mut params = kind.migrate_params(values);
    if version < PRESET_DYNAMICS_VERSION {
        kind.migrate_dynamics(&mut params);
        params = kind.clamp_params(params);
    }
    params
}

/// A folder of user presets. [`new`](Self::new) is the real one in the app's config folder;
/// the tests use a temporary folder, which is why the methods take `&self` instead of reaching
/// for the config folder on every call.
pub struct PresetStore {
    dir: Option<PathBuf>,
}

impl PresetStore {
    /// The user presets in `<config folder>/prowave/fx-presets`.
    pub fn new() -> Self {
        Self {
            dir: crate::recent_files::config_dir().map(|dir| dir.join(PRESET_DIR)),
        }
    }

    /// A store in `dir` (tests).
    #[cfg(test)]
    fn at(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: Some(dir.into()),
        }
    }

    /// The file a saved preset of `kind` and `name` lives in. Refuses a name that could leave
    /// the preset folder.
    fn file_for(&self, kind: FxKind, name: &str) -> Result<PathBuf, PresetError> {
        if !is_valid_preset_name(name) {
            return Err(PresetError::BadName);
        }
        let dir = self.dir.as_ref().ok_or(PresetError::NoConfigDir)?;
        let path = dir.join(preset_file_stem(kind, name));
        // Defence in depth: the stem has no separator, and the result must sit in the folder.
        if path.parent() != Some(dir.as_path()) {
            return Err(PresetError::BadName);
        }
        Ok(path)
    }

    /// The user presets of `kind`: display name and file, sorted by name (case-insensitive).
    fn user_presets(&self, kind: FxKind) -> Vec<(String, PathBuf)> {
        let Some(dir) = &self.dir else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut found: HashMap<String, PathBuf> = HashMap::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(preset) = read_preset(&path) else {
                continue;
            };
            if preset.kind != kind.name() || !is_valid_preset_name(&preset.name) {
                continue;
            }
            found.entry(preset.name).or_insert(path);
        }
        let mut list: Vec<(String, PathBuf)> = found.into_iter().collect();
        list.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        list
    }

    /// Factory presets first (in their curated order), then this kind's user presets A-Z.
    pub fn list(&self, kind: FxKind) -> Vec<PresetName> {
        let mut out: Vec<PresetName> = factory_presets(kind)
            .iter()
            .map(|preset| PresetName {
                name: preset.name.to_string(),
                factory: true,
            })
            .collect();
        for (name, _) in self.user_presets(kind) {
            if out.iter().any(|preset| preset.name == name) {
                continue; // a factory preset of the same name wins
            }
            out.push(PresetName {
                name,
                factory: false,
            });
        }
        out
    }

    /// The settings of `kind`'s preset `name`; `None` when no such preset exists (the caller
    /// must not fall back to a default sound: an unknown name is refused).
    pub fn load(&self, kind: FxKind, name: &str) -> Option<InsertParams> {
        if let Some(preset) = factory_presets(kind).iter().find(|p| p.name == name) {
            return Some(InsertParams {
                kind,
                params: factory_params(kind, preset),
            });
        }
        if !is_valid_preset_name(name) {
            return None;
        }
        let (_, path) = self
            .user_presets(kind)
            .into_iter()
            .find(|(preset, _)| preset == name)?;
        let file = read_preset(&path)?;
        Some(InsertParams {
            kind,
            params: params_from_values(kind, &file.params, file.version),
        })
    }

    /// Saves `params` as `kind`'s user preset `name` (overwriting the user preset of that name).
    /// A factory preset's name is refused, as is a name that could name a path.
    pub fn save(
        &self,
        kind: FxKind,
        name: &str,
        params: [f32; MAX_FX_PARAMS],
    ) -> Result<(), PresetError> {
        if factory_presets(kind)
            .iter()
            .any(|preset| preset.name == name)
        {
            return Err(PresetError::Factory);
        }
        let path = self.file_for(kind, name)?;
        let dir = path.parent().ok_or(PresetError::NoConfigDir)?;
        std::fs::create_dir_all(dir).map_err(|e| PresetError::Io(e.to_string()))?;
        let clamped = kind.clamp_params(params);
        let json = preset_json(kind, name, &clamped[..kind.params().len()]);
        std::fs::write(&path, json).map_err(|e| PresetError::Io(e.to_string()))
    }

    /// Deletes the user preset `kind`/`name`; `Ok(false)` when there is no such user preset.
    /// Factory presets are refused.
    pub fn delete(&self, kind: FxKind, name: &str) -> Result<bool, PresetError> {
        if factory_presets(kind)
            .iter()
            .any(|preset| preset.name == name)
        {
            return Err(PresetError::Factory);
        }
        let Some((_, path)) = self
            .user_presets(kind)
            .into_iter()
            .find(|(preset, _)| preset == name)
        else {
            return Ok(false);
        };
        std::fs::remove_file(&path).map_err(|e| PresetError::Io(e.to_string()))?;
        Ok(true)
    }

    /// Renames the user preset `from` to `to`; `Ok(false)` when `from` does not exist. A factory
    /// preset's name is refused on either side, and an existing user preset `to` is not
    /// overwritten ([`PresetError::Exists`]).
    pub fn rename(&self, kind: FxKind, from: &str, to: &str) -> Result<bool, PresetError> {
        if factory_presets(kind)
            .iter()
            .any(|preset| preset.name == from)
        {
            return Err(PresetError::Factory);
        }
        if !self.user_presets(kind).iter().any(|(name, _)| name == from) {
            return Ok(false);
        }
        if from == to {
            return Ok(true);
        }
        if !is_valid_preset_name(to) {
            return Err(PresetError::BadName);
        }
        if factory_presets(kind).iter().any(|preset| preset.name == to) {
            return Err(PresetError::Factory);
        }
        if self.user_presets(kind).iter().any(|(name, _)| name == to) {
            return Err(PresetError::Exists);
        }
        let Some((_, old_path)) = self
            .user_presets(kind)
            .into_iter()
            .find(|(name, _)| name == from)
        else {
            return Ok(false);
        };
        let file = read_preset(&old_path).ok_or(PresetError::BadName)?;
        let new_path = self.file_for(kind, to)?;
        let dir = new_path.parent().ok_or(PresetError::NoConfigDir)?;
        std::fs::create_dir_all(dir).map_err(|e| PresetError::Io(e.to_string()))?;
        // The renamed file is written in the current version, so its values move with it.
        let params = params_from_values(kind, &file.params, file.version);
        let json = preset_json(kind, to, &params[..kind.params().len()]);
        std::fs::write(&new_path, json).map_err(|e| PresetError::Io(e.to_string()))?;
        std::fs::remove_file(&old_path).map_err(|e| PresetError::Io(e.to_string()))?;
        Ok(true)
    }

    /// The preset after `current`, wrapping from the last to the first. `current` that is not
    /// in the list (or is empty) gives the first preset.
    pub fn next(&self, kind: FxKind, current: &str) -> Option<PresetName> {
        let list = self.list(kind);
        let index = match list.iter().position(|preset| preset.name == current) {
            Some(index) => (index + 1) % list.len(),
            None => 0,
        };
        list.into_iter().nth(index)
    }

    /// The preset before `current`, wrapping from the first to the last.
    pub fn previous(&self, kind: FxKind, current: &str) -> Option<PresetName> {
        let list = self.list(kind);
        let index = match list.iter().position(|preset| preset.name == current) {
            Some(0) => list.len() - 1,
            Some(index) => index - 1,
            None => list.len().checked_sub(1)?,
        };
        list.into_iter().nth(index)
    }
}

impl Default for PresetStore {
    fn default() -> Self {
        Self::new()
    }
}

/// The presets of `kind`: factory first, then the user ones A-Z.
pub fn list(kind: FxKind) -> Vec<PresetName> {
    PresetStore::new().list(kind)
}

/// The settings of `kind`'s preset `name`; `None` when no such preset exists.
pub fn load(kind: FxKind, name: &str) -> Option<InsertParams> {
    PresetStore::new().load(kind, name)
}

/// Saves `params` as `kind`'s user preset `name`.
pub fn save(kind: FxKind, name: &str, params: [f32; MAX_FX_PARAMS]) -> Result<(), PresetError> {
    PresetStore::new().save(kind, name, params)
}

/// Deletes `kind`'s user preset `name`; `Ok(false)` when there is none.
pub fn delete(kind: FxKind, name: &str) -> Result<bool, PresetError> {
    PresetStore::new().delete(kind, name)
}

/// Renames `kind`'s user preset `from` to `to`; `Ok(false)` when `from` does not exist.
pub fn rename(kind: FxKind, from: &str, to: &str) -> Result<bool, PresetError> {
    PresetStore::new().rename(kind, from, to)
}

/// The preset after `current` (wrapping).
pub fn next(kind: FxKind, current: &str) -> Option<PresetName> {
    PresetStore::new().next(kind, current)
}

/// The preset before `current` (wrapping).
pub fn previous(kind: FxKind, current: &str) -> Option<PresetName> {
    PresetStore::new().previous(kind, current)
}

/// The names only, for a combo box that wants `Vec<String>`.
pub fn names(kind: FxKind) -> Vec<String> {
    list(kind).into_iter().map(|preset| preset.name).collect()
}

/// The parameter array only (the `[f32; MAX_FX_PARAMS]` half of [`InsertParams`]).
pub fn load_params(kind: FxKind, name: &str) -> Option<[f32; MAX_FX_PARAMS]> {
    load(kind, name).map(|preset| preset.params)
}

// ---------------------------------------------------------------------------------------------
// Favourites: the preset browser's star, kept between launches
// ---------------------------------------------------------------------------------------------

/// File in the config folder that keeps the starred presets, one `kind:name` line each.
pub const FAVOURITES_FILE: &str = "favourites.txt";

/// `<config folder>/prowave/favourites.txt`, next to the user presets and the recent projects.
fn favourites_file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join(FAVOURITES_FILE))
}

/// Parses a favourites file into `kind → names`. A `#` line is a comment, a blank line or a
/// line that does not name a real plug-in and a valid preset name is skipped, and a repeated
/// star is kept once: a hand-edited or old file can never break the browser.
fn parse_favourites(text: &str) -> HashMap<String, Vec<String>> {
    let mut table: HashMap<String, Vec<String>> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((kind, name)) = line.split_once(':') else {
            continue;
        };
        let Some(kind) = FxKind::ALL
            .iter()
            .copied()
            .find(|known| known.name() == kind.trim())
        else {
            continue;
        };
        let name = name.trim();
        if !is_valid_preset_name(name) {
            continue;
        }
        let list = table.entry(kind.name().to_string()).or_default();
        if !list.iter().any(|known| known == name) {
            list.push(name.to_string());
        }
    }
    table
}

/// The file's text for a favourites table: kinds in the engine's own order, then the order the
/// stars were added in, so the file is stable between saves.
fn favourites_text(table: &HashMap<String, Vec<String>>) -> String {
    let mut text = String::from("# Preset favourites, one plug-in:preset per line.\n");
    for kind in FxKind::ALL {
        if let Some(names) = table.get(kind.name()) {
            for name in names {
                text.push_str(kind.name());
                text.push(':');
                text.push_str(name);
                text.push('\n');
            }
        }
    }
    text
}

/// Writes a whole favourites table, making the config folder if this is the first star.
fn write_favourites(file: &Path, table: &HashMap<String, Vec<String>>) -> Result<(), PresetError> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| PresetError::Io(e.to_string()))?;
    }
    std::fs::write(file, favourites_text(table)).map_err(|e| PresetError::Io(e.to_string()))
}

/// A favourites file. [`new`](Self::new) is the real one in the app's config folder; the tests
/// use a temporary file, which is why the methods take `&self`.
pub struct FavouriteStore {
    file: Option<PathBuf>,
}

impl FavouriteStore {
    /// The favourites in `<config folder>/prowave/favourites.txt`.
    pub fn new() -> Self {
        Self {
            file: favourites_file(),
        }
    }

    /// A store in `file` (tests).
    #[cfg(test)]
    fn at(file: impl Into<PathBuf>) -> Self {
        Self {
            file: Some(file.into()),
        }
    }

    /// The whole table as it is on disk now (`kind → names`).
    pub fn read(&self) -> HashMap<String, Vec<String>> {
        self.file
            .as_deref()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .map(|text| parse_favourites(&text))
            .unwrap_or_default()
    }

    /// The starred presets of `kind`, in the order they were starred.
    pub fn list(&self, kind: FxKind) -> Vec<String> {
        self.read().remove(kind.name()).unwrap_or_default()
    }

    /// Whether `kind`'s preset `name` is starred.
    pub fn contains(&self, kind: FxKind, name: &str) -> bool {
        self.list(kind).iter().any(|known| known == name)
    }

    /// Turns the star for `kind`/`name` on or off, saving the file, and returns the new state.
    /// A preset name that could not be a name at all is refused with [`PresetError::BadName`].
    pub fn toggle(&self, kind: FxKind, name: &str) -> Result<bool, PresetError> {
        if !is_valid_preset_name(name) {
            return Err(PresetError::BadName);
        }
        let mut table = self.read();
        let list = table.entry(kind.name().to_string()).or_default();
        let starred = match list.iter().position(|known| known == name) {
            Some(at) => {
                list.remove(at);
                false
            }
            None => {
                list.push(name.to_string());
                true
            }
        };
        if let Some(file) = &self.file {
            write_favourites(file, &table)?;
        }
        Ok(starred)
    }
}

/// The star's state for the process, read from the file once and written through on every
/// toggle. Tests keep it in the test's thread, so a developer's favourites never affect a run.
#[cfg(not(test))]
fn with_favourites<R>(f: impl FnOnce(&mut HashMap<String, Vec<String>>) -> R) -> R {
    struct State {
        table: HashMap<String, Vec<String>>,
        loaded: bool,
    }
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    let state = STATE.get_or_init(|| {
        Mutex::new(State {
            table: HashMap::new(),
            loaded: false,
        })
    });
    let mut guard = match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if !guard.loaded {
        guard.loaded = true;
        if let Some(file) = favourites_file() {
            if let Ok(text) = std::fs::read_to_string(file) {
                guard.table = parse_favourites(&text);
            }
        }
    }
    f(&mut guard.table)
}

#[cfg(test)]
fn with_favourites<R>(f: impl FnOnce(&mut HashMap<String, Vec<String>>) -> R) -> R {
    use std::cell::RefCell;
    thread_local! {
        static TABLE: RefCell<HashMap<String, Vec<String>>> = RefCell::new(HashMap::new());
    }
    TABLE.with(|table| f(&mut table.borrow_mut()))
}

/// The starred presets of `kind`, from `favourites.txt` (read once per process).
pub fn favourites(kind: FxKind) -> Vec<String> {
    with_favourites(|table| table.get(kind.name()).cloned().unwrap_or_default())
}

/// Whether `kind`'s preset `name` is starred.
pub fn is_favourite(kind: FxKind, name: &str) -> bool {
    with_favourites(|table| {
        table
            .get(kind.name())
            .is_some_and(|names| names.iter().any(|known| known == name))
    })
}

/// Turns the star for `kind`/`name` on or off, saving the file, and returns the new state.
pub fn toggle_favourite(kind: FxKind, name: &str) -> bool {
    if !is_valid_preset_name(name) {
        return false;
    }
    with_favourites(|table| {
        let list = table.entry(kind.name().to_string()).or_default();
        let starred = match list.iter().position(|known| known == name) {
            Some(at) => {
                list.remove(at);
                false
            }
            None => {
                list.push(name.to_string());
                true
            }
        };
        // The write happens here, inside the table's lock, so a toggle is atomic for the
        // browser: no other frame can read half a star.
        #[cfg(not(test))]
        if let Some(file) = favourites_file() {
            if let Err(e) = write_favourites(&file, table) {
                tracing::warn!(
                    "cannot save the preset favourites to {}: {e}",
                    file.display()
                );
            }
        }
        starred
    })
}

// ---------------------------------------------------------------------------------------------
// A/B/C/D snapshots, in memory per insert.
// ---------------------------------------------------------------------------------------------

/// What is remembered for one insert between frames: the preset field's name and the four
/// snapshots with the active one. The window and the project file are the only readers.
#[derive(Clone, Debug, PartialEq)]
pub struct InsertState {
    /// The chosen preset's name (`None`: not a named preset).
    pub preset: Option<String>,
    /// A, B, C, D; `None` is a slot that holds nothing yet.
    pub snapshots: [Option<[f32; MAX_FX_PARAMS]>; SNAPSHOT_COUNT],
    /// 0 = A … 3 = D.
    pub active: usize,
}

impl Default for InsertState {
    fn default() -> Self {
        Self {
            preset: None,
            snapshots: [None; SNAPSHOT_COUNT],
            active: 0,
        }
    }
}

impl InsertState {
    /// The active snapshot, always a valid index.
    pub fn active(&self) -> usize {
        self.active.min(SNAPSHOT_COUNT - 1)
    }

    /// Snapshot `index`, or `None` when it holds nothing.
    pub fn params(&self, index: usize) -> Option<[f32; MAX_FX_PARAMS]> {
        self.snapshots.get(index).copied().flatten()
    }

    /// Keeps snapshot `index` in step with the live settings.
    pub fn store(&mut self, index: usize, params: &[f32; MAX_FX_PARAMS]) {
        if let Some(slot) = self.snapshots.get_mut(index) {
            *slot = Some(*params);
        }
    }

    /// Switches to snapshot `to`, first saving `current` into the snapshot that was active, and
    /// returns the settings the window must show. A slot that was empty becomes `current`
    /// (switching to an empty slot keeps the sound, as in Logic). `None` for an invalid index.
    pub fn switch(
        &mut self,
        to: usize,
        current: &[f32; MAX_FX_PARAMS],
    ) -> Option<[f32; MAX_FX_PARAMS]> {
        if to >= SNAPSHOT_COUNT {
            return None;
        }
        self.store(self.active(), current);
        self.active = to;
        if self.snapshots[to].is_none() {
            self.snapshots[to] = Some(*current);
        }
        self.snapshots[to]
    }

    /// Copies snapshot `from` to `to`, saving `current` into the active snapshot first so a copy
    /// from the active one takes the live settings. Returns false for an invalid pair or an
    /// empty `from` (apart from the active slot, which `current` fills).
    pub fn copy(&mut self, from: usize, to: usize, current: &[f32; MAX_FX_PARAMS]) -> bool {
        if from >= SNAPSHOT_COUNT || to >= SNAPSHOT_COUNT || from == to {
            return false;
        }
        self.store(self.active(), current);
        let Some(source) = self.snapshots[from] else {
            return false;
        };
        self.snapshots[to] = Some(source);
        true
    }
}

/// Every insert's remembered state, by `(track, slot)`.
#[derive(Default)]
struct Registry {
    inserts: HashMap<(usize, usize), InsertState>,
}

fn registry() -> MutexGuard<'static, Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    let registry = REGISTRY.get_or_init(|| Mutex::new(Registry::default()));
    match registry.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Runs `f` on the state of one insert, creating a default state if there was none.
fn with_insert<R>(track: usize, slot: usize, f: impl FnOnce(&mut InsertState) -> R) -> R {
    let mut registry = registry();
    f(registry.inserts.entry((track, slot)).or_default())
}

/// The remembered state of the insert at `slot` of `track` (a copy).
pub fn insert_state(track: usize, slot: usize) -> InsertState {
    let registry = registry();
    registry
        .inserts
        .get(&(track, slot))
        .cloned()
        .unwrap_or_default()
}

/// Puts a state back (the project loader). The active snapshot is held to a valid index; an
/// all-default state is dropped so the table does not grow with every insert ever seen.
pub fn set_insert_state(track: usize, slot: usize, mut state: InsertState) {
    state.active = state.active();
    let mut registry = registry();
    if state == InsertState::default() {
        registry.inserts.remove(&(track, slot));
    } else {
        registry.inserts.insert((track, slot), state);
    }
}

/// Forgets every insert's preset name and snapshots (a new or newly opened project).
pub fn clear() {
    registry().inserts.clear();
}

/// The state to write for an insert, with the live settings put into the active snapshot of the
/// copy (not of the live state), so the project file always has the sound the window shows while
/// saving stays a read: a save must not change what the window is showing.
pub(crate) fn state_for_save(
    track: usize,
    slot: usize,
    current: &[f32; MAX_FX_PARAMS],
) -> InsertState {
    let mut state = insert_state(track, slot);
    state.active = state.active();
    state.store(state.active, current);
    state
}

/// The active snapshot of `track`'s insert `slot` (0 = A).
pub fn ab_active(track: usize, slot: usize) -> usize {
    insert_state(track, slot).active()
}

/// Snapshot `index` of `track`'s insert `slot`, or `None` when it holds nothing.
pub fn ab_params(track: usize, slot: usize, index: usize) -> Option<[f32; MAX_FX_PARAMS]> {
    insert_state(track, slot).params(index)
}

/// Remembers `params` as snapshot `index`.
pub fn ab_store(track: usize, slot: usize, index: usize, params: &[f32; MAX_FX_PARAMS]) {
    with_insert(track, slot, |state| state.store(index, params));
}

/// Switches to snapshot `to`, keeping `current` in the snapshot that was active. Returns the
/// settings to show; the window stores them in the insert.
pub fn ab_switch(
    track: usize,
    slot: usize,
    to: usize,
    current: &[f32; MAX_FX_PARAMS],
) -> Option<[f32; MAX_FX_PARAMS]> {
    with_insert(track, slot, |state| state.switch(to, current))
}

/// Copies snapshot `from` to `to` (the active slot's live settings count as `current`).
pub fn ab_copy(
    track: usize,
    slot: usize,
    from: usize,
    to: usize,
    current: &[f32; MAX_FX_PARAMS],
) -> bool {
    with_insert(track, slot, |state| state.copy(from, to, current))
}

/// The preset name shown for `track`'s insert `slot`.
pub fn preset_name(track: usize, slot: usize) -> Option<String> {
    insert_state(track, slot).preset
}

/// Sets the preset name shown for `track`'s insert `slot`. An invalid name (or `None`) clears
/// it rather than being stored.
pub fn set_preset_name(track: usize, slot: usize, name: Option<&str>) {
    let name = name
        .filter(|name| is_valid_preset_name(name))
        .map(str::to_string);
    with_insert(track, slot, |state| state.preset = name);
}

/// Serialises the tests that touch the process-wide table above (the other tests use local
/// [`InsertState`]s). Shared with `project_io`'s round-trip test.
#[cfg(test)]
pub(crate) fn test_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    match LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn params(value: f32) -> [f32; MAX_FX_PARAMS] {
        let mut params = FxKind::Compressor.defaults();
        params[0] = value;
        params
    }

    #[test]
    fn factory_presets_are_data_and_load_with_the_kinds_own_ranges() {
        let store = PresetStore { dir: None };
        for kind in FxKind::ALL {
            for preset in factory_presets(kind) {
                let loaded = store.load(kind, preset.name).unwrap();
                assert_eq!(loaded.kind, kind);
                assert_eq!(loaded.params, factory_params(kind, preset));
                assert_eq!(loaded.params, kind.clamp_params(loaded.params));
            }
        }
        let names = store.list(FxKind::ChannelEq);
        assert!(names.len() >= 4);
        assert!(names.iter().all(PresetName::is_factory));
        assert_eq!(names[0].name, "Vocal · Air and Body");
        let vocal = store
            .load(FxKind::ChannelEq, "Vocal · Air and Body")
            .unwrap();
        assert_ne!(vocal.params, FxKind::ChannelEq.defaults());
        assert!(
            store.list(FxKind::Plugin).is_empty(),
            "plug-ins have no factory set"
        );
    }

    #[test]
    fn a_user_preset_round_trips_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path().join(PRESET_DIR));
        let mut saved = FxKind::Compressor.defaults();
        saved[0] = -27.0;
        saved[1] = 6.0;
        saved[4] = 5.0;
        store
            .save(FxKind::Compressor, "My Vocal · Tight", saved)
            .unwrap();

        let back = store.load(FxKind::Compressor, "My Vocal · Tight").unwrap();
        assert_eq!(back.kind, FxKind::Compressor);
        assert_eq!(back.params, FxKind::Compressor.clamp_params(saved));

        let names = store.list(FxKind::Compressor);
        let user: Vec<&PresetName> = names.iter().filter(|p| !p.factory).collect();
        assert_eq!(user.len(), 1);
        assert_eq!(user[0].name, "My Vocal · Tight");

        // Saving the same name replaces it rather than adding a second preset.
        saved[0] = -12.0;
        store
            .save(FxKind::Compressor, "My Vocal · Tight", saved)
            .unwrap();
        assert_eq!(store.list(FxKind::Compressor).len(), names.len());
        assert_eq!(
            store
                .load(FxKind::Compressor, "My Vocal · Tight")
                .unwrap()
                .params[0],
            -12.0
        );

        // Rename keeps the settings and moves the file.
        assert!(store
            .rename(FxKind::Compressor, "My Vocal · Tight", "Lead Vocal")
            .unwrap());
        assert!(store.load(FxKind::Compressor, "My Vocal · Tight").is_none());
        assert_eq!(
            store.load(FxKind::Compressor, "Lead Vocal").unwrap().params[0],
            -12.0
        );
        assert!(store.delete(FxKind::Compressor, "Lead Vocal").unwrap());
        assert!(!store.delete(FxKind::Compressor, "Lead Vocal").unwrap());
    }

    #[test]
    fn an_unknown_preset_name_is_refused_rather_than_defaulting() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path());
        assert!(store.load(FxKind::Limiter, "Master -1 dB").is_some());
        assert!(store.load(FxKind::Limiter, "No Such Preset").is_none());
        assert!(store.load(FxKind::Limiter, "").is_none());
        assert!(store.load(FxKind::Limiter, "../Master").is_none());
        // A user preset of another kind is not found either.
        assert!(store
            .save(FxKind::Delay, "My Echo", FxKind::Delay.defaults())
            .is_ok());
        assert!(store.load(FxKind::Limiter, "My Echo").is_none());
        assert!(store.load(FxKind::Delay, "My Echo").is_some());
    }

    #[test]
    fn a_preset_name_cannot_escape_the_preset_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(PRESET_DIR);
        let store = PresetStore::at(&folder);
        for bad in [
            "../../evil",
            "..",
            ".",
            "a/b",
            "a\\b",
            "C:evil",
            ".hidden",
            "two..dots",
            "dots.",
            "trailing ",
            "",
        ] {
            assert!(!is_valid_preset_name(bad), "{bad:?} is not a name");
            assert!(store.file_for(FxKind::Delay, bad).is_err(), "{bad:?}");
            assert!(
                store
                    .save(FxKind::Delay, bad, FxKind::Delay.defaults())
                    .is_err(),
                "{bad:?}"
            );
            assert!(store.load(FxKind::Delay, bad).is_none(), "{bad:?}");
        }
        // Nothing was created anywhere, in particular not above the preset folder.
        assert!(!folder.exists(), "a refused name creates no preset folder");
        assert!(!dir.path().join("evil.json").exists());
        assert!(!dir.path().join("evil").exists());
        // A name with characters a file name cannot hold is written under a clean name and
        // still loads under its display name.
        store
            .save(FxKind::Delay, "Echo · Wide Deep", FxKind::Delay.defaults())
            .unwrap();
        assert!(store.load(FxKind::Delay, "Echo · Wide Deep").is_some());
    }

    #[test]
    fn factory_names_come_first_and_user_presets_follow_alphabetically() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path());
        for name in ["Zebra", "apple", "Mango"] {
            store
                .save(FxKind::Chorus, name, FxKind::Chorus.defaults())
                .unwrap();
        }
        let names = store.list(FxKind::Chorus);
        let factory = factory_presets(FxKind::Chorus).len();
        assert_eq!(factory, 3);
        assert!(names[..factory].iter().all(|p| p.factory));
        let user: Vec<&str> = names[factory..].iter().map(|p| p.as_str()).collect();
        assert_eq!(user, ["apple", "Mango", "Zebra"]);
        assert!(names[factory..].iter().all(|p| !p.factory));
    }

    #[test]
    fn next_and_previous_wrap_through_the_whole_list() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path());
        store
            .save(FxKind::Chorus, "User One", FxKind::Chorus.defaults())
            .unwrap();
        let names = store.list(FxKind::Chorus);
        let first = names.first().unwrap();
        let last = names.last().unwrap();
        assert_eq!(
            store.next(FxKind::Chorus, last.as_str()).unwrap(),
            first.clone()
        );
        assert_eq!(
            store.previous(FxKind::Chorus, first.as_str()).unwrap(),
            last.clone()
        );
        assert_eq!(
            store.next(FxKind::Chorus, "not a preset").unwrap(),
            first.clone()
        );
        assert_eq!(
            store.previous(FxKind::Chorus, "not a preset").unwrap(),
            last.clone()
        );
        assert_eq!(
            store.next(FxKind::Chorus, first.as_str()).unwrap(),
            names[1]
        );
    }

    #[test]
    fn factory_presets_cannot_be_overwritten_deleted_or_shadowed() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path());
        let factory = "Vocal Level";
        assert_eq!(
            store.save(FxKind::Compressor, factory, FxKind::Compressor.defaults()),
            Err(PresetError::Factory)
        );
        assert_eq!(
            store.delete(FxKind::Compressor, factory),
            Err(PresetError::Factory)
        );
        store
            .save(FxKind::Compressor, "Mine", FxKind::Compressor.defaults())
            .unwrap();
        assert_eq!(
            store.rename(FxKind::Compressor, "Mine", factory),
            Err(PresetError::Factory)
        );
        // A user preset cannot silently replace another one on rename.
        store
            .save(FxKind::Compressor, "Other", FxKind::Compressor.defaults())
            .unwrap();
        assert_eq!(
            store.rename(FxKind::Compressor, "Mine", "Other"),
            Err(PresetError::Exists)
        );
    }

    #[test]
    fn a_favourite_is_kept_in_its_file_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FAVOURITES_FILE);
        let store = FavouriteStore::at(file.clone());
        // Stars are per plug-in: the same name on another plug-in is a separate star.
        assert_eq!(store.toggle(FxKind::ChannelEq, "Drum Bus"), Ok(true));
        assert_eq!(store.toggle(FxKind::Compressor, "Drum Punch"), Ok(true));
        assert_eq!(store.toggle(FxKind::Compressor, "Drum Punch"), Ok(false));
        assert_eq!(store.toggle(FxKind::Compressor, "Drum Punch"), Ok(true));
        assert!(store.contains(FxKind::ChannelEq, "Drum Bus"));
        assert!(!store.contains(FxKind::Compressor, "Mix Glue"));
        // A new store reads the same file: the star survives a restart.
        let restarted = FavouriteStore::at(file.clone());
        assert_eq!(
            restarted.list(FxKind::ChannelEq),
            vec!["Drum Bus".to_string()]
        );
        assert_eq!(
            restarted.list(FxKind::Compressor),
            vec!["Drum Punch".to_string()]
        );
        // The file is plain `kind:name` lines, so it can be read and edited by hand.
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("Channel EQ:Drum Bus\n"), "{text}");
        assert!(text.contains("Compressor:Drum Punch\n"), "{text}");
        // Un-starring removes the line again.
        assert_eq!(store.toggle(FxKind::ChannelEq, "Drum Bus"), Ok(false));
        assert!(!store.contains(FxKind::ChannelEq, "Drum Bus"));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("Drum Bus"), "{text}");
        // An invalid name (one that could be a path) is refused, not written.
        assert_eq!(
            store.toggle(FxKind::ChannelEq, "../evil"),
            Err(PresetError::BadName)
        );
        assert!(!dir.path().join("evil").exists());
    }

    #[test]
    fn an_old_layout_eq_preset_is_migrated_to_the_twelve_band_layout() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path());
        // A user preset written by the old (5-parameter) Channel EQ window.
        let legacy = serde_json::json!({
            "version": 1,
            "kind": "Channel EQ",
            "name": "Old Vocal",
            "params": [4.0, -3.5, 600.0, 1.4, 5.0],
        });
        std::fs::write(
            dir.path().join("legacy.json"),
            serde_json::to_vec_pretty(&legacy).unwrap(),
        )
        .unwrap();
        let loaded = store.load(FxKind::ChannelEq, "Old Vocal").unwrap();
        let expected = FxKind::ChannelEq.migrate_params(&[4.0, -3.5, 600.0, 1.4, 5.0]);
        assert_eq!(loaded.params, expected);
        // The old bands map onto real engine bands: low shelf gain, bell gain, high shelf gain.
        use prowave_engine::eq::{self, field};
        assert_eq!(loaded.params[eq::index(0, field::GAIN)], 4.0);
        assert_eq!(loaded.params[eq::index(1, field::GAIN)], -3.5);
        assert_eq!(loaded.params[eq::index(1, field::FREQ)], 600.0);
        assert_eq!(loaded.params[eq::index(2, field::GAIN)], 5.0);
        // The bands the old effect did not have are off, so no flat node clutter appears.
        for band in 3..eq::BANDS {
            assert_eq!(loaded.params[eq::index(band, field::ON)], 0.0);
        }
    }

    #[test]
    fn a_saved_eq_preset_is_written_and_read_in_the_twelve_band_layout() {
        let dir = tempfile::tempdir().unwrap();
        let store = PresetStore::at(dir.path());
        use prowave_engine::eq::{self, field};
        let mut params = FxKind::ChannelEq.defaults();
        params[eq::index(1, field::FREQ)] = 640.0;
        params[eq::index(1, field::GAIN)] = 2.5;
        store.save(FxKind::ChannelEq, "Modern", params).unwrap();
        let loaded = store.load(FxKind::ChannelEq, "Modern").unwrap();
        assert_eq!(loaded.params, FxKind::ChannelEq.clamp_params(params));
        // The file holds every one of the twelve bands' parameters, not a shortened list.
        let file = std::fs::read_to_string(
            dir.path()
                .join(preset_file_stem(FxKind::ChannelEq, "Modern")),
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&file).unwrap();
        assert_eq!(
            value.get("params").and_then(|p| p.as_array()).map(Vec::len),
            Some(eq::PARAMS)
        );
    }

    #[test]
    fn a_hand_edited_favourites_file_is_read_defensively() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FAVOURITES_FILE);
        std::fs::write(
            &file,
            "# my stars\n\nChannel EQ:Drum Bus\nChannel EQ:Drum Bus\n\
             Compressor:Drum Punch\nNo Such Plug-in:Mine\nChannel EQ:../evil\n\
             Channel EQ:  Podcast Voice  \nMalformed line\n",
        )
        .unwrap();
        let store = FavouriteStore::at(file.clone());
        let eq = store.list(FxKind::ChannelEq);
        assert_eq!(eq, vec!["Drum Bus", "Podcast Voice"]);
        assert_eq!(store.list(FxKind::Compressor), vec!["Drum Punch"]);
        assert!(store.list(FxKind::Limiter).is_empty());
        // Reading a missing file is empty, not an error.
        let missing = FavouriteStore::at(dir.path().join("nope").join("favourites.txt"));
        assert!(missing.list(FxKind::ChannelEq).is_empty());
        assert_eq!(missing.toggle(FxKind::ChannelEq, "Drum Bus"), Ok(true));
        assert!(dir.path().join("nope").join(FAVOURITES_FILE).is_file());
    }

    #[test]
    fn the_process_wide_favourites_start_empty_and_toggle_in_memory_under_test() {
        // The tests never touch the developer's `favourites.txt` (see `with_favourites`): the
        // global list is the test thread's own.
        assert!(favourites(FxKind::Delay).is_empty());
        assert!(toggle_favourite(FxKind::Delay, "Dub Echo"));
        assert!(is_favourite(FxKind::Delay, "Dub Echo"));
        assert_eq!(favourites(FxKind::Delay), vec!["Dub Echo".to_string()]);
        assert!(!toggle_favourite(FxKind::Delay, "Dub Echo"));
        assert!(!is_favourite(FxKind::Delay, "Dub Echo"));
    }

    #[test]
    fn a_b_copy_and_switch_keep_the_right_snapshot() {
        let (a, b, c) = (params(-10.0), params(-20.0), params(-30.0));
        let mut state = InsertState::default();
        assert_eq!(state.active(), 0);

        // A holds the first sound; copying A to B gives B the same sound.
        state.store(0, &a);
        assert!(state.copy(0, 1, &a));
        assert_eq!(state.params(1), Some(a));

        // Editing A leaves B alone.
        state.store(0, &b);
        assert_eq!(state.params(1), Some(a));

        // Switching to B saves the live A and recalls B.
        assert_eq!(state.switch(1, &b), Some(a));
        assert_eq!(state.active(), 1);
        assert_eq!(state.params(0), Some(b));
        assert_eq!(state.params(1), Some(a));

        // Switching to an empty C keeps the current sound and fills C.
        assert_eq!(state.switch(2, &c), Some(c));
        assert_eq!(state.active(), 2);
        assert_eq!(state.params(1), Some(c));
        assert_eq!(state.params(2), Some(c));

        // Copying from the active snapshot uses the live settings.
        assert!(state.copy(2, 3, &c));
        assert_eq!(state.params(3), Some(c));
        assert!(!state.copy(9, 0, &c), "invalid snapshot number");
        assert!(!state.copy(0, 0, &c), "a copy onto itself changes nothing");
    }

    #[test]
    fn preset_name_and_snapshots_are_kept_per_insert() {
        let _guard = test_lock();
        clear();
        let (first, second) = (params(-9.0), params(-15.0));
        ab_store(0, 0, 0, &first);
        ab_store(0, 1, 0, &second);
        ab_store(1, 0, 0, &second);
        assert_eq!(ab_params(0, 0, 0), Some(first));
        assert_eq!(ab_params(0, 1, 0), Some(second));
        assert_eq!(ab_params(1, 0, 0), Some(second));
        assert_eq!(ab_params(0, 2, 0), None);

        assert_eq!(
            ab_switch(0, 0, 1, &first),
            Some(first),
            "an empty slot keeps the current sound"
        );
        assert_eq!(ab_active(0, 0), 1);
        assert_eq!(ab_active(0, 1), 0);

        set_preset_name(0, 0, Some("Drum Punch"));
        assert_eq!(preset_name(0, 0).as_deref(), Some("Drum Punch"));
        set_preset_name(0, 0, Some("../nope"));
        assert_eq!(preset_name(0, 0), None, "invalid names are refused");

        clear();
        assert_eq!(insert_state(0, 0), InsertState::default());
    }
}
