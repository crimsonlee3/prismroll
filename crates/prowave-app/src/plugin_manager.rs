//! Window > Plugin Manager (Logic Pro: Settings > Plug-in Manager), laid out as Logic's: the
//! manufacturers in a list on the left ("Show All" first), the plug-ins of the chosen one in a
//! table (Name, Type, Manufacturer, Latency, and what the plug-in menus do with the format), a
//! search field at the top right, and the scan and Done buttons along the bottom. Type is the
//! plug-in's format (Logic has only Audio Units, and shows their kind there). The Latency column
//! is the delay a plug-in in use adds, in samples.
//!
//! The Menus column is Q10: a product installed as both an Audio Unit and a VST3 is listed here
//! **once per format, always** — the switch changes the menus, never this list — and the format
//! the Audio FX / Instrument menus leave out is marked "Hidden from menus". Clicking that mark
//! makes that format the one the menus list, so a hidden plug-in is never an invisible one.
//!
//! Hosted CLAP, VST3 and Audio Unit plug-ins and LADSPA effects are listed together; a LADSPA
//! library that could not be read, or that was left alone after failing three times, is listed
//! at the bottom with the folders the scan looks in.
//!
//! Not done: Logic's Version, Compatibility and Use columns (turning single plug-ins off).
use crate::hosted_plugins::{self, Scan};
use crate::i18n::{tr, trf};
use crate::mixer::PLUGIN_NOT_FOUND;
use crate::model::Project;
use crate::plugin_products::Product;
use crate::plugins;
use crate::UiState;

const ROW: f32 = 18.0;
/// A `--screenshot` scene opens the LADSPA section, so the picture shows its content and not
/// only its heading. Never set by the app.
pub static SHOT_OPEN_LADSPA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The width of the Menus column: the "Hidden" mark and the "Menus" mark.
const MENUS_COLUMN: f32 = 92.0;
/// The width of the Process column: the per-plug-in "run in its own process" switch (Q30).
const PROCESS_COLUMN: f32 = 92.0;
/// The widths of the Type, Manufacturer, Latency, Menus and Process columns; Name takes the rest.
const COLUMNS: [f32; 5] = [78.0, 150.0, 64.0, MENUS_COLUMN, PROCESS_COLUMN];

/// The narrowest a column may become when the window is narrow.
const MIN_COLUMN: f32 = 46.0;

/// The width of each of the table's five cells: Name first (as wide as what is left), then the
/// four fixed columns.
///
/// A narrow window shrinks the four fixed columns together instead of pushing the last one out of
/// the window: the Menus column carries the mark that says a format is left out of the plug-in
/// menus, and that mark (with the way back in) must be on screen at the size the window opens at
/// on any machine, not only on a wide one.
fn column_widths(available: f32) -> [f32; 6] {
    let fixed = COLUMNS.iter().sum::<f32>();
    let room = (available - 120.0 - 24.0).max(200.0);
    let scale = (room / fixed).clamp(0.55, 1.0);
    let columns = COLUMNS.map(|width| (width * scale).max(MIN_COLUMN));
    let name = (available - columns.iter().sum::<f32>() - 24.0).max(80.0);
    [name, columns[0], columns[1], columns[2], columns[3], columns[4]]
}

/// One cell of a fixed width, its content in a left-to-right row.
fn cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, ROW),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            add(ui);
        },
    );
}

/// One row of the table: five cells, the first as wide as what is left.
fn row(ui: &mut egui::Ui, cells: [egui::RichText; 6]) {
    ui.horizontal(|ui| {
        for (text, width) in cells.into_iter().zip(column_widths(ui.available_width())) {
            cell(ui, width, |ui| {
                ui.add(egui::Label::new(text).truncate());
            });
        }
    });
}

/// What the Audio FX and Instrument menus do with the format on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menus {
    /// The product is installed in this one format: there is nothing to choose, so the cell
    /// says nothing.
    Only,
    /// The menus list this format.
    Offered,
    /// The menus list another format of the same product: this one is hidden from them, and a
    /// click on the mark makes it the format they list instead.
    Hidden,
}

