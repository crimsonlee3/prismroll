//! The Audio FX plug-in picker (Logic: the insert slot's plug-in menu): a search field, the
//! categories as submenus, and a flat result list while a search is typed.
//!
//! The categories are Logic's, in its order, so the menu reads the same as a Logic channel
//! strip's. Categories with no effect yet are shown disabled rather than hidden, which keeps
//! the list stable as effects are added. Installed third-party plug-ins (CLAP, VST3, Audio Units)
//! follow in a submenu for each format, from the catalog in `crate::hosted_plugins`.
//!
//! Home of the two pieces every plug-in menu needs to be usable:
//!
//! - [`search_menu`]: the menu a search field lives in. A menu's default close behaviour closes
//!   the popup on *any* click in it, including the click that focuses the search field, so a
//!   menu with a field must not close on clicks inside it.
//! - [`scrollable_list`]: a menu list that never grows past the window and scrolls its rows, so
//!   the tail of a long plug-in list is reachable with the wheel and the arrow keys.
use crate::hosted_plugins::{PluginInfo, Scan};
use crate::i18n::tr;
use egui::Ui;
use prowave_engine::FxKind;

/// Logic's Audio FX categories, in the order of its menu.
pub const CATEGORIES: [&str; 14] = [
    "Amps and Pedals",
    "Delay",
    "Distortion",
    "Dynamics",
    "EQ",
    "Filter",
    "Imaging",
    "Metering",
    "Modulation",
    "Multi Effects",
    "Pitch",
    "Reverb",
    "Specialized",
    "Utility",
];

/// What the user chose in the picker.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pick {
    Effect(FxKind),
    /// A Kardeaa unit: the engine unit it runs on and its face number (`kardeaa.rs`).
    Face(FxKind, u8),
    /// A LADSPA plug-in found on this computer.
    Plugin(crate::plugins::PluginId),
    /// An installed CLAP, VST3 or Audio Unit plug-in.
    Hosted(crate::hosted_plugins::PluginInfo),
}

/// The id of the picker's search field. Fixed, not an auto id: the list under the field changes
/// when the search narrows the menu, and an auto id would shift with it and take the keyboard's
/// focus away after the first character.
const SEARCH_ID: &str = "prowave.plugin_picker.search";

/// What the menu chrome (frame, the rows above the list, the search field and the "Hide duplicate
/// plug-ins" switch at the foot) may take; the rest of the window is left for the list itself.
const MENU_CHROME: f32 = 240.0;

/// A `--layout-shots` scene asks the next plug-in lists to be drawn scrolled to their end, so
/// a picture can show the tail a wheel or the arrow keys reach (see `shot_mixer_scene`). Never
/// set by the app.
pub static SHOT_SCROLL_TO_END: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The tallest a plug-in list inside a menu may be: a long list gets the window's height less
/// the menu's own chrome, never more than a comfortable menu. Keeping the list this short is
/// what keeps the whole menu on screen, where its tail can be scrolled to.
pub fn list_max_height(ctx: &egui::Context) -> f32 {
    (ctx.content_rect().height() - MENU_CHROME).clamp(120.0, 520.0)
}

/// The menu that holds a search field (`Popup::menu`, but clicks inside it do not close it).
///
/// `Popup::menu` uses [`egui::PopupCloseBehavior::CloseOnClick`], which closes the popup on any
/// click once it is open — including the click that puts the cursor in the search field. That is
/// "the whole window disappears when I try to use the search bar" (Traven). The menu must stay
/// open while the field is used; a click outside still closes it, Escape always does, and a
/// chosen item closes it through the caller's `ui.close()`.
pub fn search_menu(response: &egui::Response) -> egui::Popup<'_> {
    // The popup is declared a menu in egui's UI stack, with its close behaviour carried into
    // the submenus' config: a click inside stays inside, a click outside closes, Escape closes.
    //
    // What made the submenus "move around" (Traven, 0.4.0: "that plugin menu just needs to stay
    // off to the right … I feel like right now it's able to move around") was not the anchor: a
    // submenu body that stretched to `ui.available_width()` inside a fresh popup asked for the
    // whole screen, so egui pushed it aside to fit and it landed under the menu it belongs to.
    // The submenu bodies bound their width (`vendor_list`, `plugin_list`), and the test holds the
    // submenu to the right of its row while the pointer travels into it.
    let mut config = egui::menu::MenuConfig::default();
    config.close_behavior = egui::PopupCloseBehavior::CloseOnClickOutside;
    egui::Popup::menu(response)
        .close_behavior(config.close_behavior)
        .info(
            egui::UiStackInfo::new(egui::UiKind::Menu)
                .with_tag_value(egui::menu::MenuConfig::MENU_CONFIG_TAG, config),
        )
}

/// A menu list that scrolls when it is long, with the wheel and by following the keyboard's
/// focus. Never taller than [`list_max_height`], so the menu (and with it the list's end) is on
/// screen at 1024×700 and in a tall window alike.
pub fn scrollable_list<R>(
    ui: &mut Ui,
    id_salt: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let shot_end = SHOT_SCROLL_TO_END.load(std::sync::atomic::Ordering::Relaxed);
    // The `--layout-shots` picture of a menu's end: the shot shows the tail of the list, which
    // is what the wheel and the arrow keys reach. Never set by the app. The offset that puts the
    // end in view is only known after a pass has measured the list, so it is kept per list.
    let end_id = ui.make_persistent_id((id_salt, "shot-scroll-end"));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(id_salt)
        .max_height(list_max_height(ui.ctx()))
        .auto_shrink([false, true]);
    if shot_end {
        let offset = ui.data(|d| d.get_temp::<f32>(end_id).unwrap_or(0.0));
        area = area.vertical_scroll_offset(offset);
    }
    let out = area.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    if shot_end {
        let end = (out.content_size.y - out.inner_rect.height()).max(0.0);
        ui.data_mut(|d| d.insert_temp(end_id, end));
    }
    out
}

