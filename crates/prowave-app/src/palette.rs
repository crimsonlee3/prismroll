//! The main window's five palettes — Dark, Light, Black (night mode), **Pro Wave Classic**
//! (the app's own look before the design pass) and **Horizon** (the round-3 design) — and the
//! coloured mixer setting (design handoff 2, §2 and §8b E9).
//!
//! The three design palettes' numbers are the design's, token for token (`claude/plugin-design/
//! round2/generators/gen4_main.py`, `PAL`): the generator wins where the handoff's table and the
//! boards differ. [`CLASSIC`] is not from the design: it is the old app's own palette recovered
//! from git (`git show 2d236fd^:crates/prowave-app/src/theme.rs` and the area modules at that
//! commit), placed on the new token set — the old **colours** on the new **structure**; the
//! layout is not rewound.
//! The palette is a user setting, remembered in `<config>/prowave/appearance.txt`, and the
//! chrome reads it every frame, so switching changes the window at once.
//!
//! Two more things live here because the whole chrome needs them:
//!
//! - the **fixed colours** (transport states, Mute/Solo/Arm, Aux/Output/Master/VCA), which are
//!   the same in every palette and always win over a track-colour tint;
//! - the **coloured-strip tints** (body = track colour 13 % over `app`, name plate 25 %), and
//!   the WCAG contrast maths the tests measure them with.
use egui::Color32;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Once;

/// Which of the five palettes the app draws in. "Night mode" is [`PaletteId::Black`];
/// [`PaletteId::Classic`] is the app's own look from before the design pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteId {
    Dark,
    Light,
    Black,
    /// The original Pro Wave look (the app before the design rounds), recovered from git.
    Classic,
    /// The round-3 look: graphite surfaces, panels floating on a 12 px gutter, one blue accent.
    /// Declared last so the number saved for the older palettes does not change.
    Horizon,
}

impl PaletteId {
    pub const ALL: [PaletteId; 5] = [
        PaletteId::Horizon,
        PaletteId::Dark,
        PaletteId::Light,
        PaletteId::Black,
        PaletteId::Classic,
    ];

    /// The name the Settings window shows (translated by the caller where it is drawn).
    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::Black => "Black Mode",
            Self::Classic => "Pro Wave Classic",
            Self::Horizon => "Horizon",
        }
    }

    /// The lower-case name saved in the settings file, and the one `PROWAVE_PALETTE` takes.
    pub fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Black => "black",
            Self::Classic => "classic",
            Self::Horizon => "horizon",
        }
    }

    pub fn from_key(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            // "night" is the name Traven uses for the Black palette.
            "black" | "night" => Some(Self::Black),
            // "og" is how Traven asks for the original look; the picture scripts may pass it.
            "classic" | "og" | "pro wave classic" => Some(Self::Classic),
            // The round-3 boards call it Horizon; "round 3" and "r3" are how the design notes do.
            "horizon" | "round 3" | "round3" | "r3" => Some(Self::Horizon),
            _ => None,
        }
    }

    pub fn is_light(self) -> bool {
        self == Self::Light
    }

    /// `true` for the Black (night) palette, where the coloured mixer is the default.
    pub fn is_black(self) -> bool {
        self == Self::Black
    }

    /// `true` for the original Pro Wave look: the flat grey chrome before the design pass.
    #[allow(dead_code)]
    pub fn is_classic(self) -> bool {
        self == Self::Classic
    }

    /// The plug-in windows' theme for this palette: the plug-in family has a dark and a light
    /// theme, and the original Pro Wave look was dark, so everything but Light maps to Dark.
    pub fn plugin_theme(self) -> crate::fx_look::theme::Theme {
        if self.is_light() {
            crate::fx_look::theme::Theme::Light
        } else {
            crate::fx_look::theme::Theme::Dark
        }
    }
}

/// One palette's colours, as the design's table gives them. Alpha colours are stored
/// unmultiplied, so they blend over whatever is beneath (a lane, a panel, a tinted strip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub app: Color32,
    pub bar: Color32,
    pub panel: Color32,
    pub raise_: Color32,
    pub ctrl: Color32,
    pub ctrl_hi: Color32,
    pub well: Color32,
    pub hair: Color32,
    pub hair2: Color32,
    pub text: Color32,
    pub label: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub sel: Color32,
    pub hover: Color32,
    pub lane: Color32,
    pub lane_alt: Color32,
    pub lcd_top: Color32,
    pub lcd_bottom: Color32,
    /// The share of a track's colour in a region's fill (Dark .30, Light .26, Black .28).
    pub region_a: f32,
    /// The share of a track's colour in a region's header strip.
    pub region_h: f32,
    pub region_txt: Color32,
    /// A plug-in slot that is on (track colour in the coloured mixer).
    pub slot: Color32,
    pub slot_bd: Color32,
    /// An empty slot, and a not-installed plug-in's slot.
    pub slot_e: Color32,
    /// The automation "Read" text, and the light-on-orange "Touch/Latch" text.
    pub read_text: Color32,
    pub monitor_text: Color32,
    /// The faint top-edge highlight under raised controls.
    pub shadow: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

