//! The shared look of the stock plug-in windows, after the design mockups in
//! `claude/plugin-design/` (the Pro Wave design system).
//!
//! The mockups are the source of truth for geometry and surface values; the numbers here are
//! copied from their CSS/SVG rather than eyeballed:
//!
//! - window 820×520 (dynamics) or 920×560 (EQ, filter, delay, multi-band), radius 12,
//!   background `radial-gradient(120% 70% at 50% 0%, rgba(91,155,255,.10), transparent 60%),
//!   linear-gradient(180deg, #141a26, #07090d)`;
//! - translucent top bar 44 px and bottom bar 34 px, with 14 px backdrop blur (the blur is a GPU
//!   pass the mockups use; egui cannot blur behind a shape, so the fill alpha stands in);
//! - glass panels: `rgba(19,25,35,.66)`, 1 px `rgba(255,255,255,.08)`, radius 16, and a 1 px
//!   inner top highlight;
//! - knobs: 80 px in the simple windows (76 in the component sheet, 66 in the EQ band panel),
//!   track radius `size * 0.425`, 3.2 px round-cap arc, a `size * 0.3375` cap whose radial fill
//!   runs `#4a5468 → #2a3140 → #151a23`, a 2.4 px indicator, label 9 px semibold tracked
//!   `.14em`, value 12 px JetBrains Mono.
//!
//! Everything is drawn with egui shapes; no new crates, no images, no shaders, and all artwork
//! is our own. The value maths is kept in pure functions so it can be tested without a GPU.

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Mesh, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, StrokeKind, Ui,
};

// ---------------------------------------------------------------------------------------------
// Theme: the dark palette is the mockups' numbers; light is our own equivalent
// ---------------------------------------------------------------------------------------------

/// The design system's two themes. The dark palette keeps the mockups' exact numbers; the
/// light palette is a second, deliberately balanced palette for daylight work, not an
/// inversion of one colour: surfaces stay cool and low-contrast, the curves go dark, and the
/// blues keep their saturation so a selected band still reads as *the* brightest thing.
pub mod theme {
    use egui::Color32;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Once;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Theme {
        Dark,
        Light,
    }

    impl Theme {
        #[allow(dead_code)]
        pub fn name(self) -> &'static str {
            match self {
                Self::Dark => "Dark",
                Self::Light => "Light",
            }
        }

        #[allow(dead_code)]
        pub fn toggled(self) -> Self {
            match self {
                Self::Dark => Self::Light,
                Self::Light => Self::Dark,
            }
        }
    }

    /// Every colour the plug-in family paints, in one record. The `tokens` functions read the
    /// active one, so switching the theme changes every window at once.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Palette {
        pub bg_top: Color32,
        pub bg_bottom: Color32,
        pub bar: Color32,
        pub top_bar_top: Color32,
        pub top_bar_bottom: Color32,
        pub bottom_bar_top: Color32,
        pub bottom_bar_bottom: Color32,
        pub glass: Color32,
        pub glass_edge: Color32,
        pub hairline: Color32,
        pub grid: Color32,
        pub grid_strong: Color32,
        pub track: Color32,
        pub edge: Color32,
        pub text: Color32,
        pub label: Color32,
        pub faint: Color32,
        pub accent: Color32,
        pub accent_deep: Color32,
        pub accent_light: Color32,
        pub curve: Color32,
        pub level: Color32,
        pub reduction: Color32,
        pub warn: Color32,
        /// The near-opaque fill of a value bubble or tooltip.
        pub bubble: Color32,
        pub clip: Color32,
        pub ok: Color32,
        pub bands: [Color32; 6],
    }

    /// The mockups' palette, colour for colour (dashboard sheet 2.1).
    pub const DARK: Palette = Palette {
        bg_top: Color32::from_rgb(0x14, 0x1a, 0x26),
        bg_bottom: Color32::from_rgb(0x07, 0x09, 0x0d),
        bar: Color32::from_rgb(0x0c, 0x0f, 0x16),
        top_bar_top: Color32::from_rgba_unmultiplied_const(12, 15, 22, 235),
        top_bar_bottom: Color32::from_rgba_unmultiplied_const(12, 15, 22, 179),
        bottom_bar_top: Color32::from_rgba_unmultiplied_const(10, 13, 19, 240),
        bottom_bar_bottom: Color32::from_rgba_unmultiplied_const(10, 13, 19, 184),
        glass: Color32::from_rgba_unmultiplied_const(19, 25, 35, 168),
        glass_edge: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
        hairline: Color32::from_rgba_unmultiplied_const(255, 255, 255, 13),
        grid: Color32::from_rgba_unmultiplied_const(255, 255, 255, 11),
        grid_strong: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
        track: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
        edge: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
        text: Color32::from_rgb(0xee, 0xf2, 0xf8),
        label: Color32::from_rgb(0x97, 0xa3, 0xb8),
        faint: Color32::from_rgb(0x7c, 0x88, 0x9c),
        accent: Color32::from_rgb(0x5b, 0x9b, 0xff),
        accent_deep: Color32::from_rgb(0x2f, 0x6f, 0xd8),
        accent_light: Color32::from_rgb(0x7f, 0xb2, 0xff),
        curve: Color32::from_rgb(0xf4, 0xf7, 0xff),
        level: Color32::from_rgb(0x6f, 0x86, 0xad),
        reduction: Color32::from_rgb(0xff, 0x54, 0x68),
        warn: Color32::from_rgb(0xff, 0xb5, 0x47),
        bubble: Color32::from_rgba_unmultiplied_const(9, 12, 18, 235),
        clip: Color32::from_rgb(0xff, 0x3b, 0x3b),
        ok: Color32::from_rgb(0x5e, 0xe3, 0x9a),
        bands: [
            Color32::from_rgb(0xff, 0x5f, 0x86),
            Color32::from_rgb(0xff, 0xa1, 0x4a),
            Color32::from_rgb(0xf5, 0xd9, 0x4a),
            Color32::from_rgb(0x5f, 0xe3, 0x9a),
            Color32::from_rgb(0x45, 0xc9, 0xff),
            Color32::from_rgb(0xa8, 0x8b, 0xff),
        ],
    };

    /// Light mode. A paper-cool surface (#eef2f8), white glass, ink-dark curves and the same
    /// six band hues darkened just enough to hold 4.5:1 against the surface. Not an inversion:
    /// the accent stays a saturated Pro Wave blue and the reduction red stays warm.
    pub const LIGHT: Palette = Palette {
        bg_top: Color32::from_rgb(0xf1, 0xf4, 0xf9),
        bg_bottom: Color32::from_rgb(0xdc, 0xe3, 0xed),
        bar: Color32::from_rgb(0xf7, 0xf9, 0xfc),
        top_bar_top: Color32::from_rgba_unmultiplied_const(247, 249, 252, 240),
        top_bar_bottom: Color32::from_rgba_unmultiplied_const(240, 244, 249, 200),
        bottom_bar_top: Color32::from_rgba_unmultiplied_const(248, 250, 253, 242),
        bottom_bar_bottom: Color32::from_rgba_unmultiplied_const(238, 242, 248, 200),
        glass: Color32::from_rgba_unmultiplied_const(255, 255, 255, 190),
        glass_edge: Color32::from_rgba_unmultiplied_const(25, 38, 58, 30),
        hairline: Color32::from_rgba_unmultiplied_const(25, 38, 58, 24),
        grid: Color32::from_rgba_unmultiplied_const(25, 38, 58, 22),
        grid_strong: Color32::from_rgba_unmultiplied_const(25, 38, 58, 44),
        track: Color32::from_rgba_unmultiplied_const(25, 38, 58, 34),
        edge: Color32::from_rgba_unmultiplied_const(25, 38, 58, 34),
        text: Color32::from_rgb(0x16, 0x20, 0x2f),
        label: Color32::from_rgb(0x50, 0x5e, 0x74),
        faint: Color32::from_rgb(0x82, 0x8e, 0xa1),
        accent: Color32::from_rgb(0x2f, 0x6f, 0xe0),
        accent_deep: Color32::from_rgb(0x1b, 0x52, 0xb6),
        accent_light: Color32::from_rgb(0x63, 0x9a, 0xff),
        curve: Color32::from_rgb(0x14, 0x1d, 0x2b),
        level: Color32::from_rgb(0x7c, 0x91, 0xb2),
        reduction: Color32::from_rgb(0xe0, 0x33, 0x45),
        warn: Color32::from_rgb(0xb2, 0x74, 0x00),
        bubble: Color32::from_rgba_unmultiplied_const(255, 255, 255, 246),
        clip: Color32::from_rgb(0xd2, 0x1f, 0x1f),
        ok: Color32::from_rgb(0x17, 0x8f, 0x4a),
        bands: [
            Color32::from_rgb(0xe4, 0x3d, 0x68),
            Color32::from_rgb(0xd9, 0x78, 0x12),
            Color32::from_rgb(0xb5, 0x96, 0x00),
            Color32::from_rgb(0x17, 0x8f, 0x4a),
            Color32::from_rgb(0x0f, 0x7f, 0xbb),
            Color32::from_rgb(0x77, 0x57, 0xd4),
        ],
    };

    static CURRENT: AtomicU8 = AtomicU8::new(0);
    static INIT: Once = Once::new();

    fn file() -> Option<std::path::PathBuf> {
        Some(crate::recent_files::config_dir()?.join("fx-theme.txt"))
    }

    fn saved() -> Option<Theme> {
        let text = std::fs::read_to_string(file()?).ok()?;
        match text.trim().to_ascii_lowercase().as_str() {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }

    /// The theme in use. Read once from `<config>/prowave/fx-theme.txt`; dark when there is no
    /// choice saved, and always dark in tests so a developer's preference cannot change a run.
    pub fn current() -> Theme {
        INIT.call_once(|| {
            let start = if cfg!(test) {
                Theme::Dark
            } else {
                // `PROWAVE_FX_THEME=light` previews a palette without saving it (used by the
                // layout pictures).
                match std::env::var("PROWAVE_FX_THEME")
                    .ok()
                    .map(|t| t.trim().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("light") => Theme::Light,
                    Some("dark") => Theme::Dark,
                    _ => saved().unwrap_or(Theme::Dark),
                }
            };
            CURRENT.store(start as u8, Ordering::Relaxed);
        });
        if CURRENT.load(Ordering::Relaxed) == Theme::Light as u8 {
            Theme::Light
        } else {
            Theme::Dark
        }
    }

    /// Picks a theme and remembers it for the next launch (never under test).
    pub fn set(theme: Theme) {
        CURRENT.store(theme as u8, Ordering::Relaxed);
        INIT.call_once(|| {});
        if cfg!(test) {
            return;
        }
        let Some(f) = file() else { return };
        let written = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&f, format!("{}\n", theme.name().to_ascii_lowercase())));
        if let Err(e) = written {
            tracing::warn!("cannot save the plug-in theme to {}: {e}", f.display());
        }
    }

    /// The colour set of `theme` (also the way tests reach a palette without touching the
    /// global).
    pub fn palette_for(theme: Theme) -> &'static Palette {
        match theme {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }

    /// The palette in use.
    pub fn palette() -> &'static Palette {
        palette_for(current())
    }

    /// `true` when the light palette is in use.
    #[allow(dead_code)]
    pub fn light() -> bool {
        current() == Theme::Light
    }
}

/// The design system's colours, read from the active [`theme::Palette`]. These used to be
/// constants; they are functions now so the light theme reaches every window without a second
/// drawing pass. The dark values are the mockups' CSS values, unchanged.
#[allow(dead_code)]
pub mod tokens {
    use super::theme;
    use egui::Color32;

