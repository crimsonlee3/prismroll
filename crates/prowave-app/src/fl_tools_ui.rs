//! Our DAW: the FL Studio piano roll tools (FL Tools menu of the Piano Roll): Quantize, Arpeggiate,
//! Chop, Strum, Flip, Claw Machine, LFO, Limit, Randomize, plus Glue and Chop from start. The tools
//! themselves are `prowave-fl-tools` (ported from Lemon Studio / ML Studio, tested against FL).
//! Each opens a small window that previews on the notes while its controls move; Cancel puts the
//! notes back, OK keeps them as one undo step.

use crate::model::Note;
use prowave_fl_tools as fl;

/// Ticks per beat the tools work at (FL patterns are 96; 960 keeps Pro Wave's fine positions).
const PPQ: u32 = 960;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Quantize,
    Arpeggiate,
    Chop,
    Strum,
    Flip,
    Claw,
    Lfo,
    Limit,
    Randomize,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Quantize,
        Tool::Arpeggiate,
        Tool::Chop,
        Tool::Strum,
        Tool::Flip,
        Tool::Claw,
        Tool::Lfo,
        Tool::Limit,
        Tool::Randomize,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Quantize => "Quantize…",
            Tool::Arpeggiate => "Arpeggiate…",
            Tool::Chop => "Chop…",
            Tool::Strum => "Strum…",
            Tool::Flip => "Flip…",
            Tool::Claw => "Claw Machine…",
            Tool::Lfo => "LFO (velocity)…",
            Tool::Limit => "Limit…",
            Tool::Randomize => "Randomize…",
        }
    }
}

/// A one-click edit of the FL Tools menu (no window).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quick {
    Glue,
    ChopFromStart,
}

/// The FL Tools state kept with the Piano Roll: the open window, every tool's settings (kept
/// between uses, like FL), the loaded patterns and the notes as they were when the window opened.
pub struct FlTools {
    open: Option<Tool>,
    base: Vec<Note>,
    base_sel: Vec<usize>,
    targets: Vec<usize>,
    applied: Option<String>,
    quantize: fl::quantize::Settings,
    quantize_tpl: fl::arpeggiate::Pattern,
    arp: fl::arpeggiate::Settings,
    arp_pat: fl::arpeggiate::Pattern,
    chop: fl::chop::Settings,
    chop_pat: fl::arpeggiate::Pattern,
    strum: fl::strum::Settings,
    flip: fl::flip::Settings,
    claw: fl::claw::Settings,
    lfo: fl::lfo::Settings,
    limit: fl::limit::Settings,
    random: fl::randomize::Settings,
    chop_step: u32,
}

impl Default for FlTools {
    fn default() -> Self {
        FlTools {
            open: None,
            base: Vec::new(),
            base_sel: Vec::new(),
            targets: Vec::new(),
            applied: None,
            quantize: Default::default(),
            quantize_tpl: fl::quantize::Template::default().0,
            arp: Default::default(),
            arp_pat: Default::default(),
            chop: Default::default(),
            chop_pat: fl::chop::ChopPattern::default().0,
            strum: Default::default(),
            flip: Default::default(),
            claw: Default::default(),
            lfo: Default::default(),
            limit: Default::default(),
            random: Default::default(),
            chop_step: 24,
        }
    }
}

/// A Pro Wave note as an FL note at [`PPQ`] (FL's other per-note properties at their defaults).
fn to_fl(n: &Note) -> fl::Note {
    fl::Note {
        length: (n.len.max(0.0) * PPQ as f32).round() as u32,
        key: u16::from(n.pitch),
        velocity: n.vel,
        ..fl::Note::step(0, (n.start.max(0.0) * PPQ as f32).round() as u32)
    }
}

/// An FL note back as a Pro Wave note; a step (length 0) becomes a 1/16 note, a muted or slide
/// note is left out (Pro Wave notes have neither yet).
fn from_fl(n: &fl::Note) -> Option<Note> {
    if n.muted() || n.slide() {
        return None;
    }
    let len = if n.length == 0 { PPQ / 4 } else { n.length };
    Some(Note {
        start: n.position as f32 / PPQ as f32,
        len: len as f32 / PPQ as f32,
        pitch: n.key.min(127) as u8,
        vel: n.velocity.clamp(1, 127),
        // The FL tools keep their own mute flag; carry it into ours.
        muted: n.muted(),
    })
}