/// The design's Dark palette: today's look, finished (handoff §2, first column).
pub const DARK: Palette = Palette {
    app: rgb(0x0a, 0x0d, 0x13),
    bar: rgb(0x0d, 0x11, 0x18),
    panel: rgb(0x0f, 0x14, 0x1c),
    raise_: rgb(0x15, 0x1b, 0x25),
    ctrl: rgb(0x1b, 0x22, 0x30),
    ctrl_hi: rgb(0x24, 0x2e, 0x3e),
    well: rgb(0x07, 0x0a, 0x0f),
    hair: rgba(255, 255, 255, 18),
    hair2: rgba(255, 255, 255, 31),
    text: rgb(0xee, 0xf2, 0xf8),
    label: rgb(0x97, 0xa3, 0xb8),
    dim: rgb(0x64, 0x70, 0x8a),
    accent: rgb(0x5b, 0x9b, 0xff),
    accent_text: rgb(0xcf, 0xe0, 0xff),
    sel: rgba(91, 155, 255, 36),
    hover: rgba(255, 255, 255, 9),
    lane: rgb(0x0b, 0x0f, 0x15),
    lane_alt: rgb(0x0d, 0x12, 0x19),
    lcd_top: rgb(0x06, 0x09, 0x0e),
    lcd_bottom: rgb(0x0a, 0x0f, 0x16),
    region_a: 0.30,
    region_h: 0.62,
    region_txt: rgb(0x0b, 0x0f, 0x15),
    slot: rgba(91, 155, 255, 46),
    slot_bd: rgba(91, 155, 255, 97),
    slot_e: rgba(255, 255, 255, 9),
    read_text: rgb(0x5e, 0xe3, 0x9a),
    monitor_text: rgb(0xff, 0xb5, 0x47),
    shadow: rgba(255, 255, 255, 10),
};

/// The Light palette: paper-cool surfaces, ink text, the same accent family.
// Softened 2026-12-13 (Traven: the white look was "killing your eyes"): no pure white,
// greyer grounds, stronger lines.
pub const LIGHT: Palette = Palette {
    app: rgb(0xc9, 0xce, 0xd6),
    bar: rgb(0xd5, 0xd9, 0xe0),
    panel: rgb(0xdd, 0xe1, 0xe7),
    raise_: rgb(0xe8, 0xeb, 0xef),
    ctrl: rgb(0xcf, 0xd4, 0xdc),
    ctrl_hi: rgb(0xc3, 0xc9, 0xd2),
    well: rgb(0xe6, 0xe9, 0xed),
    hair: rgba(15, 23, 42, 40),
    hair2: rgba(15, 23, 42, 70),
    text: rgb(0x11, 0x18, 0x27),
    label: rgb(0x3d, 0x46, 0x56),
    dim: rgb(0x68, 0x72, 0x82),
    accent: rgb(0x2f, 0x6f, 0xd8),
    accent_text: rgb(0x1d, 0x4f, 0xa8),
    sel: rgba(47, 111, 216, 31),
    hover: rgba(15, 23, 42, 9),
    lane: rgb(0xd9, 0xdd, 0xe3),
    lane_alt: rgb(0xd2, 0xd7, 0xde),
    lcd_top: rgb(0xe6, 0xe9, 0xed),
    lcd_bottom: rgb(0xda, 0xde, 0xe4),
    region_a: 0.26,
    region_h: 0.78,
    region_txt: rgb(0x0b, 0x12, 0x20),
    slot: rgba(47, 111, 216, 36),
    slot_bd: rgba(47, 111, 216, 102),
    slot_e: rgba(15, 23, 42, 11),
    read_text: rgb(0x16, 0x80, 0x4a),
    monitor_text: rgb(0xa3, 0x5f, 0x00),
    shadow: rgba(255, 255, 255, 204),
};

/// The Black (night) palette — "Black Mode": the flat, matte charcoal of Traven's Black Mode
/// pack (`ProWave_BlackMode_Slint_UI_Pack/layout.json`, `theme_colors`, 2026-12-13), token for
/// token where the pack names one. Logic's dark chrome with FL's coloured regions: solid track
/// colours on the regions, the name plates and the region headers, everything else charcoal.
pub const BLACK: Palette = Palette {
    // Measured from the approved boards (reference_mockups/*.png, 2026-12-13): a lifted
    // charcoal with lighter controls, for more contrast than the pack's token table.
    // Window behind the panels.
    app: rgb(0x11, 0x14, 0x19),
    // The bars (transport, status).
    bar: rgb(0x1d, 0x20, 0x26),
    // Panels and strip bodies.
    panel: rgb(0x21, 0x24, 0x2b),
    raise_: rgb(0x2a, 0x2e, 0x36),
    // Controls (pills, buttons) and their hover.
    ctrl: rgb(0x33, 0x37, 0x41),
    ctrl_hi: rgb(0x40, 0x45, 0x4f),
    well: rgb(0x11, 0x14, 0x1b),
    hair: rgb(0x2e, 0x32, 0x3b),
    hair2: rgb(0x3e, 0x43, 0x4d),
    text: rgb(0xf5, 0xf7, 0xfa),
    label: rgb(0xa9, 0xb2, 0xc0),
    dim: rgb(0x76, 0x7f, 0x8d),
    // accent_play_blue
    accent: rgb(0x25, 0x63, 0xeb),
    accent_text: rgb(0xbf, 0xd4, 0xff),
    sel: rgba(37, 99, 235, 46),
    hover: rgba(255, 255, 255, 10),
    lane: rgb(0x15, 0x19, 0x1c),
    lane_alt: rgb(0x18, 0x1c, 0x20),
    lcd_top: rgb(0x14, 0x17, 0x1d),
    lcd_bottom: rgb(0x16, 0x19, 0x1e),
    // Solid regions, as the arrange board: the body is most of the track colour and the
    // header all of it, with white names.
    region_a: 0.62,
    region_h: 0.96,
    region_txt: rgb(0xff, 0xff, 0xff),
    slot: rgba(37, 99, 235, 46),
    slot_bd: rgba(37, 99, 235, 110),
    slot_e: rgba(255, 255, 255, 9),
    read_text: rgb(0x6e, 0xe7, 0xa8),
    monitor_text: rgb(0xf5, 0x9e, 0x0b),
    shadow: rgba(255, 255, 255, 12),
};