    /// Window background gradient, top (`#141a26` dark / `#f1f4f9` light).
    pub fn bg_top() -> Color32 {
        theme::palette().bg_top
    }
    /// Window background gradient, bottom.
    pub fn bg_bottom() -> Color32 {
        theme::palette().bg_bottom
    }
    /// Opaque bar colour, for windows and the title bar.
    pub fn bar() -> Color32 {
        theme::palette().bar
    }
    pub fn top_bar_top() -> Color32 {
        theme::palette().top_bar_top
    }
    pub fn top_bar_bottom() -> Color32 {
        theme::palette().top_bar_bottom
    }
    pub fn bottom_bar_top() -> Color32 {
        theme::palette().bottom_bar_top
    }
    pub fn bottom_bar_bottom() -> Color32 {
        theme::palette().bottom_bar_bottom
    }
    pub fn glass() -> Color32 {
        theme::palette().glass
    }
    pub fn glass_edge() -> Color32 {
        theme::palette().glass_edge
    }
    /// A translucent wash over a surface: white on the dark theme (the mockups' way) and ink
    /// on the light one, where a white wash over the pale bars and glass would vanish.
    pub fn wash(alpha: u8) -> Color32 {
        if theme::light() {
            Color32::from_rgba_unmultiplied(25, 38, 58, alpha)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha)
        }
    }
    pub fn hairline() -> Color32 {
        theme::palette().hairline
    }
    pub fn grid() -> Color32 {
        theme::palette().grid
    }
    pub fn grid_strong() -> Color32 {
        theme::palette().grid_strong
    }
    pub fn track() -> Color32 {
        theme::palette().track
    }
    pub fn edge() -> Color32 {
        theme::palette().edge
    }
    pub fn text() -> Color32 {
        theme::palette().text
    }
    pub fn label() -> Color32 {
        theme::palette().label
    }
    pub fn faint() -> Color32 {
        theme::palette().faint
    }
    pub fn accent() -> Color32 {
        theme::palette().accent
    }
    pub fn accent_deep() -> Color32 {
        theme::palette().accent_deep
    }
    pub fn accent_light() -> Color32 {
        theme::palette().accent_light
    }
    pub fn curve() -> Color32 {
        theme::palette().curve
    }
    pub fn level() -> Color32 {
        theme::palette().level
    }
    pub fn reduction() -> Color32 {
        theme::palette().reduction
    }
    pub fn warn() -> Color32 {
        theme::palette().warn
    }
    /// The near-opaque value-bubble fill.
    pub fn bubble() -> Color32 {
        theme::palette().bubble
    }
    pub fn clip() -> Color32 {
        theme::palette().clip
    }
    pub fn ok() -> Color32 {
        theme::palette().ok
    }
    /// The six band colours, as the mockups' swatch row (light: darkened for contrast).
    pub fn bands(index: usize) -> Color32 {
        theme::palette().bands[index.min(5)]
    }
    /// The stereo field's left side, cyan as the motion mockups draw the left echoes.
    /// Darkened in the light palette so it still reads on white.
    pub fn stereo_left() -> Color32 {
        if crate::palette::light() {
            Color32::from_rgb(0x0b, 0x76, 0xa8)
        } else {
            Color32::from_rgb(0x45, 0xc9, 0xff)
        }
    }
    /// The stereo field's right side, orange as the motion mockups draw the right echoes.
    pub fn stereo_right() -> Color32 {
        if crate::palette::light() {
            Color32::from_rgb(0xb3, 0x62, 0x12)
        } else {
            Color32::from_rgb(0xff, 0xa1, 0x4a)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Analyzer data: the audio→GUI tap's public face
// ---------------------------------------------------------------------------------------------

/// The analyzer's data, exactly as the engine's lock-free tap publishes it.
///
/// The engine module (`prowave_engine::analyzer`) is owned by the engine agent and lands
/// separately. This module mirrors its interface — `Spectrum::bins() -> &[f32]` (dBFS, low bin
/// first), `Spectrum::sample_rate() -> f32`, `History::peak/rms/reduction_db/trace` — so the
/// drawing code here is written against the interface, not against a private copy. When the
/// engine module is in the tree, the window installs the engine's snapshot through
/// [`analysis::publish`] (one line in the sync path); nothing else in the drawing changes.
pub mod analysis {
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Mutex, Once};

    /// The number of bins the design's analyzer uses ("e.g. 512-point").
    pub const BINS: usize = 512;

    /// How the bins are spaced across the audible range.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Spacing {
        /// Even Hz per bin, from 0 Hz to Nyquist (a plain FFT).
        #[default]
        Linear,
        /// Even in octaves, from [`MIN_HZ`](super::analysis::MIN_HZ) to
        /// [`MAX_HZ`](super::analysis::MAX_HZ): the engine tap's display bins.
        Log,
    }

    /// Lowest frequency a log-spaced spectrum covers (the engine's display range).
    pub const MIN_HZ: f32 = 20.0;
    /// Highest frequency a log-spaced spectrum covers.
    pub const MAX_HZ: f32 = 20_000.0;

    /// The top of the analyzer's vertical window: 0 dBFS, so a full-scale signal touches the top
    /// of the display.
    pub const TOP_DB: f32 = 0.0;

    /// The analyzer's vertical range, as FabFilter's Pro-Q 4 manual describes it: **60, 90
    /// (default) or 120 dB**, measured down from [`TOP_DB`]. The range is the whole mapping —
    /// there is no normalisation and no auto-gain, so a level always reads at the same height.
    /// The old 60 dB window is why normal programme material sat near the floor: a vocal's bins
    /// (about -20 to -60 dBFS) need the 90 dB window to land in the middle of the display.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Range {
        /// 60 dB: 0 to -60 dBFS, the closest view.
        Db60,
        /// 90 dB: 0 to -90 dBFS. The default, and what fills the display with a voice.
        #[default]
        Db90,
        /// 120 dB: 0 to -120 dBFS, the quietest detail on screen.
        Db120,
    }

    impl Range {
        pub const ALL: [Range; 3] = [Range::Db60, Range::Db90, Range::Db120];

        /// The window height in dB, measured down from 0 dBFS.
        pub fn db(self) -> f32 {
            match self {
                Self::Db60 => 60.0,
                Self::Db90 => 90.0,
                Self::Db120 => 120.0,
            }
        }

        /// The value saved to (and read from) the settings file; not user-facing.
        pub fn code(self) -> &'static str {
            match self {
                Self::Db60 => "60",
                Self::Db90 => "90",
                Self::Db120 => "120",
            }
        }

        fn from_code(code: &str) -> Option<Self> {
            Self::ALL
                .into_iter()
                .find(|r| r.code().eq_ignore_ascii_case(code.trim()))
        }
    }

    static RANGE: AtomicU8 = AtomicU8::new(Range::Db90 as u8);
    static RANGE_INIT: Once = Once::new();

    fn range_file() -> Option<std::path::PathBuf> {
        Some(crate::recent_files::config_dir()?.join("fx-spectrum-range.txt"))
    }

    fn saved_range() -> Option<Range> {
        let text = std::fs::read_to_string(range_file()?).ok()?;
        Range::from_code(&text)
    }

    /// The analyzer range in use. Read once from `<config>/prowave/fx-spectrum-range.txt`; 90 dB
    /// when none is saved, and always 90 dB in tests so a developer's choice cannot change a run.
    pub fn range() -> Range {
        RANGE_INIT.call_once(|| {
            let start = if cfg!(test) {
                Range::Db90
            } else {
                match std::env::var("PROWAVE_FX_SPECTRUM_RANGE").ok().as_deref() {
                    Some(code) => Range::from_code(code).unwrap_or(Range::Db90),
                    None => saved_range().unwrap_or(Range::Db90),
                }
            };
            RANGE.store(start as u8, Ordering::Relaxed);
        });
        Range::ALL[(RANGE.load(Ordering::Relaxed) as usize) % Range::ALL.len()]
    }

    /// Picks a range and remembers it for the next launch (never under test).
    pub fn set_range(range: Range) {
        RANGE.store(range as u8, Ordering::Relaxed);
        RANGE_INIT.call_once(|| {});
        if cfg!(test) {
            return;
        }
        let Some(f) = range_file() else { return };
        let written = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&f, format!("{}\n", range.code())));
        if let Err(e) = written {
            tracing::warn!("cannot save the analyzer range to {}: {e}", f.display());
        }
    }

    /// The analyzer's tilt about 1 kHz, as FabFilter's Pro-Q 4 manual lists it: **Off / 1.5 / 3 /
    /// 4.5 (default) / 6 dB per octave**, "resembling how loudness is perceived". It is anchored
    /// at 1 kHz, so the 1 kHz line of the display never moves; the lows are pulled down and the
    /// highs lifted, which keeps a voice's top end on screen.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Tilt {
        /// 0 dB/octave: the measured spectrum exactly.
        Off,
        /// 1.5 dB/octave.
        Slight,
        /// 3 dB/octave.
        Gentle,
        /// 4.5 dB/octave, the default.
        #[default]
        Standard,
        /// 6 dB/octave.
        Strong,
    }

    impl Tilt {
        pub const ALL: [Tilt; 5] = [
            Tilt::Off,
            Tilt::Slight,
            Tilt::Gentle,
            Tilt::Standard,
            Tilt::Strong,
        ];

        /// The tilt in dB per octave about 1 kHz.
        pub fn db_per_oct(self) -> f32 {
            match self {
                Self::Off => 0.0,
                Self::Slight => 1.5,
                Self::Gentle => 3.0,
                Self::Standard => 4.5,
                Self::Strong => 6.0,
            }
        }

        /// The value saved to (and read from) the settings file; not user-facing.
        pub fn code(self) -> &'static str {
            match self {
                Self::Off => "off",
                Self::Slight => "1.5",
                Self::Gentle => "3",
                Self::Standard => "4.5",
                Self::Strong => "6",
            }
        }

        fn from_code(code: &str) -> Option<Self> {
            Self::ALL
                .into_iter()
                .find(|t| t.code().eq_ignore_ascii_case(code.trim()))
        }
    }

    static TILT: AtomicU8 = AtomicU8::new(Tilt::Standard as u8);
    static TILT_INIT: Once = Once::new();

    fn tilt_file() -> Option<std::path::PathBuf> {
        Some(crate::recent_files::config_dir()?.join("fx-spectrum-tilt.txt"))
    }

    fn saved_tilt() -> Option<Tilt> {
        let text = std::fs::read_to_string(tilt_file()?).ok()?;
        Tilt::from_code(&text)
    }

    /// The analyzer tilt in use. Read once from `<config>/prowave/fx-spectrum-tilt.txt`; 4.5
    /// dB/octave when none is saved, and always 4.5 in tests.
    pub fn tilt() -> Tilt {
        TILT_INIT.call_once(|| {
            let start = if cfg!(test) {
                Tilt::Standard
            } else {
                match std::env::var("PROWAVE_FX_SPECTRUM_TILT").ok().as_deref() {
                    Some(code) => Tilt::from_code(code).unwrap_or(Tilt::Standard),
                    None => saved_tilt().unwrap_or(Tilt::Standard),
                }
            };
            TILT.store(start as u8, Ordering::Relaxed);
        });
        Tilt::ALL[(TILT.load(Ordering::Relaxed) as usize) % Tilt::ALL.len()]
    }

    /// Picks a tilt and remembers it for the next launch (never under test).
    pub fn set_tilt(tilt: Tilt) {
        TILT.store(tilt as u8, Ordering::Relaxed);
        TILT_INIT.call_once(|| {});
        if cfg!(test) {
            return;
        }
        let Some(f) = tilt_file() else { return };
        let written = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&f, format!("{}\n", tilt.code())));
        if let Err(e) = written {
            tracing::warn!("cannot save the analyzer tilt to {}: {e}", f.display());
        }
    }

    /// Where a bin at `db` dBFS and `hz` Hz sits in an analyzer window, as a fraction from the
    /// bottom (0) to the top (1): `range_db` tall, from 0 dBFS down, with `tilt_db_per_oct`
    /// applied about 1 kHz. The engine's bins stay true dBFS; this is the display's mapping only,
    /// and every analyzer display draws through it so the curve is one continuous scale.
    ///
    /// The tilt term is zero at 1 kHz, so a level always reads at its true height there, and it
    /// is why the axis labels are marked at 1 kHz (see the EQ display's scale marks).
    pub fn analyzer_level(db: f32, hz: f32, range_db: f32, tilt_db_per_oct: f32) -> f32 {
        if !db.is_finite() {
            return 0.0;
        }
        let range = if range_db.is_finite() && range_db > 1.0 {
            range_db
        } else {
            Range::Db90.db()
        };
        let tilt_db = if tilt_db_per_oct.is_finite() {
            tilt_db_per_oct
        } else {
            0.0
        };
        let tilt = tilt_db * (hz.max(1.0) / 1_000.0).log2();
        ((db + tilt - (TOP_DB - range)) / range).clamp(0.0, 1.0)
    }

    /// [`analyzer_level`] with the settings in use, the way the drawing code calls it.
    pub fn selected_analyzer_level(db: f32, hz: f32) -> f32 {
        analyzer_level(db, hz, range().db(), tilt().db_per_oct())
    }

    /// One short-window FFT spectrum: `bins.len()` levels in dBFS, low frequency first.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Spectrum {
        bins: Vec<f32>,
        sample_rate: f32,
        spacing: Spacing,
    }

    impl Spectrum {
        /// A linearly spaced spectrum of `bins` dBFS values for a device at `sample_rate`
        /// (even Hz per bin, 0 Hz to Nyquist).
        pub fn new(bins: Vec<f32>, sample_rate: f32) -> Self {
            Self {
                bins,
                sample_rate: if sample_rate.is_finite() && sample_rate > 0.0 {
                    sample_rate
                } else {
                    48_000.0
                },
                spacing: Spacing::Linear,
            }
        }

        /// A logarithmically spaced spectrum, as the engine's tap publishes it: 20 Hz to
        /// 20 kHz (or Nyquist, if lower) in equal octave steps.
        pub fn log_spaced(bins: Vec<f32>, sample_rate: f32) -> Self {
            Self {
                spacing: Spacing::Log,
                ..Self::new(bins, sample_rate)
            }
        }

        /// The bin levels, dBFS, lowest frequency first.
        pub fn bins(&self) -> &[f32] {
            &self.bins
        }

        /// The sample rate the spectrum was measured at.
        pub fn sample_rate(&self) -> f32 {
            self.sample_rate
        }

        /// How the bins are spaced.
        #[allow(dead_code)]
        pub fn spacing(&self) -> Spacing {
            self.spacing
        }

        /// Nothing measured yet.
        pub fn is_empty(&self) -> bool {
            self.bins.is_empty()
        }

        /// The highest frequency the spectrum covers.
        pub fn top_hz(&self) -> f32 {
            match self.spacing {
                Spacing::Linear => self.sample_rate * 0.5,
                Spacing::Log => MAX_HZ.min(self.sample_rate * 0.5).max(MIN_HZ),
            }
        }

        /// The centre frequency of bin `i`.
        pub fn hz_of_bin(&self, i: usize) -> f32 {
            if self.bins.is_empty() {
                return 0.0;
            }
            let t = i.min(self.bins.len() - 1) as f32 / (self.bins.len().max(2) - 1) as f32;
            match self.spacing {
                Spacing::Linear => t * self.sample_rate * 0.5,
                Spacing::Log => MIN_HZ * (self.top_hz() / MIN_HZ).powf(t),
            }
        }

        /// The level at `hz`, interpolated between bins; -120 dB outside the measured range.
        pub fn at(&self, hz: f32) -> f32 {
            if self.bins.len() < 2 || !hz.is_finite() || hz <= 0.0 {
                return -120.0;
            }
            let pos = match self.spacing {
                Spacing::Linear => hz / ((self.sample_rate * 0.5) / self.bins.len() as f32),
                Spacing::Log => {
                    let top = self.top_hz();
                    if hz > top {
                        return self.bins.last().copied().unwrap_or(-120.0);
                    }
                    (hz.max(MIN_HZ) / MIN_HZ).ln() / (top / MIN_HZ).ln()
                        * (self.bins.len() - 1) as f32
                }
            };
            if pos >= self.bins.len() as f32 - 1.0 {
                return self.bins.last().copied().unwrap_or(-120.0);
            }
            let i = pos.floor().max(0.0) as usize;
            let t = (pos - i as f32).clamp(0.0, 1.0);
            let a = self.bins[i];
            let b = self.bins[i + 1];
            a + (b - a) * t
        }

        /// A deterministic spectrum for the layout pictures only
        /// (`PROWAVE_FX_SHOT_ANALYZER=1`), so the analyzer's drawing can be inspected before
        /// the engine tap is plumbed in. Never used when real data has been published.
        pub fn fixture() -> Self {
            let mut bins = Vec::with_capacity(BINS);
            for i in 0..BINS {
                let t = i as f32 / (BINS - 1) as f32;
                let hz = MIN_HZ * (MAX_HZ / MIN_HZ).powf(t);
                let f = hz.max(20.0);
                // A music-like slope: pink fall-off, a broad low hump and a 2.5 kHz presence
                // rise, with a gentle ripple so the shape reads as measured.
                let pink = -34.0 - 9.0 * (f / 1_000.0).log10();
                let bass = 7.0 * (-((f / 110.0).ln().powi(2)) / 1.1).exp();
                let presence = 4.0 * (-((f / 2_600.0).ln().powi(2)) / 0.8).exp();
                let ripple = 0.8 * (i as f32 * 0.31).sin() + 0.5 * (i as f32 * 0.11).cos();
                bins.push((pink + bass + presence + ripple).clamp(-96.0, -6.0));
            }
            Self::log_spaced(bins, 48_000.0)
        }
    }

    /// How fast the analyzer's curve lets go: FabFilter's "Speed" setting is a **release**
    /// speed only, so a bin jumps to a new, louder value immediately and sinks back at the
    /// selected rate. Their manual: "a fast release shows dynamic changes more clearly, a slow
    /// release gives you more time to examine the spectrum before it disappears". The engine's
    /// FFT repaints far faster than a human can read peaks; a slow release is what keeps a voice
    /// on screen and through the gaps between words.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Speed {
        /// 3 dB/s: the default. A 6 dB drop takes 2 s to fall, so a phrase stays readable.
        #[default]
        Slow,
        /// 4.5 dB/s: a middle release, for watching a phrase change.
        Medium,
        /// 6 dB/s: the fastest release; dynamic changes read most clearly.
        Fast,
    }

    impl Speed {
        /// The release rate in dB per second for each speed.
        pub const SLOW_DB_PER_S: f32 = 3.0;
        pub const MEDIUM_DB_PER_S: f32 = 4.5;
        pub const FAST_DB_PER_S: f32 = 6.0;

        pub const ALL: [Speed; 3] = [Speed::Slow, Speed::Medium, Speed::Fast];

        /// The release rate in dB per second: 3, 4.5 or 6.
        pub fn release_db_per_s(self) -> f32 {
            match self {
                Self::Slow => Self::SLOW_DB_PER_S,
                Self::Medium => Self::MEDIUM_DB_PER_S,
                Self::Fast => Self::FAST_DB_PER_S,
            }
        }

        /// The value saved to (and read from) the settings file; not user-facing.
        pub fn code(self) -> &'static str {
            match self {
                Self::Slow => "slow",
                Self::Medium => "medium",
                Self::Fast => "fast",
            }
        }

        fn from_code(code: &str) -> Option<Self> {
            Self::ALL
                .into_iter()
                .find(|s| s.code().eq_ignore_ascii_case(code.trim()))
        }
    }

    static SPEED: AtomicU8 = AtomicU8::new(Speed::Slow as u8);
    static SPEED_INIT: Once = Once::new();

    fn speed_file() -> Option<std::path::PathBuf> {
        Some(crate::recent_files::config_dir()?.join("fx-spectrum-speed.txt"))
    }

    fn saved_speed() -> Option<Speed> {
        let text = std::fs::read_to_string(speed_file()?).ok()?;
        Speed::from_code(&text)
    }

    /// The analyzer speed in use. Read once from `<config>/prowave/fx-spectrum-speed.txt`;
    /// Slow when none is saved, and always Slow in tests so a developer's choice cannot change a
    /// run.
    pub fn speed() -> Speed {
        SPEED_INIT.call_once(|| {
            let start = if cfg!(test) {
                Speed::Slow
            } else {
                match std::env::var("PROWAVE_FX_SPECTRUM_SPEED").ok().as_deref() {
                    Some(code) => Speed::from_code(code).unwrap_or(Speed::Slow),
                    None => saved_speed().unwrap_or(Speed::Slow),
                }
            };
            SPEED.store(start as u8, Ordering::Relaxed);
        });
        Speed::ALL[(SPEED.load(Ordering::Relaxed) as usize) % Speed::ALL.len()]
    }

    /// Picks a speed and remembers it for the next launch (never under test).
    pub fn set_speed(speed: Speed) {
        SPEED.store(speed as u8, Ordering::Relaxed);
        SPEED_INIT.call_once(|| {});
        if cfg!(test) {
            return;
        }
        let Some(f) = speed_file() else { return };
        let written = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&f, format!("{}\n", speed.code())));
        if let Err(e) = written {
            tracing::warn!("cannot save the analyzer speed to {}: {e}", f.display());
        }
    }

    /// The analyzer's ballistics, run on the GUI copy so the audio thread never sees it. Each
    /// bin has an **instant attack** (it jumps to a newer, louder value at once, so a transient
    /// is never missed) and sinks at the selected [`Speed`]'s release rate, so the curve rises
    /// fast and falls slowly: a voice stays on screen through the gaps between words and a short
    /// silence cannot blank the display. With `frozen`, the bins instead **accumulate a maximum
    /// over time** (FabFilter's Freeze), so the display builds up the loudest content of the
    /// frozen passage while nothing sinks. All of it runs at the display's frame rate and is
    /// measured in dB per second, so the movement is the same at 30 or 120 fps.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SpectrumSmoother {
        /// The smoothed bins, dBFS, lowest frequency first. Empty until the first update.
        bins: Vec<f32>,
        /// The bins' sample rate and spacing, so the smoothed spectrum is rebuilt identically.
        sample_rate: f32,
        spacing: Spacing,
    }

    impl SpectrumSmoother {
        /// One frame: `raw` is the engine's newest spectrum, `dt` the frame time in seconds,
        /// `release_db_per_s` the selected speed's release rate and `frozen` holds (and builds
        /// up) the maximum. Returns the spectrum to draw. The first spectrum (or a changed bin
        /// count) is taken as-is so the display does not fade in from silence.
        pub fn update(
            &mut self,
            raw: &Spectrum,
            dt: f32,
            release_db_per_s: f32,
            frozen: bool,
        ) -> Spectrum {
            let dt = if dt.is_finite() {
                dt.clamp(0.0, 0.25)
            } else {
                0.0
            };
            if self.bins.len() != raw.bins().len() {
                self.bins = raw.bins().to_vec();
                self.sample_rate = raw.sample_rate();
                self.spacing = raw.spacing();
            } else if frozen {
                // Freeze builds up a maximum over time: a bin that gets louder still rises,
                // nothing sinks, and the held curve is the loudest the passage has been.
                for (held, &level) in self.bins.iter_mut().zip(raw.bins()) {
                    if level.is_finite() && level > *held {
                        *held = level;
                    }
                }
            } else {
                let release = if release_db_per_s.is_finite() && release_db_per_s > 0.0 {
                    release_db_per_s
                } else {
                    Speed::SLOW_DB_PER_S
                };
                let sink = release * dt;
                for (smooth, &level) in self.bins.iter_mut().zip(raw.bins()) {
                    let level = if level.is_finite() { level } else { *smooth };
                    // Instant attack, release-limited fall: the rise is immediate, the fall is
                    // linear dB per second and never drops below the newest measured level.
                    *smooth = if level >= *smooth {
                        level
                    } else {
                        (*smooth - sink).max(level)
                    };
                }
            }
            self.spectrum()
        }

        /// The smoothed spectrum, keeping the original's log or linear spacing.
        fn spectrum(&self) -> Spectrum {
            match self.spacing {
                Spacing::Linear => Spectrum::new(self.bins.clone(), self.sample_rate),
                Spacing::Log => Spectrum::log_spaced(self.bins.clone(), self.sample_rate),
            }
        }
    }

    /// Peak, RMS and gain-reduction history for the dynamics displays, as the tap publishes it.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct History {
        peak: f32,
        rms: f32,
        /// The signal after the watched insert (linear), for the OUT meter.
        output_peak: f32,
        reduction_db: f32,
        /// (time in seconds, gain reduction in dB), oldest first. The newest point is at 0.0 and
        /// older ones are negative, so a display can draw age as `-time`.
        trace: Vec<(f32, f32)>,
        /// (time in seconds, input peak in dB), oldest first, same convention.
        levels: Vec<(f32, f32)>,
        /// A watched EQ's per-band dynamic gain change now (dB; negative while compressing).
        bands: [f32; prowave_engine::eq::BANDS],
        /// The watched insert's Auto Gain make-up in dB (0 while off).
        auto_gain_db: f32,
        /// The watched Multi-Band Compressor's gain reduction per band (low, mid, high) in dB.
        multicomp: [f32; 3],
    }

    impl History {
        pub fn new(
            peak: f32,
            rms: f32,
            output_peak: f32,
            reduction_db: f32,
            trace: Vec<(f32, f32)>,
        ) -> Self {
            Self {
                peak,
                rms,
                output_peak,
                reduction_db,
                trace,
                levels: Vec::new(),
                bands: [0.0; prowave_engine::eq::BANDS],
                auto_gain_db: 0.0,
                multicomp: [0.0; 3],
            }
        }

        /// The watched insert's Auto Gain make-up in dB (0 while off), for the read-out next
        /// to the switch.
        pub fn auto_gain_db(&self) -> f32 {
            self.auto_gain_db
        }

        /// The watched Multi-Band Compressor's gain reduction per band in dB, for its per-band
        /// GR bars; all zero for every other effect.
        pub fn multicomp_reduction(&self) -> [f32; 3] {
            self.multicomp
        }

        /// A watched EQ's per-band dynamic gain change now (dB; negative while a band
        /// compresses, positive while it expands, 0 for a static band).
        pub fn band_dynamics(&self) -> &[f32; prowave_engine::eq::BANDS] {
            &self.bands
        }

        /// The level history: (time in seconds, input peak in dB), oldest first.
        pub fn level_trace(&self) -> &[(f32, f32)] {
            &self.levels
        }

        /// Builds the whole history from the engine's tap.
        fn from_engine(history: &prowave_engine::History) -> Self {
            let trace = history
                .trace()
                .iter()
                .map(|(age, gr)| (-*age, *gr))
                .collect::<Vec<_>>();
            let levels = history
                .level_trace()
                .iter()
                .map(|(age, peak)| {
                    let db = if *peak > 1e-6 {
                        20.0 * peak.log10()
                    } else {
                        -120.0
                    };
                    (-*age, db)
                })
                .collect();
            Self {
                peak: history.peak(),
                rms: history.rms(),
                output_peak: history.output_peak(),
                reduction_db: history.reduction_db(),
                trace,
                levels,
                bands: history.band_dynamics(),
                auto_gain_db: history.auto_gain_db(),
                multicomp: history.multicomp_reduction(),
            }
        }

        /// The newest peak (linear).
        pub fn peak(&self) -> f32 {
            self.peak
        }

        /// The newest peak after the watched insert (linear), for the OUT meter.
        pub fn output_peak(&self) -> f32 {
            self.output_peak
        }

        /// The newest RMS level (linear).
        #[allow(dead_code)]
        pub fn rms(&self) -> f32 {
            self.rms
        }

        /// The newest gain reduction (dB, 0 or more).
        pub fn reduction_db(&self) -> f32 {
            self.reduction_db
        }

        /// The gain-reduction trace, (time, dB), oldest first.
        pub fn trace(&self) -> &[(f32, f32)] {
            &self.trace
        }

        /// A deterministic history for the layout pictures (see [`Spectrum::fixture`]): a
        /// two-second level envelope with a slow swell and a few peaks, and the gain reduction
        /// that goes with them.
        pub fn fixture() -> Self {
            let len = 120usize;
            let mut trace = Vec::with_capacity(len);
            let mut levels = Vec::with_capacity(len);
            let mut last_db = -20.0;
            let mut last_gr = 3.0;
            for i in 0..len {
                let age = (len - 1 - i) as f32 / 60.0;
                let t = i as f32 / 60.0;
                let env = (t * 2.1).sin().abs();
                let hit = ((t * 3.7).sin().max(0.0)).powi(8);
                let db = -22.0 + 10.0 * env + 9.0 * hit;
                let gr = (db + 34.0).max(0.0) * 0.45 + 1.5;
                last_db = db;
                last_gr = gr;
                levels.push((-age, db));
                trace.push((-age, gr));
            }
            let peak = 10f32.powf(last_db / 20.0);
            // The compressor takes 28 dB of reduction off the top, so OUT follows IN down.
            let mut history = Self::new(peak, peak * 0.45, peak * 0.04, last_gr, trace);
            history.levels = levels;
            // A dynamic EQ band caught mid-move: 4.5 dB of compression (or expansion; the
            // display holds the move inside each band's own range).
            history.bands = [-4.5; prowave_engine::eq::BANDS];
            // Auto Gain mid-ride on a compressor, and three bands of a multi-band compressor
            // at different depths, so the layout pictures show the read-out and the per-band
            // GR bars doing their job.
            history.auto_gain_db = 6.4;
            history.multicomp = [5.2, 7.8, 3.1];
            history
        }
    }

    /// The watched EQ's per-bin spectral dynamic gain, as the tap publishes it: the moving part
    /// of a spectral band's curve on the display's 20 Hz–20 kHz log axis.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SpectralCurve {
        bins: Vec<f32>,
        active: bool,
    }

    impl SpectralCurve {
        /// A curve of `bins` dB values from the engine's tap.
        pub fn new(bins: Vec<f32>, active: bool) -> Self {
            Self { bins, active }
        }

        /// Whether a spectral band is running in the watched EQ.
        pub fn active(&self) -> bool {
            self.active
        }

        /// The dynamic gain at `hz`, in dB, interpolated over the log axis; 0 outside the range
        /// or while no spectral band runs.
        pub fn at_hz(&self, hz: f32) -> f32 {
            if !self.active || self.bins.len() < 2 || !hz.is_finite() || hz <= 0.0 {
                return 0.0;
            }
            let top = self.top_hz();
            if hz < MIN_HZ || hz > top {
                return 0.0;
            }
            let pos =
                (hz.ln() - MIN_HZ.ln()) / (top.ln() - MIN_HZ.ln()) * (self.bins.len() - 1) as f32;
            let i = pos.floor().clamp(0.0, (self.bins.len() - 1) as f32) as usize;
            let j = (i + 1).min(self.bins.len() - 1);
            let t = (pos - i as f32).clamp(0.0, 1.0);
            self.bins[i] + (self.bins[j] - self.bins[i]) * t
        }

        /// The top of the published axis: the engine publishes 20 Hz–20 kHz (or Nyquist).
        fn top_hz(&self) -> f32 {
            MAX_HZ
        }

        /// A deterministic curve for the layout pictures (see [`Spectrum::fixture`]): a tight
        /// resonance dip at 1.1 kHz and a broad one at 4.5 kHz, as a spectral band would show.
        pub fn fixture() -> Self {
            let bins = (0..BINS)
                .map(|i| {
                    let t = i as f32 / (BINS - 1) as f32;
                    let hz = MIN_HZ * (MAX_HZ / MIN_HZ).powf(t);
                    let tight = -11.0 * (-((hz / 1_100.0).ln().powi(2)) / 0.012).exp();
                    let broad = -5.5 * (-((hz / 4_500.0).ln().powi(2)) / 0.09).exp();
                    (tight + broad).max(-14.0)
                })
                .collect();
            Self::new(bins, true)
        }
    }

    /// Which time-based effect a [`Motion`] snapshot describes.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum MotionKind {
        /// The watched insert is not a Tape Delay, Chorus or Phaser.
        #[default]
        None,
        Delay,
        Chorus,
        Phaser,
        /// The Flanger's comb response, sweeping with the engine's LFO.
        Flanger,
    }

    /// What a time-based effect publishes to its display: the Tape Delay's smoothed time,
    /// feedback and ping-pong, or the Chorus/Phaser LFO phase and voice offsets, plus the
    /// per-side output level and the input onset counter the echo field's now line follows.
    ///
    /// The engine's tap publishes this about 120 times a second from the audio thread; the
    /// display only ever reads this copy.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Motion {
        pub kind: MotionKind,
        /// The effect is processing (not bypassed): a bypassed display holds still, at 40 %.
        pub active: bool,
        /// Tape Delay: the smoothed delay time the engine is playing, in ms, per side.
        pub delay_ms: [f32; 2],
        pub feedback: f32,
        pub ping_pong: f32,
        pub mix: f32,
        /// Chorus and Phaser: the LFO phase in turns (0..1) and its rate in Hz.
        pub phase: f32,
        pub rate_hz: f32,
        /// Chorus: depth in ms. Phaser: sweep amount (0..1).
        pub depth: f32,
        /// Chorus: the voices sounding, and each voice's delay in ms and pan (-1..1).
        pub voices: u8,
        pub voice_delay_ms: [f32; 4],
        pub voice_pan: [f32; 4],
        /// Phaser: allpass stages, the notch centre now in Hz, the allpass coefficient the
        /// audio thread is filtering with, and the feedback.
        pub stages: u8,
        pub center_hz: f32,
        pub allpass_a: f32,
        /// The insert's output peak per side and its input peak, in dBFS (envelope-followed).
        pub level_db: [f32; 2],
        pub input_db: f32,
        /// Rising edges of the input past -30 dBFS since the window opened.
        pub onset_count: u32,
        /// The sample rate the motion was measured at (the phaser's response curve needs it).
        pub sample_rate: f32,
    }

    impl Motion {
        /// The engine's published motion, mapped into the display's copy.
        pub fn from_engine(data: &prowave_engine::MotionData) -> Self {
            use prowave_engine::MotionSource;
            let kind = match data.motion.source {
                MotionSource::Delay => MotionKind::Delay,
                MotionSource::Chorus => MotionKind::Chorus,
                MotionSource::Phaser => MotionKind::Phaser,
                MotionSource::Flanger => MotionKind::Flanger,
                MotionSource::None => MotionKind::None,
            };
            Self {
                kind,
                active: data.motion.active,
                delay_ms: data.motion.delay_ms,
                feedback: data.motion.feedback,
                ping_pong: data.motion.ping_pong,
                mix: data.motion.mix,
                phase: data.motion.phase,
                rate_hz: data.motion.rate_hz,
                depth: data.motion.depth,
                voices: data.motion.voices,
                voice_delay_ms: data.motion.voice_delay_ms,
                voice_pan: data.motion.voice_pan,
                stages: data.motion.stages,
                center_hz: data.motion.center_hz,
                allpass_a: data.motion.allpass_a,
                level_db: data.level_db,
                input_db: data.input_db,
                onset_count: data.onset_count,
                sample_rate: if data.sample_rate > 0.0 {
                    data.sample_rate
                } else {
                    48_000.0
                },
            }
        }

        /// Whether there is signal to animate: an input or output level above -60 dBFS. This
        /// is the gate the windows use to ask for repaints — at rest the animation holds still
        /// and the window stops asking.
        pub fn has_signal(&self) -> bool {
            self.kind != MotionKind::None
                && self.active
                && (self.input_db > -60.0 || self.level_db[0] > -60.0 || self.level_db[1] > -60.0)
        }

        /// A Tape Delay fixture for tests and the layout pictures: a 375 ms ping-pong echo at
        /// 35 % feedback, output on both sides.
        #[allow(dead_code)]
        pub fn delay_fixture() -> Self {
            Self {
                kind: MotionKind::Delay,
                active: true,
                delay_ms: [375.0, 375.0],
                feedback: 0.35,
                ping_pong: 1.0,
                mix: 0.35,
                level_db: [-9.0, -12.0],
                input_db: -18.0,
                sample_rate: 48_000.0,
                ..Self::default()
            }
        }

        /// A Chorus fixture for tests: two voices, 0.6 Hz, 3 ms depth, mid-phase.
        #[allow(dead_code)]
        pub fn chorus_fixture() -> Self {
            Self {
                kind: MotionKind::Chorus,
                active: true,
                phase: 0.42,
                rate_hz: 0.6,
                depth: 3.0,
                mix: 0.5,
                voices: 2,
                voice_delay_ms: [13.9, 10.4, 0.0, 0.0],
                voice_pan: [-1.0, 1.0, 0.0, 0.0],
                level_db: [-10.0, -10.0],
                input_db: -16.0,
                sample_rate: 48_000.0,
                ..Self::default()
            }
        }

        /// A Phaser fixture for tests: four allpass stages around a 900 Hz centre.
        #[allow(dead_code)]
        pub fn phaser_fixture() -> Self {
            Self {
                kind: MotionKind::Phaser,
                active: true,
                phase: 0.3,
                rate_hz: 0.4,
                depth: 0.7,
                mix: 0.5,
                stages: 4,
                center_hz: 900.0,
                allpass_a: 0.64,
                feedback: 0.4,
                level_db: [-10.0, -10.0],
                input_db: -16.0,
                sample_rate: 48_000.0,
                ..Self::default()
            }
        }
    }

    /// One snapshot of everything the analyzer tap gives the GUI.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Live {
        pub pre: Option<Spectrum>,
        pub post: Option<Spectrum>,
        pub history: Option<History>,
        /// The watched EQ's per-bin spectral dynamic gain (Pro-Q spectral-mode display).
        pub spectral: Option<SpectralCurve>,
        /// The watched time-based effect's motion (the Tape Delay echo field, the chorus and
        /// phaser displays), when one of those windows is open.
        pub motion: Option<Motion>,
        /// Bumped by the publisher; the drawing code uses it to skip re-copying unchanged data.
        pub revision: u64,
    }

    static LIVE: Mutex<Option<Live>> = Mutex::new(None);

    /// Installs the newest snapshot (the tap's consumer calls this once per GUI frame). Cheap:
    /// it is a move, no lock is held while painting.
    #[allow(dead_code)]
    pub fn publish(live: Live) {
        if let Ok(mut slot) = LIVE.lock() {
            *slot = Some(live);
        }
    }

    impl Live {
        /// The snapshot of the engine's per-strip tap. Pre and post are the same spectrum: the
        /// engine publishes one per insert (the signal after it), and the display draws that as
        /// the soft fill plus the crisp line, exactly as the design's pre/post pair reads.
        #[allow(dead_code)]
        pub fn from_engine(
            spectrum: &prowave_engine::Spectrum,
            history: &prowave_engine::History,
            spectral: &prowave_engine::analyzer::SpectralGain,
            motion: &prowave_engine::Motion,
        ) -> Self {
            let bins = spectrum.bins().to_vec();
            let one = Spectrum::log_spaced(bins, spectrum.sample_rate());
            Self {
                pre: Some(one.clone()),
                post: Some(one),
                history: Some(History::from_engine(history)),
                spectral: Some(SpectralCurve::new(
                    spectral.bins().to_vec(),
                    spectral.active(),
                )),
                motion: Some(Motion::from_engine(&motion.data())),
                revision: 1,
            }
        }
    }

    /// Forgets the published snapshot (the window closed, or a test wants a clean tap).
    #[allow(dead_code)]
    pub fn clear() {
        if let Ok(mut slot) = LIVE.lock() {
            *slot = None;
        }
    }

    /// The newest snapshot. Empty when nothing has been published; in the layout-picture mode
    /// (`PROWAVE_FX_SHOT_ANALYZER=1`) a deterministic fixture instead, so the rendering can be
    /// photographed before the engine tap is wired.
    pub fn snapshot() -> Live {
        if let Ok(slot) = LIVE.lock() {
            if let Some(live) = slot.as_ref() {
                return live.clone();
            }
        }
        if cfg!(test) {
            return Live::default();
        }
        match std::env::var("PROWAVE_FX_SHOT_ANALYZER").ok().as_deref() {
            Some("1") | Some("pre") => Live {
                pre: Some(Spectrum::fixture()),
                post: None,
                history: Some(History::fixture()),
                spectral: Some(SpectralCurve::fixture()),
                motion: None,
                revision: 0,
            },
            Some("post") => Live {
                pre: Some(Spectrum::fixture()),
                post: Some(post_of(&Spectrum::fixture())),
                history: Some(History::fixture()),
                spectral: Some(SpectralCurve::fixture()),
                motion: None,
                revision: 0,
            },
            _ => Live::default(),
        }
    }

    /// [`Spectrum::fixture`] with a plausible EQ curve applied, for the shot mode's Post trace.
    fn post_of(pre: &Spectrum) -> Spectrum {
        let bins = pre
            .bins()
            .iter()
            .enumerate()
            .map(|(i, db)| {
                let f = pre.hz_of_bin(i).max(20.0);
                let shelf = 6.0 / (1.0 + (f / 120.0).powi(2));
                let dip = -5.0 * (-((f / 900.0).ln().powi(2)) / 0.25).exp();
                let air = 3.0 * (f / 20_000.0).clamp(0.0, 1.0);
                (db + shelf + dip + air).clamp(-96.0, 3.0)
            })
            .collect();
        Spectrum::log_spaced(bins, pre.sample_rate())
    }

    #[cfg(test)]
    mod spectrum_tests {
        use super::*;

        /// The display rate the numbers below are stated at (60 fps).
        const DT: f32 = 1.0 / 60.0;

        /// A spectrum with every bin at `db`.
        fn flat(db: f32) -> Spectrum {
            Spectrum::new(vec![db; 8], 48_000.0)
        }

        /// One frame of the smoother, returning the first bin.
        fn frame(s: &mut SpectrumSmoother, raw: &Spectrum, dt: f32, speed: Speed) -> f32 {
            s.update(raw, dt, speed.release_db_per_s(), false).bins()[0]
        }

        /// Runs `frames` frames of `raw` and returns the first bin.
        fn run(
            s: &mut SpectrumSmoother,
            raw: &Spectrum,
            frames: usize,
            dt: f32,
            speed: Speed,
        ) -> f32 {
            (0..frames).fold(0.0, |_, _| frame(s, raw, dt, speed))
        }

        /// Settles a fresh smoother on `db` for one second and returns it.
        fn settled(db: f32, speed: Speed) -> SpectrumSmoother {
            let mut s = SpectrumSmoother::default();
            s.update(&flat(db), DT, speed.release_db_per_s(), false);
            frame(&mut s, &flat(db), 1.0, speed);
            s
        }

        /// A -6 dB drop on a steady bin, the way a voice drops between two words: the raw level
        /// moves -20 → -26 dB in one frame and stays there. Runs `secs` after the step and
        /// returns how far the drawn curve fell.
        fn fall_after_six_db_step(speed: Speed, secs: f32, fps: usize) -> f32 {
            let dt = 1.0 / fps as f32;
            let mut s = settled(-20.0, speed);
            let before = frame(&mut s, &flat(-20.0), dt, speed);
            assert!(
                (before - (-20.0)).abs() < 1e-3,
                "curve started at {before} dB"
            );
            let frames = (secs * fps as f32).round() as usize;
            let after = run(&mut s, &flat(-26.0), frames, dt, speed);
            before - after
        }

        #[test]
        fn a_louder_bin_is_drawn_on_the_next_frame() {
            // FabFilter's analyzer has an instant attack: the curve is at a new peak at once, so
            // a transient is never missed.
            let mut s = SpectrumSmoother::default();
            s.update(&flat(-60.0), DT, Speed::Slow.release_db_per_s(), false);
            let up = frame(&mut s, &flat(-20.0), DT, Speed::Slow);
            assert_eq!(
                up, -20.0,
                "a +40 dB step should be drawn at once, got {up} dB"
            );
        }

        #[test]
        fn a_six_db_step_falls_at_the_stated_rate_over_one_second() {
            for speed in Speed::ALL {
                let fall = fall_after_six_db_step(speed, 1.0, 60);
                let want = speed.release_db_per_s();
                assert!(
                    (fall - want).abs() < 0.05,
                    "{speed:?} fell {fall:.3} dB in 1 s, its release is {want:.2} dB/s"
                );
                // The rate is the same over any window: half a second is half the fall.
                let half = fall_after_six_db_step(speed, 0.5, 60);
                assert!(
                    (half - want / 2.0).abs() < 0.05,
                    "{speed:?} fell {half:.3} dB in 0.5 s"
                );
                // The slow and medium releases hold the curve: a 6 dB step is still on screen
                // a second later. (The fast release is 6 dB/s, so it just reaches the new level
                // in that second.)
                assert!(
                    fall <= 6.0 + 0.05,
                    "{speed:?} fell {fall:.3} dB in 1 s, more than the 6 dB step"
                );
                assert!(
                    speed != Speed::Slow || fall < 6.0,
                    "the slow release should hold the step"
                );
            }
        }

        #[test]
        fn the_release_is_the_same_at_any_frame_rate() {
            for speed in Speed::ALL {
                let at_120 = fall_after_six_db_step(speed, 1.0, 120);
                let at_30 = fall_after_six_db_step(speed, 1.0, 30);
                assert!(
                    (at_120 - at_30).abs() < 0.05,
                    "{speed:?}: 120 fps fell {at_120:.3} dB, 30 fps {at_30:.3} dB"
                );
            }
        }

        #[test]
        fn the_slow_release_holds_a_300_ms_silence_gap_above_97_percent_of_its_peak() {
            let peak_db = -24.0;
            let speed = Speed::default();
            let mut s = settled(peak_db, speed);
            let peak = frame(&mut s, &flat(peak_db), DT, speed);
            assert!((peak - peak_db).abs() < 1e-3, "peak was {peak} dB");
            // A tone stops: the engine publishes its floor (-120 dB) for 300 ms.
            let after_gap = run(&mut s, &flat(-120.0), 18, DT, speed);
            // The drawn level (0 at the floor of the default 90 dB window, 1 at the top) keeps at
            // least 97 % of its peak fraction: 3 dB/s over 0.3 s is 0.9 dB of a 90 dB window.
            let level =
                |db: f32| analyzer_level(db, 1_000.0, Range::Db90.db(), Tilt::Off.db_per_oct());
            let kept = level(after_gap) / level(peak);
            assert!(
                kept > 0.97,
                "after a 300 ms gap the bin fell to {after_gap:.2} dB ({kept:.3} of its peak)"
            );
            assert!(
                peak - after_gap <= 1.0,
                "the 300 ms gap cost {:.2} dB, want at most 1.0",
                peak - after_gap
            );
            assert!(after_gap > -40.0, "the bin dropped to {after_gap} dB");
        }

        #[test]
        fn freeze_accumulates_a_maximum_over_time() {
            let speed = Speed::default();
            let mut s = SpectrumSmoother::default();
            s.update(&flat(-60.0), DT, speed.release_db_per_s(), false);
            // Frozen: a louder bin still rises into the held curve...
            let louder = s
                .update(&flat(-40.0), DT, speed.release_db_per_s(), true)
                .bins()[0];
            assert_eq!(
                louder, -40.0,
                "freeze should accumulate the louder -40 dB bin"
            );
            // ...a quieter one does not sink it...
            let held = s
                .update(&flat(-70.0), DT, speed.release_db_per_s(), true)
                .bins()[0];
            assert_eq!(held, -40.0, "freeze must hold the accumulated maximum");
            // ...and the loudest content of the frozen passage is what stays.
            let loudest = s
                .update(&flat(-30.0), DT, speed.release_db_per_s(), true)
                .bins()[0];
            assert_eq!(loudest, -30.0, "freeze should keep the loudest bin seen");
            // Cleared: the release resumes from the accumulated maximum at the stated rate.
            let released = run(&mut s, &flat(-120.0), 60, DT, speed);
            assert!(
                (released - (-33.0)).abs() < 0.05,
                "one second after clearing freeze the bin is at {released:.2} dB, want -33"
            );
        }

        #[test]
        fn a_non_finite_bin_or_frame_time_is_a_safe_curve() {
            let speed = Speed::default();
            let mut s = SpectrumSmoother::default();
            s.update(&flat(-60.0), DT, speed.release_db_per_s(), false);
            let out = s.update(&flat(f32::NAN), f32::NAN, speed.release_db_per_s(), false);
            assert!(
                out.bins().iter().all(|b| b.is_finite()),
                "curve went non-finite"
            );
        }

        #[test]
        fn the_default_speed_is_the_slow_release() {
            assert_eq!(Speed::default(), Speed::Slow);
            assert!(
                Speed::SLOW_DB_PER_S < Speed::MEDIUM_DB_PER_S
                    && Speed::MEDIUM_DB_PER_S < Speed::FAST_DB_PER_S
            );
            // Tests always start at Slow, whatever a developer saved for the app.
            assert_eq!(speed(), Speed::Slow);
        }

        #[test]
        fn the_analyzer_range_and_tilt_default_to_the_design() {
            assert_eq!(Range::default(), Range::Db90);
            assert_eq!(Tilt::default(), Tilt::Standard);
            assert_eq!(range().db(), 90.0);
            assert_eq!(tilt().db_per_oct(), 4.5);
        }

        #[test]
        fn the_window_runs_from_0_dbfs_to_minus_the_range() {
            for window in Range::ALL {
                let range = window.db();
                assert!((analyzer_level(0.0, 1_000.0, range, 0.0) - 1.0).abs() < 1e-6);
                assert!(analyzer_level(-range, 1_000.0, range, 0.0).abs() < 1e-6);
                // The floor is exactly this range: anything quieter is drawn at the bottom.
                assert_eq!(analyzer_level(-range - 1.0, 1_000.0, range, 0.0), 0.0);
                // A level one third down the window sits one third down from the top.
                let third = analyzer_level(-range / 3.0, 1_000.0, range, 0.0);
                assert!((third - 2.0 / 3.0).abs() < 1e-5, "{window:?}: {third}");
            }
            // A level a fixed distance below 0 dBFS sits higher in a taller window: -30 dBFS is
            // a third down a 90 dB window but half way down a 60 dB one. That is why the 90 dB
            // default lifts a voice off the floor instead of hugging it.
            assert!(
                analyzer_level(-30.0, 1_000.0, Range::Db90.db(), 0.0)
                    > analyzer_level(-30.0, 1_000.0, Range::Db60.db(), 0.0)
            );
            assert!((analyzer_level(-30.0, 1_000.0, 60.0, 0.0) - 0.5).abs() < 1e-6);
            assert!((analyzer_level(-30.0, 1_000.0, 90.0, 0.0) - 2.0 / 3.0).abs() < 1e-6);
        }

        #[test]
        fn the_tilt_is_anchored_at_1_khz() {
            let at_1k = analyzer_level(-40.0, 1_000.0, 90.0, 4.5);
            for tilt in Tilt::ALL {
                assert!(
                    (analyzer_level(-40.0, 1_000.0, 90.0, tilt.db_per_oct()) - at_1k).abs() < 1e-6,
                    "{tilt:?} moved the 1 kHz line"
                );
            }
            // Positive tilt lifts the highs and drops the lows (both still inside the window).
            let low = analyzer_level(-40.0, 100.0, 90.0, 4.5);
            let high = analyzer_level(-40.0, 10_000.0, 90.0, 4.5);
            assert!(
                high > at_1k && at_1k > low,
                "high {high}, 1k {at_1k}, low {low}"
            );
            // Off: the same level sits at the same height at every frequency.
            for hz in [100.0f32, 1_000.0, 10_000.0] {
                assert!((analyzer_level(-40.0, hz, 90.0, 0.0) - at_1k).abs() < 1e-6);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Gain-reduction meter ballistics
// ---------------------------------------------------------------------------------------------

/// The gain-reduction meters' full scale, in dB: the bar, the number and the trace read 0 at the
/// top down to 30 dB at the bottom, and nothing on the face shows more.
pub const GR_METER_MAX_DB: f32 = 30.0;

/// What a GR meter shows for one frame: the needle ([`GrReading::level`]) and the peak tick
/// ([`GrReading::peak`]), both in dB on the meter's 30 dB scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GrReading {
    /// The needle: what the number, the bar and the trace show.
    pub level: f32,
    /// The peak-hold tick's position, always at or below the needle.
    pub peak: f32,
}

/// The gain-reduction meters' ballistics: fast attack, deliberately slow release and a short
/// peak hold. The engine's reduction is exact per sample, and drawn exactly it moves too fast to
/// read (Traven: "the GR meters move too fast"), so the face filters it:
///
/// * **attack 8 ms** — a transient is caught but a single spiky sample cannot flash the meter;
/// * **release 350 ms** — the needle falls to 37 % in 350 ms and to 6 % in a second, so a phrase
///   reads instead of flickering;
/// * **peak hold 200 ms**, then the tick falls at 20 dB/s — long enough to read, and the number
///   and the needle agree again a quarter second later.
///
/// All of it is a one-pole in dB (so the movement is the same at 3 dB and at 20 dB), plus the
/// peak tick. `update` runs at the display's frame rate; [`GrBallistics::trace`] runs the same
/// filter over the engine's 60 Hz history for the display's GR trace.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GrBallistics {
    /// The needle's value in dB.
    level: f32,
    /// The peak tick's value in dB.
    peak: f32,
    /// Seconds left of the peak hold.
    hold: f32,
}

impl GrBallistics {
    /// The attack time constant, in seconds.
    pub const ATTACK_S: f32 = 0.008;
    /// The release time constant, in seconds.
    pub const RELEASE_S: f32 = 0.35;
    /// How long the peak tick stays where it is, in seconds.
    pub const HOLD_S: f32 = 0.2;
    /// How fast the peak tick falls once the hold is over, in dB per second.
    pub const PEAK_FALL_DB_PER_S: f32 = 20.0;
    /// The step the engine publishes its meter history at (60 Hz), for [`Self::trace`].
    pub const TRACE_STEP_S: f32 = 1.0 / 60.0;

    /// One frame: `raw` is the engine's gain reduction now in dB, `dt` the frame time. A bad
    /// number reads as no reduction, and nothing goes past the meter's 30 dB scale.
    pub fn update(&mut self, raw: f32, dt: f32) -> GrReading {
        let raw = if raw.is_finite() {
            raw.clamp(0.0, GR_METER_MAX_DB)
        } else {
            0.0
        };
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.25)
        } else {
            0.0
        };
        // Fast attack, slow release: one pole in dB, so the times are the same at any depth.
        let tau = if raw > self.level {
            Self::ATTACK_S
        } else {
            Self::RELEASE_S
        };
        let k = 1.0 - (-dt / tau).exp();
        self.level += (raw - self.level) * k;
        // The peak tick: hold a new peak, then let it fall at a readable rate.
        if raw >= self.peak {
            self.peak = raw;
            self.hold = Self::HOLD_S;
        } else if self.hold > 0.0 {
            self.hold = (self.hold - dt).max(0.0);
        } else {
            self.peak = (self.peak - Self::PEAK_FALL_DB_PER_S * dt).max(self.level);
        }
        self.peak = self.peak.max(self.level);
        GrReading {
            level: self.level,
            peak: self.peak,
        }
    }

    /// The display trace: the same filter run over a history of raw reductions (oldest first),
    /// one 60 Hz step apart. One display value per sample, in dB.
    pub fn trace(samples: &[f32]) -> Vec<f32> {
        let mut meter = Self::default();
        samples
            .iter()
            .map(|raw| meter.update(*raw, Self::TRACE_STEP_S).level)
            .collect()
    }

    /// A needle position as 0..=1 of the meter's 30 dB scale.
    pub fn fraction(level_db: f32) -> f32 {
        if level_db.is_finite() {
            (level_db / GR_METER_MAX_DB).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod ballistics_tests {
    use super::*;

    /// The display rate the pictures and the numbers below are stated for (60 fps).
    const DT: f32 = 1.0 / 60.0;

    /// Runs `frames` frames at `raw` dB and returns the last reading.
    fn run(meter: &mut GrBallistics, raw: f32, frames: usize) -> GrReading {
        (0..frames).fold(GrReading::default(), |_, _| meter.update(raw, DT))
    }

    #[test]
    fn the_gain_reduction_meter_attacks_fast_and_releases_slowly() {
        let mut meter = GrBallistics::default();
        // One 60 Hz frame of a 20 dB step: the 8 ms attack is already 88 % of the way.
        let first = meter.update(20.0, DT);
        assert!(
            (17.0..18.3).contains(&first.level),
            "first frame reads {:.2} dB",
            first.level
        );
        // Three frames (50 ms) and the needle is at the step.
        let settled = run(&mut meter, 20.0, 2);
        assert!(
            settled.level > 19.4,
            "50 ms in the needle is at {:.2} dB",
            settled.level
        );
        // Let go: the 350 ms release barely moves in 100 ms...
        let after_100ms = run(&mut meter, 0.0, 6);
        assert!(
            (13.5..16.5).contains(&after_100ms.level),
            "100 ms after the step the needle is at {:.2} dB",
            after_100ms.level
        );
        // ...has fallen to a few percent in a second, and is at silence after three.
        let after_1s = run(&mut meter, 0.0, 54);
        assert!(
            after_1s.level < 2.0,
            "one second after the step the needle is at {:.2} dB",
            after_1s.level
        );
        let after_3s = run(&mut meter, 0.0, 120);
        assert!(
            after_3s.level < 0.05,
            "three seconds after the step the needle is at {:.3} dB",
            after_3s.level
        );
    }

    #[test]
    fn the_peak_tick_holds_for_200_ms_then_falls_at_20_db_a_second() {
        let mut meter = GrBallistics::default();
        let full = run(&mut meter, 20.0, 30);
        assert!((full.peak - 20.0).abs() < 1e-3);
        // 150 ms after the reduction stops the tick has not moved...
        let held = run(&mut meter, 0.0, 9);
        assert!(
            (19.9..20.01).contains(&held.peak),
            "after 150 ms the tick is at {:.2} dB",
            held.peak
        );
        // ...at 250 ms it has fallen 50 ms at 20 dB/s (19 dB)...
        let at_250 = run(&mut meter, 0.0, 6);
        assert!(
            (18.4..19.6).contains(&at_250.peak),
            "after 250 ms the tick is at {:.2} dB",
            at_250.peak
        );
        // ...and at 500 ms it has fallen 300 ms (14 dB), still above the releasing needle.
        let at_500 = run(&mut meter, 0.0, 15);
        assert!(
            (13.2..14.8).contains(&at_500.peak),
            "after 500 ms the tick is at {:.2} dB",
            at_500.peak
        );
        assert!(at_500.peak > at_500.level);
    }

    #[test]
    fn a_bad_or_out_of_range_value_is_a_safe_needle() {
        // 45 dB of reduction is past the face's scale: the needle is full, not past it.
        let full = run(&mut GrBallistics::default(), 45.0, 120);
        assert_eq!(full.level, GR_METER_MAX_DB);
        assert_eq!(full.peak, GR_METER_MAX_DB);
        assert_eq!(GrBallistics::fraction(45.0), 1.0);
        // A stale or broken engine value is silence, never a needle below zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -9.0] {
            let reading = run(&mut GrBallistics::default(), bad, 60);
            assert_eq!(reading.level, 0.0, "{bad} reads {:.2} dB", reading.level);
            assert_eq!(reading.peak, 0.0);
        }
        assert_eq!(GrBallistics::fraction(GR_METER_MAX_DB), 1.0);
        assert_eq!(GrBallistics::fraction(15.0), 0.5);
        assert_eq!(GrBallistics::fraction(-3.0), 0.0);
        assert_eq!(GrBallistics::fraction(f32::NAN), 0.0);
    }

    #[test]
    fn the_trace_runs_the_same_filter_over_the_history() {
        // A 20 dB step at 60 Hz: the trace rises quickly and falls slowly, exactly like the
        // needle, and never past the scale.
        let raw: Vec<f32> = (0..30).map(|_| 20.0).chain((0..30).map(|_| 0.0)).collect();
        let trace = GrBallistics::trace(&raw);
        assert_eq!(trace.len(), raw.len());
        assert!(
            trace[4] > 19.0,
            "the trace takes {:.2} dB after 5 samples",
            trace[4]
        );
        assert!(
            (12.0..18.0).contains(&trace[35]),
            "five samples after letting go the trace is at {:.2} dB",
            trace[35]
        );
        assert!(
            trace[59] < 6.0,
            "half a second after letting go the trace is at {:.2} dB",
            trace[59]
        );
        assert!(trace.iter().all(|db| (0.0..=GR_METER_MAX_DB).contains(db)));
    }
}

// ---------------------------------------------------------------------------------------------
// Help mode
// ---------------------------------------------------------------------------------------------

/// The key under which the family's help mode is kept in egui's memory.
#[allow(deprecated)]
fn help_key() -> egui::Id {
    egui::Id::new("fx_look_help_mode")
}

/// Whether Help mode is on: hovering a control then explains it instead of showing its value.
pub fn help_mode(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<bool>(help_key()).unwrap_or(false))
}

