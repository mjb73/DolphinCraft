//! Dolphin-style file manager: window, toolbar, tabs, places, panes, status.

// A GUI program on Windows must not open a console window behind itself; the
// `--selftest` and `--pick` verbs still print because `main` attaches to the
// console it was started from (see `attach_console`).
#![cfg_attr(windows, windows_subsystem = "windows")]

/// The name on the window title bar, in the task switcher and in the app id.
/// The original program declares its own name "Dolphin" (`@title` of its
/// KAboutData block at 0x12d350); this build carries its own name instead, as
/// the person asked. Everything that shows the app's name reads this one string.
pub const APP_NAME: &str = "DolphinCraft";

/// The release this build came from. `Cargo.toml`'s `version` is the number on
/// the GitHub release tag (`v0.1.7`), so About names the download the person
/// actually has — no network call, no guessing from a commit hash.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The two strings the title row prints at the window's top left: the name, and the
/// release beside it (asked for by the person — the version belongs on the bar, not
/// only behind a menu).
pub fn title_row_text() -> (&'static str, &'static str) {
    (APP_NAME, APP_VERSION)
}

/// The app menu's About row and the word in its right-hand column: the name in
/// the label, this build's release in the hint, so the version is readable in the
/// menu itself rather than only after a click (asked for by the person).
pub fn about_menu_row() -> (String, &'static str) {
    (format!("About {APP_NAME}"), APP_VERSION)
}

/// The one line About shows: the name, the release, and what the app is.
pub fn about_line() -> String {
    format!("{APP_NAME} {APP_VERSION} — a file manager with extra tools")
}

mod apps;
mod archive;
mod clipboard;
mod config;
mod audioconvert;
mod copymove;
mod docs;
mod findtext;
mod fm1;
mod foldercolor;
mod folderstat;
mod fsutil;
mod gallery;
mod imagemeta;
mod imagecrop;
mod imagejoin;
mod imageresize;
mod imagerotate;
mod video;
mod dragout;
mod panels;
mod pick;
mod platform;
mod search;
mod selectable;
mod selftest;
mod space;
mod state;
mod theme;
mod update;
mod views;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Margin, Modifiers, Pos2, Rect,
    Sense, Stroke, Vec2, ViewportCommand,
};

use config::{Config, SavedTab};
use search::{DupScan, ThumbCache};
use state::{Clipboard, Pane, Request, ViewMode, TRASH_URI};
use views::ViewCtx;

/// The width of one of the window's three buttons in the merged title row. 34 px
/// keeps the close button near the top-right corner without crowding the `+`.
pub const WINDOW_BUTTON_W: f32 = 34.0;

/// Maximize or restore the window, whichever it is not: what the middle button in
/// the title row does, and what a double click on the strip's empty space does.
fn toggle_maximized(ctx: &egui::Context) {
    let now = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!now));
}

/// How many frames the startup geometry is watched for. The window manager
/// places the window after the first paint, so one check is not enough; the
/// watch ends here, and any window button or title-bar drag ends it at once.
pub const FIT_FRAMES: u32 = 900;

/// How many folders the navigation panel's *Recent Locations* group keeps. The
/// group is a way back to somewhere the person was, not a history browser; six
/// rows fit beside the other groups without pushing Devices off the panel.
pub const RECENT_LOCATIONS_MAX: usize = 6;

/// The rows of the navigation panel's *Added tools* group — the tools this
/// build adds to the original's, in the order the group shows them. The group's
/// heading counts its own rows from this table, so a row added or removed here
/// cannot leave the count behind.
pub const ADDED_TOOLS: &[AddedTool] = &[
    AddedTool {
        label: "Duplicates",
        tip: "Find identical files in this folder (Ctrl+Shift+D)",
        key: Some("Ctrl+Shift+D"),
        what: ToolWhat::Duplicates,
    },
    AddedTool {
        label: "Find in Files",
        tip: "Search inside the documents of this folder for a phrase (Ctrl+Shift+F)",
        key: Some("Ctrl+Shift+F"),
        what: ToolWhat::FindInFiles,
    },
    AddedTool {
        label: "Bulk Rename",
        tip: "Rename many files with a pattern (Ctrl+Shift+R)",
        key: Some("Ctrl+Shift+R"),
        what: ToolWhat::BulkRename,
    },
    AddedTool {
        label: "Compress",
        tip: "Turn the marked items, or this folder, into one ZIP",
        key: None,
        what: ToolWhat::Compress,
    },
    AddedTool {
        label: "Resize Image",
        tip: "Scale the marked pictures to a size in megapixels, keeping their shape",
        key: None,
        what: ToolWhat::ResizeImage,
    },
    AddedTool {
        label: "Rotate Image (CW)",
        tip: "Turn the marked pictures a quarter turn clockwise, each into a new file here",
        key: None,
        what: ToolWhat::RotateCW,
    },
    AddedTool {
        label: "Rotate Image (CCW)",
        tip: "Turn the marked pictures a quarter turn anti-clockwise, each into a new file here",
        key: None,
        what: ToolWhat::RotateCCW,
    },
    AddedTool {
        label: "Crop Image",
        tip: "Cut the marked pictures down to a frame drawn on the picture — its flat borders are found for you",
        key: None,
        what: ToolWhat::CropImage,
    },
    AddedTool {
        label: "Join Images (H)",
        tip: "Put the marked pictures side by side, left to right, each as tall as the tallest, in one new file here",
        key: None,
        what: ToolWhat::JoinImagesH,
    },
    AddedTool {
        label: "Join Images (V)",
        tip: "Stack the marked pictures one above the other, each as wide as the widest, in one new file here",
        key: None,
        what: ToolWhat::JoinImagesV,
    },
    AddedTool {
        label: "Convert to MP3",
        tip: "Turn the marked m4a files (and aac, wav, FLAC, Ogg, Opus and WMA) into MP3",
        key: None,
        what: ToolWhat::ConvertToMp3,
    },
];

/// One row of the *Added tools* group.
pub struct AddedTool {
    pub label: &'static str,
    pub tip: &'static str,
    pub key: Option<&'static str>,
    pub what: ToolWhat,
}

/// Which tool a clicked row asks for. The panel only reports the press; what
/// each tool opens is decided beside the window's own state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolWhat {
    Duplicates,
    FindInFiles,
    BulkRename,
    Compress,
    ResizeImage,
    CropImage,
    RotateCW,
    RotateCCW,
    JoinImagesH,
    JoinImagesV,
    ConvertToMp3,
}

/// Remember that a tab was closed, so "Recently Closed Tabs" can put it back.
/// A folder already in the list moves to the newest end rather than appearing
/// twice, and the list stops at `cap` entries — the newest are the ones kept.
pub(crate) fn remember_closed_tab(list: &mut Vec<PathBuf>, path: PathBuf, cap: usize) {
    list.retain(|p| *p != path);
    list.push(path);
    let over = list.len().saturating_sub(cap);
    if over > 0 {
        list.drain(0..over);
    }
}

/// Put a folder at the newest end of *Recent Locations*. A folder already in the
/// list moves up instead of appearing twice, and the list stops at `cap`, so the
/// group always shows the most recent walks first. Split out from the window so
/// the rule can be checked without one.
pub(crate) fn note_location(list: &mut Vec<PathBuf>, path: &Path, cap: usize) {
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(cap);
}

pub struct Tab {
    pub panes: Vec<Pane>,
    pub active: usize,
}

/// Reload every pane — in any tab, either view — whose folder is one of `dirs`.
/// A cut-paste empties the folder the items came from; that pane is not the one
/// the paste happened in, so without this it kept the old listing (the moved
/// item still listed) until Refresh or a tab switch that happened to redraw it.
/// A copy leaves its source as it was, so only a cut passes paths here. Split
/// out from `Request::Paste` so the rule can be checked headless.
pub(crate) fn reload_panes_showing(tabs: &mut [Tab], dirs: &[std::path::PathBuf]) {
    for tab in tabs.iter_mut() {
        for pane in tab.panes.iter_mut() {
            let dir = pane.current_dir();
            if dirs.iter().any(|d| *d == dir) {
                pane.reload();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Toolbar geometry
//
// The original puts the sort control in the same row as the location bar and
// lets the bar take whatever room is left. Doing that with a fixed guess for
// the right-hand cluster is what drew the sort label on top of the bar, so the
// cluster's width is measured from its own controls instead.
// ---------------------------------------------------------------------------

/// One toolbar control.
pub const TOOLBAR_ICON_W: f32 = 30.0;
/// Gap between controls in the right-hand cluster.
pub const TOOLBAR_ITEM_GAP: f32 = 2.0;
/// Breathing room between the location bar's frame and the cluster.
pub const TOOLBAR_CLUSTER_GAP: f32 = 8.0;
/// Below this the location bar is not worth drawing at all.
pub const TOOLBAR_BAR_USABLE: f32 = 70.0;
/// Widest the bar may become before the cluster would start squeezing.
pub const TOOLBAR_BAR_MIN: f32 = 110.0;
/// Seven icon buttons, the two 4 px separators (each also costs one item gap)
/// and the eight item gaps between the nine things in the cluster.
pub const TOOLBAR_CLUSTER_FIXED: f32 =
    7.0 * TOOLBAR_ICON_W + 2.0 * (4.0 + TOOLBAR_ITEM_GAP) + 8.0 * TOOLBAR_ITEM_GAP;

/// Padding between a toolbar button's icon and the word beside it.
pub const TOOLBAR_LABEL_PAD: f32 = 6.0;
/// What the two words cost on top of the icons they sit beside.
pub const TOOLBAR_LABEL_EXTRA: f32 = 2.0 * TOOLBAR_LABEL_PAD;

/// How much of the sort control is shown. It gives way, label first, so the
/// location bar keeps a workable width in a narrow window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortControl {
    Label,
    Icon,
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub struct ToolbarMetrics {
    pub sort: SortControl,
    /// Whether the two verbs ("Find", "Menu") are spelled out.
    pub labeled: bool,
    pub cluster_w: f32,
    pub bar_w: f32,
}

/// Split `avail` pixels between the location bar and the buttons. `label_w` is
/// the measured width of the sort key's text; `words_w` the measured width of
/// the three toolbar words. The invariant this function keeps is
/// `bar_w + TOOLBAR_CLUSTER_GAP + cluster_w <= avail`, so the two can never be
/// drawn over each other, and it gives things up in a fixed order: the sort
/// key's name, then the sort button, and only then the three words — because a
/// row of bare glyphs is the thing the person could not read, so it is the last
/// thing to go.
pub fn toolbar_metrics(avail: f32, label_w: f32, show_bar: bool, words_w: f32) -> ToolbarMetrics {
    let icons = TOOLBAR_CLUSTER_FIXED;
    let words = icons + words_w + TOOLBAR_LABEL_EXTRA;
    // The sort button carries its key's name plus the style's 7 px side padding.
    let sort_label = label_w + 2.0 * 7.0;
    let floor = if show_bar { TOOLBAR_BAR_MIN } else { 0.0 };
    let fits = |c: f32| avail - c - TOOLBAR_CLUSTER_GAP >= floor;
    let width = |labeled: bool, sort: SortControl| {
        let base = if labeled { words } else { icons };
        match sort {
            SortControl::Label => base + sort_label,
            SortControl::Icon => base,
            SortControl::Hidden => base - TOOLBAR_ICON_W - TOOLBAR_ITEM_GAP,
        }
    };

    let ladder = [
        (true, SortControl::Label),
        (true, SortControl::Icon),
        (true, SortControl::Hidden),
        (false, SortControl::Label),
        (false, SortControl::Icon),
        (false, SortControl::Hidden),
    ];
    let (labeled, sort) = ladder
        .iter()
        .copied()
        .find(|&(l, s)| fits(width(l, s)))
        .unwrap_or((false, SortControl::Hidden));
    let cluster_w = width(labeled, sort);
    let bar_w = if show_bar {
        (avail - cluster_w - TOOLBAR_CLUSTER_GAP).max(0.0)
    } else {
        0.0
    };
    ToolbarMetrics {
        sort,
        labeled,
        cluster_w,
        bar_w,
    }
}

pub enum ConfirmAction {
    Trash(Vec<PathBuf>),
    Delete(Vec<PathBuf>),
    EmptyTrash,
    Restore(Vec<PathBuf>),
}

pub struct Confirm {
    pub title: String,
    pub body: String,
    pub action: ConfirmAction,
}

/// What the last Move to Trash put away, so the little toast can offer to put it
/// back. The person asked for no question before a delete; a way back afterwards
/// is what replaces it. The original has an Undo for trashing too (`This undoes
/// the last change you made to files or folders`), so this stays in its spirit.
pub struct UndoTrash {
    /// The Trash records this action created, in `~/.local/share/Trash/files`.
    pub records: Vec<PathBuf>,
    pub at: Instant,
}

/// How long the Undo offer stays up. The toast itself lives 4 s; an offer that
/// short would be gone before the eye finds it.
pub const UNDO_SECS: f32 = 8.0;

/// Where the front tab goes after tab `closed` is removed from `len` tabs. The
/// tab that was in front stays in front: closing one to its left shifts it down,
/// closing one to its right leaves it alone, and closing it moves to the tab that
/// takes its place (the last one if the closed tab was the last).
pub fn index_after_close(len: usize, active: usize, closed: usize) -> usize {
    let left = len.saturating_sub(1);
    if left == 0 {
        return 0;
    }
    if closed < active {
        active - 1
    } else if closed == active {
        active.min(left - 1)
    } else {
        active.min(left - 1)
    }
}

/// The tab Ctrl+Tab (`step` 1) and Ctrl+Shift+Tab (`step` -1) land on, wrapping at
/// both ends; an empty or single-tab window stays put.
pub fn cycle_tab_index(len: usize, active: usize, step: isize) -> usize {
    if len <= 1 {
        return 0;
    }
    let n = len as isize;
    let mut i = active as isize + step;
    while i < 0 {
        i += n;
    }
    (i % n) as usize
}

/// How many closed tabs the menu remembers. The original's list is a
/// `KRecentFilesAction` (its subtitle "Recently Closed Tabs", 0x12d8ff in
/// /usr/bin/dolphin, feeding a `DolphinRecentTabsMenu` at 0x13d9a0), which keeps
/// ten entries by default; this build keeps the same ten.
pub const CLOSED_TAB_MEMORY: usize = 10;

pub struct Props {
    pub paths: Vec<PathBuf>,
    pub checksum: Option<String>,
    pub busy: bool,
    pub rx: Option<Receiver<Option<String>>>,
    pub folder_size: Option<u64>,
}

pub struct Bulk {
    pub paths: Vec<PathBuf>,
    pub pattern: String,
    pub start: u32,
    pub error: Option<String>,
}

pub struct Dups {
    pub scan: DupScan,
}

pub struct Quick {
    pub path: PathBuf,
    pub text: Option<String>,
}

/// The chooser behind "Other Application…": every program the desktop knows,
/// narrowed as the person types, with the original's own tick box ("Remember
/// application association for all files of type …") underneath.
pub struct OpenWith {
    /// What is being opened, in the order the view had it.
    pub paths: Vec<PathBuf>,
    /// The type the tick box names.
    pub mime: String,
    /// The text that narrows the list.
    pub filter: String,
    /// Put the choice into the desktop's own list of preferences.
    pub remember: bool,
    /// The row picked with the arrow keys, or the only match when there is one.
    pub chosen: usize,
    pub focus: bool,
}

/// What *Create New* makes: a folder, an empty text file, or a document of one
/// of the types the settings have ticked (`docs::catalog`). The original's own
/// menu offers folders, a text file and whatever document types the desktop has
/// registered, so all three share one rule for how they are made and named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewKind {
    Folder,
    TextFile,
    /// A registered document type, as an index into `docs::catalog()`. An index
    /// rather than the kind itself keeps `NewKind` `Copy` and the request that
    /// carries it unchanged; the catalog is read once per run, so the index means
    /// the same type for the whole of it.
    Doc(usize),
}

/// What *Create New* put on disk: where, and whether it is a document the
/// application can open or the empty file a type with no known way to start one
/// gets. `empty` is what the toast needs to tell the difference.
pub struct NewMade {
    pub path: PathBuf,
    pub empty: bool,
}

impl NewKind {
    /// Whether what this makes is a folder — which is what the name field needs
    /// to know, because a folder has no extension to keep out of the typing.
    pub fn is_dir(&self) -> bool {
        matches!(self, NewKind::Folder)
    }

    /// The name the thing is made with — and the name its editor opens on, all
    /// of it selected, so typing replaces it.
    pub fn default_name(self) -> String {
        match self {
            NewKind::Folder => "New Folder".to_string(),
            NewKind::TextFile => "New Text File.txt".to_string(),
            NewKind::Doc(i) => Self::doc_label(i)
                .map(|label| format!("New {}.{}", label, Self::doc_ext(i)))
                .unwrap_or_else(|| "New Document".to_string()),
        }
    }

    /// Make it, in `dir`, under the first free name: `New Folder`, then
    /// `New Folder (1)`, `New Folder (2)` — `copymove::free_target`'s rule, so a
    /// second Create New never asks and never refuses.
    ///
    /// A file is created *new*: `create_new` refuses a name that is already taken
    /// rather than emptying the file that has it. The name here is free by
    /// construction, so a refusal means something changed on disk between picking
    /// the name and making it.
    pub fn create_here(self, dir: &std::path::Path) -> std::io::Result<NewMade> {
        let target = crate::copymove::free_target(dir, &dir.join(self.default_name()));
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.default_name());
        self.create(dir, &name)
    }

    /// Make it, in `dir`, under exactly this name.
    pub fn create(self, dir: &std::path::Path, name: &str) -> std::io::Result<NewMade> {
        let target = dir.join(name);
        match self {
            NewKind::Folder => std::fs::create_dir(&target).map(|()| NewMade {
                path: target,
                empty: false,
            }),
            NewKind::TextFile => {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .map(|_| NewMade {
                        path: target,
                        empty: false,
                    })
            }
            // A document is made by `docs`: either a format this build writes
            // itself or the application's own CLI, and `empty` says which the
            // person actually got.
            NewKind::Doc(i) => match crate::docs::catalog().get(i) {
                Some(kind) => crate::docs::create(kind, &target).map(|seeded| NewMade {
                    path: target,
                    empty: !seeded,
                }),
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "that document type is no longer registered",
                )),
            },
        }
    }

    /// What to say once it is on disk. `empty` is only meaningful for a document
    /// type: it says the application had no way to start one, so the file is an
    /// empty file wearing the type's name.
    pub fn done_message(self, empty: bool) -> String {
        match self {
            NewKind::Folder => "Folder created.".to_string(),
            NewKind::TextFile => "Text file created.".to_string(),
            NewKind::Doc(_) => match Self::doc_label(self.index()) {
                Some(label) if empty => format!(
                    "{} created empty — {} could not start one here",
                    label,
                    Self::doc_app(self.index())
                ),
                Some(label) => format!("{} created.", label),
                None => "Document created.".to_string(),
            },
        }
    }

    /// What to say when it could not be made. The document case names no reason
    /// of its own: `make_new` prints the one the application gave.
    pub fn failed_message(self) -> String {
        match self {
            NewKind::Folder => "Could not create folder".to_string(),
            NewKind::TextFile => "Could not create file".to_string(),
            NewKind::Doc(_) => "Could not create document".to_string(),
        }
    }

    /// The catalog index this kind carries, for the two lookups below.
    fn index(self) -> usize {
        match self {
            NewKind::Doc(i) => i,
            _ => usize::MAX,
        }
    }

    /// The catalog's label for a document kind, when the index still names one.
    fn doc_label(i: usize) -> Option<&'static str> {
        crate::docs::catalog().get(i).map(|d| d.label.as_str())
    }

    fn doc_ext(i: usize) -> &'static str {
        crate::docs::catalog()
            .get(i)
            .map(|d| d.ext.as_str())
            .unwrap_or("")
    }

    /// The application's name, for the toast that says who could not start it.
    fn doc_app(i: usize) -> &'static str {
        crate::docs::catalog()
            .get(i)
            .map(|d| d.app.as_str())
            .unwrap_or("the application")
    }
}

/// The little editor behind "Add Shortcut" / "Rename Shortcut": a name and the
/// folder the shortcut points at.
pub struct ShortcutEdit {
    pub name: String,
    pub path: String,
    pub focus: bool,
    pub error: Option<String>,
    /// Set when an existing shortcut is being renamed instead of added.
    pub original: Option<PathBuf>,
    /// Added feature (shortcut groups): this dialog is making or renaming a
    /// group, which carries a name and nothing else. `group_at` is the group
    /// being renamed; `None` means a new one.
    pub group: bool,
    pub group_at: Option<usize>,
}

pub struct Shot {
    pub path: PathBuf,
    pub requested: bool,
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    /// The About window the menu's row opens. Its own flag rather than a toast:
    /// a message that leaves after two seconds is not a place to read a version.
    pub about_open: bool,
    /// `--pick`: the window is answering a file dialog, and what it was asked
    /// for. `None` is an ordinary file manager; `Some` turns the footer into an
    /// answer, drops the menus that make or change files, and prints what was
    /// chosen to stdout as the process leaves.
    pub pick: Option<pick::Pick>,
    /// Added feature: *Check for Updates…* — whether a check or an install is
    /// running, the release offered, and the thread's reply channel.
    pub update: crate::update::Update,
    /// `--menu`: open the app menu on the first frame so a picture of it can be
    /// taken. A click on the button opens it in normal use.
    pub open_menu_once: bool,
    /// `--diag`: frames left to report the app menu's popup rect on stderr, so a
    /// display where the menu does not appear can be measured instead of guessed
    /// at. Zero in normal use.
    pub diag_frames: u32,
    /// The window's own cursor is not the theme's until a shape other than
    /// egui's default is asked for at least once: winit starts out holding
    /// `Named(Default)` and skips the load when the request matches it, so the
    /// arrow the person sees is the one the window inherits from the root
    /// window — 16 px on a bare X server, and KWin's unscaled Xwayland arrow on
    /// a HiDPI desktop, which reads as a very small pointer. `0` waits for the
    /// pointer to be over the window, `1` has hidden it for one frame so the
    /// next `set_cursor_visible(true)` reloads the theme cursor, `2` is done.
    pub cursor_setup: u8,
    /// `--sort-menu`: open the Sort By popup on the first frame so a picture of it
    /// can be taken. A click on the sort control opens it in normal use.
    pub open_sort_once: bool,
    pub split: bool,
    pub places_visible: bool,
    pub info_panel: bool,
    pub clipboard: Clipboard,
    pub thumbs: ThumbCache,
    /// Added feature: what is inside each folder, measured off the drawing
    /// thread for the captions the icon view prints under the folder tiles.
    pub folderinfo: crate::folderstat::FolderInfo,
    /// Added feature: what another program asked the `org.freedesktop.FileManager1`
    /// service to show, drained once a frame by `poll_background`.
    pub fm1_rx: Option<std::sync::mpsc::Receiver<fm1::Fm1Call>>,
    pub config: Config,
    pub reqs: Vec<Request>,
    pub confirm: Option<Confirm>,
    pub props: Option<Props>,
    pub bulk: Option<Bulk>,
    pub dups: Option<Dups>,
    /// Added feature: *Manage Disk Space Usage* — the built-in answer to the
    /// question the original's free-space button only ever handed to Filelight.
    pub space: Option<space::Space>,
    /// `--space`: open that window on the first frame, so it can be
    /// photographed without a mouse.
    pub pending_space: Option<PathBuf>,
    /// Added feature: *Compress* — the marked items become one ZIP.
    pub compress: Option<archive::Compress>,
    /// Added feature: *Extract* — a ZIP or tar archive unpacked in the window.
    pub extract: Option<archive::Extract>,
    /// Added feature: *Copy To…* / *Move To…* — the small window that puts the
    /// marked items into a folder the person names, without overwriting a thing.
    pub copy_chooser: Option<copymove::Chooser>,
    /// `--copy-chooser copy|move`: open that window on the first frame, so it
    /// can be photographed without a mouse.
    pub pending_copy_chooser: Option<copymove::Mode>,
    /// Added feature, asked for this round: *Resize Image…* — the marked
    /// pictures scaled to a size given in megapixels, shape kept.
    pub resize: Option<imageresize::Resize>,
    /// Added feature, asked for: *Convert to MP3…* — the marked audio files
    /// encoded as MP3 beside themselves.
    pub convert: Option<audioconvert::Convert>,
    /// Added feature, asked for: *Crop Image* — the marked picture cut down to
    /// the frame drawn on it, wrote beside itself.
    pub crop: Option<imagecrop::Crop>,
    /// `--crop <picture>`: open that window on the first frame, so it can be
    /// photographed without a mouse.
    pub pending_crop: Option<PathBuf>,
    /// `--resize <picture>`: open that window on the first frame, so it can be
    /// photographed without a mouse.
    pub pending_resize: Option<PathBuf>,
    /// `--convert-mp3 <file>`: open the MP3 window on the first frame, so it can
    /// be photographed without a mouse (the same affordance as `--resize`).
    pub pending_convert: Option<PathBuf>,
    /// Added feature, asked for: a picture dragged out of the window. One drag
    /// at a time; the drag itself runs on its own thread and reports back here.
    pub dragout: Option<dragout::Drag>,
    /// Added feature: *Find in Files* — the two content modes the original's
    /// find bar names (`File names and contents`, `File contents`) but hands to
    /// KIO to answer. This window reads the files itself.
    pub findtext: Option<findtext::FindText>,
    /// `--findtext <phrase>`: open that window on the first frame with the
    /// phrase already in the field, so the picture can be taken without typing.
    pub pending_findtext: Option<String>,
    /// `--compress` / `--extract <archive>`: open those windows on the first
    /// frame, so they can be photographed without a mouse.
    pub pending_compress: Option<PathBuf>,
    pub pending_extract: Option<PathBuf>,
    pub quick: Option<Quick>,
    /// Added feature, as asked for this round: the chooser behind "Open With…",
    /// and the folders of the tabs that were closed, newest last, so a tab
    /// closed by mistake can come back (`Recently Closed Tabs`, 0x12d8ff in
    /// /usr/bin/dolphin).
    pub open_with: Option<OpenWith>,
    pub closed_tabs: Vec<PathBuf>,
    pub shortcut_edit: Option<ShortcutEdit>,
    pub toast: Option<(String, Instant)>,
    /// The Undo offer that follows the last Move to Trash.
    pub undo_trash: Option<UndoTrash>,
    pub folder_sizes: HashMap<PathBuf, u64>,
    pub size_rx: Receiver<(PathBuf, u64)>,
    pub size_tx: Sender<(PathBuf, u64)>,
    pub shot: Option<Shot>,
    /// How many frames a capture waits for before it asks for the picture.
    /// 120 is the default; `--frames` asks for more, which is how a long walk
    /// (the disk-usage window on a big folder) can be photographed finished.
    pub shot_frames: u64,
    /// Set once the window has been checked against the monitor it opened on. A
    /// size or place saved on a larger screen (or under a different scale) puts
    /// the toolbar — and the Menu button on it — outside the desktop, where the
    /// button reads as broken; the first frame brings the window back.
    pub fitted: bool,
    /// Frames spent watching the window's size and place, so the check above does
    /// not run forever.
    pub fit_frames: u32,
    /// The size, place and monitor seen at the last check, so the check only runs
    /// when the window manager has actually changed something.
    pub fit_seen: (Option<Vec2>, Option<Pos2>, Option<Vec2>),
    /// Added feature: the open picture viewer windows — each one a floating
    /// window of its own, the front one (the end of the list) owning the
    /// keyboard — and the loader that feeds them full-size pictures.
    pub viewers: Vec<gallery::Viewer>,
    /// Id given to the next viewer window, so every window's egui area and
    /// resize handles are distinct.
    pub next_viewer_id: u64,
    pub big: gallery::BigCache,
    /// A picture asked for on the command line, opened on the first frame.
    pub pending_viewer: Option<(PathBuf, bool)>,
    /// `--trash-demo <folder>`: move that folder's contents to the Trash once, so
    /// a captured window shows the toast and its Undo button. Nothing is deleted
    /// for good, and nothing happens unless the flag is given.
    pub pending_trash_demo: Option<PathBuf>,
    /// `--open-with <file>`: open the chooser on that file once the window is
    /// up, so the dialog can be photographed without a mouse.
    pub pending_open_with: Option<PathBuf>,
    /// What each picture's own file says about how it was generated. Read once
    /// per file and kept, so the information panel does not parse a PNG every
    /// frame.
    pub image_meta: HashMap<PathBuf, Option<imagemeta::ImageMeta>>,
    /// Open the viewer's comparison as soon as that picture is up.
    pub pending_compare: Option<gallery::CompareMode>,
    pub frames: u64,
    /// `--details`: open the viewer's details panel on the first picture, so the
    /// panel can be photographed without a mouse. Off unless asked for: the
    /// panel starts closed.
    pub open_details_at_start: bool,
    pub config_dirty: bool,
    pub next_pane_id: usize,
    pub split_frac: f32,
    pub filter_focus: bool,
    /// Which of the person's own shortcut rows is being dragged, if any.
    /// The value is the index into `config.bookmarks`.
    pub shortcut_drag: Option<config::Spot>,
    /// What the remembered session looked like on the last frame that was
    /// written to disk. Compared about once a second, so opening a tab,
    /// closing one or walking into another folder reaches the settings file
    /// even though none of those is a "setting" the menus own. Empty until the
    /// first frame.
    pub session_sig: String,
    /// The whole settings file as it stood when it was last written, compared
    /// with the live window about twice a second. Every choice the window keeps
    /// is in this string, so a switch that forgot to say "I changed" is still
    /// written — the view buttons used to be exactly that case, and a choice
    /// made there was lost if the window was not closed tidily.
    pub settings_sig: String,
    /// Added feature: the files the navigation panel's *Recent Files* group
    /// shows, read from the desktop's own recently used list. Kept with the
    /// moment they were read, so a window open all day does not ask the disk
    /// for that list on every frame.
    pub recent_files: Vec<fsutil::Entry>,
    pub recent_files_at: Option<Instant>,
    /// The folder the navigation panel last scrolled to. `[FoldersPanel]
    /// AutoScrolling` is on in a fresh profile (`FoldersPanelSettings` ctor
    /// @0x1f9a00 in /usr/bin/dolphin), so when the window walks into a folder
    /// the panel brings that folder's row into view — once per folder, not on
    /// every frame, so the person can still scroll the panel by hand.
    pub places_follow: Option<PathBuf>,
}

/// The settings as one comparable string. Two snapshots that differ mean the
/// window's choices changed since the last write, which is the whole test for
/// "is there anything to save" — so a choice cannot be lost just because the
/// button that made it did not say it had changed.
pub(crate) fn settings_signature(cfg: &Config) -> String {
    serde_json::to_string(cfg).unwrap_or_default()
}

/// Where the window should open: the place it was left, checked against the
/// monitor that place was recorded on.
///
/// A place is only reused when the whole window fits inside that monitor. A
/// place saved on a bigger screen, or one recorded while the window was wider
/// than the screen it was on, leaves the toolbar — the right-hand end of the
/// window, where *Find* and *Menu* live — outside the desktop; the popup then
/// opens off the screen and the button reads as doing nothing. A file from
/// before `window_monitor` existed cannot be checked at all, so the window
/// manager picks the place instead, exactly as it does on a first run.
pub(crate) fn startup_position(cfg: &Config) -> Option<[f32; 2]> {
    let pos = cfg.window_pos?;
    let monitor = cfg.window_monitor?;
    let size = cfg.window_px?;
    let sane = |v: f32| v.is_finite() && v >= -32_000.0 && v <= 32_000.0;
    if !(sane(pos[0]) && sane(pos[1]) && sane(monitor[0]) && sane(monitor[1])) {
        return None;
    }
    if monitor[0] <= 0.0 || monitor[1] <= 0.0 {
        return None;
    }
    let fits = pos[0] >= -1.0
        && pos[1] >= -1.0
        && pos[0] + size[0] <= monitor[0] + 1.0
        && pos[1] + size[1] <= monitor[1] + 1.0;
    if fits {
        Some(pos)
    } else {
        None
    }
}

