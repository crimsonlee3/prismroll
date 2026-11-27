//! The Loop Browser and the All Files browser (the two buttons at the right of the control bar):
//! a folder list; double-click a file to add it to the project.
//!
//! The Loop Browser shows the audio files of a folder of your choice, which it remembers. For
//! Apple Loops (`.caf`) it also reads the tags (tempo, key, category) on a background thread,
//! shows them under the file name and lets the search find them. It does not yet stretch a
//! loop to the project's tempo and key.
use crate::apple_loops::{self, LoopTags};
use crate::i18n::{tr, trf};
use egui::{pos2, vec2, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// Width of the pane.
pub const WIDTH: f32 = 280.0;

/// The narrowest the pane can be dragged, and the room the Tracks area keeps beside it.
pub const MIN_WIDTH: f32 = crate::view_prefs::MIN_BROWSER_WIDTH;
pub const TRACKS_MIN: f32 = 360.0;

/// The width the pane takes in `room` points of space beside the other panels: clamped to the
/// pane's own limits and to leave the Tracks area [`TRACKS_MIN`]. On a window too narrow for
/// both, the pane keeps its minimum rather than vanishing.
pub fn fitted_width(width: f32, room: f32) -> f32 {
    width.clamp(MIN_WIDTH, (room - TRACKS_MIN).max(MIN_WIDTH))
}

/// The divider's width at the pane's left edge: the drag handle (Q13).
const HANDLE_W: f32 = 6.0;
/// A folder with more entries than this shows only these.
const MAX_ENTRIES: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Loops,
    Files,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
}

/// A background read of the Apple Loops tags of the files in a folder.
struct TagScan {
    results: Receiver<(PathBuf, Option<LoopTags>)>,
    /// Set when the folder on show changes, so the thread stops early.
    cancel: Arc<AtomicBool>,
}

impl TagScan {
    /// Starts reading the tags of `paths`.
    fn start(paths: Vec<PathBuf>) -> Option<Self> {
        let (tx, results) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        std::thread::Builder::new()
            .name("loop-tags".into())
            .spawn(move || {
                for path in paths {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let tags = apple_loops::read_file(&path);
                    if tx.send((path, tags)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { results, cancel })
    }
}

impl Drop for TagScan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Tab {
    fn index(self) -> usize {
        match self {
            Self::Loops => 0,
            Self::Files => 1,
        }
    }
}

/// The last few folders of `dir`, so a deep folder still reads inside the narrow pane. The full
/// path is on the label's hover text.
fn short_path(dir: &Path) -> String {
    let all: Vec<String> = dir
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if all.len() <= 3 {
        let root = if dir.is_absolute() { "/" } else { "" };
        return format!("{root}{}", all.join("/"));
    }
    format!("…/{}", all[all.len() - 2..].join("/"))
}

pub struct BrowserView {
    /// The pane on show, if any.
    pub open: Option<Tab>,
    /// The folder each pane was last in, so closing and reopening the browser comes back to it.
    dirs: [Option<PathBuf>; 2],
    /// The folders starred in the pane, shown above it and kept between launches.
    pub favourites: FolderFavourites,
    /// What `entries` lists.
    listed: Option<(Tab, PathBuf)>,
    /// Whether a folder has been listed before: the first listing does not clear a selection a
    /// picture preset.
    listed_was_set: bool,
    entries: Vec<Entry>,
    /// The width the user dragged the pane to (Q13), in points; `WIDTH` until then.
    pub width: f32,
    /// The divider changed the width; the app saves it when the pointer is released.
    pub width_dirty: bool,
    /// The room beside the other panels this frame, in points: set by the window layout before
    /// the pane is shown, so the divider can stop and leave the Tracks area its minimum. 0
    /// when the pane has not been laid out yet.
    pub room: f32,
    /// The files selected in the pane, **in the order they were selected**: a drag from one of
    /// them carries all of them, and that order is the tracks' order.
    selected: Vec<PathBuf>,
    /// The row a Shift-click range starts from.
    anchor: Option<PathBuf>,
    search: String,
    /// The Apple Loops tags read so far (`None`: the file has none), and the read still running.
    tags: HashMap<PathBuf, Option<LoopTags>>,
    scan: Option<TagScan>,
}

impl Default for BrowserView {
    fn default() -> Self {
        Self::from_prefs(&crate::view_prefs::ViewPrefs::load())
    }
}

impl BrowserView {
    /// The pane with the remembered width from `prefs` (Q13), or the default width.
    pub fn from_prefs(prefs: &crate::view_prefs::ViewPrefs) -> Self {
        Self {
            open: None,
            dirs: [None, None],
            favourites: FolderFavourites::default(),
            listed: None,
            listed_was_set: false,
            entries: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            search: String::new(),
            tags: HashMap::new(),
            scan: None,
            width: prefs
                .browser_width
                .map(|w| w.clamp(MIN_WIDTH, crate::view_prefs::MAX_BROWSER_WIDTH))
                .unwrap_or(WIDTH),
            width_dirty: false,
            room: 0.0,
        }
    }

    /// Opens `tab` at `dir`, for the picture scenes and the tests.
    pub fn open_at(&mut self, tab: Tab, dir: impl Into<PathBuf>) {
        self.open = Some(tab);
        self.dirs[tab.index()] = Some(dir.into());
    }

    /// Selects `paths` in the pane, in the order given, for the picture scenes and the tests.
    pub fn select_paths(&mut self, paths: &[PathBuf]) {
        self.selected = paths.to_vec();
        self.anchor = paths.first().cloned();
    }

    /// A control bar button: opens its pane, or closes it when it is the one on show.
    pub fn toggle(&mut self, tab: Tab) {
        // The folder is remembered: reopening the pane does not send you back to the start.
        self.open = (self.open != Some(tab)).then_some(tab);
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn loop_folder_file() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("loop-folder"))
}

/// Where a pane opens: the remembered loop folder, else the Music folder or the home folder.
fn start_dir(tab: Tab) -> PathBuf {
    let saved = (tab == Tab::Loops)
        .then(loop_folder_file)
        .flatten()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|text| PathBuf::from(text.trim()))
        .filter(|d| d.is_dir());
    saved.unwrap_or_else(|| {
        let home = home().unwrap_or_else(|| PathBuf::from("."));
        let music = home.join("Music");
        if tab == Tab::Loops && music.is_dir() {
            music
        } else {
            home
        }
    })
}

fn wanted(tab: Tab, path: &Path) -> bool {
    crate::import::is_audio_path(path) || tab == Tab::Files && crate::midi_file::is_midi_path(path)
}

/// File in the config folder that keeps the browser's favourite folders, one path per line, in
/// the order they were starred. Named apart from `fx_presets.rs`'s `favourites.txt`, which keeps
/// the preset stars.
const FAVOURITES_FILE: &str = "folder-favourites.txt";

/// `<config folder>/prowave/folder-favourites.txt`.
fn favourites_file() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join(FAVOURITES_FILE))
}