/// Turns Help mode on or off, and asks for the repaint that shows the change.
pub fn set_help_mode(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(help_key(), on));
    ctx.request_repaint();
}

/// Adds a control's explanation when Help mode is on (and nothing when it is off, so the
/// existing `on_hover_text` of each control still wins).
#[allow(dead_code)]
pub fn help_hover(response: Response, ctx: &egui::Context, description: &str) -> Response {
    if help_mode(ctx) {
        response.on_hover_text(description)
    } else {
        response
    }
}

/// The window corner radius (mockup: 12 px).
pub const RADIUS_WINDOW: u8 = 12;
/// A glass panel's radius (mockup: 16 px).
pub const RADIUS_PANEL: u8 = 16;
/// The smaller floating panels (knee, meters): 14 px.
pub const RADIUS_FLOAT: u8 = 14;
/// Buttons and dropdowns: 7 px.
pub const RADIUS_BUTTON: u8 = 7;
/// Toggle track radius: 8 px.
#[allow(dead_code)]
pub const RADIUS_TOGGLE: u8 = 8;
/// Top bar height (mockup: 44 px).
pub const TOP_BAR_H: f32 = 44.0;
/// Bottom bar height (mockup: 34 px).
pub const BOTTOM_BAR_H: f32 = 34.0;
/// The simple windows' control panel (mockup: height 124, 14 px side margins, 48 px from the
/// bottom so the bottom bar and its 14 px gap fit below it).
pub const CONTROL_PANEL_H: f32 = 124.0;
pub const CONTROL_PANEL_SIDE: f32 = 14.0;
pub const CONTROL_PANEL_BOTTOM: f32 = 48.0;
/// The knob used in a simple window's control panel (mockup: 80 px).
pub const KNOB_SIZE: f32 = 80.0;
/// How many pixels of vertical drag cover the whole range (without Shift). The mockups call the
/// drag speed-sensitive; 180 px per full range matches the old windows' feel.
pub const DRAG_PX_FULL_RANGE: f32 = 180.0;
/// Shift makes a drag this many times slower.
pub const FINE_SPEED: f32 = 0.1;
/// The knob arc starts at 7 o'clock and sweeps 270° clockwise to 5 o'clock.
pub const ARC_START_DEG: f32 = 135.0;
/// The knob arc's sweep in degrees.
pub const ARC_SWEEP_DEG: f32 = 270.0;
/// Knob label tracking, `.14em` of the 9 px label.
pub const LABEL_TRACKING: f32 = 1.26;
/// Section title tracking, `.16em` of the 9 px title.
pub const SECTION_TRACKING: f32 = 1.44;