/// Whether a window of `size` — its top-left at `outer`, when the window manager
/// reports it — is usable on the monitor it is on.
///
/// **Only the extent is compared with `monitor`.** `ViewportInfo::monitor_size`
/// is the *size* of the monitor under the window and carries no origin, while
/// `outer_rect` is in screen coordinates. Comparing `outer.max.x` against
/// `monitor.x` therefore reads every window on a right-hand monitor as hanging
/// off the desktop: the person's own window is 1202 wide at x = 1921 on a
/// 2409-wide second screen, and 1921 + 1202 > 2409. That is the test that used
/// to fire the moment a maximize changed the geometry, shrinking the window and
/// throwing it onto the other screen. The place is questioned only when the
/// origin is above or left of every screen — negative coordinates, where no
/// monitor sits in a normal layout.
pub(crate) fn window_fits(size: Vec2, outer: Option<Rect>, monitor: Vec2) -> bool {
    if monitor.x <= 0.0 || monitor.y <= 0.0 {
        return false;
    }
    let extent = size.x <= monitor.x + 1.0 && size.y <= monitor.y + 1.0;
    let place = outer
        .map(|r| r.min.x >= -1.0 && r.min.y >= -1.0)
        .unwrap_or(true);
    extent && place
}

/// Bring a window that was left off its monitor back where it can be used.
///
/// A size saved on a larger screen, or under a scale that turns the same points
/// into more pixels, leaves part of the window outside the desktop. The toolbar
/// is the right-hand end of the window, so what falls off is *Find* and *Menu* —
/// a button that is not on the screen cannot open anything, and nothing on
/// screen says why.
///
/// Three rules, learned from a two-screen desktop:
///
/// * **a maximized window is never touched** — the window manager owns its
///   geometry, and resizing it here is how a maximize turned into a jump to the
///   other screen;
/// * **the extent alone decides** whether the window is too big (see
///   `window_fits`); a window on the second screen is not off-screen, however
///   far to the right its x is;
/// * **the place is corrected only for a negative origin**, and then to the
///   primary screen's corner. Centring a window inside an unknown monitor is a
///   guess, and the guess puts windows on the wrong screen.
fn fit_window_to_monitor(ctx: &egui::Context) -> bool {
    let viewport = ctx.input(|i| i.viewport().clone());
    if viewport.maximized == Some(true) {
        return true;
    }
    let Some(monitor) = viewport.monitor_size else {
        return false;
    };
    if monitor.x <= 0.0 || monitor.y <= 0.0 {
        return false;
    }
    // `inner_rect` is the window's own area and is always reported; `outer_rect`
    // needs the window manager to say where the frame is, and a frameless window
    // under KWin's XWayland bridge does not always get one. The size is what is
    // corrected here, so the inner rect is the right measurement.
    let Some(rect) = viewport.inner_rect.or(viewport.outer_rect) else {
        return false;
    };
    let size = rect.size();
    if window_fits(size, viewport.outer_rect, monitor) {
        return true;
    }
    let want = Vec2::new(
        size.x.min(monitor.x - 40.0).max(640.0),
        size.y.min(monitor.y - 80.0).max(400.0),
    );
    if (want.x - size.x).abs() > 1.0 || (want.y - size.y).abs() > 1.0 {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
    }
    // Only a window whose origin is above or left of every screen is moved, and
    // it goes to the primary screen's corner. A Wayland compositor ignores this
    // command, and the resize above is then the whole of the correction.
    if let Some(outer) = viewport.outer_rect {
        if outer.min.x < -1.0 || outer.min.y < -1.0 {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(0.0, 0.0)));
        }
    }
    true
}

/// Put every display choice back to its factory default. Used by the menu's
/// "Forget remembered settings", which is how the person can get back to a
/// plain window without hunting for the switches they once moved.
pub(crate) fn apply_defaults(pane: &mut Pane) {
    let d = Config::default();
    pane.view = ViewMode::from_index(d.view.min(2));
    pane.zoom = d.zoom;
    pane.zoom_plain = d.zoom_plain;
    pane.show_hidden = d.show_hidden;
    pane.previews = d.previews;
    pane.folders_first = d.folders_first;
    pane.name_sort = state::NameSort::from_index(d.name_sort);
    pane.sort = state::SortKey::from_index(d.sort_key);
    pane.asc = !d.sort_desc;
    pane.pictures = false;
    pane.thumb_px = gallery::clamp_thumb(d.thumb_px);
    pane.gallery_names = d.gallery_names;
    pane.gallery_dims = d.gallery_dims;
    pane.gallery_round = d.gallery_round;
    pane.filter_on = false;
    pane.filter.clear();
    pane.search = None;
    pane.refilter();
}