/// A row in a menu list: a button that the list scrolls to when the arrow keys put the focus on
/// it. Without this the keyboard can reach rows below the fold but the list never moves, so the
/// focused row cannot be seen or activated.
pub fn row(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let response = ui.button(text);
    if response.has_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Traven, testing 0.4.0: "I feel like I have to immediately scroll too far, maybe there's too
/// many spaces between those manufacturers." The menu's rows and the gaps between them are
/// tighter than a button's default, so markedly more names fit at the same window height. The
/// text is the same size: this is density, not a smaller menu, so nothing becomes cramped.
pub fn tight_rows(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.spacing_mut().button_padding = egui::vec2(6.0, 1.0);
    // A menu row's height is the text's plus its padding, but never less than the interaction
    // size: a submenu button with default padding is 21 points tall where its text is 14.
    ui.spacing_mut().interact_size.y = 14.0;
}

/// A submenu row in a scrolling menu list (a category, a vendor): the list follows the keyboard's
/// focus here too.
pub fn submenu_row<R>(
    ui: &mut Ui,
    text: impl Into<egui::WidgetText>,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let response = ui.menu_button(text, add);
    if response.response.has_focus() {
        response.response.scroll_to_me(None);
    }
    response
}

/// The category Logic files `kind` under.
pub fn category(kind: FxKind) -> &'static str {
    match kind {
        FxKind::Amp => "Amps and Pedals",
        FxKind::Delay => "Delay",
        FxKind::Overdrive => "Distortion",
        FxKind::Compressor
        | FxKind::MultiComp
        | FxKind::Gate
        | FxKind::DeEsser
        | FxKind::Limiter
        | FxKind::Fet76
        | FxKind::Opto2a
        | FxKind::BusVca
        | FxKind::ClassicVca => "Dynamics",
        FxKind::ChannelEq
        | FxKind::MultiEq
        | FxKind::PultEq
        | FxKind::ConsoleEq
        | FxKind::GraphicEq => "EQ",
        FxKind::Filter => "Filter",
        FxKind::Chorus | FxKind::Phaser | FxKind::Flanger => "Modulation",
        FxKind::Spreader => "Imaging",
        FxKind::PitchCorrection => "Pitch",
        FxKind::Reverb | FxKind::ColourVerb | FxKind::SilkVerb => "Reverb",
        FxKind::Plugin => "Specialized",
    }
}

/// Whether an insert menu offers an effect. The Multi-Band EQ and the Channel EQ are the same
/// twelve-band EQ now (Pro-Q style), so only the Channel EQ is listed; a project that still
/// holds a Multi-Band EQ loads it and opens it in the same EQ window. The four analog
/// compressors are models of the one Compressor plug-in (the window's model menu, as in Logic),
/// so the menu offers "Compressor" and not the circuits behind it. The Multi-Band Compressor is
/// its own plug-in and stays in the menu.
pub fn offered(kind: FxKind) -> bool {
    kind != FxKind::MultiEq && !crate::model::is_analog_compressor(kind)
}

/// Whether `kind` matches a search: its name, ignoring case and surrounding spaces. An empty
/// search matches everything.
pub fn matches(kind: FxKind, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || kind.name().to_lowercase().contains(&query)
}

/// Draws the picker into `ui` and returns the choice, if the user made one. `search` is kept
/// by the caller so the field survives the frames the menu is open.
///
/// The search field sits at the top of the menu and does not scroll away; the categories and the
/// plug-in lists below it are in [`scrollable_list`], so a long menu scrolls to its end.
pub fn show(ui: &mut Ui, search: &mut String) -> Option<Pick> {
    // The first time a picker opens, the installed plug-ins are listed in the background.
    crate::hosted_plugins::scan(false);
    // Our DAW: instruments go in the Instrument slot, not among effects.
    let installed: Vec<PluginInfo> = crate::hosted_plugins::catalog()
        .into_iter()
        .filter(|info| !info.instrument)
        .collect();
    // A product installed in more than one format is listed once, with the format the menus load
    // (unless the switch below is off, when every format is listed).
    let catalog = crate::plugin_products::menu_entries(&installed);
    ui.set_min_width(200.0);
    let field = ui.add(
        egui::TextEdit::singleline(search)
            .id(ui.make_persistent_id(SEARCH_ID))
            .hint_text(tr("Search"))
            .desired_width(f32::INFINITY),
    );
    // Typing goes straight into the search, as in Logic's plug-in menu (Traven: "I couldn't
    // type in there").
    if ui.ctx().memory(|m| m.focused().is_none()) {
        field.request_focus();
    }
    let mut picked = None;
    tight_rows(ui);
    scrollable_list(ui, "picker", |ui| {
        if search.trim().is_empty() {
            for name in CATEGORIES {
                let kinds: Vec<FxKind> = FxKind::ALL
                    .iter()
                    .copied()
                    .filter(|kind| offered(*kind) && category(*kind) == name)
                    .collect();
                let faces: Vec<(FxKind, u8, String)> = crate::kardeaa::picker_faces()
                    .into_iter()
                    .filter(|(kind, _, _)| category(*kind) == name)
                    .collect();
                ui.add_enabled_ui(!kinds.is_empty() || !faces.is_empty(), |ui| {
                    submenu_row(ui, tr(name), |ui| {
                        for kind in kinds {
                            if row(ui, kind.name()).clicked() {
                                picked = Some(Pick::Effect(kind));
                            }
                        }
                        // Traven's analog units, each by its own name (2026-12-12: they were
                        // only reachable as models inside the Compressor).
                        if !faces.is_empty() {
                            ui.separator();
                            for (kind, face, label) in faces {
                                if row(ui, label).clicked() {
                                    picked = Some(Pick::Face(kind, face));
                                }
                            }
                        }
                    });
                });
            }
            if picked.is_none() {
                picked = plugin_menu(ui);
            }
            hosted_menus(ui, &catalog, &mut picked);
        } else {
            let mut any = false;
            let query = search.trim().to_lowercase();
            for info in crate::plugins::catalog().effects() {
                if info.name.to_lowercase().contains(&query) {
                    any = true;
                    if row(ui, &info.name).clicked() {
                        picked = Some(Pick::Plugin(crate::plugins::intern(&info.plugin_ref())));
                    }
                }
            }
            for kind in FxKind::ALL {
                if offered(kind) && matches(kind, search) {
                    any = true;
                    if row(ui, kind.name()).clicked() {
                        picked = Some(Pick::Effect(kind));
                    }
                }
            }
            for (kind, face, label) in crate::kardeaa::picker_faces() {
                if label.to_lowercase().contains(&query) || "kardeaa".contains(&query) {
                    any = true;
                    if row(ui, label).clicked() {
                        picked = Some(Pick::Face(kind, face));
                    }
                }
            }
            let query = search.trim().to_lowercase();
            // Every match is shown: the list scrolls, so the search does not have to be narrowed
            // to fit (which used to hide the tail of a big third-party catalog).
            for info in catalog
                .iter()
                .filter(|info| info.name.to_lowercase().contains(&query))
            {
                any = true;
                // The format is on the row: a menu that hides a duplicate still says which
                // format it will load.
                let mut label =
                    format!("{} ({})", info.name, crate::plugin_products::tag(info.format));
                if crate::hosted_plugins::is_intel_only(info) {
                    label.push_str(" \u{2014} ");
                    label.push_str(&tr("Intel-only: cannot load on this Mac"));
                }
                if row(ui, label).clicked() {
                    picked = Some(Pick::Hosted(info.clone()));
                }
            }
            if !any {
                ui.weak(tr("No plug-ins match"));
            }
        }
    });
    // The switch that hides a product's duplicate formats sits at the foot of the menu he picks
    // from, so the one place he meets the list is the place he can change it.
    ui.separator();
    crate::plugin_products::toggle(ui);
    picked
}