// ---------------------------------------------------------------------------------------------
// Painting helpers
// ---------------------------------------------------------------------------------------------

/// Blends two sRGB colours, `t` from 0 (`a`) to 1 (`b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied_const(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        channel(a.a(), b.a()),
    )
}

fn side_inset(rect: Rect, radius: CornerRadius, y0: f32, y1: f32, right: bool) -> f32 {
    let at = |y: f32| {
        let near_top = if right { radius.ne } else { radius.nw };
        let near_bottom = if right { radius.se } else { radius.sw };
        let mut inset: f32 = 0.0;
        let top = f32::from(near_top);
        if top > 0.0 && y < rect.top() + top {
            let dy = (rect.top() + top - y).abs();
            if dy < top {
                inset = inset.max(top - (top * top - dy * dy).sqrt());
            }
        }
        let bottom = f32::from(near_bottom);
        if bottom > 0.0 && y > rect.bottom() - bottom {
            let dy = (y - (rect.bottom() - bottom)).abs();
            if dy < bottom {
                inset = inset.max(bottom - (bottom * bottom - dy * dy).sqrt());
            }
        }
        inset
    };
    at(y0).max(at(y1))
}

/// A vertical gradient inside a rounded rectangle, built from one-pixel bands so it works with
/// plain egui shapes (no shader, no texture).
pub fn gradient_shape(rect: Rect, top: Color32, bottom: Color32, radius: CornerRadius) -> Shape {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Shape::Noop;
    }
    let slices = (rect.height().ceil() as usize).clamp(1, 400);
    let step = rect.height() / slices as f32;
    let mut shapes = Vec::with_capacity(slices);
    for i in 0..slices {
        let y0 = rect.top() + step * i as f32;
        let y1 = y0 + step;
        let t = (i as f32 + 0.5) / slices as f32;
        let left = side_inset(rect, radius, y0, y1, false);
        let right = side_inset(rect, radius, y0, y1, true);
        if left + right >= rect.width() {
            continue;
        }
        let band = Rect::from_min_max(
            pos2(rect.left() + left, y0.min(rect.bottom())),
            pos2(rect.right() - right, y1.min(rect.bottom())),
        );
        shapes.push(Shape::rect_filled(band, 0.0, mix(top, bottom, t)));
    }
    Shape::Vec(shapes)
}

