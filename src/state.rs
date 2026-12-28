//! Per-tab, per-pane state: history, listing, selection, sorting, zoom.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::fsutil::{self, Entry};
use crate::search::{SearchFilters, SearchSession};
use crate::theme;

pub const TRASH_URI: &str = "trash:/";

/// Wheel delta that makes the original change the zoom by one step.
///
/// `DolphinView::wheelEvent` @0x272710 in libdolphinprivate.so.6 only acts when
/// the event carries `Qt::ControlModifier`, sums the incoming wheel delta in
/// the view object (this+0xcc) and calls `slotIncreaseZoom` / `slotDecreaseZoom`
/// once per ±0x78 = 120 units, subtracting those 120 from the sum and keeping
/// the rest for the next event. 120 units is one wheel notch in Qt (an eighth
/// of a degree per unit), so one notch is one zoom step. The step itself is
/// `setZoomLevel(level ± 1)` (`slotIncreaseZoom` @0x284b00), clamped to 0..=16
/// by `DolphinItemListView::setZoomLevel` @0x26dec0.
pub const WHEEL_UNITS_PER_STEP: f32 = 120.0;

/// Add one frame's worth of Ctrl+wheel delta (in Qt's 1/8-degree units) to the
/// running total and return how many zoom steps that buys, keeping the
/// leftover in `acc` exactly as the original does.
pub fn wheel_zoom_steps(acc: &mut f32, delta_units: f32) -> i32 {
    *acc += delta_units;
    let mut steps = 0;
    while *acc >= WHEEL_UNITS_PER_STEP {
        *acc -= WHEEL_UNITS_PER_STEP;
        steps += 1;
    }
    while *acc <= -WHEEL_UNITS_PER_STEP {
        *acc += WHEEL_UNITS_PER_STEP;
        steps -= 1;
    }
    steps
}

/// Turn one egui wheel event into Qt's wheel units. A line-based event (a real
/// mouse wheel, one line per notch) is 120 units; a pixel-based event (a
/// touchpad or a smooth-scrolling mouse) is converted with egui's own
/// 40 points per line, so a 40-pixel glide is one notch as well.
pub fn wheel_units(unit: egui::MouseWheelUnit, delta_y: f32) -> f32 {
    match unit {
        egui::MouseWheelUnit::Line => delta_y * WHEEL_UNITS_PER_STEP,
        egui::MouseWheelUnit::Point => delta_y * (WHEEL_UNITS_PER_STEP / 40.0),
        egui::MouseWheelUnit::Page => delta_y * WHEEL_UNITS_PER_STEP * 3.0,
    }
}

/// Cut/copy buffer shared by every tab (as in the original, Ctrl+C / Ctrl+X
/// then Ctrl+V in any view).
#[derive(Clone, Default)]
pub struct Clipboard {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

impl Clipboard {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
    pub fn clear(&mut self) {
        self.paths.clear();
        self.cut = false;
    }
}

/// Where a typed or pasted address leads.
pub enum Location {
    Folder(PathBuf),
    File(PathBuf),
}

/// Turn whatever the person typed or pasted into a location. A pasted address
/// may be quoted, may arrive as a `file://` link, may start with `~`, and may
/// point at a file rather than a folder (the original opens the folder and
/// selects the file — see `Pane::apply_pending_select`).
pub fn resolve_location(raw: &str) -> Result<Location, String> {
    let text = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == ' ')
        .to_string();
    if text.is_empty() {
        return Err("Type or paste a location first.".to_string());
    }
    let text = match text.strip_prefix("file://") {
        Some(rest) => percent_decode(rest),
        None => text,
    };
    if text == "trash:" || text == "trash:/" || text.starts_with("trash:/") {
        return Ok(Location::Folder(PathBuf::from(TRASH_URI)));
    }
    let expanded = if text == "~" {
        fsutil::home_dir()
    } else if let Some(rest) = text.strip_prefix("~/") {
        fsutil::home_dir().join(rest)
    } else if text == "$HOME" {
        fsutil::home_dir()
    } else if let Some(rest) = text.strip_prefix("$HOME/") {
        fsutil::home_dir().join(rest)
    } else {
        PathBuf::from(&text)
    };
    if expanded.is_dir() {
        return Ok(Location::Folder(expanded));
    }
    if expanded.is_file() {
        return Ok(Location::File(expanded));
    }
    Err(format!("There is nothing at \u{201c}{text}\u{201d}."))
}

/// `%20` and friends, as they appear in a `file://` link copied from a browser.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Icons,
    Compact,
    Details,
}

/// The four views that each remember their own zoom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZoomKind {
    Icons,
    Compact,
    Details,
    Pictures,
}

impl ZoomKind {
    pub fn label(self) -> &'static str {
        match self {
            ZoomKind::Icons => "icons",
            ZoomKind::Compact => "compact",
            ZoomKind::Details => "details",
            ZoomKind::Pictures => "picture view",
        }
    }
}

impl ViewMode {
    pub fn index(self) -> usize {
        match self {
            ViewMode::Icons => 0,
            ViewMode::Compact => 1,
            ViewMode::Details => 2,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Icons => "Icons",
            ViewMode::Compact => "Compact",
            ViewMode::Details => "Details",
        }
    }
    pub fn all() -> [ViewMode; 3] {
        [ViewMode::Icons, ViewMode::Compact, ViewMode::Details]
    }
    pub fn from_index(i: usize) -> ViewMode {
        match i {
            0 => ViewMode::Icons,
            1 => ViewMode::Compact,
            _ => ViewMode::Details,
        }
    }
}

