//! The main window's three palettes — Dark, Light and Black (night mode) — and the coloured
//! mixer setting (design handoff 2, §2 and §8b E9).
//!
//! The numbers are the design's, token for token (`claude/plugin-design/round2/generators/
//! gen4_main.py`, `PAL`): the generator wins where the handoff's table and the boards differ.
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

/// Which of the three palettes the app draws in. "Night mode" is [`PaletteId::Black`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteId {
    Dark,
    Light,
    Black,
}

impl PaletteId {
    pub const ALL: [PaletteId; 3] = [PaletteId::Dark, PaletteId::Light, PaletteId::Black];

    /// The name the Settings window shows (translated by the caller where it is drawn).
    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::Black => "Black",
        }
    }

    /// The lower-case name saved in the settings file, and the one `PROWAVE_PALETTE` takes.
    pub fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Black => "black",
        }
    }

    pub fn from_key(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            // "night" is the name Traven uses for the Black palette.
            "black" | "night" => Some(Self::Black),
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
pub const LIGHT: Palette = Palette {
    app: rgb(0xe4, 0xe8, 0xee),
    bar: rgb(0xee, 0xf1, 0xf5),
    panel: rgb(0xf6, 0xf8, 0xfb),
    raise_: rgb(0xff, 0xff, 0xff),
    ctrl: rgb(0xe7, 0xeb, 0xf1),
    ctrl_hi: rgb(0xdc, 0xe2, 0xea),
    well: rgb(0xff, 0xff, 0xff),
    hair: rgba(15, 23, 42, 23),
    hair2: rgba(15, 23, 42, 41),
    text: rgb(0x11, 0x18, 0x27),
    label: rgb(0x4b, 0x55, 0x68),
    dim: rgb(0x8a, 0x93, 0xa3),
    accent: rgb(0x2f, 0x6f, 0xd8),
    accent_text: rgb(0x1d, 0x4f, 0xa8),
    sel: rgba(47, 111, 216, 31),
    hover: rgba(15, 23, 42, 9),
    lane: rgb(0xf3, 0xf5, 0xf8),
    lane_alt: rgb(0xee, 0xf1, 0xf5),
    lcd_top: rgb(0xff, 0xff, 0xff),
    lcd_bottom: rgb(0xf2, 0xf5, 0xf9),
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

/// The Black (night) palette: true black behind everything, so a tinted strip is all the colour
/// there is. This is the palette the coloured mixer was drawn for.
pub const BLACK: Palette = Palette {
    app: rgb(0x00, 0x00, 0x00),
    bar: rgb(0x04, 0x04, 0x05),
    panel: rgb(0x06, 0x06, 0x07),
    raise_: rgb(0x0a, 0x0a, 0x0b),
    ctrl: rgb(0x14, 0x14, 0x16),
    ctrl_hi: rgb(0x1c, 0x1c, 0x20),
    well: rgb(0x00, 0x00, 0x00),
    hair: rgba(255, 255, 255, 15),
    hair2: rgba(255, 255, 255, 26),
    text: rgb(0xf2, 0xf4, 0xf8),
    label: rgb(0x9a, 0xa2, 0xae),
    dim: rgb(0x5c, 0x64, 0x70),
    accent: rgb(0x5b, 0x9b, 0xff),
    accent_text: rgb(0xcf, 0xe0, 0xff),
    sel: rgba(91, 155, 255, 33),
    hover: rgba(255, 255, 255, 9),
    lane: rgb(0x03, 0x03, 0x04),
    lane_alt: rgb(0x06, 0x06, 0x07),
    lcd_top: rgb(0x00, 0x00, 0x00),
    lcd_bottom: rgb(0x05, 0x05, 0x06),
    region_a: 0.28,
    region_h: 0.66,
    region_txt: rgb(0x00, 0x00, 0x00),
    slot: rgba(91, 155, 255, 41),
    slot_bd: rgba(91, 155, 255, 87),
    slot_e: rgba(255, 255, 255, 9),
    read_text: rgb(0x5e, 0xe3, 0x9a),
    monitor_text: rgb(0xff, 0xb5, 0x47),
    shadow: rgba(255, 255, 255, 8),
};

/// The colour set of `id` (also how tests reach a palette without touching the global).
pub fn palette_for(id: PaletteId) -> &'static Palette {
    match id {
        PaletteId::Dark => &DARK,
        PaletteId::Light => &LIGHT,
        PaletteId::Black => &BLACK,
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
        // The plug-in windows follow the application theme: Black is a dark theme too.
        crate::fx_look::theme::set(if id.is_light() {
            crate::fx_look::theme::Theme::Light
        } else {
            crate::fx_look::theme::Theme::Dark
        });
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
/// Which palette: 0 = Dark, 1 = Light, 2 = Black (the `PaletteId` discriminant).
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
    let written = f
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&f, to_text(current(), colour_strips_choice())));
    if let Err(e) = written {
        tracing::warn!("cannot save the appearance to {}: {e}", f.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn the_coloured_mixer_is_on_by_default_only_in_black() {
        // The globals are the Dark default under test; check the rule itself.
        assert!(!PaletteId::Dark.is_black() && !PaletteId::Light.is_black());
        assert!(PaletteId::Black.is_black());
        assert!(!colour_strips(), "tests begin in the Dark palette");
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
                rgb(0xe4, 0xe8, 0xee),
                rgb(0x11, 0x18, 0x27),
                rgb(0x2f, 0x6f, 0xd8)
            )
        );
        assert_eq!(
            (BLACK.app, BLACK.text, BLACK.accent),
            (rgb(0, 0, 0), rgb(0xf2, 0xf4, 0xf8), rgb(0x5b, 0x9b, 0xff))
        );
        assert_eq!(
            (DARK.region_a, LIGHT.region_a, BLACK.region_a),
            (0.30, 0.26, 0.28)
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

    /// Handoff §2, the coloured mixer's measured claims: body text ≥ 7:1 on every tinted body
    /// and name plate, secondary label ≥ 4.5:1. Run with `--nocapture` for the table.
    #[test]
    fn coloured_strips_keep_their_text_readable() {
        for palette in PaletteId::ALL {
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
