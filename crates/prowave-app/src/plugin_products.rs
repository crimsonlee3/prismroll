//! Q10 — one plug-in, one entry: the same product installed as an Audio Unit and a VST3 is one
//! plug-in to a person but two files to the scanner, so the Audio FX menu and the Instrument menu
//! listed it twice (Traven, 2026-11-23: "let's also build in a high duplicate … we should be able
//! to toggle on to like auto hide that or something").
//!
//! The catalog is grouped into **products** here: the same manufacturer and the same name,
//! case-insensitive, with the formatting suffixes a name sometimes carries (`(m)`, `(s)`, `x64`)
//! ignored. A product whose formats are named differently is two products — a name is never
//! guessed at. An instrument and an effect of the same name are two products: they go in
//! different menus.
//!
//! - [`menu_entries`]: the catalog as a menu offers it. With [`hide_duplicates`] on (the
//!   default) one entry per product, with the format the menus load; with it off, every format,
//!   as before. Entries of *one* format are never merged: only the formats of one product are.
//! - [`hidden_in`]: what the Plugin Manager needs, which always lists every format and says
//!   which ones the menus leave out.
//! - [`set_chosen_format`]: the user's choice of format for one product, which the menus follow.
//!
//! **Nothing is hidden silently.** The format a product's menus offer is one click away in the
//! Plugin Manager ("Use in Menus"), and every row is still listed there.
//!
//! Both preferences live in `appearance.txt`, beside the palette and the colour-strips switch —
//! the settings file the other view preferences use (see `palette.rs`).
use crate::hosted_plugins::{Format, PluginInfo};
use crate::i18n::tr;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The settings file: `palette.rs` keeps the palette and the colour-strips switch here, and the
/// plug-in menus' preferences are kept beside them, so one file holds what the interface looks
/// like.
const SETTINGS_FILE: &str = "appearance.txt";
/// `hide_duplicate_plugins = on|off`.
const HIDE_KEY: &str = "hide_duplicate_plugins";
/// `plugin_menus_format = AU<TAB>maker<TAB>name<TAB>effect|instrument`, once per chosen product.
const FORMAT_KEY: &str = "plugin_menus_format";
/// `plugin_in_process = VST3<TAB>identifier`, once per plug-in: a run belongs in the same process
/// **only** when the user asked for that plug-in explicitly (the window trade-off).
///
/// The default is policy, not preference (Q30): every plug-in runs in a process of its own, so a
/// plug-in that dies takes its slot and not the session, and nobody has to know about the switch
/// to be protected. Lines written by the first testing build as `plugin_sandbox` said "asked for
/// a sandbox", which is now what everyone gets: they are ignored, and the default covers them.
const IN_PROCESS_KEY: &str = "plugin_in_process";
/// `in_process_all_plugins = on|off`: every plug-in inside Pro Wave (fast; a crash ends the
/// session), the setting behind Settings > Audio > Processing's switch.
const IN_PROCESS_ALL_KEY: &str = "in_process_all_plugins";

/// A plug-in as a person knows it: the manufacturer and the name, whichever formats it is
/// installed in. `Ord` so the choices can be kept in a `BTreeMap` (the settings file's order).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Product {
    /// The manufacturer, lower-cased, one space between the words.
    pub vendor: String,
    /// The name, lower-cased, one space between the words, without its formatting suffixes.
    pub name: String,
    /// An instrument and an effect of the same name are not the same product: they belong in
    /// different menus.
    pub instrument: bool,
}

/// The product `info` belongs to.
pub fn product(info: &PluginInfo) -> Product {
    Product {
        vendor: words(&info.vendor),
        name: name_without_suffixes(&info.name),
        instrument: info.instrument,
    }
}