/// Added feature, asked for by the person: the view that suits what a folder
/// holds. Three counted kinds, and the one that is what the folder *mostly*
/// holds decides the view:
///
/// - pictures outnumber both the folders and the other files → the picture wall
///   (`pictures` = true, the wall is not a `ViewMode`);
/// - otherwise more folders than other files → the icon grid;
/// - otherwise more other files than folders → the details list;
/// - otherwise (equal, or an empty folder) → the icon grid, the factory view.
///
/// Images are counted apart from `files`, so a folder of 50 photos with two
/// sub-folders is a picture folder, not a folder of files. The test is one
/// function so `--selftest` can hold the truth table instead of the UI.
pub fn view_for_contents(folders: usize, files: usize, images: usize) -> (ViewMode, bool) {
    if images > folders && images > files {
        return (ViewMode::Icons, true);
    }
    if folders > files {
        return (ViewMode::Icons, false);
    }
    if files > folders {
        return (ViewMode::Details, false);
    }
    (ViewMode::Icons, false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Type,
    Modified,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Name => "Name",
            SortKey::Size => "Size",
            SortKey::Type => "Type",
            SortKey::Modified => "Modified",
        }
    }

    /// The role name the original files this key under. Every sortable column in
    /// `KFileItemModel` is a `QByteArray` role, and the Sort By menu stores that
    /// role in the action's data (`QAction::setData`, `createFileItemRolesActionGroup`
    /// @0x28d3f0 in libdolphinprivate.so.6); `Name` is the role `name`, the size
    /// column is `size`, the type column is `type`, and the date column is
    /// `modificationtime` — the first entry of the "sort descending" role table
    /// at 0x2f3960.
    pub fn role(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Size => "size",
            SortKey::Type => "type",
            SortKey::Modified => "modificationtime",
        }
    }

    /// Position in the menu, which is also the index into the per-key direction
    /// memory (`Pane::preferred_desc`).
    pub fn index(self) -> usize {
        match self {
            SortKey::Name => 0,
            SortKey::Size => 1,
            SortKey::Type => 2,
            SortKey::Modified => 3,
        }
    }

    /// The inverse of `index`, used when the settings file is read back.
    pub fn from_index(i: usize) -> SortKey {
        match i {
            1 => SortKey::Size,
            2 => SortKey::Type,
            3 => SortKey::Modified,
            _ => SortKey::Name,
        }
    }

    /// Which way a key sorts the first time it is picked.
    ///
    /// `DolphinView::defaultSortOrderForRole` @0x273910 builds one static set of
    /// role names and answers "is this role in it". The set is built from the
    /// pointer table at 0x2f3960 (16 pointers, up to `PTR_FUN_002f39e0`) and holds
    /// exactly:
    ///
    /// modificationtime, creationtime, accesstime, deletiontime, imageDateTime,
    /// releaseYear, size, width, height, pageCount, wordCount, lineCount,
    /// rating, duration, bitrate
    ///
    /// (the sixteenth pointer lands inside the string "Color Space" and reads
    /// "ace", so it never matches a role). A member of that set starts
    /// **Descending**; every other role — `name`, `type`, `permissions`, `path`,
    /// `tags` … — starts **Ascending**. That is why picking Size or Modified in
    /// the original shows the biggest file or the newest date first, while Name
    /// and Type start at A and at the first type.
    pub fn descends_first(self) -> bool {
        match self {
            SortKey::Size | SortKey::Modified => true,
            SortKey::Name | SortKey::Type => false,
        }
    }
}

/// How two names are compared when sorting by name.
///
/// The original offers exactly three, as three radio buttons on the Sort page
/// of the View Properties dialog (`FUN_001e5750` @0x1e5750 in `/usr/bin/dolphin`).
/// Read out of that function's three `QRadioButton` constructions, in the order
/// the rows are laid out:
///
/// | row | text | string address |
/// | --- | --- | --- |
/// | 1 | `Natural` | 0x12eaf2 |
/// | 2 | `Alphabetical, case insensitive` | 0x1372e0 |
/// | 3 | `Alphabetical, case sensitive` | 0x12eafa |
///
/// `Natural` is the one the rebuild had hard-wired; the other two were missing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameSort {
    Natural,
    CaseInsensitive,
    CaseSensitive,
}

impl NameSort {
    /// The exact label the original prints, used both in the menu and in the
    /// "Sort by" row of the app menu.
    pub fn label(self) -> &'static str {
        match self {
            NameSort::Natural => "Natural",
            NameSort::CaseInsensitive => "Alphabetical, case insensitive",
            NameSort::CaseSensitive => "Alphabetical, case sensitive",
        }
    }

    pub fn index(self) -> usize {
        match self {
            NameSort::Natural => 0,
            NameSort::CaseInsensitive => 1,
            NameSort::CaseSensitive => 2,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => NameSort::CaseInsensitive,
            2 => NameSort::CaseSensitive,
            _ => NameSort::Natural,
        }
    }

    /// Compare two names the way the chosen mode does. The natural mode is the
    /// one `fsutil::name_cmp` already implements (digit runs compared by value);
    /// the two alphabetical modes are plain code-unit order, differing only in
    /// whether case is folded first. A case-insensitive tie falls back to the
    /// exact strings so the order stays total and stable.
    pub fn compare(self, a: &str, b: &str) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match self {
            NameSort::Natural => crate::fsutil::name_cmp(a, b),
            NameSort::CaseSensitive => a.cmp(b),
            NameSort::CaseInsensitive => {
                let (la, lb) = (a.to_lowercase(), b.to_lowercase());
                la.cmp(&lb).then_with(|| a.cmp(b))
            }
        }
    }
}

pub struct RenameState {
    pub index: usize,
    pub text: String,
    pub focus: bool,
    /// How many characters of `text` the field picks out when it opens. Zero
    /// means all of them.
    ///
    /// The original opens the field on the whole name and picks out the part
    /// before the extension, so typing over a picture keeps its `.png`. Handing
    /// the field a stemless name instead (the old way) renamed `square.jpg` to
    /// whatever was typed with no extension at all, which no longer opens as a
    /// picture.
    pub select: usize,
}

impl RenameState {
    /// The field for an item that already has a name: the whole name in the box,
    /// the part before the extension picked out.
    pub fn for_name(index: usize, name: &str, is_dir: bool) -> Self {
        RenameState {
            index,
            text: name.to_string(),
            focus: false,
            select: if is_dir { 0 } else { stem_len(name) },
        }
    }
}

/// Characters before a file's extension — the span the original's F2 picks out.
/// A dot file (`.bashrc`) and a name with no dot have no extension to keep, so
/// the whole name is the span.
pub fn stem_len(name: &str) -> usize {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].chars().count(),
        _ => 0,
    }
}


/// Added feature, asked for: an item being carried onto a folder in the same
/// view. A press that passes `dragout::far_enough` starts it; letting go over a
/// folder row moves the items there (Ctrl copies), and carrying the pointer out
/// of the window hands the drag to another program exactly as before.
#[derive(Clone, Debug)]
pub struct DragPickup {
    /// The row the press began on, for tracing only.
    pub from: usize,
    /// The items carried: the marked ones, or just this row's.
    pub paths: Vec<PathBuf>,
    /// The first item's kind, for the little icon that follows the pointer.
    pub kind: crate::fsutil::Kind,
    /// The folder row under the pointer, when it is one that can take them.
    pub over: Option<usize>,
}