/// **Pro Wave Classic**: the app's own look from before the design pass, recovered from git at
/// the commit just before the palette work (`2d236fd`, whose parent is `e7c9338`). It puts the
/// old **colours** on the new token set — the new structure (metrics, radii, gradients, the
/// coloured-strip machinery) stays exactly as the design built it. The layout is not rewound.
///
/// The old app had more greys than the design's tokens: it painted its header rows, panels,
/// toolbars and strips each with their own constant. Where two old constants collapse into one
/// new token, the value is the old constant that dominates that token, noted on the field. The
/// fixed colours (Mute/Solo/Arm/Play/Cycle, Aux/Out/Master/VCA and the meters) are shared by
/// every palette and stay the design system's, as the handoff requires.
pub const CLASSIC: Palette = Palette {
    // Old `mixer.rs` `MIXER_BG 0x333333`: the mixer's backdrop is the token's one user.
    app: rgb(0x33, 0x33, 0x33),
    // Old control bar `transport.rs` `BAR_BG 0x474747` (the old menu row was `from_gray(0x47)`
    // too); the tracks and mixer toolbars were the darker `TOOLBAR_BG 0x3c3c3c`.
    bar: rgb(0x47, 0x47, 0x47),
    // Old `theme.rs` `BG 0x3a3a3c`, the egui panel fill. The new `panel` token also paints the
    // track headers (old `HEADER_BG 0x414141`), the ruler (old `RULER_BG 0x383838`), the
    // inspector (old `0x3a3a3a`) and the library (old `0x383838`); one token cannot be four
    // greys, so the old panel fill is the value and the headers stay the new structure's.
    panel: rgb(0x3a, 0x3a, 0x3c),
    // Old mixer `STRIP_BG 0x3e3e3e` (the mixer shot's largest raised surface); the old egui
    // window fill was the lighter `theme.rs` `PANEL 0x4a4a4c`.
    raise_: rgb(0x3e, 0x3e, 0x3e),
    // Old `theme.rs` inactive/weak widget fill `0x5a5a5c` (`widgets.rs` `BTN_BG 0x585858`).
    ctrl: rgb(0x5a, 0x5a, 0x5c),
    // Old `theme.rs` hovered weak fill `0x6a6a6c`.
    ctrl_hi: rgb(0x6a, 0x6a, 0x6c),
    // Old `theme.rs` `GRID_BG 0x2b2b2b` (text fields, wells, fader grooves).
    well: rgb(0x2b, 0x2b, 0x2b),
    // Old `theme.rs` widget stroke `0x222222`.
    hair: rgb(0x22, 0x22, 0x22),
    // Old `transport.rs` `SEG_BORDER 0x3a3a3a`: the old border grey (the old theme left egui's
    // window/border stroke at its default).
    hair2: rgb(0x3a, 0x3a, 0x3a),
    // Old `theme.rs` `TEXT 0xdcdcdc` (`widgets.rs` `TEXT`, the same number).
    text: rgb(0xdc, 0xdc, 0xdc),
    // Old `widgets.rs` `TEXT_DIM 0x969696`.
    label: rgb(0x96, 0x96, 0x96),
    // Old `transport.rs` `ICON_DIM 0x7a7a7a`.
    dim: rgb(0x7a, 0x7a, 0x7a),
    // Old `theme.rs` `ACCENT_BLUE 0x2f6fd8` (`widgets.rs` `BLUE`, the same).
    accent: rgb(0x2f, 0x6f, 0xd8),
    // Old pressed buttons drew `TEXT 0xdcdcdc` over the accent, like every egui widget.
    accent_text: rgb(0xdc, 0xdc, 0xdc),
    // The old selection was two solid greys: a header row `HEADER_SEL 0x585858` and a lane
    // `LANE_SEL 0x303030`. The new structure paints both from one `sel` colour over their own
    // background, so no value is both; a 20/255 white wash lands at 0x49 on the header (old
    // 0x58) and 0x3b on the lane (old 0x30) — the middle of the two, as close as one token gets.
    sel: rgba(255, 255, 255, 20),
    // Old `library.rs` hover `Color32::from_white_alpha(10)`.
    hover: rgba(255, 255, 255, 10),
    // Old `tracks_area.rs` `LANE_BG 0x2a2a2a`.
    lane: rgb(0x2a, 0x2a, 0x2a),
    // The old lanes did not alternate; with the one old lane colour the alternating rows draw
    // flat, exactly as the old tracks area did.
    lane_alt: rgb(0x2a, 0x2a, 0x2a),
    // Old `transport.rs` `LCD_BG 0x1c1c1e`: one flat colour, kept at both ends of the new
    // gradient so the read-out draws flat as it used to.
    lcd_top: rgb(0x1c, 0x1c, 0x1e),
    lcd_bottom: rgb(0x1c, 0x1c, 0x1e),
    // The old region body was `tracks_area.rs` `region_fill`: the Logic track colours mapped to
    // their measured darker values (green goes 0x4e·b0·4a → 43·150·53), any other colour
    // darkened 72 % and saturated. The new body is the track colour at this share over the old
    // lane `0x2a2a2a`; 0.855 is the least-squares share across those four measured pairs.
    region_a: 0.855,
    // The old name bar was not a separate strip: it was the body. The same share keeps the new
    // header the body's own colour, flat as it used to be.
    region_h: 0.855,
    // Old region names were `body.lerp_to_gamma(WHITE, 0.85)` — pale, per region. The new
    // structure names every region from one token, so it takes the mean of the old four names:
    // (223,239,225), (226,232,243), (246,240,221), (231,226,243) → 232,234,233.
    region_txt: rgb(0xe8, 0xea, 0xe9),
    // Old mixer `PLUGIN_BLUE 0x366fd2`.
    slot: rgb(0x36, 0x6f, 0xd2),
    // Old mixer `SLOT_GRAY 0x555555` (the empty slot's ring and label).
    slot_bd: rgb(0x55, 0x55, 0x55),
    // Old mixer `SLOT_EMPTY 0x2c2c2c`.
    slot_e: rgb(0x2c, 0x2c, 0x2c),
    // Old mixer `READ_GREEN 0x6cd05a` (automation Read, its text and its curves).
    read_text: rgb(0x6c, 0xd0, 0x5a),
    // Old `tracks_area.rs` `MON_ON 0xe88a2c` (input monitoring, the old warning orange).
    monitor_text: rgb(0xe8, 0x8a, 0x2c),
    // The old chrome was flat: no lit top edge under raised controls.
    shadow: rgba(255, 255, 255, 0),
};