/// The plug-ins the project uses that are not installed here, once each: name and format.
fn not_found(p: &Project) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let inserts = p
        .tracks
        .iter()
        .flat_map(|t| t.inserts.iter())
        .chain(p.master_inserts.iter());
    for insert in inserts {
        let used = if insert.hosted != 0 && hosted_plugins::missing(insert.hosted) {
            hosted_plugins::info(insert.hosted).map(|i| (i.name, i.format.name().to_string()))
        } else if let Some(id) = insert.plugin {
            plugins::lookup(id)
                .filter(|r| plugins::resolve_library(r).is_none())
                .map(|r| (r.name, "LADSPA".to_string()))
        } else {
            None
        };
        if let Some(used) = used {
            if !found.contains(&used) {
                found.push(used);
            }
        }
    }
    found
}

/// One plug-in of the table, whatever its format.
struct Entry {
    name: String,
    format: String,
    vendor: String,
    latency: String,
    /// What the plug-in menus do with this row's format.
    menus: Menus,
    /// The file is x86_64 with no arm64 slice: it cannot load on this Mac.
    intel_only: bool,
    /// The plug-in this row is (None for a LADSPA effect): the Process switch asks about it.
    plugin: Option<hosted_plugins::PluginInfo>,
    /// The product and format a click on "Hidden from menus" asks the menus for (none for a
    /// LADSPA effect, which has one format and no such choice).
    choice: Option<(Product, hosted_plugins::Format)>,
}

/// Everything installed: the hosted plug-ins and the LADSPA effects, by manufacturer. Every
/// format is a row whatever the menus' switch says: the switch changes the menus, never this
/// list, so a plug-in the menus leave out is still found and named here.
fn entries(hosted: &[hosted_plugins::PluginInfo], ladspa: &plugins::Catalog) -> Vec<Entry> {
    let loaded = hosted_plugins::loaded();
    let products = crate::plugin_products::products(hosted);
    let hiding = crate::plugin_products::hide_duplicates();
    let mut all: Vec<Entry> = hosted
        .iter()
        .map(|info| {
            let product = crate::plugin_products::product(info);
            let formats = products.get(&product);
            // Only a product installed in more than one format has anything to say here.
            let menus = match formats {
                Some(formats) if hiding && formats.installed.len() > 1 => {
                    if formats.offered == info.format {
                        Menus::Offered
                    } else {
                        Menus::Hidden
                    }
                }
                _ => Menus::Only,
            };
            Entry {
                latency: loaded
                    .iter()
                    .find(|(name, format, _)| name == &info.name && *format == info.format)
                    .map_or(String::new(), |(_, _, samples)| samples.to_string()),
                name: info.name.clone(),
                format: info.format.name().to_string(),
                vendor: info.vendor.clone(),
                menus,
                intel_only: crate::hosted_plugins::is_intel_only(info),
                plugin: Some(info.clone()),
                choice: (menus == Menus::Hidden).then(|| (product, info.format)),
            }
        })
        .collect();
    all.extend(ladspa.effects().map(|info| Entry {
        name: info.name.clone(),
        format: "LADSPA".to_string(),
        vendor: info.maker.clone(),
        latency: String::new(),
        menus: Menus::Only,
        intel_only: false,
        plugin: None,
        choice: None,
    }));
    all.sort_by_cached_key(|e| (e.vendor.to_lowercase(), e.name.to_lowercase()));
    all
}