pub enum Request {
    Navigate(PathBuf),
    NavigateOther(PathBuf),
    OpenInNewTab(PathBuf),
    OpenInSplit(PathBuf),
    AddBookmark(String, PathBuf),
    RemoveBookmark(PathBuf),
    Properties(Vec<PathBuf>),
    Trash(Vec<PathBuf>),
    Restore(Vec<PathBuf>),
    DeletePermanent(Vec<PathBuf>),
    /// Added: empty the Trash, the action the original's `Empty Trash` row runs.
    EmptyTrash,
    /// Added: put every remembered choice back to its factory default and forget
    /// the tabs of the last run. The original has no such row — it expects the
    /// person to walk its settings pages — but a single row is what "start over"
    /// means in a window that keeps everything by itself.
    ForgetSettings,
    BulkRename(Vec<PathBuf>),
    QuickLook(PathBuf),
    /// The active directory's *Create New* rows: a folder or an empty text
    /// file, made in `dir`.
    NewItem(crate::NewKind, PathBuf),
    Rename(PathBuf, String),
    OpenTerminal(PathBuf),
    CopyToOther(bool),
    /// Added feature: *Copy To…* / *Move To…* — the same work, into a folder the
    /// person names in the small window instead of the other view.
    CopyToChosen {
        mode: crate::copymove::Mode,
        paths: Vec<PathBuf>,
        dest: PathBuf,
    },
    /// Added feature: open that window on the marked items.
    OpenCopyChooser(crate::copymove::Mode),
    Duplicate(Vec<PathBuf>),
    FolderSize(Vec<PathBuf>),
    /// Added feature: give folders a colour of the person's choosing (`None`
    /// clears it back to the normal one).
    FolderColor(Vec<PathBuf>, Option<[u8; 3]>),
    /// Added feature: show this picture in the full-window viewer adopted from
    /// the image browser. The flag starts its slideshow at once.
    OpenViewer(PathBuf, bool),
    /// Added feature: the gallery's thumbnail size or caption switches changed,
    /// so the choice is worth remembering.
    GalleryChanged,
    /// Added feature: open these files in a named program (the id of its
    /// `.desktop` entry). `remember` puts the choice into the desktop's own
    /// `mimeapps.list` — that is what the original's "Remember application
    /// association" box does.
    OpenWith {
        id: String,
        paths: Vec<PathBuf>,
        remember: Option<String>,
    },
    /// Added feature: the chooser behind "Other Application…".
    OpenWithChoose(Vec<PathBuf>),
    /// Added feature: *Manage Disk Space Usage* — add up everything below this
    /// folder and show what takes the room.
    SpaceUsage(PathBuf),
    /// Added feature: *Compress* — turn these items into one ZIP in that folder.
    Compress(Vec<PathBuf>, PathBuf),
    /// Added feature: *Extract* — unpack this archive next to itself.
    Extract(PathBuf),
    /// Added feature, asked for this round: *Resize Image…* — scale these
    /// pictures to a size given in megapixels, keeping each one's shape.
    Resize(Vec<PathBuf>),
    /// Added feature, asked for: *Join Images* — put these pictures together as
    /// one new picture beside the first, in the order the rows are shown, either
    /// side by side (H) or one above the other (V).
    JoinImages(Vec<PathBuf>, crate::imagejoin::Direction),
    /// Added feature, asked for: *Crop Image* — cut these pictures down to a
    /// frame drawn on each of them, a new file beside each source.
    CropImages(Vec<PathBuf>),
    /// Added feature, asked for: *Rotate Image (CW)* / *Rotate Image (CCW)* —
    /// turn each of these pictures a quarter turn and write a copy beside it,
    /// the direction being the second half of the request.
    RotateImages(Vec<PathBuf>, crate::imagerotate::Turn),
    /// Added feature, asked for: *Convert to MP3…* — encode these audio files
    /// as MP3 beside themselves, at the bitrate the window asks for.
    ConvertToMp3(Vec<PathBuf>),
    /// Added feature, asked for: hand these files to another program as a drag
    /// the person is making — the window follows the pointer until they let go.
    DragOut(Vec<PathBuf>),
    /// Added feature, asked for: an item dragged out of the list and let go over
    /// a folder in the same view. `copy` is true while Ctrl was held; the
    /// ordinary gesture moves the items, as the original does.
    DropInto {
        paths: Vec<PathBuf>,
        dest: PathBuf,
        copy: bool,
    },
    /// Added feature: *Find in Files* — read every text file below this folder
    /// and count the phrase, with the line it was written on.
    FindInFiles {
        root: PathBuf,
        opts: crate::findtext::Options,
    },
    /// Added feature: show a file in its folder (the space window's shortlist,
    /// and the same thing the navigation panel's recent rows do).
    Reveal(PathBuf),
    /// Added feature: bring back the tab that was closed, by its place in the
    /// list of closed tabs (0 is the newest).
    ReopenClosedTab(usize),
    OpenPath(PathBuf),
    Cut,
    Copy,
    Paste,
    BeginRename(usize),
    /// A Ctrl+wheel zoom changed the size inside a pane; remember it for the
    /// next start.
    ZoomChanged,
    /// The empty space's *View* submenu: show this view in the pane it was asked
    /// from. Choosing a list view also leaves the picture view, as the toolbar
    /// buttons do.
    SetView(ViewMode),
    /// The empty space's *Sort By* submenu. Choosing the key already in force
    /// turns the order round, which is what the same row does in Explorer.
    SetSort(SortKey),
    Toast(String),
}