/// A pane set up from the saved settings, so a tab brought back by the session
/// starts with the view, zoom and sort the window was left with. The original
/// reads the same set out of each folder's view properties and the mode settings
/// (`DolphinView::updateDefaultZoomLevel` @0x27dd60, `ViewProperties` @0x29fdd0).
pub fn pane_from_config(id: usize, path: std::path::PathBuf, cfg: &Config) -> Pane {
    let mut pane = Pane::new(id, path);
    pane.auto_view = cfg.auto_view;
    pane.view = ViewMode::from_index(cfg.view.min(2));
    pane.zoom = cfg.zoom;
    pane.zoom_plain = cfg.zoom_plain;
    pane.show_hidden = cfg.show_hidden;
    pane.previews = cfg.previews;
    pane.folders_first = cfg.folders_first;
    pane.name_sort = state::NameSort::from_index(cfg.name_sort);
    pane.pictures = cfg.pictures;
    pane.thumb_px = gallery::clamp_thumb(cfg.thumb_px);
    pane.gallery_names = cfg.gallery_names;
    pane.gallery_dims = cfg.gallery_dims;
    pane.gallery_round = cfg.gallery_round;
    pane.sort = state::SortKey::from_index(cfg.sort_key);
    pane.asc = !cfg.sort_desc;
    if cfg.show_hidden {
        // `Pane::new` listed the folder without the hidden entries; list it
        // again with them, then put the saved sort back on the new listing.
        pane.reload();
    }
    pane.sort_entries();
    // The address that opens first is an address like any other: with the rule
    // on it brings the view that suits it, and the pick runs on the final
    // listing (after the hidden-entry reload above).
    if cfg.auto_view {
        pane.apply_auto_view();
    }
    pane
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        start_dir: Option<PathBuf>,
        shot: Option<PathBuf>,
        start_zoom: Option<u8>,
        start_view: Option<usize>,
        keep_settings: bool,
        start_viewer: Option<(PathBuf, bool)>,
        start_pictures: bool,
        start_thumbs: Option<f32>,
        start_compare: Option<gallery::CompareMode>,
        start_dims: bool,
        start_find: Option<String>,
        start_deep: bool,
        start_menu: bool,
        open_details_at_start: bool,
        light_flag: bool,
        start_below: bool,
    ) -> Self {
        // A captured picture must look the same every time, so it starts from
        // factory settings rather than from whatever the last session left
        // behind (a zoom level, a split view, a panel). `--keep-settings` asks
        // for the saved settings instead, so the picture shows the person's own
        // shortcuts, colours and layout.
        let fresh = shot.is_some() && !keep_settings;
        let mut cfg = if fresh {
            Config::default()
        } else {
            Config::load()
        };
        // `--light` opens the window light for this session; it writes the
        // setting too, so the menu's tick tells the truth about what is on.
        if light_flag {
            cfg.light = true;
        }
        // The palette is chosen from the settings *before* anything is styled,
        // so a light window is light on its first frame rather than opening dark
        // and repainting.
        theme::set_light(cfg.light);
        theme::set_shade(cfg.shade);
        theme::install(&cc.egui_ctx);
        if shot.is_some() {
            // The picture is taken without a pointer of our own, so whatever
            // the cursor happens to rest on would otherwise leave a tooltip
            // floating in the middle of the saved window.
            cc.egui_ctx.style_mut(|s| s.interaction.tooltip_delay = 1.0e6);
        }
        let mut next_id = 1usize;
        // Whether the folder came from the command line: a folder named there
        // wins over the saved session, so `dolphincraft ~/Pictures` opens just
        // that folder rather than every tab of the last run.
        let from_cli = start_dir.is_some();
        let dir = start_dir
            .or_else(|| {
                // A captured picture should show the same thing every time, so
                // the remembered folder is skipped in screenshot mode.
                if fresh {
                    return None;
                }
                let p = PathBuf::from(&cfg.last_dir);
                if p.is_dir() {
                    Some(p)
                } else {
                    None
                }
            })
            .unwrap_or_else(fsutil::home_dir);
        let mut pane = pane_from_config(next_id, dir, &cfg);
        next_id += 1;
        if let Some(v) = start_view {
            pane.view = ViewMode::from_index(v.min(2));
        }
        if let Some(z) = start_zoom {
            pane.set_zoom_level(z);
        }
        // Added feature: the gallery's own last state, restored like the rest of
        // the window's furniture. `--pictures` still forces the wall up, and the
        // contents rule's own pick stands when neither the flag nor a saved
        // setting has anything to say.
        if start_pictures {
            pane.set_pictures(true);
        } else if !cfg.auto_view {
            pane.pictures = cfg.pictures;
        }
        // `--below`: the wall looking inside the folders below, so the switch
        // can be photographed without a mouse. Only with the wall up.
        if start_below && pane.pictures {
            pane.set_pictures_below(true);
        }
        if let Some(text) = start_find.clone() {
            pane.filter_on = true;
            pane.filter = text;
            pane.find_deep = start_deep;
            // The listing is narrowed here and not only on the next keystroke,
            // so a find handed over on the command line shows the matches.
            pane.refilter();
            if start_deep && !pane.filter.trim().is_empty() {
                pane.start_search();
            }
        }
        pane.thumb_px = gallery::clamp_thumb(start_thumbs.unwrap_or(cfg.thumb_px));
        if start_dims {
            // `--dims` starts the wall with the size line already showing.
            pane.gallery_dims = true;
        }
        pane.sort_entries();

        let shot_mode = shot.is_some();
        let (size_tx, size_rx) = channel();
        let mut thumbs = ThumbCache::new();
        let folderinfo = crate::folderstat::FolderInfo::new();
        // `[PreviewSettings] MaximumSize`, in MiB; 0 = files of any size.
        thumbs.set_max_mib(cfg.preview_max_mib);
        // Added feature: answer another program's "Show in folder" on
        // `org.freedesktop.FileManager1` (src/fm1.rs). A captured picture must
        // not take the name from a live window, so a screenshot run leaves the
        // service alone; a name another manager already holds is reported, not
        // fought over.
        let fm1_rx = if shot_mode {
            None
        } else {
            let (tx, rx) = channel();
            match fm1::start(tx, cc.egui_ctx.clone()) {
                Ok(()) => Some(rx),
                Err(e) => {
                    eprintln!("FileManager1: not serving — {e}");
                    None
                }
            }
        };
        // Added feature asked for by the person: the tabs of the last run come
        // back, with the tab that was in front in front again. A folder handed
        // over on the command line, a find or the viewer takes precedence, and a
        // captured picture always starts from one folder so it stays the same
        // picture. The original's Startup page offers the same choice —
        // "Folders, tabs, and window state from last time" (0x137dc8).
        let mut tabs = vec![Tab {
            panes: vec![pane],
            active: 0,
        }];
        let mut active_tab = 0usize;
        if !shot_mode && !from_cli && cfg.restore_session && start_find.is_none() && start_viewer.is_none() {
            let remembered = cfg.remembered_tabs();
            if !remembered.is_empty() {
                tabs = remembered
                    .into_iter()
                    .map(|tab| {
                        let id = next_id;
                        next_id += 1;
                        let mut pane = pane_from_config(id, tab.path, &cfg);
                        // Each tab keeps the sort it was showing. A session file
                        // from before tabs carried their own sort falls back to the
                        // window's sort.
                        if let Some(key) = tab.sort_key {
                            pane.sort = state::SortKey::from_index(key);
                            pane.asc = !tab.sort_desc.unwrap_or(false);
                            pane.sort_entries();
                        }
                        // A tab is a session: it comes back with the view it was
                        // showing and with its picture view still up, not with
                        // whatever the tab beside it was using.
                        if let Some(v) = tab.view {
                            pane.view = state::ViewMode::from_index(v);
                        }
                        pane.set_pictures(tab.pictures);
                        Tab {
                            panes: vec![pane],
                            active: 0,
                        }
                    })
                    .collect();
                active_tab = cfg.session_tab.min(tabs.len() - 1);
            }
        }
        let saved_split_frac = cfg.split_frac.clamp(0.15, 0.85);
        let mut app = App {
            tabs,
            active_tab,
            about_open: false,
            pick: None,
            update: crate::update::Update::default(),
            open_menu_once: start_menu,
            diag_frames: if start_menu || std::env::var_os("DOLPHINCRAFT_DIAG").is_some() {
                900
            } else {
                0
            },
            cursor_setup: 0,
            open_sort_once: false,
            // A start is always one view. Split is chosen in the window (F3,
            // the menu switch, or "In the other pane"), and is not carried into
            // the next start: an app that opens as two folders every time makes
            // the person undo a choice they did not make this run.
            split: false,
            places_visible: cfg.places_visible,
            info_panel: cfg.info_panel,
            clipboard: Clipboard::new(),
            thumbs,
            folderinfo,
            fm1_rx,
            config: cfg,
            reqs: Vec::new(),
            confirm: None,
            props: None,
            bulk: None,
            dups: None,
            space: None,
            pending_space: None,
            compress: None,
            extract: None,
            copy_chooser: None,
            pending_copy_chooser: None,
            resize: None,
            crop: None,
            pending_crop: None,
            convert: None,
            pending_resize: None,
            pending_convert: None,
            dragout: None,
            findtext: None,
            pending_findtext: None,
            pending_compress: None,
            pending_extract: None,
            quick: None,
            open_with: None,
            closed_tabs: Vec::new(),
            shortcut_edit: None,
            toast: None,
            undo_trash: None,
            folder_sizes: HashMap::new(),
            size_rx,
            size_tx,
            shot: shot.map(|p| Shot {
                path: p,
                requested: false,
            }),
            viewers: Vec::new(),
            next_viewer_id: 1,
            big: gallery::BigCache::new(),
            pending_viewer: start_viewer,
            pending_trash_demo: None,
            pending_open_with: None,
            image_meta: HashMap::new(),
            pending_compare: start_compare,
            frames: 0,
            shot_frames: 120,
            fitted: false,
            fit_frames: 0,
            fit_seen: (None, None, None),
            open_details_at_start,
            config_dirty: false,
            next_pane_id: next_id,
            split_frac: saved_split_frac,
            session_sig: String::new(),
            settings_sig: String::new(),
            recent_files: Vec::new(),
            recent_files_at: None,
            places_follow: None,
            filter_focus: false,
            shortcut_drag: None,
        };
        // Nothing to restore for the panes: a start is one view, whatever the
        // last window was left as. Screenshot mode is a plain single view too,
        // so the capture is the same every time.
        if shot_mode {
            app.split = false;
        }
        // The snapshot to compare against: what was just opened. Nothing is
        // written until a choice really changes something.
        app.settings_sig = settings_signature(&app.config_from_state(None));
        app
    }

    pub fn pane(&self) -> &Pane {
        let tab = &self.tabs[self.active_tab];
        &tab.panes[tab.active]
    }

    pub fn pane_mut(&mut self) -> &mut Pane {
        let tab = &mut self.tabs[self.active_tab];
        let idx = tab.active;
        &mut tab.panes[idx]
    }

    pub fn other_pane_mut(&mut self) -> Option<&mut Pane> {
        if !self.split {
            return None;
        }
        let tab = &mut self.tabs[self.active_tab];
        if tab.panes.len() < 2 {
            return None;
        }
        let idx = 1 - tab.active;
        Some(&mut tab.panes[idx])
    }

    /// The folder the other view is showing, when the window has two views.
    pub fn other_dir(&self) -> Option<PathBuf> {
        if !self.split {
            return None;
        }
        let tab = &self.tabs[self.active_tab];
        if tab.panes.len() < 2 {
            return None;
        }
        Some(tab.panes[1 - tab.active].path.clone())
    }

    /// Added feature: *Copy to Other View* / *Move to Other View*.
    ///
    /// The four refusals are tested in the original's order and said in its
    /// words (`copymove::verdict`), so pressing the shortcut with nothing
    /// marked says what the original says instead of doing nothing.
    pub fn copy_to_other(&mut self, mode: copymove::Mode) {
        let Some(dest) = self.other_dir() else {
            self.toast(&format!(
                "{} needs two views: press F3 to split the window.",
                mode.word()
            ));
            return;
        };
        let paths = self.pane().selected_paths();
        let facts = copymove::Facts {
            split: true,
            selected: paths.len(),
            already_there: copymove::already_there(&dest, &paths),
            dest_writable: copymove::writable(&dest),
            may_move: copymove::may_move(&paths),
        };
        match copymove::verdict(mode, &facts) {
            v if !v.ok => {
                match v.why {
                    Some(why) => self.toast(&why),
                    // Not in split view: the original just disables the row and
                    // leaves the tooltip to explain.
                    None => self.toast(mode.whats_this()),
                }
            }
            _ => self.copy_into(mode, paths, dest),
        }
    }

    /// Added feature: do the work, say how it went, and refresh the folders that
    /// changed. Nothing is ever overwritten: an item whose name is taken in the
    /// destination arrives as `name (1)`.
    pub fn copy_into(&mut self, mode: copymove::Mode, paths: Vec<PathBuf>, dest: PathBuf) {
        if paths.is_empty() {
            self.toast(&format!(
                "Cannot {} to other view: No files selected.",
                mode.lower()
            ));
            return;
        }
        let plan = copymove::plan(&dest, &paths);
        if plan.steps.is_empty() {
            let why = plan
                .skipped
                .first()
                .map(|(_, why)| why.clone())
                .unwrap_or_else(|| "There is nothing to do.".to_string());
            self.toast(&why);
            return;
        }
        let outcome = copymove::run(&plan, mode);
        let mut line = outcome.summary(mode, &dest);
        if !plan.skipped.is_empty() {
            line.push_str(&format!(
                " — {} left where {} (it is the folder it would go into)",
                plan.skipped.len(),
                if plan.skipped.len() == 1 { "it was" } else { "they were" }
            ));
        }
        self.toast(&line);
        // The folder the copy left and the one it landed in both need a fresh
        // listing; any other view showing either of them does too.
        let from = self.pane().current_dir();
        let tab = &mut self.tabs[self.active_tab];
        for pane in tab.panes.iter_mut() {
            if pane.path == dest || pane.path == from {
                pane.reload();
            }
        }
    }

    pub fn ensure_split(&mut self) {
        let id = self.next_pane_id;
        self.next_pane_id += 1;
        let zoom = self.config.zoom;
        let view = self.pane().view;
        let tab = &mut self.tabs[self.active_tab];
        if tab.panes.len() == 1 {
            let path = tab.panes[0].path.clone();
            let mut pane = Pane::new(id, path);
            pane.auto_view = self.config.auto_view;
            pane.view = view;
            pane.zoom = zoom;
            tab.panes.push(pane);
        }
        self.split = true;
    }

    pub fn unsplit(&mut self) {
        self.split = false;
        let tab = &mut self.tabs[self.active_tab];
        if tab.panes.len() > 1 {
            tab.panes.truncate(1);
            tab.active = 0;
        }
    }

    pub fn new_tab_public(&mut self, path: PathBuf) {
        let id = self.next_pane_id;
        self.next_pane_id += 1;
        let mut pane = Pane::new(id, path);
        pane.auto_view = self.config.auto_view;
        if self.config.auto_view {
            pane.apply_auto_view();
        } else {
            pane.view = ViewMode::from_index(self.config.view);
        }
        pane.zoom = self.config.zoom;
        pane.show_hidden = self.config.show_hidden;
        pane.previews = self.config.previews;
        pane.name_sort = state::NameSort::from_index(self.config.name_sort);
        pane.folders_first = self.config.folders_first;
        // A new tab opens sorted the way the window last was, rather than dropping
        // back to Name / ascending and overwriting the remembered sort when the
        // session is saved.
        pane.sort = state::SortKey::from_index(self.config.sort_key);
        pane.asc = !self.config.sort_desc;
        pane.sort_entries();
        self.tabs.push(Tab {
            panes: vec![pane],
            active: 0,
        });
        self.active_tab = self.tabs.len() - 1;
    }

    fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 {
            return;
        }
        // Remember where the tab was, so "Recently Closed Tabs" can put it
        // back. The original keeps the same list (it is a `KRecentFilesAction`
        // under the menu's "Recently Closed Tabs", 0x12d8ff).
        if let Some(path) = self.tabs.get(idx).map(|t| t.panes[t.active].path.clone()) {
            remember_closed_tab(&mut self.closed_tabs, path, CLOSED_TAB_MEMORY);
        }
        let active = index_after_close(self.tabs.len(), self.active_tab, idx);
        self.tabs.remove(idx);
        self.active_tab = active;
    }

    /// Move the front tab `step` places along, wrapping at both ends — Ctrl+Tab
    /// and Ctrl+Shift+Tab. A window with one tab stays on it.
    pub fn cycle_tab(&mut self, step: isize) {
        self.active_tab = cycle_tab_index(self.tabs.len(), self.active_tab, step);
    }

    /// Close every tab but `keep`, the way a browser's *Close Other Tabs* does.
    pub fn close_other_tabs(&mut self, keep: usize) {
        if keep >= self.tabs.len() {
            return;
        }
        for i in (0..self.tabs.len()).rev() {
            if i != keep {
                self.close_tab(i);
            }
        }
        self.active_tab = 0;
    }

    /// Close the tabs to the right of `idx` — *Close Tabs to the Right*.
    pub fn close_tabs_after(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        for i in (idx + 1..self.tabs.len()).rev() {
            self.close_tab(i);
        }
        self.active_tab = self.active_tab.min(idx);
    }

    /// A second tab on the same folder with the same sort and view, so a tab can
    /// be kept while the other walks off somewhere else.
    pub fn duplicate_tab(&mut self, idx: usize) {
        let Some(tab) = self.tabs.get(idx) else { return };
        let pane = &tab.panes[tab.active];
        let (dir, sort, asc, view, pictures) =
            (pane.current_dir(), pane.sort, pane.asc, pane.view, pane.pictures);
        self.new_tab_public(dir);
        if let Some(t) = self.tabs.last_mut() {
            let p = &mut t.panes[0];
            p.sort = sort;
            p.asc = asc;
            p.view = view;
            p.sort_entries();
            p.set_pictures(pictures);
        }
    }

    pub fn active_pane_index(&self) -> usize {
        self.tabs[self.active_tab].active
    }

    // -----------------------------------------------------------------------
    // Chrome
    // -----------------------------------------------------------------------

    fn top_toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar")
            .exact_height(46.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::toolbar_bg())
                    .inner_margin(Margin::symmetric(8, 5)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    theme::draw_kind_icon(
                        ui.painter(),
                        logo_rect.shrink(2.0),
                        fsutil::Kind::Folder,
                        false,
                    );
                    ui.add_space(2.0);

                    let (can_back, can_fwd) = {
                        let p = &self.tabs[self.active_tab].panes[self.tabs[self.active_tab].active];
                        (!p.back.is_empty(), !p.forward.is_empty())
                    };
                    if toolbar_button(ui, "back", can_back).clicked() {
                        self.pane_mut().go_back();
                    }
                    if toolbar_button(ui, "forward", can_fwd).clicked() {
                        self.pane_mut().go_forward();
                    }
                    if toolbar_button(ui, "up", true).clicked() {
                        self.pane_mut().go_up();
                    }
                    if toolbar_button(ui, "refresh", true).clicked() {
                        self.pane_mut().reload();
                    }
                    ui.add_space(6.0);

                    // The bar and the right-hand cluster are measured, never guessed
                    // at: the bar gets exactly the room the cluster leaves, so the
                    // sort control can never be drawn on top of the location bar.
                    let show_bar = !self.split;
                    let avail = ui.available_width();
                    let sort_label = format!("Sort: {}", self.pane().sort.label());
                    let label_w = ui.fonts_mut(|f| {
                        f.layout_no_wrap(sort_label.clone(), FontId::proportional(12.0), theme::text())
                            .size()
                            .x
                    });
                    // The two words the row spells out when it has room. They
                    // are measured here so the bar and the buttons still never
                    // share pixels.
                    let words_w = ui.fonts_mut(|f| {
                        ["Find", "Menu"]
                            .iter()
                            .map(|t| {
                                f.layout_no_wrap(
                                    t.to_string(),
                                    FontId::proportional(12.0),
                                    theme::text(),
                                )
                                .size()
                                .x
                            })
                            .sum::<f32>()
                    });
                    let metrics = toolbar_metrics(avail, label_w, show_bar, words_w);
                    let bar_w = metrics.bar_w;
                    if show_bar && bar_w >= TOOLBAR_BAR_USABLE {
                        let tab = &mut self.tabs[self.active_tab];
                        let idx = tab.active;
                        // The field's outline is painted at a fixed rect and its
                        // contents are clipped to it. A long path used to make the
                        // content (and with it the frame) grow past the space left
                        // for it, which is how it reached under the sort control.
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, 30.0), Sense::hover());
                        ui.painter().rect(
                            bar_rect,
                            CornerRadius::same(4),
                            theme::header_bg(),
                            Stroke::new(1.0, theme::border()),
                            egui::StrokeKind::Inside,
                        );
                        let inner = bar_rect.shrink2(Vec2::new(7.0, 2.0));
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(inner)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                ui.set_clip_rect(bar_rect.shrink(1.0));
                                ui.set_min_height(22.0);
                                tab.panes[idx].breadcrumb_ui(ui, &mut self.reqs, self.pick.is_some());
                            },
                        );
                    } else if show_bar {
                        // Too little room left for a readable location bar: leave the
                        // space empty rather than squeezing a field in under the cluster.
                        ui.add_space(bar_w.max(0.0));
                    }

                    let mut sort_rect: Option<Rect> = None;
                    let labeled = metrics.labeled;
                    // Two verbs sit at the far right and say what they do: Find
                    // (narrow what you see) and Menu (change the app). Everything
                    // left of them is layout — sorting and the three views — which
                    // is why they are grouped and only these two carry a word.
                    let cluster_inner = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let menu = toolbar_word_button(ui, "menu", labeled.then_some("Menu"), false, true);
                        menu.clone().on_hover_text(
                            "Menu — the app's own settings and tools. It never touches your files.",
                        );
                        // A menu button opens on an ordinary click. The
                        // right-click-only popup it used to carry made the
                        // button look dead, which is half of why the three
                        // glyphs were unreadable.
                        if self.diag_frames > 0 && ui.ctx().input(|i| i.pointer.any_click() || i.pointer.any_pressed() || i.pointer.any_released()) {
                            eprintln!(
                                "diag: BUTTON EVENT press={} release={} click={} pos={:?} origin={:?}",
                                ui.ctx().input(|i| i.pointer.any_pressed()),
                                ui.ctx().input(|i| i.pointer.any_released()),
                                ui.ctx().input(|i| i.pointer.any_click()),
                                ui.ctx().input(|i| i.pointer.interact_pos()),
                                ui.ctx().input(|i| i.pointer.press_origin()),
                            );
                        }
                        if self.diag_frames > 0 && self.diag_frames % 45 == 0 {
                            eprintln!(
                                "diag: button rect {:.1},{:.1}..{:.1},{:.1} hovered={} pointer={:?} ppp={:.3}",
                                menu.rect.min.x, menu.rect.min.y, menu.rect.max.x, menu.rect.max.y,
                                menu.hovered(),
                                ui.ctx().input(|i| i.pointer.hover_pos()),
                                ui.ctx().pixels_per_point(),
                            );
                        }
                        if self.diag_frames > 0 && (menu.hovered() || menu.clicked()) {
                            eprintln!(
                                "diag: menu hovered={} clicked={} interact={:?} rect={:?}",
                                menu.hovered(),
                                menu.clicked(),
                                menu.interact_pointer_pos(),
                                menu.rect,
                            );
                        }
                        if self.diag_frames > 0 {
                            // Does an area created *here*, inside the toolbar's
                            // layout scope, paint? If it does not, popups are
                            // being clipped to the toolbar row.
                            egui::Area::new(egui::Id::new("diag-area-in-toolbar"))
                                .order(egui::Order::Foreground)
                                .fixed_pos(egui::Pos2::new(300.0, 300.0))
                                .show(ui.ctx(), |ui| {
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(260.0, 90.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        4.0,
                                        egui::Color32::from_rgb(20, 140, 220),
                                    );
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "TOOLBAR AREA",
                                        egui::FontId::proportional(20.0),
                                        egui::Color32::WHITE,
                                    );
                                });
                        }
                        let mut popup = egui::Popup::menu(&menu);
                        if self.open_menu_once {
                            self.open_menu_once = false;
                            egui::Popup::open_id(
                                ui.ctx(),
                                egui::Popup::default_response_id(&menu),
                            );
                        }
                        // The menu is long — New, Tools, View, Starting, Deleting,
                        // Sort by, Help — and in a window that is not maximised it
                        // used to run off the bottom of the screen with no way to
                        // reach the last rows. It scrolls now, capped to the height
                        // of the window itself so it fits whether egui opens it
                        // below the button or flips it above.
                        let shown = popup.show(|ui| {
                            // Never taller than the screen: a window taller
                            // than the monitor (or a HiDPI scale) would clamp
                            // the popup past the display, and a popup nobody
                            // can see is the button doing nothing.
                            let window = ui.ctx().content_rect().height();
                            let monitor = ui
                                .ctx()
                                .input(|i| i.viewport().monitor_size)
                                .map(|s| s.y)
                                .unwrap_or(window);
                            let limit = (window.min(monitor) - 96.0).max(120.0);
                            let sa = egui::ScrollArea::vertical()
                                .max_height(limit)
                                // A popup is sized from the frame before it, so a
                                // scroll area that only asks for the room it is
                                // given settles at the height of its first few
                                // rows and stays there. Asking for the whole
                                // window's worth of room makes the popup grow to
                                // it on the following frame.
                                .min_scrolled_height(limit)
                                .auto_shrink([false, true])
                                // Shown even when the pointer is elsewhere: a menu
                                // that is quietly cut at the bottom is the fault
                                // being fixed here, so the bar has to say "there is
                                // more" without waiting for a hover.
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                                )
                                .show(ui, |ui| self.app_menu(ui));
                            // The two rows that end the menu live *outside* it, so
                            // they are on screen whatever the window's height: About
                            // (which names the release) and Quit were the rows that
                            // fell off the bottom of a long menu.
                            ui.separator();
                            self.app_menu_footer(ui);
                        });
                        // `--diag`: one answer, on the display that is failing,
                        // instead of a guess from a headless test screen.
                        if self.diag_frames > 0 {
                            self.diag_frames -= 1;
                            if let Some(shown) = &shown {
                                let ctx = ui.ctx();
                                let ppp = ctx.pixels_per_point();
                                let screen = ctx.screen_rect();
                                let rect = shown.response.rect;
                                eprintln!(
                                    "diag: popup rect {rect:?} ppp {ppp:.3} screen {screen:?} \
inside={} focused={}",
                                    screen.contains_rect(rect),
                                    ctx.input(|i| i.focused),
                                );
                            } else if self.diag_frames == 1 {
                                eprintln!("diag: popup did not render at all");
                            }
                        }

                        let find_on = self.pane().filter_on;
                        if toolbar_word_button(ui, "search", labeled.then_some("Find"), find_on, true)
                            .on_hover_text(
                                "Find — show only items whose name matches: this folder as you type, every subfolder when you choose it (Ctrl+F)",
                            )
                            .clicked()
                        {
                            let on = !self.pane().filter_on;
                            let pane = self.pane_mut();
                            pane.filter_on = on;
                            if !on {
                                pane.filter.clear();
                                pane.search = None;
                                pane.find_deep = false;
                                pane.refilter();
                            }
                            self.filter_focus = on;
                        }
                        ui.add_space(4.0);
                        // Added feature: the picture gallery, one button beside
                        // the three view modes it stands in for.
                        let pictures = self.pane().pictures;
                        if toolbar_button_active(ui, "pictures", pictures)
                            .on_hover_text("Pictures — thumbnails of this folder (F4)")
                            .clicked()
                        {
                            let pane = self.pane_mut();
                            let on = !pane.pictures;
                            pane.set_pictures(on);
                            self.config.pictures = pane.pictures;
                            self.config_dirty = true;
                        }
                        for mode in [ViewMode::Details, ViewMode::Compact, ViewMode::Icons] {
                            let glyph = match mode {
                                ViewMode::Icons => "grid",
                                ViewMode::Compact => "list",
                                ViewMode::Details => "details",
                            };
                            let active = self.pane().view == mode;
                            if toolbar_button_active(ui, glyph, active)
                                .on_hover_text(format!("{} view", mode.label()))
                                .clicked()
                            {
                                // Each view keeps its own size; switching only
                                // changes which memory is in force. This used to
                                // copy the saved array over the pane's, which threw
                                // away the other views' sizes in a split window.
                                let (zooms, plains) = {
                                    let pane = self.pane_mut();
                                    pane.view = mode;
                                    // Choosing a list view leaves the picture view,
                                    // the way choosing Details leaves Icons: the
                                    // wall is one of the four views, not a layer
                                    // over them. It used to stay up, so the button
                                    // did nothing and the size bar kept editing the
                                    // wall's thumbnails.
                                    pane.set_pictures(false);
                                    (pane.zoom, pane.zoom_plain)
                                };
                                self.config.pictures = false;
                                self.config.view = mode.index();
                                self.config.zoom = zooms;
                                self.config.zoom_plain = plains;
                                // The view is one of the choices the next start
                                // opens with, so it is written straight away; the
                                // whole-settings comparison would catch it too.
                                self.config_dirty = true;
                            }
                        }
                        ui.add_space(4.0);
                        let r = match metrics.sort {
                            SortControl::Label => {
                                Some(self.sort_control(ui, Some((&sort_label, label_w))))
                            }
                            SortControl::Icon => Some(self.sort_control(ui, None)),
                            SortControl::Hidden => None,
                        };
                        sort_rect = r.map(|r| r.rect);
                    });
                    if std::env::var_os("FILE_CRAFT_TOOLBAR_DEBUG").is_some() {
                        eprintln!(
                            "toolbar avail={avail:.1} bar_w={bar_w:.1} cluster_w={:.1} sort={:?} cluster_rect={:?} sort_rect={:?}",
                            metrics.cluster_w, metrics.sort, cluster_inner.response.rect, sort_rect
                        );
                    }
                });
            });
    }

    /// The sort control: an icon-only button in a narrow window, otherwise the
    /// current key's name next to a downward arrow, opening the same menu the
    /// original shows. Its width is fixed by the caller's measurement so the
    /// location bar is never drawn underneath it.
    fn sort_control(&mut self, ui: &mut egui::Ui, label: Option<(&str, f32)>) -> egui::Response {
        let (width, tip) = match label {
            Some((_, text_w)) => (text_w + 2.0 * 7.0, format!("Sort by: {}", self.pane().sort.label())),
            None => (
                TOOLBAR_ICON_W,
                format!("Sort by: {}", self.pane().sort.label()),
            ),
        };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, TOOLBAR_ICON_W), Sense::click());
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, CornerRadius::same(3), theme::row_hover());
        }
        match label {
            Some((text, _)) => {
                let arrow = 9.0;
                let text_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right() - arrow - 2.0, rect.bottom()),
                );
                ui.painter().text(
                    Pos2::new(text_rect.left() + 7.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(12.0),
                    theme::text(),
                );
                theme::draw_glyph(
                    ui.painter(),
                    Rect::from_center_size(
                        Pos2::new(rect.right() - 7.0 - arrow * 0.5, rect.center().y),
                        Vec2::splat(16.0),
                    ),
                    "dropdown",
                    theme::text_dim(),
                );
            }
            None => theme::draw_glyph(ui.painter(), rect, "sort", theme::text()),
        }
        let resp = resp.on_hover_text(tip);
        if self.open_sort_once {
            self.open_sort_once = false;
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
        }
        egui::Popup::menu(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| self.sort_menu(ui));
        resp
    }

    fn sort_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(190.0);
        // The original's Sort By menu, read out of `createActions` @0x28e380 in
        // libdolphinprivate.so.6: a radio group of sort keys (one `KToggleAction`
        // per role, built by `createFileItemRolesActionGroup` @0x28d3f0 with the
        // role as the action's data), a separator, a second exclusive pair
        // Ascending / Descending, then the Folders First switch. Choosing a key
        // never reverses the order — `slotSortTriggered` @0x291f30 only records the
        // choice — so the key that is already ticked does nothing, and the
        // direction is always this pair.
        {
            let pane = self.pane_mut();
            let mut changed = false;
            for key in [
                state::SortKey::Name,
                state::SortKey::Size,
                state::SortKey::Type,
                state::SortKey::Modified,
            ] {
                let checked = pane.sort == key;
                if ui.selectable_label(checked, key.label()).clicked() {
                    changed |= pane.choose_sort(key);
                    ui.close();
                }
            }
            ui.separator();
            if ui.selectable_label(pane.asc, "Ascending").clicked() {
                changed |= pane.set_sort_dir(false);
                ui.close();
            }
            if ui.selectable_label(!pane.asc, "Descending").clicked() {
                changed |= pane.set_sort_dir(true);
                ui.close();
            }
            ui.separator();
            // The original's own words: "Folders First", context
            // `@action:inmenu Sort`. The switch is a property of the folder
            // (`DolphinView::updateSortFoldersFirst` @0x27d7c0 writes it into the
            // folder's view properties), and a folder that has never been given one
            // starts with folders first (`ViewProperties` ctor @0x29fdd0 stores
            // 0,1,0 at +8,+9,+10: order ascending, folders first, hidden last off).
            if ui
                .checkbox(&mut pane.folders_first, "Folders First")
                .changed()
            {
                pane.sort_entries();
                changed = true;
            }
            if changed {
                // A sort chosen now is the sort the next start opens with.
                self.config_dirty = true;
            }
        }
        ui.separator();
        // The original's Sort page (`FUN_001e5750` @0x1e5750) offers three name
        // comparisons as radio rows. They live in a submenu here so the four
        // sort keys stay one click away.
        ui.menu_button("Name comparison", |ui| {
            let mut changed = false;
            {
                let pane = self.pane_mut();
                for mode in [
                    state::NameSort::Natural,
                    state::NameSort::CaseInsensitive,
                    state::NameSort::CaseSensitive,
                ] {
                    if ui
                        .selectable_label(pane.name_sort == mode, mode.label())
                        .clicked()
                    {
                        if pane.name_sort != mode {
                            pane.name_sort = mode;
                            pane.sort_entries();
                            changed = true;
                        }
                        ui.close();
                    }
                }
            }
            if changed {
                self.config_dirty = true;
            }
        });
        ui.separator();
        let pane = self.pane_mut();
        // The original keeps "Show hidden files" in the View menu (Ctrl+H) and puts
        // "Hidden Files Last" in this one; this build has no hidden-last ordering, so
        // the plain switch stays here rather than being lost. "Show previews" is the
        // same switch as the one in the Pictures submenu below.
        if ui
            .checkbox(&mut pane.show_hidden, "Show hidden files")
            .changed()
        {
            pane.reload();
        }
        ui.separator();
        ui.menu_button("Pictures", |ui| {
            let pane = &mut *pane;
            let mut changed = false;
            if ui
                .checkbox(&mut pane.gallery_names, "File names under pictures")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut pane.gallery_dims, "Size under pictures")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut pane.gallery_round, "Rounded corners")
                .changed()
            {
                changed = true;
            }
            if ui.checkbox(&mut pane.previews, "Show previews").changed() {
                changed = true;
            }
            ui.separator();
            if ui
                .selectable_label(pane.pictures, "Picture wall (F4)")
                .clicked()
            {
                let on = !pane.pictures;
                pane.set_pictures(on);
                changed = true;
                ui.close();
            }
            if changed {}
        });
    }

    /// The frame the compositor no longer draws, now that the tab strip is the
    /// title bar: a one-pixel edge round the window, and the eight bands that
    /// resize it. Both live in the foreground layer so they sit over the window's
    /// own drawing. The bands are six pixels wide (twelve in the corners) — narrow
    /// enough that a press inside the window still lands on the widget under it,
    /// wide enough to catch an edge, which is all a frameless window leaves.
    fn window_frame(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        // A maximized window is the screen; there is no edge to draw or drag.
        let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
        if !maximized {
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::new("window_edge"),
            ))
            .rect_stroke(
                screen,
                CornerRadius::ZERO,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
        }
        use egui::viewport::ResizeDirection as Dir;
        use egui::CursorIcon;
        const E: f32 = 6.0;
        const C: f32 = 12.0;
        let (l, t, r, b) = (screen.left(), screen.top(), screen.right(), screen.bottom());
        let bands: [(Dir, Rect, CursorIcon); 8] = [
            (Dir::NorthWest, Rect::from_min_max(Pos2::new(l, t), Pos2::new(l + C, t + C)), CursorIcon::ResizeNwSe),
            (Dir::NorthEast, Rect::from_min_max(Pos2::new(r - C, t), Pos2::new(r, t + C)), CursorIcon::ResizeNeSw),
            (Dir::SouthWest, Rect::from_min_max(Pos2::new(l, b - C), Pos2::new(l + C, b)), CursorIcon::ResizeNeSw),
            (Dir::SouthEast, Rect::from_min_max(Pos2::new(r - C, b - C), Pos2::new(r, b)), CursorIcon::ResizeNwSe),
            (Dir::North, Rect::from_min_max(Pos2::new(l + C, t), Pos2::new(r - C, t + E)), CursorIcon::ResizeVertical),
            (Dir::South, Rect::from_min_max(Pos2::new(l + C, b - E), Pos2::new(r - C, b)), CursorIcon::ResizeVertical),
            (Dir::West, Rect::from_min_max(Pos2::new(l, t + C), Pos2::new(l + E, b - C)), CursorIcon::ResizeHorizontal),
            (Dir::East, Rect::from_min_max(Pos2::new(r - E, t + C), Pos2::new(r, b - C)), CursorIcon::ResizeHorizontal),
        ];
        if maximized {
            return;
        }
        let mut resize: Option<Dir> = None;
        egui::Area::new(Id::new("window_resize"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                for (i, (dir, rect, cursor)) in bands.iter().enumerate() {
                    let resp = ui.interact(*rect, Id::new(("window_edge", i)), Sense::drag());
                    if resp.hovered() || resp.dragged() {
                        ui.ctx().set_cursor_icon(*cursor);
                    }
                    if resp.drag_started() {
                        resize = Some(*dir);
                    }
                }
            });
        if let Some(dir) = resize {
            // A resize is the person choosing the window's size: the startup fit
            // is done with it.
            self.fit_frames = FIT_FRAMES;
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    fn tab_strip(&mut self, ctx: &egui::Context) {
        let mut to_activate: Option<usize> = None;
        let mut to_close: Option<usize> = None;
        let mut close_others: Option<usize> = None;
        let mut close_after: Option<usize> = None;
        let mut to_dup: Option<usize> = None;
        let mut reopen = false;
        let mut add_tab = false;
        // Set by a press that belongs to the window rather than the list — a
        // title-bar drag, the maximize button, a double click on the header. The
        // startup fit then stops looking: from here on the geometry is the
        // person's, not something to correct.
        let mut window_touched = false;
        egui::TopBottomPanel::top("tabs")
            .exact_height(33.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::panel_bg())
                    .inner_margin(Margin::symmetric(6, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    // The window's name, at the left end of its title row and before
                    // the first tab, where a title bar carries it (asked for), with the
                    // release beside it in the dim colour so the number is on screen
                    // without asking anything. It is part of the bar, so a drag on it
                    // moves the window and a double click maximizes, exactly as on the
                    // strip's empty space.
                    let name_font = FontId::proportional(12.5);
                    let version_font = FontId::proportional(11.5);
                    let (name_text, version_text) = title_row_text();
                    let (name_galley, version_galley) = ui.fonts_mut(|f| {
                        (
                            f.layout_no_wrap(name_text.to_string(), name_font, theme::text()),
                            f.layout_no_wrap(
                                version_text.to_string(),
                                version_font,
                                theme::text_dim(),
                            ),
                        )
                    });
                    let name_h = name_galley.size().y;
                    let name_w = name_galley.size().x + version_galley.size().x + 30.0;
                    let (name_rect, name_resp) =
                        ui.allocate_exact_size(Vec2::new(name_w, 30.0), Sense::click_and_drag());
                    if name_resp.drag_started() {
                        window_touched = true;
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if name_resp.double_clicked() {
                        window_touched = true;
                        toggle_maximized(ui.ctx());
                    }
                    let name_left = Pos2::new(name_rect.left() + 10.0, name_rect.center().y - name_h / 2.0);
                    let version_x = name_left.x + name_galley.size().x + 6.0;
                    ui.painter().galley(name_left, name_galley, theme::text());
                    ui.painter().galley(
                        Pos2::new(
                            version_x,
                            name_rect.center().y - version_galley.size().y / 2.0,
                        ),
                        version_galley,
                        theme::text_dim(),
                    );
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let pane = &tab.panes[tab.active];
                        let title = if pane.is_trash() {
                            "Trash".to_string()
                        } else {
                            pane.path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| pane.display_path())
                        };
                        let font = FontId::proportional(12.5);
                        let text_w = ui
                            .fonts_mut(|f| f.layout_no_wrap(title.clone(), font.clone(), theme::text()))
                            .size()
                            .x;
                        let w = (text_w + 62.0).clamp(104.0, 230.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click_and_drag());
                        // A press on a tab and a move is a title bar drag, as on a
                        // browser's tab strip; a press and release is still the
                        // tab, because egui only calls it a drag past its own
                        // threshold.
                        if resp.drag_started() {
                            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                        let is_active = i == self.active_tab;
                        let tab_bg = Rect::from_min_max(
                            Pos2::new(rect.left(), rect.top() + 3.0),
                            Pos2::new(rect.right(), rect.bottom()),
                        );
                        if is_active {
                            ui.painter().rect_filled(
                                tab_bg,
                                CornerRadius {
                                    nw: 4,
                                    ne: 4,
                                    sw: 0,
                                    se: 0,
                                },
                                theme::tab_active_bg(),
                            );
                            ui.painter().rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(rect.left(), rect.bottom() - 2.0),
                                    Pos2::new(rect.right(), rect.bottom()),
                                ),
                                0.0,
                                theme::accent(),
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(
                                tab_bg,
                                CornerRadius {
                                    nw: 4,
                                    ne: 4,
                                    sw: 0,
                                    se: 0,
                                },
                                theme::tab_hover_bg(),
                            );
                        }
                        let icon_rect = Rect::from_center_size(
                            Pos2::new(rect.left() + 16.0, rect.center().y),
                            Vec2::splat(15.0),
                        );
                        theme::draw_kind_icon(ui.painter(), icon_rect, fsutil::Kind::Folder, false);
                        let label = theme::elide(ui, &title, w - 52.0, font.clone());
                        ui.painter().text(
                            Pos2::new(rect.left() + 27.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            font,
                            if is_active { theme::text() } else { theme::text_dim() },
                        );
                        // The strip elides a long folder name, so the full path is
                        // what the tab means; the menu carries the rest of what a
                        // browser puts on a tab.
                        resp.clone()
                            .on_hover_text(pane.display_path().to_string())
                            .context_menu(|ui| {
                                ui.set_min_width(196.0);
                                ui.set_max_width(210.0);
                                if menu_row(ui, "Close Tab", "Ctrl+W").clicked() {
                                    to_close = Some(i);
                                    ui.close();
                                }
                                if self.tabs.len() > 1
                                    && menu_row(ui, "Close Other Tabs", "").clicked()
                                {
                                    close_others = Some(i);
                                    ui.close();
                                }
                                if i + 1 < self.tabs.len()
                                    && menu_row(ui, "Close Tabs to the Right", "").clicked()
                                {
                                    close_after = Some(i);
                                    ui.close();
                                }
                                if menu_row(ui, "Duplicate Tab", "").clicked() {
                                    to_dup = Some(i);
                                    ui.close();
                                }
                                if menu_row(ui, "Reopen Closed Tab", "Ctrl+Shift+T").clicked() {
                                    reopen = true;
                                    ui.close();
                                }
                            });
                        let close_rect = Rect::from_center_size(
                            Pos2::new(rect.right() - 14.0, rect.center().y),
                            Vec2::splat(16.0),
                        );
                        let close_resp =
                            ui.interact(close_rect, Id::new(("tab_close", i)), Sense::click());
                        if close_resp.hovered() {
                            ui.painter().rect_filled(
                                close_rect,
                                CornerRadius::same(3),
                                theme::row_hover(),
                            );
                        }
                        theme::draw_glyph(
                            ui.painter(),
                            close_rect,
                            "close",
                            if close_resp.hovered() { theme::text() } else { theme::text_dim() },
                        );
                        if close_resp.clicked() {
                            to_close = Some(i);
                        } else if resp.clicked() {
                            to_activate = Some(i);
                        }
                        if resp.middle_clicked() {
                            to_close = Some(i);
                        }
                    }
                    let (add_rect, add_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::click());
                    if add_resp.hovered() {
                        ui.painter()
                            .rect_filled(add_rect, CornerRadius::same(3), theme::row_hover());
                    }
                    theme::draw_glyph(ui.painter(), add_rect, "plus", theme::text_dim());
                    if add_resp
                        .clone()
                        .on_hover_text("New tab (Ctrl+T)")
                        .clicked()
                    {
                        add_tab = true;
                    }
                    // The strip is the window's title bar now, so its empty space
                    // is a title bar's: a drag on it moves the window, and a double
                    // click maximizes or restores it. (It used to open a tab; Ctrl+T
                    // and the + do that, and the strip has a bar's job now.) It takes
                    // the row's remaining width, short of the window buttons, so a
                    // press lands somewhere instead of falling through to the panel.
                    let buttons_w = WINDOW_BUTTON_W * 3.0 + 2.0;
                    let rest = (ui.available_width() - buttons_w).max(0.0);
                    if rest > 8.0 {
                        let (rest_rect, rest_resp) = ui.allocate_exact_size(
                            Vec2::new(rest, ui.available_height()),
                            Sense::click_and_drag(),
                        );
                        if rest_resp.drag_started() {
                            window_touched = true;
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if rest_resp.double_clicked() {
                            window_touched = true;
                            toggle_maximized(ui.ctx());
                        }
                        // A right click on the empty strip is the same menu as on a
                        // tab, minus everything that needs a tab.
                        rest_resp.context_menu(|ui| {
                            ui.set_min_width(196.0);
                            ui.set_max_width(210.0);
                            if menu_row(ui, "New Tab", "Ctrl+T").clicked() {
                                add_tab = true;
                                ui.close();
                            }
                            if menu_row(ui, "Reopen Closed Tab", "Ctrl+Shift+T").clicked() {
                                reopen = true;
                                ui.close();
                            }
                        });
                        let _ = rest_rect;
                    }
                    // The window's own three buttons, at the right end of the
                    // row the tabs are in: minimizing, maximizing (or restoring a
                    // maximized window) and closing it.
                    let maximized = ui.ctx().input(|i| i.viewport().maximized).unwrap_or(false);
                    for (name, glyph, tip) in [
                        ("min", "minimize", "Minimize"),
                        (
                            "max",
                            if maximized { "restore" } else { "maximize" },
                            if maximized { "Restore" } else { "Maximize" },
                        ),
                        ("close", "close", "Close"),
                    ] {
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(WINDOW_BUTTON_W, 28.0),
                            Sense::click(),
                        );
                        let closing = name == "close";
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(3),
                                if closing {
                                    theme::danger_fill()
                                } else {
                                    theme::row_hover()
                                },
                            );
                        }
                        theme::draw_glyph(
                            ui.painter(),
                            rect,
                            glyph,
                            if closing && resp.hovered() {
                                theme::on_band()
                            } else {
                                theme::text_dim()
                            },
                        );
                        if resp.clone().on_hover_text(tip).clicked() {
                            match name {
                                "min" => ui.ctx().send_viewport_cmd(
                                    egui::ViewportCommand::Minimized(true),
                                ),
                                "max" => {
                                    window_touched = true;
                                    toggle_maximized(ui.ctx())
                                }
                                _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                            }
                        }
                    }
                });
            });
        if let Some(i) = to_activate {
            self.active_tab = i;
        }
        if let Some(i) = to_close {
            self.close_tab(i);
        }
        if let Some(i) = close_others {
            self.close_other_tabs(i);
        }
        if let Some(i) = close_after {
            self.close_tabs_after(i);
        }
        if let Some(i) = to_dup {
            self.duplicate_tab(i);
        }
        if reopen {
            self.apply_tag("__reopen__");
        }
        if add_tab {
            let dir = self.pane().current_dir();
            self.new_tab_public(dir);
        }
        if window_touched {
            // The window's own geometry is the person's from this press on.
            self.fit_frames = FIT_FRAMES;
        }
    }

    fn places_panel(&mut self, ctx: &egui::Context) {
        if !self.places_visible {
            return;
        }
        let mut navigate: Option<PathBuf> = None;
        let mut new_tab_path: Option<PathBuf> = None;
        let mut remove_bookmark: Option<PathBuf> = None;
        let mut rename_bookmark: Option<(PathBuf, String)> = None;
        // Added feature (shortcut groups): the panel's own rows are a tree, so a
        // move is named by two spots and a group's fold state is its own row's.
        let mut move_row_to: Option<(config::Spot, config::Spot)> = None;
        let mut toggle_group: Option<usize> = None;
        let mut remove_group: Option<usize> = None;
        let mut rename_group: Option<usize> = None;
        let mut new_group = false;
        let mut add_shortcut = false;
        // Added feature: rows of the two recent groups. A click on a file row
        // opens the file itself (that is the point of a recent list); a click
        // on a folder row walks there. Both menus can also open the file's
        // folder with the file marked, which is what the original's places
        // panel offers for a recently used document.
        let mut open_recent_file: Option<PathBuf> = None;
        let mut show_recent_in_folder: Option<PathBuf> = None;
        let mut copy_recent_path: Option<PathBuf> = None;
        let mut forget_location: Option<PathBuf> = None;
        let mut fold_section = false;
        // The one *Added tools* row that was pressed this frame, if any. The
        // group is a table (`ADDED_TOOLS`), so its heading can count its own
        // rows and a press reports which tool rather than setting six flags.
        let mut opened_tool: Option<ToolWhat> = None;
        // Drag-and-drop state for the shortcut rows. `start_drag` and
        // `finish_drag` are this frame's edges; `drop_slot` is the gap the
        // pointer is over right now, counted among the person's own shortcuts.
        let mut start_drag: Option<config::Spot> = None;
        let mut finish_drag = false;
        // The gap the row would land in, or the group it was let go on.
        let mut drop_before: Option<config::Spot> = None;
        let mut drop_into: Option<usize> = None;
        let mut colour_pick: Option<(PathBuf, Option<[u8; 3]>)> = None;
        let current = self.pane().current_dir();
        let is_trash = self.pane().is_trash();
        // The navigation panel lists every place the person can jump to: the
        // standard folders first, then the shortcuts they pinned themselves.
        let rows = self.shortcut_entries();
        let standard = self.standard_rows();
        let keys = self.config.shortcut_keys;
        let expanded = self.config.shortcuts_expanded;
        let pinned = self.pinned_count();
        let carrying = self.shortcut_drag;
        // `[FoldersPanel] AutoScrolling` (default true, `FoldersPanelSettings`
        // ctor @0x1f9a00): one scroll per folder change, so the panel shows the
        // row the window just walked into without fighting a hand scroll.
        let follow = self.config.places_autoscroll
            && self.places_follow.as_deref() != Some(current.as_path());

        egui::SidePanel::left("places")
            .resizable(true)
            .default_width(208.0)
            .width_range(150.0..=340.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::panel_bg())
                    .inner_margin(Margin::symmetric(6, 8)),
            )
            .show(ctx, |ui| {
                // The panel now carries four groups plus whatever the person has
                // pinned, so it scrolls when the window is short instead of
                // pushing the last group off the bottom edge (the original's
                // places panel scrolls for the same reason).
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let (fold, add, add_group) =
                    shortcuts_header(ui, expanded, pinned);
                if fold {
                    fold_section = true;
                }
                if add {
                    add_shortcut = true;
                }
                if add_group {
                    new_group = true;
                }
                if expanded {
                    // Where each of the person's own rows sits this frame, so a
                    // drop can be turned into the gap under the pointer.
                    //
                    // Added feature (shortcut groups): the person's rows are one
                    // small tree — a group among the shortcuts, with its own
                    // shortcuts one level in — so a row is named by a `Spot`
                    // (the top level, or a group's child) instead of by an index
                    // into one flat list.
                    let bookmarks = self.config.bookmarks.clone();
                    let groups: Vec<(usize, String)> = bookmarks
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.group)
                        .map(|(i, b)| (i, b.name.clone()))
                        .collect();
                    // What a row's context menu asked for, applied once the
                    // panel has finished drawing (the menus hold the panel's own
                    // state mutably, so they collect instead of acting).
                    #[derive(Default)]
                    struct Asked {
                        new_tab: Option<PathBuf>,
                        rename: Option<(PathBuf, String)>,
                        remove: Option<PathBuf>,
                        colour: Option<(PathBuf, Option<[u8; 3]>)>,
                        move_to: Option<(config::Spot, config::Spot)>,
                        empty_trash: bool,
                    }
                    let mut asked = Asked::default();
                    let mut top_rects: Vec<(usize, Rect)> = Vec::new();
                    let mut group_rects: Vec<(usize, Rect)> = Vec::new();
                    let mut child_rects: Vec<(usize, usize, Rect)> = Vec::new();
                    // The carried row keeps its place but is outlined, so the
                    // drop line is easy to read.
                    let outline = |ui: &egui::Ui, rect: Rect| {
                        ui.painter().rect_stroke(
                            rect.shrink2(Vec2::new(1.0, 1.0)),
                            CornerRadius::same(3),
                            Stroke::new(1.0, theme::accent()),
                            egui::StrokeKind::Inside,
                        );
                    };

                    // Added feature, asked for by the person: the two halves of
                    // this list fold on their own. *Standard* is the set of
                    // folders the original fixes; *Custom* is everything the
                    // person pinned, groups included. Both sit inside the
                    // Shortcuts group, so folding that takes the pair away.
                    if group_header_at(
                        ui,
                        "Standard",
                        self.config.standard_expanded,
                        standard,
                        10.0,
                    ) {
                        self.config.standard_expanded = !self.config.standard_expanded;
                        self.config_dirty = true;
                    }
                    if self.config.standard_expanded {

                    for (i, (name, path, icon)) in rows.iter().take(standard).enumerate() {
                        let on_trash = path.to_string_lossy() == TRASH_URI;
                        let selected = if on_trash {
                            is_trash
                        } else {
                            !is_trash && current == *path
                        };
                        let hint = if keys && i < 9 {
                            Some(format!("Alt+{}", i + 1))
                        } else {
                            None
                        };
                        let colour = self.config.shortcut_color(path);
                        let mut resp =
                            shortcut_row(ui, name, *icon, selected, hint.as_deref(), colour);
                        if follow && selected {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                        let tip = match &hint {
                            Some(k) => format!("{}\n{k}", path.display()),
                            None => path.display().to_string(),
                        };
                        resp = resp.on_hover_text(tip);
                        if resp.clicked() {
                            navigate = Some(path.clone());
                        }
                        if resp.middle_clicked() {
                            new_tab_path = Some(path.clone());
                        }
                        // The standard rows are shortcuts too, so they take a
                        // colour the same way; they just cannot be moved or
                        // removed, because the original's own list fixes them.
                        let pick_path = path.clone();
                        resp.context_menu(|ui| {
                            ui.set_min_width(200.0);
                            ui.set_max_width(214.0);
                            if menu_row(ui, "Open in New Tab", "").clicked() {
                                asked.new_tab = Some(pick_path.clone());
                                ui.close();
                            }
                            // The Trash's own place gets the Trash's own action, so
                            // a full Trash can be emptied from the panel without
                            // walking into it first. It is the same row the Trash
                            // view's background carries, and it is greyed out with
                            // the same rule (`FUN_0018db20`).
                            if on_trash {
                                let has_items = fsutil::trash_root()
                                    .join("files")
                                    .read_dir()
                                    .map(|mut d| d.next().is_some())
                                    .unwrap_or(false);
                                ui.separator();
                                ui.add_enabled_ui(has_items, |ui| {
                                    if menu_row(ui, EMPTY_TRASH_LABEL, "").clicked() {
                                        asked.empty_trash = true;
                                        ui.close();
                                    }
                                });
                            }
                            colour_menu_item(ui, "Shortcut Colour", colour, &mut asked.colour, &pick_path);
                        });
                    }
                    }

                    if group_header_at(
                        ui,
                        "Custom",
                        self.config.custom_expanded,
                        pinned,
                        10.0,
                    ) {
                        self.config.custom_expanded = !self.config.custom_expanded;
                        self.config_dirty = true;
                    }
                    if self.config.custom_expanded {
                    // The person's own rows, in their order: each group followed
                    // by its children while it is open.
                    let mut key_no = standard;
                    for (bi, bm) in bookmarks.iter().enumerate() {
                        let top_spot = config::Spot::Top(bi);
                        if bm.group {
                            let mut resp = shortcut_row_at(
                                ui,
                                &bm.name,
                                theme::PlaceIcon::Bookmark,
                                false,
                                None,
                                None,
                                0.0,
                                Some(bm.open),
                            );
                            top_rects.push((bi, resp.rect));
                            group_rects.push((bi, resp.rect));
                            let count = bm.children.len();
                            resp = resp.on_hover_text(if count == 0 {
                                format!(
                                    "{}\nAn empty group — drop a shortcut on it",
                                    bm.name
                                )
                            } else {
                                format!(
                                    "{}\n{} shortcut{}\nClick to {}",
                                    bm.name,
                                    count,
                                    if count == 1 { "" } else { "s" },
                                    if bm.open { "fold it away" } else { "unfold it" }
                                )
                            });
                            if resp.clicked() {
                                toggle_group = Some(bi);
                            }
                            if resp.drag_started() {
                                start_drag = Some(top_spot);
                            }
                            if carrying == Some(top_spot) || start_drag == Some(top_spot) {
                                outline(ui, resp.rect);
                            }
                            resp = resp.on_hover_cursor(egui::CursorIcon::Grab);
                            resp.context_menu(|ui| {
                                ui.set_min_width(214.0);
                                if menu_row(ui, "Rename Group…", "").clicked() {
                                    rename_group = Some(bi);
                                    ui.close();
                                }
                                if bi > 0 && menu_row(ui, "Move Up", "").clicked() {
                                    asked.move_to = Some((
                                        top_spot,
                                        config::Spot::Top(bi - 1),
                                    ));
                                    ui.close();
                                }
                                if bi + 1 < bookmarks.len() && menu_row(ui, "Move Down", "").clicked()
                                {
                                    asked.move_to =
                                        Some((top_spot, config::Spot::Top(bi + 2)));
                                    ui.close();
                                }
                                ui.separator();
                                if menu_row(ui, "Remove Group", "keeps its shortcuts").clicked() {
                                    remove_group = Some(bi);
                                    ui.close();
                                }
                            });
                            if bm.open {
                                if bm.children.is_empty() {
                                    quiet_row(ui, "Drop a shortcut here");
                                }
                                for (ci, child) in bm.children.iter().enumerate() {
                                    let spot = config::Spot::In(bi, ci);
                                    let on_trash = child.path.to_string_lossy() == TRASH_URI;
                                    let selected = if on_trash {
                                        is_trash
                                    } else {
                                        !is_trash && current == child.path
                                    };
                                    let colour = self.config.shortcut_color(&child.path);
                                    let mut resp = shortcut_row_at(
                                        ui,
                                        &child.name,
                                        theme::PlaceIcon::Bookmark,
                                        selected,
                                        None,
                                        colour,
                                        14.0,
                                        None,
                                    );
                                    if follow && selected {
                                        resp.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    resp = resp.on_hover_text(child.path.display().to_string());
                                    if resp.clicked() {
                                        navigate = Some(child.path.clone());
                                    }
                                    if resp.middle_clicked() {
                                        new_tab_path = Some(child.path.clone());
                                    }
                                    child_rects.push((bi, ci, resp.rect));
                                    if resp.drag_started() {
                                        start_drag = Some(spot);
                                    }
                                    if carrying == Some(spot) || start_drag == Some(spot) {
                                        outline(ui, resp.rect);
                                    }
                                    resp = resp.on_hover_cursor(egui::CursorIcon::Grab);
                                    let c_path = child.path.clone();
                                    let c_name = child.name.clone();
                                    let last = ci + 1 == bm.children.len();
                                    resp.context_menu(|ui| {
                                        ui.set_min_width(214.0);
                                        if menu_row(ui, "Open in New Tab", "").clicked() {
                                            asked.new_tab = Some(c_path.clone());
                                            ui.close();
                                        }
                                        if menu_row(ui, "Rename Shortcut…", "").clicked() {
                                            asked.rename = Some((c_path.clone(), c_name.clone()));
                                            ui.close();
                                        }
                                        if ci > 0 && menu_row(ui, "Move Up", "").clicked() {
                                            asked.move_to =
                                                Some((spot, config::Spot::In(bi, ci - 1)));
                                            ui.close();
                                        }
                                        if !last && menu_row(ui, "Move Down", "").clicked() {
                                            asked.move_to =
                                                Some((spot, config::Spot::In(bi, ci + 2)));
                                            ui.close();
                                        }
                                        if menu_row(ui, "Move out of Group", "").clicked() {
                                            asked.move_to =
                                                Some((spot, config::Spot::Top(bookmarks.len())));
                                            ui.close();
                                        }
                                        // The group the row is already in is not
                                        // a move, so it is left out; with no
                                        // other group there is nothing to offer.
                                        let elsewhere: Vec<&(usize, String)> = groups
                                            .iter()
                                            .filter(|(gi, _)| Some(*gi) != spot.group())
                                            .collect();
                                        if !elsewhere.is_empty() {
                                            ui.menu_button("Move to Group", |ui| {
                                                ui.set_min_width(180.0);
                                                for (gi, gname) in elsewhere {
                                                    if menu_row(ui, gname, "").clicked() {
                                                        let at = bookmarks[*gi].children.len();
                                                        asked.move_to = Some((
                                                            spot,
                                                            config::Spot::In(*gi, at),
                                                        ));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        }
                                        colour_menu_item(
                                            ui,
                                            "Shortcut Colour",
                                            colour,
                                            &mut asked.colour,
                                            &c_path,
                                        );
                                        ui.separator();
                                        if menu_row(ui, "Remove Shortcut", "").clicked() {
                                            asked.remove = Some(c_path.clone());
                                            ui.close();
                                        }
                                    });
                                }
                            }
                        } else {
                            let path = &bm.path;
                            let on_trash = path.to_string_lossy() == TRASH_URI;
                            let selected = if on_trash {
                                is_trash
                            } else {
                                !is_trash && current == *path
                            };
                            let hint = if keys && key_no < 9 {
                                Some(format!("Alt+{}", key_no + 1))
                            } else {
                                None
                            };
                            key_no += 1;
                            let colour = self.config.shortcut_color(path);
                            let mut resp = shortcut_row(
                                ui,
                                &bm.name,
                                theme::PlaceIcon::Bookmark,
                                selected,
                                hint.as_deref(),
                                colour,
                            );
                            if follow && selected {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                            let tip = match &hint {
                                Some(k) => format!("{}\n{k}", path.display()),
                                None => path.display().to_string(),
                            };
                            resp = resp.on_hover_text(tip);
                            if resp.clicked() {
                                navigate = Some(path.clone());
                            }
                            if resp.middle_clicked() {
                                new_tab_path = Some(path.clone());
                            }
                            top_rects.push((bi, resp.rect));
                            if resp.drag_started() {
                                start_drag = Some(top_spot);
                            }
                            if carrying == Some(top_spot) || start_drag == Some(top_spot) {
                                outline(ui, resp.rect);
                            }
                            resp = resp.on_hover_cursor(egui::CursorIcon::Grab);
                            let b_path = path.clone();
                            let b_name = bm.name.clone();
                            resp.context_menu(|ui| {
                                ui.set_min_width(214.0);
                                if menu_row(ui, "Open in New Tab", "").clicked() {
                                    asked.new_tab = Some(b_path.clone());
                                    ui.close();
                                }
                                if menu_row(ui, "Rename Shortcut…", "").clicked() {
                                    asked.rename = Some((b_path.clone(), b_name.clone()));
                                    ui.close();
                                }
                                if bi > 0 && menu_row(ui, "Move Up", "").clicked() {
                                    asked.move_to =
                                        Some((top_spot, config::Spot::Top(bi - 1)));
                                    ui.close();
                                }
                                if bi + 1 < bookmarks.len() && menu_row(ui, "Move Down", "").clicked()
                                {
                                    asked.move_to =
                                        Some((top_spot, config::Spot::Top(bi + 2)));
                                    ui.close();
                                }
                                if !groups.is_empty() {
                                    ui.menu_button("Move to Group", |ui| {
                                        ui.set_min_width(180.0);
                                        for (gi, gname) in &groups {
                                            if menu_row(ui, gname, "").clicked() {
                                                let at = bookmarks[*gi].children.len();
                                                asked.move_to =
                                                    Some((top_spot, config::Spot::In(*gi, at)));
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                                colour_menu_item(
                                    ui,
                                    "Shortcut Colour",
                                    colour,
                                    &mut asked.colour,
                                    &b_path,
                                );
                                ui.separator();
                                if menu_row(ui, "Remove Shortcut", "").clicked() {
                                    asked.remove = Some(b_path.clone());
                                    ui.close();
                                }
                            });
                        }
                    }

                    // What the pointer is over while one of the person's rows is
                    // carried: a group row takes the row inside it, any other row
                    // takes it into the gap above or below itself, and the rest of
                    // the panel means the end of the top level. A pointer carried
                    // off the panel sideways drops nothing, which is how the
                    // original's view refuses a drop outside itself.
                    if let Some(from) = carrying.or(start_drag) {
                        // A group can only be reordered among the top-level rows,
                        // so it takes no child gap and no other group as a target:
                        // drawing a line there would promise a move that is refused.
                        let from_is_group = matches!(from, config::Spot::Top(i)
                            if bookmarks.get(i).map(|b| b.group).unwrap_or(false));
                        if let Some(p) = ctx.pointer_latest_pos() {
                            let over_group = group_rects
                                .iter()
                                .find(|(g, r)| {
                                    r.contains(p) && !from_is_group && Some(*g) != from.group()
                                })
                                .map(|(g, r)| (*g, *r));
                            if let Some((g, rect)) = over_group {
                                drop_into = Some(g);
                                ui.painter().rect_stroke(
                                    rect.shrink2(Vec2::new(1.0, 1.0)),
                                    CornerRadius::same(3),
                                    Stroke::new(1.5, theme::accent()),
                                    egui::StrokeKind::Inside,
                                );
                            } else {
                                let mut target: Option<(config::Spot, f32, f32, f32)> = None;
                                for (g, i, rect) in &child_rects {
                                    if !from_is_group && rect.contains(p) {
                                        let (spot, y) = if p.y < rect.center().y {
                                            (config::Spot::In(*g, *i), rect.top())
                                        } else {
                                            (config::Spot::In(*g, *i + 1), rect.bottom())
                                        };
                                        target = Some((spot, y, rect.left() + 2.0, rect.right() - 4.0));
                                        break;
                                    }
                                }
                                if target.is_none() {
                                    for (bi, rect) in &top_rects {
                                        if p.y < rect.center().y {
                                            target = Some((
                                                config::Spot::Top(*bi),
                                                rect.top(),
                                                rect.left() + 4.0,
                                                rect.right() - 4.0,
                                            ));
                                            break;
                                        }
                                    }
                                }
                                if target.is_none() {
                                    if let Some((_, rect)) = top_rects.last() {
                                        target = Some((
                                            config::Spot::Top(bookmarks.len()),
                                            rect.bottom(),
                                            rect.left() + 4.0,
                                            rect.right() - 4.0,
                                        ));
                                    }
                                }
                                if let Some((spot, y, x0, x1)) = target {
                                    drop_before = Some(spot);
                                    ui.painter().line_segment(
                                        [Pos2::new(x0, y), Pos2::new(x1, y)],
                                        Stroke::new(2.0, theme::accent()),
                                    );
                                    ui.painter().circle_filled(Pos2::new(x0, y), 3.0, theme::accent());
                                }
                                // Off the panel sideways: no drop at all.
                                let inside = top_rects
                                    .first()
                                    .map(|(_, r)| p.x >= r.left() - 6.0 && p.x <= r.right() + 6.0)
                                    .unwrap_or(false);
                                if !inside {
                                    drop_before = None;
                                    drop_into = None;
                                }
                            }
                        }
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        // A release outside the window never reaches a row, so
                        // "no button held any more" ends the drag as well.
                        if !ctx.input(|i| i.pointer.any_down()) {
                            finish_drag = true;
                        }
                    }
                    }

                    if add_row(ui, "Add Shortcut") {
                        add_shortcut = true;
                    }
                    if let Some(p) = asked.new_tab.take() {
                        new_tab_path = Some(p);
                    }
                    if let Some(r) = asked.rename.take() {
                        rename_bookmark = Some(r);
                    }
                    if let Some(p) = asked.remove.take() {
                        remove_bookmark = Some(p);
                    }
                    if let Some(c) = asked.colour.take() {
                        colour_pick = Some(c);
                    }
                    if let Some(m) = asked.move_to.take() {
                        move_row_to = Some(m);
                    }
                    if asked.empty_trash {
                        self.reqs.push(Request::EmptyTrash);
                    }
                }

                // The original's *Remote* group, above Recent and Devices: the
                // network folders this desktop already has. It carries what is
                // mounted rather than a way to mount something, so the row is a
                // jump, not a connection dialog. Added feature: the app menu can
                // hide the group altogether (a desktop with no shares would
                // otherwise show a heading and one row of apology), so the
                // heading leaves with the rows.
                if self.config.network_visible {
                let network = fsutil::network_places();
                ui.add_space(8.0);
                if recent_group_header(
                    ui,
                    "Network",
                    self.config.network_expanded,
                    network.len(),
                ) {
                    self.config.network_expanded = !self.config.network_expanded;
                    self.config_dirty = true;
                }
                if self.config.network_expanded {
                if network.is_empty() {
                    // The original's own sentence for a Remote group with
                    // nothing in it (0x1bf952 in libdolphinprivate.so.6).
                    quiet_row(ui, "No shared folders found");
                } else {
                    for (label, path) in network.iter() {
                        let selected = !is_trash && current == *path;
                        let resp = place_row(ui, label, theme::PlaceIcon::Network, selected)
                            .on_hover_text(path.display().to_string());
                        if resp.clicked() {
                            navigate = Some(path.clone());
                        }
                    }
                }
                }
                }

                // Added feature: the two groups the original's navigation panel
                // shows under Places — *Recent Files* (0x1bf937's "No recently
                // used items" is the original's own wording for the empty case,
                // next to 0x1bf92a's worker name `recentlyused` in
                // libdolphinprivate.so.6)
                // and *Recent Locations*. Dolphin leaves both empty until an
                // application publishes places into them; here they carry the
                // desktop's recently used files and the folders this window has
                // walked through, so the two headings are worth their space.
                self.refresh_recent_files();
                let recent_files = self.recent_files.clone();
                ui.add_space(8.0);
                if recent_group_header(
                    ui,
                    "Recent Files",
                    self.config.recent_files_expanded,
                    recent_files.len(),
                ) {
                    self.config.recent_files_expanded = !self.config.recent_files_expanded;
                    self.config_dirty = true;
                }
                if self.config.recent_files_expanded {
                    if recent_files.is_empty() {
                        quiet_row(ui, "No recently used items");
                    } else {
                        for item in recent_files.iter() {
                            let resp = row_impl(
                                ui,
                                &item.name,
                                Some(theme::PlaceIcon::File),
                                false,
                                None,
                            )
                            .on_hover_text(format!(
                                "{}\n{}",
                                item.path.display(),
                                fsutil::human_date(item.modified)
                            ));
                            if resp.clicked() {
                                open_recent_file = Some(item.path.clone());
                            }
                            let path = item.path.clone();
                            let name = item.name.clone();
                            let dir = path.parent().map(|p| p.to_path_buf());
                            resp.context_menu(|ui| {
                                ui.set_min_width(214.0);
                                if menu_row(ui, "Open", "").clicked() {
                                    open_recent_file = Some(path.clone());
                                    ui.close();
                                }
                                if menu_row(ui, "Show in Folder", "").clicked() {
                                    show_recent_in_folder = Some(path.clone());
                                    ui.close();
                                }
                                if menu_row(ui, "Open Folder in New Tab", "").clicked() {
                                    if let Some(dir) = &dir {
                                        new_tab_path = Some(dir.clone());
                                    }
                                    ui.close();
                                }
                                ui.separator();
                                if menu_row(ui, "Copy File Name", "").clicked() {
                                    copy_recent_path = Some(PathBuf::from(name.clone()));
                                    ui.close();
                                }
                                if menu_row(ui, "Copy Full Path", "").clicked() {
                                    copy_recent_path = Some(path.clone());
                                    ui.close();
                                }
                            });
                        }
                    }
                }

                let locations = self.config.recent_locations.clone();
                ui.add_space(6.0);
                if recent_group_header(
                    ui,
                    "Recent Locations",
                    self.config.recent_locations_expanded,
                    locations.len(),
                ) {
                    self.config.recent_locations_expanded = !self.config.recent_locations_expanded;
                    self.config_dirty = true;
                }
                if self.config.recent_locations_expanded {
                    if locations.is_empty() {
                        quiet_row(ui, "No places visited yet");
                    } else {
                        for folder in locations.iter() {
                            let label = folder
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| "/".to_string());
                            let selected = !is_trash && current == *folder;
                            let resp = row_impl(
                                ui,
                                &label,
                                Some(theme::PlaceIcon::Recent),
                                selected,
                                None,
                            )
                            .on_hover_text(folder.display().to_string());
                            if resp.clicked() {
                                navigate = Some(folder.clone());
                            }
                            if resp.middle_clicked() {
                                new_tab_path = Some(folder.clone());
                            }
                            let folder = folder.clone();
                            resp.context_menu(|ui| {
                                ui.set_min_width(210.0);
                                if menu_row(ui, "Open in New Tab", "").clicked() {
                                    new_tab_path = Some(folder.clone());
                                    ui.close();
                                }
                                if menu_row(ui, "Copy Full Path", "").clicked() {
                                    copy_recent_path = Some(folder.clone());
                                    ui.close();
                                }
                                ui.separator();
                                if menu_row(ui, "Forget This Location", "").clicked() {
                                    forget_location = Some(folder.clone());
                                    ui.close();
                                }
                            });
                        }
                    }
                }

                ui.add_space(10.0);
                // Added feature, asked for by the person: *Devices* folds like
                // every other group. It was a bare label, which on a machine
                // with several mounts pushed the groups under it off a short
                // panel and gave no way to get them back but scrolling.
                let devices = fsutil::mounted_devices();
                if recent_group_header(
                    ui,
                    "Devices",
                    self.config.devices_expanded,
                    devices.len(),
                ) {
                    self.config.devices_expanded = !self.config.devices_expanded;
                    self.config_dirty = true;
                }
                if self.config.devices_expanded {
                for (label, path) in devices {
                    let selected = !is_trash && current == path;
                    let free = fsutil::free_space(&path)
                        .map(|(f, t)| {
                            format!(
                                "{} free of {}",
                                fsutil::format_size(f),
                                fsutil::format_size(t)
                            )
                        })
                        .unwrap_or_default();
                    let resp = place_row(ui, &label, theme::PlaceIcon::Disk, selected)
                        .on_hover_text(free);
                    if resp.clicked() {
                        navigate = Some(path.clone());
                    }
                }
                }

                ui.add_space(12.0);
                // Added feature: the *Added tools* group folds like the other
                // groups and starts folded. It is a menu of tools rather than a
                // place to walk to, so the panel opens on the places; the
                // heading keeps the count visible while the rows are away.
                if recent_group_header(
                    ui,
                    "Added tools",
                    self.config.tools_expanded,
                    ADDED_TOOLS.len(),
                ) {
                    self.config.tools_expanded = !self.config.tools_expanded;
                    self.config_dirty = true;
                }
                if self.config.tools_expanded {
                    for tool in ADDED_TOOLS {
                        if tool_row(ui, tool.label, tool.tip, tool.key) {
                            opened_tool = Some(tool.what);
                        }
                    }
                }
                // A little air under the last row, so a section that only just
                // fits is not cut in half by the panel's own bottom edge.
                ui.add_space(10.0);
                    });
            });

        // The scroll above happens once for the folder that was just entered;
        // remembering it here is what stops it repeating every frame.
        if follow {
            self.places_follow = Some(current.clone());
        }

        if let Some(p) = navigate {
            self.pane_mut().navigate(p);
        }
        if let Some(path) = open_recent_file {
            if path.is_file() {
                self.reqs.push(Request::OpenPath(path));
            } else {
                self.toast("That file is no longer there.");
                self.recent_files_at = None;
            }
        }
        if let Some(path) = show_recent_in_folder {
            // The original's places panel opens the item's folder with the item
            // marked; the pane's pending-select does exactly that once the
            // listing has arrived.
            if let Some(dir) = path.parent().map(|p| p.to_path_buf()) {
                self.pane_mut().navigate(dir);
                if let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) {
                    self.pane_mut().pending_select = Some(name);
                    self.pane_mut().apply_pending_select();
                }
            }
        }
        if let Some(path) = copy_recent_path {
            let text = path.display().to_string();
            ctx.copy_text(text.clone());
            self.toast(&format!("Copied {text}"));
        }
        if let Some(path) = forget_location {
            self.config.recent_locations.retain(|p| p != &path);
            self.config_dirty = true;
        }
        if let Some(p) = new_tab_path {
            self.new_tab_public(p);
        }
        if fold_section {
            self.config.shortcuts_expanded = !self.config.shortcuts_expanded;
            self.config_dirty = true;
        }
        if add_shortcut {
            let dir = self.pane().current_dir();
            self.open_shortcut_editor(None, dir);
        }
        if let Some((path, name)) = rename_bookmark {
            self.open_shortcut_editor(Some(path.clone()), path);
            if let Some(edit) = self.shortcut_edit.as_mut() {
                edit.name = name;
            }
        }
        if let Some(g) = toggle_group {
            if let Some(bm) = self.config.bookmarks.get_mut(g) {
                bm.open = !bm.open;
                self.config_dirty = true;
            }
        }
        if let Some(g) = rename_group {
            self.open_group_editor(Some(g));
        }
        if new_group {
            self.open_group_editor(None);
        }
        if let Some(g) = remove_group {
            // The group goes, its shortcuts stay: they come out at the top level
            // in the order they were in, which is the least surprising thing a
            // removed container can do.
            let kept = self
                .config
                .bookmarks
                .get(g)
                .map(|b| b.children.len())
                .unwrap_or(0);
            if config::dissolve_group(&mut self.config.bookmarks, g) {
                self.config_dirty = true;
                // Its shortcuts came out at the top level, so both the group and
                // the Custom half have to be open for them to be seen.
                self.config.shortcuts_expanded = true;
                self.config.custom_expanded = true;
                if kept == 0 {
                    self.toast("Group removed");
                } else {
                    self.toast(&format!(
                        "Group removed, {kept} shortcut{} kept",
                        if kept == 1 { "" } else { "s" }
                    ));
                }
            }
        }
        if let Some((from, to)) = move_row_to {
            if config::move_row(&mut self.config.bookmarks, from, to) {
                self.config_dirty = true;
            }
        }
        // A row that was let go: the gap or the group under the pointer becomes
        // its new place.
        if start_drag.is_some() {
            self.shortcut_drag = start_drag;
        }
        if finish_drag {
            if let Some(from) = self.shortcut_drag {
                // A group takes the row at the end of its children; any other
                // place is the gap the line marked.
                let target = if let Some(g) = drop_into {
                    let at = self
                        .config
                        .bookmarks
                        .get(g)
                        .map(|b| b.children.len())
                        .unwrap_or(0);
                    Some((config::Spot::In(g, at), true))
                } else {
                    drop_before.map(|spot| (spot, false))
                };
                if let Some((at, into_group)) = target {
                    if config::move_row(&mut self.config.bookmarks, from, at) {
                        self.config_dirty = true;
                        self.toast(if into_group {
                            "Shortcut moved into the group"
                        } else {
                            "Shortcut moved"
                        });
                    }
                }
            }
            self.shortcut_drag = None;
        }
        if let Some((path, rgb)) = colour_pick {
            self.set_shortcut_color(&path, rgb);
        }
        if let Some(p) = remove_bookmark {
            // A shortcut can sit at the top level or inside a group, so the
            // removal has to find it rather than filter one list.
            config::remove_path(&mut self.config.bookmarks, &p);
            self.config.shortcut_colors.retain(|c| c.path != p);
            self.config_dirty = true;
            self.toast("Shortcut removed");
        }
        match opened_tool {
            Some(ToolWhat::FindInFiles) => {
                let root = self.pane().current_dir();
                self.findtext = Some(findtext::FindText::start(
                    root,
                    findtext::Options::new(String::new()),
                ));
            }
            Some(ToolWhat::Duplicates) => {
                let root = self.pane().current_dir();
                self.dups = Some(Dups {
                    scan: DupScan::start(root),
                });
            }
            Some(ToolWhat::BulkRename) => {
                let paths = self.pane().selected_paths();
                if paths.is_empty() {
                    self.toast("Select the files to rename first.");
                } else {
                    self.bulk = Some(Bulk {
                        paths,
                        pattern: "{name}{ext}".to_string(),
                        start: 1,
                        error: None,
                    });
                }
            }
            Some(ToolWhat::Compress) => {
                let paths = self.pane().selected_paths();
                let dir = self.pane().current_dir();
                self.reqs.push(Request::Compress(paths, dir));
            }
            Some(ToolWhat::ConvertToMp3) => {
                let audio: Vec<PathBuf> = self
                    .pane()
                    .selected_paths()
                    .into_iter()
                    .filter(|p| !p.is_dir() && audioconvert::supported(p))
                    .collect();
                if audio.is_empty() {
                    self.toast("Mark the m4a files to convert first.");
                } else {
                    self.reqs.push(Request::ConvertToMp3(audio));
                }
            }
            Some(ToolWhat::ResizeImage) => {
                let pictures: Vec<PathBuf> = self
                    .pane()
                    .selected_paths()
                    .into_iter()
                    .filter(|p| !p.is_dir() && imageresize::supported(p))
                    .collect();
                if pictures.is_empty() {
                    self.toast("Mark the pictures to resize first.");
                } else {
                    self.reqs.push(Request::Resize(pictures));
                }
            }
            Some(ToolWhat::CropImage) => {
                self.crop_pictures();
            }
            Some(ToolWhat::RotateCW) => {
                self.rotate_images(imagerotate::Turn::Clockwise);
            }
            Some(ToolWhat::RotateCCW) => {
                self.rotate_images(imagerotate::Turn::AntiClockwise);
            }
            Some(ToolWhat::JoinImagesH) => {
                self.join_images(imagejoin::Direction::Horizontal);
            }
            Some(ToolWhat::JoinImagesV) => {
                self.join_images(imagejoin::Direction::Vertical);
            }
            None => {}
        }
    }

    /// The *Crop Image* row, from the side panel, the app menu and the folder's
    /// menu alike: the marked pictures, handed to the crop window.
    fn crop_pictures(&mut self) {
        let pictures: Vec<PathBuf> = self
            .pane()
            .selected_paths()
            .into_iter()
            .filter(|p| !p.is_dir() && imagecrop::supported(p))
            .collect();
        if pictures.is_empty() {
            self.toast("Mark the pictures to crop first.");
        } else {
            self.reqs.push(Request::CropImages(pictures));
        }
    }

    /// The *Rotate Image (CW)* / *Rotate Image (CCW)* rows, from the side
    /// panel, the app menu and the folder's menu alike: every marked picture,
    /// turned a quarter turn in the direction the row names.
    fn rotate_images(&mut self, turn: imagerotate::Turn) {
        let pictures: Vec<PathBuf> = self
            .pane()
            .selected_paths()
            .into_iter()
            .filter(|p| !p.is_dir() && imagerotate::supported(p))
            .collect();
        if pictures.is_empty() {
            self.toast("Mark the pictures to turn first.");
        } else {
            self.reqs.push(Request::RotateImages(pictures, turn));
        }
    }

    /// The *Join Images (H)* / *Join Images (V)* rows, from the side panel, the
    /// app menu and the folder's menu alike: the marked pictures and the
    /// direction, or a toast saying why there are too few.
    fn join_images(&mut self, dir: imagejoin::Direction) {
        let pictures: Vec<PathBuf> = self
            .pane()
            .selected_paths()
            .into_iter()
            .filter(|p| !p.is_dir() && imagejoin::supported(p))
            .collect();
        if pictures.len() < imagejoin::MIN_PICTURES {
            self.toast("Mark at least two pictures to join them.");
        } else {
            self.reqs.push(Request::JoinImages(pictures, dir));
        }
    }

    // -----------------------------------------------------------------------
    // The file dialog (`--pick`)
    // -----------------------------------------------------------------------

    /// Narrow the panes to the types the dialog was asked for. Called once at
    /// startup and again when the filter row changes: the listing is built in
    /// `Pane::refilter`, so a new filter has to say so or the bar and the list
    /// would disagree about what the dialog is asking for.
    pub(crate) fn pick_apply(&mut self) {
        let Some(pick) = self.pick.as_ref() else {
            return;
        };
        let patterns = pick.patterns();
        for tab in self.tabs.iter_mut() {
            for pane in tab.panes.iter_mut() {
                pane.pick_keep = patterns.clone();
                pane.sel.clear();
                pane.cursor = 0;
                pane.refilter();
            }
        }
    }

    /// The dialog's footer: what is being asked for, the filter rows, the save
    /// dialog's name field, and the two buttons that end the wait.
    fn pick_bar(&mut self, ctx: &egui::Context) {
        // Everything the answer is worked out from is read before the panel
        // borrows the picker mutably: the marks, the file under the cursor and
        // the folder on screen.
        let here = self.pane().current_dir();
        let marked = self.pane().selected_paths();
        let cursor = self
            .pane()
            .display_entries()
            .get(self.pane().cursor)
            .filter(|e| !e.is_dir)
            .map(|e| e.path.clone());
        let mut chosen: Option<Vec<PathBuf>> = None;
        let mut cancelled = false;
        let mut refilter = false;
        // A save dialog follows the marked file: marking one puts its name in
        // the field, until the person types a name of their own. That is what
        // every other save dialog does, and it is why the field cannot be the
        // only way to name the file.
        if let Some(p) = self.pick.as_mut() {
            if p.mode == pick::Mode::Save && !p.folder && !p.name_touched && marked.len() == 1 {
                if let Some(name) = marked[0].file_name() {
                    p.name = name.to_string_lossy().to_string();
                }
            }
        }
        let answer = self
            .pick
            .as_ref()
            .and_then(|p| pick::candidate(p, &here, &marked, cursor.as_ref()));
        egui::TopBottomPanel::bottom("pick")
            .exact_height(52.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::toolbar_bg())
                    .inner_margin(Margin::symmetric(10, 8)),
            )
            .show(ctx, |ui| {
                let Some(pick) = self.pick.as_mut() else {
                    return;
                };
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        egui::RichText::new(pick.title.clone())
                            .size(12.5)
                            .color(theme::text_dim()),
                    );
                    // The filter rows: a dropdown when there is more than one, a
                    // word when there is exactly one, nothing when the program
                    // that asked named no type at all.
                    let labels = pick.filter_labels();
                    if labels.len() > 1 {
                        let mut active = pick.active.min(labels.len() - 1);
                        egui::ComboBox::from_id_salt("pick-filter")
                            .selected_text(labels[active].clone())
                            .width(190.0)
                            .show_ui(ui, |ui| {
                                for (i, label) in labels.iter().enumerate() {
                                    if ui.selectable_label(active == i, label).clicked() {
                                        active = i;
                                    }
                                }
                            });
                        if active != pick.active {
                            pick.active = active;
                            refilter = true;
                        }
                    } else if let Some(label) = labels.first() {
                        ui.label(
                            egui::RichText::new(label.clone())
                                .size(12.0)
                                .color(theme::text_faint()),
                        );
                    }
                    // What the button will answer with, one line at the bar's
                    // right end. In a save dialog the field already says the
                    // name, so the hint names the folder it goes into; in an
                    // open dialog it names the file, or how many are marked.
                    let mut hint: Option<String> = answer.as_ref().map(|paths| {
                        if pick.mode == pick::Mode::Save {
                            here.display().to_string()
                        } else if paths.len() > 1 {
                            format!("{} files", paths.len())
                        } else {
                            paths[0]
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| paths[0].display().to_string())
                        }
                    });
                    // The field is sized against the buttons and the hint, so
                    // the hint is measured first. It keeps to a third of the
                    // bar and never so much that the field drops below its own
                    // floor; a path too long for that is elided, not clipped.
                    let avail = ui.available_width();
                    let hint_font = egui::FontId::proportional(11.5);
                    let hint_w = if let Some(words) = hint.as_ref() {
                        let cap = (avail * 0.35)
                            .min(avail - pick::PICK_BUTTONS_W - 16.0 - pick::PICK_FIELD_MIN);
                        if cap < 24.0 {
                            hint = None;
                            0.0
                        } else {
                            let elided = theme::elide_name(ui, words, cap, hint_font.clone());
                            let w = ui
                                .fonts_mut(|f| {
                                    f.layout_no_wrap(
                                        elided.clone(),
                                        hint_font.clone(),
                                        theme::text_faint(),
                                    )
                                })
                                .size()
                                .x;
                            hint = Some(elided);
                            w
                        }
                    } else {
                        0.0
                    };
                    // The save dialog's name field. Typing in it is what makes
                    // the marking of a file stop rewriting the name.
                    if pick.mode == pick::Mode::Save && !pick.folder {
                        let room = pick::name_field_width(avail, hint_w, hint.is_some());
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut pick.name)
                                .desired_width(room)
                                .hint_text("Name")
                                .background_color(theme::view_bg())
                                .text_color(theme::text())
                                .font(egui::FontId::proportional(13.0)),
                        );
                        if field.changed() {
                            pick.name_touched = true;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let accept_label = pick.accept.clone();
                        if ui
                            .add_enabled(
                                answer.is_some(),
                                egui::Button::new(
                                    egui::RichText::new(accept_label).size(13.0),
                                )
                                .fill(theme::action_fill())
                                .min_size(Vec2::new(96.0, 28.0)),
                            )
                            .clicked()
                        {
                            chosen = answer.clone();
                        }
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("Cancel").size(13.0))
                                    .fill(theme::header_bg())
                                    .min_size(Vec2::new(88.0, 28.0)),
                            )
                            .clicked()
                        {
                            cancelled = true;
                        }
                        if let Some(words) = &hint {
                            ui.label(
                                egui::RichText::new(words)
                                    .size(11.5)
                                    .color(theme::text_faint()),
                            );
                        }
                    });
                });
            });
        if refilter {
            self.pick_apply();
        }
        if let Some(paths) = chosen {
            Self::pick_finish(Some(paths));
        }
        if cancelled {
            Self::pick_finish(None);
        }
    }

    /// End the dialog: the paths go to stdout, one per line, and the process
    /// leaves. 0 says something was chosen, 1 says the dialog was put away —
    /// the two answers the portal backend, and a shell script, both read.
    fn pick_finish(paths: Option<Vec<PathBuf>>) -> ! {
        use std::io::Write;
        let status = match paths {
            Some(list) if !list.is_empty() => {
                let out = std::io::stdout();
                let mut lock = out.lock();
                for path in &list {
                    let _ = writeln!(lock, "{}", path.display());
                }
                let _ = lock.flush();
                0
            }
            _ => 1,
        };
        std::process::exit(status);
    }

    /// The answer a double click or Enter gives, in either mode.
    fn pick_accept_here(&mut self) -> bool {
        let here = self.pane().current_dir();
        let marked = self.pane().selected_paths();
        let cursor = self
            .pane()
            .display_entries()
            .get(self.pane().cursor)
            .filter(|e| !e.is_dir)
            .map(|e| e.path.clone());
        let answer = self
            .pick
            .as_ref()
            .and_then(|p| pick::candidate(p, &here, &marked, cursor.as_ref()));
        match answer {
            Some(paths) => Self::pick_finish(Some(paths)),
            None => false,
        }
    }

    /// One file answered: printed and the process leaves. In a save dialog the
    /// file's own name goes into the field first, so a double click on a file
    /// saves over it rather than to whatever name was there.
    fn pick_file(&mut self, path: PathBuf) {
        let here = self.pane().current_dir();
        let Some(pick) = self.pick.as_ref() else {
            return;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let mode = pick.mode;
        let allowed = pick::may_answer(pick, &path, &here);
        let refusal = pick.refusal(&name);
        if mode == pick::Mode::Save {
            if let Some(p) = self.pick.as_mut() {
                p.name = name.clone();
                p.name_touched = true;
            }
            Self::pick_finish(pick::save_target(&here, &name).map(|path| vec![path]));
        }
        if !allowed {
            self.toast(&refusal);
            return;
        }
        Self::pick_finish(Some(vec![path]));
    }

    /// The keys a dialog answers. Everything this window otherwise binds —
    /// Delete, F2, F10, the tab keys, paste — has no meaning in an answer, so
    /// the file window's whole key map is out of reach while one is up.
    fn pick_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();
        let (mut down, mut page) = (0i32, 0i32);
        let mut jump: Option<bool> = None;
        let mut accept = false;
        let mut cancel = false;
        let (mut up_one, mut back) = (false, false);
        ctx.input_mut(|i| {
            use egui::Key;
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                cancel = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                accept = true;
            }
            // While the name field has the keyboard, the arrows belong to the
            // text, not to the list.
            if typing {
                return;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                down += 1;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                down -= 1;
            }
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                page += 1;
            }
            if i.consume_key(Modifiers::NONE, Key::PageUp) {
                page -= 1;
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                jump = Some(true);
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                jump = Some(false);
            }
            if i.consume_key(Modifiers::ALT, Key::ArrowUp) {
                up_one = true;
            }
            if i.consume_key(Modifiers::ALT, Key::ArrowLeft) {
                back = true;
            }
        });
        if cancel {
            Self::pick_finish(None);
        }
        if accept {
            // A folder request answers with the folder on screen when nothing is
            // marked, so Enter is never a dead key.
            self.pick_accept_here();
        }
        for _ in 0..down.abs() {
            self.move_cursor(if down > 0 { 1 } else { -1 });
        }
        for _ in 0..page.abs() {
            self.pane_mut().page_cursor(if page > 0 { 1 } else { -1 });
        }
        if let Some(first) = jump {
            self.pane_mut().jump_cursor(first);
        }
        if up_one {
            self.pane_mut().go_up();
        }
        if back {
            self.pane_mut().go_back();
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .exact_height(28.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::toolbar_bg())
                    .inner_margin(Margin::symmetric(10, 3)),
            )
            .show(ctx, |ui| {
                // The bar's own right-click menu. The original has exactly one
                // entry there: `Show zoom slider` (`FUN_001ec540` @0x1ec540 reads
                // the `GeneralSettings` key `ShowZoomSlider`, writes it back and
                // calls the two setters that show or hide the slider widgets).
                let strip = ui.max_rect();
                let bar = ui.interact(
                    strip,
                    egui::Id::new("status_bar_menu"),
                    egui::Sense::click(),
                );
                bar.context_menu(|ui| {
                    ui.set_min_width(196.0);
                    let mut on = self.config.show_zoom_slider;
                    if ui.checkbox(&mut on, "Show zoom slider").changed() {
                        self.config.show_zoom_slider = on;
                        self.config_dirty = true;
                    }
                });
                ui.horizontal_centered(|ui| {
                    let pane = self.pane();
                    let sel_count = pane.sel.len();
                    let shown = pane.display_entries();
                    let mut text = if pane.search.is_some() {
                        let s = pane.search.as_ref().unwrap();
                        if s.pictures_below {
                            // The wall's own walk: "found" would say a search
                            // was typed when nothing was.
                            if !s.done {
                                format!("Looking below… {} pictures so far", shown.len())
                            } else {
                                format!(
                                    "{} picture{} below",
                                    shown.len(),
                                    if shown.len() == 1 { "" } else { "s" }
                                )
                            }
                        } else if !s.done {
                            format!("Searching… {} items found", shown.len())
                        } else {
                            format!(
                                "{} item{} found",
                                shown.len(),
                                if shown.len() == 1 { "" } else { "s" }
                            )
                        }
                    } else if pane.is_trash() {
                        format!(
                            "{} item{} in Trash",
                            shown.len(),
                            if shown.len() == 1 { "" } else { "s" }
                        )
                    } else {
                        let folders = shown.iter().filter(|e| e.is_dir).count();
                        let files = shown.len() - folders;
                        let total: u64 =
                            shown.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                        status_counts(folders, files, total)
                    };
                    if sel_count > 0 {
                        let folders = pane
                            .sel
                            .iter()
                            .filter_map(|i| shown.get(*i))
                            .filter(|e| e.is_dir)
                            .count();
                        let files = sel_count - folders;
                        let bytes: u64 = pane
                            .sel
                            .iter()
                            .filter_map(|i| shown.get(*i))
                            .filter(|e| !e.is_dir)
                            .map(|e| e.size)
                            .sum();
                        text = status_selection(folders, files, bytes);
                    }
                    ui.label(egui::RichText::new(text).size(11.5).color(theme::text_dim()));

                    let mut zoom_value = self.pane().zoom_level() as f32;
                    let icon = self.pane().icon_size() as u32;
                    let mut zoom_changed = false;
                    // In the gallery the same − slider + strip changes the
                    // thumbnail size instead, over the browser's 50..400 px range.
                    let pictures = self.pane().pictures;
                    let mut thumb_value = self.pane().thumb_px;

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pictures {
                            if small_button(ui, "+").on_hover_text("Bigger thumbnails").clicked() {
                                self.pane_mut().thumb_by(25.0);
                                self.sync_zoom_config();
                            }
                            let slider =
                                theme::strip_slider(ui, &mut thumb_value, 50.0..=400.0, 110.0);
                            if slider.changed() {
                                let px = gallery::clamp_thumb(thumb_value);
                                self.pane_mut().thumb_px = px;
                                self.sync_zoom_config();
                            }
                            if small_button(ui, "−").on_hover_text("Smaller thumbnails").clicked() {
                                self.pane_mut().thumb_by(-25.0);
                                self.sync_zoom_config();
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} px",
                                    self.pane().thumb_px.round() as u32
                                ))
                                .size(11.0)
                                .color(theme::text_faint()),
                            );
                            ui.add_space(14.0);
                            if let Some((f, t)) = fsutil::free_space(&self.pane().current_dir()) {
                                if t > 0 {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} free",
                                            fsutil::format_size(f)
                                        ))
                                        .size(11.0)
                                        .color(theme::text_faint()),
                                    )
                                    .on_hover_text(format!(
                                        "{} free out of {} ({}% used)",
                                        fsutil::format_size(f),
                                        fsutil::format_size(t),
                                        fsutil::used_percent(f, t)
                                    ));
                                }
                            }
                            return;
                        }
                        // `GeneralSettings` `ShowZoomSlider`: the original's
                        // status-bar slider is optional (`FUN_001ec540` @0x1ec540
                        // shows or hides it from the bar's own context menu). When
                        // it is off, only the size readout stays — the same `NN px`
                        // label the slider's tip carries.
                        if self.config.show_zoom_slider {
                            if small_button(ui, "+").on_hover_text("Zoom in").clicked() {
                                self.pane_mut().view_zoom_by(1);
                                zoom_changed = true;
                            }
                            let slider = theme::strip_slider(
                                ui,
                                &mut zoom_value,
                                0.0..=theme::MAX_ZOOM as f32,
                                110.0,
                            );
                            if slider.changed() {
                                let z = zoom_value.round() as u8;
                                self.pane_mut().set_zoom_level(z);
                                zoom_changed = true;
                            }
                            if small_button(ui, "−").on_hover_text("Zoom out").clicked() {
                                self.pane_mut().view_zoom_by(-1);
                                zoom_changed = true;
                            }
                        }
                        ui.label(
                            egui::RichText::new(format!("{} px", icon))
                                .size(11.0)
                                .color(theme::text_faint()),
                        );
                        ui.add_space(14.0);
                        if let Some((f, t)) = fsutil::free_space(&self.pane().current_dir()) {
                            // `FUN_001e6a00` @0x1e6a00 draws the free-disk-space
                            // button: its text is `%1 free` (KIO::convertSize of
                            // the free bytes) and the whole sentence `%1 free out
                            // of %2 (%3% used)` is only the tooltip. The widget is
                            // hidden when the volume does not report a size, so a
                            // zero total shows nothing at all.
                            if t > 0 {
                                let pct = fsutil::used_percent(f, t);
                                // The same function also drives a `KCapacityBar`
                                // next to the button, filled to that same rounded
                                // used share. Both are one control here, and it
                                // presses: the original's full tooltip promises
                                // "Press to manage disk space usage." (0x237458),
                                // which this build can keep by opening its own
                                // usage window instead of launching Filelight.
                                let (bar, bar_resp) = ui.allocate_exact_size(
                                    Vec2::new(34.0, 6.0),
                                    Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    bar,
                                    CornerRadius::same(2),
                                    theme::c(48, 53, 58),
                                );
                                let filled = (bar.width() * (pct as f32 / 100.0)).max(0.0);
                                if filled > 0.5 {
                                    let fill = Rect::from_min_size(
                                        bar.min,
                                        Vec2::new(filled, bar.height()),
                                    );
                                    ui.painter().rect_filled(
                                        fill,
                                        CornerRadius::same(2),
                                        theme::accent(),
                                    );
                                }
                                let tip = format!(
                                    "{} free out of {} ({}% used)\nPress to manage disk space usage.",
                                    fsutil::format_size(f),
                                    fsutil::format_size(t),
                                    pct
                                );
                                let label = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "{} free",
                                            fsutil::format_size(f)
                                        ))
                                        .size(11.0)
                                        .color(theme::text_faint()),
                                    )
                                    .sense(Sense::click()),
                                );
                                let hovered = bar_resp.hovered() || label.hovered();
                                if hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let bar_resp = bar_resp.on_hover_text(tip.clone());
                                let label = label.on_hover_text(tip);
                                if bar_resp.clicked() || label.clicked() {
                                    self.reqs.push(Request::SpaceUsage(
                                        self.pane().current_dir(),
                                    ));
                                }
                            }
                        }
                    });
                    if zoom_changed {
                        self.sync_zoom_config();
                    }
                });
            });
    }

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::view_bg()))
            .show(ctx, |ui| {
                if !self.split || self.tabs[self.active_tab].panes.len() < 2 {
                    let mut reqs = std::mem::take(&mut self.reqs);
                    let tab = &mut self.tabs[self.active_tab];
                    let mut vctx = ViewCtx {
                        thumbs: &mut self.thumbs,
                        folderinfo: &mut self.folderinfo,
                        folder_info: self.config.folder_info,
                        clipboard: &self.clipboard,
                        reqs: &mut reqs,
                        split: self.split,
                        active: true,
                        show_location_bar: self.split,
                        other_dir: None,
                        new_docs: crate::docs::enabled(&self.config),
                        pick: self.pick.is_some(),
                    };
                    tab.panes[0].ui(ui, &mut vctx);
                    tab.active = 0;
                    self.reqs = reqs;
                    return;
                }
                let rect = ui.available_rect_before_wrap();
                let mid = rect.left() + rect.width() * self.split_frac;
                let left_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new((mid - 3.0).max(rect.left() + 80.0), rect.bottom()),
                );
                let right_rect = Rect::from_min_max(
                    Pos2::new((mid + 3.0).min(rect.right() - 80.0), rect.top()),
                    rect.max,
                );
                let divider = Rect::from_min_max(
                    Pos2::new(left_rect.right(), rect.top()),
                    Pos2::new(right_rect.left(), rect.bottom()),
                );
                ui.painter().rect_filled(divider, 0.0, theme::border());
                let drag = ui.interact(divider, Id::new("split_divider"), Sense::drag());
                if drag.dragged() {
                    if let Some(pos) = drag.interact_pointer_pos() {
                        let frac = ((pos.x - rect.left()) / rect.width()).clamp(0.2, 0.8);
                        self.split_frac = frac;
                    }
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }

                let pressed = ui.input(|i| i.pointer.any_pressed());
                let pointer = ui.input(|i| i.pointer.interact_pos());
                let mut clicked_side: Option<usize> = None;
                let active = self.tabs[self.active_tab].active;
                let mut reqs = std::mem::take(&mut self.reqs);
                {
                    let tab = &mut self.tabs[self.active_tab];
                    let (first, rest) = tab.panes.split_at_mut(1);
                    let right_dir = rest[0].path.clone();
                    let left_dir = first[0].path.clone();
                    let mut vctx0 = ViewCtx {
                        thumbs: &mut self.thumbs,
                        folderinfo: &mut self.folderinfo,
                        folder_info: self.config.folder_info,
                        clipboard: &self.clipboard,
                        reqs: &mut reqs,
                        split: true,
                        active: active == 0,
                        show_location_bar: true,
                        other_dir: Some(right_dir),
                        new_docs: crate::docs::enabled(&self.config),
                        pick: self.pick.is_some(),
                    };
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("pane", first[0].id))
                            .max_rect(left_rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    child.set_clip_rect(left_rect);
                    first[0].ui(&mut child, &mut vctx0);

                    let mut vctx1 = ViewCtx {
                        thumbs: &mut self.thumbs,
                        folderinfo: &mut self.folderinfo,
                        folder_info: self.config.folder_info,
                        clipboard: &self.clipboard,
                        reqs: &mut reqs,
                        split: true,
                        active: active == 1,
                        show_location_bar: true,
                        other_dir: Some(left_dir),
                        new_docs: crate::docs::enabled(&self.config),
                        pick: self.pick.is_some(),
                    };
                    let mut child2 = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("pane", rest[0].id))
                            .max_rect(right_rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    child2.set_clip_rect(right_rect);
                    rest[0].ui(&mut child2, &mut vctx1);

                    if pressed {
                        if let Some(p) = pointer {
                            if left_rect.contains(p) {
                                clicked_side = Some(0);
                            } else if right_rect.contains(p) {
                                clicked_side = Some(1);
                            }
                        }
                    }
                }
                if let Some(side) = clicked_side {
                    self.tabs[self.active_tab].active = side;
                }
                self.reqs = reqs;
            });
    }

    // -----------------------------------------------------------------------
    // Requests
    // -----------------------------------------------------------------------

    fn handle_requests(&mut self, ctx: &egui::Context) {
        let reqs = std::mem::take(&mut self.reqs);
        for req in reqs {
            match req {
                Request::Navigate(path) => {
                    let p = if path.as_os_str() == TRASH_URI {
                        PathBuf::from(TRASH_URI)
                    } else {
                        path
                    };
                    self.pane_mut().navigate(p);
                }
                Request::NavigateOther(path) => {
                    let other = self.active_pane_index();
                    let _ = other;
                    let tab = &mut self.tabs[self.active_tab];
                    if tab.panes.len() > 1 {
                        let idx = 1 - tab.active;
                        tab.panes[idx].navigate(path);
                    }
                }
                Request::OpenInNewTab(path) => self.new_tab_public(path),
                Request::OpenInSplit(path) => {
                    self.ensure_split();
                    let tab = &mut self.tabs[self.active_tab];
                    if tab.panes.len() > 1 {
                        let idx = 1 - tab.active;
                        tab.panes[idx].navigate(path);
                    }
                }
                Request::AddBookmark(name, path) => {
                    // Offer the editor rather than adding silently, so the row
                    // can be given a name the person recognises.
                    let already = self.config.bookmarks.iter().any(|b| b.path == path);
                    self.open_shortcut_editor(None, path);
                    if let Some(edit) = self.shortcut_edit.as_mut() {
                        edit.name = name;
                        if already {
                            edit.error = Some("This folder is already pinned.".to_string());
                        }
                    }
                }
                Request::RemoveBookmark(path) => {
                    self.config.bookmarks.retain(|b| b.path != path);
                    self.config_dirty = true;
                }
                Request::Properties(paths) => {
                    let folder_size = paths
                        .first()
                        .and_then(|p| self.folder_sizes.get(p).copied());
                    self.props = Some(Props {
                        paths,
                        checksum: None,
                        busy: false,
                        rx: None,
                        folder_size,
                    });
                }
                Request::Trash(paths) => self.ask_or_trash(paths),
                Request::EmptyTrash => self.ask_or_empty_trash(),
                Request::ForgetSettings => {
                    // Every choice back to its factory default, extra tabs
                    // forgotten, and the file written at once so the next start
                    // is a plain window. The folder being shown stays open: the
                    // person asked to forget their settings, not where they were.
                    let dir = self.pane().current_dir();
                    self.config = Config::default();
                    self.places_visible = true;
                    self.info_panel = false;
                    self.unsplit();
                    apply_defaults(self.pane_mut());
                    self.tabs.truncate(1);
                    self.active_tab = 0;
                    self.split_frac = 0.5;
                    self.pane_mut().load(dir);
                    self.persist(Some(ctx));
                    // The palette and its shading are settings too, and they live
                    // in the theme rather than in `config` while the window runs,
                    // so forgetting them has to put the theme back as well.
                    crate::theme::set_light(self.config.light);
                    crate::theme::set_shade(self.config.shade);
                    crate::theme::apply_style(ctx);
                    self.toast("Settings are back to their defaults; this window stays open.");
                }
                Request::Restore(paths) => {
                    let mut ok = 0;
                    let mut errors = Vec::new();
                    for p in &paths {
                        let entry = fsutil::list_trash().into_iter().find(|e| &e.path == p);
                        match entry {
                            Some(e) => {
                                if let Err(err) = fsutil::restore_trash_entry(&e) {
                                    errors.push(err);
                                } else {
                                    ok += 1;
                                }
                            }
                            None => errors
                                .push(format!("{} is no longer in the Trash", p.display())),
                        }
                    }
                    if errors.is_empty() {
                        self.toast(&format!(
                            "Restored {} item{}",
                            ok,
                            if ok == 1 { "" } else { "s" }
                        ));
                    } else {
                        self.toast(&errors.join("; "));
                    }
                    self.pane_mut().reload();
                }
                Request::DeletePermanent(paths) => self.ask_or_delete(paths),
                Request::BulkRename(paths) => {
                    self.bulk = Some(Bulk {
                        paths,
                        pattern: "{name}{ext}".to_string(),
                        start: 1,
                        error: None,
                    });
                }
                Request::QuickLook(path) => {
                    let entry = fsutil::Entry::from_path(&path);
                    let content = if entry.is_text() {
                        search::read_text_preview(&path, 200_000)
                    } else {
                        None
                    };
                    self.quick = Some(Quick { path, text: content });
                }
                // The active directory's own menu: *Create New → Folder* and
                // *Create New → Text File*. No window: the thing is made at once
                // under a free name and its name opens for editing in place, so
                // the menu row is the whole of the asking.
                Request::NewItem(kind, dir) => {
                    self.make_new(kind, &dir);
                }
                Request::Rename(path, new_name) => {
                    let target = path.with_file_name(&new_name);
                    if target.exists() {
                        self.toast("An item with that name already exists.");
                    } else {
                        match std::fs::rename(&path, &target) {
                            Ok(()) => {
                                // The name now holds other bytes: drop what was
                                // remembered for both spellings.
                                self.thumbs.forget(&path);
                                self.thumbs.forget(&target);
                                self.pane_mut().reload();
                                // The click cycle belongs to the *item*, and the
                                // item's path just changed: a cycle still keyed by
                                // the old path would start again at the mark, so
                                // the click that should have let go of the marking
                                // opened the field a second time instead.
                                if let Some((p, stage)) = self.pane().click_cycle.clone() {
                                    if p == path {
                                        self.pane_mut().click_cycle =
                                            Some((target.clone(), stage));
                                    }
                                }
                                if let Some(idx) =
                                    self.pane().entries.iter().position(|e| e.path == target)
                                {
                                    self.pane_mut().select_single(idx);
                                    self.pane_mut().scroll_to = Some(idx);
                                }
                            }
                            Err(e) => self.toast(&format!("Could not rename: {}", e)),
                        }
                    }
                }
                Request::OpenTerminal(dir) => fsutil::open_terminal(&dir),
                Request::CopyToOther(cut) => {
                    // Added feature: the original's *Copy to Other View* /
                    // *Move to Other View* (`copyToInactiveSplitView`,
                    // `moveToInactiveSplitView`), which this build used to stub
                    // out. The destination is the folder the other view shows.
                    let mode = if cut {
                        copymove::Mode::Move
                    } else {
                        copymove::Mode::Copy
                    };
                    self.copy_to_other(mode);
                }
                Request::CopyToChosen { mode, paths, dest } => {
                    self.copy_into(mode, paths, dest);
                }
                Request::OpenCopyChooser(mode) => {
                    let paths = self.pane().selected_paths();
                    let start = self.pane().current_dir();
                    if paths.is_empty() {
                        self.toast(&format!("Mark the items to {} first.", mode.lower()));
                    } else {
                        self.copy_chooser = Some(copymove::Chooser::new(mode, paths, start));
                    }
                }
                Request::Duplicate(paths) => {
                    for src in &paths {
                        let stem = src
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "item".to_string());
                        let ext = src
                            .extension()
                            .map(|s| format!(".{}", s.to_string_lossy()))
                            .unwrap_or_default();
                        let mut n = 1;
                        let mut target = src.with_file_name(format!("{} copy{}", stem, ext));
                        while target.exists() {
                            target = src.with_file_name(format!("{} copy {}{}", stem, n, ext));
                            n += 1;
                        }
                        let res = if src.is_dir() {
                            copy_dir(src, &target)
                        } else {
                            std::fs::copy(src, &target)
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        };
                        if let Err(e) = res {
                            self.toast(&format!("Could not duplicate: {}", e));
                        }
                    }
                    self.pane_mut().reload();
                }
                Request::FolderSize(paths) => {
                    // `ContentDisplaySettings::RecursiveDirectorySizeLimit`:
                    // "Show size of contents, up to N folders", factory 10.
                    let depth = self.config.size_limit.clamp(
                        search::SIZE_LIMIT_MIN,
                        search::SIZE_LIMIT_MAX,
                    );
                    for p in paths {
                        let tx = self.size_tx.clone();
                        std::thread::spawn(move || {
                            let size = search::dir_size_limited(&p, Some(depth));
                            let _ = tx.send((p, size));
                        });
                    }
                    self.toast("Calculating folder size…");
                }
                Request::FolderColor(paths, rgb) => {
                    let mut changed = 0usize;
                    let mut failure: Option<String> = None;
                    for p in &paths {
                        match foldercolor::write(p, rgb) {
                            Ok(()) => {
                                changed += 1;
                                for tab in &mut self.tabs {
                                    for pane in &mut tab.panes {
                                        for entry in pane.entries.iter_mut() {
                                            if entry.path == *p {
                                                entry.tint = rgb;
                                            }
                                        }
                                    }
                                }
                            }
                            Err(e) => failure = Some(e),
                        }
                    }
                    if let Some(e) = failure {
                        self.toast(&e);
                    } else if changed == 1 {
                        let what = match rgb.and_then(foldercolor::name_of) {
                            Some(name) => format!("Folder colour: {}", name),
                            None => "Folder colour: normal".to_string(),
                        };
                        self.toast(&what);
                    } else if changed > 1 {
                        let what = match (rgb.and_then(foldercolor::name_of), paths.len()) {
                            (Some(name), n) => format!("{} folders are now {}", n, name),
                            (None, n) => format!("{} folders are back to normal", n),
                        };
                        self.toast(&what);
                    }
                }
                Request::OpenPath(path) => {
                    // In a dialog the same press is the answer: a folder still
                    // walks (the listing is how the person gets anywhere), a
                    // file ends the wait.
                    if path.is_dir() {
                        self.pane_mut().navigate(path);
                    } else if self.pick.is_some() {
                        self.pick_file(path);
                    } else {
                        fsutil::open_with_default(&path);
                    }
                }
                Request::OpenWith {
                    id,
                    paths,
                    remember,
                } => {
                    match crate::apps::find(&id) {
                        Some(app) => {
                            if let Err(e) = crate::apps::launch(&app, &paths) {
                                self.toast(&e);
                            } else {
                                let what = if paths.len() == 1 {
                                    format!("Opened in {}", app.name)
                                } else {
                                    format!("{} items opened in {}", paths.len(), app.name)
                                };
                                self.toast(&what);
                            }
                            // The tick box in the chooser: the same file the
                            // desktop itself reads, so the first row of the menu
                            // names this program from now on.
                            if let Some(mime) = remember {
                                match crate::apps::remember(&mime, &id) {
                                    Ok(_) => self.toast(&format!(
                                        "{} now opens {}",
                                        app.name, mime
                                    )),
                                    Err(e) => self.toast(&format!(
                                        "Could not remember that choice: {}",
                                        e
                                    )),
                                }
                            }
                        }
                        None => self.toast("That program is no longer installed."),
                    }
                }
                Request::OpenWithChoose(paths) => {
                    if !paths.is_empty() {
                        let mime = crate::apps::mime_of_selection(&paths);
                        // The list starts on the desktop's own preferred program
                        // for this type, the one the menu's first row names, so
                        // the chooser opens where the person expects; with no
                        // preference the first row is the first program that
                        // claims the type.
                        let wanted = crate::apps::default_for(&mime);
                        let chosen = wanted
                            .and_then(|id| crate::apps::chooser(&mime).iter().position(|a| a.id == id))
                            .unwrap_or(0);
                        self.open_with = Some(OpenWith {
                            mime,
                            paths,
                            filter: String::new(),
                            remember: false,
                            chosen,
                            focus: false,
                        });
                    }
                }
                Request::SpaceUsage(dir) => {
                    // One window at a time: asking again for the folder already
                    // on show keeps the walk that is running rather than
                    // starting a second one.
                    let already = self
                        .space
                        .as_ref()
                        .map(|s| s.root == dir && s.scanning)
                        .unwrap_or(false);
                    if !already {
                        self.space = Some(space::Space::start(dir));
                    }
                }
                Request::Compress(paths, dir) => {
                    // Real paths, so the folder the archive lands in can be
                    // named in the window and `zip` can be run there — a pane
                    // started with `--dir testdata` has no parent to speak of.
                    let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
                    let paths: Vec<PathBuf> = paths
                        .into_iter()
                        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
                        .collect();
                    // Nothing marked means "compress this folder". Its archive
                    // belongs beside the folder, not inside it.
                    let folder_itself = paths.is_empty() || (paths.len() == 1 && paths[0] == dir);
                    let (paths, out) = if folder_itself {
                        let parent = dir
                            .parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(|| dir.clone());
                        (vec![dir.clone()], parent)
                    } else {
                        (paths, dir)
                    };
                    self.compress = Some(archive::Compress::new(paths, out));
                }
                Request::FindInFiles { root, opts } => {
                    // A new search replaces the old list outright: the window
                    // always shows the answer to the question in its own field.
                    let mut win = findtext::FindText::start(root, opts);
                    win.poll();
                    self.findtext = Some(win);
                }
                Request::Extract(path) => {
                    let path = std::fs::canonicalize(&path).unwrap_or(path);
                    self.extract = Some(archive::Extract::new(path));
                }
                Request::Resize(paths) => {
                    // Real paths, so the new file's name can be worked out
                    // beside the picture even when the window was started with
                    // a short address.
                    let paths: Vec<PathBuf> = paths
                        .into_iter()
                        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
                        .collect();
                    if paths.is_empty() {
                        self.toast("Mark the pictures to resize first.");
                    } else {
                        self.resize = Some(imageresize::Resize::new(paths));
                    }
                }
                Request::CropImages(paths) => {
                    // Real paths, so the crop lands beside its source even when
                    // the window was started with a short address.
                    let paths: Vec<PathBuf> = paths
                        .into_iter()
                        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
                        .collect();
                    if paths.is_empty() {
                        self.toast("Mark the pictures to crop first.");
                    } else {
                        self.crop = Some(imagecrop::Crop::new(paths));
                    }
                }
                Request::RotateImages(paths, turn) => {
                    // Real paths, so each copy lands beside its own source even
                    // when the window was started with a short address.
                    let paths: Vec<PathBuf> = paths
                        .into_iter()
                        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
                        .collect();
                    if paths.is_empty() {
                        self.toast("Mark the pictures to turn first.");
                    } else {
                        // A turn has nothing to ask about and writes one file
                        // per picture, so it finishes here rather than opening a
                        // window: press the row, the copies appear.
                        let outcome = imagerotate::rotate_all(&paths, turn);
                        let first = outcome
                            .written
                            .first()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().to_string());
                        if let Some(name) = first {
                            self.pane_mut().reload();
                            self.pane_mut().pending_select = Some(name);
                            self.pane_mut().apply_pending_select();
                        }
                        let message = outcome.message(turn);
                        self.toast(&message);
                    }
                }
                Request::JoinImages(paths, dir) => {
                    // Real paths, so the joined picture lands beside the first
                    // one even when the window was started with a short address.
                    let paths: Vec<PathBuf> = paths
                        .into_iter()
                        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
                        .collect();
                    if paths.len() < imagejoin::MIN_PICTURES {
                        self.toast("Mark at least two pictures to join them.");
                    } else {
                        // One canvas, one write: a batch of forty photographs is
                        // not forty files, so this finishes here rather than on a
                        // worker with a progress window to tend.
                        match imagejoin::join(&paths, dir) {
                            Ok(out) => {
                                let name = out
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                self.pane_mut().reload();
                                self.pane_mut().pending_select = Some(name.clone());
                                self.pane_mut().apply_pending_select();
                                self.toast(&format!(
                                    "{} pictures joined {} into {name}.",
                                    paths.len(),
                                    dir.phrase()
                                ));
                            }
                            Err(why) => self.toast(&why),
                        }
                    }
                }
                Request::ConvertToMp3(paths) => {
                    // Real paths, so each MP3 lands beside its own source even
                    // when the window was started with a short address.
                    let paths: Vec<PathBuf> = paths
                        .into_iter()
                        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
                        .collect();
                    if paths.is_empty() {
                        self.toast("Mark the m4a files to convert first.");
                    } else {
                        self.convert = Some(audioconvert::Convert::new(paths));
                    }
                }
                Request::DragOut(paths) => {
                    // The gesture asks again on every frame the button is held
                    // down and has travelled far enough; only the first ask
                    // becomes the drag, so one press is one hand-over.
                    if self.dragout.is_none() {
                        match dragout::Drag::start(paths) {
                            Ok(drag) => self.dragout = Some(drag),
                            Err(why) => self.toast(&why),
                        }
                    }
                }
                Request::DropInto { paths, dest, copy } => {
                    // Added feature, asked for: an item let go over a folder in
                    // the same view. The ordinary gesture moves it, as the
                    // original does; Ctrl makes a copy. `copy_into` does the
                    // work, so a drop and *Copy To…* cannot drift.
                    let mode = if copy {
                        copymove::Mode::Copy
                    } else {
                        copymove::Mode::Move
                    };
                    let dest = std::fs::canonicalize(&dest).unwrap_or(dest);
                    self.copy_into(mode, paths, dest);
                }
                Request::Reveal(path) => {
                    let parent = path
                        .parent()
                        .map(|p| p.to_path_buf())
                        .unwrap_or_else(fsutil::home_dir);
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let pane = self.pane_mut();
                    pane.pending_select = Some(name);
                    pane.navigate(parent);
                    self.space = None;
                }
                Request::ReopenClosedTab(back) => {
                    let n = back.min(self.closed_tabs.len().saturating_sub(1));
                    if self.closed_tabs.is_empty() {
                        self.toast("No closed tabs to bring back.");
                    } else {
                        let idx = self.closed_tabs.len() - 1 - n;
                        let path = self.closed_tabs.remove(idx);
                        self.new_tab_public(path);
                        self.toast("Tab brought back.");
                    }
                }
                Request::Cut => {
                    let paths = self.pane().selected_paths();
                    if !paths.is_empty() {
                        self.clipboard.paths = paths;
                        self.clipboard.cut = true;
                        // The system clipboard carries them too, so another program can
                        // paste what was copied here (and vice versa, see Paste).
                        match clipboard::publish(&self.clipboard.paths, true) {
                            Ok(()) => self.toast("Cut to clipboard"),
                            Err(e) => self.toast(&format!("Cut here only — {e}")),
                        }
                    }
                }
                Request::Copy => {
                    let paths = self.pane().selected_paths();
                    if !paths.is_empty() {
                        self.clipboard.paths = paths;
                        self.clipboard.cut = false;
                        match clipboard::publish(&self.clipboard.paths, false) {
                            Ok(()) => self.toast("Copied to clipboard"),
                            Err(e) => self.toast(&format!("Copied here only — {e}")),
                        }
                    }
                }
                Request::Paste => {
                    let dest = self.pane().current_dir();
                    // The system clipboard first: that is what makes this a general
                    // capability rather than a private list, so a file copied in Dolphin
                    // (or anywhere else) pastes here. The internal list is the fallback
                    // for a copy this program made while no X clipboard was reachable.
                    let (sys_paths, sys_cut) = clipboard::read();
                    let (sources, cut) = if sys_paths.is_empty() {
                        (self.clipboard.paths.clone(), self.clipboard.cut)
                    } else {
                        (sys_paths, sys_cut)
                    };
                    let mut problems = Vec::new();
                    let mut done = 0;
                    for src in &sources {
                        // The same name a drop would take: the item's own, then
                        // `name 1`, `name 2`… so a paste never overwrites.
                        let target = free_target(&dest, src);
                        let res = if cut {
                            std::fs::rename(src, &target).map_err(|e| e.to_string())
                        } else if src.is_dir() {
                            copy_dir(src, &target)
                        } else {
                            std::fs::copy(src, &target)
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        };
                        match res {
                            Ok(()) => done += 1,
                            Err(e) => problems.push(e),
                        }
                    }
                    if cut {
                        self.clipboard.paths.clear();
                        // The folder the cut items came from has lost them. If
                        // any pane — in this tab, another tab, or the other view
                        // — is still showing that folder, reload it now: it was
                        // reloaded only when the tab was next drawn over, so
                        // switching back showed the old listing until Refresh.
                        let left: Vec<std::path::PathBuf> = sources
                            .iter()
                            .filter_map(|s| s.parent().map(|d| d.to_path_buf()))
                            .collect();
                        reload_panes_showing(&mut self.tabs, &left);
                    }
                    if problems.is_empty() {
                        self.toast(&format!(
                            "{} item{} pasted",
                            done,
                            if done == 1 { "" } else { "s" }
                        ));
                    } else {
                        self.toast(&problems.join("; "));
                    }
                    self.pane_mut().reload();
                }
                Request::BeginRename(idx) => {
                    if let Some(entry) = self.pane().display_entries().get(idx).cloned() {
                        self.pane_mut().rename =
                            Some(state::RenameState::for_name(idx, &entry.name, entry.is_dir));
                    }
                }
                Request::ZoomChanged => {
                    self.sync_zoom_config();
                }
                // The empty space's *View* submenu. The picture view is left by
                // choosing a list view, exactly as the toolbar buttons do, so the
                // two ways of changing the view cannot disagree.
                Request::SetView(mode) => {
                    let pane = self.pane_mut();
                    pane.view = mode;
                    pane.set_pictures(false);
                    self.config.view = mode.index();
                    self.config.pictures = false;
                    self.config_dirty = true;
                }
                // *Sort By* on the empty space. Picking the key in force turns the
                // order round; a new key starts at the direction it was last given.
                Request::SetSort(key) => {
                    let pane = self.pane_mut();
                    let changed = if pane.sort == key {
                        let desc = !pane.asc;
                        pane.set_sort_dir(desc)
                    } else {
                        pane.choose_sort(key)
                    };
                    if changed {
                        self.config.sort_key = self.pane().sort.index();
                        self.config.sort_desc = !self.pane().asc;
                        self.config_dirty = true;
                    }
                }
                Request::OpenViewer(path, play) => {
                    self.open_viewer(&path, play);
                }
                Request::GalleryChanged => {
                    self.config.thumb_px = self.pane().thumb_px;
                    self.config.gallery_names = self.pane().gallery_names;
                    self.config.gallery_dims = self.pane().gallery_dims;
                    self.config.gallery_round = self.pane().gallery_round;
                    self.config.previews = self.pane().previews;
                    self.config_dirty = true;
                }
                Request::Toast(msg) => {
                    if let Some(partner) = msg.strip_prefix("__compare__") {
                        if let Some(viewer) = self.viewers.last_mut() {
                            if viewer.start_compare() {
                                if let Some(cmp) = viewer.compare.as_mut() {
                                    cmp.b = PathBuf::from(partner);
                                }
                            }
                        }
                    } else {
                        self.toast(&msg)
                    }
                }
            }
        }
        self.poll_fm1();
        self.poll_background(ctx);
    }

    /// Another program's `ShowFolders` / `ShowItems` / `ShowItemProperties`,
    /// applied to the tab in front. The bus thread wakes the window itself
    /// (`fm1::start` holds an `egui::Context`), so a request arriving while the
    /// window sits still is shown at once instead of on the next click.
    fn poll_fm1(&mut self) {
        let Some(rx) = self.fm1_rx.as_ref() else {
            return;
        };
        let mut calls = Vec::new();
        while let Ok(call) = rx.try_recv() {
            calls.push(call);
        }
        for call in calls {
            let props = matches!(call, fm1::Fm1Call::Properties(_));
            match call {
                fm1::Fm1Call::Folders(paths) => {
                    if let Some(folder) = paths.into_iter().next() {
                        self.pane_mut().navigate(folder);
                    }
                }
                fm1::Fm1Call::Items(paths) | fm1::Fm1Call::Properties(paths) => {
                    let Some(target) = paths.into_iter().next() else {
                        continue;
                    };
                    // A folder is shown itself; a file is shown marked in the
                    // folder that holds it, which is what "show in folder" means.
                    if target.is_dir() {
                        self.pane_mut().navigate(target.clone());
                    } else {
                        let parent = target
                            .parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(fsutil::home_dir);
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        self.pane_mut().navigate(parent);
                        self.pane_mut().pending_select = Some(name);
                        self.pane_mut().apply_pending_select();
                    }
                    if props {
                        self.reqs.push(Request::Properties(vec![target]));
                    }
                }
            }
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        while let Ok((path, size)) = self.size_rx.try_recv() {
            self.folder_sizes.insert(path, size);
        }
        if let Some(props) = self.props.as_mut() {
            if let Some(rx) = &props.rx {
                if let Ok(result) = rx.try_recv() {
                    props.busy = false;
                    props.checksum = result;
                    props.rx = None;
                } else {
                    props.busy = true;
                }
            }
        }
        let mut done_any = false;
        for tab in self.tabs.iter_mut() {
            for pane in tab.panes.iter_mut() {
                let mut finished = false;
                if let Some(s) = pane.search.as_mut() {
                    s.poll();
                    finished = s.done;
                }
                if finished {
                    done_any = true;
                }
            }
        }
        if done_any {
            for tab in self.tabs.iter_mut() {
                for pane in tab.panes.iter_mut() {
                    if pane.search.as_ref().map(|s| s.done).unwrap_or(false) {
                        let entries = pane.search.as_ref().map(|s| s.results.clone());
                        if let Some(entries) = entries {
                            let mut sorted = entries;
                            sort_search_results(&mut sorted, pane.sort, pane.asc);
                            if let Some(s) = pane.search.as_mut() {
                                s.results = sorted;
                            }
                        }
                    }
                }
            }
        }
        if let Some(dups) = self.dups.as_mut() {
            dups.scan.poll();
        }
    }

    pub fn toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), Instant::now()));
    }

    /// *Create New* in one step: make the thing in `dir` under the first free
    /// name, mark it, and open the in-place name editor on it with the name
    /// selected — the flow the folder case already had, now for both kinds and
    /// without a window in between. Escape leaves the name it was made with.
    pub fn make_new(&mut self, kind: NewKind, dir: &std::path::Path) {
        let made = kind.create_here(dir);
        let NewMade { path: target, empty } = match made {
            Ok(made) => made,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Free by construction, so this is a race with something else
                // writing the same name; say so instead of silently retrying.
                self.toast("An item with that name already exists.");
                return;
            }
            Err(e) => {
                self.toast(&format!("{}: {}", kind.failed_message(), e));
                return;
            }
        };
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.pane_mut().reload();
        if let Some(idx) = self.pane().entries.iter().position(|e| e.path == target) {
            self.pane_mut().select_single(idx);
            self.pane_mut().scroll_to = Some(idx);
            self.pane_mut().rename = Some(crate::state::RenameState::for_name(
                idx,
                &name,
                kind.is_dir(),
            ));
        }
        self.toast(&kind.done_message(empty));
    }

    // -----------------------------------------------------------------------
    // Drag and drop with other programs
    // -----------------------------------------------------------------------

    /// Added feature, asked for: "both ways need to work". A drag *out* of the
    /// window hands the marked files to whatever program takes them; this is
    /// the tick that collects how that ended.
    fn drag_out_tick(&mut self, ctx: &egui::Context) {
        if self.dragout.is_none() {
            return;
        }
        // The drag answers the receiving program on its own thread; the window
        // only has to keep drawing while it does.
        ctx.request_repaint_after(Duration::from_millis(100));
        let outcome = self.dragout.as_mut().and_then(|drag| drag.poll());
        if let Some(outcome) = outcome {
            self.dragout = None;
            if let Some(message) = outcome.message() {
                self.toast(&message);
            }
        }
    }

    /// A drag *into* the window: the files it carries are copied into the folder
    /// on screen. Copied, not moved — another program's drag does not say which
    /// it means, and a copy cannot lose the original.
    fn drag_in_tick(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if std::env::var_os("DOLPHINCRAFT_DRAG_TRACE").is_some() {
            let hovered = ctx.input(|i| i.raw.hovered_files.len());
            if hovered > 0 || !dropped.is_empty() {
                eprintln!("drag trace: hovered={hovered} dropped={}", dropped.len());
                for file in &dropped {
                    eprintln!("drag trace:   dropped path={:?} bytes={}", file.path, file.bytes.is_some());
                }
            }
        }
        if dropped.is_empty() {
            return;
        }
        let files: Vec<PathBuf> = dropped
            .iter()
            .filter_map(|file| file.path.clone())
            .filter(|path| path.is_file() || path.is_dir())
            .collect();
        // A drag that carried text or a picture with no file behind it has no
        // path to copy; say so rather than doing nothing at all.
        if files.is_empty() {
            if dropped.iter().any(|f| f.bytes.is_some()) {
                self.toast("That drop carried no file, so there is nothing to copy in.");
            }
            return;
        }
        self.copy_dropped(files);
    }

    /// The wash the window shows while files are being carried over it, naming
    /// the folder they will land in — so the drop is never a guess.
    fn drop_hover_ui(&self, ctx: &egui::Context) {
        let carrying = ctx.input(|i| i.raw.hovered_files.len());
        if carrying == 0 {
            return;
        }
        let here = self.pane().current_dir();
        let refuse = self.pane().is_trash();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drop-wash"),
        ));
        let screen = ctx.content_rect();
        painter.rect_filled(screen, 0.0, egui::Color32::from_rgba_unmultiplied(16, 18, 22, 110));
        let edge = if refuse {
            theme::c(224, 122, 95)
        } else {
            theme::accent()
        };
        painter.rect_stroke(
            screen.shrink(6.0),
            CornerRadius::same(8),
            egui::Stroke::new(2.0, edge),
            egui::StrokeKind::Inside,
        );
        let text = if refuse {
            "The Trash takes no drops".to_string()
        } else if carrying == 1 {
            format!("Drop to copy it into {}", here.display())
        } else {
            format!("Drop to copy {carrying} items into {}", here.display())
        };
        let galley = painter.layout_no_wrap(
            text,
            FontId::proportional(14.0),
            if refuse { edge } else { theme::text() },
        );
        let chip = Rect::from_center_size(
            screen.center(),
            galley.size() + Vec2::new(26.0, 16.0),
        );
        painter.rect_filled(chip, CornerRadius::same(8), theme::c(26, 29, 34));
        painter.rect_stroke(
            chip,
            CornerRadius::same(8),
            egui::Stroke::new(1.0, edge),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            chip.center() - galley.size() / 2.0,
            galley,
            egui::Color32::PLACEHOLDER,
        );
    }

    /// Copy the dragged-in files into the folder on screen. The name a copy
    /// takes is the same one a paste takes (`name`, then `name 1`, `name 2`…),
    /// so a drop can never overwrite anything.
    fn copy_dropped(&mut self, files: Vec<PathBuf>) {
        if self.pane().is_trash() {
            self.toast("The Trash takes no drops — open a folder first.");
            return;
        }
        let dest = self.pane().current_dir();
        let mut done = 0usize;
        let mut already = 0usize;
        let mut problems: Vec<String> = Vec::new();
        for src in files {
            if src.parent() == Some(dest.as_path()) {
                already += 1;
                continue;
            }
            if dest.starts_with(&src) {
                problems.push(format!(
                    "{} is inside the folder it was dropped on.",
                    display_name(&src)
                ));
                continue;
            }
            let target = free_target(&dest, &src);
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let copied = if src.is_dir() {
                copy_dir(&src, &target)
            } else {
                std::fs::copy(&src, &target)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            };
            match copied {
                Ok(()) => done += 1,
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        self.pane_mut().reload();
        if !problems.is_empty() {
            self.toast(&problems.join("; "));
        } else if done > 0 {
            self.toast(&format!(
                "{done} item{} copied into {}",
                if done == 1 { "" } else { "s" },
                dest.display()
            ));
        } else if already > 0 {
            self.toast("Those items are already in this folder.");
        }
    }

    // -----------------------------------------------------------------------
    // Deleting
    // -----------------------------------------------------------------------

    /// Delete (Del) on a marked selection. The original stops here with a modal
    /// ("Move %2 to the Trash", `ConfirmTrash` in its Confirmations page); the
    /// person asked for the mark and the key press to be the whole action, so the
    /// dialog only appears when that switch is on, and it ships off.
    ///
    /// The wording below is the original's own, read out of
    /// `KIO::JobUiDelegate::askDeleteConfirmation` @0x1a8a20 in
    /// `libKF6KIOWidgets.so.6.31.0`: the continue button says "Move to Trash",
    /// and the question is "Do you really want to move this item to the Trash?"
    /// with the item's name under it (a list when several are marked). See
    /// MECHANICS.md, "The delete question".
    pub fn ask_or_trash(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        // Inside the Trash there is nowhere further to move an item to, so Delete
        // there means what it means in the original: gone for good. Measured in
        // `KIO::DeleteOrTrashJob::DeleteOrTrashJob` @0x1b0fa0, which rewrites a
        // Trash request to a Delete request when the URL's scheme is "trash".
        if self.pane().is_trash() {
            self.ask_or_delete(paths);
            return;
        }
        if self.config.confirm_trash {
            let name = display_name(&paths[0]);
            let body = if paths.len() == 1 {
                format!("Do you really want to move this item to the Trash?\n\n{name}")
            } else {
                format!(
                    "Do you really want to move these items to the Trash?\n\n{}",
                    name_list(&paths)
                )
            };
            self.confirm = Some(Confirm {
                title: "Move to Trash".to_string(),
                body,
                action: ConfirmAction::Trash(paths),
            });
            return;
        }
        self.trash_now(paths);
    }

    /// Shift+Delete on a marked selection. Unlike the Trash move, the original
    /// *does* ask here by default: `ConfirmDelete` is read with a default of
    /// true in `KIO::WidgetsAskUserActionHandler::askUserDelete` @0x1a7980
    /// (`libKF6KIOWidgets.so.6.31.0`, key at 0x21e8d4), and the question is
    /// "Do you really want to permanently delete this item?" followed by
    /// "This action cannot be undone." (`askDeleteConfirmation` @0x1a8a20).
    pub fn ask_or_delete(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if self.config.confirm_delete {
            let name = display_name(&paths[0]);
            let body = if paths.len() == 1 {
                format!(
                    "Do you really want to permanently delete this item?\n\n{name}\n\nThis action cannot be undone."
                )
            } else {
                format!(
                    "Do you really want to permanently delete these items?\n\n{}\n\nThis action cannot be undone.",
                    name_list(&paths)
                )
            };
            self.confirm = Some(Confirm {
                title: "Delete Permanently".to_string(),
                body,
                action: ConfirmAction::Delete(paths),
            });
            return;
        }
        self.delete_now(paths);
    }

    /// Move to the Trash, say how many went, and keep the way back for a few
    /// seconds. The wording is the original's own (`Trash operation completed.`),
    /// with the count that was already in this build's toast.
    pub fn trash_now(&mut self, paths: Vec<PathBuf>) {
        let (moved, records, problem) = fsutil::trash_with_records(&paths);
        if moved == 0 {
            self.toast(&problem.unwrap_or_else(|| "Nothing was moved.".to_string()));
            return;
        }
        let msg = format!(
            "Trash operation completed. {moved} item{} moved.",
            if moved == 1 { "" } else { "s" }
        );
        self.toast(&match problem {
            Some(p) => format!("{msg} {p}"),
            None => msg,
        });
        self.undo_trash = Some(UndoTrash {
            records,
            at: Instant::now(),
        });
        // What left is no longer there to preview.
        for p in &paths {
            self.thumbs.forget(p);
        }
        self.reload_after_delete();
    }

    /// Delete for good. `Delete operation completed.` is the original's wording
    /// for the same action, so the little toast reads the same way.
    pub fn delete_now(&mut self, paths: Vec<PathBuf>) {
        let (gone, problems) = fsutil::delete_permanently(&paths);
        // Nothing that went can be previewed from its old name any more.
        for p in &paths {
            self.thumbs.forget(p);
        }
        // A permanent delete ends the offer: what went cannot come back, and an
        // older offer would put something else back under a misleading toast.
        self.undo_trash = None;
        if problems.is_empty() {
            if gone > 0 {
                self.toast("Delete operation completed.");
                self.reload_after_delete();
            }
        } else {
            self.toast(&format!("Could not delete: {}", problems.join(", ")));
            if gone > 0 {
                self.reload_after_delete();
            }
        }
    }

    /// Empty the Trash. The original puts the row in the Trash view's own menu
    /// and greys it out while the Trash is empty (`FUN_0018db20` adds
    /// `"@action:inmenu" "Empty Trash"` at 0x8e6cf and then calls `setEnabled`
    /// with the negation of the emptiness test at `FUN_001a3750`). The question
    /// before it is the third of the original's Confirmations keys,
    /// `ConfirmEmptyTrash` (written by `FUN_001283f0` at 0x1285e9 into the
    /// `Confirmations` group of `kiorc`); it ships on here, because nothing can
    /// be brought back from this one.
    pub fn ask_or_empty_trash(&mut self) {
        // Asked of the disk, not of the open view: the panel's Trash row and the
        // Trash view's background both offer this while the Trash may not be the
        // folder on screen, and the view's own list goes stale when another
        // program (or Dolphin itself) puts something in the Trash. The count in
        // the question has to be the one about to be deleted.
        let items = fsutil::list_trash().len();
        if items == 0 {
            self.toast("The Trash is already empty.");
            return;
        }
        if self.config.confirm_empty_trash {
            self.confirm = Some(Confirm {
                title: "Empty Trash".to_string(),
                body: format!(
                    "Empty the Trash and delete its {items} item{} for good?",
                    if items == 1 { "" } else { "s" }
                ),
                action: ConfirmAction::EmptyTrash,
            });
            return;
        }
        self.empty_trash_now();
    }

    /// The deed behind both routes into it. The Trash view is reloaded so the
    /// rows the person was looking at disappear at once.
    pub fn empty_trash_now(&mut self) {
        // No offer to undo survives clearing the Trash: whatever was put back
        // before this is gone with the rest.
        self.undo_trash = None;
        match fsutil::empty_trash() {
            Ok(()) => {
                self.toast("Trash emptied.");
                self.reload_after_delete();
            }
            Err(e) => self.toast(&format!("Could not empty the Trash: {e}")),
        }
    }

    /// Put back whatever the toast is still offering. Called by its Undo button.
    pub fn undo_last_trash(&mut self) {
        let Some(undo) = self.undo_trash.take() else {
            return;
        };
        let back = fsutil::restore_trashed(&undo.records);
        match back {
            0 => self.toast("Nothing came back — the items are no longer in the Trash."),
            1 => {
                self.toast("Put back. The item is where it was.");
                self.reload_after_delete();
            }
            n => {
                self.toast(&format!("Put back. {n} items are where they were."));
                self.reload_after_delete();
            }
        }
    }

    /// A deletion changes the folder, so every pane — both halves of a split and
    /// every tab — is read again, and nothing stays marked that is no longer
    /// there.
    pub fn reload_after_delete(&mut self) {
        for tab in self.tabs.iter_mut() {
            for pane in tab.panes.iter_mut() {
                pane.reload();
                pane.sel.clear();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Shortcuts in the navigation panel
    // -----------------------------------------------------------------------

    /// Every row of the navigation panel: the standard folders first, then the
    /// shortcuts the person pinned. The order is the order of the Alt+1…9 keys.
    pub fn shortcut_entries(&self) -> Vec<(String, PathBuf, theme::PlaceIcon)> {
        let mut rows: Vec<(String, PathBuf, theme::PlaceIcon)> = vec![
            ("Home".into(), fsutil::home_dir(), theme::PlaceIcon::Home),
            (
                "Desktop".into(),
                fsutil::xdg_dir("DESKTOP", "Desktop"),
                theme::PlaceIcon::Desktop,
            ),
            (
                "Documents".into(),
                fsutil::xdg_dir("DOCUMENTS", "Documents"),
                theme::PlaceIcon::Documents,
            ),
            (
                "Downloads".into(),
                fsutil::xdg_dir("DOWNLOAD", "Downloads"),
                theme::PlaceIcon::Downloads,
            ),
            (
                "Music".into(),
                fsutil::xdg_dir("MUSIC", "Music"),
                theme::PlaceIcon::Music,
            ),
            (
                "Pictures".into(),
                fsutil::xdg_dir("PICTURES", "Pictures"),
                theme::PlaceIcon::Pictures,
            ),
            (
                "Videos".into(),
                fsutil::xdg_dir("VIDEOS", "Videos"),
                theme::PlaceIcon::Videos,
            ),
            (
                "Trash".into(),
                PathBuf::from(TRASH_URI),
                theme::PlaceIcon::Trash,
            ),
        ];
        // A group is a container, not a place: it takes no Alt+N key and no
        // row in this list, which is the list the keys and the editor's
        // duplicate check both read.
        for bm in self.config.bookmarks.iter().filter(|b| !b.group) {
            rows.push((
                bm.name.clone(),
                bm.path.clone(),
                theme::PlaceIcon::Bookmark,
            ));
        }
        rows
    }

    /// Number of standard rows before the person's own shortcuts start.
    pub fn standard_rows(&self) -> usize {
        let own = self.config.bookmarks.iter().filter(|b| !b.group).count();
        self.shortcut_entries().len() - own
    }

    /// How many shortcuts the person pinned, their groups' children included
    /// but not the groups themselves.
    pub fn pinned_count(&self) -> usize {
        self.config
            .bookmarks
            .iter()
            .map(|b| if b.group { b.children.len() } else { 1 })
            .sum()
    }

    // -----------------------------------------------------------------------
    // Added feature: the two recent groups in the navigation panel
    // -----------------------------------------------------------------------

    /// Read the desktop's recently used list again when the copy in hand has
    /// gone stale. The list only changes when another program opens a file, so
    /// a few seconds of age costs nothing and re-reading it every frame would
    /// touch the disk sixty times a second.
    pub fn refresh_recent_files(&mut self) {
        let stale = match self.recent_files_at {
            None => true,
            Some(at) => at.elapsed() > std::time::Duration::from_secs(3),
        };
        if !stale {
            return;
        }
        self.recent_files_at = Some(Instant::now());
        let limit = self.config.recent_files_shown.max(1);
        self.recent_files = fsutil::recent_files(limit);
    }

    /// Note the folder now in front, newest first, so *Recent Locations* holds
    /// the way back to it. The list belongs to the window rather than to the
    /// desktop's own recent list: walking into a folder is not "using a file",
    /// and the two groups should not say the same thing.
    pub fn remember_location(&mut self, path: &Path) {
        if !path.is_dir() {
            return;
        }
        let mut list = self.config.recent_locations.clone();
        note_location(&mut list, path, RECENT_LOCATIONS_MAX);
        if list != self.config.recent_locations {
            self.config.recent_locations = list;
            self.config_dirty = true;
        }
    }

    /// Give one shortcut row a colour, or put it back to normal with `None`.
    /// The choice is remembered in the config, next to the shortcuts.
    pub fn set_shortcut_color(&mut self, path: &std::path::Path, rgb: Option<[u8; 3]>) {
        if self.config.shortcut_color(path) == rgb {
            return;
        }
        self.config.set_shortcut_color(path, rgb);
        self.config_dirty = true;
        match rgb {
            Some(rgb) => {
                let name = foldercolor::name_of(rgb).unwrap_or("coloured");
                self.toast(&format!("Shortcut colour: {name}"));
            }
            None => self.toast("Shortcut back to its normal colour"),
        }
    }

    pub fn open_shortcut_editor(&mut self, original: Option<PathBuf>, path: PathBuf) {
        let is_folder = path.is_dir();
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        self.shortcut_edit = Some(ShortcutEdit {
            name,
            path: path.display().to_string(),
            focus: false,
            error: if is_folder {
                None
            } else {
                Some("That is not a folder.".to_string())
            },
            original,
            group: false,
            group_at: None,
        });
    }

    /// Open the little editor for a shortcut group: a name, no folder. `Some(i)`
    /// renames the group at that index, `None` makes a new one.
    pub fn open_group_editor(&mut self, group_at: Option<usize>) {
        let name = group_at
            .and_then(|i| self.config.bookmarks.get(i))
            .map(|b| b.name.clone())
            .unwrap_or_default();
        self.shortcut_edit = Some(ShortcutEdit {
            name,
            path: String::new(),
            focus: false,
            error: None,
            original: None,
            group: true,
            group_at,
        });
    }

    /// Save the shortcut editor: update the renamed one or add a new row.
    pub fn save_shortcut(&mut self) {
        let Some(edit) = self.shortcut_edit.take() else {
            return;
        };
        let name = edit.name.trim().to_string();
        let path = PathBuf::from(edit.path.trim());
        if name.is_empty() {
            self.shortcut_edit = Some(ShortcutEdit {
                error: Some(if edit.group {
                    "Give the group a name.".to_string()
                } else {
                    "Give the shortcut a name.".to_string()
                }),
                ..edit
            });
            return;
        }
        // A group holds shortcuts; it stands for no folder of its own.
        if edit.group {
            match edit.group_at {
                Some(i) => {
                    if let Some(bm) = self.config.bookmarks.get_mut(i) {
                        bm.name = name;
                    }
                    self.toast("Group renamed");
                }
                None => {
                    self.config.bookmarks.push(config::Bookmark::group(name));
                    self.config.shortcuts_expanded = true;
                    self.config.custom_expanded = true;
                    self.toast("Group added");
                }
            }
            self.config_dirty = true;
            return;
        }
        if !path.is_dir() {
            self.shortcut_edit = Some(ShortcutEdit {
                error: Some("That folder does not exist.".to_string()),
                ..edit
            });
            return;
        }
        // A folder that is already one of the standard rows does not need a
        // second row: point at the existing one instead of duplicating it.
        let already_listed = self
            .shortcut_entries()
            .iter()
            .take(self.standard_rows())
            .any(|(_, p, _)| *p == path);
        if already_listed && edit.original.is_none() {
            self.shortcut_edit = Some(ShortcutEdit {
                error: Some("That folder is already in the panel — click its row instead.".to_string()),
                ..edit
            });
            return;
        }
        // A folder may only carry one row, wherever that row sits: the panel
        // would otherwise show the same place twice and the colour would have
        // two homes.
        let existing = config::spot_of_path(&self.config.bookmarks, &path);
        match edit.original {
            Some(old) => {
                if let Some(spot) = config::spot_of_path(&self.config.bookmarks, &old) {
                    if let Some(bm) = config::row_at_mut(&mut self.config.bookmarks, spot) {
                        bm.name = name;
                        bm.path = path.clone();
                    }
                }
                // The colour follows the folder it was given to.
                for colour in self.config.shortcut_colors.iter_mut() {
                    if colour.path == old {
                        colour.path = path.clone();
                    }
                }
                self.toast("Shortcut renamed");
            }
            None => match existing {
                Some(spot) => {
                    if let Some(bm) = config::row_at_mut(&mut self.config.bookmarks, spot) {
                        bm.name = name;
                    }
                    self.toast("Shortcut updated");
                }
                None => {
                    self.config.bookmarks.push(config::Bookmark::plain(name, path));
                    self.config.shortcuts_expanded = true;
                    self.config.custom_expanded = true;
                    self.toast("Shortcut added");
                }
            },
        }
        self.config_dirty = true;
    }

    // -----------------------------------------------------------------------
    // Keyboard
    // -----------------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // The picture viewer windows are real windows of their own now: each
        // takes its own keys in its own viewport, so this window keeps its
        // shortcuts while they are open.
        // `--pick`: a dialog answers a handful of keys of its own and nothing
        // this file window binds. Returned here rather than filtered lower down
        // so a stray shortcut cannot reach a file.
        if self.pick.is_some() {
            self.pick_keys(ctx);
            return;
        }
        let typing = ctx.wants_keyboard_input();
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if esc {
            if self.about_open {
                self.about_open = false;
            } else if self.update.release.is_some() || self.update.error.is_some() {
                // The offer or the failure: Escape puts it away, as it does the
                // other windows. A running install is left alone — it restarts
                // the window either way.
                self.update.dismiss();
            } else if self.quick.is_some() {
                self.quick = None;
            } else if self.confirm.is_some() {
                self.confirm = None;
            } else if self.bulk.is_some() {
                self.bulk = None;
            } else if self.dups.is_some() {
                self.dups = None;
            } else if self.open_with.is_some() {
                self.open_with = None;
            } else if self.props.is_some() {
                self.props = None;
            } else if self.shortcut_edit.is_some() {
                self.shortcut_edit = None;
            }
        }
        if typing {
            return;
        }

        let mut reqs: Vec<Request> = Vec::new();
        ctx.input_mut(|i| {
            use egui::Key;
            let ctrl = Modifiers::CTRL;
            let ctrl_shift = Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            };
            let alt = Modifiers::ALT;
            let shift = Modifiers::SHIFT;
            // Added feature: the original's own default shortcuts for the two
            // Other View actions (`setDefaultShortcut` at 0x67436 / 0x676b5:
            // QKeySequence 0x03000034 and 0x03000035 = Shift+F5, Shift+F6).
            if i.consume_key(shift, Key::F5) {
                reqs.push(Request::CopyToOther(false));
            }
            if i.consume_key(shift, Key::F6) {
                reqs.push(Request::CopyToOther(true));
            }
            if i.consume_key(ctrl, Key::T) {
                reqs.push(Request::Toast("__newtab__".into()));
            }
            // Ctrl+Tab walks the tabs in both directions; Ctrl+Page Down and Page
            // Up do the same, which is what a browser and Dolphin's own tabs use.
            if i.consume_key(ctrl, Key::Tab) {
                reqs.push(Request::Toast("__nexttab__".into()));
            }
            if i.consume_key(ctrl_shift, Key::Tab) {
                reqs.push(Request::Toast("__prevtab__".into()));
            }
            if i.consume_key(ctrl, Key::PageDown) {
                reqs.push(Request::Toast("__nexttab__".into()));
            }
            if i.consume_key(ctrl, Key::PageUp) {
                reqs.push(Request::Toast("__prevtab__".into()));
            }
            if i.consume_key(ctrl, Key::W) {
                reqs.push(Request::Toast("__closetab__".into()));
            }
            if i.consume_key(ctrl, Key::N) {
                reqs.push(Request::Toast("__newwin__".into()));
            }
            if i.consume_key(ctrl, Key::Q) {
                reqs.push(Request::Toast("__quit__".into()));
            }
            if i.consume_key(ctrl_shift, Key::T) {
                // Reopen the tab that was closed last, which is what the
                // original's "Recently Closed Tabs" row does; Ctrl+T already
                // makes a new one.
                reqs.push(Request::Toast("__reopen__".into()));
            }
            if i.consume_key(ctrl, Key::L) {
                reqs.push(Request::Toast("__editloc__".into()));
            }
            if i.consume_key(ctrl, Key::H) {
                reqs.push(Request::Toast("__hidden__".into()));
            }
            if i.consume_key(ctrl, Key::F) {
                reqs.push(Request::Toast("__search__".into()));
            }
            // Ctrl+Z takes back the last Move to Trash, the way the original's
            // own Undo does ("This undoes the last change you made to files or
            // folders").
            if i.consume_key(ctrl, Key::Z) {
                reqs.push(Request::Toast("__undo__".into()));
            }
            if i.consume_key(ctrl, Key::I) {
                reqs.push(Request::Toast("__filter__".into()));
            }
            if i.consume_key(ctrl_shift, Key::D) {
                reqs.push(Request::Toast("__dups__".into()));
            }
            // Added feature: the content search, which has no key in the
            // original because the original's find bar holds both modes.
            if i.consume_key(ctrl_shift, Key::F) {
                reqs.push(Request::Toast("__findfiles__".into()));
            }
            if i.consume_key(ctrl_shift, Key::R) {
                reqs.push(Request::Toast("__bulk__".into()));
            }
            if i.consume_key(ctrl_shift, Key::S) {
                reqs.push(Request::Toast("__addshortcut__".into()));
            }
            // Alt+1 … Alt+9 jump to the shortcuts in the navigation panel.
            for (n, key) in [
                (1u8, Key::Num1),
                (2, Key::Num2),
                (3, Key::Num3),
                (4, Key::Num4),
                (5, Key::Num5),
                (6, Key::Num6),
                (7, Key::Num7),
                (8, Key::Num8),
                (9, Key::Num9),
            ] {
                if i.consume_key(alt, key) {
                    reqs.push(Request::Toast(format!("__sc_{n}__")));
                }
            }
            if i.consume_key(ctrl, Key::C) {
                reqs.push(Request::Copy);
            }
            if i.consume_key(ctrl, Key::X) {
                reqs.push(Request::Cut);
            }
            if i.consume_key(ctrl, Key::V) {
                reqs.push(Request::Paste);
            }
            if i.consume_key(ctrl, Key::A) {
                reqs.push(Request::Toast("__selectall__".into()));
            }
            if i.consume_key(ctrl, Key::Plus) || i.consume_key(ctrl, Key::Equals) {
                reqs.push(Request::Toast("__zoomin__".into()));
            }
            if i.consume_key(ctrl, Key::Minus) {
                reqs.push(Request::Toast("__zoomout__".into()));
            }
            if i.consume_key(ctrl, Key::Num0) {
                reqs.push(Request::Toast("__zoomreset__".into()));
            }
            if i.consume_key(alt, Key::ArrowLeft) {
                reqs.push(Request::Toast("__back__".into()));
            }
            if i.consume_key(alt, Key::ArrowRight) {
                reqs.push(Request::Toast("__forward__".into()));
            }
            if i.consume_key(alt, Key::ArrowUp) {
                reqs.push(Request::Toast("__up__".into()));
            }
            if i.consume_key(alt, Key::Enter) {
                reqs.push(Request::Toast("__props__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F2) {
                reqs.push(Request::Toast("__rename__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F3) {
                reqs.push(Request::Toast("__split__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F4) {
                reqs.push(Request::Toast("__pictures__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F5) {
                reqs.push(Request::Toast("__refresh__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F9) {
                reqs.push(Request::Toast("__places__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F10) {
                reqs.push(Request::Toast("__newfolder__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::F11) {
                reqs.push(Request::Toast("__info__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::Space) {
                reqs.push(Request::Toast("__quick__".into()));
            }
            if i.consume_key(Modifiers::SHIFT, Key::Delete) {
                reqs.push(Request::Toast("__delete__".into()));
            } else if i.consume_key(Modifiers::NONE, Key::Delete) {
                reqs.push(Request::Toast("__trash__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                reqs.push(Request::Toast("__open__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                reqs.push(Request::Toast("__down__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                reqs.push(Request::Toast("__upkey__".into()));
            }
            // The page keys a list has had since before the mouse: one screenful
            // of the view, not one row and not one picture. How many that is comes
            // from the view itself (`Pane::per_page`), which is why the key handler
            // does not guess at a number.
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                reqs.push(Request::Toast("__pagedown__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::PageUp) {
                reqs.push(Request::Toast("__pageup__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                reqs.push(Request::Toast("__homekey__".into()));
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                reqs.push(Request::Toast("__endkey__".into()));
            }
        });

        for req in reqs {
            match req {
                Request::Toast(tag) if tag == "__quit__" => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    break;
                }
                Request::Toast(tag) => self.apply_tag(&tag),
                Request::Copy => {
                    let paths = self.pane().selected_paths();
                    if !paths.is_empty() {
                        self.clipboard.paths = paths;
                        self.clipboard.cut = false;
                        self.toast("Copied to clipboard");
                    }
                }
                Request::Cut => {
                    let paths = self.pane().selected_paths();
                    if !paths.is_empty() {
                        self.clipboard.paths = paths;
                        self.clipboard.cut = true;
                        self.toast("Cut to clipboard");
                    }
                }
                other => self.reqs.push(other),
            }
        }
    }

    /// A short description of the open tabs: which folder each tab is showing
    /// and which tab is in front. The settings file is only rewritten when this
    /// changes or a setting changed, so a still window does not touch the disk.
    fn session_signature(&self) -> String {
        let mut sig = String::new();
        for tab in &self.tabs {
            let pane = &tab.panes[tab.active];
            sig.push_str(&pane.current_dir().to_string_lossy());
            sig.push('|');
            sig.push_str(&pane.view.index().to_string());
            sig.push_str(if pane.pictures { "|pics" } else { "" });
            sig.push_str(&format!("|{}|{}", pane.sort.index(), pane.asc));
            sig.push('\u{1f}');
        }
        sig.push_str(&self.active_tab.to_string());
        sig
    }

    /// Copy the live window state into the settings file. Called when a setting
    /// changed, when the session changed, and once when the window closes, so
    /// the next start opens the way this one was left: same sort, same view and
    /// zoom, same tabs, same window size and place.
    fn persist(&mut self, ctx: Option<&egui::Context>) {
        if self.shot.is_some() {
            return;
        }
        let cfg = self.config_from_state(ctx);
        cfg.save();
        self.settings_sig = settings_signature(&cfg);
        self.config = cfg;
        self.session_sig = self.session_signature();
        self.config_dirty = false;
    }

    /// Write all four zoom memories to the settings: the three list-view ladders
    /// and the picture wall's pixel height. Every zoom input goes through here, so
    /// no view can be remembered at a size it was never set to.
    fn sync_zoom_config(&mut self) {
        let (zoom, plain, thumb) = {
            let pane = self.pane();
            (pane.zoom, pane.zoom_plain, pane.thumb_px)
        };
        self.config.zoom = zoom;
        self.config.zoom_plain = plain;
        self.config.thumb_px = thumb;
        self.config_dirty = true;
    }

    /// Everything the next start should open with, taken from the live window.
    /// Kept apart from `persist` so the same snapshot can be compared with the
    /// last one written: if anything in it changed, it is worth saving, whether
    /// or not the part that changed remembered to ask for a save.
    fn config_from_state(&self, ctx: Option<&egui::Context>) -> Config {
        let mut cfg = self.config.clone();
        // Split is a choice for the window you are in, not a setting: it is
        // neither restored nor written back, so the file cannot claim a start
        // will be two views.
        cfg.split = false;
        cfg.places_visible = self.places_visible;
        cfg.info_panel = self.info_panel;
        cfg.show_hidden = self.pane().show_hidden;
        cfg.previews = self.pane().previews;
        cfg.view = self.pane().view.index();
        cfg.zoom = self.pane().zoom;
        cfg.zoom_plain = self.pane().zoom_plain;
        cfg.folders_first = self.pane().folders_first;
        cfg.name_sort = self.pane().name_sort.index();
        cfg.sort_key = self.pane().sort.index();
        cfg.sort_desc = !self.pane().asc;
        cfg.split_frac = self.split_frac;
        cfg.pictures = self.pane().pictures;
        cfg.thumb_px = self.pane().thumb_px;
        cfg.gallery_names = self.pane().gallery_names;
        cfg.gallery_dims = self.pane().gallery_dims;
        cfg.gallery_round = self.pane().gallery_round;
        cfg.last_dir = self.pane().current_dir().display().to_string();
        // The session, in tab order. The active pane of each tab is the folder
        // that tab stands for.
        cfg.session = self
            .tabs
            .iter()
            .map(|t| {
                let pane = &t.panes[t.active];
                SavedTab {
                    path: pane.current_dir(),
                    sort_key: Some(pane.sort.index()),
                    sort_desc: Some(!pane.asc),
                    view: Some(pane.view.index()),
                    pictures: pane.pictures,
                }
            })
            .collect();
        cfg.session_tab = self.active_tab;
        if let Some(ctx) = ctx {
            // A maximized window's geometry is the screen, not a choice of the
            // person's: saving it would reopen a screen-sized *restored* window
            // next time, which the startup fit then shrinks by its margins.
            let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
            let (size, pos) = ctx.input(|i| {
                let vp = i.viewport();
                (
                    vp.inner_rect.map(|r| [r.width(), r.height()]),
                    vp.outer_rect.map(|r| r.min),
                )
            });
            if !maximized {
                if let Some(size) = size {
                    cfg.window_px = Some([size[0].round(), size[1].round()]);
                    // The monitor the place belongs to, so the place can be
                    // checked before the next run reuses it.
                    cfg.window_monitor = ctx
                        .input(|i| i.viewport().monitor_size)
                        .map(|m| [m.x.round(), m.y.round()]);
                }
                if let Some(pos) = pos {
                    cfg.window_pos = Some([pos.x.round(), pos.y.round()]);
                }
            }
        }
        cfg
    }

    fn apply_tag(&mut self, tag: &str) {
        match tag {
            "__newtab__" => {
                let dir = self.pane().current_dir();
                self.new_tab_public(dir);
            }
            "__newwin__" => {
                let dir = self.pane().current_dir();
                spawn_folder_window(&dir);
            }
            "__closetab__" => {
                let idx = self.active_tab;
                self.close_tab(idx);
            }
            "__nexttab__" => self.cycle_tab(1),
            "__prevtab__" => self.cycle_tab(-1),
            // Ctrl+Shift+T: the tab that was closed last comes back. The
            // original keeps the list under the menu's "Recently Closed Tabs"
            // (0x12d8ff in /usr/bin/dolphin).
            "__reopen__" => {
                self.reqs.push(Request::ReopenClosedTab(0));
            }
            "__editloc__" => {
                self.pane_mut().begin_location_edit();
            }
            "__hidden__" => {
                let show = !self.pane().show_hidden;
                self.pane_mut().show_hidden = show;
                self.config.show_hidden = show;
                self.config_dirty = true;
                self.pane_mut().reload();
            }
            "__search__" => {
                let pane = self.pane_mut();
                pane.filter_on = true;
                pane.find_deep = false;
                self.filter_focus = true;
            }
            "__filter__" => {
                let on = !self.pane().filter_on;
                let pane = self.pane_mut();
                pane.filter_on = on;
                if !on {
                    pane.filter.clear();
                    pane.search = None;
                    pane.refilter();
                }
                self.filter_focus = on;
            }
            "__selectall__" => self.pane_mut().select_all(),
            // The zoom keys act on the view that is on show — the picture wall's
            // thumbnails included — and every one of the four memories is written
            // back, so each view returns at the size it was left.
            "__zoomin__" => {
                self.pane_mut().view_zoom_by(1);
                self.sync_zoom_config();
            }
            "__zoomout__" => {
                self.pane_mut().view_zoom_by(-1);
                self.sync_zoom_config();
            }
            "__zoomreset__" => {
                self.pane_mut().view_zoom_reset();
                self.sync_zoom_config();
            }
            "__back__" => self.pane_mut().go_back(),
            "__forward__" => self.pane_mut().go_forward(),
            "__up__" => self.pane_mut().go_up(),
            "__refresh__" => self.pane_mut().reload(),
            "__pictures__" => {
                // Added feature: the picture gallery on and off (F4).
                let pane = self.pane_mut();
                let on = !pane.pictures;
                pane.set_pictures(on);
                self.config.pictures = pane.pictures;
                self.config_dirty = true;
            }
            "__split__" => {
                if self.split {
                    self.unsplit();
                } else {
                    self.ensure_split();
                }
                self.config_dirty = true;
            }
            "__places__" => self.places_visible = !self.places_visible,
            "__info__" => self.info_panel = !self.info_panel,
            "__newfolder__" => {
                let dir = self.pane().current_dir();
                self.make_new(NewKind::Folder, &dir);
            }
            "__rename__" => {
                let idx = self.pane().cursor;
                if let Some(entry) = self.pane().display_entries().get(idx).cloned() {
                    self.pane_mut().rename =
                        Some(state::RenameState::for_name(idx, &entry.name, entry.is_dir));
                }
            }
            "__quick__" => {
                if let Some(e) = self.pane().primary_selection().cloned() {
                    self.reqs.push(Request::QuickLook(e.path));
                }
            }
            "__undo__" => {
                if self.undo_trash.is_some() {
                    self.undo_last_trash();
                } else {
                    self.toast("Nothing to undo.");
                }
            }
            "__trash__" => {
                let paths = self.pane().selected_paths();
                if paths.is_empty() {
                    self.toast("Nothing is selected.");
                } else {
                    self.reqs.push(Request::Trash(paths));
                }
            }
            "__delete__" => {
                let paths = self.pane().selected_paths();
                if paths.is_empty() {
                    self.toast("Nothing is selected.");
                } else {
                    self.reqs.push(Request::DeletePermanent(paths));
                }
            }
            "__props__" => {
                let paths = self.pane().selected_paths();
                if !paths.is_empty() {
                    self.reqs.push(Request::Properties(paths));
                }
            }
            "__open__" => {
                let idx = self.pane().cursor;
                let mut reqs = Vec::new();
                self.pane_mut().open_entry(idx, &mut reqs);
                self.reqs.extend(reqs);
            }
            "__down__" => self.move_cursor(1),
            "__upkey__" => self.move_cursor(-1),
            "__pagedown__" => self.pane_mut().page_cursor(1),
            "__pageup__" => self.pane_mut().page_cursor(-1),
            // Home and End take the first and the last entry the view shows *and*
            // the window with them: on a long folder the far end is not drawn, and a
            // key that only moved the cursor left the screen exactly as it was.
            "__homekey__" => self.pane_mut().jump_cursor(true),
            "__endkey__" => self.pane_mut().jump_cursor(false),
            "__findfiles__" => {
                let root = self.pane().current_dir();
                self.findtext = Some(findtext::FindText::start(
                    root,
                    findtext::Options::new(String::new()),
                ));
            }
            "__dups__" => {
                let root = self.pane().current_dir();
                self.dups = Some(Dups {
                    scan: DupScan::start(root),
                });
            }
            "__addshortcut__" => {
                let dir = self.pane().current_dir();
                self.open_shortcut_editor(None, dir);
            }
            "__bulk__" => {
                let paths = self.pane().selected_paths();
                if paths.is_empty() {
                    self.toast("Select the files to rename first.");
                } else {
                    self.bulk = Some(Bulk {
                        paths,
                        pattern: "{name}{ext}".to_string(),
                        start: 1,
                        error: None,
                    });
                }
            }
            tag if tag.starts_with("__sc_") => {
                let n: usize = tag
                    .trim_start_matches("__sc_")
                    .trim_end_matches("__")
                    .parse()
                    .unwrap_or(0);
                if n >= 1 {
                    let rows = self.shortcut_entries();
                    if let Some((_, path, _)) = rows.get(n - 1) {
                        let path = path.clone();
                        self.pane_mut().navigate(path);
                    }
                }
            }
            _ => {}
        }
        self.config_dirty = true;
    }

    fn move_cursor(&mut self, delta: i32) {
        // The arrow keys move through what the view actually shows: on the
        // picture wall that is the pictures, never the documents between them.
        self.pane_mut().step_cursor(delta);
    }

    // -----------------------------------------------------------------------
    // Frame
    // -----------------------------------------------------------------------

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        if self.shot.is_none() {
            return;
        }
        self.frames += 1;
        ctx.request_repaint();
        let mut image = None;
        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Screenshot { image: img, .. } = event {
                    image = Some(img.clone());
                }
            }
        });
        if let Some(img) = image {
            self.save_shot(&img);
        }
        let requested = self.shot.as_ref().unwrap().requested;
        if !requested && self.frames >= self.shot_frames {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
            if let Some(shot) = self.shot.as_mut() {
                shot.requested = true;
            }
        }
    }

    /// Save a captured frame to the `--screenshot` path and leave at once.
    /// Asking the viewport to close usually ends the run, but the window manager
    /// may never answer when the window was never given focus; a captured
    /// picture must always end the process so the caller is not left waiting.
    fn save_shot(&mut self, img: &egui::ColorImage) {
        let Some(path) = self.shot.as_ref().map(|s| s.path.clone()) else {
            return;
        };
        let [w, h] = img.size;
        let mut rgba = Vec::with_capacity(w * h * 4);
        for px in &img.pixels {
            rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let ok = match image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
            Ok(()) => {
                eprintln!("screenshot saved to {}", path.display());
                true
            }
            Err(e) => {
                eprintln!("screenshot failed: {}", e);
                false
            }
        };
        std::process::exit(if ok { 0 } else { 1 });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // A window saved on a bigger screen opens off this one; bring it back
        // before anything is drawn, so the toolbar is reachable.
        // Watched for the first quarter-minute rather than checked once: the
        // window manager places the window *after* the first paint, and the
        // placement it restores can be the one that hangs off the screen (KWin
        // remembers a window's geometry per application, whatever the program
        // asked for). A single check on the first frame sees the window at 0,0
        // — inside the monitor — and stops looking, which is exactly how a
        // window ends up at x = 1084 on a 2408-wide screen with the toolbar,
        // and the Menu button on it, off the desktop. The check re-runs whenever
        // the size, place or monitor changes, and stops after `FIT_FRAMES` frames
        // — and at the first press on the window's own header, button or edge —
        // so it never fights the person dragging or maximizing the window.
        // A maximized window belongs to the window manager: it fills the monitor
        // it was maximized on, and nothing here may resize or move it. That is the
        // half that used to break: a maximize changes the geometry, the look
        // below saw a two-screen position it could not read, and the window was
        // shrunk and thrown onto the other screen.
        let maximized_now = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
        if self.fit_frames < FIT_FRAMES && !maximized_now {
            self.fit_frames += 1;
            let seen = ctx.input(|i| {
                let v = i.viewport();
                (
                    v.inner_rect.map(|r| r.size()),
                    v.outer_rect.map(|r| r.min),
                    v.monitor_size,
                )
            });
            if seen != self.fit_seen {
                self.fit_seen = seen;
                fit_window_to_monitor(ctx);
            }
        }
        // Added feature: *Check for Updates…* — the worker thread's answer lands
        // here. The check and the download run off the UI thread, so the window
        // keeps drawing while they do; while one is running the frame asks to be
        // repainted often enough to notice it has finished.
        match self.update.poll() {
            crate::update::Poll::Idle => {}
            crate::update::Poll::Say(words) => self.toast(&words),
            crate::update::Poll::Restart(exe) => {
                // The new build is on disk: save what the window is doing, then
                // start it and close this one. The save comes first so the new
                // process reads the current tabs rather than the last autosave.
                self.persist(Some(ctx));
                match crate::update::restart(&exe) {
                    Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
                    Err(e) => self.toast(&format!("Updated, but the restart failed: {e}")),
                }
            }
        }
        // Experiment behind `DOLPHINCRAFT_DIAG`: an ordinary area and a window,
        // drawn where they cannot be missed. If these paint and the menu does
        // not, the fault is in the popup's own clipping, not in areas.
        if self.diag_frames > 0 {
            egui::Area::new(egui::Id::new("diag-area"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::Pos2::new(200.0, 200.0))
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 120.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(200, 30, 30));
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "AREA TEST",
                        egui::FontId::proportional(24.0),
                        egui::Color32::WHITE,
                    );
                });
            egui::Window::new("diag-window")
                .fixed_pos(egui::Pos2::new(200.0, 400.0))
                .show(ctx, |ui| {
                    ui.label("WINDOW TEST");
                });
        }
        // A picture named on the command line opens on the very first frame, so
        // a captured window shows the viewer and not an empty desktop.
        if let Some((path, play)) = self.pending_viewer.take() {
            if path.is_file() {
                self.open_viewer(&path, play);
                if self.open_details_at_start {
                    if let Some(v) = self.viewers.last_mut() {
                        v.show_info = true;
                    }
                }
            }
        }
        // A comparison asked for on the command line is asked for before the
        // folder has been read, so the viewer may still hold only the picture it
        // was opened with. Keep the request until the list has a second picture
        // instead of dropping it on the first frame; then it is applied once.
        if let Some(mode) = self.pending_compare {
            let mut applied = false;
            if let Some(viewer) = self.viewers.last_mut() {
                if viewer.items.len() >= 2 && viewer.start_compare() {
                    if let Some(cmp) = viewer.compare.as_mut() {
                        cmp.mode = mode;
                    }
                    applied = true;
                }
            }
            if applied || self.viewers.is_empty() || self.frames > 240 {
                self.pending_compare = None;
            }
        }
        self.handle_shortcuts(ctx);
        // Added feature: every folder that comes to the front is noted for the
        // navigation panel's Recent Locations group. The Trash is not a folder
        // with a way back — the pane reports the home folder for it — so it is
        // left out rather than filling the group with Home.
        if !self.pane().is_trash() {
            let dir = self.pane().current_dir();
            self.remember_location(&dir);
        }
        // `--open-with <file>`: open the chooser once the window is up, so the
        // dialog can be photographed.
        if let Some(file) = self.pending_open_with.clone() {
            if self.frames > 2 {
                self.pending_open_with = None;
                self.reqs.push(Request::OpenWithChoose(vec![file]));
            }
        }
        // `--space`: open the usage window on the folder the app started in, as
        // soon as the listing is there.
        // `--findtext <phrase>`: open the search window on the folder the app
        // started in, with the phrase already in the field and the search
        // running, so the picture can be taken without typing.
        if let Some(phrase) = self.pending_findtext.clone() {
            if self.frames > 1 {
                self.pending_findtext = None;
                let root = self.pane().current_dir();
                self.findtext = Some(findtext::FindText::start(
                    root,
                    findtext::Options::new(phrase),
                ));
            }
        }
        if self.pending_space.is_some() && self.frames > 1 {
            let dir = self.pending_space.take().unwrap_or_else(|| self.pane().current_dir());
            self.reqs.push(Request::SpaceUsage(dir));
        }
        // `--compress`: open the new archive window on the marked items, or on
        // the folder itself when nothing is marked, so it can be photographed.
        if self.pending_compress.is_some() && self.frames > 1 {
            let dir = self.pending_compress.take().unwrap_or_else(|| self.pane().current_dir());
            let marked = self.pane().selected_paths();
            self.reqs.push(Request::Compress(marked, dir));
        }
        // `--extract <archive>`: the same for the Extract window.
        if self.pending_extract.is_some() && self.frames > 1 {
            if let Some(archive) = self.pending_extract.take() {
                self.reqs.push(Request::Extract(archive));
            }
        }
        // `--copy-chooser copy|move`: open the new Copy To… / Move To… window on
        // the marked items (or on this folder when nothing is marked), so it can
        // be photographed without a mouse.
        if self.pending_copy_chooser.is_some() && self.frames > 1 {
            let mode = self.pending_copy_chooser.take().unwrap();
            let start = self.pane().current_dir();
            let mut marked = self.pane().selected_paths();
            if marked.is_empty() {
                // Nothing marked in a capture: the folder itself stands in, the
                // way the window treats "nothing marked" as "this folder".
                marked.push(start.clone());
            }
            self.copy_chooser = Some(copymove::Chooser::new(mode, marked, start));
        }
        // `--resize <picture>`: mark the picture and open the resize window on
        // it, so the window can be photographed without a mouse.
        if let Some(picture) = self.pending_resize.clone() {
            if self.frames > 2 {
                self.pending_resize = None;
                if let Some(name) = picture.file_name() {
                    self.pane_mut().pending_select = Some(name.to_string_lossy().to_string());
                    self.pane_mut().apply_pending_select();
                }
                self.reqs.push(Request::Resize(vec![picture]));
            }
        }
        // `--crop <picture>`: the same for the crop window.
        if let Some(picture) = self.pending_crop.clone() {
            if self.frames > 2 {
                self.pending_crop = None;
                if let Some(name) = picture.file_name() {
                    self.pane_mut().pending_select = Some(name.to_string_lossy().to_string());
                    self.pane_mut().apply_pending_select();
                }
                self.reqs.push(Request::CropImages(vec![picture]));
            }
        }
        // `--convert-mp3 <file>`: the same for the MP3 window.
        if let Some(audio) = self.pending_convert.clone() {
            if self.frames > 2 {
                self.pending_convert = None;
                if let Some(name) = audio.file_name() {
                    self.pane_mut().pending_select = Some(name.to_string_lossy().to_string());
                    self.pane_mut().apply_pending_select();
                }
                self.reqs.push(Request::ConvertToMp3(vec![audio]));
            }
        }
        // `--trash-demo <folder>`: mark everything in that folder and take it to
        // the Trash once the listing is there, so the toast and its Undo button
        // can be photographed. It never deletes anything for good.
        if let Some(dir) = self.pending_trash_demo.clone() {
            let here = self.pane().current_dir();
            if here == dir && !self.pane().entries.is_empty() {
                let paths: Vec<PathBuf> = self.pane().entries.iter().map(|e| e.path.clone()).collect();
                self.pane_mut().sel = (0..paths.len()).collect();
                self.trash_now(paths);
                self.pending_trash_demo = None;
            } else if self.frames > 180 {
                self.pending_trash_demo = None;
            }
        }
        // The tab strip is the window's topmost row: the toolbar belongs to the
        // tab in front, the way a browser's address bar belongs to its tab.
        self.tab_strip(ctx);
        self.top_toolbar(ctx);
        self.places_panel(ctx);
        self.info_panel_ui(ctx);
        // `--pick`: the status line gives way to the dialog's own footer — the
        // question in words, the filter rows, the name field and the two
        // buttons that end the wait. The status line's counts belong to a file
        // window, and a dialog has an answer instead.
        if self.pick.is_some() {
            self.pick_bar(ctx);
        } else {
            self.status_bar(ctx);
        }
        self.central(ctx);
        // Added feature, asked for: drag and drop with other programs, both
        // ways — files carried out of the window, and files carried into it.
        self.drag_out_tick(ctx);
        self.drag_in_tick(ctx);
        self.handle_requests(ctx);
        self.drop_hover_ui(ctx);
        self.toast_ui(ctx);
        self.dialogs(ctx);
        // The viewer is drawn last, over everything, the way the browser's
        // viewer covers its page.
        self.viewer_ui(ctx);
        // And the window's own edge and resize bands last of all: they belong to
        // the window, not to anything in it.
        self.window_frame(ctx);
        self.thumbs.poll(ctx);
        self.folderinfo.poll(ctx);
        self.big.poll(ctx);

        // A captured picture must not rewrite the person's settings. Outside a
        // capture, the settings file is written whenever a setting changed, and
        // about twice a second it is compared with the live window as a whole:
        // anything that differs is written, so a choice made by a button that
        // forgot to announce itself still survives a crash as well as a tidy
        // exit.
        // A dialog neither reads the window's saved state nor writes one: it is
        // another program's question, not a session of its own.
        if self.shot.is_none() && self.pick.is_none() {
            if self.frames % 30 == 0 {
                let sig = settings_signature(&self.config_from_state(Some(ctx)));
                if sig != self.settings_sig {
                    self.config_dirty = true;
                }
            }
            if self.config_dirty {
                self.persist(Some(ctx));
            }
        }
        self.screenshot_tick(ctx);
        // A finished check or download is only noticed on a frame, and the window
        // otherwise sleeps until the next input: while a job is running, ask for
        // the next frame so the reply is picked up within a tenth of a second.
        // This sits at the end of the frame on purpose — the click that starts an
        // install is handled in `dialogs`, after the poll at the top, so a request
        // made up there missed exactly that click and the window went to sleep with
        // the install finished but unread.
        if self.update.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        // Give the window the theme's own cursor, once, the first time the
        // pointer is over it. Asked for at the end of the frame so no widget's
        // own cursor request overwrites the two steps: hide for one frame, then
        // show — the show is the one winit path that reloads the cursor from the
        // display's `Xcursor.theme`/`Xcursor.size` resources at the size the
        // desktop asks for, instead of leaving the window with the root
        // window's (unscaled, small) arrow. See the field's comment.
        if self.cursor_setup < 2 && ctx.input(|i| i.pointer.hover_pos().is_some()) {
            if self.cursor_setup == 0 {
                ctx.set_cursor_icon(egui::CursorIcon::None);
                self.cursor_setup = 1;
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::Default);
                self.cursor_setup = 2;
            }
            // The window otherwise sleeps until the next input, and the second
            // half of the pair would wait for a mouse move.
            ctx.request_repaint();
        }
    }

    /// The window is closing: one last write, so the tabs, the sort and the
    /// window size are current even if nothing was marked dirty since the last
    /// save. The original does the same in `DolphinMainWindow::slotSaveSession`.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Closing the dialog is putting it away: nothing is answered and the
        // process leaves with 1, which is what the portal reads as a cancel.
        // The settings are not touched either.
        if self.pick.is_some() {
            Self::pick_finish(None);
        }
        self.persist(None);
    }
}

// ---------------------------------------------------------------------------
// Small UI helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Status bar wording
// ---------------------------------------------------------------------------

/// The words the original puts in the status bar. `DolphinView::emitStatusBarText`
/// @0x273180 in libdolphinprivate builds three shapes from the message ids that
/// sit in the same library:
///
/// * `0 folders, 0 files` (`0x2bf6ea`) when the folder holds nothing;
/// * `%1 folders` / `%1 files` (`0x2bf6a0`, `0x2bf6b4`, singular written as
///   `1 folder` / `1 file` by the plural form);
/// * `%1, %2 (%3)` (`0x2bf6c4`) for folders + files + size, or `%1 (%2)`
///   (`0x2becea`) when there are only files.
///
/// The size is `KFormat::formatByteSize(value, 1)` — one decimal, as in the
/// capture of the installed program ("15 files (5.7 KiB)").
pub(crate) fn status_counts(folders: usize, files: usize, bytes: u64) -> String {
    if folders == 0 && files == 0 {
        return "0 folders, 0 files".to_string();
    }
    let folder_word = if folders == 1 {
        "1 folder".to_string()
    } else {
        format!("{folders} folders")
    };
    if files == 0 {
        return folder_word;
    }
    let file_word = if files == 1 {
        "1 file".to_string()
    } else {
        format!("{files} files")
    };
    if folders == 0 {
        return format!("{file_word} ({})", fsutil::format_size(bytes));
    }
    format!("{folder_word}, {file_word} ({})", fsutil::format_size(bytes))
}

/// The selection wording from the same function: `%1 folders selected`
/// (`0x1bf658`), `%1 files selected` (`0x1bf67e`), `1 folder selected`
/// (`0x1bf66c`) and `1 file selected` (`0x1bf690`).
///
/// The function runs the *same* composition as the unselected line: folders
/// only → the folder phrase alone (no size), files only → `%1 (%2)` (1becea),
/// both → `%1, %2 (%3)` (0x1bf6c4). So a selection of files always carries the
/// size of the selected files, and a mixed selection reads
/// "1 folder selected, 2 files selected (12.0 KiB)" rather than being collapsed
/// to "%1 items selected" — that string belongs to the Information panel
/// (`FUN_001f76f0` @0x1f76f0), not to the status bar.
pub(crate) fn status_selection(folders: usize, files: usize, bytes: u64) -> String {
    let folder_word = if folders == 1 {
        "1 folder selected".to_string()
    } else {
        format!("{folders} folders selected")
    };
    if files == 0 {
        if folders == 0 {
            return "0 folders, 0 files".to_string();
        }
        return folder_word;
    }
    let file_word = if files == 1 {
        "1 file selected".to_string()
    } else {
        format!("{files} files selected")
    };
    if folders == 0 {
        return format!("{file_word} ({})", fsutil::format_size(bytes));
    }
    format!("{folder_word}, {file_word} ({})", fsutil::format_size(bytes))
}

/// The pressed/hover plate under a toolbar control, shared by all three kinds
/// so an icon button, a button with a word and a split button look the same.
fn toolbar_plate(ui: &egui::Ui, rect: Rect, resp: &egui::Response, active: bool, enabled: bool) {
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::c(63, 70, 77));
    } else if resp.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::row_hover());
    } else if resp.is_pointer_button_down_on() && enabled {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::c(38, 43, 47));
    }
}

/// A toolbar button that can spell out its own verb: the icon stays in a
/// 30 px column and the word follows it. `label` is `None` in a narrow window,
/// where the row falls back to the original's icon-only look.
fn toolbar_word_button(
    ui: &mut egui::Ui,
    glyph: &str,
    label: Option<&str>,
    active: bool,
    enabled: bool,
) -> egui::Response {
    let text_w = label
        .map(|t| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(t.to_string(), FontId::proportional(12.0), theme::text())
                    .size()
                    .x
            })
        })
        .unwrap_or(0.0);
    let width = if label.is_some() {
        TOOLBAR_ICON_W + text_w + TOOLBAR_LABEL_PAD
    } else {
        TOOLBAR_ICON_W
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, TOOLBAR_ICON_W), Sense::click());
    toolbar_plate(ui, rect, &resp, active, enabled);
    let tint = if !enabled {
        theme::text_faint()
    } else if active {
        theme::accent()
    } else {
        theme::text()
    };
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + TOOLBAR_ICON_W * 0.5, rect.center().y),
        Vec2::splat(16.0),
    );
    theme::draw_glyph(ui.painter(), icon_rect, glyph, tint);
    if let Some(text) = label {
        ui.painter().text(
            Pos2::new(rect.left() + TOOLBAR_ICON_W, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(12.0),
            tint,
        );
    }
    resp
}

fn toolbar_button(ui: &mut egui::Ui, glyph: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
    let hovered = resp.hovered() && enabled;
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::row_hover());
    }
    if resp.is_pointer_button_down_on() && enabled {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::c(38, 43, 47));
    }
    theme::draw_glyph(
        ui.painter(),
        rect,
        glyph,
        if enabled { theme::text() } else { theme::text_faint() },
    );
    resp
}

fn toolbar_button_active(ui: &mut egui::Ui, glyph: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::c(63, 70, 77));
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), theme::row_hover());
    }
    theme::draw_glyph(
        ui.painter(),
        rect,
        glyph,
        if active { theme::accent() } else { theme::text() },
    );
    resp
}