/// The window background: the mockups' radial blue wash over the vertical slate gradient.
pub fn window_background(rect: Rect) -> Shape {
    let mut shapes = vec![gradient_shape(
        rect,
        tokens::bg_top(),
        tokens::bg_bottom(),
        CornerRadius::same(RADIUS_WINDOW),
    )];
    // radial-gradient(120% 70% at 50% 0%, rgba(91,155,255,.10), transparent 60%)
    shapes.push(ellipse_glow(
        pos2(rect.center().x, rect.top()),
        rect.width() * 0.60,
        rect.height() * 0.35,
        Color32::from_rgba_unmultiplied_const(91, 155, 255, 26),
        Color32::TRANSPARENT,
    ));
    Shape::Vec(shapes)
}

/// A soft elliptical glow, drawn as a triangle mesh fading to nothing at its edge.
fn ellipse_glow(center: Pos2, rx: f32, ry: f32, inner: Color32, outer: Color32) -> Shape {
    if rx <= 0.0 || ry <= 0.0 {
        return Shape::Noop;
    }
    const SEGMENTS: usize = 48;
    const RINGS: usize = 8;
    let mut mesh = Mesh::default();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: inner,
    });
    for ring in 1..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let color = mix(inner, outer, t);
        for segment in 0..SEGMENTS {
            let angle = segment as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: center + vec2(angle.cos() * rx * t, angle.sin() * ry * t),
                uv: egui::epaint::WHITE_UV,
                color,
            });
        }
    }
    let ring_start = |ring: usize| 1u32 + (ring as u32 - 1) * SEGMENTS as u32;
    for segment in 0..SEGMENTS {
        let a = ring_start(1) + segment as u32;
        let b = ring_start(1) + ((segment + 1) % SEGMENTS) as u32;
        mesh.add_triangle(0, a, b);
    }
    for ring in 2..=RINGS {
        for segment in 0..SEGMENTS {
            let a = ring_start(ring - 1) + segment as u32;
            let b = ring_start(ring - 1) + ((segment + 1) % SEGMENTS) as u32;
            let c = ring_start(ring) + segment as u32;
            let d = ring_start(ring) + ((segment + 1) % SEGMENTS) as u32;
            mesh.add_triangle(a, c, b);
            mesh.add_triangle(b, c, d);
        }
    }
    Shape::mesh(mesh)
}