/// **Horizon**, the round-3 look (`claude/plugin-design/round3`, `common.py`): near-black
/// graphite ground, panels one step up, controls two steps up, one hairline per edge, a single
/// blue accent. Text and label keep the design system's contrast: label on a panel is 6.1:1,
/// and on every tinted coloured-mixer body it stays above 5.2:1 (see the strip test below).
pub const HORIZON: Palette = Palette {
    app: rgb(0x07, 0x08, 0x0b),
    bar: rgb(0x0f, 0x11, 0x16),
    panel: rgb(0x0f, 0x11, 0x16),
    raise_: rgb(0x16, 0x19, 0x20),
    ctrl: rgb(0x1d, 0x21, 0x29),
    ctrl_hi: rgb(0x26, 0x2b, 0x35),
    well: rgb(0x07, 0x08, 0x0b),
    hair: rgba(255, 255, 255, 18),
    hair2: rgba(255, 255, 255, 31),
    text: rgb(0xe9, 0xec, 0xf2),
    label: rgb(0x8b, 0x93, 0xa5),
    dim: rgb(0x5a, 0x61, 0x72),
    accent: rgb(0x6e, 0xa8, 0xff),
    accent_text: rgb(0xa9, 0xcb, 0xff),
    sel: rgba(110, 168, 255, 36),
    hover: rgba(255, 255, 255, 9),
    lane: rgb(0x0b, 0x0d, 0x12),
    lane_alt: rgb(0x0d, 0x0f, 0x14),
    lcd_top: rgb(0x07, 0x08, 0x0b),
    lcd_bottom: rgb(0x0b, 0x0d, 0x12),
    region_a: 0.24,
    region_h: 0.60,
    region_txt: rgb(0x07, 0x08, 0x0b),
    slot: rgba(110, 168, 255, 46),
    slot_bd: rgba(110, 168, 255, 97),
    slot_e: rgba(255, 255, 255, 9),
    read_text: rgb(0x5e, 0xe3, 0xa8),
    monitor_text: rgb(0xff, 0xc1, 0x5e),
    shadow: rgba(255, 255, 255, 8),
};

/// The colour set of `id` (also how tests reach a palette without touching the global).
pub fn palette_for(id: PaletteId) -> &'static Palette {
    match id {
        PaletteId::Dark => &DARK,
        PaletteId::Light => &LIGHT,
        PaletteId::Black => &BLACK,
        PaletteId::Classic => &CLASSIC,
        PaletteId::Horizon => &HORIZON,
    }
}

// ---------------------------------------------------------------- fixed colours

/// Mute.
pub const MUTE: Color32 = rgb(0x5b, 0x9b, 0xff);
/// Solo, with dark text on it as Logic has.
pub const SOLO: Color32 = rgb(0xf5, 0xd9, 0x4a);
/// Text drawn on [`SOLO`] and on [`MONITOR`].
pub const SOLO_TEXT: Color32 = rgb(0x1a, 0x14, 0x00);
/// Record arm, the record glyph and the peak read-out above −6 dBFS.
pub const ARM: Color32 = rgb(0xff, 0x54, 0x68);
/// Input monitoring.
pub const MONITOR: Color32 = rgb(0xff, 0xb5, 0x47);
/// The transport Play state.
pub const PLAY: Color32 = rgb(0x5e, 0xe3, 0x9a);
/// The cycle zone / Cycle button.
pub const CYCLE: Color32 = rgb(0xf5, 0xc8, 0x4a);
/// Aux strips.
#[allow(dead_code)]
pub const AUX: Color32 = rgb(0x2f, 0xc7, 0xb0);
/// The Stereo Out strip.
pub const OUT: Color32 = rgb(0x8f, 0x7b, 0xff);
/// The Master strip.
pub const MASTER: Color32 = rgb(0xff, 0x6f, 0xae);
/// VCA strips.
pub const VCA: Color32 = rgb(0xb4, 0x8c, 0xff);
/// A meter on its way up: green to 72 %, [`MONITOR`] at 86 %, [`ARM`] at the top.
pub const METER_OK: Color32 = PLAY;