pub struct Pane {
    pub id: usize,
    pub path: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    pub entries: Vec<Entry>,
    /// The folder's whole listing, sorted. `entries` is what is actually shown,
    /// which is this list narrowed by the find bar's text. Keeping both means
    /// the filter is reversible and a re-sort still sees every item.
    pub all: Vec<Entry>,
    pub error: Option<String>,
    pub sel: BTreeSet<usize>,
    pub anchor: usize,
    pub cursor: usize,
    pub sort: SortKey,
    /// Which of the three name comparisons the original offers is in use
    /// (`FUN_001e5750` @0x1e5750, rows "Natural" / "Alphabetical, case
    /// insensitive" / "Alphabetical, case sensitive").
    pub name_sort: NameSort,
    pub asc: bool,
    pub folders_first: bool,
    /// The direction the person last chose for each sort key, in menu order.
    /// `DolphinView` keeps the same thing per view (`preferredSortOrder`
    /// @0x2859a0 looks the role up in a hash at this+0x130); picking a key that
    /// has never been used asks `defaultSortOrderForRole` instead. It is not
    /// written to the settings file — the original keeps it for the session and
    /// saves only the folder's own sort role and order in its view properties.
    pub preferred_desc: [Option<bool>; 4],
    pub view: ViewMode,
    /// Added feature, asked for by the person: when a new address is opened,
    /// choose the view that suits what the folder holds (`view_for_contents`)
    /// instead of carrying the last folder's view in. The pane's zoom memories
    /// are not touched, so each view keeps the size it was last left at. A
    /// manual choice holds for the visit and is replaced on the next address
    /// change; `reload` (a refresh) never re-picks. Set from
    /// `config.auto_view`.
    pub auto_view: bool,
    /// The previews-on ladder. The original keeps **two** sizes per view mode,
    /// `IconSize` and `PreviewSize`, and `DolphinItemListView::setZoomLevel`
    /// @0x26dec0 writes the new size into whichever is in force: `PreviewSize`
    /// while previews are shown, `IconSize` while they are not. `zoom` is the
    /// previews-on ladder (`PreviewSize`), `zoom_plain` the previews-off one
    /// (`IconSize`), both indexed by view mode in Icons, Compact, Details order.
    pub zoom: [u8; 3],
    /// The previews-off ladder (`IconSize`): factory levels 2, 0, 0 from the
    /// measured factory sizes 32, 16, 16 px. Toggling `previews` switches which
    /// ladder the view draws from, so the size you zoomed the pictures to is
    /// waiting when you switch them back on.
    pub zoom_plain: [u8; 3],
    /// Added feature: the picture gallery presentation, adopted from the
    /// person's image browser. It replaces the icon/detail/column layout for
    /// this folder without touching the view mode underneath, so switching it
    /// off puts the folder back exactly as it was.
    pub pictures: bool,
    /// Thumbnail edge in the gallery, 50..=400 px (browser's own slider range).
    pub thumb_px: f32,
    /// Show the file name under a gallery thumbnail.
    pub gallery_names: bool,
    /// Show the "1920×1080:AR 1.78:MP 2.07" caption under a thumbnail.
    pub gallery_dims: bool,
    /// Rounded corners on the gallery's thumbnails.
    pub gallery_round: bool,
    /// Added feature: the wall is looking inside the sub-folders too. The wall
    /// then shows the pictures of the whole tree below the folder — the shape
    /// of a photo library sorted into year or month folders — through the same
    /// listing a search uses, so marking, deleting and the viewer keep working
    /// on the real files. Off by default and not remembered: it belongs to the
    /// folder on screen, not to the window.
    pub gallery_below: bool,
    pub show_hidden: bool,
    pub previews: bool,
    pub filter: String,
    pub filter_on: bool,
    pub filter_focus: bool,
    /// `--pick`: the name patterns the file dialog is asking for, or `None` in
    /// normal use. Folders are never narrowed away — the dialog has to be
    /// walkable — and this is applied in `refilter`, the one place the shown
    /// listing is built, so a folder change and a filter change cannot
    /// disagree about what is on screen.
    pub pick_keep: Option<Vec<String>>,
    /// Added: the find bar's scope. `false` = match names in this folder only
    /// (a live filter); `true` = search everything below it as well. The
    /// original spends a hidden keystroke (Enter) on that choice; here it is a
    /// visible pair of chips, so the two behaviours are never confused.
    pub find_deep: bool,
    pub location_edit: Option<String>,
    pub location_focus: bool,
    /// After a location was typed or pasted, the file inside the folder that
    /// should end up selected (the original selects the file once the listing
    /// has arrived — DolphinView::selectFileOnceAvailable, 0x173b40).
    pub pending_select: Option<String>,
    /// Select the whole address the next time the location field is drawn, so a
    /// paste replaces the current path instead of being appended to it.
    pub location_select: bool,
    pub rename: Option<RenameState>,
    /// The repeat-click cycle on one item: which item (by path, so a new listing
    /// cannot inherit a half-walked cycle), and which of the four steps its plain
    /// clicks have reached (`views::next_click_stage`). Reset whenever the click
    /// lands somewhere else, on a double click, or after the fourth click has let
    /// the marking go.
    pub click_cycle: Option<(std::path::PathBuf, u8)>,
    pub search: Option<SearchSession>,
    /// The widest file name in the listing, in the compact cell's own font, and
    /// the cell width it bought. The compact view is a list of names, so its
    /// columns are as wide as the longest name on show rather than a fixed five
    /// font-heights that cut every name off at the same place. `compact_stamp` is
    /// what the measurement was taken of (how many entries, how many bytes of
    /// names), so a new listing or a rename measures again and nothing else does.
    pub compact_name_px: f32,
    pub compact_cell_px: f32,
    pub compact_stamp: (usize, usize),
    /// The widest name and the widest folder in the current search result, in
    /// pixels, measured with the details row's own fonts as the results arrive.
    /// The two text columns are sized from these and from nothing else, so a
    /// name is never cut short while the folder next to it has room to spare.
    /// `search_measured` is how many of `results` have been measured already.
    pub search_name_px: f32,
    pub search_path_px: f32,
    /// The widest Size and Modified cells in the same result. When the row is
    /// too tight for both text columns, these two hand their slack over rather
    /// than have a name or a folder elided.
    pub search_size_px: f32,
    pub search_date_px: f32,
    pub search_measured: usize,
    pub scroll_to: Option<usize>,
    /// How many entries the view put in its window on the last frame it drew: one
    /// page of the cursor. `show_rows` hands each view the range it is showing, so
    /// Page Up and Page Down move by a screenful of whatever is on show rather than
    /// by a number guessed at in the key handler — a page of 400 px cards and a page
    /// of details rows are not the same count.
    pub per_page: usize,
    /// A page scroll waiting to be applied by the view: `+1` scrolls the window
    /// down by its own height, `-1` up. A page moves the cursor *and* the view, and
    /// the cursor alone is not enough — on the picture wall a page of the cursor is
    /// a screenful of pictures, so the new row is off-screen and the window looks
    /// as if the key did nothing.
    pub scroll_pages: Option<f32>,
    /// Where the view's scroll area sat on the last frame it drew, in pixels from
    /// the top of its content. The page keys add a window's height to this.
    pub scroll_offset: f32,
    /// Home and End: scroll the window to its very top (`Some(true)`) or its very
    /// bottom (`Some(false)`), whatever is in range. The cursor has already been put
    /// on the first or the last item, and that item is only drawn once the window
    /// has moved — which is why these keys used to do nothing visible from anywhere
    /// but the top of a long folder.
    pub scroll_edge: Option<bool>,
    pub last_click: Option<(usize, std::time::Instant)>,
    pub loading: bool,
    pub selected_size: Option<u64>,
    /// Ctrl+wheel delta gathered so far, in Qt's 1/8-degree wheel units, kept
    /// between frames so a slow glide still reaches a full step.
    pub wheel_acc: f32,
    /// Added feature, asked for: the item being dragged onto a folder in this
    /// view, if any. See `DragPickup`.
    pub drag: Option<DragPickup>,
    /// The geometry of the rows the view drew on its last frame (row index and
    /// rect), rebuilt by every view. The drop names the folder under the
    /// pointer from this, because a row cannot see the other rows' rects.
    pub row_hits: Vec<(usize, egui::Rect)>,
    /// Where the last frame's view put its scrolling content — the scroll
    /// area's own viewport, scroll bars excluded, so the picture options bar,
    /// the details header and the gallery bar are outside it. A primary press
    /// inside this and outside every row is a press on empty space, which lets
    /// go of the marking (`views::press_is_empty_space`). `None` until a view
    /// has drawn, and for a folder with nothing in it.
    pub view_area: Option<egui::Rect>,
}

