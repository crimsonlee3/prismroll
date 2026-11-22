//! The design system's two typefaces, bundled (both under the SIL Open Font License, the
//! licence files sit next to them in `assets/fonts/`):
//!
//! - **Inter** (rsms/inter 4.1) for every word of the interface: the proportional family.
//! - **JetBrains Mono** (JetBrains/JetBrainsMono 2.304, the "NL" cut without ligatures, so a
//!   `->` in a value stays two characters) for numbers that change: the monospace family.
//!
//! They go in front of egui's own fonts, which stay behind them as fallbacks; letters neither has
//! (Chinese, Japanese, Hindi) still come from the system's fonts (eframe's `system_fonts`).
//! egui has no font weights, so the heavier cuts are their own named families: [`medium`],
//! [`semibold`] and [`mono_medium`].
use egui::{FontData, FontFamily, FontId};

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMonoNL-Regular.ttf");
const MONO_MEDIUM_TTF: &[u8] = include_bytes!("../assets/fonts/JetBrainsMonoNL-Medium.ttf");

/// Family names of the heavier cuts.
pub const MEDIUM: &str = "Inter Medium";
pub const SEMIBOLD: &str = "Inter SemiBold";
pub const MONO_MEDIUM: &str = "JetBrains Mono Medium";

/// The design system's type scale: 11 px labels, 12 px controls, 13 px values, 15 px titles
/// (window and plug-in names). Numbers that change are JetBrains Mono at 11–13 px.
pub const LABEL: f32 = 11.0;
pub const CONTROL: f32 = 12.0;
pub const VALUE: f32 = 13.0;
pub const TITLE: f32 = 15.0;

// The OFL licence files travel with the fonts; this makes a build fail if one is ever lost.
const _INTER_LICENCE: &str = include_str!("../assets/fonts/Inter-OFL.txt");
const _MONO_LICENCE: &str = include_str!("../assets/fonts/JetBrainsMono-OFL.txt");

/// Inter Medium at `size` (section titles, lit buttons).
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

/// Inter SemiBold at `size` (window and plug-in names: 15 px).
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// JetBrains Mono Medium at `size` (large read-outs).
pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO_MEDIUM.into()))
}

/// The largest size at or below `size` (and at least `min`) at which `text` fits `max_w` in
/// `family`. Inter is wider than egui's old default face, so read-outs that used to fit can
/// clip; callers shrink the text a little rather than cutting a number short.
pub fn fit_size(
    painter: &egui::Painter,
    text: &str,
    family: FontFamily,
    size: f32,
    min: f32,
    max_w: f32,
) -> f32 {
    let mut size = size.max(min);
    while size > min {
        let font = FontId::new(size, family.clone());
        let w = painter
            .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
            .size()
            .x;
        if w <= max_w {
            break;
        }
        size = (size - 0.5).max(min);
    }
    size
}

/// Puts the bundled fonts in front of egui's (call once, at start-up and in tests that measure
/// text).
pub fn install(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let mut put = |name: &str, bytes: &'static [u8]| {
        defs.font_data.insert(
            name.to_owned(),
            std::sync::Arc::new(FontData::from_static(bytes)),
        );
    };
    put("Inter", INTER_REGULAR);
    put(MEDIUM, INTER_MEDIUM);
    put(SEMIBOLD, INTER_SEMIBOLD);
    put("JetBrains Mono", MONO_REGULAR);
    put(MONO_MEDIUM, MONO_MEDIUM_TTF);
    // egui's own fonts (and its emoji/icon fonts) after ours, for everything ours lack.
    let proportional = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let chain = |first: &str, rest: &[String]| {
        std::iter::once(first.to_owned())
            .chain(rest.iter().cloned())
            .collect::<Vec<_>>()
    };
    defs.families
        .insert(FontFamily::Proportional, chain("Inter", &proportional));
    defs.families
        .insert(FontFamily::Monospace, chain("JetBrains Mono", &monospace));
    for (family, first, rest) in [
        (MEDIUM, MEDIUM, &proportional),
        (SEMIBOLD, SEMIBOLD, &proportional),
        (MONO_MEDIUM, MONO_MEDIUM, &monospace),
    ] {
        // A heavy cut falls back to the regular one, then to egui's fonts.
        let regular = if family == MONO_MEDIUM {
            "JetBrains Mono"
        } else {
            "Inter"
        };
        let mut v = chain(first, &[regular.to_owned()]);
        v.extend(rest.iter().cloned());
        defs.families.insert(FontFamily::Name(family.into()), v);
    }
    ctx.set_fonts(defs);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The interface draws in Inter and the numbers in JetBrains Mono, and both cover what the
    /// Latin and Cyrillic languages need (the i18n test checks each language's letters).
    #[test]
    fn the_bundled_fonts_draw_the_interface() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.fonts_mut(|f| {
                for font in [
                    FontId::proportional(12.0),
                    FontId::monospace(12.0),
                    medium(12.0),
                    semibold(15.0),
                    mono_medium(12.0),
                ] {
                    for c in "Aa0123456789·–—…ÄÖÜßąęłЖжЇїÅåØø".chars() {
                        assert!(f.has_glyph(&font, c), "{c} in {font:?}");
                    }
                }
                // Tabular figures: every digit of the number font is as wide as the others.
                let mono = FontId::monospace(12.0);
                let w: Vec<f32> = "0123456789"
                    .chars()
                    .map(|c| f.glyph_width(&mono, c))
                    .collect();
                assert!(w.iter().all(|x| (x - w[0]).abs() < 0.01), "{w:?}");
            });
        });
        out.textures_delta.clear();
    }

    /// The fonts really are ours: Inter is wider than egui's built-in Ubuntu-Light at the same
    /// size (a check that `install` took effect, not that Inter looks a certain way).
    #[test]
    fn install_replaces_the_default_face() {
        let plain = egui::Context::default();
        let ours = egui::Context::default();
        install(&ours);
        let width = |ctx: &egui::Context| {
            let mut w = 0.0;
            let mut out = ctx.run_ui(Default::default(), |ui| {
                w = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        "Choose audio".into(),
                        FontId::proportional(13.0),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
                });
            });
            out.textures_delta.clear();
            w
        };
        assert!((width(&plain) - width(&ours)).abs() > 0.5);
    }
}