impl FlTools {
    /// Opens `tool`'s window on `targets` (indices into `notes`; all notes when empty).
    pub fn open(&mut self, tool: Tool, notes: &[Note], selected: &[usize]) {
        self.open = Some(tool);
        self.base = notes.to_vec();
        self.base_sel = selected.to_vec();
        self.targets = if selected.is_empty() {
            (0..notes.len()).collect()
        } else {
            selected.to_vec()
        };
        self.applied = None;
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Runs a one-click edit on the targets; true when the notes changed.
    pub fn quick(&mut self, q: Quick, notes: &mut Vec<Note>, selected: &mut Vec<usize>) -> bool {
        let targets: Vec<usize> = if selected.is_empty() {
            (0..notes.len()).collect()
        } else {
            selected.clone()
        };
        let step = self.chop_step * PPQ / 96;
        let (out, sel) = run_on(notes, &targets, |ns| match q {
            Quick::Glue => fl::edit::glue(ns),
            Quick::ChopFromStart => fl::edit::chop_from_start(ns, step),
        });
        let changed = out != *notes;
        *notes = out;
        *selected = sel;
        changed
    }

    /// Shows the open window, previewing into `notes`; returns true once when OK commits a change
    /// (the caller makes the undo step).
    pub fn window(
        &mut self,
        ctx: &egui::Context,
        notes: &mut Vec<Note>,
        selected: &mut Vec<usize>,
        region_beats: f32,
    ) -> bool {
        let Some(tool) = self.open else { return false };
        let mut keep_open = true;
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new(format!("FL {}", tool.name().trim_end_matches('…')))
            .id(egui::Id::unique("fl_tools_window"))
            .collapsible(false)
            .resizable(false)
            .open(&mut keep_open)
            .show(ctx, |ui| {
                ui.set_min_width(300.0);
                self.controls(ui, tool);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        ok = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    if ui.button("Reset").clicked() {
                        self.reset(tool);
                    }
                });
            });
        if cancel || !keep_open {
            *notes = self.base.clone();
            *selected = self.base_sel.clone();
            self.open = None;
            return false;
        }
        // Preview: apply from the notes as they were, whenever a control changed.
        let key = self.key(tool);
        if self.applied.as_ref() != Some(&key) {
            let (out, sel) = self.apply(tool, region_beats);
            *notes = out;
            *selected = sel;
            self.applied = Some(key);
        }
        if ok {
            self.open = None;
            return *notes != self.base;
        }
        false
    }

    /// A fingerprint of the tool's settings, to preview only when they change.
    fn key(&self, tool: Tool) -> String {
        match tool {
            Tool::Quantize => format!("{:?}{:?}", self.quantize, self.quantize_tpl.path),
            Tool::Arpeggiate => format!("{:?}{:?}", self.arp, self.arp_pat.path),
            Tool::Chop => format!("{:?}{:?}", self.chop, self.chop_pat.path),
            Tool::Strum => format!("{:?}", self.strum),
            Tool::Flip => format!("{:?}", self.flip),
            Tool::Claw => format!("{:?}", self.claw),
            Tool::Lfo => format!("{:?}", self.lfo),
            Tool::Limit => format!("{:?}", self.limit),
            Tool::Randomize => format!("{:?}", self.random),
        }
    }

    fn reset(&mut self, tool: Tool) {
        let d = FlTools::default();
        match tool {
            Tool::Quantize => self.quantize = d.quantize,
            Tool::Arpeggiate => self.arp = d.arp,
            Tool::Chop => self.chop = d.chop,
            Tool::Strum => self.strum = d.strum,
            Tool::Flip => self.flip = d.flip,
            Tool::Claw => self.claw = d.claw,
            Tool::Lfo => self.lfo = d.lfo,
            Tool::Limit => self.limit = d.limit,
            Tool::Randomize => self.random = d.random,
        }
    }

    /// The tool on the targets of the notes as they were when the window opened.
    fn apply(&self, tool: Tool, region_beats: f32) -> (Vec<Note>, Vec<usize>) {
        let end = (region_beats.max(0.25) * PPQ as f32).round() as u32;
        let used: Vec<u16> = Vec::new();
        if tool == Tool::Randomize {
            // Randomize writes a new melody over the region (its targets are replaced).
            let grid = PPQ / 4;
            let made = fl::randomize::randomize(
                self.targets.iter().map(|&i| to_fl(&self.base[i])).collect(),
                &self.random,
                0,
                grid,
                end,
            );
            return replace(&self.base, &self.targets, made);
        }
        run_on(&self.base, &self.targets, |ns| match tool {
            Tool::Quantize => fl::quantize::quantize(ns, &self.quantize_tpl, &self.quantize, PPQ),
            Tool::Arpeggiate => {
                fl::arpeggiate::arpeggiate(ns, &self.arp_pat, &self.arp, PPQ, &used)
            }
            Tool::Chop => fl::chop::chop(ns, &self.chop_pat, &self.chop, PPQ, &used),
            Tool::Strum => fl::strum::strum(ns, &self.strum, PPQ),
            Tool::Flip => fl::flip::flip(ns, &self.flip),
            Tool::Claw => fl::claw::claw(ns, &self.claw, PPQ),
            Tool::Lfo => fl::lfo::lfo(ns, fl::Lane::Velocity, &self.lfo, PPQ, 0, end),
            Tool::Limit => {
                let range = self
                    .limit
                    .range
                    .or_else(|| fl::limit::span(&ns))
                    .unwrap_or((0, 127));
                fl::limit::limit(ns, &self.limit, range)
            }
            Tool::Randomize => ns,
        })
    }

    fn controls(&mut self, ui: &mut egui::Ui, tool: Tool) {
        let pct = |ui: &mut egui::Ui, v: &mut f32, lo: f32, hi: f32, label: &str| {
            ui.add(egui::Slider::new(v, lo..=hi).text(label));
        };
        match tool {
            Tool::Quantize => {
                pattern_pick(
                    ui,
                    "Template",
                    &mut self.quantize_tpl,
                    "Quantization",
                    || fl::quantize::Template::default().0,
                );
                pct(ui, &mut self.quantize.start, 0.0, 1.0, "Start time");
                pct(ui, &mut self.quantize.dur, 0.0, 1.0, "Duration");
                ui.add(egui::Slider::new(&mut self.quantize.sens, 0..=100).text("Sensitivity"));
                egui::ComboBox::from_label("Mode")
                    .selected_text(format!("{:?}", self.quantize.mode))
                    .show_ui(ui, |ui| {
                        for m in fl::quantize::Mode::ALL {
                            ui.selectable_value(&mut self.quantize.mode, m, format!("{m:?}"));
                        }
                    });
                levels(ui, &mut self.quantize.levels);
            }
            Tool::Arpeggiate => {
                pattern_pick(
                    ui,
                    "Pattern",
                    &mut self.arp_pat,
                    "Arpeggiator",
                    fl::arpeggiate::Pattern::default,
                );
                combo(
                    ui,
                    "Direction",
                    &mut self.arp.order,
                    &fl::arpeggiate::Order::ALL,
                    |o| o.name(),
                );
                time_mul(ui, &mut self.arp.time_mul);
                ui.add(egui::Slider::new(&mut self.arp.range, 0..=8).text("Range (octaves)"));
                combo(
                    ui,
                    "Range direction",
                    &mut self.arp.range_order,
                    &fl::arpeggiate::Order::ALL,
                    |o| o.name(),
                );
                combo(
                    ui,
                    "Sync",
                    &mut self.arp.sync,
                    &fl::arpeggiate::Sync::ALL,
                    |s| s.name(),
                );
                pct(ui, &mut self.arp.gate, 0.0, 1.0, "Gate");
                ui.checkbox(&mut self.arp.group, "Group");
                levels(ui, &mut self.arp.levels);
            }
            Tool::Chop => {
                pattern_pick(ui, "Pattern", &mut self.chop_pat, "Chopping", || {
                    fl::chop::ChopPattern::default().0
                });
                time_mul(ui, &mut self.chop.time_mul);
                ui.checkbox(&mut self.chop.absolute, "Absolute");
                ui.checkbox(&mut self.chop.group, "Group");
                levels(ui, &mut self.chop.levels);
            }
            Tool::Strum => {
                let s = &mut self.strum;
                ui.checkbox(&mut s.start, "Start");
                pct(ui, &mut s.time, -1.0, 1.0, "Time");
                pct(ui, &mut s.time_tension, -1.0, 1.0, "Tension");
                pct(ui, &mut s.vel, -1.0, 1.0, "Velocity");
                pct(ui, &mut s.vel_tension, -1.0, 1.0, "Velocity tension");
                ui.checkbox(&mut s.preserve_end, "Preserve end");
                ui.checkbox(&mut s.ahead, "Ahead");
                ui.checkbox(&mut s.end, "End");
                pct(ui, &mut s.end_time, -1.0, 1.0, "End time");
                pct(ui, &mut s.end_tension, -1.0, 1.0, "End tension");
                ui.checkbox(&mut s.chop, "Chop");
                ui.checkbox(&mut s.alternate, "Alternate");
            }
            Tool::Flip => {
                ui.checkbox(&mut self.flip.horizontal, "Horizontal");
                ui.add_enabled(
                    self.flip.horizontal,
                    egui::Checkbox::new(&mut self.flip.preserve, "Preserve positions"),
                );
                ui.checkbox(&mut self.flip.vertical, "Vertical");
            }
            Tool::Claw => {
                ui.add(egui::Slider::new(&mut self.claw.period, 1..=16).text("Period"));
                ui.add(egui::Slider::new(&mut self.claw.trash, 0..=16).text("Trash"));
                pct(ui, &mut self.claw.time, 0.0, 1.0, "Time");
                ui.checkbox(&mut self.claw.stretch, "Stretch");
                ui.checkbox(&mut self.claw.short, "Short");
            }
            Tool::Lfo => {
                let l = &mut self.lfo;
                ui.label("Start");
                pct(ui, &mut l.start.value, 0.0, 1.0, "Value");
                pct(ui, &mut l.start.range, -1.0, 1.0, "Range");
                pct(ui, &mut l.start.speed, -5.0, 5.0, "Speed");
                ui.checkbox(&mut l.end_on, "End");
                ui.add_enabled_ui(l.end_on, |ui| {
                    pct(ui, &mut l.end.value, 0.0, 1.0, "Value");
                    pct(ui, &mut l.end.range, -1.0, 1.0, "Range");
                    pct(ui, &mut l.end.speed, -5.0, 5.0, "Speed");
                });
                ui.checkbox(&mut l.log, "Logarithmic");
                combo(ui, "Shape", &mut l.shape, &fl::lfo::Shape::ALL, |s| {
                    s.name()
                });
                pct(ui, &mut l.phase, -1.0, 1.0, "Phase");
            }
            Tool::Limit => {
                let s = &mut self.limit;
                key_pick(ui, &mut s.key);
                scale_pick(ui, &mut s.scale);
                combo(ui, "Snap", &mut s.snap, &fl::limit::Snap::ALL, |x| x.name());
                ui.checkbox(&mut s.wrap, "Wrap");
                ui.add(egui::Slider::new(&mut s.transpose, -24..=24).text("Transpose"));
            }
            Tool::Randomize => {
                let s = &mut self.random;
                ui.checkbox(&mut s.pattern, "Generate a pattern");
                ui.add(egui::Slider::new(&mut s.octave, 0..=9).text("Octave"));
                ui.add(egui::Slider::new(&mut s.range, 0..=6).text("Range (octaves)"));
                key_pick(ui, &mut s.key);
                scale_pick(ui, &mut s.scale);
                pct(ui, &mut s.length, 0.0, 1.0, "Length");
                pct(ui, &mut s.variation, 0.0, 1.0, "Variation");
                pct(ui, &mut s.population, 0.0, 1.0, "Population");
                ui.add(egui::Slider::new(&mut s.stack, 1..=8).text("Stack"));
                ui.checkbox(&mut s.glue, "Glue");
                ui.checkbox(&mut s.levels, "Levels");
                ui.horizontal(|ui| {
                    ui.label("Seed");
                    ui.add(egui::DragValue::new(&mut s.pattern_seed));
                    if ui.button("New").clicked() {
                        s.pattern_seed = s
                            .pattern_seed
                            .wrapping_mul(1_103_515_245)
                            .wrapping_add(12_345);
                    }
                });
            }
        }
    }
}