/// The browser's favourite folders: starred from the pane and kept between launches.
///
/// A favourite whose folder has gone stays in the list and is drawn as unavailable, instead of
/// being dropped silently, so the star is not lost to a moved or unmounted disk.
#[derive(Default)]
pub struct FolderFavourites {
    paths: Vec<PathBuf>,
    /// `None` for an in-memory list that never touches disk (tests).
    file: Option<PathBuf>,
}

impl FolderFavourites {
    /// Reads the saved list.
    pub fn load() -> Self {
        Self::from_file(favourites_file())
    }

    fn from_file(file: Option<PathBuf>) -> Self {
        let text = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        let mut paths: Vec<PathBuf> = Vec::new();
        for line in text.lines() {
            let path = PathBuf::from(line.trim());
            if !line.trim().is_empty() && !paths.contains(&path) {
                paths.push(path);
            }
        }
        Self { paths, file }
    }

    /// The starred folders, in the order they were starred.
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.paths.iter().any(|p| p == path)
    }

    /// Whether the folder is still there. A false one is shown as unavailable.
    pub fn is_available(&self, path: &Path) -> bool {
        path.is_dir()
    }

    /// Stars `path`, or takes its star off. Returns the new state (true: starred).
    pub fn toggle(&mut self, path: &Path) -> bool {
        let starred = match self.paths.iter().position(|p| p == path) {
            Some(at) => {
                self.paths.remove(at);
                false
            }
            None => {
                self.paths.push(path.to_path_buf());
                true
            }
        };
        self.save();
        starred
    }

    /// Best effort: a list that cannot be saved is not worth interrupting the user for.
    fn save(&self) {
        let Some(file) = &self.file else { return };
        let text: String = self
            .paths
            .iter()
            .filter_map(|p| p.to_str())
            .map(|p| format!("{p}\n"))
            .collect();
        let result = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(file, text));
        if let Err(e) = result {
            tracing::warn!("could not save the favourite folders: {e}");
        }
    }
}

/// The line a favourite folder is drawn as: its name, and "unavailable" when it is gone.
fn favourite_label(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map_or_else(|| path.display().to_string(), str::to_string);
    if path.is_dir() {
        name
    } else {
        format!("{name} ({})", tr("unavailable"))
    }
}

/// Width of a folder row's star, at its right; the row's click area stops before it.
const STAR_W: f32 = 24.0;

/// The star's rect inside a browser row.
fn star_at(row: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        pos2(row.right() - STAR_W + 2.0, row.top() + 1.0),
        pos2(row.right() - 2.0, row.bottom() - 1.0),
    )
}

/// A star in `rect` that toggles a folder's favourite state: filled when starred. Returns
/// whether it was clicked.
fn folder_star(ui: &mut egui::Ui, rect: egui::Rect, path: &Path, starred: bool) -> bool {
    let (glyph, hint) = if starred {
        ("★", tr("Remove this folder from Favourites"))
    } else {
        ("☆", tr("Favourite this folder"))
    };
    let color = if starred {
        egui::Color32::from_rgb(0x7e, 0xf0, 0xc0)
    } else {
        ui.visuals().weak_text_color()
    };
    ui.push_id(("folder_star", path), |ui| {
        ui.put(
            rect,
            egui::Button::new(egui::RichText::new(glyph).size(13.0).color(color)).frame(false),
        )
    })
    .inner
    .on_hover_text(hint)
    .clicked()
}