fn small_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(13.0))
            .fill(Color32::TRANSPARENT)
            .min_size(Vec2::new(18.0, 18.0)),
    )
}

/// A group heading in the navigation panel that folds its rows away, drawn in
/// the same shape as the Shortcuts heading: a chevron, the name, and how many
/// rows are inside. Returns true when the heading itself was clicked.
fn recent_group_header(ui: &mut egui::Ui, text: &str, expanded: bool, count: usize) -> bool {
    group_header_at(ui, text, expanded, count, 0.0)
}

/// A panel group heading, shifted `indent` px to the right of the panel's own
/// margin.
///
/// The Shortcuts group now holds two groups of its own — *Standard* and
/// *Custom* — and a nested heading drawn at the outer margin would read as a
/// third top-level group. The indent is what makes it a child: the chevron moves
/// in with the words, and the rows under it line up under the words.
fn group_header_at(
    ui: &mut egui::Ui,
    text: &str,
    expanded: bool,
    count: usize,
    indent: f32,
) -> bool {
    ui.add_space(4.0);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(Vec2::new(1.0, 1.0)), CornerRadius::same(3), theme::row_hover());
    }
    let chev = Rect::from_center_size(
        Pos2::new(rect.left() + 8.0 + indent, rect.center().y),
        Vec2::splat(12.0),
    );
    theme::draw_glyph(
        ui.painter(),
        chev,
        if expanded { "chevron_down" } else { "chevron_right" },
        theme::text_dim(),
    );
    ui.painter().text(
        Pos2::new(rect.left() + 19.0 + indent, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(10.5),
        theme::text_dim(),
    );
    if count > 0 {
        ui.painter().text(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{count}"),
            FontId::proportional(10.0),
            theme::text_faint(),
        );
    }
    resp.clicked()
}