/// Lower case, trimmed, with one space between the words: how a maker's and a plug-in's name
/// compare.
fn words(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The formatting suffixes a name may end with. An Audio Unit's name often differs from the same
/// plug-in's VST3 name by one of these and by nothing else: `(m)` and `(s)` for a mono or stereo
/// build, `x64` for a 64-bit one.
const SUFFIXES: [&str; 6] = ["(m)", "(s)", "[m]", "[s]", "x64", "(x64)"];

/// `name` with the formatting suffixes it ends with removed: "Pro-Q 3 (m)" and "Pro-Q 3 x64" are
/// both "pro-q 3". Any other difference is kept, so two differently named formats stay two
/// products.
pub fn name_without_suffixes(name: &str) -> String {
    let mut text = words(name);
    loop {
        let shorter = SUFFIXES.iter().find_map(|suffix| strip_suffix(&text, suffix));
        match shorter {
            Some(shorter) => text = shorter,
            None => break,
        }
    }
    text
}

/// `text` without `suffix`, when the suffix ends it and a name is left. A bracketed suffix brings
/// its own boundary; a bare one needs a space or punctuation before it, so that "mix64" stays
/// "mix64" and "Pro-Q 3 x64" loses the "x64".
fn strip_suffix(text: &str, suffix: &str) -> Option<String> {
    let before = text.strip_suffix(suffix)?;
    if !suffix.starts_with('(') && !suffix.starts_with('[') {
        let last = before.chars().next_back()?;
        if last.is_alphanumeric() {
            return None;
        }
    }
    let rest = before.trim_end();
    (!rest.is_empty()).then(|| rest.to_string())
}

/// The tag a menu row shows for its format: `AU`, `VST3`, `CLAP`. The format is on the row so a
/// merged list never becomes anonymous — there is a price to hiding a duplicate, and this pays it.
pub fn tag(format: Format) -> &'static str {
    match format {
        Format::AudioUnit => "AU",
        Format::Vst3 => "VST3",
        Format::Clap => "CLAP",
    }
}

/// The format a tag names, for the settings file.
fn from_tag(text: &str) -> Option<Format> {
    preference_order().into_iter().find(|f| tag(*f) == text)
}

/// The marker for a plug-in that can only run as Intel on this Mac: the words say what it
/// means, so a row that will never load is not mistaken for one that is merely unusual. Drawn
/// weak beside the format tag in the plug-in menus and the Plugin Manager.
pub fn intel_text() -> egui::RichText {
    egui::RichText::new(tr("Intel-only: cannot load on this Mac"))
        .size(9.5)
        .weak()
}

/// A menu row's format tag, drawn weak beside the plug-in's name.
pub fn tag_text(format: Format) -> egui::RichText {
    egui::RichText::new(tag(format)).size(9.5).weak()
}

/// The formats the menus prefer, best first: **AU, VST3, CLAP** on macOS, where the Audio Unit is
/// what a Logic project names and what the system itself lists; **VST3, CLAP, AU** elsewhere,
/// where an Audio Unit does not run at all.
pub fn preference_order() -> [Format; 3] {
    if cfg!(target_os = "macos") {
        [Format::AudioUnit, Format::Vst3, Format::Clap]
    } else {
        [Format::Vst3, Format::Clap, Format::AudioUnit]
    }
}

/// Where `format` sits in [`preference_order`]: lower is better.
fn rank(format: Format) -> usize {
    preference_order()
        .iter()
        .position(|f| *f == format)
        .unwrap_or(3)
}

/// One product's formats as the menus see them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProductFormats {
    /// The format the menus load: the user's choice for this product when it is installed, else
    /// the best of [`Self::installed`].
    pub offered: Format,
    /// Every format the product is installed in, best first.
    pub installed: Vec<Format>,
}

/// The catalog grouped by product, with the format the menus offer for each. Built once for a
/// list: the Plugin Manager asks about every row, so the grouping is not redone per row.
pub fn products(catalog: &[PluginInfo]) -> HashMap<Product, ProductFormats> {
    let choices = current().chosen.clone();
    let mut map: HashMap<Product, ProductFormats> = HashMap::new();
    for info in catalog {
        let product = product(info);
        let formats = map.entry(product).or_insert_with(|| ProductFormats {
            offered: info.format,
            installed: Vec::new(),
        });
        if !formats.installed.contains(&info.format) {
            formats.installed.push(info.format);
        }
    }
    for (product, formats) in &mut map {
        formats.installed.sort_by_key(|format| rank(*format));
        formats.offered = match choices.get(product) {
            Some(chosen) if formats.installed.contains(chosen) => *chosen,
            _ => formats
                .installed
                .first()
                .copied()
                .unwrap_or(formats.offered),
        };
    }
    map
}