/// Paints the window's top or bottom bar: a translucent vertical gradient with a hairline.
pub fn paint_bar(painter: &Painter, rect: Rect, top: bool) {
    let (a, b) = if top {
        (tokens::top_bar_top(), tokens::top_bar_bottom())
    } else {
        (tokens::bottom_bar_bottom(), tokens::bottom_bar_top())
    };
    let radius = if top {
        CornerRadius {
            nw: RADIUS_WINDOW,
            ne: RADIUS_WINDOW,
            sw: 0,
            se: 0,
        }
    } else {
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: RADIUS_WINDOW,
            se: RADIUS_WINDOW,
        }
    };
    let shape = gradient_shape(rect, a, b, radius);
    painter.add(shape);
    let hairline = if top {
        pos2(rect.bottom() - 0.5, rect.left())
    } else {
        pos2(rect.top() + 0.5, rect.left())
    };
    painter.line_segment(
        [hairline, hairline + vec2(rect.width(), 0.0)],
        Stroke::new(1.0, tokens::hairline()),
    );
}

/// Paints a glass panel: `rgba(19,25,35,.66)`, a 1 px white 8 % edge, a 1 px inner top highlight
/// and a soft drop shadow.
pub fn glass(painter: &Painter, rect: Rect, radius: u8) {
    let rounded = CornerRadius::same(radius);
    // The mockup's `0 18px 40px rgba(0,0,0,.45)` shadow, approximated by a few soft layers.
    for (offset, alpha) in [(10.0, 10u8), (6.0, 14), (3.0, 18)] {
        painter.rect_filled(
            rect.translate(vec2(0.0, offset)),
            rounded,
            Color32::from_black_alpha(alpha),
        );
    }
    painter.rect_filled(rect, rounded, tokens::glass());
    painter.rect_stroke(
        rect,
        rounded,
        Stroke::new(1.0, tokens::glass_edge()),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            pos2(rect.left() + f32::from(radius), rect.top() + 1.0),
            pos2(rect.right() - f32::from(radius), rect.top() + 1.0),
        ],
        Stroke::new(1.0, tokens::wash(18)),
    );
}

/// Draws a panel with a low-contrast caps title: a glass panel whose body sits below the title.
/// The body starts 8 px in from the sides and below the title, as the mockups' floating panels.
pub fn panel(ui: &Ui, rect: Rect, title: &str) -> Rect {
    glass(ui.painter(), rect, RADIUS_FLOAT);
    let title_pos = pos2(rect.left() + 10.0, rect.top() + 8.0);
    if !title.is_empty() {
        tracked_text(
            ui.painter(),
            pos2(title_pos.x, title_pos.y + 5.0),
            &title.to_uppercase(),
            FontId::proportional(9.0),
            tokens::label(),
            SECTION_TRACKING,
            TrackAlign::Left,
        );
    }
    Rect::from_min_max(
        pos2(rect.left() + 10.0, title_pos.y + 15.0),
        pos2(rect.right() - 10.0, rect.bottom() - 8.0),
    )
}

/// Where [`tracked_text`] anchors its run.
#[derive(Clone, Copy)]
pub enum TrackAlign {
    Left,
    Center,
    Right,
}

/// Paints text with letter spacing (`0.14em` / `0.16em` in the mockups), which egui's text API
/// does not expose. The glyphs are drawn one by one, so tracking is exact and kerning is skipped.
pub fn tracked_width(painter: &Painter, text: &str, font: &FontId, tracking: f32) -> f32 {
    let widths: f32 = text
        .chars()
        .map(|c| {
            painter
                .layout_no_wrap(c.to_string(), font.clone(), tokens::text())
                .size()
                .x
        })
        .sum();
    widths + tracking * text.chars().count().saturating_sub(1) as f32
}

pub fn tracked_text(
    painter: &Painter,
    at: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
    align: TrackAlign,
) {
    let width = tracked_width(painter, text, &font, tracking);
    let mut x = match align {
        TrackAlign::Left => at.x,
        TrackAlign::Center => at.x - width / 2.0,
        TrackAlign::Right => at.x - width,
    };
    for c in text.chars() {
        let galley = painter.layout_no_wrap(c.to_string(), font.clone(), color);
        let w = galley.size().x;
        painter.galley(pos2(x, at.y - galley.size().y / 2.0), galley, color);
        x += w + tracking;
    }
}

/// A mono value line (`JetBrains Mono` in the mockups; egui's monospace stands in).
pub fn mono_text(
    painter: &Painter,
    at: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    align: TrackAlign,
) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::monospace(size), color);
    let x = match align {
        TrackAlign::Left => at.x,
        TrackAlign::Center => at.x - galley.size().x / 2.0,
        TrackAlign::Right => at.x - galley.size().x,
    };
    painter.galley(pos2(x, at.y - galley.size().y / 2.0), galley, color);
}

/// An 11 px Inter-style label line.
pub fn label_text(painter: &Painter, at: Pos2, text: &str, color: Color32, align: TrackAlign) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), color);
    let x = match align {
        TrackAlign::Left => at.x,
        TrackAlign::Center => at.x - galley.size().x / 2.0,
        TrackAlign::Right => at.x - galley.size().x,
    };
    painter.galley(pos2(x, at.y - galley.size().y / 2.0), galley, color);
}

/// The Pro Wave mark: a rounded blue tile with our own white wave. Drawn at `size` px.
pub fn logo(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same((rect.width() * 6.5 / 22.0).round() as u8);
    painter.add(gradient_shape(
        rect,
        tokens::accent_light(),
        tokens::accent_deep(),
        radius,
    ));
    let w = rect.width();
    let h = rect.height();
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            // The mockup's two-hump wave: a damped sine in a 22-unit view Box.
            let x = rect.left() + w * (3.5 + 15.0 * t) / 22.0;
            let y = rect.top()
                + h * (11.0 - 4.5 * (t * std::f32::consts::TAU).sin() * (1.0 - 0.35 * t)) / 22.0;
            pos2(x, y)
        })
        .collect();
    painter.add(Shape::line(
        points,
        Stroke::new((w * 2.0 / 22.0).max(1.6), Color32::WHITE),
    ));
}

/// A 26×26 icon button (`rgba(255,255,255,.035)`, radius 7). The caller draws the glyph.
pub fn icon_button(ui: &mut Ui, rect: Rect, id: egui::Id) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), response.hovered(), 0.09);
    let painter = ui.painter();
    let fill = mix(tokens::wash(9), tokens::wash(22), hover);
    painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), fill);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A small, quiet button in the mockups' style (`rgba(255,255,255,.035)`, 24 px, radius 7).
#[allow(dead_code)]
pub fn button(ui: &mut Ui, text: &str) -> Response {
    button_sized(ui, text, 11.0, 24.0)
}

/// [`button`] with a chosen text size and height, for the primary/Advanced buttons.
pub fn button_sized(ui: &mut Ui, text: &str, size: f32, height: f32) -> Response {
    let font = FontId::proportional(size);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, tokens::text());
    let width = galley.size().x + 20.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.09);
    let painter = ui.painter();
    let fill = mix(tokens::wash(9), tokens::wash(24), hover);
    painter.rect_filled(rect, CornerRadius::same(RADIUS_BUTTON), fill);
    let ink = mix(tokens::label(), tokens::text(), hover);
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A dropdown-shaped button (`rgba(0,0,0,.28)`, radius 8) with a chevron; returns the response.
#[allow(dead_code)]
pub fn dropdown(ui: &mut Ui, text: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied_const(0, 0, 0, 71),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 15),
        ),
        StrokeKind::Inside,
    );
    tracked_text(
        painter,
        pos2(rect.left() + 11.0, rect.center().y),
        text,
        FontId::proportional(12.0),
        tokens::text(),
        0.0,
        TrackAlign::Left,
    );
    let c = pos2(rect.right() - 14.0, rect.center().y);
    painter.add(Shape::line(
        vec![
            c + vec2(-3.5, -2.0),
            c + vec2(0.0, 1.5),
            c + vec2(3.5, -2.0),
        ],
        Stroke::new(1.5, tokens::label()),
    ));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A dropdown-shaped control drawn straight into a painter (`rgba(0,0,0,.28)`, 26 px tall,
/// radius 8) with the label on the left and a chevron on the right. Used where the caller owns
/// the layout (the floating band panel). `enabled` fades it to the disabled ink.
pub fn dropdown_drawn(painter: &Painter, rect: Rect, text: &str, enabled: bool) {
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(0, 0, 0, 71),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, tokens::glass_edge()),
        StrokeKind::Inside,
    );
    let ink = if enabled {
        tokens::text()
    } else {
        tokens::faint()
    };
    tracked_text(
        painter,
        pos2(rect.left() + 11.0, rect.center().y),
        text,
        FontId::proportional(12.0),
        ink,
        0.0,
        TrackAlign::Left,
    );
    let c = pos2(rect.right() - 13.0, rect.center().y);
    painter.add(Shape::line(
        vec![
            c + vec2(-3.5, -2.0),
            c + vec2(0.0, 1.5),
            c + vec2(3.5, -2.0),
        ],
        Stroke::new(
            1.5,
            if enabled {
                tokens::label()
            } else {
                tokens::faint()
            },
        ),
    ));
}

/// A low-contrast caps section heading: 9 px, `label`, `.16em` tracking (mockup).
#[allow(dead_code)]
pub fn section_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    tracked_text(
        ui.painter(),
        pos2(rect.left(), rect.center().y),
        &text.to_uppercase(),
        FontId::proportional(9.0),
        tokens::label(),
        SECTION_TRACKING,
        TrackAlign::Left,
    );
}

// ---------------------------------------------------------------------------------------------
// Knob value maths (pure, testable)
// ---------------------------------------------------------------------------------------------

/// The position (0..=1) of `value` along `min..=max`; the inverse of [`from_norm`]. A `log`
/// range moves in equal steps of the logarithm (frequencies, times), as the engine's
/// `ParamInfo::to_norm` does.
pub fn to_norm(value: f32, min: f32, max: f32, log: bool) -> f32 {
    if !(max > min) {
        return 0.0;
    }
    let value = if value.is_finite() {
        value.clamp(min, max)
    } else {
        min
    };
    let norm = if log && min > 0.0 {
        (value / min).ln() / (max / min).ln()
    } else {
        (value - min) / (max - min)
    };
    norm.clamp(0.0, 1.0)
}