/// One plug-in row: the four text cells, then what the menus do with its format. Returns true
/// when the user asked the menus for this format (a click on "Hidden from menus").
fn entry_row(ui: &mut egui::Ui, entry: &Entry) -> bool {
    let mut asked = false;
    ui.horizontal(|ui| {
        let widths = column_widths(ui.available_width());
        let text = |text: &str| egui::Label::new(egui::RichText::new(text)).truncate();
        cell(ui, widths[0], |ui| {
            ui.add(text(&entry.name));
        });
        cell(ui, widths[1], |ui| {
            ui.add(text(&entry.format));
            // A VST3 or CLAP file that is x86_64 with no arm64 slice will never load here:
            // say so on the row, in the words that say what it means.
            if entry.intel_only {
                ui.label(crate::plugin_products::intel_text())
                    .on_hover_text(tr("Intel-only: cannot load on this Mac"));
            }
        });
        cell(ui, widths[2], |ui| {
            ui.add(text(&entry.vendor));
        });
        cell(ui, widths[3], |ui| {
            ui.add(text(&entry.latency));
        });
        cell(ui, widths[4], |ui| match entry.menus {
            // The format the menus load. It is marked so the choice is visible, not guessed at.
            Menus::Offered => {
                ui.selectable_label(true, egui::RichText::new(tr("Menus")).size(9.5))
                    .on_hover_text(tr("The Audio FX and Instrument menus list this format."));
            }
            // Left out of the menus, and saying so; the click is the way back in.
            Menus::Hidden => {
                // Short enough to stay readable in the column at a narrow window; the whole
                // sentence is on hover, and the click is the way back into the menus.
                asked = ui
                    .selectable_label(false, egui::RichText::new(tr("Hidden")).size(9.5))
                    .on_hover_text(tr("Hidden from the plug-in menus. Click to list this one instead."))
                    .clicked();
            }
            Menus::Only => {}
        });
        cell(ui, widths[5], |ui| {
            // Q30: off keeps today's in-process path (GPU, the window's own drawing); on runs
            // the plug-in in a process of its own, where a crash costs its slot, not the
            // session. Remembered with the other plug-in preferences.
            if let Some(info) = &entry.plugin {
                // The policy is a process of its own (a crash costs the slot, not the session);
                // ticking this is the one plug-in that gives that up, for its window.
                let mut inside = crate::plugin_products::in_process_asked(info);
                if ui
                    .checkbox(&mut inside, "In-process")
                    .on_hover_text(tr(
                        "Every plug-in runs in a process of its own, so a crash costs its slot and not the session. Tick this for a plug-in whose window needs the GPU path: it then runs inside Pro Wave, where a crash ends the session.",
                    ))
                    .changed()
                {
                    crate::hosted_plugins::set_in_process_now(info, inside);
                }
            }
        });
    });
    asked
}

/// The LADSPA libraries that could not be read, and where plug-ins are looked for.
fn ladspa_problems(ui: &mut egui::Ui, ladspa: &plugins::Catalog) {
    if !ladspa.failed.is_empty() {
        ui.strong(tr("Could not be read"));
        for (path, why) in &ladspa.failed {
            ui.label(format!("{} — {why}", path.display()));
        }
    }
    if !ladspa.skipped.is_empty() {
        ui.strong(tr("Left alone after failing three times"));
        for path in &ladspa.skipped {
            ui.label(path.display().to_string());
        }
    }
    ui.strong(tr("Plug-in folders"));
    for dir in plugins::search_paths() {
        ui.weak(dir.display().to_string());
    }
}