/// The catalog as a menu offers it: with the duplicates hidden (the default), one entry per
/// product — the format the menus load — and with them shown, every installed format, as before.
/// The order is the Plugin Manager's: maker, then name, then format.
///
/// Entries that share *one* format are never merged: this changes which formats are listed, not
/// how many Audio Units of one name a maker installs.
pub fn menu_entries(catalog: &[PluginInfo]) -> Vec<PluginInfo> {
    if !hide_duplicates() {
        return sorted(catalog.to_vec());
    }
    let products = products(catalog);
    let mut out = Vec::new();
    for info in catalog {
        match products.get(&product(info)) {
            // The menus load another format of this product.
            Some(formats) if formats.offered != info.format => {}
            _ => out.push(info.clone()),
        }
    }
    sorted(out)
}

/// Whether the menus leave `info` out, given the grouping from [`products`]: the duplicates are
/// hidden and the menus load another format of the same product. A product installed in one
/// format is never hidden.
pub fn hidden_in(products: &HashMap<Product, ProductFormats>, info: &PluginInfo) -> bool {
    if !hide_duplicates() {
        return false;
    }
    products
        .get(&product(info))
        .is_some_and(|formats| formats.offered != info.format)
}

/// [`hidden_in`] for one entry, grouping the catalog again (a row at a time; a list uses
/// [`products`]).
pub fn hidden_from_menus(catalog: &[PluginInfo], info: &PluginInfo) -> bool {
    hidden_in(&products(catalog), info)
}

/// The installed instruments as the Instrument slot's menu offers them, narrowed by `query`:
/// the maker's name or the plug-in's own, case-insensitive. An empty query offers every one.
pub fn instruments(query: &str) -> Vec<PluginInfo> {
    let installed: Vec<PluginInfo> = crate::hosted_plugins::catalog()
        .into_iter()
        .filter(|info| info.instrument)
        .collect();
    let query = query.trim().to_lowercase();
    menu_entries(&installed)
        .into_iter()
        .filter(|info| {
            query.is_empty()
                || info.name.to_lowercase().contains(&query)
                || info.vendor.to_lowercase().contains(&query)
        })
        .collect()
}

/// The catalog's order: maker, then name, then format.
fn sorted(mut catalog: Vec<PluginInfo>) -> Vec<PluginInfo> {
    catalog.sort_by_cached_key(|info| {
        (
            info.vendor.to_lowercase(),
            info.name.to_lowercase(),
            info.format.name(),
        )
    });
    catalog
}

/// The plug-in menus' preferences: whether the duplicates are hidden, and the format the menus
/// offer for the products the user picked one for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefs {
    /// Hide the duplicate formats from the menus. **On by default**: a list that shows every
    /// format twice is noise until someone wants the other format.
    pub hide_duplicates: bool,
    /// The formats the user picked in the Plugin Manager, by product.
    pub chosen: BTreeMap<Product, Format>,
    /// The plug-ins the user asked to run **inside** Pro Wave (Q30): only these give up the
    /// process boundary, and only because their window needs it. Empty by default: everything
    /// else is sandboxed.
    pub in_process: BTreeSet<(String, String)>,
    /// **Every** plug-in runs inside Pro Wave when this is on: the fast path (no per-block
    /// round trip through a child process) at the price of a plug-in's crash ending the
    /// session. Off by default; the sandbox is the safe policy.
    pub in_process_default: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            hide_duplicates: true,
            chosen: BTreeMap::new(),
            in_process: BTreeSet::new(),
            in_process_default: false,
        }
    }
}

