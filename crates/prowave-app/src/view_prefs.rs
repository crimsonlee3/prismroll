//! Preferences about how the interface looks that are not project state: the width of the
//! browser pane (Q13) and whether the channel-format button shows Logic's symbol or the words
//! (Q14).
//!
//! They live in `appearance.txt`, beside the palette and the colour-strips switch
//! (`palette.rs`) and the plug-in menu preferences (`plugin_products.rs`): one settings file
//! holds what the interface looks like. Each module writes only its own lines and keeps the
//! others, so changing one preference never drops another.
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The narrowest the browser pane may be dragged: the list and the search field are still
/// usable.
pub const MIN_BROWSER_WIDTH: f32 = 200.0;

/// The widest the pane may be dragged. The layout clamps further, to leave the Tracks area its
/// own minimum; this only keeps a damaged `appearance.txt` from asking for something absurd.
pub const MAX_BROWSER_WIDTH: f32 = 1200.0;

/// The timeline's zoom the preferences keep: pixels per bar (see `TracksView::bar_w`).
pub const MIN_BAR_W: f32 = 6.0;
/// The widest a bar may be drawn.
pub const MAX_BAR_W: f32 = 600.0;
/// The shortest and tallest a track lane may be (see `TracksView::row_h`).
pub const MIN_ROW_H: f32 = 20.0;
pub const MAX_ROW_H: f32 = 400.0;

/// The preferences this module owns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewPrefs {
    /// The browser pane's width in points, or `None` for the default (`file_browser::WIDTH`).
    pub browser_width: Option<f32>,
    /// The timeline's horizontal zoom (points per bar), or `None` for the default. Q11: the
    /// zoom he sets is kept for the next session.
    pub zoom_bar_w: Option<f32>,
    /// The track lanes' height in points, or `None` for the default.
    pub zoom_row_h: Option<f32>,
    /// Logic's channel-format symbol (one circle for mono, two linked circles for stereo)
    /// instead of the words. On by default.
    pub format_as_symbols: bool,
    /// Ask the import question (stretch / sample-rate conversion) on every audio import.
    /// On by default; "Don't Ask Again" turns it off, the settings window turns it back on.
    pub import_ask: bool,
    /// The remembered answer: stretch to the project tempo. On by default.
    pub import_stretch: bool,
    /// The remembered answer: convert to the project sample rate. On by default.
    pub import_convert: bool,
    /// Space over the Piano Roll plays its region from the start, in a loop (FL Studio's
    /// pattern mode). On by default.
    pub space_loops_region: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        Self {
            browser_width: None,
            zoom_bar_w: None,
            zoom_row_h: None,
            format_as_symbols: true,
            import_ask: true,
            import_stretch: true,
            import_convert: true,
            space_loops_region: true,
        }
    }
}

impl ViewPrefs {
    /// Reads `browser_width = …` and `format_as_symbols = on|off`; a line it cannot read keeps
    /// the default.
    pub fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "browser_width" => {
                    if let Ok(width) = value.parse::<f32>() {
                        if width.is_finite() && width > 0.0 {
                            prefs.browser_width = Some(width.clamp(MIN_BROWSER_WIDTH, MAX_BROWSER_WIDTH));
                        }
                    }
                }
                "zoom_bar_w" => {
                    if let Ok(width) = value.parse::<f32>() {
                        if width.is_finite() && width > 0.0 {
                            prefs.zoom_bar_w = Some(width.clamp(MIN_BAR_W, MAX_BAR_W));
                        }
                    }
                }
                "zoom_row_h" => {
                    if let Ok(height) = value.parse::<f32>() {
                        if height.is_finite() && height > 0.0 {
                            prefs.zoom_row_h = Some(height.clamp(MIN_ROW_H, MAX_ROW_H));
                        }
                    }
                }
                "format_as_symbols" => {
                    prefs.format_as_symbols = match value {
                        "off" | "false" | "0" => false,
                        "on" | "true" | "1" => true,
                        _ => prefs.format_as_symbols,
                    };
                }
                "import_ask" => {
                    prefs.import_ask = !matches!(value, "off" | "false" | "0");
                }
                "import_stretch" => {
                    prefs.import_stretch = !matches!(value, "off" | "false" | "0");
                }
                "import_convert" => {
                    prefs.import_convert = !matches!(value, "off" | "false" | "0");
                }
                "space_loops_region" => {
                    prefs.space_loops_region = !matches!(value, "off" | "false" | "0");
                }
                _ => {}
            }
        }
        prefs
    }

    /// The lines this module owns. The width is left out when it is the default.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if let Some(width) = self.browser_width.filter(|w| w.is_finite() && *w > 0.0) {
            out.push_str(&format!("browser_width = {width:.1}\n"));
        }
        if let Some(width) = self.zoom_bar_w.filter(|w| w.is_finite() && *w > 0.0) {
            out.push_str(&format!("zoom_bar_w = {width:.1}\n"));
        }
        if let Some(height) = self.zoom_row_h.filter(|h| h.is_finite() && *h > 0.0) {
            out.push_str(&format!("zoom_row_h = {height:.1}\n"));
        }
        out.push_str(&format!(
            "format_as_symbols = {}\n",
            if self.format_as_symbols { "on" } else { "off" }
        ));
        out.push_str(&format!(
            "import_ask = {}\nimport_stretch = {}\nimport_convert = {}\n",
            if self.import_ask { "on" } else { "off" },
            if self.import_stretch { "on" } else { "off" },
            if self.import_convert { "on" } else { "off" },
        ));
        if !self.space_loops_region {
            out.push_str("space_loops_region = off\n");
        }
        out
    }

    /// Reads the settings from `path`; a missing file is the defaults.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Writes this module's lines to `path`, keeping every other preference's lines.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        let mut out = self.to_text();
        for line in existing.lines() {
            let key = line.split('=').next().unwrap_or("").trim();
            if key.is_empty()
                || matches!(
                    key,
                    "browser_width"
                        | "zoom_bar_w"
                        | "zoom_row_h"
                        | "format_as_symbols"
                        | "import_ask"
                        | "import_stretch"
                        | "import_convert"
                )
            {
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, out)
    }

    /// The saved settings, from `<config folder>/prowave/appearance.txt`. Tests begin at the
    /// defaults, so a developer's saved width cannot change a run.
    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        file()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    /// Best effort: a preference that cannot be saved is not worth interrupting the user for.
    /// Never under test, so a test cannot write to the developer's settings.
    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(path) = file() else { return };
        if let Err(e) = self.save_to(&path) {
            tracing::warn!("cannot save the view preferences: {e}");
        }
    }
}