/// Runs `f` on the targets (as FL notes) and puts the result back among the other notes; the new
/// notes are the selection.
fn run_on(
    notes: &[Note],
    targets: &[usize],
    f: impl FnOnce(Vec<fl::Note>) -> Vec<fl::Note>,
) -> (Vec<Note>, Vec<usize>) {
    let made = f(targets
        .iter()
        .filter_map(|&i| notes.get(i))
        .map(to_fl)
        .collect());
    replace(notes, targets, made)
}

fn replace(notes: &[Note], targets: &[usize], made: Vec<fl::Note>) -> (Vec<Note>, Vec<usize>) {
    let mut out: Vec<Note> = notes
        .iter()
        .enumerate()
        .filter(|(i, _)| !targets.contains(i))
        .map(|(_, n)| *n)
        .collect();
    let first = out.len();
    out.extend(made.iter().filter_map(from_fl));
    let sel = (first..out.len()).collect();
    (out, sel)
}

fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut T,
    all: &[T],
    name: impl Fn(T) -> &'static str,
) {
    egui::ComboBox::from_label(label)
        .selected_text(name(*v))
        .show_ui(ui, |ui| {
            for &x in all {
                ui.selectable_value(v, x, name(x));
            }
        });
}

fn time_mul(ui: &mut egui::Ui, v: &mut u8) {
    let names = fl::arpeggiate::TIME_MUL_NAMES;
    egui::ComboBox::from_label("Time")
        .selected_text(names[usize::from((*v).min(6))])
        .show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(v, i as u8, *n);
            }
        });
}