/// A muted line where a group has no rows: the original's own emptiness
/// wording, so an empty group never looks like a broken one.
fn quiet_row(ui: &mut egui::Ui, text: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.0),
        theme::text_faint(),
    );
}

fn place_row(
    ui: &mut egui::Ui,
    label: &str,
    icon: theme::PlaceIcon,
    selected: bool,
) -> egui::Response {
    row_impl(ui, label, Some(icon), selected, None)
}

fn tool_row(ui: &mut egui::Ui, label: &str, tooltip: &str, key: Option<&str>) -> bool {
    let resp = row_impl(ui, label, Some(theme::PlaceIcon::Tools), false, key);
    resp.on_hover_text(tooltip).clicked()
}

/// One row of the Shortcuts section, with the key that jumps to it drawn at
/// the right edge of the row. `colour` paints the row's little icon — the flag
/// for a pinned shortcut — in the colour the person chose for it. The colour
/// stays when the row is marked (selected); only its shade is lifted so it
/// reads on the selection band.
fn shortcut_row(
    ui: &mut egui::Ui,
    label: &str,
    icon: theme::PlaceIcon,
    selected: bool,
    key: Option<&str>,
    colour: Option<[u8; 3]>,
) -> egui::Response {
    let tint = colour.map(|c| theme::c(c[0], c[1], c[2]));
    row_tinted(ui, label, Some(icon), selected, key, tint)
}