/// The value at position `norm` (0..=1) along `min..=max`; the inverse of [`to_norm`].
pub fn from_norm(norm: f32, min: f32, max: f32, log: bool) -> f32 {
    let norm = if norm.is_finite() {
        norm.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !(max > min) {
        return min;
    }
    if log && min > 0.0 {
        min * (max / min).powf(norm)
    } else {
        min + (max - min) * norm
    }
}

/// Puts `value` on the nearest whole step counted from `min` (a knob with a step, such as a
/// 0/1/2 mode switch). A step of zero or less leaves the value alone.
pub fn snap_value(value: f32, min: f32, step: f32) -> f32 {
    if step <= 0.0 || !value.is_finite() {
        value
    } else {
        min + ((value - min) / step).round() * step
    }
}

/// The value after dragging `dy` screen pixels (down is positive) from `value`.
pub fn drag_value(
    value: f32,
    dy: f32,
    fine: bool,
    min: f32,
    max: f32,
    log: bool,
    step: Option<f32>,
) -> f32 {
    let speed = if fine { FINE_SPEED } else { 1.0 };
    let norm = (to_norm(value, min, max, log) - dy / DRAG_PX_FULL_RANGE * speed).clamp(0.0, 1.0);
    let dragged = from_norm(norm, min, max, log);
    let snapped = step.map_or(dragged, |step| snap_value(dragged, min, step));
    snapped.clamp(min, max)
}

/// Where a knob's filled arc lies (0 = minimum or centre for a bipolar range, 1 = maximum).
pub fn arc_fraction(value: f32, min: f32, max: f32, log: bool) -> f32 {
    to_norm(value, min, max, log)
}

/// Whether a range is bipolar (a centre value reads better than a minimum).
pub fn bipolar(min: f32, max: f32) -> bool {
    min < 0.0 && max > 0.0
}

/// The point on the knob's 270° arc at `fraction` (0 = 7 o'clock, 0.5 = 12 o'clock, 1 = 5 o'clock).
pub fn arc_point(center: Pos2, radius: f32, fraction: f32) -> Pos2 {
    let degrees = ARC_START_DEG + ARC_SWEEP_DEG * fraction.clamp(0.0, 1.0);
    let angle = degrees.to_radians();
    center + vec2(angle.cos(), angle.sin()) * radius
}

fn arc_points(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let (from, to) = (from.min(to), from.max(to));
    let steps = (((to - from) * 90.0).ceil() as usize).clamp(2, 48);
    (0..=steps)
        .map(|i| arc_point(center, radius, from + (to - from) * i as f32 / steps as f32))
        .collect()
}

/// A round-capped arc, as the mockups' `stroke-linecap="round"`.
pub(crate) fn painted_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    from: f32,
    to: f32,
    stroke: Stroke,
) {
    if (to - from).abs() < 0.001 {
        return;
    }
    let points = arc_points(center, radius, from, to);
    let cap = stroke.width / 2.0;
    let color = stroke.color;
    painter.add(Shape::line(points.clone(), stroke));
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        painter.circle_filled(*first, cap, color);
        painter.circle_filled(*last, cap, color);
    }
}

/// The value text under a knob when the caller does not format it itself.
pub fn format_value(value: f32, unit: &str) -> String {
    match unit {
        "" => format!("{value:.2}"),
        "dB" => format!("{value:+.1} dB"),
        "Hz" if value.abs() >= 1000.0 => format!("{:.2} kHz", value / 1000.0),
        _ => format!("{value:.1} {unit}"),
    }
}

// ---------------------------------------------------------------------------------------------
// The knob
// ---------------------------------------------------------------------------------------------

/// What one [`knob`] shows and does.
pub struct KnobSpec<'a> {
    pub label: &'a str,
    pub value: &'a mut f32,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub log: bool,
    pub step: Option<f32>,
    pub unit: &'a str,
    /// The caller's own value text (the stock windows keep their existing wording).
    pub text: Option<&'a dyn Fn(f32) -> String>,
    /// The knob diameter, in points (the SVG's width in the mockups).
    pub size: f32,
    /// The arc colour; the mockups colour each EQ band's knob its band colour.
    pub accent: Color32,
    /// The cell width reserved in the knob rack; defaults to `size`.
    pub width: f32,
    pub enabled: bool,
    pub automated: bool,
    /// A longer explanation for Help mode; when absent the label and range are described.
    pub help: Option<&'a str>,
    /// The control is waiting for a MIDI CC (the MIDI-learn highlight).
    pub learning: bool,
}

#[allow(dead_code)]
impl<'a> KnobSpec<'a> {
    pub fn new(label: &'a str, value: &'a mut f32, min: f32, max: f32, default: f32) -> Self {
        Self {
            label,
            value,
            min,
            max,
            default,
            log: false,
            step: None,
            unit: "",
            text: None,
            size: KNOB_SIZE,
            accent: tokens::accent(),
            width: 0.0,
            enabled: true,
            automated: false,
            help: None,
            learning: false,
        }
    }

    pub fn log(mut self, log: bool) -> Self {
        self.log = log;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    pub fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    pub fn text(mut self, text: &'a dyn Fn(f32) -> String) -> Self {
        self.text = Some(text);
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = accent;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn automated(mut self, automated: bool) -> Self {
        self.automated = automated;
        self
    }

    pub fn help(mut self, help: &'a str) -> Self {
        self.help = Some(help);
        self
    }

    pub fn learning(mut self, learning: bool) -> Self {
        self.learning = learning;
        self
    }
}

/// The house knob, at the mockups' geometry: a lit cap inside a glowing 270° arc, a short line
/// indicator, a tracked caps label and a mono value below. Drag up/down to change, Shift-drag
/// for fine, double-click (or Cmd/Option-click) for the default, wheel for a step.
pub fn knob(ui: &mut Ui, spec: KnobSpec<'_>) -> Response {
    let KnobSpec {
        label,
        value,
        min,
        max,
        default,
        log,
        step,
        unit,
        text,
        size,
        accent,
        width,
        enabled,
        automated,
        help,
        learning,
    } = spec;

    let size = size.clamp(28.0, 96.0);
    let width = if width > 0.0 { width } else { size };
    // Mockup: SVG (size square), then a 1 px gap, the 9 px caps label and the 12 px mono value.
    let cell = vec2(width, size + 27.0);
    let (rect, mut response) = ui.allocate_exact_size(
        cell,
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );

    let mut v = *value;
    let mut changed = false;
    if enabled {
        if response.dragged() {
            let dy = response.drag_delta().y;
            if dy != 0.0 {
                let fine = ui.input(|input| input.modifiers.shift);
                v = drag_value(v, dy, fine, min, max, log, step);
                changed = true;
            }
        }
        let clicked_reset = response.clicked()
            && ui.input(|input| {
                input.modifiers.command || input.modifiers.mac_cmd || input.modifiers.alt
            });
        if response.double_clicked() || clicked_reset {
            v = step.map_or(default, |step| snap_value(default, min, step));
            changed = true;
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                if let Some(step) = step {
                    v = snap_value(v + scroll.signum() * step, min, step);
                } else {
                    let step = if ui.input(|input| input.modifiers.shift) {
                        0.004
                    } else {
                        0.02
                    };
                    let norm = (to_norm(v, min, max, log) + scroll.signum() * step).clamp(0.0, 1.0);
                    v = from_norm(norm, min, max, log);
                }
                changed = true;
            }
        }
        if changed {
            v = v.clamp(min, max);
            *value = v;
            response.mark_changed();
        }
    }

    let hot = enabled && (response.hovered() || response.dragged());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("knob_hover"), hot, 0.09);
    if hover > 0.0 && hover < 1.0 {
        ui.ctx().request_repaint();
    }

    let painter = ui.painter_at(rect);
    let center = pos2(rect.center().x, rect.top() + size / 2.0);
    let radius = size * 0.425; // mockup: 34 for an 80 px knob
    let cap = size * 0.3375; // mockup: 27 for an 80 px knob
    let norm = arc_fraction(v, min, max, log);
    let start = if bipolar(min, max) {
        arc_fraction(0.0, min, max, log)
    } else {
        0.0
    };
    let arc_color = if enabled { accent } else { tokens::faint() };
    let label_color = if !enabled {
        tokens::faint()
    } else {
        tokens::label()
    };
    let value_color = if !enabled {
        tokens::faint()
    } else if hot {
        tokens::curve()
    } else {
        tokens::text()
    };

    // Shadow under the whole knob (`circle r38 fill rgba(0,0,0,.30)`).
    painter.circle_filled(
        center + vec2(0.0, 1.0),
        size * 0.475,
        Color32::from_black_alpha(77),
    );
    // Track: the full 270°, `rgba(255,255,255,.08)`, 3.2 px, round caps.
    painted_arc(
        &painter,
        center,
        radius,
        ARC_START_DEG,
        ARC_START_DEG + ARC_SWEEP_DEG,
        Stroke::new(3.2, tokens::track()),
    );
    // Value glow: 5 px, opacity .60 idle / .90 hot, then the 3.2 px arc.
    let (from, to) = (start.min(norm), start.max(norm));
    if (to - from).abs() > 0.001 {
        painted_arc(
            &painter,
            center,
            radius,
            from,
            to,
            Stroke::new(5.0, arc_color.gamma_multiply(0.60 + 0.30 * hover)),
        );
        painted_arc(
            &painter,
            center,
            radius,
            from,
            to,
            Stroke::new(3.2, arc_color),
        );
    }
    // The hover ring: r = cap + 1, 2 px, accent at 35 %, blurred in the mockup.
    if hover > 0.01 {
        painter.circle_stroke(
            center,
            cap + 1.0,
            Stroke::new(2.0, arc_color.gamma_multiply(0.35 * hover)),
        );
    }
    // MIDI learn: a pulsing accent ring while the control waits for a CC.
    if learning {
        let t = ui.input(|i| i.time) as f32;
        let pulse = 0.55 + 0.45 * (t * 4.0).sin().abs();
        painter.circle_stroke(
            center,
            cap + 4.0,
            Stroke::new(2.0, tokens::accent().gamma_multiply(pulse)),
        );
        ui.ctx().request_repaint();
    }
    // Cap: shadow (`cy + 2`), then the radial fill #4a5468 → #2a3140 → #151a23.
    painter.circle_filled(center + vec2(0.0, 2.0), cap, Color32::from_black_alpha(140));
    painter.circle_filled(center, cap, Color32::from_rgb(0x15, 0x1a, 0x23));
    let lit_center = center - vec2(cap * 0.12, cap * 0.22); // cx 38 %, cy 28 %
    for (fraction, color) in [
        (0.95, Color32::from_rgb(0x23, 0x2a, 0x37)),
        (0.78, Color32::from_rgb(0x2a, 0x31, 0x40)),
        (0.52, Color32::from_rgb(0x33, 0x3c, 0x4e)),
        (0.28, Color32::from_rgb(0x41, 0x4b, 0x5f)),
        (0.10, Color32::from_rgb(0x4a, 0x54, 0x68)),
    ] {
        painter.circle_filled(lit_center, cap * fraction, color);
    }
    // Rim: 1 px, `rgba(255,255,255,.22)` at the top fading to `.02` (approximated by 40 alpha).
    painter.circle_stroke(
        center,
        cap - 0.5,
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 40),
        ),
    );
    // Indicator: 2.4 px, from 0.667 r to 0.907 r, round caps.
    let angle = (ARC_START_DEG + ARC_SWEEP_DEG * norm).to_radians();
    let direction = vec2(angle.cos(), angle.sin());
    let line_from = center + direction * (cap * 0.667);
    let line_to = center + direction * (cap * 0.907);
    let ink = if enabled {
        tokens::text()
    } else {
        tokens::label()
    };
    painter.line_segment([line_from, line_to], Stroke::new(2.4, ink));
    painter.circle_filled(line_from, 1.2, ink);
    painter.circle_filled(line_to, 1.2, ink);

    if automated {
        // The mockup's dot sits at the top-right of the cell (67, 9 of 76).
        painter.circle_filled(
            pos2(rect.right() - 9.0, rect.top() + 9.0),
            3.0,
            tokens::accent(),
        );
    }

    // Below the knob, as in every mockup: TRACKED CAPS label, then the mono value.
    tracked_text(
        &painter,
        pos2(center.x, rect.top() + size + 7.0),
        &label.to_uppercase(),
        FontId::proportional(9.0),
        label_color,
        LABEL_TRACKING,
        TrackAlign::Center,
    );
    let shown = match text {
        Some(format) => format(v),
        None => format_value(v, unit),
    };
    mono_text(
        &painter,
        pos2(center.x, rect.top() + size + 19.0),
        &shown,
        12.0,
        value_color,
        TrackAlign::Center,
    );

    if learning {
        response = response.on_hover_text(crate::i18n::trf("{}: waiting for a MIDI CC", &[&label]));
    } else if help_mode(ui.ctx()) {
        let explanation = help.map_or_else(
            || {
                let range = if max > min {
                    // The trailing space is added outside the translated text: a translation
                    // file cannot keep a trailing space (the parser trims both sides).
                    format!(
                        "{} ",
                        crate::i18n::trf("Range {} to {} {}.", &[&min, &max, &unit])
                    )
                } else {
                    String::new()
                };
                crate::i18n::trf(
                    "{}: {}. {}Drag up or down to change, Shift for fine, double-click to reset.",
                    &[&label, &shown, &range],
                )
            },
            |h| crate::i18n::trf("{}: {}. {}", &[&label, &shown, &h]),
        );
        response = response.on_hover_text(explanation);
    } else if enabled {
        response = response.on_hover_text(crate::i18n::trf("{}: {}", &[&label, &shown]));
    }
    response
}

// ---------------------------------------------------------------------------------------------
// Toggle and segmented control
// ---------------------------------------------------------------------------------------------