/// The six level knobs of FL's pattern tools (velocity, pan, release, fine pitch, mod X, mod Y).
fn levels(ui: &mut egui::Ui, levels: &mut [f32; 6]) {
    ui.collapsing("Levels", |ui| {
        for (v, name) in
            levels
                .iter_mut()
                .zip(["Velocity", "Pan", "Release", "Fine pitch", "Mod X", "Mod Y"])
        {
            ui.add(egui::Slider::new(v, -1.0..=1.0).text(name));
        }
    });
}

const KEYS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

fn key_pick(ui: &mut egui::Ui, key: &mut u8) {
    egui::ComboBox::from_label("Key")
        .selected_text(KEYS[usize::from(*key % 12)])
        .show_ui(ui, |ui| {
            for (i, k) in KEYS.iter().enumerate() {
                ui.selectable_value(key, i as u8, *k);
            }
        });
}

fn scale_pick(ui: &mut egui::Ui, scale: &mut usize) {
    let shown = if *scale == 0 {
        "(none)"
    } else {
        fl::chords::label(*scale)
    };
    egui::ComboBox::from_label("Scale")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(scale, 0, "(none)");
            for k in fl::chords::FIRST_SCALE..fl::chords::ENTRIES.len() {
                ui.selectable_value(scale, k, fl::chords::label(k));
            }
        });
}

