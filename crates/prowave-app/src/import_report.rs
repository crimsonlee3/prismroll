//! The Import Report window: what a Logic project import did, in full.
//!
//! A Logic import finds tracks, regions, plug-in inserts and sample files, and some of them
//! cannot be honoured: a plug-in that is not installed, a plug-in saved under another version,
//! an audio file that has moved, a sample the bundle does not carry, an instrument that fell
//! back to the default synth. The status bar carries the counts only — one line, no lists —
//! because a real project produces more reasons than fit across a window. This window carries
//! the reasons, wrapped and scrollable, grouped so the reader meets trouble first
//! (QC build 45, finding B: the report was a single clipped line).
use crate::i18n::tr;
use crate::logic_project::Imported;
use crate::UiState;

/// The Import Report window, while `UiState::show_import_report` is on.
pub fn show(ctx: &egui::Context, s: &mut UiState) {
    if !s.show_import_report {
        return;
    }
    // The report belongs to the last import; with none there is nothing to show, and the menu
    // entry is greyed out anyway.
    let Some(done) = s.last_import.clone() else {
        s.show_import_report = false;
        return;
    };
    let groups = done.sections();
    let text = report_text(&done);
    let mut open = true;
    let mut close = false;
    // Centred and height-capped: a report longer than the screen scrolls inside the window
    // instead of running off the bottom, and it never opens over the menu bar.
    let screen = ctx.content_rect();
    let size = egui::vec2(760.0, (screen.height() * 0.55).min(520.0));
    // The scroll area takes what the headline and the buttons leave; the window never grows
    // past `size`, so Copy and Done stay on screen however long the report is.
    let body = size.y - 96.0;
    let pos = screen.center() - size * 0.5;
    egui::Window::new(tr("Import Report"))
        .id(egui::Id::unique("import_report_window"))
        .open(&mut open)
        .default_pos(pos)
        .default_size(size)
        .max_height(size.y)
        // The window's width is pinned to the box `pos` was centred for: with a smaller
        // minimum egui shrank it to the content and the centred `default_pos` left it ~35 px
        // left of centre (QC, item 7 note).
        .min_width(size.x)
        .show(ctx, |ui| {
            // egui 0.37 floats scroll bars and paints a dormant one at zero opacity, so
            // `ScrollBarVisibility::AlwaysVisible` alone put an invisible bar on screen (QC,
            // phase pass 2). A solid bar allocates its strip and is always opaque.
            ui.style_mut().spacing.scroll.floating = false;
            // A solid bar painted in the foreground colour is a white stripe across the
            // window; the widget fill is the quiet grey the rest of the chrome uses.
            ui.style_mut().spacing.scroll.foreground_color = false;
            ui.label(egui::RichText::new(done.headline()).strong());
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(body)
                .auto_shrink([false, false])
                // A report longer than the window must say so: the cut line at the fold alone
                // read as clipped text (QC, item 7 note).
                .scroll_bar_visibility(
                    egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                )
                .show(ui, |ui| {
                    let mut font = egui::TextStyle::Monospace.resolve(ui.style());
                    font.size = 12.0;
                    for (title, lines) in &groups {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(title).strong());
                        for line in lines {
                            // Wrapped, not clipped: a long sample path or plug-in name must
                            // still be readable in full. Coloured by outcome, like the R3
                            // report: green came across, yellow partly, red did not.
                            let (glyph, colour) = match line_level(title, line) {
                                0 => ("✓", egui::Color32::from_rgb(0x5e, 0xe3, 0xa8)),
                                1 => ("!", egui::Color32::from_rgb(0xff, 0xc1, 0x5e)),
                                _ => ("✕", egui::Color32::from_rgb(0xff, 0x5c, 0x6c)),
                            };
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("{glyph}  {line}"))
                                        .font(font.clone())
                                        .color(colour),
                                )
                                .wrap(),
                            );
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tr("Copy")).clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                if ui.button(tr("Done")).clicked() {
                    close = true;
                }
            });
        });
    if !open || close {
        s.show_import_report = false;
    }

}