/// The family pill toggle: 28×16 track, 12 px white knob, accent gradient when on, label after
/// the switch (mockups' `[switch] On`). Animates the knob over 90 ms.
#[allow(dead_code)]
pub fn toggle(ui: &mut Ui, on: bool, label: &str) -> Response {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font,
        if on { tokens::text() } else { tokens::label() },
    );
    let (rect, response) =
        ui.allocate_exact_size(vec2(28.0 + 8.0 + galley.size().x, 20.0), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("toggle"), on, 0.09);
    let painter = ui.painter();
    let switch = Rect::from_min_size(pos2(rect.left(), rect.center().y - 8.0), vec2(28.0, 16.0));
    let track = CornerRadius::same(RADIUS_TOGGLE);
    if t > 0.01 {
        // `0 0 10px rgba(91,155,255,.45)` glow, approximated by soft rounded layers.
        for (grow, alpha) in [(4.0, 18), (2.0, 30), (0.0, 45)] {
            painter.rect_filled(
                switch.expand(grow),
                track,
                Color32::from_rgba_unmultiplied_const(91, 155, 255, (alpha as f32 * t) as u8),
            );
        }
    }
    painter.rect_filled(
        switch,
        track,
        if t > 0.0 {
            mix(tokens::wash(26), tokens::accent_deep(), t)
        } else {
            tokens::wash(26)
        },
    );
    if t > 0.0 {
        painter.rect_filled(
            switch,
            track,
            mix(tokens::accent(), tokens::accent_deep(), 0.5).gamma_multiply(t),
        );
    }
    let knob_x = switch.left() + 8.0 + t * 12.0;
    painter.circle_filled(pos2(knob_x, switch.center().y), 6.0, Color32::WHITE);
    painter.galley(
        pos2(
            switch.right() + 8.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        mix(tokens::label(), tokens::text(), t),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// The padding inside a segmented item around its text (mockup: 22 px at the 11 px face size).
const SEGMENT_PAD: f32 = 22.0;

/// A segmented control in the mockups' style: a sunken track (height 26, radius 8) with a lit
/// item (height 22, radius 6). Returns the item clicked.
pub fn segmented(ui: &mut Ui, id: egui::Id, items: &[&str], lit: usize) -> Option<usize> {
    segmented_impl(ui, id, items, lit, None)
}

/// [`segmented`], with a Help-mode description on every item. `help` is already translated by
/// the caller; hovering an item always names it, and with Help mode on it also explains what
/// the choice does.
pub fn segmented_help(
    ui: &mut Ui,
    id: egui::Id,
    items: &[&str],
    lit: usize,
    help: &str,
) -> Option<usize> {
    segmented_impl(ui, id, items, lit, Some(help))
}

fn segmented_impl(
    ui: &mut Ui,
    id: egui::Id,
    items: &[&str],
    lit: usize,
    help: Option<&str>,
) -> Option<usize> {
    let widths = segment_widths(ui.painter(), items, 11.0);
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 26.0), Sense::hover());
    let painter = ui.painter_at(rect);
    segmented_track(&painter, rect);
    let mut x = rect.left() + 2.0;
    let mut picked = None;
    for (k, (item, w)) in items.iter().zip(&widths).enumerate() {
        let item_rect = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(*w, 22.0));
        let response = ui.interact(item_rect, id.with(k), Sense::click());
        segmented_item(
            &painter,
            item_rect,
            item,
            11.0,
            k == lit,
            response.hovered(),
        );
        let response = match help {
            Some(help) if help_mode(ui.ctx()) => {
                let args: [&dyn std::fmt::Display; 2] = [item, &help];
                response.on_hover_text(crate::i18n::trf("{}: {}", &args))
            }
            Some(_) => response.on_hover_text(*item),
            None => response,
        };
        if response.clicked() {
            picked = Some(k);
        }
        x += w;
    }
    picked
}

/// The per-item widths of a segmented control at `font_size`: the text plus its padding.
fn segment_widths(painter: &Painter, items: &[&str], font_size: f32) -> Vec<f32> {
    let font = FontId::proportional(font_size);
    items
        .iter()
        .map(|t| {
            painter
                .layout_no_wrap(t.to_string(), font.clone(), tokens::text())
                .size()
                .x
                + SEGMENT_PAD
        })
        .collect()
}

/// The width a segmented control showing `items` at `font_size` needs, the track's 2 px
/// padding on each side included.
pub fn segmented_width(painter: &Painter, items: &[&str], font_size: f32) -> f32 {
    segment_widths(painter, items, font_size)
        .iter()
        .sum::<f32>()
        + 4.0
}

/// The sunken track of a segmented control at `rect` (`rgba(0,0,0,.28)`, radius 8, a hairline
/// edge). Draw the items with [`segmented_item`] on top.
pub fn segmented_track(painter: &Painter, rect: Rect) {
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied_const(0, 0, 0, 71),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 10),
        ),
        StrokeKind::Inside,
    );
}

/// One item of a segmented control at `rect`: the lit item gets the accent gradient and a
/// highlight along its top, a hovered one a faint wash.
pub fn segmented_item(
    painter: &Painter,
    rect: Rect,
    label: &str,
    font_size: f32,
    lit: bool,
    hovered: bool,
) {
    if lit {
        painter.add(gradient_shape(
            rect,
            Color32::from_rgba_unmultiplied_const(91, 155, 255, 87),
            Color32::from_rgba_unmultiplied_const(47, 111, 216, 77),
            CornerRadius::same(6),
        ));
        painter.line_segment(
            [
                pos2(rect.left() + 4.0, rect.top() + 1.0),
                pos2(rect.right() - 4.0, rect.top() + 1.0),
            ],
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied_const(255, 255, 255, 36),
            ),
        );
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(6), tokens::wash(10));
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font_size),
        if lit { tokens::text() } else { tokens::label() },
    );
}

/// The item rectangles a segmented control's `items` occupy inside `track` at `font_size`, for
/// a caller that draws with the pieces itself (the bottom bar's own selector).
pub fn segmented_item_rects(
    painter: &Painter,
    track: Rect,
    items: &[&str],
    font_size: f32,
) -> Vec<Rect> {
    let widths = segment_widths(painter, items, font_size);
    let mut x = track.left() + 2.0;
    widths
        .iter()
        .map(|w| {
            let rect = Rect::from_min_size(pos2(x, track.top() + 2.0), vec2(*w, 22.0));
            x += w;
            rect
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Window frame
// ---------------------------------------------------------------------------------------------

/// The key a window's reserved background shape is kept under, for [`finish_window`].
fn background_key(ui: &Ui) -> egui::Id {
    ui.scope_id().with("fx_look_window_background")
}

/// Starts a stock plug-in window's body: reserves the background behind the content and returns
/// the frame the content sits in. It has no padding; the window lays its own top bar out at the
/// very edge. Call [`finish_window`] with the body's rect once the content is laid out.
pub fn window_frame(ui: &mut Ui) -> Frame {
    let index = ui.painter().add(Shape::Noop).0;
    ui.ctx()
        .data_mut(|data| data.insert_temp(background_key(ui), index));
    Frame::NONE
}

/// Fills in the window background reserved by [`window_frame`] and paints the 1 px inset ring
/// (`rgba(255,255,255,.06)`) on top of the content, as the mockups' root box-shadow does.
pub fn finish_window(ui: &Ui, body: Rect) {
    let Some(index) = ui
        .ctx()
        .data_mut(|data| data.remove_temp::<usize>(background_key(ui)))
    else {
        return;
    };
    ui.painter()
        .set(egui::layers::ShapeIdx(index), window_background(body));
    ui.painter().rect_stroke(
        body,
        CornerRadius::same(RADIUS_WINDOW),
        Stroke::new(1.0, tokens::wash(15)),
        StrokeKind::Inside,
    );
}

/// The outer chrome of a stock plug-in window: an opaque dark fill and the 12 px radius. The
/// background gradient and the ring are drawn by [`finish_window`].
pub fn window_chrome() -> Frame {
    Frame::NONE
        .fill(tokens::bg_bottom())
        .corner_radius(CornerRadius::same(RADIUS_WINDOW))
        .inner_margin(egui::Margin::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linear_range_maps_back_and_forth() {
        assert!((to_norm(0.0, -18.0, 18.0, false) - 0.5).abs() < 1e-6);
        assert!((to_norm(-18.0, -18.0, 18.0, false) - 0.0).abs() < 1e-6);
        assert!((to_norm(18.0, -18.0, 18.0, false) - 1.0).abs() < 1e-6);
        assert!((from_norm(0.5, -18.0, 18.0, false) - 0.0).abs() < 1e-6);
        for i in 0..=20 {
            let norm = i as f32 / 20.0;
            let value = from_norm(norm, -30.0, 30.0, false);
            assert!((to_norm(value, -30.0, 30.0, false) - norm).abs() < 1e-5);
        }
    }

    #[test]
    fn a_log_range_moves_in_equal_ratios() {
        let middle = from_norm(0.5, 20.0, 20_000.0, true);
        assert!((middle - 632.455_5).abs() < 0.01, "middle was {middle}");
        assert!((to_norm(632.455_5, 20.0, 20_000.0, true) - 0.5).abs() < 1e-4);
        let a = from_norm(0.25, 20.0, 20_000.0, true);
        let b = from_norm(0.35, 20.0, 20_000.0, true);
        let c = from_norm(0.45, 20.0, 20_000.0, true);
        assert!(((b / a) - (c / b)).abs() < 1e-3);
    }

    #[test]
    fn mapping_clamps_and_survives_non_finite_values() {
        assert_eq!(to_norm(100.0, 0.0, 10.0, false), 1.0);
        assert_eq!(to_norm(-100.0, 0.0, 10.0, false), 0.0);
        assert_eq!(to_norm(f32::NAN, 0.0, 10.0, false), 0.0);
        assert_eq!(from_norm(-1.0, 0.0, 10.0, false), 0.0);
        assert_eq!(from_norm(2.0, 0.0, 10.0, false), 10.0);
        assert_eq!(from_norm(f32::NAN, 0.0, 10.0, false), 0.0);
    }

    #[test]
    fn dragging_up_raises_the_value_and_shift_is_ten_times_finer() {
        let up = drag_value(0.0, -18.0, false, -18.0, 18.0, false, None);
        assert!((up - 3.6).abs() < 1e-4, "up was {up}");
        let fine = drag_value(0.0, -18.0, true, -18.0, 18.0, false, None);
        assert!((fine - 0.36).abs() < 1e-4, "fine was {fine}");
        assert!(drag_value(0.0, 18.0, false, -18.0, 18.0, false, None) < 0.0);
        assert_eq!(
            drag_value(-18.0, -180.0, false, -18.0, 18.0, false, None),
            18.0
        );
        assert_eq!(
            drag_value(17.0, -100.0, false, -18.0, 18.0, false, None),
            18.0
        );
        assert_eq!(
            drag_value(-17.0, 100.0, false, -18.0, 18.0, false, None),
            -18.0
        );
    }

    #[test]
    fn a_stepped_knob_snaps_and_stays_in_range() {
        assert_eq!(snap_value(1.4, 0.0, 1.0), 1.0);
        assert_eq!(snap_value(1.6, 0.0, 1.0), 2.0);
        assert_eq!(snap_value(-0.4, 0.0, 1.0), -0.0);
        assert_eq!(snap_value(4.4, 2.0, 2.0), 4.0);
        for dy in [-200.0, -37.0, -1.0, 1.0, 37.0, 200.0] {
            let v = drag_value(1.0, dy, false, 0.0, 2.0, false, Some(1.0));
            assert_eq!(v, v.round(), "drag {dy} landed on {v}");
            assert!((0.0..=2.0).contains(&v));
        }
        assert_eq!(
            drag_value(0.2, -1000.0, false, 0.0, 2.0, false, Some(1.0)),
            2.0
        );
    }

    #[test]
    fn the_arc_starts_at_seven_oclock_and_tops_out_at_five() {
        let c = Pos2::ZERO;
        let start = arc_point(c, 10.0, 0.0);
        let top = arc_point(c, 10.0, 0.5);
        let end = arc_point(c, 10.0, 1.0);
        assert!(start.x < 0.0 && start.y > 0.0, "start was {start:?}");
        assert!(top.y < 0.0 && top.x.abs() < 1e-4, "top was {top:?}");
        assert!(end.x > 0.0 && end.y > 0.0, "end was {end:?}");
        assert_eq!(arc_fraction(0.0, -18.0, 18.0, false), 0.5);
        assert_eq!(arc_fraction(-18.0, -18.0, 18.0, false), 0.0);
        assert!(bipolar(-18.0, 18.0));
        assert!(!bipolar(0.0, 24.0));
    }

    #[test]
    fn a_double_click_returns_the_default() {
        use crate::ui_test::Harness;
        let mut harness = Harness::new(320.0, 240.0);
        let mut value = 0.8f32;
        let mut seen = false;
        {
            let mut run = |harness: &mut Harness, events: Vec<egui::Event>| -> Pos2 {
                let mut center = Pos2::ZERO;
                harness.frame(events, |ui| {
                    let spec = KnobSpec::new("Gain", &mut value, 0.0, 1.0, 0.25);
                    let response = knob(ui, spec);
                    center = response.rect.center();
                    seen |= response.changed();
                });
                center
            };
            let click = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let center = run(&mut harness, vec![]);
            run(&mut harness, vec![egui::Event::PointerMoved(center)]);
            run(
                &mut harness,
                vec![click(center, true), click(center, false)],
            );
            run(
                &mut harness,
                vec![click(center, true), click(center, false)],
            );
            run(&mut harness, vec![]);
        }
        assert!(seen, "the knob did not report a change");
        assert!(
            (value - 0.25).abs() < 1e-6,
            "double-click must return the default, got {value}"
        );
    }

    #[test]
    fn a_locked_knob_shows_but_does_not_move() {
        use crate::ui_test::Harness;
        let mut harness = Harness::new(320.0, 240.0);
        let mut value = 0.8f32;
        {
            let mut run = |harness: &mut Harness, events: Vec<egui::Event>| -> Pos2 {
                let mut center = Pos2::ZERO;
                harness.frame(events, |ui| {
                    let spec = KnobSpec::new("Gain", &mut value, 0.0, 1.0, 0.25).enabled(false);
                    let response = knob(ui, spec);
                    center = response.rect.center();
                    assert!(!response.changed());
                });
                center
            };
            let click = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let center = run(&mut harness, vec![]);
            run(&mut harness, vec![egui::Event::PointerMoved(center)]);
            run(&mut harness, vec![click(center, true)]);
            run(&mut harness, vec![click(center, false)]);
        }
        assert!((value - 0.8).abs() < 1e-6, "a locked knob moved to {value}");
    }

    #[test]
    fn a_segmented_control_reports_the_item_clicked() {
        use crate::ui_test::Harness;
        let items = ["1/4", "1/4 D", "1/4 T"];
        let id = egui::Id::new("segmented_click_test");
        let mut harness = Harness::new(400.0, 80.0);
        let mut picked = None;
        let mut rect = Rect::NOTHING;
        harness.frame(vec![], |ui| {
            seg(ui, id, &items, 1, &mut picked);
            rect = ui.min_rect();
        });
        assert!(rect.width() > 100.0, "the control laid out: {rect:?}");
        // The first item starts 2 px inside the track; its text is centred in its own pad.
        let first = pos2(rect.left() + 22.0, rect.center().y);
        harness.click(first, |ui| seg(ui, id, &items, 1, &mut picked));
        assert_eq!(picked, Some(0), "the first item was clicked");
        // The middle item, whose lit state does not swallow the click.
        let middle = pos2(rect.left() + 64.0, rect.center().y);
        picked = None;
        harness.click(middle, |ui| seg(ui, id, &items, 1, &mut picked));
        assert_eq!(picked, Some(1), "the second item was clicked");
        // Nothing clicked: nothing reported.
        picked = None;
        harness.frame(vec![], |ui| seg(ui, id, &items, 1, &mut picked));
        assert_eq!(picked, None);
    }

    /// Draws the help-aware segmented control and records what it reported.
    fn seg(ui: &mut Ui, id: egui::Id, items: &[&str], lit: usize, picked: &mut Option<usize>) {
        if let Some(item) = segmented_help(ui, id, items, lit, "The note value.") {
            *picked = Some(item);
        }
    }
}