/// The Plugin Manager window, while `UiState::show_plugin_manager` is on.
pub fn show(ctx: &egui::Context, p: &Project, s: &mut UiState) {
    if !s.show_plugin_manager {
        return;
    }
    hosted_plugins::scan(false);
    plugins::ensure_scanned();
    let status = hosted_plugins::scan_status();
    let ladspa = plugins::catalog();
    let catalog = entries(&hosted_plugins::catalog(), &ladspa);
    let in_use = not_found(p);
    let mut open = true;
    let mut done = false;
    egui::Window::new(tr("Plugin Manager"))
        .id(egui::Id::unique("plugin_manager_window"))
        .open(&mut open)
        .default_width(820.0)
        .default_height(440.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                match status {
                    Scan::Running(done, total) => {
                        ui.weak(format!("{} {done} / {total}", tr("Scanning plug-ins…")));
                        // The scan runs on another thread: keep drawing until it is done.
                        ui.ctx().request_repaint();
                    }
                    _ if ladspa.scanning => {
                        ui.weak(tr("Scanning plug-ins…"));
                        ui.ctx().request_repaint();
                    }
                    _ => {
                        ui.weak(trf("{} plug-ins installed", &[&catalog.len()]));
                    }
                }
                // The switch, where the whole list is: a product installed in two formats is
                // listed once in the menus, and every format is still listed right here.
                ui.separator();
                crate::plugin_products::toggle(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.plugin_manager_search)
                            .hint_text(tr("Search"))
                            .desired_width(180.0),
                    );
                });
            });
            ui.separator();
            egui::Panel::bottom("plugin_manager_buttons").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let scanning = matches!(status, Scan::Running(..)) || ladspa.scanning;
                    if ui
                        .add_enabled(!scanning, egui::Button::new(tr("Rescan")))
                        .clicked()
                    {
                        hosted_plugins::scan(true);
                        plugins::rescan(false);
                    }
                    if ui
                        .add_enabled(
                            !scanning && !ladspa.skipped.is_empty(),
                            egui::Button::new(tr("Retry Failed Plug-ins")),
                        )
                        .clicked()
                    {
                        plugins::rescan(true);
                    }
                    // One way for the whole catalog (Q30): back to the policy, or all
                    // in-process for a vendor whose editors are broken across many plug-ins.
                    if ui
                        .add_enabled(!scanning, egui::Button::new(tr("Sandbox all")))
                        .on_hover_text(tr(
                            "Every plug-in back to a process of its own: a crash then costs its slot, not the session.",
                        ))
                        .clicked()
                    {
                        crate::hosted_plugins::sandbox_all();
                    }
                    if ui
                        .add_enabled(!scanning, egui::Button::new(tr("In-process all")))
                        .on_hover_text(tr(
                            "Every installed plug-in inside Pro Wave. Only for a vendor whose windows do not draw in their own process: a crash then ends the session.",
                        ))
                        .clicked()
                    {
                        crate::hosted_plugins::in_process_all(&crate::hosted_plugins::catalog());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Done")).clicked() {
                            done = true;
                        }
                    });
                });
            });
            // The LADSPA section has a strip of its own above the buttons, and the strip is
            // always drawn. Below the table it was not "under a fold": the table's list fills
            // the window at the size the window opens at on Traven's machine (640×435 points,
            // saved zoom 1.10), so the section fell outside the window and could not be reached
            // at all (QC, build 45). A strip that is part of the layout keeps it on screen at
            // any size, and its body scrolls so the table keeps its room.
            egui::Panel::bottom("plugin_manager_ladspa_strip")
                .resizable(false)
                .show(ui, |ui| {
                    egui::CollapsingHeader::new(tr("LADSPA scan"))
                        .id_salt("plugin_manager_ladspa")
                        .default_open(SHOT_OPEN_LADSPA.load(std::sync::atomic::Ordering::Relaxed))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("plugin_manager_ladspa_body")
                                .max_height(160.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| ladspa_problems(ui, &ladspa));
                        });
                });
            // The catalog is sorted by manufacturer, so one pass names each once.
            let mut vendors: Vec<&str> = catalog.iter().map(|i| i.vendor.as_str()).collect();
            vendors.sort_by_key(|v| v.to_lowercase());
            vendors.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
            egui::Panel::left("plugin_manager_vendors")
                .resizable(false)
                .exact_size(170.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("plugin_manager_vendor_list")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            let all = s.plugin_manager_vendor.is_none();
                            if ui.selectable_label(all, tr("Show All")).clicked() {
                                s.plugin_manager_vendor = None;
                            }
                            for vendor in vendors {
                                let chosen = s.plugin_manager_vendor.as_deref() == Some(vendor);
                                let label = if vendor.is_empty() { "—" } else { vendor };
                                if ui.selectable_label(chosen, label).clicked() {
                                    s.plugin_manager_vendor = Some(vendor.to_string());
                                }
                            }
                        });
                });
            egui::CentralPanel::default().show(ui, |ui| {
                // The project's plug-ins that are not installed: they keep their place in the
                // project and pass the sound through, until the plug-in is installed again.
                if !in_use.is_empty() {
                    ui.weak(tr("In Use"));
                    for (name, format) in &in_use {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(name).color(PLUGIN_NOT_FOUND));
                            ui.weak(format);
                            ui.label(egui::RichText::new(tr("Not found")).color(PLUGIN_NOT_FOUND));
                        });
                    }
                    ui.separator();
                }
                let query = s.plugin_manager_search.trim().to_lowercase();
                let rows: Vec<&Entry> = catalog
                    .iter()
                    .filter(|info| {
                        s.plugin_manager_vendor
                            .as_ref()
                            .is_none_or(|v| v.eq_ignore_ascii_case(&info.vendor))
                    })
                    .filter(|info| {
                        query.is_empty()
                            || info.name.to_lowercase().contains(&query)
                            || info.vendor.to_lowercase().contains(&query)
                    })
                    .collect();
                let head = |text: &str| egui::RichText::new(text).weak();
                row(
                    ui,
                    [
                        head(tr("Name")),
                        head(tr("Type")),
                        head(tr("Manufacturer")),
                        head(tr("Latency")),
                        head(tr("Menus")),
                        head(tr("Process")),
                    ],
                );
                ui.separator();
                if rows.is_empty() && status == Scan::Done {
                    ui.weak(tr("No plug-ins match"));
                }
                egui::ScrollArea::vertical()
                    .id_salt("plugin_manager_table")
                    .auto_shrink(false)
                    .show_rows(ui, ROW, rows.len(), |ui, range| {
                        for entry in &rows[range] {
                            if entry_row(ui, entry) {
                                if let Some((product, format)) = &entry.choice {
                                    crate::plugin_products::set_chosen_format(product, *format);
                                }
                            }
                        }
                    });
            });
        });
    if !open || done {
        s.show_plugin_manager = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
    use crate::plugin_products::{
        menu_entries, prefs_for_tests, set_chosen_format, set_hide_duplicates, Prefs,
    };
    use std::path::PathBuf;
    use std::sync::MutexGuard;
    /// QC, build 45: the LADSPA section could not be reached. It was drawn below the table, and
    /// the table's list took the window's room, so at the size the window opens at on Traven's
    /// machine — 640×435 egui points, saved zoom 1.10 — the heading was under the list and a
    /// click never got to it (on the installed build QC saw no section in the window at all).
    /// The old proof ran at 900×600, a size the app never shows him, and it passed while the app
    /// did not. The section now has a strip of its own above the buttons, and this test proves it
    /// at **that** size: on screen, and it opens when it is clicked.
    #[test]
    fn the_ladspa_scan_section_is_on_screen_at_the_shipped_window_size() {
        const WIDTH: f32 = 640.0;
        const HEIGHT: f32 = 435.0;
        let p = crate::model::Project::demo();
        let mut s = UiState::new();
        s.show_plugin_manager = true;
        let mut h = crate::ui_test::Harness::new(WIDTH, HEIGHT);
        h.record_widgets();
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        let (_, rect) = h
            .find_label_rect("LADSPA scan")
            .expect("the bottom section is drawn");
        assert!(
            rect.top() >= 0.0 && rect.bottom() <= HEIGHT + 1.0 && rect.right() <= WIDTH + 1.0,
            "the LADSPA scan section is outside the {WIDTH}×{HEIGHT} window the app opens at: \
             {rect:?}"
        );
        // Not just painted: opening it shows its content, still inside the window.
        h.click(rect.center(), |ui| show(ui.ctx(), &p, &mut s));
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        let (_, folders) = h
            .find_label_rect("Plug-in folders")
            .expect("the section opened and shows where plug-ins are looked for");
        assert!(
            folders.top() >= 0.0 && folders.bottom() <= HEIGHT + 1.0,
            "the open section is inside the window: {folders:?}"
        );
        // Q10's Menus column is the way back from a format the menus leave out: it must be in
        // the window at the size the window opens at too, not only on a wide one.
        let (_, menus) = h
            .find_label_rect("Menus")
            .expect("the Menus column is drawn");
        assert!(
            menus.left() >= 0.0 && menus.right() <= WIDTH + 1.0,
            "the Menus column is outside the {WIDTH}×{HEIGHT} window: {menus:?}"
        );
        if let Some((_, hidden)) = h.find_label_rect("Hidden") {
            assert!(
                hidden.left() >= 0.0 && hidden.right() <= WIDTH + 1.0,
                "the mark that says a format is left out is outside the window: {hidden:?}"
            );
        }
    }

    /// Issue #163's release note: a LADSPA library that could not be read is listed at the
    /// bottom of the Plugin Manager with the scan folders. "At the bottom" must still be on
    /// screen: the table above it fills the window, so the section needs to be reachable.
    #[test]
    fn the_ladspa_scan_section_at_the_bottom_is_on_screen() {
        let p = crate::model::Project::demo();
        let mut s = UiState::new();
        s.show_plugin_manager = true;
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.record_widgets();
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        let (_, rect) = h
            .find_label_rect("LADSPA scan")
            .expect("the bottom section is drawn");
        assert!(
            rect.bottom() <= 600.0 + 1.0,
            "the LADSPA scan section is below the window: {rect:?}"
        );
    }

    #[test]
    fn the_window_opens_from_the_menu_and_closes_again() {
        let mut p = crate::model::Project::demo();
        let mut s = UiState::new();
        assert!(crate::menus::enabled("Plugin Manager", &p, &s));
        crate::menus::apply("Plugin Manager", &mut p, &mut s);
        assert!(s.show_plugin_manager);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        assert!(s.show_plugin_manager, "drawing it does not close it");
        assert_eq!(
            hosted_plugins::scan_status(),
            Scan::Done,
            "the window starts the scan"
        );
    }

    /// The same product in two formats: a test catalog with one Audio Unit and one VST3 named
    /// alike, and a second product installed once.
    fn product_installed_twice() -> (MutexGuard<'static, ()>, Vec<PluginInfo>) {
        let guard = install_catalog_for_menu_tests(vec![
            PluginInfo {
                format: Format::AudioUnit,
                id: "au-pro-test".into(),
                name: "Pro-Test".into(),
                vendor: "Test Audio".into(),
                path: PathBuf::new(),
                instrument: false,
            },
            PluginInfo {
                format: Format::Vst3,
                id: "vst-pro-test".into(),
                name: "Pro-Test".into(),
                vendor: "Test Audio".into(),
                path: PathBuf::new(),
                instrument: false,
            },
            PluginInfo {
                format: Format::Clap,
                id: "clap-solo".into(),
                name: "Solo".into(),
                vendor: "Test Audio".into(),
                path: PathBuf::new(),
                instrument: false,
            },
        ]);
        (guard, hosted_plugins::catalog())
    }

    /// Q10: the Plugin Manager lists every format either way — the menus' switch never empties
    /// this list — and the format the menus leave out says so.
    #[test]
    fn the_manager_lists_both_formats_and_marks_the_one_the_menus_leave_out() {
        let _prefs = prefs_for_tests(Prefs::default());
        let (_installed, catalog) = product_installed_twice();
        let ladspa = plugins::Catalog::default();

        let rows = entries(&catalog, &ladspa);
        let pro: Vec<&Entry> = rows.iter().filter(|e| e.name == "Pro-Test").collect();
        assert_eq!(pro.len(), 2, "both formats are listed, whatever the menus do");
        let formats: Vec<&str> = pro.iter().map(|e| e.format.as_str()).collect();
        assert!(formats.contains(&"Audio Unit") && formats.contains(&"VST3"));

        // macOS loads the AU; elsewhere the VST3 is the one the menus list.
        let (offered, hidden): (Vec<&&Entry>, Vec<&&Entry>) =
            pro.iter().partition(|e| e.menus == Menus::Offered);
        assert_eq!(offered.len(), 1, "one format is the one the menus list");
        assert_eq!(hidden.len(), 1, "the other one says it is hidden from them");
        let expected = if cfg!(target_os = "macos") {
            "Audio Unit"
        } else {
            "VST3"
        };
        assert_eq!(offered[0].format, expected);
        let (product, format) = hidden[0].choice.clone().expect("the hidden row is clickable");
        assert_eq!(format, hidden[0].menus_format());
        assert_eq!(product.name, "pro-test", "the product is the choice's key");

        // The product installed once says nothing: there is nothing to choose.
        let solo = rows.iter().find(|e| e.name == "Solo").expect("Solo is listed");
        assert_eq!(solo.menus, Menus::Only);

        // Making the hidden format the one the menus list moves the mark, and the menus follow.
        set_chosen_format(&product, format);
        let rows = entries(&hosted_plugins::catalog(), &ladspa);
        let pro: Vec<&Entry> = rows.iter().filter(|e| e.name == "Pro-Test").collect();
        let offered = pro
            .iter()
            .find(|e| e.menus == Menus::Offered)
            .expect("one format is offered");
        assert_eq!(offered.format, format.name());
        assert_eq!(
            menu_entries(&hosted_plugins::catalog()).len(),
            2,
            "the menus list two products (Pro-Test once, Solo once)"
        );
    }

    /// With the switch off every format is in the menus, so nothing is marked hidden — but both
    /// formats are still listed here.
    #[test]
    fn the_manager_lists_both_formats_with_the_switch_off_too() {
        let _prefs = prefs_for_tests(Prefs::default());
        let (_installed, catalog) = product_installed_twice();
        set_hide_duplicates(false);
        let rows = entries(&catalog, &plugins::Catalog::default());
        let pro: Vec<&Entry> = rows.iter().filter(|e| e.name == "Pro-Test").collect();
        assert_eq!(pro.len(), 2, "both formats are listed");
        assert!(
            pro.iter().all(|e| e.menus == Menus::Only),
            "with the switch off nothing is left out, so nothing says it is"
        );
        set_hide_duplicates(true);
    }

    /// The window draws the switch, both rows and the hidden mark, at the size it opens at: the
    /// switch is where he meets the whole list, as the ticket asks.
    #[test]
    fn the_window_draws_the_switch_and_the_hidden_format() {
        let _prefs = prefs_for_tests(Prefs::default());
        let (_installed, _catalog) = product_installed_twice();
        let p = crate::model::Project::demo();
        let mut s = UiState::new();
        s.show_plugin_manager = true;
        let mut h = crate::ui_test::Harness::new(1000.0, 600.0);
        h.record_widgets();
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        assert!(
            h.find_label_rect("Hide duplicate plug-ins").is_some(),
            "the switch is drawn in the window"
        );
        assert!(
            h.find_label_rect("Hidden").is_some(),
            "the format the menus leave out is marked"
        );
        assert!(
            h.find_label_rect("Menus").is_some(),
            "and the one they list is marked"
        );
    }

    impl Entry {
        /// The format this row is, for the tests.
        fn menus_format(&self) -> Format {
            [Format::AudioUnit, Format::Vst3, Format::Clap]
                .into_iter()
                .find(|f| f.name() == self.format)
                .expect("a hosted row's format has a name")
        }
    }

    /// Q19 / arch: the Plugin Manager says which rows cannot load here, in words that mean
    /// something, so a plug-in that would silently refuse is found before it is inserted.
    #[test]
    fn the_manager_marks_an_intel_only_plug_in() {
        let _prefs = prefs_for_tests(Prefs::default());
        let intel = PluginInfo {
            format: Format::Vst3,
            id: "old-intel".into(),
            name: "Old Intel".into(),
            vendor: "Test Audio".into(),
            path: PathBuf::from("/plug-ins/old.vst3"),
            instrument: false,
        };
        let _guard = install_catalog_for_menu_tests(vec![intel.clone()]);
        crate::hosted_plugins::mark_intel_only_for_tests(&intel);
        let p = crate::model::Project::demo();
        let mut s = UiState::new();
        s.show_plugin_manager = true;
        let mut h = crate::ui_test::Harness::new(1000.0, 600.0);
        h.record_widgets();
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        assert!(
            h.find_label_rect("Intel-only: cannot load on this Mac").is_some(),
            "the row says the plug-in cannot load on this Mac"
        );
    }

    /// Q30: the per-plug-in process switch is on its row in the Plugin Manager, where the whole
    /// list is met, and the plug-in preferences remember it.
    #[test]
    fn the_manager_offers_a_plug_in_its_own_process() {
        let _prefs = prefs_for_tests(Prefs::default());
        let vst = PluginInfo {
            format: Format::Vst3,
            id: "com.brainworx.bx-crispytuner".into(),
            name: "bx_crispytuner".into(),
            vendor: "Brainworx".into(),
            path: PathBuf::from("/plug-ins/bx.vst3"),
            instrument: false,
        };
        let _guard = install_catalog_for_menu_tests(vec![vst.clone()]);
        let p = crate::model::Project::demo();
        let mut s = UiState::new();
        s.show_plugin_manager = true;
        let mut h = crate::ui_test::Harness::new(1000.0, 600.0);
        h.record_widgets();
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        assert!(
            h.find_label_rect("In-process").is_some(),
            "the row carries the process switch"
        );
        assert!(
            !crate::plugin_products::in_process_asked(&vst),
            "and it starts on the policy: sandboxed"
        );
    }

    /// Q30: one choice for the whole catalog, beside Rescan.
    #[test]
    fn the_manager_offers_sandbox_all_and_in_process_all() {
        let _prefs = prefs_for_tests(Prefs::default());
        let vst = PluginInfo {
            format: Format::Vst3,
            id: "com.brainworx.bx-crispytuner".into(),
            name: "bx_crispytuner".into(),
            vendor: "Brainworx".into(),
            path: PathBuf::from("/plug-ins/bx.vst3"),
            instrument: false,
        };
        let _guard = install_catalog_for_menu_tests(vec![vst]);
        let p = crate::model::Project::demo();
        let mut s = UiState::new();
        s.show_plugin_manager = true;
        let mut h = crate::ui_test::Harness::new(1000.0, 600.0);
        h.record_widgets();
        h.settle(|ui| show(ui.ctx(), &p, &mut s));
        assert!(
            h.find_label_rect("Sandbox all").is_some(),
            "the whole-catalog Sandbox all"
        );
        assert!(
            h.find_label_rect("In-process all").is_some(),
            "and In-process all"
        );
    }
}