/// The track colours the design's coloured mixer was measured with (Logic-like, ours).
#[allow(dead_code)]
pub const TRACK_COLOURS: [Color32; 6] = [
    rgb(0x4f, 0xd1, 0x7f),
    rgb(0x3f, 0xc8, 0xe8),
    rgb(0x4f, 0x8d, 0xff),
    rgb(0xff, 0x6b, 0x8a),
    rgb(0xff, 0x9f, 0x43),
    rgb(0xf2, 0xc1, 0x4e),
];

/// The palette the app is drawing in.
pub fn current() -> PaletteId {
    init();
    match PALETTE.load(Ordering::Relaxed) {
        1 => PaletteId::Light,
        2 => PaletteId::Black,
        3 => PaletteId::Classic,
        4 => PaletteId::Horizon,
        _ => PaletteId::Dark,
    }
}

/// The palette in use.
pub fn palette() -> &'static Palette {
    palette_for(current())
}

/// `true` when the Light palette is in use.
pub fn light() -> bool {
    current().is_light()
}

/// `true` when the Black (night) palette is in use.
#[allow(dead_code)]
pub fn black() -> bool {
    current().is_black()
}

/// Picks a palette: the window redraws in it at once and the choice is remembered.
pub fn set(id: PaletteId) {
    init();
    if current() != id {
        PALETTE.store(id as u8, Ordering::Relaxed);
        GENERATION.fetch_add(1, Ordering::Relaxed);
        // The plug-in windows follow the application theme. The plug-in family has a dark and
        // a light theme; Dark, Black, Classic and Horizon are all dark, so they map to the dark one
        // (the original Pro Wave look was a dark app).
        crate::fx_look::theme::set(id.plugin_theme());
        save();
    }
}

/// A number that changes whenever the palette or the coloured-strip setting does; the theme
/// and the window chrome read it to know when to re-apply.
pub fn generation() -> u8 {
    GENERATION.load(Ordering::Relaxed)
}

// ---------------------------------------------------------------- coloured mixer

/// "Mixer › Colour strips by track" (handoff §2): strip bodies take the track's colour.
/// The default depends on the palette: on in Black (night mode), off in Dark and Light — the
/// design's "default on in Black" — until the user makes a choice of their own.
pub fn colour_strips() -> bool {
    init();
    match COLOUR_STRIPS.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => current().is_black(),
    }
}

