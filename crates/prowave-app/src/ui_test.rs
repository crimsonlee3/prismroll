//! A way to try the editors without a window: egui is fed pointer events frame by frame, as
//! it would get them from the operating system, and the editors run in it. Nothing outside the
//! process is touched.
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, Vec2};

pub struct Harness {
    pub ctx: Context,
    time: f64,
    pub size: Vec2,
}

impl Harness {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            ctx: Context::default(),
            time: 0.0,
            size: Vec2::new(width, height),
        }
    }

    /// Runs one frame with `events`.
    pub fn frame(&mut self, events: Vec<Event>, mut ui: impl FnMut(&mut Ui)) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..RawInput::default()
        };
        let mut out = self.ctx.run_ui(input, |u| ui(u));
        // Nothing paints these frames, so the texture changes are not needed.
        out.textures_delta.clear();
    }

    /// Runs one frame and returns the shapes it painted, so a test can check a display's
    /// geometry (where a curve was drawn) without a window.
    pub fn frame_shapes(
        &mut self,
        events: Vec<Event>,
        mut ui: impl FnMut(&mut Ui),
    ) -> Vec<egui::Shape> {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..RawInput::default()
        };
        let mut out = self.ctx.run_ui(input, |u| ui(u));
        // The texture changes are not needed for a test that only reads shapes, and an
        // unapplied delta must not be dropped (epaint asserts on it).
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .map(|clipped| clipped.shape)
            .collect()
    }

    /// A frame without input (widgets register where they are).
    pub fn settle(&mut self, mut ui: impl FnMut(&mut Ui)) {
        for _ in 0..2 {
            self.frame(vec![], &mut ui);
        }
    }

    fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    pub fn move_to(&mut self, pos: Pos2, ui: impl FnMut(&mut Ui)) {
        self.frame(vec![Event::PointerMoved(pos)], ui);
    }

    /// Presses `button` at `pos` (after moving there), without letting go.
    pub fn press(&mut self, pos: Pos2, button: PointerButton, mut ui: impl FnMut(&mut Ui)) {
        self.move_to(pos, &mut ui);
        self.frame(vec![Self::button(pos, button, true)], &mut ui);
    }

    pub fn release(&mut self, pos: Pos2, button: PointerButton, ui: impl FnMut(&mut Ui)) {
        self.frame(vec![Self::button(pos, button, false)], ui);
    }

    /// A left click.
    pub fn click(&mut self, pos: Pos2, mut ui: impl FnMut(&mut Ui)) {
        self.press(pos, PointerButton::Primary, &mut ui);
        self.release(pos, PointerButton::Primary, &mut ui);
        self.frame(vec![], &mut ui);
    }

    /// A left click with `modifiers` held down (an Option-click or a Shift-click). egui learns
    /// the modifiers from [`Event::ModifiersChanged`], so they are set for the click's frames
    /// and released after it.
    pub fn click_with(&mut self, pos: Pos2, modifiers: Modifiers, mut ui: impl FnMut(&mut Ui)) {
        self.frame(vec![Event::ModifiersChanged(modifiers)], &mut ui);
        self.click(pos, &mut ui);
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)], &mut ui);
    }

    pub fn right_click(&mut self, pos: Pos2, mut ui: impl FnMut(&mut Ui)) {
        self.press(pos, PointerButton::Secondary, &mut ui);
        self.release(pos, PointerButton::Secondary, &mut ui);
        self.frame(vec![], &mut ui);
    }

    /// Presses at `path[0]`, moves through the rest in steps, and lets go at the end.
    pub fn drag(&mut self, path: &[Pos2], button: PointerButton, mut ui: impl FnMut(&mut Ui)) {
        let (first, last) = (path[0], path[path.len() - 1]);
        self.press(first, button, &mut ui);
        for pt in &path[1..] {
            self.frame(vec![Event::PointerMoved(*pt)], &mut ui);
        }
        self.release(last, button, &mut ui);
        self.frame(vec![], &mut ui);
    }

    /// One frame in which the system drops `path` on the window (the pointer stays where the
    /// last frame left it, so a drop is "over" whatever is under it).
    pub fn drop_file(&mut self, path: std::path::PathBuf, mut ui: impl FnMut(&mut Ui)) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            dropped_files: vec![std::sync::Arc::new(DroppedAt(path))],
            ..RawInput::default()
        };
        let mut out = self.ctx.run_ui(input, |u| ui(u));
        out.textures_delta.clear();
    }

    /// Records each widget's description (`WidgetInfo`) from now on, so a test can find a
    /// button by its label or a text field by its hint with [`Self::find_label_rect`] and
    /// [`Self::find_hint_rect`]. egui keeps that only in debug builds, and only with this debug
    /// switch on; tests are debug builds, and they draw nothing that the switch changes.
    pub fn record_widgets(&mut self) {
        self.ctx
            .all_styles_mut(|style| style.debug.show_interactive_widgets = true);
    }

    /// The widget whose hint text is `hint` (a [`egui::TextEdit`]'s placeholder) in the last
    /// frame drawn, with its rect. Lets a test click the search field the user clicks instead of
    /// guessing where the menu put it.
    pub fn find_hint_rect(&self, hint: &str) -> Option<(egui::Id, Rect)> {
        self.find_widget(|info| info.hint_text.as_deref() == Some(hint))
    }

    /// The widget whose label is exactly `label` in the last frame drawn, with its rect.
    pub fn find_label_rect(&self, label: &str) -> Option<(egui::Id, Rect)> {
        self.find_widget(|info| info.label.as_deref() == Some(label))
    }

    fn find_widget(
        &self,
        mut matches: impl FnMut(&egui::WidgetInfo) -> bool,
    ) -> Option<(egui::Id, Rect)> {
        self.ctx.viewport(|viewport| {
            let widgets = &viewport.prev_pass.widgets;
            widgets.layers().find_map(|(_, rects)| {
                rects.iter().find_map(|widget| {
                    let info = widgets.info(widget.id)?;
                    matches(info).then_some((widget.id, widget.rect))
                })
            })
        })
    }
}

/// A file dropped by the operating system: egui only needs its path from a test.
#[derive(Debug)]
struct DroppedAt(std::path::PathBuf);

impl egui::DroppedFile for DroppedAt {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}