impl Prefs {
    /// The text this module writes: the switch, then one line per chosen format.
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "{HIDE_KEY} = {}\n{IN_PROCESS_ALL_KEY} = {}\n",
            if self.hide_duplicates { "on" } else { "off" },
            if self.in_process_default { "on" } else { "off" },
        );
        for (format, id) in &self.in_process {
            out.push_str(&format!("{IN_PROCESS_KEY} = {format}\t{}\n", field(id)));
        }
        for (product, format) in &self.chosen {
            out.push_str(&format!(
                "{FORMAT_KEY} = {}\t{}\t{}\t{}\n",
                tag(*format),
                field(&product.vendor),
                field(&product.name),
                if product.instrument {
                    "instrument"
                } else {
                    "effect"
                },
            ));
        }
        out
    }

    /// Reads this module's lines. Every other line — `palette`, `colour_strips`, anything another
    /// view preference adds — is left alone.
    pub fn parse(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                HIDE_KEY => prefs.hide_duplicates = !matches!(value, "off" | "false" | "0"),
                IN_PROCESS_ALL_KEY => {
                    prefs.in_process_default = !matches!(value, "off" | "false" | "0")
                }
                FORMAT_KEY => {
                    let mut parts = value.split('\t');
                    let (Some(format), Some(vendor), Some(name)) = (
                        parts.next().and_then(from_tag),
                        parts.next(),
                        parts.next(),
                    ) else {
                        continue;
                    };
                    prefs.chosen.insert(
                        Product {
                            vendor: words(vendor),
                            name: name_without_suffixes(name),
                            instrument: parts.next() == Some("instrument"),
                        },
                        format,
                    );
                }
                IN_PROCESS_KEY => {
                    let Some((format, id)) = value.split_once('\t') else {
                        continue;
                    };
                    if from_tag(format).is_some() && !id.is_empty() {
                        prefs.in_process.insert((format.to_string(), id.to_string()));
                    }
                }
                _ => {}
            }
        }
        prefs
    }

    /// The saved preferences. Tests start from the defaults: a developer's saved switch must not
    /// change a test run.
    pub fn load() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        file()
            .map(|file| Self::read(&file))
            .unwrap_or_default()
    }

    /// Best effort, like the other preferences: a file that cannot be written is not worth
    /// interrupting the user for. The palette's lines in the same file are kept as they are.
    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(file) = file() else { return };
        if let Err(e) = self.write_to(&file) {
            tracing::warn!("could not save the plug-in menu settings: {e}");
        }
    }

    /// Reads `path` (the tests use a file of their own).
    fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Writes `path` with this module's lines replaced and the rest of the file kept.
    fn write_to(&self, path: &Path) -> std::io::Result<()> {
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, merged(&existing, self))
    }
}

/// `<config folder>/prowave/appearance.txt`.
fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join(SETTINGS_FILE))
}