/// The user's explicit choice, or `None` while the palette decides.
pub fn colour_strips_choice() -> Option<bool> {
    init();
    match COLOUR_STRIPS.load(Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Sets and remembers "Colour strips by track".
pub fn set_colour_strips(on: bool) {
    init();
    COLOUR_STRIPS.store(if on { 1 } else { 2 }, Ordering::Relaxed);
    GENERATION.fetch_add(1, Ordering::Relaxed);
    save();
}

/// The strip body in the coloured mixer: the track colour at 13 % over the app background.
pub fn strip_body(track: Color32) -> Color32 {
    mix_over(track, 0.13, palette().app)
}

/// The strip's name plate in the coloured mixer: the track colour at 25 % over the app.
pub fn strip_plate(track: Color32) -> Color32 {
    mix_over(track, 0.25, palette().app)
}

/// The strip's fader groove in the coloured mixer: near black, as the numbers' wells are.
pub fn strip_well() -> Color32 {
    rgba(0, 0, 0, 153)
}

/// `a` at `t` over `base` (0 = `base`, 1 = `a`): the sRGB component blend the design's
/// generator uses (`mix_over`), so a tinted strip is the board's exact colour.
pub fn mix_over(a: Color32, t: f32, base: Color32) -> Color32 {
    let f = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u8;
    Color32::from_rgb(f(a.r(), base.r()), f(a.g(), base.g()), f(a.b(), base.b()))
}

// ---------------------------------------------------------------- contrast

/// WCAG relative luminance of an opaque colour (the formula of WCAG 2.1, as the design's
/// generator uses it in `lum`).
pub fn relative_luminance(c: Color32) -> f32 {
    let channel = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// The WCAG contrast ratio of two opaque colours, 1.0 to 21.0.
#[allow(dead_code)]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = {
        let (x, y) = (relative_luminance(a), relative_luminance(b));
        if x >= y {
            (x, y)
        } else {
            (y, x)
        }
    };
    (la + 0.05) / (lb + 0.05)
}

// ---------------------------------------------------------------- the saved choice

const APPEARANCE_FILE: &str = "appearance.txt";
/// Which palette: 0 = Dark, 1 = Light, 2 = Black, 3 = Classic, 4 = Horizon (the discriminant).
static PALETTE: AtomicU8 = AtomicU8::new(0);
/// "Colour strips by track": 0 = let the palette decide, 1 = on, 2 = off.
static COLOUR_STRIPS: AtomicU8 = AtomicU8::new(0);
static GENERATION: AtomicU8 = AtomicU8::new(0);
static INIT: Once = Once::new();

/// `<config>/prowave/appearance.txt`.
fn file() -> Option<std::path::PathBuf> {
    Some(crate::recent_files::config_dir()?.join(APPEARANCE_FILE))
}

/// The saved settings, as text.
fn to_text(palette: PaletteId, strips: Option<bool>) -> String {
    let strips = match strips {
        Some(true) => "on",
        Some(false) => "off",
        None => "auto",
    };
    format!("palette = {}\ncolour_strips = {strips}\n", palette.key())
}

/// Reads `palette = …` / `colour_strips = on|off|auto`; anything unreadable keeps the default.
fn parse(text: &str) -> (Option<PaletteId>, Option<bool>) {
    let (mut palette, mut strips) = (None, None);
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "palette" => palette = PaletteId::from_key(value),
            "colour_strips" => {
                strips = match value.trim() {
                    "on" | "true" | "1" => Some(true),
                    "off" | "false" | "0" => Some(false),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    (palette, strips)
}

/// Reads the saved appearance once. `PROWAVE_PALETTE` / `PROWAVE_COLOUR_STRIPS` preview a
/// choice without saving it (the layout pictures use them); tests always begin at Dark, so a
/// developer's saved palette cannot change a run.
fn init() {
    INIT.call_once(|| {
        if cfg!(test) {
            return;
        }
        let saved = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| parse(&t))
            .unwrap_or((None, None));
        let mut palette = saved.0.unwrap_or(PaletteId::Dark);
        if let Some(preview) = std::env::var("PROWAVE_PALETTE")
            .ok()
            .and_then(|t| PaletteId::from_key(&t))
        {
            palette = preview;
        }
        PALETTE.store(palette as u8, Ordering::Relaxed);
        let strips = match std::env::var("PROWAVE_COLOUR_STRIPS").ok().as_deref() {
            Some("1" | "on" | "true") => Some(true),
            Some("0" | "off" | "false") => Some(false),
            _ => saved.1,
        };
        COLOUR_STRIPS.store(
            match strips {
                Some(true) => 1,
                Some(false) => 2,
                None => 0,
            },
            Ordering::Relaxed,
        );
    });
}

/// Writes both settings; never under test.
fn save() {
    if cfg!(test) {
        return;
    }
    let Some(f) = file() else { return };
    // `appearance.txt` holds the plug-in menus' preferences as well (see
    // `crate::plugin_products`), so what palette.rs does not understand is written back as it
    // was: changing the palette must not drop the other view preferences.
    let existing = std::fs::read_to_string(&f).unwrap_or_default();
    let written = f
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| {
            std::fs::write(
                &f,
                keeping(&existing, current(), colour_strips_choice()),
            )
        });
    if let Err(e) = written {
        tracing::warn!("cannot save the appearance to {}: {e}", f.display());
    }
}

/// The text to save: the palette's two lines, then every line of `existing` that is another view
/// preference's (`appearance.txt` is shared; see `crate::plugin_products`).
fn keeping(existing: &str, palette: PaletteId, strips: Option<bool>) -> String {
    let mut out = to_text(palette, strips);
    for line in existing.lines() {
        let key = line.split('=').next().unwrap_or("").trim();
        if key.is_empty() || key == "palette" || key == "colour_strips" || line.trim().is_empty() {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The persisted palette round-trips: each of the five ids writes its key and reads back,
    /// with every colour-strips state, and the old names keep parsing.
    #[test]
    fn the_saved_appearance_reads_back() {
        for palette in PaletteId::ALL {
            for strips in [None, Some(true), Some(false)] {
                let text = to_text(palette, strips);
                assert_eq!(parse(&text), (Some(palette), strips), "{text:?}");
            }
        }
        assert_eq!(parse("palette = night"), (Some(PaletteId::Black), None));
        assert_eq!(parse("nonsense\n"), (None, None));
        assert_eq!(PaletteId::from_key("Light"), Some(PaletteId::Light));
        assert_eq!(PaletteId::from_key("black"), Some(PaletteId::Black));
        assert_eq!(PaletteId::from_key("  night "), Some(PaletteId::Black));
        // The original look, by every name a user or the layout pictures may pass.
        assert_eq!(PaletteId::from_key("classic"), Some(PaletteId::Classic));
        assert_eq!(PaletteId::from_key("OG"), Some(PaletteId::Classic));
        assert_eq!(
            PaletteId::from_key(" Pro Wave Classic "),
            Some(PaletteId::Classic)
        );
        assert_eq!(PaletteId::Classic.key(), "classic");
        assert_eq!(
            to_text(PaletteId::Classic, None),
            "palette = classic\ncolour_strips = auto\n"
        );
    }

    /// `appearance.txt` is shared with the plug-in menus' preferences (see
    /// `crate::plugin_products`): saving the palette must write its own two lines and keep the
    /// rest of the file, or turning on Light would quietly turn the duplicate switch back off.
    #[test]
    fn saving_the_palette_keeps_the_other_view_preferences_in_the_file() {
        let existing = "palette = light\ncolour_strips = on\nhide_duplicate_plugins = off\n\
                        plugin_menus_format = AU\tFabFilter\tpro-q 3\teffect\n";
        let text = keeping(existing, PaletteId::Black, Some(true));
        assert!(
            text.starts_with(&to_text(PaletteId::Black, Some(true))),
            "the palette's own lines are written first: {text:?}"
        );
        assert_eq!(
            text.matches("palette").count(),
            1,
            "the old palette line is replaced, not kept: {text:?}"
        );
        assert_eq!(text.matches("colour_strips").count(), 1, "{text:?}");
        assert!(text.contains("hide_duplicate_plugins = off"), "{text:?}");
        assert!(text.contains("plugin_menus_format"), "{text:?}");
        // And the other preference reads back out of what the palette wrote.
        let prefs = crate::plugin_products::Prefs::parse(&text);
        assert!(!prefs.hide_duplicates, "the duplicate switch survived");
        assert_eq!(prefs.chosen.len(), 1, "the chosen format survived");
    }

    #[test]
    fn every_palette_has_a_saved_key_and_a_name() {
        // Five palettes in Settings, each with its own saved key; nothing collides.
        assert_eq!(PaletteId::ALL.len(), 5);
        for (i, a) in PaletteId::ALL.iter().enumerate() {
            assert_eq!(PaletteId::from_key(a.key()), Some(*a), "{a:?}");
            assert!(!a.name().is_empty());
            for b in &PaletteId::ALL[i + 1..] {
                assert_ne!(a.key(), b.key(), "{a:?} and {b:?}");
                assert_ne!(a.name(), b.name(), "{a:?} and {b:?}");
            }
        }
        assert_eq!(PaletteId::Classic.name(), "Pro Wave Classic");
        assert_eq!(PaletteId::Horizon.name(), "Horizon");
        assert_eq!(PaletteId::from_key("R3"), Some(PaletteId::Horizon));
        // The saved number of the four older palettes must not move when one is added.
        assert_eq!(
            [
                PaletteId::Dark,
                PaletteId::Light,
                PaletteId::Black,
                PaletteId::Classic,
                PaletteId::Horizon,
            ]
            .map(|p| p as u8),
            [0, 1, 2, 3, 4]
        );
    }

    #[test]
    fn the_coloured_mixer_is_on_by_default_only_in_black() {
        // The globals are the Dark default under test; check the rule itself.
        assert!(!PaletteId::Dark.is_black() && !PaletteId::Light.is_black());
        assert!(PaletteId::Black.is_black());
        assert!(!PaletteId::Classic.is_black(), "Classic is not night mode");
        assert!(!colour_strips(), "tests begin in the Dark palette");
    }

    #[test]
    fn the_plugin_windows_follow_the_classic_palette() {
        // The plug-in family is dark or light; the original look was dark, so Classic selects
        // the dark plug-in theme and Light selects the light one.
        use crate::fx_look::theme::Theme;
        for id in PaletteId::ALL {
            let expected = if id == PaletteId::Light {
                Theme::Light
            } else {
                Theme::Dark
            };
            assert_eq!(id.plugin_theme(), expected, "{id:?}");
        }
    }

    #[test]
    fn the_palettes_match_the_design_table() {
        // Handoff §2, spot-checking one token per column and the region shares.
        assert_eq!(
            (DARK.app, DARK.text, DARK.accent),
            (
                rgb(0x0a, 0x0d, 0x13),
                rgb(0xee, 0xf2, 0xf8),
                rgb(0x5b, 0x9b, 0xff)
            )
        );
        assert_eq!(
            (LIGHT.app, LIGHT.text, LIGHT.accent),
            (
                rgb(0xc9, 0xce, 0xd6),
                rgb(0x11, 0x18, 0x27),
                rgb(0x2f, 0x6f, 0xd8)
            )
        );
        // Black is now Black Mode: the pack's bg_obsidian, text_primary and accent_play_blue.
        assert_eq!(
            (BLACK.app, BLACK.text, BLACK.accent),
            (rgb(0x11, 0x14, 0x19), rgb(0xf5, 0xf7, 0xfa), rgb(0x25, 0x63, 0xeb))
        );
        assert_eq!(
            (DARK.region_a, LIGHT.region_a, BLACK.region_a),
            (0.30, 0.26, 0.62)
        );
        // Fixed colours are the same in every palette.
        assert_eq!(
            (PLAY, ARM, CYCLE),
            (
                rgb(0x5e, 0xe3, 0x9a),
                rgb(0xff, 0x54, 0x68),
                rgb(0xf5, 0xc8, 0x4a)
            )
        );
    }

    /// The Classic palette is the pre-design app's own numbers, recovered from git (the parent
    /// of the palette commit, `2d236fd^` = `e7c9338`). Each number is an old constant's hex, so
    /// this test is the colour table's guard: if the old values are ever changed, it says which
    /// token moved. Sources: old `theme.rs` (BG/PANEL/GRID_BG/TEXT/ACCENT_BLUE/widget fills),
    /// `tracks_area.rs` (LANE_BG/MON_ON), `mixer.rs` (MIXER_BG/STRIP_BG/SLOT_*/PLUGIN_BLUE/
    /// READ_GREEN/SLOT_GRAY), `transport.rs` (BAR_BG/SEG_BORDER/LCD_BG/ICON_DIM),
    /// `inspector.rs`, `library.rs`, `widgets.rs` (TEXT/TEXT_DIM/BLUE).
    #[test]
    fn the_classic_palette_is_the_old_apps_colours() {
        assert_eq!(
            (CLASSIC.app, CLASSIC.bar, CLASSIC.panel, CLASSIC.raise_),
            (
                rgb(0x33, 0x33, 0x33),
                rgb(0x47, 0x47, 0x47),
                rgb(0x3a, 0x3a, 0x3c),
                rgb(0x3e, 0x3e, 0x3e),
            )
        );
        assert_eq!(
            (CLASSIC.ctrl, CLASSIC.ctrl_hi, CLASSIC.well),
            (
                rgb(0x5a, 0x5a, 0x5c),
                rgb(0x6a, 0x6a, 0x6c),
                rgb(0x2b, 0x2b, 0x2b),
            )
        );
        assert_eq!(
            (CLASSIC.hair, CLASSIC.hair2),
            (rgb(0x22, 0x22, 0x22), rgb(0x3a, 0x3a, 0x3a))
        );
        assert_eq!(
            (CLASSIC.text, CLASSIC.label, CLASSIC.dim),
            (
                rgb(0xdc, 0xdc, 0xdc),
                rgb(0x96, 0x96, 0x96),
                rgb(0x7a, 0x7a, 0x7a),
            )
        );
        assert_eq!(
            (CLASSIC.accent, CLASSIC.accent_text),
            (rgb(0x2f, 0x6f, 0xd8), rgb(0xdc, 0xdc, 0xdc))
        );
        assert_eq!(
            (CLASSIC.lane, CLASSIC.lane_alt),
            (rgb(42, 42, 42), rgb(42, 42, 42))
        );
        // The old LCD was one flat 0x1c1c1e; the gradient's ends are that same colour.
        assert_eq!(
            (CLASSIC.lcd_top, CLASSIC.lcd_bottom),
            (rgb(0x1c, 0x1c, 0x1e), rgb(0x1c, 0x1c, 0x1e))
        );
        assert_eq!(
            (
                CLASSIC.slot,
                CLASSIC.slot_bd,
                CLASSIC.slot_e,
                CLASSIC.read_text,
                CLASSIC.monitor_text,
            ),
            (
                rgb(0x36, 0x6f, 0xd2),
                rgb(0x55, 0x55, 0x55),
                rgb(0x2c, 0x2c, 0x2c),
                rgb(0x6c, 0xd0, 0x5a),
                rgb(0xe8, 0x8a, 0x2c),
            )
        );
        // The flat old region: both shares are the body's, and the name is the mean of the old
        // `body.lerp_to_gamma(WHITE, 0.85)` names of the four Logic track colours.
        assert_eq!((CLASSIC.region_a, CLASSIC.region_h), (0.855, 0.855));
        assert_eq!(CLASSIC.region_txt, rgb(0xe8, 0xea, 0xe9));
        assert_eq!(CLASSIC.shadow.a(), 0, "the old chrome was flat");
        assert!(!CLASSIC.sel.is_opaque() && !CLASSIC.hover.is_opaque());
    }

    /// Handoff §2, the coloured mixer's measured claims: body text ≥ 7:1 on every tinted body
    /// and name plate, secondary label ≥ 4.5:1, on the three design palettes. Run with
    /// `--nocapture` for the table. Classic is not one of them: its coloured mixer is the
    /// design's feature drawn with the old palette, and it is not the old app's look (the old
    /// app had no coloured strips); its own strips are checked below.
    #[test]
    fn coloured_strips_keep_their_text_readable() {
        for palette in [
            PaletteId::Dark,
            PaletteId::Light,
            PaletteId::Black,
            PaletteId::Horizon,
        ] {
            let p = palette_for(palette);
            for track in TRACK_COLOURS.iter().copied().chain([AUX, OUT, MASTER, VCA]) {
                let body = mix_over(track, 0.13, p.app);
                let plate = mix_over(track, 0.25, p.app);
                let (text_body, text_plate, label_body) = (
                    contrast_ratio(p.text, body),
                    contrast_ratio(p.text, plate),
                    contrast_ratio(p.label, body),
                );
                println!(
                    "{:?} track #{:02x}{:02x}{:02x}: text/body {text_body:.1}:1, text/plate {text_plate:.1}:1, label/body {label_body:.1}:1",
                    palette,
                    track.r(),
                    track.g(),
                    track.b()
                );
                assert!(
                    text_body >= 7.0 && text_plate >= 7.0,
                    "{:?} text on a tinted strip must keep 7:1 (got {text_body:.1} body, {text_plate:.1} plate)",
                    palette
                );
                assert!(
                    label_body >= 4.5,
                    "{:?} the label colour must keep 4.5:1 on a tinted body (got {label_body:.1})",
                    palette
                );
            }
        }
    }

    /// The Classic palette's plain strips are the old flat ones: the old `0xdcdcdc` text on the
    /// old `0x3e3e3e` strip clears 7:1, and the old `0x969696` label sits at the 3.6:1 it had in
    /// the old app — the old look is restored as it was, not re-graded. If a user turns the
    /// design's coloured mixer on in Classic, the body text still clears 4.5:1.
    #[test]
    fn classics_strips_stay_readable() {
        let p = &CLASSIC;
        assert!(
            contrast_ratio(p.text, p.raise_) >= 7.0,
            "old text on an old strip: {:.1}:1",
            contrast_ratio(p.text, p.raise_)
        );
        let old_label = contrast_ratio(p.label, p.raise_);
        assert!(
            (3.5..4.5).contains(&old_label),
            "the old label's 3.6:1 is kept as it was (got {old_label:.1}:1)"
        );
        for track in TRACK_COLOURS.iter().copied().chain([AUX, OUT, MASTER, VCA]) {
            let body = mix_over(track, 0.13, p.app);
            assert!(
                contrast_ratio(p.text, body) >= 4.5,
                "Classic's coloured body text: {:.1}:1",
                contrast_ratio(p.text, body)
            );
        }
    }

    #[test]
    fn a_tint_is_the_designs_component_mix() {
        // 13 % of a track over black clamps to that share of each channel, rounded.
        assert_eq!(
            mix_over(rgb(0x4f, 0xd1, 0x7f), 0.13, rgb(0, 0, 0)),
            rgb(10, 27, 17)
        );
        assert_eq!(
            mix_over(rgb(255, 255, 255), 0.5, rgb(0, 0, 0)),
            rgb(128, 128, 128)
        );
        assert_eq!(
            mix_over(rgb(0, 0, 0), 0.5, rgb(255, 255, 255)),
            rgb(128, 128, 128)
        );
    }
}