/// The pattern menu: the built-in Default, then FL Studio's own pattern files when FL is installed.
fn pattern_pick(
    ui: &mut egui::Ui,
    label: &str,
    pat: &mut fl::arpeggiate::Pattern,
    folder: &str,
    default: impl Fn() -> fl::arpeggiate::Pattern,
) {
    egui::ComboBox::from_label(label)
        .selected_text(pat.name.clone())
        .show_ui(ui, |ui| {
            if ui.selectable_label(pat.path.is_none(), "Default").clicked() {
                *pat = default();
            }
            let dir = fl::fl_dir()
                .join("Data")
                .join("Patches")
                .join("Scores")
                .join(folder);
            let (files, dirs) = fl::arpeggiate::listing(&dir);
            for d in dirs.iter().chain(std::iter::once(&dir)) {
                let list = if d == &dir {
                    files.clone()
                } else {
                    fl::arpeggiate::listing(d).0
                };
                for f in list {
                    let name = f
                        .file_stem()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    if ui
                        .selectable_label(pat.path.as_ref() == Some(&f), name)
                        .clicked()
                    {
                        if let Ok(p) = fl::arpeggiate::load(&f) {
                            *pat = p;
                        }
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(start: f32, len: f32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            vel: 100,
            muted: false,
        }
    }

    #[test]
    fn notes_round_trip_through_fl() {
        let a = n(1.25, 0.5, 64);
        assert_eq!(from_fl(&to_fl(&a)), Some(a));
    }

    #[test]
    fn flip_previews_and_cancel_restores() {
        let mut tools = FlTools::default();
        let notes = vec![n(0.0, 1.0, 60), n(1.0, 0.5, 64), n(3.0, 1.0, 67)];
        tools.open(Tool::Flip, &notes, &[]);
        let (out, sel) = tools.apply(Tool::Flip, 4.0);
        assert_eq!(out.len(), 3);
        assert_eq!(sel, vec![0, 1, 2]);
        let mut starts: Vec<f32> = out.iter().map(|n| n.start).collect();
        starts.sort_by(f32::total_cmp);
        assert_eq!(starts, vec![0.0, 2.0, 3.0]);
        assert_eq!(tools.base, notes, "the notes as they were stay for Cancel");
    }

    #[test]
    fn only_the_selection_is_edited() {
        let mut tools = FlTools::default();
        let notes = vec![
            n(0.0, 1.0, 60),
            n(0.0, 1.0, 64),
            n(0.0, 1.0, 67),
            n(8.0, 1.0, 40),
        ];
        tools.open(Tool::Strum, &notes, &[0, 1, 2]);
        tools.strum.time = 0.5;
        let (out, sel) = tools.apply(Tool::Strum, 16.0);
        assert!(out.contains(&notes[3]), "an unselected note is untouched");
        assert_eq!(sel.len(), 3);
        let starts: Vec<f32> = sel.iter().map(|&i| out[i].start).collect();
        assert!(
            starts.iter().any(|&s| s > 0.0),
            "the chord is strummed: {starts:?}"
        );
    }
}