/// Tabs and line ends in a name would break the one-line-per-choice file: they become spaces.
fn field(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// `existing` with this module's lines replaced by `prefs`'s and every other line kept: the
/// palette writes the same file, and neither writer may drop the other's settings.
fn merged(existing: &str, prefs: &Prefs) -> String {
    let mut out = String::new();
    for line in existing.lines() {
        let key = line.split('=').next().unwrap_or("").trim();
        if key == HIDE_KEY || key == FORMAT_KEY || key == IN_PROCESS_KEY || line.trim().is_empty() {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&prefs.to_text());
    out
}

/// The preferences of this run.
fn current() -> MutexGuard<'static, Prefs> {
    static PREFS: OnceLock<Mutex<Prefs>> = OnceLock::new();
    PREFS
        .get_or_init(|| Mutex::new(Prefs::load()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether the menus hide the duplicate formats. On by default.
pub fn hide_duplicates() -> bool {
    current().hide_duplicates
}

/// Turns the hiding on or off (the switch) and saves the choice.
pub fn set_hide_duplicates(on: bool) {
    let mut prefs = current();
    if prefs.hide_duplicates != on {
        prefs.hide_duplicates = on;
        prefs.save();
    }
}

/// Whether `info` runs **inside** Pro Wave (Q30): either because the switch is on for every
/// plug-in, or because it was asked for on its own. False by default: the policy is a process
/// of its own, and only a choice overrides it.
pub fn in_process_asked(info: &PluginInfo) -> bool {
    let key = (tag(info.format).to_string(), info.id.clone());
    let prefs = current();
    prefs.in_process_default || prefs.in_process.contains(&key)
}

/// Whether every plug-in runs inside Pro Wave (Settings > Audio > Processing).
pub fn in_process_all_plugins() -> bool {
    current().in_process_default
}

/// Turns the all-plug-ins-in-process switch on or off and saves it.
pub fn set_in_process_all_plugins(on: bool) {
    let mut prefs = current();
    if prefs.in_process_default != on {
        prefs.in_process_default = on;
        prefs.save();
    }
}

/// Forces `info` out of the in-process path: used when a plug-in killed the app while it was
/// being loaded (see `hosted_plugins`'s load guard), so the next start sandboxes it.
pub fn force_sandbox(info: &PluginInfo) {
    let mut prefs = current();
    let key = (tag(info.format).to_string(), info.id.clone());
    if prefs.in_process.remove(&key) {
        prefs.save();
    }
}

/// Records (or clears) the user's explicit in-process choice for `info`, and saves it. The
/// caller re-loads the plug-ins it applies to (`hosted_plugins::set_in_process_now`). Clearing
/// the choice is how a plug-in goes back to the policy: sandboxed.
pub fn set_in_process_asked(info: &PluginInfo, on: bool) {
    let mut prefs = current();
    let key = (tag(info.format).to_string(), info.id.clone());
    let changed = if on {
        prefs.in_process.insert(key)
    } else {
        prefs.in_process.remove(&key)
    };
    if changed {
        prefs.save();
    }
}

/// Every plug-in the user asked to run inside Pro Wave, cleared: the policy (sandboxed) applies
/// to all of them again. The Plugin Manager's "Sandbox all".
pub fn clear_in_process_choices() {
    let mut prefs = current();
    if !prefs.in_process.is_empty() {
        prefs.in_process.clear();
        prefs.save();
    }
}

/// Records an explicit in-process choice for every plug-in in `catalog`: the Plugin Manager's
/// "In-process all", for a vendor whose editors are broken across many plug-ins.
pub fn ask_all_in_process(catalog: &[PluginInfo]) {
    let mut prefs = current();
    let before = prefs.in_process.len();
    for info in catalog {
        prefs
            .in_process
            .insert((tag(info.format).to_string(), info.id.clone()));
    }
    if prefs.in_process.len() != before {
        prefs.save();
    }
}

/// The format the user asked the menus for, for `product`.
pub fn chosen_format(product: &Product) -> Option<Format> {
    current().chosen.get(product).copied()
}

/// Makes `format` the one the menus offer for `product`, and saves the choice. This is the
/// Plugin Manager's "Use in Menus": nothing is hidden without a way to make it the offered one.
pub fn set_chosen_format(product: &Product, format: Format) {
    let mut prefs = current();
    prefs.chosen.insert(product.clone(), format);
    prefs.save();
}

/// The switch itself, as a row: the Audio FX menu, the Instrument menu and the Plugin Manager all
/// draw this one, so "where he meets the list" is always where he can change it. Returns true
/// when it was changed.
pub fn toggle(ui: &mut egui::Ui) -> bool {
    let mut on = hide_duplicates();
    let response = ui
        .checkbox(&mut on, tr("Hide duplicate plug-ins"))
        .on_hover_text(tr(
            "Show each plug-in once in the menus, with the format it loads. Turn this off to list every format.",
        ));
    if response.changed() {
        set_hide_duplicates(on);
        true
    } else {
        false
    }
}

#[cfg(test)]
pub(crate) fn prefs_for_tests(prefs: Prefs) -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *current() = prefs;
    guard
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn info(format: Format, name: &str, vendor: &str) -> PluginInfo {
        PluginInfo {
            format,
            id: format!("{}-{}", tag(format), name.to_lowercase()),
            name: name.to_string(),
            vendor: vendor.to_string(),
            path: PathBuf::from("/plug-ins/test"),
            instrument: false,
        }
    }

    fn au(name: &str, vendor: &str) -> PluginInfo {
        info(Format::AudioUnit, name, vendor)
    }

    fn vst3(name: &str, vendor: &str) -> PluginInfo {
        info(Format::Vst3, name, vendor)
    }

    /// The format the menus must load on this machine, from the ticket: AU first on macOS,
    /// VST3 first elsewhere.
    fn expected_first() -> Format {
        if cfg!(target_os = "macos") {
            Format::AudioUnit
        } else {
            Format::Vst3
        }
    }


    /// Q30: a plug-in can be asked to run in a process of its own, the choice is remembered with
    /// the other plug-in preferences, and it is **off** by default (in-process is what works).
    #[test]
    fn a_plug_ins_in_process_choice_round_trips_and_the_default_is_sandboxed() {
        let _prefs = prefs_for_tests(Prefs::default());
        let info = vst3("bx_crispytuner", "Brainworx");
        assert!(
            !in_process_asked(&info),
            "the policy is the default: nothing is asked in-process"
        );
        set_in_process_asked(&info, true);
        assert!(in_process_asked(&info), "asked for in-process");
        set_in_process_asked(&info, false);
        assert!(!in_process_asked(&info), "and back to the policy");

        let mut prefs = Prefs::default();
        prefs.in_process.insert(("VST3".to_string(), "com.brainworx.bx".to_string()));
        let text = prefs.to_text();
        assert!(
            text.contains("plugin_in_process = VST3\tcom.brainworx.bx"),
            "only the explicit choice is written: {text:?}"
        );
        assert_eq!(Prefs::parse(&text), prefs, "and reads back");
        assert_eq!(
            Prefs::parse("plugin_in_process = nonsense-without-a-tab\n")
                .in_process
                .len(),
            0,
            "a broken line is not a choice"
        );
        // A testing build's `plugin_sandbox` lines meant "asked for a sandbox", which is now the
        // policy: they are ignored, and those plug-ins are sandboxed like every other.
        let old = Prefs::parse("plugin_sandbox = VST3\tcom.brainworx.bx\n");
        assert!(old.in_process.is_empty(), "the old key is not an in-process choice");
    }
    #[test]
    fn grouping_a_product_installed_as_an_audio_unit_and_a_vst3_is_one_entry() {
        let _prefs = prefs_for_tests(Prefs::default());
        let catalog = vec![
            au("Pro-Test", "Test Audio"),
            vst3("Pro-Test", "Test Audio"),
        ];
        let menu = menu_entries(&catalog);
        assert_eq!(menu.len(), 1, "the product is listed once: {menu:?}");
        assert_eq!(
            menu[0].format,
            expected_first(),
            "the preferred format is the one the menus load on this machine"
        );
        assert_eq!(menu[0].name, "Pro-Test", "the row is still named");
    }

    #[test]
    fn the_preferred_format_order_is_the_one_the_ticket_asks_for() {
        let _prefs = prefs_for_tests(Prefs::default());
        assert_eq!(preference_order()[0], expected_first());
        let order = preference_order();
        let expected = if cfg!(target_os = "macos") {
            [Format::AudioUnit, Format::Vst3, Format::Clap]
        } else {
            [Format::Vst3, Format::Clap, Format::AudioUnit]
        };
        assert_eq!(order, expected);
        // The preferred format is the best of the formats a product is installed in, whatever
        // order the catalog lists them in.
        let both = menu_entries(&[vst3("Pro-Test", "Test Audio"), au("Pro-Test", "Test Audio")]);
        assert_eq!(both.len(), 1);
        assert_eq!(both[0].format, expected_first());
    }

    #[test]
    fn differently_named_formats_are_not_merged() {
        let _prefs = prefs_for_tests(Prefs::default());
        // The same maker, but the Audio Unit and the VST3 name the plug-in differently: two
        // products, because guessing they are one would hide a plug-in nobody asked to hide.
        let catalog = vec![
            au("Pro-Test", "Test Audio"),
            vst3("Pro-Test VST", "Test Audio"),
        ];
        assert_eq!(menu_entries(&catalog).len(), 2);
        assert_ne!(product(&catalog[0]), product(&catalog[1]));
    }

    #[test]
    fn formatting_suffixes_do_not_defeat_the_product() {
        let _prefs = prefs_for_tests(Prefs::default());
        let catalog = vec![
            au("Pro-Q 3 (m)", "Test Audio"),
            vst3("Pro-Q 3 x64", "Test Audio"),
        ];
        assert_eq!(
            name_without_suffixes("Pro-Q 3 (m)"),
            name_without_suffixes("Pro-Q 3 x64")
        );
        assert_eq!(menu_entries(&catalog).len(), 1, "(m) and x64 are formatting");
        assert_eq!(name_without_suffixes("Pro-Q 3"), "pro-q 3");
        // A suffix only counts when nothing else differs.
        assert_ne!(
            name_without_suffixes("Pro-Q 3 (m)"),
            name_without_suffixes("Pro-Q 4 (m)")
        );
        // A name that merely ends in the letters of a suffix is not a suffix.
        assert_eq!(name_without_suffixes("Mix64"), "mix64");
        assert_ne!(
            product(&au("Pro-Q 3", "Test Audio")),
            product(&au("Pro-Q 3", "Other Audio")),
            "the maker is part of the product"
        );
        let mut as_instrument = au("Pro-Q 3", "Test Audio");
        as_instrument.instrument = true;
        assert_ne!(
            product(&au("Pro-Q 3", "Test Audio")),
            product(&as_instrument),
            "an instrument and an effect of one name are two products"
        );
    }

    #[test]
    fn turning_the_switch_off_lists_every_format() {
        let _prefs = prefs_for_tests(Prefs::default());
        let catalog = vec![
            au("Pro-Test", "Test Audio"),
            vst3("Pro-Test", "Test Audio"),
        ];
        assert_eq!(menu_entries(&catalog).len(), 1, "hidden by default");
        set_hide_duplicates(false);
        let menu = menu_entries(&catalog);
        assert_eq!(menu.len(), 2, "every format, as before: {menu:?}");
        set_hide_duplicates(true);
        assert_eq!(menu_entries(&catalog).len(), 1);
    }

    #[test]
    fn the_hidden_format_is_the_one_the_menus_leave_out() {
        let _prefs = prefs_for_tests(Prefs::default());
        let catalog = vec![
            au("Pro-Test", "Test Audio"),
            vst3("Pro-Test", "Test Audio"),
        ];
        let products = products(&catalog);
        let (audio_unit, vst) = (&catalog[0], &catalog[1]);
        assert!(
            !hidden_in(&products, audio_unit),
            "the AU is the format the menus load"
        );
        assert!(
            hidden_in(&products, vst),
            "the VST3 is left out of the menus and says so"
        );
        // With the switch off nothing is left out.
        set_hide_duplicates(false);
        assert!(!hidden_from_menus(&catalog, vst));
        assert!(!hidden_from_menus(&catalog, audio_unit));
        // A product installed once is never hidden.
        set_hide_duplicates(true);
        let single = vec![vst3("Pro-Test VST", "Test Audio")];
        assert!(!hidden_from_menus(&single, &single[0]));
    }

    #[test]
    fn a_chosen_format_is_the_one_the_menus_offer() {
        let _prefs = prefs_for_tests(Prefs::default());
        let catalog = vec![
            au("Pro-Test", "Test Audio"),
            vst3("Pro-Test", "Test Audio"),
            au("Other", "Test Audio"),
        ];
        let vst = catalog[1].clone();
        set_chosen_format(&product(&vst), Format::Vst3);
        let menu = menu_entries(&catalog);
        assert_eq!(menu.len(), 2, "one entry per product: {menu:?}");
        let pro = menu
            .iter()
            .find(|info| info.name == "Pro-Test")
            .expect("the product is listed");
        assert_eq!(
            pro.format,
            Format::Vst3,
            "the user's choice is the format the menus load"
        );
        let products = products(&catalog);
        assert!(hidden_in(&products, &catalog[0]), "the AU is hidden now");
        assert!(!hidden_in(&products, &vst));
        assert_eq!(chosen_format(&product(&vst)), Some(Format::Vst3));
    }

    #[test]
    fn a_choice_that_is_no_longer_installed_falls_back_to_the_preferred_format() {
        let _prefs = prefs_for_tests(Prefs::default());
        let catalog = vec![
            au("Pro-Test", "Test Audio"),
            vst3("Pro-Test", "Test Audio"),
        ];
        // The CLAP the user chose has been uninstalled since.
        set_chosen_format(&product(&catalog[0]), Format::Clap);
        let menu = menu_entries(&catalog);
        assert_eq!(menu.len(), 1, "a choice that is not installed hides nothing");
        assert_eq!(menu[0].format, expected_first());
    }

    #[test]
    fn one_format_of_a_name_is_never_merged_with_itself() {
        let _prefs = prefs_for_tests(Prefs::default());
        // Two Audio Units of one maker and name (a mono and a stereo build listed apart) stay
        // two entries: this change is about the formats of a product, not about deduplicating
        // what a maker installs.
        let mut mono = au("Pro-Test", "Test Audio");
        mono.id = "mono".into();
        let mut stereo = au("Pro-Test", "Test Audio");
        stereo.id = "stereo".into();
        assert_eq!(menu_entries(&[mono, stereo]).len(), 2);
    }

    #[test]
    fn the_switch_is_on_by_default() {
        assert!(Prefs::default().hide_duplicates);
        assert!(Prefs::default().chosen.is_empty());
        assert_eq!(
            Prefs::default().to_text(),
            "hide_duplicate_plugins = on\nin_process_all_plugins = off\n",
            "the default is written as the switch on and the fast path off"
        );
    }

    /// The all-plug-ins switch (Settings > Audio > Processing): off by default, and when on
    /// every plug-in is asked to run in-process without touching the per-plug-in choices.
    #[test]
    fn the_all_plug_ins_switch_round_trips_and_overrides_the_policy() {
        let _prefs = prefs_for_tests(Prefs::default());
        let info = vst3("bx_crispytuner", "Brainworx");
        assert!(!in_process_all_plugins());
        assert!(!in_process_asked(&info), "sandboxed by policy");
        set_in_process_all_plugins(true);
        assert!(in_process_all_plugins());
        assert!(in_process_asked(&info), "the switch runs every plug-in inside");
        set_in_process_all_plugins(false);
        assert!(!in_process_asked(&info), "and the explicit choice is not needed");
        let text = Prefs::parse(&format!("{IN_PROCESS_ALL_KEY} = on\n")).to_text();
        assert!(text.contains("in_process_all_plugins = on"), "{text:?}");
        assert!(Prefs::parse(&text).in_process_default);
    }

    #[test]
    fn the_preference_round_trips_through_the_settings_file() {
        let mut prefs = Prefs {
            hide_duplicates: false,
            chosen: BTreeMap::new(),
            in_process: BTreeSet::new(),
            in_process_default: false,
        };
        prefs
            .chosen
            .insert(product(&au("Pro-Q 3 (m)", "FabFilter")), Format::Vst3);
        let mut instrument = product(&vst3("Zeta One", "Zeta Audio"));
        instrument.instrument = true;
        prefs.chosen.insert(instrument, Format::Clap);
        let text = prefs.to_text();
        assert_eq!(
            Prefs::parse(&text),
            prefs,
            "the switch and every chosen format read back"
        );
        // Through a file, as the app writes it.
        let dir = std::env::temp_dir().join(format!("prowave-plugin-prefs-{}", std::process::id()));
        let path = dir.join("appearance.txt");
        let _ = std::fs::remove_dir_all(&dir);
        // The palette writes the same file: its lines must survive both writers.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "palette = light\ncolour_strips = on\n").unwrap();
        prefs.write_to(&path).unwrap();
        assert_eq!(Prefs::read(&path), prefs);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("palette = light") && written.contains("colour_strips = on"),
            "the palette's settings are kept: {written:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_preferences_in_the_same_file_are_kept_and_the_switches_written_once() {
        let prefs = Prefs {
            hide_duplicates: false,
            chosen: BTreeMap::new(),
            in_process: BTreeSet::new(),
            in_process_default: false,
        };
        let existing = "palette = classic\nhide_duplicate_plugins = on\ncolour_strips = off\n\n";
        let text = merged(existing, &prefs);
        assert!(text.contains("palette = classic"), "{text:?}");
        assert!(text.contains("colour_strips = off"), "{text:?}");
        assert_eq!(
            text.matches(HIDE_KEY).count(),
            1,
            "the old switch line is replaced, not added beside: {text:?}"
        );
        assert_eq!(Prefs::parse(&text).hide_duplicates, false);
        assert!(merged("", &Prefs::default()).starts_with(HIDE_KEY));
    }

    #[test]
    fn every_format_has_the_tag_the_menus_show() {
        // The tag tells the user which format a merged row will load, so it cannot be blank and
        // cannot be the same for two formats.
        assert_eq!(tag(Format::AudioUnit), "AU");
        assert_eq!(tag(Format::Vst3), "VST3");
        assert_eq!(tag(Format::Clap), "CLAP");
        for format in [Format::AudioUnit, Format::Vst3, Format::Clap] {
            assert_eq!(from_tag(tag(format)), Some(format));
        }
        assert_eq!(from_tag("Audio Unit"), None, "the tag, not the long name");
    }

    #[test]
    fn the_instrument_menu_offers_one_entry_per_product() {
        let _prefs = prefs_for_tests(Prefs::default());
        let mut pad = info(Format::AudioUnit, "Zeta Pad", "Zeta Audio");
        pad.instrument = true;
        let mut pad_vst = info(Format::Vst3, "Zeta Pad", "Zeta Audio");
        pad_vst.instrument = true;
        let mut effect = info(Format::AudioUnit, "Zeta Pad", "Zeta Audio");
        effect.instrument = false;
        let _guard = crate::hosted_plugins::install_catalog_for_menu_tests(vec![
            pad.clone(),
            pad_vst,
            effect,
        ]);
        let found = instruments("");
        let instruments_of = |list: &[PluginInfo]| {
            list.iter()
                .filter(|i| i.instrument)
                .map(|i| i.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            instruments_of(&found),
            ["Zeta Pad"],
            "the instrument is one entry, tagged with its format"
        );
        assert_eq!(found[0].format, expected_first());
        assert!(
            !instruments("beta").iter().any(|i| i.name.contains("Zeta")),
            "the maker and the name narrow the list"
        );
        assert!(instruments("zeta").iter().all(|i| i.instrument), "effects are not in it");
    }
}