impl Pane {
    pub fn new(id: usize, path: PathBuf) -> Self {
        let mut pane = Self {
            id,
            path: PathBuf::new(),
            back: Vec::new(),
            forward: Vec::new(),
            entries: Vec::new(),
            all: Vec::new(),
            error: None,
            sel: BTreeSet::new(),
            anchor: 0,
            cursor: 0,
            sort: SortKey::Name,
            name_sort: NameSort::Natural,
            asc: true,
            folders_first: true,
            preferred_desc: [None; 4],
            view: ViewMode::Icons,
            auto_view: true,
            zoom: theme::default_zoom(true),
            zoom_plain: theme::default_zoom(false),
            pictures: false,
            thumb_px: crate::gallery::THUMB_DEFAULT,
            gallery_names: true,
            gallery_dims: false,
            gallery_round: true,
            gallery_below: false,
            show_hidden: false,
            previews: true,
            filter: String::new(),
            filter_on: false,
            filter_focus: false,
            pick_keep: None,
            find_deep: false,
            location_edit: None,
            location_focus: false,
            pending_select: None,
            location_select: false,
            rename: None,
            click_cycle: None,
            search: None,
            search_name_px: 0.0,
            search_path_px: 0.0,
            search_size_px: 0.0,
            search_date_px: 0.0,
            search_measured: 0,
            scroll_to: None,
            per_page: 12,
            scroll_pages: None,
            scroll_offset: 0.0,
            scroll_edge: None,
            compact_name_px: 0.0,
            compact_cell_px: 0.0,
            compact_stamp: (usize::MAX, usize::MAX),
            last_click: None,
            loading: false,
            selected_size: None,
            wheel_acc: 0.0,
            drag: None,
            row_hits: Vec::new(),
            view_area: None,
        };
        pane.load(path);
        pane
    }

    pub fn is_trash(&self) -> bool {
        self.path.as_os_str() == TRASH_URI
    }

    pub fn display_path(&self) -> String {
        if self.is_trash() {
            "Trash".to_string()
        } else {
            self.path.display().to_string()
        }
    }