/// The report as plain text: the status bar's headline, then every group and line. The Copy
/// button hands this over, and the test reads it, so the window and the clipboard cannot drift.
pub fn report_text(done: &Imported) -> String {
    let mut out = done.headline();
    for (title, lines) in done.sections() {
        out.push_str("\n\n");
        out.push_str(&title);
        for line in lines {
            out.push_str("\n  ");
            out.push_str(&line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_real_import() -> Imported {
        Imported {
            tracks: 11,
            regions: 19,
            notes: 138,
            audio_regions: 3,
            audio_loaded: 3,
            plugins_matched: 11,
            plugins_unmatched: vec!["Track \"Bass\", insert 2: Pro-C 2 (UADx)".into()],
            plugins_substituted: vec!["Track \"Vox\": Vocal Rider 2.1 → Vocal Rider 2.2".into()],
            intel_only: vec![
                "Track \"Vox\": Pro-Q 4 (Audio Unit) is Intel-only, so it runs under Rosetta".into(),
            ],
            instruments: vec!["Track \"Keys\": ES2 → default synth".into()],
            stock_settings: vec!["Track \"Pad\": ChromaVerb → Colour Verb: decay 2.500 s".into()],
            samples_missing: vec!["Track \"Vox\": vox take 01.wav".into()],
            missing: vec!["kick 2.wav: No such file or directory".into()],
            region_colours: Vec::new(),
            routing_notes: vec![
                "Aux \"Reverb\": send to Bus 7, which no Aux listens for — a plug-in side-chain feed; Pro Wave has no side-chain input, so nothing hears it".into(),
            ],
            automation_lanes: 2,
            automation_points: 5,
            muted: Vec::new(),
            regions_muted: 0,
            hidden: Vec::new(),
            automation_unplaced: vec![
                "Track \"Pad\": insert 1 \"Channel EQ\" parameter 32 (2 points) not imported"
                    .into(),
            ],
        }
    }

    /// The status bar must stay one line: no item lists, counts only (QC finding B).
    #[test]
    fn the_headline_is_counts_only() {
        let done = a_real_import();
        let head = done.headline();
        assert!(!head.contains("Pro-C"), "no plug-in names in the status line: {head}");
        assert!(!head.contains("vox take"), "no sample names: {head}");
        assert!(head.len() < 120, "one line fits a window 1024 wide: {head}");
        assert!(head.contains("11 tracks"));
        assert!(head.contains("11 matched, 1 unmatched"));
    }

    /// The window and the Copy button show the reasons the status bar leaves out.
    #[test]
    fn the_report_carries_every_reason() {
        let text = report_text(&a_real_import());
        for want in [
            "Pro-C 2",
            "Vocal Rider 2.2",
            "ES2 → default synth",
            "decay 2.500 s",
            "vox take 01.wav",
            "kick 2.wav",
            "side-chain feed",
        ] {
            assert!(text.contains(want), "{want} missing from:\n{text}");
        }
    }

    /// An import with nothing to report has no groups at all, so the window is just the counts.
    #[test]
    fn a_clean_import_has_nothing_to_report() {
        let done = Imported {
            tracks: 2,
            regions: 2,
            notes: 8,
            ..Default::default()
        };
        assert!(done.sections().is_empty());
        assert_eq!(report_text(&done), done.headline());
    }

    /// Trouble comes before success in the list, so the reader meets it first.
    #[test]
    fn the_groups_read_trouble_first() {
        let titles: Vec<String> = a_real_import()
            .sections()
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        assert_eq!(
            titles,
            vec![
                "Could not be placed",
                "Different version",
                "Intel-only plug-ins",
                "Routing",
                "Instruments",
                "Audio",
                "Samples",
                "Settings carried",
            ]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_window_opens_from_the_menu_and_stays_open() {
        let mut p = crate::model::Project::demo();
        let mut s = UiState::new();
        // No import yet: the menu entry is greyed out.
        assert!(!crate::menus::enabled("Import Report", &p, &s));
        // A stale open flag cannot show an empty window.
        s.show_import_report = true;
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(ui.ctx(), &mut s));
        assert!(!s.show_import_report, "no report, no window");

        // After an import the entry works, and drawing it does not close it.
        s.last_import = Some(a_real_import());
        assert!(crate::menus::enabled("Import Report", &p, &s));
        crate::menus::apply("Import Report", &mut p, &mut s);
        assert!(s.show_import_report);
        h.settle(|ui| show(ui.ctx(), &mut s));
        assert!(s.show_import_report, "drawing it does not close it");
    }
}

/// How a section title reads on its own (used when a line says nothing either way).
pub(crate) fn report_level(text: &str) -> i32 {
    let t = text.to_lowercase();
    if ["could not", "failed", "unmatched", "unplaced", "missing"].iter().any(|k| t.contains(k)) {
        2
    } else if ["different version", "intel-only", "routing"].iter().any(|k| t.contains(k)) {
        1
    } else if t.contains("audio") || t.contains("samples") {
        // The Audio and Samples sections list only what was not found.
        2
    } else {
        0
    }
}

/// One report line's outcome: 0 came across (green), 1 came across in part or as a stand-in
/// (yellow), 2 did not come across (red). The line decides; its section is only the fallback,
/// so an Instruments section shows its loaded samplers in green beside the ones that fell back
/// to the default synth in red.
pub(crate) fn line_level(section: &str, line: &str) -> i32 {
    let t = line.to_lowercase();
    const RED: [&str; 13] = [
        "not installed",
        "kept the default",
        "no sample",
        "not found",
        "not imported",
        "could not",
        "nothing hears",
        "no built-in",
        "not mapped",
        "ignored",
        "failed",
        "did not",
        "missing",
    ];
    const YELLOW: [&str; 12] = [
        "stand-in",
        "different version",
        "approximat",
        "substitut",
        "instead",
        "post-fader",
        "not decoded",
        "rosetta",
        "intel",
        "partly",
        "partial",
        "placed as",
    ];
    if RED.iter().any(|k| t.contains(k)) {
        2
    } else if YELLOW.iter().any(|k| t.contains(k)) {
        1
    } else if t.contains('\u{2192}') || t.contains("carried") || t.contains("bound to") {
        0
    } else {
        report_level(section)
    }
}