/// A shortcut row with the two things groups added: an indent (a group's own
/// shortcuts sit one step in from it) and, for a group row, the little fold
/// arrow in front of the same bookmark icon every shortcut carries.
fn shortcut_row_at(
    ui: &mut egui::Ui,
    label: &str,
    icon: theme::PlaceIcon,
    selected: bool,
    key: Option<&str>,
    colour: Option<[u8; 3]>,
    indent: f32,
    fold: Option<bool>,
) -> egui::Response {
    let tint = colour.map(|c| theme::c(c[0], c[1], c[2]));
    row_tinted_at(ui, label, Some(icon), selected, key, tint, indent, fold)
}

/// A "Shortcut Colour" entry inside a context menu: the eight swatches the
/// folder menu offers, plus a way back to the normal colour.
fn colour_menu_item(
    ui: &mut egui::Ui,
    label: &str,
    current: Option<[u8; 3]>,
    pick: &mut Option<(PathBuf, Option<[u8; 3]>)>,
    path: &std::path::Path,
) {
    ui.menu_button(label, |ui| {
        ui.set_min_width(190.0);
        match theme::colour_menu(ui, current) {
            Some(theme::ColourPick::Set(rgb)) => {
                *pick = Some((path.to_path_buf(), Some(rgb)));
                ui.close();
            }
            Some(theme::ColourPick::Clear) => {
                *pick = Some((path.to_path_buf(), None));
                ui.close();
            }
            None => {}
        }
    });
}