/// The "LADSPA Plug-ins" submenu: the effects the scan found, by name. The first time it is
/// drawn it starts the scan, which runs in the background.
fn plugin_menu(ui: &mut Ui) -> Option<Pick> {
    crate::plugins::ensure_scanned();
    let mut picked = None;
    submenu_row(ui, tr("LADSPA Plug-ins"), |ui| {
        let catalog = crate::plugins::catalog();
        let mut any = false;
        scrollable_list(ui, "ladspa", |ui| {
            for info in catalog.effects() {
                any = true;
                if row(ui, &info.name).clicked() {
                    picked = Some(Pick::Plugin(crate::plugins::intern(&info.plugin_ref())));
                    ui.close();
                }
            }
        });
        if !any {
            ui.add_enabled(
                false,
                egui::Label::new(if catalog.scanning || !catalog.scanned {
                    tr("Scanning for plug-ins…")
                } else {
                    tr("No LADSPA plug-ins found")
                }),
            );
        }
    });
    picked
}

/// The installed plug-ins below the categories: **one manufacturer per row**, and that maker's
/// plug-ins in the submenu that hangs to its right. Two levels, no more — a format level used to
/// sit in between, so a maker's products were three submenus away (Traven, 0.4.0: "you go to a
/// manufacturer and then inside the manufacturer's folder should be all the plugs"). Each plug-in
/// row carries the tag of the format it will load, so nothing is anonymous without the format
/// level. The maker list scrolls: a computer with a thousand Audio Units has more makers than a
/// menu is tall.
fn hosted_menus(ui: &mut Ui, catalog: &[PluginInfo], picked: &mut Option<Pick>) {
    if matches!(crate::hosted_plugins::scan_status(), Scan::Running(..)) {
        ui.separator();
        ui.weak(tr("Scanning plug-ins…"));
    }
    if catalog.is_empty() {
        return;
    }
    ui.separator();
    let all: Vec<&PluginInfo> = catalog.iter().collect();
    vendor_list(ui, &all, picked);
}

/// The manufacturers of the installed plug-ins, one row each. Scrolls: a computer with a
/// thousand plug-ins has more makers than a menu is tall (upstream v0.3.1 #163).
fn vendor_list(ui: &mut Ui, catalog: &[&PluginInfo], picked: &mut Option<Pick>) {
    tight_rows(ui);
    // The submenu's own width: without it the body asks for the whole screen, gets pushed
    // aside to fit, and lands under the menu it belongs to instead of beside it.
    ui.set_min_width(200.0);
    ui.set_max_width(360.0);
    // The catalog is sorted by manufacturer, so each one's plug-ins are together.
    scrollable_list(ui, "hosted-vendors", |ui| {
        for group in catalog.chunk_by(|a, b| a.vendor.eq_ignore_ascii_case(&b.vendor)) {
            let vendor = match group[0].vendor.as_str() {
                "" => "—",
                vendor => vendor,
            };
            submenu_row(ui, vendor, |ui| plugin_list(ui, group, picked));
        }
    });
}