/// `<config folder>/prowave/appearance.txt`.
fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("appearance.txt"))
}

/// The preferences as the running app sees them, read once. Tests always begin at the defaults,
/// and saving is a no-op there (see [`ViewPrefs::save`]).
fn global() -> MutexGuard<'static, ViewPrefs> {
    static PREFS: OnceLock<Mutex<ViewPrefs>> = OnceLock::new();
    let prefs = PREFS.get_or_init(|| {
        Mutex::new(if cfg!(test) {
            ViewPrefs::default()
        } else {
            ViewPrefs::load()
        })
    });
    match prefs.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The browser pane's remembered width, if the user dragged one.
pub fn browser_width() -> Option<f32> {
    global().browser_width
}

/// The timeline zoom the user left on screen: points per bar and track height, if one was set.
pub fn zoom() -> Option<(f32, f32)> {
    let prefs = global();
    Some((prefs.zoom_bar_w?, prefs.zoom_row_h?))
}

/// Remembers the timeline's zoom (Q11): every drag of a zoom slider, every wheel zoom, every
/// menu zoom. The file is written at most once every [`ZOOM_SAVE_EVERY`], so a drag does not
/// write a settings file on every frame while the value itself is always current.
pub fn remember_zoom(bar_w: f32, row_h: f32) {
    if !(bar_w.is_finite() && row_h.is_finite()) {
        return;
    }
    let bar_w = bar_w.clamp(MIN_BAR_W, MAX_BAR_W);
    let row_h = row_h.clamp(MIN_ROW_H, MAX_ROW_H);
    let mut prefs = global();
    if prefs.zoom_bar_w == Some(bar_w) && prefs.zoom_row_h == Some(row_h) {
        return;
    }
    prefs.zoom_bar_w = Some(bar_w);
    prefs.zoom_row_h = Some(row_h);
    static LAST: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();
    let last = LAST.get_or_init(|| Mutex::new(None));
    let mut last = match last.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if last.is_some_and(|at| at.elapsed() < ZOOM_SAVE_EVERY) {
        return;
    }
    *last = Some(std::time::Instant::now());
    prefs.save();
}

/// How often a changing zoom may write its settings file.
const ZOOM_SAVE_EVERY: std::time::Duration = std::time::Duration::from_millis(750);

/// Whether the channel-format button shows the symbol (the default) or the words.
pub fn format_as_symbols() -> bool {
    global().format_as_symbols
}

/// Remembers the browser pane's width; the app calls this when the divider is released.
pub fn set_browser_width(width: f32) {
    let mut prefs = global();
    prefs.browser_width = Some(width.clamp(MIN_BROWSER_WIDTH, MAX_BROWSER_WIDTH));
    prefs.save();
}

/// Remembers what the channel-format button shows; the app calls this from the preference.
pub fn set_format_as_symbols(on: bool) {
    let mut prefs = global();
    if prefs.format_as_symbols == on {
        return;
    }
    prefs.format_as_symbols = on;
    prefs.save();
}

/// Whether Space over the Piano Roll loops its region (FL pattern mode).
pub fn space_loops_region() -> bool {
    global().space_loops_region
}