/// Heading of the Shortcuts section: a fold arrow, the name, how many
/// shortcuts the person pinned and a "+" button that opens the editor.
fn shortcuts_header(
    ui: &mut egui::Ui,
    expanded: bool,
    pinned: usize,
) -> (bool, bool, bool) {
    ui.add_space(4.0);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(Vec2::new(1.0, 1.0)), CornerRadius::same(3), theme::row_hover());
    }
    let chev = Rect::from_center_size(
        Pos2::new(rect.left() + 8.0, rect.center().y),
        Vec2::splat(12.0),
    );
    theme::draw_glyph(
        ui.painter(),
        chev,
        if expanded { "chevron_down" } else { "chevron_right" },
        theme::text_dim(),
    );
    ui.painter().text(
        Pos2::new(rect.left() + 19.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Shortcuts",
        FontId::proportional(10.5),
        theme::text_dim(),
    );
    if pinned > 0 {
        ui.painter().text(
            Pos2::new(rect.right() - 28.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{pinned} pinned"),
            FontId::proportional(10.0),
            theme::text_faint(),
        );
    }
    let plus_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 11.0, rect.center().y),
        Vec2::splat(18.0),
    );
    let plus = ui.interact(plus_rect, ui.id().with("shortcut_add"), Sense::click());
    if plus.hovered() {
        ui.painter()
            .rect_filled(plus_rect, CornerRadius::same(3), theme::row_hover());
    }
    theme::draw_glyph(
        ui.painter(),
        plus_rect,
        "plus",
        if plus.hovered() { theme::text() } else { theme::text_dim() },
    );
    let mut add_from_menu = false;
    let mut add_group = false;
    resp.context_menu(|ui| {
        ui.set_min_width(210.0);
        if menu_row(ui, "New Group…", "").clicked() {
            add_group = true;
            ui.close();
        }
        if menu_row(ui, "Add Shortcut…", "Ctrl+Shift+S").clicked() {
            add_from_menu = true;
            ui.close();
        }
    });
    let add = plus.on_hover_text("Add Shortcut (Ctrl+Shift+S)").clicked() || add_from_menu;
    (
        resp.on_hover_text("Fold the shortcuts away\nRight-click for a new group")
            .clicked(),
        add,
        add_group,
    )
}