/// One manufacturer's plug-ins (the manufacturer submenu). Scrolls: a whole bundle under one
/// maker is longer than a menu can be (upstream v0.3.1 #163, the "manufacturer list").
///
/// Each row carries the tag of the format it will load (`AU`, `VST3`, `CLAP`): with the
/// duplicates hidden a product is listed once, and the row says which of its formats that is.
fn plugin_list(ui: &mut Ui, group: &[&PluginInfo], picked: &mut Option<Pick>) {
    tight_rows(ui);
    ui.set_min_width(200.0);
    ui.set_max_width(360.0);
    scrollable_list(ui, "hosted-plugins", |ui| {
        let mut chosen: Option<&PluginInfo> = None;
        for info in group {
            ui.horizontal(|ui| {
                if row(ui, &info.name).clicked() {
                    chosen = Some(info);
                }
                ui.label(crate::plugin_products::tag_text(info.format));
                if crate::hosted_plugins::is_intel_only(info) {
                    ui.label(crate::plugin_products::intel_text());
                }
            });
        }
        if let Some(info) = chosen {
            *picked = Some(Pick::Hosted((*info).clone()));
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    /// Prints the stock units and their parameters as Markdown, for the 1:1 Logic parity list
    /// that Claude takes as its brief: the ranges are what a Logic control has to map onto.
    /// `cargo test -p prowave-app --offline print_plugin_parity_inventory -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print_plugin_parity_inventory() {
        use prowave_engine::FxKind;
        let logic_names = [
            "Channel EQ",
            "Compressor",
            "Noise Gate",
            "Limiter",
            "DeEsser 2",
            "Pitch Correction",
            "Stereo Spread",
            "Spreader",
            "Flanger",
            "ChromaVerb",
            "SilverVerb",
            "Space Designer",
            "Tape Delay",
            "Stereo Delay",
            "Chorus",
            "Phaser",
            "Overdrive",
            "Amp Designer",
            "Pedalboard",
            "Vintage EQ Collection",
            "Channel Strip",
            "Exciter",
            "Multipressor",
            "Expander",
            "BPM Counter",
            "Beat Break",
            "Step FX",
            "PShft",
            "EnVerb",
            "SmpleDly",
            "Bass Amp",
            "Studio Bass",
            "ChromaGlow",
            "Phat FX",
            "Gain",
            "Auto Filter",
            "Tremolo",
            // The short names Logic's own inserts carry (the library audit's list).
            "PitchCor",
            "Ensemble",
            "Expander",
            "BPM Counter",
            "Bitcrusher",
            "PShft",
            "Transposer",
            "Multipr",
            "Pedalboard",
            "Remix FX",
            "Delay D",
            "EFM1",
            "EnVerb",
            "Gain",
            "Microphaser",
            "PtVerb",
            "SmpleDly",
            "Step FX",
            "Strings",
            "Bass Amp",
            "ChromaGlow",
            "ClipDist",
            "ES P",
            "Horns",
            "Mellotron",
            "Note Rep",
            "Phat FX",
            "Spread",
            "Studio Bass",
        ];
        for name in logic_names {
            let mapped = FxKind::from_name(name);
            println!("| {name} | {} |", mapped.map_or("—", |k| k.name()));
        }
        println!("\n----\n");
        for kind in FxKind::ALL {
            println!("### {} — {}", kind.name(), category(kind));
            println!();
            println!("| # | parameter | range | default | unit | log |");
            println!("|---|---|---|---|---|---|");
            for (index, info) in kind.params().iter().enumerate() {
                println!(
                    "| {index} | {} | {}..{} | {} | {} | {} |",
                    info.name, info.min, info.max, info.default, info.unit,
                    if info.log { "yes" } else { "" }
                );
            }
            println!();
        }
    }

    use super::*;
    use crate::ui_test::Harness;
    use egui::{Event, Modifiers, PointerButton, Pos2, Rect};

    #[test]
    fn the_multi_band_eq_is_not_offered_but_the_channel_eq_is() {
        // One EQ now: an old Multi-Band EQ project still loads it (project_io tests that) and
        // opens the same EQ window, but a new insert is always the Channel EQ.
        assert!(!offered(FxKind::MultiEq));
        assert!(offered(FxKind::ChannelEq));
        // The four analog compressors are models of the merged Compressor (its window's model
        // menu); only the Compressor and the separate Multi-Band Compressor are plug-ins.
        for circuit in [
            FxKind::Fet76,
            FxKind::Opto2a,
            FxKind::BusVca,
            FxKind::ClassicVca,
        ] {
            assert!(
                !offered(circuit),
                "{} is a Compressor model, not a separate plug-in",
                circuit.name()
            );
        }
        for kind in [FxKind::Compressor, FxKind::MultiComp] {
            assert!(offered(kind), "{} vanished from the insert menu", kind.name());
        }
        for kind in FxKind::ALL {
            if kind == FxKind::MultiEq || crate::model::is_analog_compressor(kind) {
                continue;
            }
            assert!(offered(kind), "{kind:?} vanished from the insert menu");
        }
    }

    #[test]
    fn every_effect_is_in_a_category_of_the_menu() {
        for kind in FxKind::ALL {
            assert!(
                CATEGORIES.contains(&category(kind)),
                "{kind:?} is in {:?}, which the menu does not show",
                category(kind)
            );
        }
    }

    #[test]
    fn the_categories_follow_logics_menu() {
        assert_eq!(CATEGORIES[0], "Amps and Pedals");
        assert_eq!(CATEGORIES[1], "Delay");
        assert_eq!(CATEGORIES[4], "EQ");
        assert_eq!(CATEGORIES[11], "Reverb");
    }

    #[test]
    fn search_matches_a_name_ignoring_case_and_spaces() {
        assert!(matches(FxKind::ChannelEq, " channel "));
        assert!(matches(FxKind::ChannelEq, "EQ"));
        assert!(matches(FxKind::MultiComp, "band"));
        assert!(!matches(FxKind::Delay, "reverb"));
        assert!(matches(FxKind::Delay, ""), "an empty search shows all");
    }

    /// The height a menu may use for a list: it follows the window, but the menu never takes all
    /// of it, so the menu (and the list's tail) is always on screen.
    #[test]
    fn the_list_height_follows_the_window_and_never_takes_all_of_it() {
        for (w, h) in [(1024.0, 700.0), (1024.0, 1400.0), (800.0, 480.0)] {
            let mut harness = Harness::new(w, h);
            // The window's size is known once a frame has run.
            harness.frame(vec![], |_ui| {});
            let max = list_max_height(&harness.ctx);
            assert!(max > 100.0, "{max} is no list");
            assert!(
                max < h - 100.0,
                "a {max}-point list leaves no room for the menu's own rows at {h}"
            );
        }
        // A tall window gets the comfortable menu cap, not a list as tall as the screen.
        let mut tall = Harness::new(1024.0, 1600.0);
        tall.frame(vec![], |_ui| {});
        assert_eq!(list_max_height(&tall.ctx), 520.0);
    }

    /// Where the menus in these tests open from: low in the window, as an insert slot in the
    /// Mixer is, so a menu of a normal size has to be pulled up on screen.
    fn slot() -> Rect {
        Rect::from_center_size(Pos2::new(280.0, 560.0), egui::vec2(140.0, 16.0))
    }

    /// One frame of the real picker in its menu. `open` opens the popup on the first frame (a
    /// test cannot click an insert slot it did not draw); the Mixer's menus open it from the
    /// slot's click.
    fn picker_frame(
        h: &mut Harness,
        events: Vec<Event>,
        open: &mut bool,
        search: &mut String,
        picked: &mut Option<Pick>,
    ) {
        h.frame(events, |ui| {
            let resp = ui.interact(
                slot(),
                ui.make_persistent_id("picker-test-slot"),
                egui::Sense::click(),
            );
            if *open {
                *open = false;
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
            }
            search_menu(&resp).show(|ui| {
                if let Some(found) = show(ui, search) {
                    *picked = Some(found);
                }
            });
        });
    }

    fn picker_click(
        h: &mut Harness,
        pos: Pos2,
        open: &mut bool,
        search: &mut String,
        picked: &mut Option<Pick>,
    ) {
        picker_frame(h, vec![Event::PointerMoved(pos)], open, search, picked);
        picker_frame(
            h,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            open,
            search,
            picked,
        );
        picker_frame(
            h,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            open,
            search,
            picked,
        );
        picker_frame(h, vec![], open, search, picked);
    }

    /// The picker's menu must survive the click that puts the cursor in the search field, keep
    /// the focus there while the list narrows, and show the matching results. The default
    /// `Popup::menu` closes on that click — Traven's "the whole window disappears when I try to
    /// use the search bar".
    #[test]
    fn clicking_the_search_field_keeps_the_menu_open_and_typing_narrows_the_list() {
        let mut h = Harness::new(1024.0, 700.0);
        h.record_widgets();
        let (mut search, mut picked, mut open) = (String::new(), None, true);
        // Open the popup and let its sizing pass finish.
        for _ in 0..4 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        assert!(egui::Popup::is_any_open(&h.ctx), "the insert menu opened");
        let field = h
            .find_hint_rect("Search")
            .expect("the search field is on screen");
        assert_eq!(picked, None, "nothing is chosen yet");

        picker_click(
            &mut h,
            field.1.center(),
            &mut open,
            &mut search,
            &mut picked,
        );
        assert_eq!(
            h.ctx.memory(|m| m.focused()),
            Some(field.0),
            "the click put the keyboard in the search field"
        );
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "clicking the search field closed the menu"
        );

        // Type one character per frame, as a keyboard does; the picker narrows as it goes.
        for c in ["c", "h", "a", "n", "n", "e", "l"] {
            picker_frame(
                &mut h,
                vec![Event::Text(c.to_string())],
                &mut open,
                &mut search,
                &mut picked,
            );
        }
        assert_eq!(search, "channel", "every keystroke reached the field");
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the typing narrowed the list without closing the menu"
        );
        let result = h
            .find_label_rect("Channel EQ")
            .expect("the narrowed list still shows its result");
        picker_click(
            &mut h,
            result.1.center(),
            &mut open,
            &mut search,
            &mut picked,
        );
        assert_eq!(
            picked,
            Some(Pick::Effect(FxKind::ChannelEq)),
            "the result was clickable while the menu held the search field"
        );
    }

    /// A long list in a menu is reachable to its last row with the wheel. Before the scrolling
    /// list, a menu longer than the space under its slot ran off the window and its tail could
    /// not be reached at all.
    #[test]
    fn a_long_menu_list_scrolls_to_its_last_row() {
        const ROWS: usize = 40;
        const LIST_HEIGHT_SALT: &str = "scroll-test";
        struct State {
            open: bool,
            first: Option<Rect>,
            last: Option<Rect>,
            content: f32,
            clicked: Option<usize>,
        }
        fn frame(h: &mut Harness, events: Vec<Event>, st: &mut State) {
            h.frame(events, |ui| {
                let resp = ui.interact(
                    slot(),
                    ui.make_persistent_id("scroll-test-slot"),
                    egui::Sense::click(),
                );
                if st.open {
                    st.open = false;
                    egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
                }
                search_menu(&resp).show(|ui| {
                    let out = scrollable_list(ui, LIST_HEIGHT_SALT, |ui| {
                        for n in 0..ROWS {
                            let r = row(ui, format!("Plug-in {n:02}"));
                            if n == 0 {
                                st.first = Some(r.rect);
                            }
                            if n + 1 == ROWS {
                                st.last = Some(r.rect);
                            }
                            if r.clicked() {
                                st.clicked = Some(n);
                            }
                        }
                    });
                    st.content = out.content_size.y;
                });
            });
        }
        // The small window from the report and a tall one: the list's end must be reachable at
        // both, with the wheel and with a click on the last row.
        for (w, height) in [(1024.0, 700.0), (1920.0, 1080.0)] {
            let mut h = Harness::new(w, height);
            let mut st = State {
                open: true,
                first: None,
                last: None,
                content: 0.0,
                clicked: None,
            };
            // Open the popup and let its sizing pass finish.
            for _ in 0..4 {
                frame(&mut h, vec![], &mut st);
            }
            let max = list_max_height(&h.ctx);
            assert!(
                st.content > max,
                "the test list ({}) is longer than the menu ({max}) at {w}x{height}",
                st.content
            );
            let last = st.last.expect("the last row was laid out");
            assert!(
                last.bottom() > h.size.y,
                "before scrolling, the last row is off the bottom of the window (as in the bug)"
            );
            // Wheel down over the top of the list (which stays inside the viewport); the
            // viewport must reach the last row.
            let over = st.first.expect("the first row was laid out").center();
            frame(&mut h, vec![Event::PointerMoved(over)], &mut st);
            let mut before = f32::INFINITY;
            for _ in 0..40 {
                frame(
                    &mut h,
                    vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -120.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: Modifiers::NONE,
                    }],
                    &mut st,
                );
                let top = st.last.expect("last row").top();
                if (top - before).abs() < 0.5 {
                    break;
                }
                before = top;
            }
            let last = st.last.expect("the last row was laid out");
            assert!(
                last.bottom() <= h.size.y + 1.0 && last.top() >= 0.0,
                "the wheel reached the list's end at {w}x{height}: the last row is at {last:?}"
            );
            // Not just painted there: the row at the end of the list takes a click.
            frame(&mut h, vec![Event::PointerMoved(last.center())], &mut st);
            frame(
                &mut h,
                vec![Event::PointerButton {
                    pos: last.center(),
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                }],
                &mut st,
            );
            frame(
                &mut h,
                vec![Event::PointerButton {
                    pos: last.center(),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
                &mut st,
            );
            assert_eq!(
                st.clicked,
                Some(ROWS - 1),
                "the last row was clicked at {w}x{height}"
            );
        }
    }

    /// Issue #163's two list symptoms, through the real lists: the format submenu's manufacturer
    /// list and a manufacturer's plug-in list both scroll, so the last plug-in is reachable and
    /// can be clicked instead of running off the bottom of the screen.
    #[test]
    fn the_format_and_manufacturer_lists_scroll_to_the_last_plugin() {
        use crate::hosted_plugins::{Format, PluginInfo};
        use std::path::PathBuf;

        let mut catalog: Vec<PluginInfo> = (0..60)
            .map(|n| PluginInfo {
                format: Format::AudioUnit,
                id: format!("au-{n}"),
                name: format!("Vendor {n:02} Plug-in"),
                vendor: format!("Vendor {n:02}"),
                path: PathBuf::new(),
                instrument: false,
            })
            .collect();
        // The last manufacturer has a forty-plug-in bundle: the manufacturer list symptom.
        for k in 0..40 {
            catalog.push(PluginInfo {
                format: Format::AudioUnit,
                id: format!("bundle-{k}"),
                name: format!("Bundle Plug-in {k:02}"),
                vendor: "Vendor 59".into(),
                path: PathBuf::new(),
                instrument: false,
            });
        }
        catalog.sort_by_key(|i| (i.vendor.to_lowercase(), i.name.to_lowercase()));
        let of_format: Vec<&PluginInfo> = catalog.iter().collect();

        fn draw(
            ui: &mut Ui,
            open: &mut bool,
            of_format: &[&PluginInfo],
            picked: &mut Option<Pick>,
        ) {
            let resp = ui.interact(
                slot(),
                ui.make_persistent_id("hosted-lists-slot"),
                egui::Sense::click(),
            );
            if *open {
                *open = false;
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
            }
            search_menu(&resp).show(|ui| vendor_list(ui, of_format, picked));
        }
        fn wheel(dy: f32) -> Event {
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }
        }

        let mut h = Harness::new(1000.0, 700.0);
        h.record_widgets();
        let mut open = true;
        let mut picked: Option<Pick> = None;
        for _ in 0..4 {
            h.frame(vec![], |ui| draw(ui, &mut open, &of_format, &mut picked));
        }
        // The format submenu's manufacturer list: its last maker is off the bottom before the
        // wheel, and on screen after it (that is the bug #163 fixed).
        let last = h
            .find_label_rect("Vendor 59")
            .expect("the manufacturer list is drawn");
        assert!(
            last.1.top() > h.size.y,
            "before scrolling, the last maker runs off the screen: {:?}",
            last.1
        );
        let first = h
            .find_label_rect("Vendor 00")
            .expect("the first maker is drawn");
        h.frame(vec![Event::PointerMoved(first.1.center())], |ui| {
            draw(ui, &mut open, &of_format, &mut picked)
        });
        for _ in 0..40 {
            h.frame(vec![wheel(-120.0)], |ui| {
                draw(ui, &mut open, &of_format, &mut picked)
            });
        }
        let last = h
            .find_label_rect("Vendor 59")
            .expect("the manufacturer list is drawn");
        assert!(
            last.1.bottom() <= h.size.y + 1.0,
            "the manufacturer list scrolled to its end: {:?}",
            last.1
        );
        // Open that maker: its forty-plug-in list is the manufacturer list symptom.
        h.click(last.1.center(), |ui| {
            draw(ui, &mut open, &of_format, &mut picked)
        });
        for _ in 0..3 {
            h.frame(vec![], |ui| draw(ui, &mut open, &of_format, &mut picked));
        }
        let last_plugin = h
            .find_label_rect("Bundle Plug-in 39")
            .expect("the manufacturer's plug-in list is drawn");
        assert!(
            last_plugin.1.top() > h.size.y,
            "before scrolling, the bundle's last plug-in runs off the screen: {:?}",
            last_plugin.1
        );
        let first_plugin = h
            .find_label_rect("Bundle Plug-in 00")
            .expect("the first plug-in is drawn");
        h.frame(
            vec![Event::PointerMoved(first_plugin.1.center())],
            |ui| draw(ui, &mut open, &of_format, &mut picked),
        );
        for _ in 0..40 {
            h.frame(vec![wheel(-120.0)], |ui| {
                draw(ui, &mut open, &of_format, &mut picked)
            });
        }
        let last_plugin = h
            .find_label_rect("Bundle Plug-in 39")
            .expect("the manufacturer's plug-in list is drawn");
        assert!(
            last_plugin.1.bottom() <= h.size.y + 1.0,
            "the plug-in list scrolled to its end: {:?}",
            last_plugin.1
        );
        // It is not just painted there: the last plug-in can be chosen.
        h.click(last_plugin.1.center(), |ui| {
            draw(ui, &mut open, &of_format, &mut picked)
        });
        assert_eq!(
            picked.as_ref().map(|p| match p {
                Pick::Hosted(info) => info.name.clone(),
                _ => String::new(),
            }),
            Some("Bundle Plug-in 39".to_string()),
            "the last plug-in of a long manufacturer list was chosen"
        );
    }

    /// The arrow keys walk the list to its last row, with no wheel at all: egui's menu moves the
    /// keyboard's focus down the focusable rows and each row scrolls its list to itself, so the
    /// end of a long menu is reachable from the keyboard too.
    #[test]
    fn the_arrow_keys_walk_the_list_to_its_last_row() {
        const ROWS: usize = 40;
        struct State {
            open: bool,
            last: Option<(egui::Id, Rect)>,
            focused: Option<egui::Id>,
        }
        fn frame(h: &mut Harness, events: Vec<Event>, st: &mut State) {
            h.frame(events, |ui| {
                let resp = ui.interact(
                    slot(),
                    ui.make_persistent_id("keyboard-scroll-slot"),
                    egui::Sense::click(),
                );
                if st.open {
                    st.open = false;
                    egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
                }
                search_menu(&resp).show(|ui| {
                    scrollable_list(ui, "keyboard-scroll", |ui| {
                        for n in 0..ROWS {
                            let r = row(ui, format!("Plug-in {n:02}"));
                            if n + 1 == ROWS {
                                st.last = Some((r.id, r.rect));
                            }
                        }
                    });
                });
                st.focused = ui.memory(|m| m.focused());
            });
        }
        let down = || Event::Key {
            key: egui::Key::ArrowDown,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut h = Harness::new(1024.0, 700.0);
        let mut st = State {
            open: true,
            last: None,
            focused: None,
        };
        for _ in 0..4 {
            frame(&mut h, vec![], &mut st);
        }
        let (last_id, last) = st.last.expect("the last row was laid out");
        assert!(
            last.bottom() > h.size.y,
            "the last row starts below the window"
        );
        // One ArrowDown puts the focus on the first entry (the search field), one more per row:
        // the last row is the (ROWS + 1)-th entry.
        for _ in 0..=ROWS {
            frame(&mut h, vec![down()], &mut st);
        }
        assert_eq!(
            st.focused,
            Some(last_id),
            "the arrow keys reach the last row: the list has {ROWS} rows after the field"
        );
        let (_, last) = st.last.expect("the last row was laid out");
        assert!(
            last.bottom() <= h.size.y + 1.0 && last.top() >= 0.0,
            "the list followed the keyboard to its last row at {last:?} in a {} high window",
            h.size.y
        );
    }

    /// The keyboard's focus moves down the list; the list must scroll to keep the focused row in
    /// view, or the arrow keys would walk onto rows that cannot be seen or activated.
    #[test]
    fn the_list_scrolls_to_the_row_the_keyboard_focus_is_on() {
        const ROWS: usize = 40;
        struct State {
            open: bool,
            last: Option<Rect>,
            last_id: Option<egui::Id>,
        }
        fn frame(h: &mut Harness, st: &mut State) {
            h.frame(vec![], |ui| {
                let resp = ui.interact(
                    slot(),
                    ui.make_persistent_id("focus-scroll-slot"),
                    egui::Sense::click(),
                );
                if st.open {
                    st.open = false;
                    egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
                }
                search_menu(&resp).show(|ui| {
                    scrollable_list(ui, "focus-scroll", |ui| {
                        for n in 0..ROWS {
                            let r = row(ui, format!("Plug-in {n:02}"));
                            if n + 1 == ROWS {
                                st.last = Some(r.rect);
                                st.last_id = Some(r.id);
                            }
                        }
                    });
                });
            });
        }
        let mut h = Harness::new(1024.0, 700.0);
        let mut st = State {
            open: true,
            last: None,
            last_id: None,
        };
        for _ in 0..4 {
            frame(&mut h, &mut st);
        }
        let last = st.last.expect("the last row was laid out");
        assert!(
            last.bottom() > h.size.y,
            "the last row starts below the window"
        );
        // Put the keyboard's focus there, as the arrow keys do (egui's menu moves the focus;
        // the list has to follow it).
        h.ctx
            .memory_mut(|m| m.request_focus(st.last_id.expect("row id")));
        for _ in 0..40 {
            frame(&mut h, &mut st);
            if st.last.expect("last row").bottom() <= h.size.y + 1.0 {
                break;
            }
        }
        let last = st.last.expect("the last row was laid out");
        assert!(
            last.bottom() <= h.size.y + 1.0 && last.top() >= 0.0,
            "the list followed the focus to its last row at {last:?} in a {} high window",
            h.size.y
        );
    }

    /// The real picker against a big third-party catalog: the search narrows the menu and keeps
    /// it open, the long result list rolls to its last entry, and that entry is clickable.
    #[test]
    fn a_long_third_party_catalog_reaches_its_last_result_through_the_search() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        let effects: Vec<PluginInfo> = (1..=60)
            .map(|n| PluginInfo {
                format: Format::Clap,
                id: format!("org.test.zeta{n}"),
                name: format!("Zeta {n:02}"),
                vendor: "Zeta Audio".to_string(),
                path: "/plug-ins/zeta.clap".into(),
                instrument: false,
            })
            .collect();
        let _guard = install_catalog_for_menu_tests(effects);

        let mut h = Harness::new(1024.0, 700.0);
        h.record_widgets();
        let (mut search, mut picked, mut open) = (String::new(), None, true);
        for _ in 0..4 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        let field = h
            .find_hint_rect("Search")
            .expect("the search field is on screen");
        picker_click(
            &mut h,
            field.1.center(),
            &mut open,
            &mut search,
            &mut picked,
        );
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(field.0));
        // The search narrows the catalog to its own plug-ins.
        for c in ["z", "e", "t", "a"] {
            picker_frame(
                &mut h,
                vec![Event::Text(c.to_string())],
                &mut open,
                &mut search,
                &mut picked,
            );
        }
        assert_eq!(search, "zeta");
        assert!(
            egui::Popup::is_any_open(&h.ctx),
            "the menu held the search field while the catalog narrowed"
        );
        let first = h
            .find_label_rect("Zeta 01 (CLAP)")
            .expect("the results start at the first Zeta plug-in");
        let last = h
            .find_label_rect("Zeta 60 (CLAP)")
            .expect("the last Zeta plug-in is laid out, below the fold");
        assert!(
            last.1.bottom() > h.size.y,
            "60 results are longer than the menu, so the last one starts below the window"
        );
        // Wheel down over the results; the tail must come into view.
        let over = Pos2::new(
            first.1.center().x,
            (first.1.center().y + 40.0).min(h.size.y - 30.0),
        );
        picker_frame(
            &mut h,
            vec![Event::PointerMoved(over)],
            &mut open,
            &mut search,
            &mut picked,
        );
        let mut before = f32::INFINITY;
        for _ in 0..40 {
            picker_frame(
                &mut h,
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                }],
                &mut open,
                &mut search,
                &mut picked,
            );
            let last = h
                .find_label_rect("Zeta 60 (CLAP)")
                .expect("the last result stays laid out");
            if (last.1.top() - before).abs() < 0.5 {
                break;
            }
            before = last.1.top();
        }
        let last = h
            .find_label_rect("Zeta 60 (CLAP)")
            .expect("the last result stays laid out");
        assert!(
            last.1.bottom() <= h.size.y + 1.0 && last.1.top() >= 0.0,
            "the wheel reached the last result, which is now at {:?}",
            last.1
        );
        picker_click(&mut h, last.1.center(), &mut open, &mut search, &mut picked);
        assert!(
            matches!(&picked, Some(Pick::Hosted(info)) if info.name == "Zeta 60"),
            "the last result of the long list was clickable, got {picked:?}"
        );
    }

    #[test]
    fn typing_a_search_lists_the_matching_effects() {
        let mut h = Harness::new(400.0, 600.0);
        let mut search = String::new();
        let mut picked = None;
        let keep = |ui: &mut Ui, search: &mut String, picked: &mut Option<Pick>| {
            if let Some(found) = show(ui, search) {
                *picked = Some(found);
            }
        };
        h.frame(vec![], |ui| keep(ui, &mut search, &mut picked));
        // The search field is the first widget, at the top left.
        h.click(egui::pos2(80.0, 12.0), |ui| {
            keep(ui, &mut search, &mut picked)
        });
        h.frame(vec![egui::Event::Text("channel".to_string())], |ui| {
            keep(ui, &mut search, &mut picked)
        });
        assert_eq!(search, "channel", "the field keeps what was typed");
        assert_eq!(picked, None, "nothing is chosen yet");
        // The one result is the first row below the field; its exact band depends on the
        // text style, so try the few rows it can occupy.
        for y in [26.0, 30.0, 34.0, 38.0, 42.0, 46.0] {
            h.click(egui::pos2(80.0, y), |ui| keep(ui, &mut search, &mut picked));
            if picked.is_some() {
                break;
            }
        }
        assert_eq!(picked, Some(Pick::Effect(FxKind::ChannelEq)));
    }

    /// Q10: a product installed as both an Audio Unit and a VST3 is **one** entry in the Audio
    /// FX menu, tagged with the format it will load, and the switch at the foot of the menu
    /// lists every format when it is turned off. The row loads the format its tag names, so a
    /// merged list never becomes anonymous.
    #[test]
    fn a_product_installed_twice_is_listed_once_with_the_format_it_loads() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        use crate::plugin_products::{hide_duplicates, prefs_for_tests, set_hide_duplicates, Prefs};
        let _prefs = prefs_for_tests(Prefs::default());
        let installed = |format: Format, id: &str| PluginInfo {
            format,
            id: id.to_string(),
            name: "Pro-Test".to_string(),
            vendor: "Test Audio".to_string(),
            path: std::path::PathBuf::from("/plug-ins/test"),
            instrument: false,
        };
        let _guard = install_catalog_for_menu_tests(vec![
            installed(Format::AudioUnit, "au-pro-test"),
            installed(Format::Vst3, "vst-pro-test"),
        ]);
        // The format the menus load: the Audio Unit on macOS, the VST3 elsewhere.
        let expected = if cfg!(target_os = "macos") {
            Format::AudioUnit
        } else {
            Format::Vst3
        };
        let other = if expected == Format::AudioUnit {
            Format::Vst3
        } else {
            Format::AudioUnit
        };
        let label = |format: Format| {
            format!(
                "Pro-Test ({})",
                crate::plugin_products::tag(format)
            )
        };

        let mut h = Harness::new(1024.0, 700.0);
        h.record_widgets();
        let (mut search, mut picked, mut open) = (String::new(), None, true);
        for _ in 0..4 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        // The keyboard goes into the search field first, as it does for a person.
        let field = h
            .find_hint_rect("Search")
            .expect("the search field is on screen");
        picker_click(
            &mut h,
            field.1.center(),
            &mut open,
            &mut search,
            &mut picked,
        );
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(field.0));
        // The flat result list tags each row with the format it will load.
        for c in ["p", "r", "o", "-", "t", "e", "s", "t"] {
            picker_frame(
                &mut h,
                vec![Event::Text(c.to_string())],
                &mut open,
                &mut search,
                &mut picked,
            );
        }
        assert_eq!(search, "pro-test", "the search reached the field");
        assert!(
            h.find_label_rect(&label(expected)).is_some(),
            "the product is listed once, tagged with the format it loads"
        );
        assert!(
            h.find_label_rect(&label(other)).is_none(),
            "and not again in its other format"
        );

        // The switch at the foot of the menu is where he meets the list; turning it off lists
        // every format.
        let switch = h
            .find_label_rect("Hide duplicate plug-ins")
            .expect("the switch is in the picker menu");
        picker_click(
            &mut h,
            switch.1.center(),
            &mut open,
            &mut search,
            &mut picked,
        );
        assert!(
            !hide_duplicates(),
            "the switch in the menu turned the hiding off"
        );
        for _ in 0..3 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        assert!(
            h.find_label_rect(&label(expected)).is_some(),
            "the format it loads is listed"
        );
        let other_row = h
            .find_label_rect(&label(other))
            .expect("with the switch off the other format is listed too");
        picker_click(
            &mut h,
            other_row.1.center(),
            &mut open,
            &mut search,
            &mut picked,
        );
        assert!(
            matches!(&picked, Some(Pick::Hosted(info)) if info.format == other),
            "the row loads the format its tag names, got {picked:?}"
        );
        set_hide_duplicates(true);
    }

    /// Q15.1, Traven testing 0.4.0: "I feel like I have to immediately scroll too far, maybe
    /// there's too many spaces between those manufacturers." The maker list must fit markedly
    /// more names at the same window height — density, not a smaller menu.
    #[test]
    fn the_manufacturer_list_fits_many_makers_without_scrolling() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        let _prefs = crate::plugin_products::prefs_for_tests(crate::plugin_products::Prefs::default());
        let makers: Vec<PluginInfo> = (0..60)
            .map(|n| PluginInfo {
                format: Format::AudioUnit,
                id: format!("au-maker-{n}"),
                name: format!("Plug-in {n:02}"),
                vendor: format!("Vendor {n:02}"),
                path: std::path::PathBuf::from("/plug-ins/test"),
                instrument: false,
            })
            .collect();
        let _guard = install_catalog_for_menu_tests(makers);
        let mut h = Harness::new(1024.0, 700.0);
        h.record_widgets();
        let (mut search, mut picked, mut open) = (String::new(), None, true);
        for _ in 0..4 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        let visible = (0..60)
            .filter(|n| {
                h.find_label_rect(&format!("Vendor {n:02}"))
                    .is_some_and(|(_, rect)| {
                        rect.top() >= 0.0 && rect.bottom() <= 700.0 && rect.right() <= 1024.0
                    })
            })
            .count();
        // The button default fitted 21 of them at this height (4 points of padding and 4 of
        // gap between rows); the menu's own rows fit at least 27.
        let pitch = h
            .find_label_rect("Vendor 10")
            .zip(h.find_label_rect("Vendor 00"))
            .map(|(ten, zero)| (ten.1.top() - zero.1.top()) / 10.0)
            .expect("two maker rows are laid out");
        // Measured on the same test with the button's default padding and gaps: 11 makers
        // before scrolling and a 23.00-point row pitch. The ticket's complaint is that; 16 and
        // 18.5 leave room for a different window size without letting the rows grow back.
        assert!(
            visible >= 16,
            "only {visible} of the 60 makers fit the menu without scrolling (pitch {pitch:.2}); \
             the old rows fitted 11"
        );
        assert!(
            pitch <= 18.5,
            "a maker row is {pitch:.2} points tall; it was 23.00 before Q15"
        );
    }

    /// Q15.2 and Q15.3, same report: "that plugin menu just needs to stay off to the right …
    /// you go to a manufacturer and then inside the manufacturer's folder should be all the
    /// plugs, that needs to hang to the right and not get in the way … it's able to move
    /// around." Two levels only (maker, then its plug-ins), the second menu hanging to the
    /// right of the first and staying there while the pointer travels into it.
    #[test]
    fn the_makers_plug_ins_hang_to_the_right_of_the_maker_list_and_stay_there() {
        use crate::hosted_plugins::{install_catalog_for_menu_tests, Format, PluginInfo};
        let _prefs = crate::plugin_products::prefs_for_tests(crate::plugin_products::Prefs::default());
        let catalog: Vec<PluginInfo> = (0..6)
            .flat_map(|maker| {
                (0..3).map(move |plug| PluginInfo {
                    format: Format::AudioUnit,
                    id: format!("au-{maker}-{plug}"),
                    name: format!("Plug {maker} {plug}"),
                    vendor: format!("Vendor {maker}"),
                    path: std::path::PathBuf::from("/plug-ins/test"),
                    instrument: false,
                })
            })
            .collect();
        let _guard = install_catalog_for_menu_tests(catalog);
        let mut h = Harness::new(1280.0, 800.0);
        h.record_widgets();
        let (mut search, mut picked, mut open) = (String::new(), None, true);
        for _ in 0..4 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        // The first menu lists the makers themselves: no format level in between any more.
        let maker = h
            .find_label_rect("Vendor 1")
            .expect("the makers are in the first menu");
        assert!(
            h.find_label_rect("Audio Unit").is_none(),
            "a format level between the maker and its plug-ins is gone"
        );
        // Go into the maker's folder: its plug-ins are the second menu.
        for _ in 0..4 {
            picker_frame(
                &mut h,
                vec![Event::PointerMoved(maker.1.center())],
                &mut open,
                &mut search,
                &mut picked,
            );
        }
        let plug = h
            .find_label_rect("Plug 1 0")
            .expect("the maker's folder holds its plug-ins");
        assert!(
            plug.1.left() >= maker.1.right() - 1.0,
            "the plug-ins hang to the right of the maker list, not over it: \
             maker {:?}, plug-ins {:?}",
            maker.1,
            plug.1
        );
        // The pointer travels from the maker row into the submenu, as it does for a person: the
        // second menu must not move, re-anchor or cover the first.
        let mut before = plug.1;
        for step in 1..=8 {
            let t = step as f32 / 8.0;
            let pos = egui::pos2(
                maker.1.center().x + (plug.1.center().x - maker.1.center().x) * t,
                maker.1.center().y + (plug.1.center().y - maker.1.center().y) * t,
            );
            picker_frame(
                &mut h,
                vec![Event::PointerMoved(pos)],
                &mut open,
                &mut search,
                &mut picked,
            );
            let now = h
                .find_label_rect("Plug 1 0")
                .expect("the submenu stays open while the pointer crosses the gap");
            assert!(
                (now.1.left() - before.left()).abs() < 0.5 && (now.1.top() - before.top()).abs() < 0.5,
                "the second menu moved while the pointer travelled into it: {before:?} -> {:?}",
                now.1
            );
            assert!(
                now.1.left() >= maker.1.right() - 1.0,
                "the second menu slid over the first: {now:?}"
            );
            before = now.1;
        }
    }

    /// Q19 / arch: a VST3 or CLAP file that is x86_64 with no arm64 slice cannot load on this
    /// Mac, and its row says so in words that say what it means. His TH5/TH8 are that, and the
    /// first sign used to be a plug-in that silently refused.
    #[test]
    fn an_intel_only_plug_in_says_so_on_its_row() {
        use crate::hosted_plugins::{
            install_catalog_for_menu_tests, mark_intel_only_for_tests, Format, PluginInfo,
        };
        let _prefs =
            crate::plugin_products::prefs_for_tests(crate::plugin_products::Prefs::default());
        let vst3 = |name: &str, id: &str| PluginInfo {
            format: Format::Vst3,
            id: id.to_string(),
            name: name.to_string(),
            vendor: "Test Audio".to_string(),
            path: std::path::PathBuf::from("/plug-ins/test.vst3"),
            instrument: false,
        };
        let intel = vst3("Old Intel", "old-intel");
        let native = vst3("Native One", "native-one");
        let _guard = install_catalog_for_menu_tests(vec![intel.clone(), native.clone()]);
        mark_intel_only_for_tests(&intel);

        let mut h = Harness::new(1024.0, 700.0);
        h.record_widgets();
        let (mut search, mut picked, mut open) = (String::new(), None, true);
        for _ in 0..4 {
            picker_frame(&mut h, vec![], &mut open, &mut search, &mut picked);
        }
        let field = h.find_hint_rect("Search").expect("the search field is on screen");
        picker_click(&mut h, field.1.center(), &mut open, &mut search, &mut picked);
        picker_frame(
            &mut h,
            vec![Event::Text("e".to_string())],
            &mut open,
            &mut search,
            &mut picked,
        );
        let marked = format!(
            "Old Intel (VST3) \u{2014} {}",
            "Intel-only: cannot load on this Mac"
        );
        assert!(
            h.find_label_rect(&marked).is_some(),
            "the Intel-only row says it cannot load here: {marked:?}"
        );
        assert!(
            h.find_label_rect("Native One (VST3)").is_some(),
            "a native plug-in's row is unchanged"
        );
    }
}