/// The folders and the files `tab` can add, folders first, each sorted by name. Hidden entries
/// are left out. A folder that cannot be read lists nothing.
fn list(dir: &Path, tab: Tab) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read
        .flatten()
        .take(MAX_ENTRIES)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let folder = path.is_dir();
            (!name.starts_with('.') && (folder || wanted(tab, &path))).then_some(Entry {
                path,
                name,
                folder,
            })
        })
        .collect();
    entries.sort_by_key(|e| (!e.folder, e.name.to_lowercase()));
    entries
}

fn matches(name: &str, search: &str) -> bool {
    name.to_lowercase().contains(&search.trim().to_lowercase())
}

/// Whether a file shows for `search`: its name, or any of its Apple Loops tags, matches.
fn entry_matches(name: &str, tags: Option<&LoopTags>, search: &str) -> bool {
    matches(name, search) || tags.is_some_and(|t| t.matches(&search.trim().to_lowercase()))
}

/// The browser pane: the drag divider (Q13) at its left edge, then the pane itself.
pub fn show(ui: &mut egui::Ui, s: &mut crate::UiState) {
    let full = ui.max_rect();
    let handle_rect = Rect::from_min_size(full.min, vec2(HANDLE_W, full.height()));
    {
        let v = &mut s.browser;
        let resp = ui.interact(
            handle_rect,
            egui::Id::unique("browser_resize"),
            Sense::click_and_drag(),
        );
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.dragged() {
            // Per-frame pointer movement, so the divider stays under the pointer while the pane
            // is re-laid out beside it every frame.
            let dx = ui.input(|i| i.pointer.delta().x);
            let room = if v.room > 0.0 {
                v.room
            } else {
                ui.ctx().content_rect().width()
            };
            let want = fitted_width(v.width - dx, room);
            if (want - v.width).abs() > 0.01 {
                v.width = want;
                v.width_dirty = true;
                ui.ctx().request_repaint();
            }
        }
        if resp.double_clicked() {
            v.width = WIDTH;
            v.width_dirty = true;
        }
        // The grip: a line down the edge with a short cross at the middle, in the accent while
        // the pointer is on it.
        let g = ui.painter_at(handle_rect);
        let c = handle_rect.center();
        let col = if resp.hovered() || resp.dragged() {
            crate::palette::palette().accent
        } else {
            crate::palette::palette().label
        };
        g.line_segment(
            [
                pos2(c.x, handle_rect.top() + 6.0),
                pos2(c.x, handle_rect.bottom() - 6.0),
            ],
            Stroke::new(1.0, col),
        );
        for dy in [-3.0f32, 3.0] {
            g.line_segment(
                [pos2(c.x - 3.0, c.y + dy), pos2(c.x + 3.0, c.y + dy)],
                Stroke::new(1.0, col),
            );
        }
    }
    let content = Rect::from_min_max(pos2(full.left() + HANDLE_W, full.top()), full.max);
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(content)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| show_inner(ui, s),
    );
}