/// The name a delete question shows for one item. The original puts the item's
/// name in the message body as `<filename>%1</filename>`
/// (`KIO::JobUiDelegate::askDeleteConfirmation` @0x1a8a20, kio 6.31.0).
fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The list under a question about several items. The original passes the whole
/// selection to `KMessageBox::warningContinueCancelList`, which lists every name;
/// this keeps the first eight and counts the rest so the box stays a box.
fn name_list(paths: &[PathBuf]) -> String {
    const SHOWN: usize = 8;
    let mut lines: Vec<String> = paths.iter().take(SHOWN).map(|p| display_name(p)).collect();
    if paths.len() > SHOWN {
        lines.push(format!("and {} more", paths.len() - SHOWN));
    }
    format!("{} items:\n{}", paths.len(), lines.join("\n"))
}

/// The "Add Shortcut" row at the bottom of the Shortcuts section.
fn add_row(ui: &mut egui::Ui, label: &str) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(Vec2::new(1.0, 1.0)), CornerRadius::same(3), theme::row_hover());
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 17.0, rect.center().y),
        Vec2::splat(15.0),
    );
    theme::draw_glyph(
        ui.painter(),
        icon_rect,
        "plus",
        if resp.hovered() { theme::text() } else { theme::text_dim() },
    );
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        if resp.hovered() { theme::text() } else { theme::text_dim() },
    );
    resp.on_hover_text("Pins the folder you are looking at (Ctrl+Shift+S)")
        .clicked()
}

/// The two rows whose wording must not promise a question this build no longer
/// asks. The original spells the first without an ellipsis too: its own binary
/// carries `Move to Trash` (0x12f039) and no `Delete Permanently` at all — that
/// one comes from KIO, whose action name has no ellipsis either. The person's
/// rule is that the mark and the key press are the whole action, so a trailing
/// "…" here would be a promise the row does not keep.
pub const DELETE_PERMANENT_LABEL: &str = "Delete Permanently";
pub const EMPTY_TRASH_LABEL: &str = "Empty Trash";

/// A command row inside a menu: the name on the left, its keyboard shortcut
/// on the right, the way the original shows them.
pub fn menu_row(ui: &mut egui::Ui, label: &str, hint: &str) -> egui::Response {
    menu_row_with(ui, label, hint, true)
}

/// A menu row that can be greyed out, for the rows that need something to work
/// on — Cut and Copy with nothing marked, Paste with an empty clipboard. A
/// disabled row still takes its place in the menu but does not react, which is
/// how Explorer shows an unavailable action.
pub fn menu_row_with(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    enabled: bool,
) -> egui::Response {
    let width = ui.available_width().max(140.0);
    // A greyed row senses nothing, so a press on it cannot run the action.
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), sense);
    if !enabled {
        ui.painter().text(
            Pos2::new(rect.left() + 9.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            theme::text_faint().gamma_multiply(0.7),
        );
        if !hint.is_empty() {
            ui.painter().text(
                Pos2::new(rect.right() - 9.0, rect.center().y),
                Align2::RIGHT_CENTER,
                hint,
                FontId::proportional(10.5),
                theme::text_faint().gamma_multiply(0.7),
            );
        }
        return resp;
    }
    if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(2.0, 1.0)),
            CornerRadius::same(3),
            theme::row_sel_active().gamma_multiply(0.9),
        );
    }
    ui.painter().text(
        Pos2::new(rect.left() + 9.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        theme::text(),
    );
    if !hint.is_empty() {
        ui.painter().text(
            Pos2::new(rect.right() - 9.0, rect.center().y),
            Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(10.5),
            theme::text_faint(),
        );
    }
    resp
}

/// The colour a place or shortcut glyph is drawn in.
///
/// A marked row keeps the colour the person gave it: the selection band gets
/// the same hue lifted towards white (see `theme::SELECTION_LIFT`). Rows with
/// no colour keep the usual blue-grey place colour, also lifted, instead of
/// turning white — so nothing loses its colour when it is marked.
fn place_icon_colour(selected: bool, tint: Option<Color32>) -> Color32 {
    let base = tint.unwrap_or(theme::place());
    if selected {
        theme::selection_tint(base)
    } else {
        base
    }
}

fn row_impl(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<theme::PlaceIcon>,
    selected: bool,
    key: Option<&str>,
) -> egui::Response {
    row_tinted(ui, label, icon, selected, key, None)
}

fn row_tinted(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<theme::PlaceIcon>,
    selected: bool,
    key: Option<&str>,
    tint: Option<Color32>,
) -> egui::Response {
    row_tinted_at(ui, label, icon, selected, key, tint, 0.0, None)
}

/// The row itself. `indent` moves the whole row's content right (a shortcut
/// inside a group sits one step in), and `fold` draws the disclosure arrow a
/// group carries — down when it is open, right when it is folded — in front of
/// its icon, the same way the panel's section headings do.
fn row_tinted_at(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<theme::PlaceIcon>,
    selected: bool,
    key: Option<&str>,
    tint: Option<Color32>,
    indent: f32,
    fold: Option<bool>,
) -> egui::Response {
    let width = ui.available_width();
    // Drag senses as well as clicks: the shortcut rows are dragged into a new
    // order, and egui only reports a drag for a row that asked for one. A press
    // and release without movement is still a click.
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click_and_drag());
    if selected {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(1.0, 1.0)),
            CornerRadius::same(3),
            theme::row_sel_active().gamma_multiply(0.75),
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(1.0, 1.0)),
            CornerRadius::same(3),
            theme::row_hover(),
        );
    }
    let mut text_x = rect.left() + indent + 8.0;
    if let Some(open) = fold {
        let chev = Rect::from_center_size(
            Pos2::new(rect.left() + indent + 8.0, rect.center().y),
            Vec2::splat(12.0),
        );
        theme::draw_glyph(
            ui.painter(),
            chev,
            if open { "chevron_down" } else { "chevron_right" },
            if selected || resp.hovered() { theme::text() } else { theme::text_dim() },
        );
        text_x = rect.left() + indent + 13.0;
    }
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            Pos2::new(text_x + 9.0, rect.center().y),
            Vec2::splat(17.0),
        );
        theme::draw_place_icon(
            ui.painter(),
            icon_rect,
            icon,
            place_icon_colour(selected, tint),
        );
        text_x += 24.0;
    }
    // The shortcut badge takes its own little space at the right edge, so the
    // name is shortened around it rather than underneath it.
    let key_w = key.map(|k| k.chars().count() as f32 * 5.0 + 12.0).unwrap_or(0.0);
    let font = FontId::proportional(12.5);
    let text = theme::elide(ui, label, rect.right() - text_x - 9.0 - key_w, font.clone());
    ui.painter().text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        if selected { theme::on_band() } else { theme::text() },
    );
    if let Some(k) = key {
        let badge = Rect::from_min_max(
            Pos2::new(rect.right() - key_w - 6.0, rect.center().y - 8.5),
            Pos2::new(rect.right() - 6.0, rect.center().y + 8.5),
        );
        ui.painter().rect_filled(
            badge,
            CornerRadius::same(3),
            theme::key_badge(selected),
        );
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            k,
            FontId::monospace(9.0),
            if selected { theme::text() } else { theme::text_dim() },
        );
    }
    resp
}

pub fn spawn_folder_window(path: &std::path::Path) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

fn copy_dir(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let rd = std::fs::read_dir(src).map_err(|e| e.to_string())?;
    for item in rd.flatten() {
        let from = item.path();
        let to = dst.join(item.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn sort_search_results(entries: &mut [fsutil::Entry], key: state::SortKey, asc: bool) {
    entries.sort_by(|a, b| {
        if a.is_dir != b.is_dir {
            return if a.is_dir {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        let ord = match key {
            state::SortKey::Name => fsutil::name_cmp(&a.name, &b.name),
            state::SortKey::Size => a.size.cmp(&b.size),
            state::SortKey::Type => a.type_label().cmp(&b.type_label()),
            state::SortKey::Modified => a.modified.cmp(&b.modified),
        };
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

/// The name a copy takes in `dest`: the item's own name, then `name (1)`,
/// `name (2)`… when that is taken — the suggestion the desktop's own rename
/// dialog makes. Pasting, dropping and both copy rows go through this, so none
/// of them can overwrite anything and none can surprise another.
fn free_target(dest: &Path, src: &Path) -> PathBuf {
    copymove::free_target(dest, src)
}

/// A Windows GUI program is built without a console, so `--selftest` and
/// `--pick` would print into nothing. Attaching to the console the program was
/// started from restores them; the call is best-effort, since a launch from the
/// desktop has no parent console and does not want one. Rust reads the standard
/// handles lazily, so this must be the first thing that runs.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

fn main() -> eframe::Result<()> {
    attach_console();
    let mut screenshot: Option<PathBuf> = None;
    let mut start_dir: Option<PathBuf> = None;
    let mut start_zoom: Option<u8> = None;
    let mut start_view: Option<usize> = None;
    // `--keep-settings` takes the picture with the saved settings instead of
    // factory ones: the person's own shortcuts, colours and layout.
    let mut keep_settings = false;
    // Added feature: start in the picture gallery, or straight in the viewer on
    // a named picture (with `--play` running its slideshow).
    let mut start_pictures = false;
    // `--space`: open the disk-usage window on the first frame.
    let mut start_space = false;
    let mut start_findtext: Option<String> = None;
    // Added feature captures: `--compress` opens the new archive window on the
    // folder; `--extract <archive>` opens the unpack window on that file.
    let mut start_compress = false;
    let mut start_extract: Option<PathBuf> = None;
    let mut start_resize: Option<PathBuf> = None;
    let mut start_crop: Option<PathBuf> = None;
    let mut start_convert: Option<PathBuf> = None;
    // Added feature capture: `--copy-chooser copy|move` opens the Copy To… /
    // Move To… window on the first frame.
    let mut start_copy_chooser: Option<copymove::Mode> = None;
    // Added feature: `--drag-out <file>…` starts the drag that hands those files
    // to another program without a mouse — how the hand-over is checked.
    let mut start_dragout: Vec<PathBuf> = Vec::new();
    let mut start_find: Option<String> = None;
    let mut start_deep = false;
    // `--below`: the picture wall looking inside the folders below.
    let mut start_below = false;
    let mut start_menu = false;
    let mut open_with_file: Option<PathBuf> = None;
    // Deep-pass captures: open the Sort By popup on the first frame, or open the
    // window already sorted by one key so the direction each key starts in can be
    // seen (see MECHANICS.md, "The Sort By menu, read out of the code").
    let mut start_sort_menu = false;
    let mut start_sort: Option<state::SortKey> = None;
    let mut trash_demo: Option<PathBuf> = None;
    // Window size, so a narrow layout can be looked at (and checked) without a
    // mouse: `--size 980x700`.
    let mut window_size: Option<[f32; 2]> = None;
    let mut start_viewer: Option<(PathBuf, bool)> = None;
    let mut play = false;
    let mut start_compare: Option<gallery::CompareMode> = None;
    let mut start_thumbs: Option<f32> = None;
    let mut start_dims = false;
    // Opens the viewer's details panel on the first picture; the panel is shut
    // unless this asks for it.
    let mut start_details = false;
    // Added feature: open in light mode without touching the saved setting.
    let mut light_flag = false;
    // Added feature: `--pick` — the window is a file dialog, and this is what it
    // was asked for. Read before anything is drawn, because the filter belongs
    // to the first listing that is read.
    let mut pending_pick: Option<pick::Pick> = None;
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        std::process::exit(selftest::run());
    }
    // Added feature, asked for: drag and drop in both directions. Both need the
    // X11 side of the toolkit — winit has no drag code at all on Wayland, as a
    // destination or as a source — so on a Wayland session that also offers X
    // (XWayland) the window is opened as an X11 one. KWin bridges drags in both
    // directions between its X11 and Wayland programs, so a Wayland-native
    // program on the other end still works. `DOLPHINCRAFT_BACKEND=wayland` keeps
    // the compositor's own path, at the cost of the two drags.
    if cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_some() {
        let keep_wayland = std::env::var("DOLPHINCRAFT_BACKEND")
            .map(|choice| choice.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false);
        if !keep_wayland {
            std::env::remove_var("WAYLAND_DISPLAY");
        }
    }
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" | "-s" => {
                if i + 1 < args.len() {
                    screenshot = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            "--dir" | "-d" => {
                if i + 1 < args.len() {
                    start_dir = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            // Handy for pictures and for anyone starting the window at a
            // particular size: --zoom 8, --view icons|compact|details.
            "--zoom" | "-z" => {
                if i + 1 < args.len() {
                    start_zoom = args[i + 1].parse::<u8>().ok();
                    i += 1;
                }
            }
            "--view" | "-v" => {
                if i + 1 < args.len() {
                    start_view = match args[i + 1].to_ascii_lowercase().as_str() {
                        "icons" | "0" => Some(0),
                        "compact" | "1" => Some(1),
                        _ => Some(2),
                    };
                    i += 1;
                }
            }
            "--size" => {
                if i + 1 < args.len() {
                    if let Some((w, h)) = args[i + 1].split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                            window_size = Some([w, h]);
                        }
                    }
                    i += 1;
                }
            }
            "--find" => {
                if i + 1 < args.len() {
                    start_find = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--deep" => start_deep = true,
            "--menu" => start_menu = true,
            // Opens the "Other Application…" chooser on the first frame, with
            // this file, so the chooser can be photographed without a mouse.
            "--open-with" => {
                if i + 1 < args.len() {
                    open_with_file = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            // Moves a folder's contents to the Trash once so the Undo toast can be
            // photographed; see the comment on `pending_trash_demo`.
            "--trash-demo" => {
                if i + 1 < args.len() {
                    trash_demo = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            "--keep-settings" => {
                keep_settings = true;
            }
            "--pictures" | "--gallery" => start_pictures = true,
            // Added feature: open *Manage Disk Space Usage* on the first frame,
            // so the window can be photographed without a mouse.
            "--space" => start_space = true,
            // Added feature: open *Find in Files* on the first frame with the
            // phrase given, for photographs and for a shortcut of one's own.
            "--findtext" => {
                if i + 1 < args.len() {
                    start_findtext = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            // The two added archive windows, for photographs and for anyone
            // who wants to open them straight away.
            "--compress" => start_compress = true,
            // Added feature: open the Copy To… / Move To… window, for
            // photographs and for anyone who wants it straight away.
            "--copy-chooser" => {
                start_copy_chooser = Some(match args.get(i + 1).map(|s| s.as_str()) {
                    Some("move") => copymove::Mode::Move,
                    _ => copymove::Mode::Copy,
                });
                if matches!(args.get(i + 1).map(|s| s.as_str()), Some("move") | Some("copy")) {
                    i += 1;
                }
            }
            "--extract" => {
                if i + 1 < args.len() {
                    start_extract = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            // Added this round: open the resize window on this picture (the
            // folder it sits in is shown behind it), for photographs and for
            // anyone who wants it straight away.
            "--crop" => {
                if i + 1 < args.len() {
                    let picture = PathBuf::from(&args[i + 1]);
                    if start_dir.is_none() {
                        if let Some(parent) = picture.parent() {
                            start_dir = Some(parent.to_path_buf());
                        }
                    }
                    start_crop = Some(picture);
                    i += 1;
                }
            }
            "--resize" => {
                if i + 1 < args.len() {
                    let picture = PathBuf::from(&args[i + 1]);
                    if start_dir.is_none() {
                        if let Some(parent) = picture.parent() {
                            start_dir = Some(parent.to_path_buf());
                        }
                    }
                    start_resize = Some(picture);
                    i += 1;
                }
            }
            // Added feature, asked for: `--convert-mp3 <file>` opens the MP3
            // window on that file (its folder is shown behind it), for
            // photographs and for anyone who wants it straight away.
            "--convert-mp3" => {
                if i + 1 < args.len() {
                    let audio = PathBuf::from(&args[i + 1]);
                    if start_dir.is_none() {
                        if let Some(parent) = audio.parent() {
                            start_dir = Some(parent.to_path_buf());
                        }
                    }
                    start_convert = Some(audio);
                    i += 1;
                }
            }
            // Added feature: `--drag-out <file>…` takes the files that follow
            // and starts the hand-over at once. It is how the drag is checked
            // without a mouse, and it is there for a script that wants it too.
            "--drag-out" => {
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    start_dragout.push(PathBuf::from(&args[i]));
                    i += 1;
                }
                continue;
            }
            "--below" => start_below = true,
            "--dims" => start_dims = true,
            "--details" => start_details = true,
            "--light" => light_flag = true,
            // Added feature: the window as a file dialog. Everything after it
            // shapes what is asked for; the answer goes to stdout.
            "--pick" => {
                let pick = pick::Pick::new(match args.get(i + 1).map(|s| s.as_str()) {
                    Some("save") | Some("save-file") => pick::Mode::Save,
                    _ => pick::Mode::Open,
                });
                if matches!(args.get(i + 1).map(|s| s.as_str()), Some("save") | Some("save-file") | Some("open") | Some("open-file")) {
                    i += 1;
                }
                pending_pick = Some(pick);
            }
            "--folder" | "--directory" => {
                if let Some(p) = pending_pick.as_mut() {
                    p.folder = true;
                    p.accept = "Select Folder".to_string();
                    if p.title == "Open a file" {
                        p.title = "Select a folder".to_string();
                    }
                }
            }
            "--multi" | "--multiple" => {
                if let Some(p) = pending_pick.as_mut() {
                    p.multi = true;
                }
            }
            "--name" => {
                if i + 1 < args.len() {
                    if let Some(p) = pending_pick.as_mut() {
                        p.name = args[i + 1].clone();
                        p.name_touched = !p.name.is_empty();
                    }
                    i += 1;
                }
            }
            "--title" => {
                if i + 1 < args.len() {
                    if let Some(p) = pending_pick.as_mut() {
                        p.title = args[i + 1].clone();
                    }
                    i += 1;
                }
            }
            // A filter row, as "Label:*.png;*.jpg". Repeated for each row, in
            // the order the program that asked wants them shown.
            "--filter" => {
                if i + 1 < args.len() {
                    if let Some(row) = pick::parse_filter(&args[i + 1]) {
                        if let Some(p) = pending_pick.as_mut() {
                            p.filters.push(row);
                        }
                    }
                    i += 1;
                }
            }
            "--play" | "--slideshow" => play = true,
            "--compare" => {
                start_compare = Some(match args.get(i + 1).map(|s| s.as_str()) {
                    Some("split") => gallery::CompareMode::Split,
                    Some("overlay") => gallery::CompareMode::Overlay,
                    Some("side") => gallery::CompareMode::Side,
                    _ => gallery::CompareMode::Side,
                });
                if matches!(
                    args.get(i + 1).map(|s| s.as_str()),
                    Some("split") | Some("overlay") | Some("side")
                ) {
                    i += 1;
                }
            }
            "--thumbs" => {
                if i + 1 < args.len() {
                    start_thumbs = args[i + 1].parse::<f32>().ok();
                    i += 1;
                }
            }
            "--viewer" => {
                if i + 1 < args.len() {
                    start_viewer = Some((PathBuf::from(&args[i + 1]), play));
                    i += 1;
                }
            }
            other => {
                if start_dir.is_none() {
                    let p = PathBuf::from(other);
                    if p.is_dir() {
                        start_dir = Some(p);
                    }
                }
            }
        }
        i += 1;
    }

    // `--drag-out`: hand the files over, say how it went, and leave. This is the
    // route the check takes, since a drag cannot be driven from a script in any
    // other way.
    if !start_dragout.is_empty() {
        match dragout::Drag::start(start_dragout) {
            Ok(mut drag) => loop {
                if let Some(outcome) = drag.poll() {
                    println!(
                        "drag: {} file(s) offered, {} transfer(s) served, took_drop={}, acknowledged={}",
                        outcome.files, outcome.delivered, outcome.took_drop, outcome.acknowledged
                    );
                    if let Some(why) = outcome.reason {
                        eprintln!("drag: {why}");
                        std::process::exit(2);
                    }
                    std::process::exit(if outcome.delivered > 0 { 0 } else { 1 });
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            },
            Err(why) => {
                eprintln!("drag: {why}");
                std::process::exit(2);
            }
        }
    }

    // The window opens the size it was left, as the original's saved window state
    // does. A capture keeps the fixed size so the picture is the same every run,
    // and `--size` still wins.
    let startup_size = window_size.or_else(|| {
        if screenshot.is_some() {
            return None;
        }
        Config::load()
            .window_px
            .filter(|s| s[0] >= 640.0 && s[1] >= 400.0)
    });
    // The window also opens where it was left. A capture is taken at a fixed
    // size and place so the picture is the same every run.
    let startup_pos = if screenshot.is_some() {
        None
    } else {
        startup_position(&Config::load())
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(startup_size.unwrap_or([1440.0, 900.0]))
        .with_min_inner_size([880.0, 540.0])
        // The window draws its own title row: the tab strip *is* the title bar
        // (as asked — "can these 2 lines be presented as one?"). The compositor
        // is told not to draw one, and `App::window_frame` puts back what that
        // takes away: the three window buttons, dragging, double click to
        // maximize, the resize edges and a one-pixel frame.
        .with_decorations(false)
        // The window title is the name the person sees in the task switcher now
        // that the bar is ours. Renamed from the original program's name to this
        // build's own name, as asked.
        .with_title(APP_NAME)
        .with_app_id("dolphincraft");
    if let Some(pos) = startup_pos {
        viewport = viewport.with_position(egui::Pos2::new(pos[0], pos[1]));
    }
    // A capture has to finish on its own, without anyone watching the window.
    // Wayland only hands a program a new frame when the compositor says the
    // surface is on screen, so a capture started from a service, a script or a
    // window that is not the one in front stops dead after the first frames and
    // never saves anything. X11 draws on request, so when a capture is asked for
    // and the desktop also offers X (XWayland on a Wayland session), the window
    // is opened as an X11 one. An ordinary run keeps the compositor's own path.
    if screenshot.is_some() && std::env::var_os("DISPLAY").is_some() {
        std::env::remove_var("WAYLAND_DISPLAY");
    }
    // Nothing may wait forever for a picture: if the window never presents, the
    // run says so and leaves instead of hanging. 120 frames take about a second
    // even at the largest window size, so a minute is generous.
    if let Some(path) = screenshot.clone() {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(60));
            eprintln!(
                "screenshot: the window never finished drawing, so no picture was saved to {}",
                path.display()
            );
            std::process::exit(3);
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let shot = screenshot.clone();
    let viewer_arg = start_viewer.clone().map(|(path, _)| (path, play));
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let mut app = App::new(
                cc,
                start_dir.clone(),
                shot.clone(),
                start_zoom,
                start_view,
                keep_settings,
                viewer_arg.clone(),
                start_pictures,
                start_thumbs,
                start_compare,
                start_dims,
                start_find,
                start_deep,
                start_menu,
                start_details,
                light_flag,
                start_below,
            );
            app.pending_trash_demo = trash_demo.clone();
            app.pending_open_with = open_with_file.clone();
            // `--pick`: the window is a dialog from its first frame — the
            // listing is narrowed to the types that were asked for before the
            // first paint, so the picture and the answer cannot disagree.
            app.pick = pending_pick.clone();
            if app.pick.is_some() {
                app.pick_apply();
            }
            if start_space {
                app.pending_space = Some(app.pane().current_dir());
            }
            app.pending_findtext = start_findtext.clone();
            if start_compress {
                app.pending_compress = Some(app.pane().current_dir());
            }
            app.pending_extract = start_extract.clone();
            app.pending_resize = start_resize.clone();
            app.pending_crop = start_crop.clone();
            app.pending_convert = start_convert.clone();
            app.pending_copy_chooser = start_copy_chooser;
            Ok(Box::new(app))
        }),
    )
}