    pub fn breadcrumbs(&self) -> Vec<(String, PathBuf)> {
        if self.is_trash() {
            return vec![("Trash".to_string(), PathBuf::from(TRASH_URI))];
        }
        // The path's own ancestors, outermost first, so the crumbs say what the
        // folder really is: a drive root on Windows, `/` on Linux, and no
        // hand-built `PathBuf::from("/")` that would produce `\Users\me` there.
        let mut out: Vec<(String, PathBuf)> = self
            .path
            .ancestors()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.to_string_lossy().to_string());
                (name, p.to_path_buf())
            })
            .collect();
        out.reverse();
        out
    }

    pub fn load(&mut self, path: PathBuf) {
        // Show the folder itself, not the wording that led to it: a path with
        // `..` in it would otherwise leave a segment in the location bar that
        // is not a folder.
        self.path = crate::fsutil::tidy_path(&path);
        self.rename = None;
        self.location_edit = None;
        self.search = None;
        // A wall that was looking below one folder does not follow into the
        // next one: the switch belongs to what is on screen.
        self.gallery_below = false;
        self.error = None;
        // A drag in flight belongs to the folder that was on screen.
        self.drag = None;
        self.reload();
        // A new address brings the view that suits it (added feature, asked for
        // by the person). A refresh in place does not: `reload` above is the
        // only listing step, and the pick runs here, so F5 cannot replace a view
        // the person chose while looking at this folder.
        if self.auto_view {
            self.apply_auto_view();
        }
    }

    /// Added feature, asked for by the person: set the view from what the folder
    /// holds — see `view_for_contents` for the rule. The Trash keeps whatever
    /// view it was in (its listing is not a folder's contents), and neither zoom
    /// ladder nor the wall's pixel size is touched, so every view keeps the size
    /// it was last left at.
    pub fn apply_auto_view(&mut self) {
        if self.is_trash() {
            return;
        }
        let mut folders = 0usize;
        let mut files = 0usize;
        let mut images = 0usize;
        for entry in &self.all {
            if entry.is_dir {
                folders += 1;
            } else if entry.is_image() {
                images += 1;
            } else {
                files += 1;
            }
        }
        let (view, wall) = view_for_contents(folders, files, images);
        self.view = view;
        self.set_pictures(wall);
    }

    /// Added feature: turn the wall's "Sub-folders" switch on or off. On starts
    /// a walk of the folder and everything under it, keeping pictures only; off
    /// throws the walk away and shows the folder itself again, exactly as it
    /// was. The walk is the same one the find bar uses, so the result arrives in
    /// batches and a big tree never freezes the window.
    pub fn set_pictures_below(&mut self, on: bool) {
        if on == self.gallery_below {
            return;
        }
        self.gallery_below = on;
        self.sel.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.selected_size = None;
        if on {
            let filters = crate::search::SearchFilters {
                pictures_only: true,
                ..Default::default()
            };
            let mut session = crate::search::SearchSession::start(
                self.path.clone(),
                String::new(),
                filters,
            );
            session.pictures_below = true;
            self.search = Some(session);
        } else {
            self.search = None;
            self.reload();
        }
    }

    pub fn reload(&mut self) {
        self.sel.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.selected_size = None;
        self.loading = false;
        if self.is_trash() {
            self.all = fsutil::list_trash();
            self.error = None;
        } else {
            match fsutil::read_folder(&self.path, self.show_hidden) {
                Ok(mut list) => {
                    list.retain(|e| self.show_hidden || !e.hidden);
                    self.all = list;
                    self.error = None;
                }
                Err(e) => {
                    self.entries.clear();
                    self.all.clear();
                    self.error = Some(e);
                }
            }
        }
        self.sort_entries();
        self.apply_pending_select();
    }

    /// The original view selects a file as soon as it appears in the listing
    /// (DolphinView::selectFileOnceAvailable @0x173b40), which is how a typed or
    /// pasted address for a *file* lands on that file with its folder open.
    pub fn apply_pending_select(&mut self) {
        let Some(name) = self.pending_select.take() else {
            return;
        };
        if let Some(idx) = self.entries.iter().position(|e| e.name == name) {
            self.sel.clear();
            self.sel.insert(idx);
            self.anchor = idx;
            self.cursor = idx;
            self.scroll_to = Some(idx);
        }
    }

    /// Navigate to something the person typed or pasted into the location bar.
    /// A folder opens; a file opens its folder with the file selected. Returns
    /// the message to show when the address leads nowhere.
    pub fn navigate_input(&mut self, raw: &str) -> Option<String> {
        match resolve_location(raw) {
            Ok(Location::Folder(path)) => {
                self.pending_select = None;
                self.navigate(path);
                None
            }
            Ok(Location::File(path)) => {
                let parent = path
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(fsutil::home_dir);
                self.pending_select = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string());
                self.navigate(parent);
                None
            }
            Err(message) => Some(message),
        }
    }

    pub fn navigate(&mut self, path: PathBuf) {
        if path == self.path {
            self.reload();
            return;
        }
        self.back.push(self.path.clone());
        if self.back.len() > 100 {
            self.back.remove(0);
        }
        self.forward.clear();
        self.load(path);
    }

    pub fn go_back(&mut self) {
        if let Some(prev) = self.back.pop() {
            self.forward.push(self.path.clone());
            self.load(prev);
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(next) = self.forward.pop() {
            self.back.push(self.path.clone());
            self.load(next);
        }
    }

    pub fn go_up(&mut self) {
        if self.is_trash() {
            self.navigate(fsutil::home_dir());
            return;
        }
        if let Some(parent) = self.path.parent() {
            let p = parent.to_path_buf();
            self.navigate(p);
        }
    }

    /// Pick a sort key from the Sort By menu.
    ///
    /// `DolphinViewActionHandler::slotSortTriggered` @0x291f30 only records which
    /// action is ticked and calls `DolphinView::setSortRole`; it never reverses the
    /// order, so choosing the key that is already chosen does nothing. The
    /// direction is its own pair of menu items (`ascending` / `descending`, see
    /// `set_sort_dir`). `DolphinView::setSortRole` @0x2716d0 then asks
    /// `preferredSortOrder` @0x2859a0 for the order to use with the new role: the
    /// order last chosen for that role, or `defaultSortOrderForRole` @0x273910
    /// when it has never been chosen.
    ///
    /// Returns true when the listing had to be re-sorted.
    pub fn choose_sort(&mut self, key: SortKey) -> bool {
        if self.sort == key {
            return false;
        }
        self.sort = key;
        let desc = self
            .preferred_desc
            .get(key.index())
            .copied()
            .flatten()
            .unwrap_or_else(|| key.descends_first());
        self.asc = !desc;
        self.sort_entries();
        true
    }

    /// Choose Ascending or Descending from the pair under the key list.
    ///
    /// `DolphinViewActionHandler::slotSortOrderChanged` @0x292640 ticks the two
    /// actions and calls `DolphinView::setPreferredSortOrder(role, order)`, which
    /// remembers the order for the *current role only* — so a direction chosen for
    /// Size stays with Size and does not follow the person to Name.
    pub fn set_sort_dir(&mut self, descending: bool) -> bool {
        if let Some(slot) = self.preferred_desc.get_mut(self.sort.index()) {
            *slot = Some(descending);
        }
        if self.asc == descending {
            self.asc = !descending;
            self.sort_entries();
            return true;
        }
        false
    }

    pub fn sort_entries(&mut self) {
        let sort = self.sort;
        let name_sort = self.name_sort;
        let asc = self.asc;
        let folders_first = self.folders_first;
        self.all.sort_by(|a, b| {
            if folders_first && a.is_dir != b.is_dir {
                return if a.is_dir {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            let ord = match sort {
                SortKey::Name => name_sort.compare(&a.name, &b.name),
                SortKey::Size => a
                    .size
                    .cmp(&b.size)
                    .then_with(|| name_sort.compare(&a.name, &b.name)),
                SortKey::Type => a
                    .type_label()
                    .cmp(&b.type_label())
                    .then_with(|| name_sort.compare(&a.name, &b.name)),
                SortKey::Modified => a
                    .modified
                    .cmp(&b.modified)
                    .then_with(|| name_sort.compare(&a.name, &b.name)),
            };
            if asc {
                ord
            } else {
                ord.reverse()
            }
        });
        self.refilter();
    }

    /// Narrow the shown listing to the find bar's text. Called whenever the text,
    /// the filter's on/off state or the folder changes, so what is drawn and what
    /// the selection indices point at stay the same list.
    pub fn refilter(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        // `--pick`: the dialog narrows the listing to the types it was asked
        // for, and keeps every folder, before the find bar's own text is
        // applied on top. Both narrowings are read here so the drawn listing,
        // the cursor and the marks always point into the same list.
        let keep = self.pick_keep.clone();
        let narrowed: Vec<Entry> = match keep {
            None => self.all.clone(),
            Some(patterns) => self
                .all
                .iter()
                .filter(|e| {
                    e.is_dir
                        || patterns
                            .iter()
                            .any(|p| crate::pick::glob_matches(p, &e.name))
                })
                .cloned()
                .collect(),
        };
        if !self.filter_on || needle.is_empty() {
            self.entries = narrowed;
            return;
        }
        self.entries = narrowed
            .into_iter()
            .filter(|e| e.name.to_lowercase().contains(&needle))
            .collect();
    }

    /// The indices the view draws, into the list the view draws from.
    ///
    /// Those are the *same* list: `display_entries` is the search result while a
    /// walk is running and the folder's own listing otherwise. Reading
    /// `self.entries` here made every index point into the folder listing, which
    /// is why the wall's "Sub-folders" switch drew nothing — the walk found 150
    /// pictures in the folders below and the wall then asked the 75 *folder*
    /// entries of the folder itself whether they were pictures, and none were.
    pub fn visible(&self) -> Vec<usize> {
        let list = self.display_entries();
        if !self.filter_on || self.filter.trim().is_empty() {
            return (0..list.len()).collect();
        }
        let needle = self.filter.to_lowercase();
        list.iter()
            .enumerate()
            .filter(|(_, e)| e.name.to_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.sel
            .iter()
            .filter_map(|i| self.display_entries().get(*i).map(|e| e.path.clone()))
            .collect()
    }

    pub fn primary_selection(&self) -> Option<&Entry> {
        self.sel
            .iter()
            .next()
            .and_then(|i| self.display_entries().get(*i))
            .or_else(|| self.display_entries().get(self.cursor))
    }

    pub fn select_single(&mut self, idx: usize) {
        self.sel.clear();
        self.sel.insert(idx);
        self.anchor = idx;
        self.cursor = idx;
    }

    pub fn toggle_select(&mut self, idx: usize) {
        if !self.sel.remove(&idx) {
            self.sel.insert(idx);
        }
        self.anchor = idx;
        self.cursor = idx;
    }

    /// A press on the view's own empty space marks nothing any more: the
    /// original deselects on a click that lands between the items, and without
    /// this a marked file stayed marked with no way to let go of it except
    /// marking another. Answers whether anything was let go, so the caller can
    /// repaint only when something changed.
    ///
    /// The cursor and the anchor stay where they are — a click on empty space
    /// ends the marking, not the place the keyboard was walking from, so the
    /// arrow keys carry on from the row that was current.
    pub fn clear_selection(&mut self) -> bool {
        if self.sel.is_empty() {
            return false;
        }
        self.sel.clear();
        true
    }

    /// The indices the person can see and pick right now. In the list and grid
    /// views that is the whole filtered listing; on the picture wall it is the
    /// pictures alone, because the wall shows nothing else. Ctrl+A, Shift+click
    /// and the arrow keys all step through this list, so a document or a folder
    /// that the wall does not draw can never be marked — and therefore never
    /// deleted — from a view the person cannot see it in.
    pub fn shown_indices(&self) -> Vec<usize> {
        let mut shown = self.visible();
        if self.pictures {
            let list = self.display_entries();
            shown.retain(|i| {
                list.get(*i)
                    .map(|e| !e.is_dir && e.is_image())
                    .unwrap_or(false)
            });
        }
        shown
    }

    /// Move the cursor through what the view actually shows — the wall's
    /// pictures, never the documents between them — and bring it into view. The
    /// count is one row for an arrow key and one page for Page Up and Page Down;
    /// either way the move stops at the ends rather than wrapping, which is what a
    /// list does.
    pub fn step_cursor(&mut self, delta: i32) {
        let shown = self.shown_indices();
        if shown.is_empty() {
            return;
        }
        let at = self.cursor;
        let pos = shown.iter().position(|i| *i == at);
        let next = match pos {
            Some(p) => shown[(p as i32 + delta).clamp(0, shown.len() as i32 - 1) as usize],
            None if delta > 0 => shown[0],
            None => *shown.last().unwrap(),
        };
        self.select_single(next);
        self.scroll_to = Some(next);
    }

    /// Home and End: the first or the last entry the view actually shows, with the
    /// window taken to its top or its bottom. `shown_indices` is what the arrows walk,
    /// so on the picture wall End lands on the last *picture* rather than on whatever
    /// document happens to sort last.
    pub fn jump_cursor(&mut self, first: bool) {
        let shown = self.shown_indices();
        if shown.is_empty() {
            return;
        }
        let target = if first { shown[0] } else { *shown.last().unwrap() };
        self.select_single(target);
        self.scroll_edge = Some(first);
        self.scroll_to = None;
    }

    /// One page of the cursor, up or down: `per_page` is what the view reported
    /// from its own visible range, so a page of the picture wall is the pictures in
    /// the window and a page of details rows is the rows in it — never a fixed
    /// number that is right in one view and wrong in the other three.
    pub fn page_cursor(&mut self, dir: i32) {
        let page = self.per_page.max(1) as i32;
        self.step_cursor(dir * page);
        // The window moves with the cursor, by exactly its own height: on the wall
        // the cursor's new row is a screenful below the old one, so without this the
        // page key looked like it did nothing.
        self.scroll_pages = Some(dir as f32);
        self.scroll_to = None;
    }

    /// Turn the picture wall on or off. Anything marked that the wall does not
    /// show is unmarked at the same moment, so switching to the wall and pressing
    /// Delete cannot remove a file that was never on screen.
    pub fn set_pictures(&mut self, on: bool) {
        self.pictures = on;
        if !on {
            return;
        }
        let shown = self.shown_indices();
        self.sel.retain(|i| shown.contains(i));
        if !shown.contains(&self.cursor) {
            if let Some(&first) = shown.first() {
                self.cursor = first;
            }
        }
    }

    pub fn select_range(&mut self, idx: usize) {
        let shown = self.shown_indices();
        let Some(b) = shown.iter().position(|i| *i == idx) else {
            // Only reachable if the wall changed under the pointer; marking the
            // one item keeps the click honest.
            self.select_single(idx);
            return;
        };
        let a = shown
            .iter()
            .position(|i| *i == self.anchor)
            .unwrap_or(b);
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        self.sel.clear();
        for i in &shown[lo..=hi] {
            self.sel.insert(*i);
        }
        self.cursor = idx;
    }

    pub fn select_all(&mut self) {
        self.sel = self.shown_indices().into_iter().collect();
    }

    pub fn icon_size(&self) -> f32 {
        theme::icon_size_for_zoom(self.zoom_level())
    }

    /// The zoom level currently in force. The original derives it every time
    /// from the size that is in force — `DolphinView::updateDefaultZoomLevel`
    /// @0x27dd60 and `DolphinItemListView::updateGridSize` @0x26d940 both read
    /// `PreviewSize` while previews are shown and `IconSize` while they are off
    /// — so switching previews switches the size the view draws at.
    pub fn zoom_level(&self) -> u8 {
        let i = self.view.index();
        if self.previews {
            self.zoom[i]
        } else {
            self.zoom_plain[i]
        }
    }

    /// Set the ladder that is in force, the way `setZoomLevel` @0x26dec0 does:
    /// clamps to the ladder, then writes the one size the mode is using.
    pub fn set_zoom_level(&mut self, level: u8) {
        let i = self.view.index();
        let level = level.min(theme::MAX_ZOOM);
        if self.previews {
            self.zoom[i] = level;
        } else {
            self.zoom_plain[i] = level;
        }
    }

    /// Which of the four views is on show. Each keeps its own zoom, and the wall is
    /// a kind of its own because it is measured in pixels of thumbnail height rather
    /// than in steps of the icon ladder.
    pub fn zoom_kind(&self) -> ZoomKind {
        if self.pictures {
            return ZoomKind::Pictures;
        }
        match self.view {
            ViewMode::Compact => ZoomKind::Compact,
            ViewMode::Details => ZoomKind::Details,
            ViewMode::Icons => ZoomKind::Icons,
        }
    }

    /// The size the view on show draws at, in pixels: the wall's thumbnails, or the
    /// icon of the list view.
    pub fn view_zoom_px(&self) -> f32 {
        if self.pictures {
            self.thumb_px
        } else {
            self.icon_size()
        }
    }

    /// One zoom step for the view on show. The wall walks 25 px at a time between 50
    /// and 400; the list views walk their ladder. Kept here so the zoom keys and the
    /// wheel cannot act on a view that is not on screen — before this the picture
    /// view's keys moved the hidden list view's ladder and the wall did not change.
    pub fn view_zoom_by(&mut self, steps: i32) {
        if self.pictures {
            self.thumb_by(steps as f32 * 25.0);
        } else {
            self.zoom_by(steps);
        }
    }

    /// Reset the zoom of the view on show only — the other three keep what they
    /// were set to, which is the whole point of four memories.
    pub fn view_zoom_reset(&mut self) {
        if self.pictures {
            self.thumb_px = crate::gallery::THUMB_DEFAULT;
            return;
        }
        let i = self.view.index();
        let d = theme::default_zoom(self.previews);
        if self.previews {
            self.zoom[i] = d[i];
        } else {
            self.zoom_plain[i] = d[i];
        }
    }

    pub fn zoom_by(&mut self, delta: i32) {
        let z = self.zoom_level() as i32 + delta;
        // Extended past the original's 16-level ceiling so the icons view can
        // reach 400 px thumbnails (`theme::MAX_ZOOM`).
        self.set_zoom_level(z.clamp(0, theme::MAX_ZOOM as i32) as u8);
    }

    pub fn start_search(&mut self) {
        let query = self.filter.clone();
        let filters = SearchFilters::default();
        self.search = Some(SearchSession::start(
            if self.is_trash() {
                fsutil::home_dir()
            } else {
                self.path.clone()
            },
            query,
            filters,
        ));
        // A new search starts with nothing measured: the columns are sized from
        // its own results, not from the last search's.
        self.search_name_px = 0.0;
        self.search_path_px = 0.0;
        self.search_size_px = 0.0;
        self.search_date_px = 0.0;
        self.search_measured = 0;
        self.sel.clear();
        self.cursor = 0;
    }

    /// Added: choose where the find bar looks, keeping the results in step with
    /// the text already typed. "This folder" filters the listing live; "In
    /// subfolders" starts the background search.
    pub fn set_find_scope(&mut self, deep: bool) {
        if self.find_deep == deep {
            return;
        }
        self.find_deep = deep;
        if deep {
            if !self.filter.trim().is_empty() {
                self.start_search();
            }
        } else {
            self.search = None;
            self.sel.clear();
            self.cursor = 0;
        }
    }

    /// Entries that are shown: search results when searching, else the folder.
    pub fn display_entries(&self) -> &[Entry] {
        match &self.search {
            Some(s) => &s.results,
            None => &self.entries,
        }
    }

    pub fn open_entry(&mut self, idx: usize, reqs: &mut Vec<Request>) {
        let Some(entry) = self.display_entries().get(idx).cloned() else {
            return;
        };
        if entry.is_dir {
            let target = if self.is_trash() {
                if entry.path.starts_with(fsutil::trash_root().join("files")) {
                    // Stay in the trash when a folder there is opened.
                    entry.path.clone()
                } else {
                    entry.path.clone()
                }
            } else {
                entry.path.clone()
            };
            self.navigate(target);
        } else {
            reqs.push(Request::OpenPath(entry.path.clone()));
        }
    }

    pub fn entry_at(&self, idx: usize) -> Option<&Entry> {
        self.display_entries().get(idx)
    }

    pub fn current_dir(&self) -> PathBuf {
        if self.is_trash() {
            fsutil::home_dir()
        } else {
            self.path.clone()
        }
    }

    pub fn path_is_dir(&self) -> bool {
        Path::new(&self.path).is_dir()
    }

    // -----------------------------------------------------------------------
    // Added feature: the picture gallery
    // -----------------------------------------------------------------------

    /// The pictures the gallery and its viewer work on, in the order the pane
    /// shows them: the visible listing (search results while searching), with
    /// folders and non-picture files dropped. The image browser pages through
    /// exactly this list, so arrow keys step through pictures, not files.
    pub fn gallery_images(&self) -> Vec<PathBuf> {
        self.display_entries()
            .iter()
            .filter(|e| !e.is_dir && e.is_image())
            .map(|e| e.path.clone())
            .collect()
    }

    /// Whether the gallery has anything to lay out: a folder of only documents
    /// still shows its files, as the browser shows HTML files beside pictures.
    pub fn pictures_shown(&self) -> bool {
        self.pictures
    }

    /// Step the gallery's thumbnail size by one slider notch, staying inside
    /// the browser's 50..400 px range.
    pub fn thumb_by(&mut self, delta: f32) {
        self.thumb_px = crate::gallery::clamp_thumb(self.thumb_px + delta);
    }
}