fn show_inner(ui: &mut egui::Ui, s: &mut crate::UiState) {
    let v = &mut s.browser;
    let Some(tab) = v.open else { return };
    let dir = v.dirs[tab.index()]
        .get_or_insert_with(|| start_dir(tab))
        .clone();
    if v.listed.as_ref() != Some(&(tab, dir.clone())) {
        v.entries = list(&dir, tab);
        v.listed = Some((tab, dir.clone()));
        // The selection belongs to the folder that was on show. The first listing keeps a
        // selection preset for a picture (there was no folder before it).
        if v.listed_was_set {
            v.selected.clear();
            v.anchor = None;
        }
        v.listed_was_set = true;
        // Read the tags of the loops of the new folder in the background.
        v.tags.clear();
        let loops = v
            .entries
            .iter()
            .filter(|e| !e.folder && tab == Tab::Loops)
            .map(|e| e.path.clone())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("caf")))
            .collect::<Vec<_>>();
        v.scan = if loops.is_empty() {
            None
        } else {
            TagScan::start(loops)
        };
    }
    if let Some(scan) = &v.scan {
        loop {
            match scan.results.try_recv() {
                Ok((path, tags)) => {
                    v.tags.insert(path, tags);
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint();
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    v.scan = None;
                    break;
                }
            }
        }
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.strong(match tab {
            Tab::Loops => tr("Loops"),
            Tab::Files => tr("All Files"),
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if ui
            .add_enabled(dir.parent().is_some(), egui::Button::new(tr("Up")))
            .clicked()
        {
            v.dirs[tab.index()] = dir.parent().map(Path::to_path_buf);
        }
        if tab == Tab::Loops && ui.button(tr("Choose Folder…")).clicked() {
            if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                if let Some(file) = loop_folder_file() {
                    let saved = file
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::write(&file, picked.to_string_lossy().as_bytes()));
                    if let Err(e) = saved {
                        tracing::warn!("could not save the loop folder: {e}");
                    }
                }
                v.dirs[tab.index()] = Some(picked);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut v.search)
                .hint_text(tr("Search"))
                .desired_width(WIDTH - 24.0),
        );
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let full = dir.display().to_string();
        ui.small(short_path(&dir)).on_hover_text(full);
        // Star the folder on show too, so a folder can be favourited without going back up.
        let (star_rect, _) = ui.allocate_exact_size(vec2(18.0, 16.0), Sense::hover());
        if folder_star(ui, star_rect, &dir, v.favourites.contains(&dir)) {
            v.favourites.toggle(&dir);
        }
    });
    // What the drag will carry (Q8). The row is always there, even empty, so the list does
    // not move when the first file is selected.
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if v.selected.is_empty() {
            ui.small(" ");
        } else {
            ui.small(
                egui::RichText::new(trf("{} selected", &[&v.selected.len()]))
                    .color(egui::Color32::from_rgb(0x7e, 0xf0, 0xc0)),
            );
            // Q24: "chosen at once" also means several files selected in the browser. The
            // screen opens with the same listing a multi-file drop gets.
            if v.selected.len() >= 2
                && v.selected
                    .iter()
                    .all(|p| crate::import::is_audio_path(p))
                && ui.button(tr("Import Selected")).clicked()
            {
                s.stem_import_paths = Some(v.selected.clone());
            }
        }
    });
    ui.separator();
    let mut enter = None;
    let mut add = None;
    let mut star_toggle = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        // The files on show, in order: a Shift-click range is taken over this list.
        let visible: Vec<PathBuf> = v
            .entries
            .iter()
            .filter(|e| !e.folder)
            .filter(|e| {
                let tags = v.tags.get(&e.path).and_then(Option::as_ref);
                entry_matches(&e.name, tags, &v.search)
            })
            .map(|e| e.path.clone())
            .collect();
        // Favourites: starred folders above the folder on show, so they are one click from anywhere.
        let favourites: Vec<PathBuf> = v.favourites.paths().to_vec();
        if !favourites.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.small(egui::RichText::new(tr("Favourites")).strong());
            });
            for path in favourites {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let available = v.favourites.is_available(&path);
                let row = ui.interact(
                    rect,
                    egui::Id::unique(("browser_favorite", &path)),
                    Sense::click(),
                );
                if row.hovered() && available {
                    ui.painter().rect_filled(
                        rect,
                        2.0,
                        ui.visuals().widgets.hovered.bg_fill.gamma_multiply(0.6),
                    );
                }
                let starred = folder_star(ui, star_at(rect), &path, true);
                let color = if available {
                    ui.visuals().text_color()
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.painter().text(
                    pos2(rect.left() + 4.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    favourite_label(&path),
                    egui::FontId::proportional(12.5),
                    color,
                );
                if starred {
                    star_toggle = Some(path.clone());
                } else if available && row.clicked() {
                    enter = Some(path.clone());
                }
                if available {
                    row.on_hover_text(path.display().to_string());
                } else {
                    row.on_hover_text(tr("This folder is no longer there."));
                }
            }
            ui.separator();
        }
        for e in v.entries.iter().filter(|e| {
            let tags = v.tags.get(&e.path).and_then(Option::as_ref);
            entry_matches(&e.name, tags, &v.search)
        }) {
            let text = if e.folder {
                format!("▸ {}", e.name)
            } else {
                e.name.clone()
            };
            // One interactive row: a widget plus a second overlapping interact swallowed the
            // drag, so nothing could be dragged out of the browser. A folder's star is its own
            // widget at the right, outside the row's click area.
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let row_rect = if e.folder {
                egui::Rect::from_min_max(rect.min, pos2(rect.right() - STAR_W, rect.bottom()))
            } else {
                rect
            };
            let row = ui.interact(
                row_rect,
                egui::Id::unique(("browser_row", &e.path)),
                Sense::click_and_drag(),
            );
            let selected = !e.folder && v.selected.contains(&e.path);
            if selected {
                ui.painter()
                    .rect_filled(rect, 2.0, ui.visuals().selection.bg_fill);
            } else if row.hovered() {
                ui.painter().rect_filled(
                    rect,
                    2.0,
                    ui.visuals().widgets.hovered.bg_fill.gamma_multiply(0.6),
                );
            }
            ui.painter().text(
                pos2(rect.left() + 4.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                &text,
                egui::FontId::proportional(12.5),
                ui.visuals().text_color(),
            );
            if e.folder && row.clicked() {
                enter = Some(e.path.clone());
            } else if !e.folder {
                if row.clicked() {
                    // Shift: a range over the files on show; Cmd/Ctrl: add or drop one; a plain
                    // click: just this one. The selection keeps click order (the tracks' order).
                    let mods = ui.input(|i| i.modifiers);
                    if mods.shift {
                        let anchor = v.anchor.clone().unwrap_or_else(|| e.path.clone());
                        let a = visible.iter().position(|p| *p == anchor).unwrap_or(0);
                        let b = visible
                            .iter()
                            .position(|p| *p == e.path)
                            .unwrap_or(a);
                        let (lo, hi) = (a.min(b), a.max(b));
                        v.selected = visible[lo..=hi].to_vec();
                    } else if mods.command {
                        if let Some(at) = v.selected.iter().position(|p| *p == e.path) {
                            v.selected.remove(at);
                        } else {
                            v.selected.push(e.path.clone());
                        }
                        v.anchor = Some(e.path.clone());
                    } else {
                        v.selected = vec![e.path.clone()];
                        v.anchor = Some(e.path.clone());
                    }
                }
                if row.double_clicked() {
                    add = Some(e.path.clone());
                }
                if row.drag_started() {
                    // A drag from a selected row carries the whole selection; from an
                    // unselected row it carries just that row.
                    let paths = if selected && !v.selected.is_empty() {
                        v.selected.clone()
                    } else {
                        vec![e.path.clone()]
                    };
                    egui::DragAndDrop::set_payload(
                        ui.ctx(),
                        crate::drag_drop::DragFile::files(paths),
                    );
                }
            }
            if !e.folder && row.dragged() {
                // Something must move with the pointer, or the drag looks like a click. A stem
                // set says how many files the drag caught, before the pointer is released.
                if let Some(pt) = ui.ctx().pointer_latest_pos() {
                    let carrying = if selected && v.selected.len() > 1 {
                        trf("{} files", &[&v.selected.len()])
                    } else {
                        e.name.clone()
                    };
                    ui.painter().text(
                        pt + vec2(14.0, -8.0),
                        egui::Align2::LEFT_TOP,
                        carrying,
                        egui::FontId::proportional(12.0),
                        egui::Color32::from_rgb(0x7e, 0xf0, 0xc0),
                    );
                }
            }
            if e.folder
                && folder_star(ui, star_at(rect), &e.path, v.favourites.contains(&e.path))
            {
                star_toggle = Some(e.path.clone());
            }
            if !e.folder && row.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if let Some(line) = v
                .tags
                .get(&e.path)
                .and_then(Option::as_ref)
                .map(LoopTags::summary)
                .filter(|line| !line.is_empty())
            {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.weak(egui::RichText::new(line).small());
                });
            }
        }
    });
    if enter.is_some() {
        v.dirs[tab.index()] = enter;
        v.search.clear();
        // The selection belonged to the folder just left.
        v.selected.clear();
        v.anchor = None;
    }
    if let Some(path) = star_toggle {
        v.favourites.toggle(&path);
    }
    s.open_paths.extend(add);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn folders_come_first_and_each_pane_lists_what_it_can_add() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["b.wav", "A.flac", "song.mid", "notes.txt", ".hidden.wav"] {
            std::fs::write(dir.path().join(f), b"").unwrap();
        }
        std::fs::create_dir(dir.path().join("Drums")).unwrap();
        assert_eq!(
            names(&list(dir.path(), Tab::Files)),
            ["Drums", "A.flac", "b.wav", "song.mid"]
        );
        assert_eq!(
            names(&list(dir.path(), Tab::Loops)),
            ["Drums", "A.flac", "b.wav"],
            "loops are audio"
        );
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list(&dir.path().join("gone"), Tab::Files).is_empty());
    }

    #[test]
    fn the_buttons_open_and_close_their_pane() {
        let mut v = BrowserView::default();
        v.toggle(Tab::Loops);
        assert_eq!(v.open, Some(Tab::Loops));
        v.toggle(Tab::Files);
        assert_eq!(v.open, Some(Tab::Files), "the other pane takes over");
        v.toggle(Tab::Files);
        assert_eq!(v.open, None);
    }

    #[test]
    fn search_ignores_case_and_spaces() {
        assert!(matches("Funky Drums.wav", " drums "));
        assert!(matches("x.wav", ""));
        assert!(!matches("x.wav", "bass"));
    }

    /// A minimal Apple Loop: a CAF file whose metadata chunk names a category and key.
    fn loop_bytes(category: &str) -> Vec<u8> {
        let mut body = vec![
            0x29, 0x81, 0x92, 0x73, 0xb5, 0xbf, 0x4a, 0xef, 0xb7, 0x8d, 0x62, 0xd1, 0xef, 0x90,
            0xbb, 0x2c,
        ];
        body.extend_from_slice(&2u32.to_be_bytes());
        for text in ["category", category, "key signature", "G"] {
            body.extend_from_slice(text.as_bytes());
            body.push(0);
        }
        let mut file = b"caff\0\x01\0\0uuid".to_vec();
        file.extend_from_slice(&(body.len() as i64).to_be_bytes());
        file.extend(body);
        file
    }

    #[test]
    fn a_file_shows_for_a_search_that_matches_its_name_or_its_tags() {
        let tags = LoopTags {
            category: "Bass".into(),
            key: "G".into(),
            ..LoopTags::default()
        };
        assert!(entry_matches("Funky.caf", Some(&tags), "funk"));
        assert!(entry_matches("Funky.caf", Some(&tags), " BASS "));
        assert!(!entry_matches("Funky.caf", Some(&tags), "drums"));
        assert!(
            !entry_matches("Funky.caf", None, "bass"),
            "no tags, no match"
        );
        assert!(entry_matches("Funky.caf", None, ""));
    }

    #[test]
    fn the_tags_of_the_loops_in_a_folder_are_read_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let bass = dir.path().join("Bass One.caf");
        let plain = dir.path().join("plain.caf");
        std::fs::write(&bass, loop_bytes("Bass")).unwrap();
        std::fs::write(&plain, b"not a caf").unwrap();
        let scan = TagScan::start(vec![bass.clone(), plain.clone()]).unwrap();
        let mut found = HashMap::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while found.len() < 2 && std::time::Instant::now() < deadline {
            match scan.results.try_recv() {
                Ok((path, tags)) => {
                    found.insert(path, tags);
                }
                Err(TryRecvError::Empty) => std::thread::sleep(std::time::Duration::from_millis(5)),
                Err(TryRecvError::Disconnected) => break,
            }
        }
        assert_eq!(
            found[&bass].as_ref().map(|t| t.category.as_str()),
            Some("Bass")
        );
        assert_eq!(found[&plain], None, "a file without the tags has none");
    }

    /// Closing the pane and opening it again must come back to the folder you were in, and a deep
    /// folder's path must still read in the narrow pane.
    #[test]
    fn the_pane_remembers_its_folder_and_a_deep_path_still_reads() {
        let mut v = BrowserView::default();
        let deep = PathBuf::from("/Users/travenlee/Music/Drum Kits/909/Samples");
        v.dirs[Tab::Files.index()] = Some(deep.clone());
        v.open = Some(Tab::Files);
        v.toggle(Tab::Files); // close
        assert!(v.open.is_none());
        v.toggle(Tab::Files); // open again
        assert_eq!(v.dirs[Tab::Files.index()].as_ref(), Some(&deep));
        assert_eq!(short_path(&deep), "…/909/Samples");
        assert_eq!(short_path(Path::new("/tmp/kits")), "/tmp/kits");
    }

    #[test]
    fn the_loop_browser_draws_a_folder_of_loops_and_finds_them_by_tag() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Groove.caf"), loop_bytes("Bass")).unwrap();
        std::fs::write(dir.path().join("Hits.caf"), loop_bytes("Drums")).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Loops);
        s.browser.dirs[Tab::Loops.index()] = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while s.browser.tags.len() < 2 && std::time::Instant::now() < deadline {
            h.frame(vec![], |ui| show(ui, &mut s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(s.browser.tags.len(), 2, "both loops were read");
        let drums: Vec<&str> = s
            .browser
            .entries
            .iter()
            .filter(|e| {
                let tags = s.browser.tags.get(&e.path).and_then(Option::as_ref);
                entry_matches(&e.name, tags, "drums")
            })
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(drums, ["Hits.caf"], "found by its category, not its name");
    }

    /// Every text the frame painted, including inside grouped shapes.
    fn drawn_texts(shapes: &[egui::Shape]) -> Vec<String> {
        let mut out = Vec::new();
        for shape in shapes {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => out.extend(drawn_texts(v)),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn a_favourite_survives_a_restart_and_a_missing_one_stays_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let samples = dir.path().join("Samples");
        std::fs::create_dir(&samples).unwrap();
        let file = dir.path().join(FAVOURITES_FILE);
        let mut fav = FolderFavourites::from_file(Some(file.clone()));
        assert!(fav.toggle(&samples), "starring it returns the new state");
        assert!(fav.contains(&samples));
        assert!(fav.is_available(&samples));
        // A new launch reads the same file.
        let reloaded = FolderFavourites::from_file(Some(file.clone()));
        assert!(reloaded.contains(&samples), "the star survives a restart");

        // The folder is gone: the star is kept, and the favourite says it is unavailable.
        std::fs::remove_dir(&samples).unwrap();
        let reloaded = FolderFavourites::from_file(Some(file));
        assert_eq!(
            reloaded.paths(),
            &[samples.clone()],
            "not dropped silently"
        );
        assert!(!reloaded.is_available(&samples));
        assert_eq!(favourite_label(&samples), "Samples (unavailable)");
    }

    #[test]
    fn the_pane_shows_a_starred_folder_and_says_when_a_favourite_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Loop.wav"), b"x").unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Files);
        s.browser.dirs[Tab::Files.index()] = Some(dir.path().to_path_buf());
        let gone = dir.path().join("Moved Away");
        s.browser.favourites.toggle(&dir.path().join("not-there"));
        s.browser.favourites.toggle(&gone);
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        let mut shapes = Vec::new();
        for _ in 0..2 {
            shapes = h.frame_shapes(vec![], |ui| show(ui, &mut s));
        }
        let texts = drawn_texts(&shapes);
        assert!(
            texts.iter().any(|t| t == "Favourites"),
            "the section is above the list: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("not-there")),
            "an existing favourite is listed: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Moved Away (unavailable)"),
            "a missing favourite is shown as unavailable: {texts:?}"
        );
    }

    #[test]
    fn a_folder_row_star_stars_it_without_entering_it() {
        let dir = tempfile::tempdir().unwrap();
        let samples = dir.path().join("Samples");
        std::fs::create_dir(&samples).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Files);
        s.browser.dirs[Tab::Files.index()] = Some(dir.path().to_path_buf());
        // The folder on show is already starred, so the only empty star is the Samples row's.
        s.browser.favourites.toggle(dir.path());
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        h.record_widgets();
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut s));
        }
        let (_, star) = h.find_label_rect("☆").expect("the Samples row's star");
        h.click(star.center(), |ui| show(ui, &mut s));
        assert!(
            s.browser.favourites.contains(&samples),
            "the row's star starred the folder"
        );
        assert_eq!(
            s.browser.dirs[Tab::Files.index()].as_deref(),
            Some(dir.path()),
            "clicking the star did not enter the folder"
        );
    }

    #[test]
    fn clicking_the_star_stars_the_folder_on_show() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Loop.wav"), b"x").unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Files);
        s.browser.dirs[Tab::Files.index()] = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 600.0);
        h.record_widgets();
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui, &mut s));
        }
        let (_, star) = h
            .find_label_rect("☆")
            .expect("the folder on show has an empty star");
        h.click(star.center(), |ui| show(ui, &mut s));
        assert!(
            s.browser.favourites.contains(dir.path()),
            "the star starred the folder on show"
        );
        assert_eq!(
            s.browser.dirs[Tab::Files.index()].as_deref(),
            Some(dir.path()),
            "and did not navigate anywhere"
        );
    }

    /// Q8: Shift picks a range, Cmd/Ctrl adds or drops one, the count is visible, and a drag
    /// from a selected row carries the whole selection in click order.
    #[test]
    fn shift_and_cmd_click_select_files_and_a_drag_carries_the_selection() {
        use egui::{Event, Modifiers, PointerButton};
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "b.wav", "c.wav", "d.wav"] {
            std::fs::write(dir.path().join(name), b"").unwrap();
        }
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Files);
        s.browser.dirs[Tab::Files.index()] = Some(dir.path().to_path_buf());
        let mut h = crate::ui_test::Harness::new(300.0, 700.0);
        h.settle(|ui| show(ui, &mut s));
        // Read a row's position after a frame, so the layout is the one the click will hit.
        let at = |h: &mut crate::ui_test::Harness, s: &mut crate::UiState, name: &str| {
            h.frame(vec![], |ui| show(ui, s));
            let path = dir.path().join(name);
            h.ctx
                .read_response(egui::Id::unique(("browser_row", &path)))
                .expect("the row is drawn")
                .rect
                .center()
        };
        // Re-read a row's position before every click: the selection-count row above the list
        // appears on the first click and moves the rows down.
        let names = |paths: &[std::path::PathBuf]| -> Vec<String> {
            paths
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };

        let a = at(&mut h, &mut s, "a.wav");
        h.click(a, |ui| show(ui, &mut s));
        assert_eq!(names(&s.browser.selected), ["a.wav"], "a plain click picks one");
        let c = at(&mut h, &mut s, "c.wav");
        h.click_with(
            c,
            Modifiers {
                shift: true,
                ..Default::default()
            },
            |ui| show(ui, &mut s),
        );
        assert_eq!(
            names(&s.browser.selected),
            ["a.wav", "b.wav", "c.wav"],
            "Shift picks the range from the anchor"
        );
        let b = at(&mut h, &mut s, "b.wav");
        h.click_with(
            b,
            Modifiers {
                command: true,
                ..Default::default()
            },
            |ui| show(ui, &mut s),
        );
        assert_eq!(
            names(&s.browser.selected),
            ["a.wav", "c.wav"],
            "Cmd drops one"
        );
        let d = at(&mut h, &mut s, "d.wav");
        h.click_with(
            d,
            Modifiers {
                command: true,
                ..Default::default()
            },
            |ui| show(ui, &mut s),
        );
        assert_eq!(
            names(&s.browser.selected),
            ["a.wav", "c.wav", "d.wav"],
            "Cmd adds one, in click order"
        );
        // The count is visible in the pane (Q8: before releasing, he needs to know).
        let shapes = h.frame_shapes(vec![], |ui| show(ui, &mut s));
        assert!(
            drawn_texts(&shapes).iter().any(|t| t == "3 selected"),
            "the pane shows how many are selected: {:?}",
            drawn_texts(&shapes)
        );

        // A drag from a selected row carries the whole selection, in selection order.
        let c = at(&mut h, &mut s, "c.wav");
        h.press(c, PointerButton::Primary, |ui| show(ui, &mut s));
        h.frame(
            vec![Event::PointerMoved(c + egui::vec2(40.0, 60.0))],
            |ui| show(ui, &mut s),
        );
        let payload = egui::DragAndDrop::payload::<crate::drag_drop::DragFile>(&h.ctx)
            .expect("a drag is in flight");
        assert_eq!(
            names(&payload.paths),
            ["a.wav", "c.wav", "d.wav"],
            "the drag caught the whole selection, in order"
        );

        // A drag from an unselected row carries just that row.
        let d = at(&mut h, &mut s, "d.wav");
        h.click(d, |ui| show(ui, &mut s));
        let d = at(&mut h, &mut s, "d.wav");
        h.press(d, PointerButton::Primary, |ui| show(ui, &mut s));
        h.frame(
            vec![Event::PointerMoved(d + egui::vec2(40.0, 60.0))],
            |ui| show(ui, &mut s),
        );
        let payload = egui::DragAndDrop::payload::<crate::drag_drop::DragFile>(&h.ctx)
            .expect("a drag is in flight");
        assert_eq!(names(&payload.paths), ["d.wav"], "an unselected row drags alone");
    }

    /// Q13: the pane's divider drags it wider and narrower, and the width is kept.
    #[test]
    fn the_divider_drags_the_pane_wider_and_narrower_and_the_width_is_kept() {
        use egui::PointerButton;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.wav"), b"").unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Files);
        s.browser.dirs[Tab::Files.index()] = Some(dir.path().to_path_buf());
        s.browser.width = WIDTH;
        let mut h = crate::ui_test::Harness::new(1000.0, 700.0);

        fn draw(ui: &mut egui::Ui, s: &mut crate::UiState) {
            s.browser.room = ui.available_width();
            s.browser.width = fitted_width(s.browser.width, s.browser.room);
            let width = s.browser.width;
            egui::Panel::right("browser")
                .exact_size(width)
                .show(ui, |ui| show(ui, s));
        }
        for _ in 0..3 {
            h.frame(vec![], |ui| draw(ui, &mut s));
        }
        let handle = h
            .ctx
            .read_response(egui::Id::unique("browser_resize"))
            .expect("the divider is drawn")
            .rect
            .center();
        // Drag 80 points left: the pane grows by 80.
        h.press(handle, PointerButton::Primary, |ui| draw(ui, &mut s));
        h.frame(
            vec![egui::Event::PointerMoved(handle - egui::vec2(80.0, 0.0))],
            |ui| draw(ui, &mut s),
        );
        h.release(
            handle - egui::vec2(80.0, 0.0),
            PointerButton::Primary,
            |ui| draw(ui, &mut s),
        );
        assert!(
            (s.browser.width - (WIDTH + 80.0)).abs() < 1.0,
            "the pane grew with the drag: {}",
            s.browser.width
        );
        assert!(s.browser.width_dirty, "the app saves it on release");

        // Drag 40 points right: it shrinks again.
        for _ in 0..2 {
            h.frame(vec![], |ui| draw(ui, &mut s));
        }
        let handle = h
            .ctx
            .read_response(egui::Id::unique("browser_resize"))
            .expect("the divider is drawn")
            .rect
            .center();
        h.press(handle, PointerButton::Primary, |ui| draw(ui, &mut s));
        h.frame(
            vec![egui::Event::PointerMoved(handle + egui::vec2(40.0, 0.0))],
            |ui| draw(ui, &mut s),
        );
        h.release(
            handle + egui::vec2(40.0, 0.0),
            PointerButton::Primary,
            |ui| draw(ui, &mut s),
        );
        assert!(
            (s.browser.width - (WIDTH + 40.0)).abs() < 1.0,
            "the pane shrank with the drag: {}",
            s.browser.width
        );

        // A restart reads the saved width back into a fresh pane.
        let path = dir.path().join("appearance.txt");
        crate::view_prefs::ViewPrefs {
            browser_width: Some(s.browser.width),
            ..Default::default()
        }
        .save_to(&path)
        .unwrap();
        let reloaded = crate::view_prefs::ViewPrefs::load_from(&path);
        let restarted = BrowserView::from_prefs(&reloaded);
        assert_eq!(
            restarted.width, s.browser.width,
            "the pane comes back the width it was left at"
        );
    }

    #[test]
    fn the_pane_leaves_the_tracks_area_its_minimum() {
        assert_eq!(fitted_width(400.0, 1000.0), 400.0, "room to spare");
        assert_eq!(fitted_width(900.0, 1000.0), 640.0, "1000 - 360 for the tracks");
        assert_eq!(fitted_width(50.0, 1000.0), MIN_WIDTH, "the pane's own minimum");
        assert_eq!(
            fitted_width(900.0, 400.0),
            MIN_WIDTH,
            "a narrow window keeps the pane's minimum"
        );
    }

    /// Q13: in a pane at its narrowest, a deep path is elided but the whole path is on hover,
    /// so nothing becomes unreachable.
    #[test]
    fn a_deep_path_is_reachable_from_a_narrow_pane() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir
            .path()
            .join("a-very-long-first-folder")
            .join("second")
            .join("third")
            .join("final");
        std::fs::create_dir_all(&deep).unwrap();
        let mut s = crate::UiState::new();
        s.browser.open = Some(Tab::Files);
        s.browser.dirs[Tab::Files.index()] = Some(deep.clone());
        s.browser.width = MIN_WIDTH;
        let mut h = crate::ui_test::Harness::new(600.0, 500.0);
        fn draw(ui: &mut egui::Ui, s: &mut crate::UiState, width: f32) {
            egui::Panel::right("browser")
                .exact_size(width)
                .show(ui, |ui| show(ui, s));
        }
        let mut shapes = Vec::new();
        for _ in 0..3 {
            shapes = h.frame_shapes(vec![], |ui| draw(ui, &mut s, MIN_WIDTH));
        }
        let short = short_path(&deep);
        assert!(short.starts_with('…'), "the path is elided: {short:?}");
        let pos = text_pos(&shapes, &short).expect("the elided path is drawn");
        h.move_to(pos + egui::vec2(2.0, 6.0), |ui| draw(ui, &mut s, MIN_WIDTH));
        // The tooltip waits for the pointer to rest on the row, then is laid out.
        let mut texts = Vec::new();
        for _ in 0..90 {
            let shapes = h.frame_shapes(vec![], |ui| draw(ui, &mut s, MIN_WIDTH));
            texts.extend(drawn_texts(&shapes));
            if texts.iter().any(|t| t.contains("a-very-long-first-folder")) {
                break;
            }
        }
        assert!(
            texts.iter().any(|t| t.contains("a-very-long-first-folder")),
            "the whole path is on hover at the narrowest width: {texts:?}"
        );
    }

    /// Where a drawn text begins, so a test can hover it.
    fn text_pos(shapes: &[egui::Shape], needle: &str) -> Option<egui::Pos2> {
        for shape in shapes {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == needle => return Some(t.pos),
                egui::Shape::Vec(v) => {
                    if let Some(p) = text_pos(v, needle) {
                        return Some(p);
                    }
                }
                _ => {}
            }
        }
        None
    }
}