pub fn set_space_loops_region(on: bool) {
    let mut prefs = global();
    if prefs.space_loops_region == on {
        return;
    }
    prefs.space_loops_region = on;
    prefs.save();
}

/// Whether the import question is asked (the settings window turns it back on).
pub fn import_ask() -> bool {
    global().import_ask
}

/// The remembered stretch answer, used when the question is not asked.
pub fn import_stretch() -> bool {
    global().import_stretch
}

/// The remembered sample-rate-conversion answer, used when the question is not asked.
pub fn import_convert() -> bool {
    global().import_convert
}

/// "Don't Ask Again": stop asking and keep these two answers for the next import.
pub fn remember_import(stretch: bool, convert: bool) {
    let mut prefs = global();
    prefs.import_ask = false;
    prefs.import_stretch = stretch;
    prefs.import_convert = convert;
    prefs.save();
}

/// The settings window's "Ask When Importing Audio": turning it back on asks again with the
/// remembered answers as the starting point.
pub fn set_import_ask(ask: bool) {
    let mut prefs = global();
    if prefs.import_ask == ask {
        return;
    }
    prefs.import_ask = ask;
    prefs.save();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_symbols_and_the_default_width() {
        let prefs = ViewPrefs::default();
        assert_eq!(prefs.browser_width, None, "the pane takes its default width");
        assert!(prefs.format_as_symbols, "Logic's symbol is the default");
        assert!(
            prefs.import_ask && prefs.import_stretch && prefs.import_convert,
            "the import question asks, with both choices on"
        );
        assert_eq!(ViewPrefs::parse(""), ViewPrefs::default());
    }

    #[test]
    fn the_two_lines_round_trip() {
        let prefs = ViewPrefs {
            browser_width: Some(321.5),
            zoom_bar_w: Some(120.0),
            zoom_row_h: Some(80.0),
            format_as_symbols: false,
            import_ask: false,
            import_stretch: false,
            import_convert: true,
            space_loops_region: true,
        };
        let text = prefs.to_text();
        assert!(text.contains("browser_width = 321.5"), "{text:?}");
        assert!(text.contains("format_as_symbols = off"), "{text:?}");
        assert!(text.contains("zoom_bar_w = 120.0"), "{text:?}");
        assert!(text.contains("zoom_row_h = 80.0"), "{text:?}");
        assert_eq!(ViewPrefs::parse(&text), prefs);
    }

    #[test]
    fn the_settings_file_keeps_the_other_view_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appearance.txt");
        std::fs::write(
            &path,
            "palette = light\ncolour_strips = on\nhide_duplicate_plugins = on\n",
        )
        .unwrap();
        ViewPrefs {
            browser_width: Some(300.0),
            zoom_bar_w: None,
            zoom_row_h: None,
            format_as_symbols: false,
            import_ask: false,
            import_stretch: false,
            import_convert: true,
            space_loops_region: true,
        }
        .save_to(&path)
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("palette = light"), "{text:?}");
        assert!(text.contains("colour_strips = on"), "{text:?}");
        assert!(text.contains("hide_duplicate_plugins = on"), "{text:?}");
        assert!(text.contains("browser_width = 300.0"), "{text:?}");
        assert!(text.contains("format_as_symbols = off"), "{text:?}");
        assert_eq!(
            ViewPrefs::load_from(&path),
            ViewPrefs {
                browser_width: Some(300.0),
                zoom_bar_w: None,
                zoom_row_h: None,
                format_as_symbols: false,
                import_ask: false,
                import_stretch: false,
                import_convert: true,
                space_loops_region: true,
            }
        );
    }

    #[test]
    fn a_bad_width_is_clamped_or_ignored() {
        assert_eq!(
            ViewPrefs::parse("browser_width = 50").browser_width,
            Some(MIN_BROWSER_WIDTH),
            "too narrow is clamped"
        );
        assert_eq!(
            ViewPrefs::parse("browser_width = 99999").browser_width,
            Some(MAX_BROWSER_WIDTH),
            "too wide is clamped"
        );
        assert_eq!(
            ViewPrefs::parse("browser_width = wide").browser_width,
            None,
            "not a number keeps the default"
        );
        assert_eq!(
            ViewPrefs::parse("format_as_symbols = maybe").format_as_symbols,
            true,
            "an unknown value keeps the default"
        );
    }
}

/// The marker file that says "always show the Import Report" (its absence is the default:
/// the report opens only when something needs attention).
fn report_always_file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("import-report-always"))
}

/// Import Report: open it only when something did not come across whole (the default).
pub fn report_only_when_needed() -> bool {
    !report_always_file().is_some_and(|f| f.exists())
}

/// Remembers the Import Report's "only when something needs attention" box.
pub fn set_report_only_when_needed(on: bool) {
    let Some(f) = report_always_file() else { return };
    if on {
        let _ = std::fs::remove_file(f);
    } else {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, b"1");
    }
}
