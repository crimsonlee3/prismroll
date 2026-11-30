//! Window > Plug-in Status: every plug-in in the rack, what the host made of it, and whether it
//! accepted the state the project saved.
//!
//! A hosted plug-in that fails, or that loads but refuses its settings, passes the sound
//! through; that is invisible in the mixer unless the slot is hovered. This window is the
//! one place that says it for every plug-in at once, which is what a project whose inserts
//! "do nothing" needs.

use crate::hosted_plugins;
use crate::i18n::{tr, trf};

pub fn show(ctx: &egui::Context, s: &mut crate::UiState) {
    if !s.show_plugin_status {
        return;
    }
    let rows = hosted_plugins::status();
    let mut open = true;
    egui::Window::new(tr("Plug-in Status"))
        .id(egui::Id::unique("plugin_status"))
        .default_width(620.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(trf("{} in the rack", &[&rows.len()]));
                // A start that timed out is not retried on its own; this gives every refused
                // plug-in another chance without reopening the project.
                if ui.button(tr("Retry")).clicked() {
                    hosted_plugins::retry_refused();
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for row in &rows {
                    let state = match row.state_applied {
                        Some(true) => tr("state ok"),
                        Some(false) => tr("state refused"),
                        None => tr("no state"),
                    };
                    let loaded = if row.loaded {
                        tr("loaded")
                    } else if row.loading {
                        tr("loading")
                    } else {
                        tr("not loaded")
                    };
                    let place = if row.in_process {
                        tr("in-process")
                    } else {
                        tr("sandboxed")
                    };
                    let kind = if row.instrument {
                        tr("instrument")
                    } else {
                        tr("effect")
                    };
                    ui.label(format!(
                        "{}: {} ({}, {}) — {} — {} — {}",
                        row.plugin,
                        row.name,
                        row.vendor,
                        kind,
                        loaded,
                        state,
                        place
                    ));
                    if row.disabled {
                        ui.label(format!("    {}", tr("disabled")));
                    }
                    if row.attempts > 1 {
                        ui.label(format!("    {}", trf("{} attempts", &[&row.attempts])));
                    }
                    if let Some(error) = &row.error {
                        ui.label(format!("    {error}"));
                    }
                }
            });
        });
    s.show_plugin_status = open;
}
