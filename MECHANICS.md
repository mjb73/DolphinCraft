# What the original program does — measured, not guessed

Target: `/usr/bin/dolphin` (KDE Dolphin, **26.08.3**) and its private library
`/usr/lib/libdolphinprivate.so.6` (26.08.3, sha256 `88510538…`; the main binary
is sha256 `e824c204…`). The main binary is stripped; the shared library keeps its
dynamic symbol table, so the library functions below have real names.

Addresses are the analysis tool's coordinates for those files, i.e. image base
0x100000: an `nm`/`readelf` offset inside `libdolphinprivate.so.6` gains
0x100000, so the file offset 0x1a6380 reads as 0x2a6380 here. Sections written
before the last pass carry 26.08.2 addresses; the final section of this sheet
re-reads the zoom, grid and settings functions out of the installed 26.08.3 and
gives the corrected addresses for every one of them.

Two kinds of evidence were used:

1. Disassembly of the named functions (objdump on the installed library).
2. A live capture of the installed program in the user's KDE session
   (dark Breeze theme, Details view, then Split View with the Information panel).
   Screenshots: `/tmp/dolui/shot2.png`, `/tmp/dolui/split2.png` (throw-away look,
   not part of the deliverable).
3. User-interface text extracted from the binary (`strings /usr/bin/dolphin`) and
   from the library, cited by the exact string where it matters.

## Zoom ladder — fully measured

`ZoomLevelInfo` (all in libdolphinprivate.so.6):

| function | address | result |
| --- | --- | --- |
| `ZoomLevelInfo::minimumLevel()` | 0x2a6360 | returns 0 |
| `ZoomLevelInfo::maximumLevel()` | 0x2a6370 | returns 16 |
| `ZoomLevelInfo::iconSizeForZoomLevel(int)` | 0x2a6380 | level 0..4 read a table, level >4 returns `level * 16` |
| `ZoomLevelInfo::zoomLevelForIconSize(QSize)` | 0x2a63a0 | inverse: 16→0, 22→1, 32→2, 48→3, 64→4, then `4 + (size-64)/16` |

The table at 0x2cd960 is five 32-bit ints: `0x10, 0x16, 0x20, 0x30, 0x40`, i.e.
**16, 22, 32, 48, 64 px**. Levels 5..16 are 80, 96, 112, … 256 px. So the icon
size ladder used by the rebuild is exactly:

    16, 22, 32, 48, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 256

and the zoom range is 0..16 (17 steps). This is what `app/src/state.rs` stores
per view mode, and `mechanics.json` repeats as data.

## View modes and per-URL view properties

* `ViewProperties::ViewProperties(QUrl const&)` @ 0x19fdd0 loads saved properties
  for the URL (per-folder `iconSize`, `viewMode`, `sortRole`, `sortOrder`,
  `previewsShown`, `hiddenFilesShown`; keys visible in the library's string pool:
  `iconSize`, `sortRole`, `sortOrder`, `previewsShown`, `hiddenFilesShown`,
  `sortFoldersFirst`, `groupedSorting`, `zoomLevel`).
* `DolphinView::updateDefaultZoomLevel()` @ 0x17df20 picks the default zoom from
  the mode settings (`IconsModeSettings`, `CompactModeSettings`,
  `DetailsModeSettings`) and converts an icon size into a zoom level through
  `ZoomLevelInfo::zoomLevelForIconSize`. Which *default* icon size each mode uses
  is a KConfigSkeleton default that is inlined into local (hidden) constructors,
  so it is **estimated** below: Details 16 px (level 0), Icons 64 px (level 4),
  Compact 16 px (level 0). The user's own `~/.config/dolphinrc` has
  `[DetailsMode] IconSize=256` and `PreviewSize=80`, which is a personal choice,
  not a factory default, so it was not copied.
* `DolphinView::setZoomLevel(int)` @ 0x271380, `ViewProperties::setZoomLevel(int)`
  @ 0x19cfc0, and `DolphinViewActionHandler::slotZoomLevelChanged` @ 0x193ac0
  clamp a zoom change to 0..16 and push the resulting icon size into the view.

## What the window contains (live capture + strings)

Main window, dark Breeze theme:

* Top row: application button, Back / Forward / Up, the location bar showing
  clickable breadcrumb segments (`root > usr > share > applications`, current
  segment bold), then on the right: split-view button, filter, search, menu.
* Tab strip directly under the toolbar: one folder icon + label per tab, active
  tab marked with the accent colour, `+` button at the end. Dolphin's own strings
  include "Open in New Tab", "Open in New Tabs", "Close Tab", "Go to Tab %1",
  "Empty Recently Closed Tabs", "Undo close tab".
* Left: Places panel with sections `Places`, `Remote`, `Recently Saved`,
  `Devices` (all exact strings in the binary). Entries: Home, Desktop, Documents,
  Downloads, Music, Pictures, Videos, Trash, user bookmarks, mounted devices.
* Centre: one or two views (Split View, F3). In split mode **each view carries
  its own location bar** (seen in the capture).
* Right: Information panel (F11) — large preview, the item name centred, a
  divider, then `Type:`, `Size:`, `Modified:`, `Accessed:` rows in that order
  (capture), and a Close button in its header.
* Bottom: status bar per view. The line is composed from plural message ids
  (`1 folder` / `%1 folders`, `1 file` / `%1 files`, `%1 (%2)`, `%1, %2 (%3)`,
  `0 folders, 0 files`) — measured in the code, see the decompiler section
  below; the capture showed `204 files (1718.4 KiB)`. `%1 items selected`
  belongs to the Information panel, and `%1 free out of %2 (%3% used)` is the
  disk-space button's tooltip (bar text `%1 free`); a zoom slider sits at the
  right edge (`Show Zoom Slider`).

Details view columns out of the box: `Name`, `Size`, `Modified` (capture).
Sorting strings: `Natural`, `Alphabetical, case sensitive`, `Ascending`,
`Descending`, `Show folders first`, `Show hidden files`, `Show preview`,
`Show in groups`.

Placeholders/messages, exact: `Folder is empty`, `The location is empty.`,
`No items found.`, `No items matching the filter`, `No items matching the search`,
`Trash is empty`, `Loading folder`, `Searching`, `Trash operation completed.`,
`Delete operation completed.`, `Copy to Other View`, `Move to Other View`,
`Compare Files`, `Manage Disk Space Usage`, `Open Terminal`, `Copy Location`,
`Duplicate Here`, `Create Folder`, `Create File`, `Add to Places`,
`Show Hidden Files`, `Restore to Former Location`, `Empty Trash`.

Confirmations tab strings: `Emptying trash`, `Deleting files or folders`,
`Opening many folders at once`, options `Always ask`, `Open in application`,
`Run script`. The rebuild asks before destructive deletes (see below).

Double-click behaviour is configurable in the original (`Double-click triggers`,
`By clicking on icon or name`); the rebuild always opens on double-click.

## Behaviour rules carried into the rebuild

* Navigation history is per view; Back/Forward/Up (Alt+Left / Alt+Right /
  Alt+Up), F5 refresh, Ctrl+L makes the location bar editable, Ctrl+H toggles
  hidden files, F3 splits, F11 toggles the Information panel, F9 toggles Places,
  F10 creates a folder, F2 renames inline, Del moves to Trash, Shift+Del deletes
  permanently.
* Trash lives at `~/.local/share/Trash/{files,info}` with a `.trashinfo` record
  per item holding `[Trash Info] Path=` and `DeletionDate=` — the freedesktop
  convention Dolphin uses (strings `Restore to Former Location`, `Empty Trash`,
  `Configure Trash`). The rebuild writes the same format.
* **Empty Trash is offered wherever the original offers it, and the item count
  in the question is read off the disk.** The original adds the row to the Trash
  view — a row's context menu, and the view's own empty space (`FUN_0018db20`
  adds `"@action:inmenu" "Empty Trash"` at 0x8e6cf, then `setEnabled` with the
  negation of the emptiness test at `FUN_001a3750`) — and greys it out while the
  Trash is empty. The rebuild used to leave the Trash's background with no menu
  at all (the *Create New* menu is gated off there), so the only ways out were a
  right-click on one of the items or three levels into the app menu
  (*Settings ▸ Deleting*), which reads as "there is no way to empty the Trash".
  It now carries the same single-row menu on the background — *Empty Trash*,
  disabled while empty — and the same row on the Places panel's own **Trash**
  shortcut, so a full Trash can be emptied from any folder. The count in
  "delete its N item(s)" and the already-empty answer are taken from
  `~/.local/share/Trash` rather than the open view's list, because the row is
  now reachable while the Trash is not the folder on screen and the view's
  list goes stale when another program trashes something.
* Size text is IEC with one decimal (`1718.4 KiB`), as in the capture.
* The file list writes absolute short dates, `dd/MM/yyyy HH:mm`
  (`06/11/2026 18:43`), even for files changed minutes earlier — the capture
  shows the numeric form, not "Today at", so relative wording is not used there.
* The Information panel uses the relative wording from the capture
  (`14 minute(s) ago` for something just touched), falling back to the numeric
  date for older items. The Properties dialog keeps the long form
  (`Friday, 1 May 2026 at 13:00`).

## Added features (request: "same app but with added features")

These do not exist in the original and are labelled as additions in the UI:

1. Quick Look overlay (Space) — large preview of the selected image or text.
2. Search panel with filters (name, minimum size, age) and a result count.
3. Find Duplicates — groups identical files by size then SHA-256, with the
   wasted space total.
4. Bulk Rename — pattern with `{name} {n} {ext} {date}`, live old → new preview,
   collision check.
5. Checksums in Properties (SHA-256, computed on request).
6. Folder size on demand, plus "Size of contents" in the status bar.
7. Folder colours — a right-click colour swatch on a folder, stored in a small
   hidden file inside that folder (`.directory`), so the tint survives copying
   the folder and needs no database. Icons and the Information panel honour it.
8. Address bar that accepts a pasted path or a `file://` link, expanding `~` and
   opening a named file's folder with that file selected.
9. A built-in self-check (`--selftest`) that runs the file operations behind
   these tools against a throw-away folder and a throw-away home, so trash
   records, duplicate grouping, bulk rename and search can be verified without
   touching the person's own files.
10. Picture wall — a grid of picture cards (with folders beside them) replacing
    the list, thumbnail size 50..400 px, rounded corners, hide-names and
    show-dimensions switches. Values read from the person's image browser; see
    the section at the end of this sheet.
11. Picture viewer window with zoom, pan and a Prompt panel that reads the
    generation settings out of the picture file. It opens as a separate top-level
    window (moved to another monitor, resized and tiled by the window manager),
    and several pictures can be open at once, one window each.
12. Full-screen slideshow with an interval in seconds and a 300 ms cross-fade,
    both changeable while it plays.
13. Side-by-side picture comparison, with the browser's three modes (side,
    split, overlay), synced zoom and a swap.
14. **No question before a delete, with Undo instead** (asked for by the person:
    "When I mark images and press delete, I don't want another confirmation
    step"). Delete on a marked selection moves it to the Trash and Shift+Delete
    deletes it for good, both at once. A Move to the Trash leaves a toast with an
    **Undo** button for eight seconds, and **Ctrl+Z** or the app menu's *Undo Move
    to Trash* puts the items back after that. The original's three confirmation
    switches are kept in the app menu under *Deleting*, off by default for the two
    the person asked about and on for emptying the Trash.

## Thumbnails follow the zoom level (asked for by the person)

The person reported that the `+` button at the bottom right raises the resolution
but the thumbnails of pictures and other files stay the same size. In the original
the picture always grows with the zoom, and that is measured, not assumed.

Code in `libdolphinprivate.so.6`:

| what | address | result |
| --- | --- | --- |
| `DolphinItemListView::setZoomLevel(int)` | 0x26dec0 | clamps the level to 0..16 (the 16 it clamps against is the first int at 0x2c31c0), asks `ZoomLevelInfo::iconSizeForZoomLevel` @0x2a6380 for the pixel size, stores that size at object offset +0x200 when previews are on and at +0x204 when they are off, writes the level to +0x1fc, then calls `updateGridSize` |
| `DolphinItemListView::updateGridSize()` | 0x16db80 | picks the visible size: +0x200 when `previewsShown()` is true, otherwise +0x204; falls back to the per-mode settings object (`DetailsModeSettings` +0x2c `IconSize`, +0x30 `PreviewSize`; the icons and compact modes have their own) when the stored size is 0; converts the size back with `ZoomLevelInfo::zoomLevelForIconSize` and lays the grid out again |
| `KStandardItemListWidget::drawPixmap(QPainter*, QPixmap const&)` | 0x135bb0 | divides the cached preview's width by its device pixel ratio, compares the result with the cached target width and height kept at +0x1b0 and +0x1b4, and when they differ copies the pixmap, calls `KPixmapModifier::scale` @0x15e820 with the icon box size, restores the ratio and paints it centred |
| `KPixmapModifier::scale(QPixmap&, QSize const&)` | 0x15e820 | scales the pixmap to fit the box, keeping the aspect ratio |

So the rule the rebuild follows:

* the zoom level (0..16) gives the icon size (16, 22, 32, 48, 64, then 80..256 in
  steps of 16, see the ladder above);
* a preview fills a square of that icon size, centred, aspect kept, and it is both
  enlarged and shrunk to do so;
* a cached preview is re-scaled whenever the icon size changes, so the `+` button
  always makes the picture bigger, at every level;
* previews are drawn from zoom 0 upwards — the original shows 16 px picture
  thumbnails in its details view, so the rebuild no longer hides them below 32 px;
* the size is stored per view mode, as the three mode settings objects are.

Live evidence (new folder, `checks/orig-zoom/`): dolphin 26.08.2 in an isolated
session on a virtual display, opened on a folder with three real PNGs and a text
and CSV file.

* `icons-64px.png` — Icons view at zoom 4: 64 px picture thumbnails.
* `icons-160px.png` — after six `Ctrl+Plus` steps: the same thumbnails are 160 px
  wide, sharper, and the text and CSV files' type icons grew with them.
* `details-16px.png` — Details view at zoom 0: 16 px picture thumbnails inside the
  rows, with the type icons of the non-picture files at the same size.

What the rebuild does (`app/src/search.rs`, `app/src/views.rs`):

* `ThumbCache` remembers, per file, the pixel size its texture was rendered at. A
  request that wants a bigger picture than the one held queues a new render and
  keeps showing the old texture until the new one arrives, so no cell goes blank
  while the zoom changes. A texture that is already big enough is reused and
  drawn scaled down. Before this change the cache was keyed by path alone, so the
  first (small) thumbnail was reused at every later zoom level and the picture
  stayed small — which is exactly what the person saw.
* the request size is the icon size times the screen scale, so a HiDPI window gets
  a crisp thumbnail.
* `draw_preview` in the views draws a texture into the icon box with the aspect
  ratio kept and the picture centred, up or down, the same fit rule as
  `KPixmapModifier::scale`.
* picture previews now also appear in the Details and Compact rows, not only in
  the Icons view, matching `details-16px.png`.
* `--zoom <0..16>` and `--view icons|compact|details` were added so a picture can
  be taken at a chosen zoom level; `--screenshot` still uses factory settings.
* finished previews are kept on disk in `~/.cache/file-craft/thumbs`, named after
  the file, its **identity** and the pixel size — the same role as the original's
  `~/.cache/thumbnails` (KIO `ThumbCreator` cache, kept per size, which is why a
  bigger zoom step re-renders instead of stretching the old picture). The identity
  is the modification time in **nanoseconds** plus the byte length, not the whole
  second the name used at first: delete `a.png`, rename `b.png` to `a.png` and both
  writes can land inside one second, and a second-resolution key handed the new
  name the deleted picture's cached PNG. Entries nobody has opened for two months
  are pruned on start (the key change orphans the previews written before it, so
  the first visit to a folder decodes again).
* the in-memory `ThumbCache` entry is stamped with the same identity and checks it
  on every request, so a path that comes to hold different bytes (a rename over a
  deleted file's name, a copy over the top) drops its texture, its shape, its
  cached byte length and its "failed" flag, and asks for a new render. A render
  that was already running for the old bytes comes back with the old stamp and is
  dropped instead of being installed over the new request. Before this the cache
  answered by path alone, so the renamed file drew the deleted file's picture —
  reported as "the new file disappears and the old one reappears".
* decoding runs on one worker per core (at most eight). A folder with 76
  pictures fills every visible tile while the window is still opening, instead
  of the first dozen only.
* a preview is decoded **by the file's own bytes**, not by its extension:
  `fsutil::decode_picture` opens with `with_guessed_format`, so a PNG that
  arrived named `.jpg` (a civitai export, a renamed download) shows its picture.
  `image::open` picks the decoder from the name and refused those files with
  "Illegal start bytes", which is the whole of a folder showing no thumbnails.
  The viewer decodes through the same helper.
* a video is recognized by its magic as well as its name (`fsutil::looks_like_video`:
  `ftyp` at offset 4, Matroska's EBML header, `RIFF…AVI `), so a clip renamed
  `.jpg` still gets its first frame from ffmpeg.
* the wall's **Sub-folders** switch runs the same walk the find bar uses with
  `pictures_only` set, and the results are the list the wall draws from
  (`display_entries`). `Pane::visible` and `Pane::shown_indices` read
  `display_entries`, never `self.entries`: while that walk is up the two lists
  differ, and indexing the folder listing with results indices drew an empty
  wall — 150 pictures found below, nothing on screen.

Checked by driving the built window on a virtual display: starting at 64 px,
six clicks on the `+` at the bottom right took the status bar to 160 px and the
thumbnails grew with it (`app/shots/zoom-before.png`, `app/shots/zoom-after.png`).
Re-checked this round at 32 → 64 px with a real cursor click on the `+`
(`app/shots/plus-before.png`, `app/shots/plus-after2.png`: status bar 32 px → 64 px,
the two pictures grew from slivers to readable screenshots), and at 64 vs 192 px
in all three layouts (`app/shots/details-z12.png`, `app/shots/compact-z12.png`,
`app/shots/i-z12.png`).
`--selftest` covers the cache rule without a window: "a bigger zoom asks for a
bigger picture" reports `64 px became 160 px`.

## Ctrl + wheel zooms, and the +/- buttons step the same way (asked for by the person)

Decompiled from `/usr/lib/libdolphinprivate.so.6` (26.08.2), so these are measured
constants, not estimates:

| function | address | what it says |
| --- | --- | --- |
| `DolphinView::wheelEvent(QWheelEvent*)` | 0x272710 | if the Control modifier bit is **not** set (byte at +0x23 & 4 — the third byte of Qt's modifier mask, i.e. `Qt::ControlModifier`) it clears the event's accept flag and returns, so a plain wheel only scrolls. With Ctrl it adds the wheel delta to a running total at `this+0xcc`; when the total passes **+0x78 = 120** it calls `slotIncreaseZoom` and subtracts 120, when it passes **−120** it calls `slotDecreaseZoom` and adds 120. The leftover stays in the total for the next event. |
| `DolphinView::slotIncreaseZoom()` | 0x284b00 | `setZoomLevel(zoomLevel() + 1)` |
| `DolphinView::slotDecreaseZoom()` | 0x284b30 | `setZoomLevel(zoomLevel() - 1)` |
| `DolphinView::setZoomLevel(int)` | 0x271380 | applies the level, stores it for the current URL through `ViewProperties::setZoomLevel` (or −1 when it equals the default), hides the tool tip, emits `zoomLevelChanged(old, new)`, then saves if the properties differ |
| `DolphinItemListView::setZoomLevel(int)` | 0x26dec0 | clamps to 0..16 and turns the level into the icon size (see the zoom ladder) |
| `KItemListController::increaseZoom()` | 0x1f8c60 | emits `increaseZoomClicked`, which the view connects to `slotIncreaseZoom`; this is what the status bar's `+` button (and the slider's arrow steps) trigger |

So the rule copied into the rebuild (`app/src/state.rs`: `WHEEL_UNITS_PER_STEP`,
`wheel_zoom_steps`, `wheel_units`; used from `Pane::wheel_zoom_ui` in
`app/src/views.rs`) is:

* one wheel notch = 120 Qt wheel units = **one zoom level**;
* the sum of the wheel deltas is kept between events, so two half-notches also
  make a step, exactly as the original keeps the remainder in `this+0xcc`;
* Ctrl is the only qualifier tested — Ctrl+Shift and Ctrl+Alt still zoom;
* without Ctrl the wheel is ignored by the view (the list scrolls instead);
* the result is clamped to levels 0..16, i.e. 16 px … 256 px;
* the `+` and `−` in the status bar take the same single step and hit the same
  clamp, and the `NN px` label between the free-space text and the slider
  always shows the size that resulted.

egui delivers wheel input as a line-based event (a real wheel, one line per
notch) or a pixel-based one (touchpad / smooth mice). The line case is 120 units
directly; the pixel case is converted with egui's own 40 points per line.

Checked by driving the built window on a virtual display
(`app/shots/wheel-test.sh`, pictures in `app/shots/wheel/`):
start 176 px → three notches with Ctrl held → 256 px (the top of the ladder, so
the clamp is visible) → three notches **without** Ctrl → still 256 px, the list
scrolls instead → two clicks on the `−` button at the bottom right → 224 px →
one click on `+` → 240 px. `--selftest` also covers the arithmetic without a
window: "Ctrl + one wheel notch is exactly one zoom step" and "wheel zoom stops
at the smallest and biggest icon size".

**The wall takes the same step** (reported by the person: *"in the icon view the
control and mouse scroll wheel adjusts the magnification level but in pictures
view this is not working"*). `Pane::wheel_zoom_ui` used to call `zoom_by` /
`zoom_level`, which are the **list views'** pair, so with the picture wall up the
wheel moved the hidden icons ladder and the wall never changed — while the `+` /
`−` buttons, which go through `Pane::view_zoom_by`, worked. Both now take the view
on show: the wheel compares `view_zoom_px()` before and after and steps through
`view_zoom_by`, one wall step being 25 px between 50 and 400. Driven live under
Xvfb: 200 px → three Ctrl notches → 350 px, two notches back → 250 px, and the
details view still steps its own ladder while `thumb_px` stays put.
`--selftest` holds it: "Ctrl + wheel zooms the picture wall, not the hidden list
view" (a real frame, a real Ctrl+wheel event, and both ladders asserted
unchanged).

Known difference: the original stores the zoom per folder (`ViewProperties` for
the current URL, and `setZoomLevel` writes −1 when the size equals the default),
while this rebuild keeps one remembered size per view mode for the whole
program, plus a separate level per view mode as before.

## Estimated (not found in the code, marked as such in mechanics.json)

* Factory default icon and preview sizes were estimated in an earlier round.
  They are now read out of the three settings constructors (Icons 32/64,
  Compact 16/48, Details 16/48) and out of `updateDefaultZoomLevel` @0x27dd60 —
  see the decompiler section at the end of this sheet.
* Details row height 26 px, Icons cell padding, sidebar 208 px, Information panel
  288 px at 100 % scaling — measured off the capture at 125 % scaling and
  rounded, so they are approximations of the theme, not constants in the code.
* "Show folders first" and the sort key/order defaults are still estimates;
  the name comparison itself is no longer one — `SortingChoice` defaults to
  `NaturalSorting` (see the deep pass at the end of this sheet).

## Shortcuts in the navigation panel (added feature)

The original's navigation panel is the Places panel. Evidence for how it works:

* Class and model names in `/usr/bin/dolphin`: `PlacesPanel`, `PlacesPanelSettings`,
  `DolphinPlacesModel`, `PlacesDataSource`; actions `add_to_places` /
  `Add to Places` (tooltip text `@action:inmenu Add current folder to places`)
  and `Show Hidden Places`, `show_places_panel`.
* Bookmarks are KIO bookmarks (`libKF6Bookmarks`, `bookmarks.xml`); the panel
  help text in the binary says entries are added by dragging folders onto the
  panel or with the context menu, and that a right-click opens an entry in a
  new tab or window.
* The panel's sections in the live capture: `Places`, the person's bookmarks,
  `Network`, `Recent Files`/`Recent Locations`, `Devices`.
* The original keeps keyboard shortcuts out of the panel: a live capture of
  dolphin 26.08.2 (`checks/orig-live/live.png`) shows no key hints beside the
  rows. Shortcuts appear in menus only, and are edited in the "Shortcuts"
  (KShortcutsDialog) window — strings `Shortcuts`, `KShortcutsDialog`,
  `setDefaultShortcut`, `KStandardShortcut` (`moveToTrash`, `createFolder`,
  `showHideHiddenFiles`).

So the rebuild's panel is the same list of places plus an explicit Shortcuts
section around it, with the jump keys the person asked to see:

| what | value | where |
| --- | --- | --- |
| section | `Shortcuts`, foldable, `+` button | `shortcuts_header` in `app/src/main.rs` |
| halves | inside `Shortcuts`, two groups that fold on their own: `Standard` (`config.standard_expanded`, count = the fixed rows) and `Custom` (`config.custom_expanded`, count = `App::pinned_count`); both headings are `group_header_at(.., 10.0)`, indented so they read as children of `Shortcuts` | `App::places_panel` |
| foldable groups | `Network`, `Recent Files`, `Recent Locations`, `Devices` and `Added tools` are the same heading; `Devices` used to be a bare label (`section_header`, since deleted) and now carries `config.devices_expanded` | `recent_group_header` |
| rows | Home, Desktop, Documents, Downloads, Music, Pictures, Videos, Trash, then pinned folders in the order they were added | `App::shortcut_entries` |
| key badges | `Alt+1` … `Alt+9`, first nine rows, dim mono badge at the right edge | `row_impl` key argument |
| jump keys | `Alt+1` … `Alt+9` → `apply_tag("__sc_N__")` | `handle_shortcuts` |
| add | `+` in the header, the "Add Shortcut" row, the folder context menu, or `Ctrl+Shift+S`; the editor pre-fills the current folder | `Panel::shortcut_dialog` |
| rename / remove / reorder | right-click a pinned row: Open in New Tab, Rename Shortcut…, Move Up, Move Down, Shortcut Colour, Remove Shortcut; a row can also be dragged up or down | `places_panel` |
| colour | right-click any row — `Shortcut Colour` with the eight folder colours, or `Normal Colour` to clear it; the flag (or the standard row's icon) takes the colour | `theme::colour_menu`, `App::set_shortcut_color` |
| order | dragging a row into a gap moves it there; the gaps are counted like `KFilePlacesModel::movePlace` counts them, and a drop over the row's own place changes nothing | `config::move_row` |
| duplicate rule | a folder that is already a standard row is refused with "That folder is already in the panel — click its row instead." | `App::save_shortcut` |
| persistence | the existing config file, `bookmarks` array plus `shortcuts_expanded`, `shortcut_keys` and `shortcut_colors` | `app/src/config.rs` |

Menu commands now print their key at the right edge (`menu_row`), the way the
original shows them: New Window `Ctrl+N`, New Tab `Ctrl+T`, New Folder `F10`,
Add Shortcut `Ctrl+Shift+S`, Find Duplicates `Ctrl+Shift+D`, Bulk Rename
`Ctrl+Shift+R`, Quit `Ctrl+Q`.

`Ctrl+N`, `Ctrl+Q`, `Alt+1…9`, `Ctrl+Shift+S`, `Ctrl+Shift+D` and
`Ctrl+Shift+R` are additions of this rebuild: the original's own key bindings
for new window and quit are KDE defaults but were not read out of this binary,
so they are marked "estimated" in `mechanics.json`. The badge look (dim mono
pill, 9 px, right edge) is a design choice measured against nothing in the
original, and is marked estimated too.

## Reordering and colouring the shortcuts (asked for by the person)

The person asked for two things: a colour on the shortcut flags, chosen the way a
folder's colour is, and dragging those flags into a different order.

**What the original does with an order.** Reordering lives in the Places view of
KIO, not in dolphin's own binary, and that library keeps its symbol table, so
these are real names and addresses in `libKF6KIOFileWidgets.so.6.31.0`. Ghidra
loads the library at image base `0x100000`, so a `nm` offset gains `0x100000` in
the decompiler.

| function | offset | decompiler address | what it does |
| --- | --- | --- | --- |
| `KFilePlacesModel::movePlace(int, int)` | 0x96220 | 0x196220 | the actual reorder (evidence `ev_e59ce745…`) |
| `KFilePlacesModel::dropMimeData(QMimeData const*, Qt::DropAction, int, int, QModelIndex const&)` | 0x92d00 | 0x192d00 | the drop entry point (evidence `ev_5fab7c5b…`) |
| `KFilePlacesView::dropEvent(QDropEvent*)` | 0xba880 | 0x1ba880 | turns the pointer position into a row, forwards an internal move (evidence `ev_75f4ae9f…`) |
| `KFilePlacesView::dragMoveEvent(QDragMoveEvent*)` | 0xae590 | 0x1ae590 | tracks the row under the pointer (evidence `ev_b12935eb…`) |
| `KFilePlacesView::paintEvent(QPaintEvent*)` | 0xadb80 | 0x1adb80 | draws the drop indicator (evidence `ev_9396d451…`) |

What `movePlace` says, read line by line:

* the second argument is an **insertion slot**, not a row: the function builds the
  gap before the bookmark at `param_2` and clamps it to the list length;
* `to == from` and `to == from + 1` are refusals — the code jumps to the same
  `uVar7 = 0` return in both cases, so letting a row go over its own place, or
  over the gap immediately below it, changes nothing;
* the destination is then pulled back to the dragged place's own **group** (the
  integer at `+0x118` of the item data, i.e. Places vs Devices vs Remote). The
  loops walk up or down until the group id changes and stop there, so a place can
  never be dragged into another section;
* the move itself is `QAbstractItemModel::beginMoveRows`, then
  `KBookmarkManager::root()` + `KBookmarkGroup::moveBookmark` on the bookmark's
  XML element, then the item array is shifted and `endMoveRows` is called; the
  function returns 1 when it moved;
* so the order the person sees is the order of the bookmarks in the bookmark
  file — there is no separate order number anywhere.

`dropMimeData` ignores a copy (a drop action of 0 returns 1 at once), accepts the
move only for column 0 with a real row and parent, and forwards the row to that
same move. `dropEvent` finds the index under the pointer, hands an internal drop
(`application/x-kfileplacesmodel`) to the model, and marks the event handled.

`paintEvent` is what the person sees while dragging: when the drop flag at
`+0x104` is set it draws a **line across the viewport in the gap** (pen taken from
the `Alternate` palette brush with its alpha lowered, several `QPainter::drawLines`
calls), and when the on-place flag at `+0x103` is set it highlights the row under
the pointer with a style primitive instead. So a drop between rows shows a line,
not a shifted row.

**What the rebuild does with that** (`app/src/config.rs`, `app/src/main.rs`):

* `config::move_shortcut(&mut Vec<Bookmark>, from, to)` implements exactly the
  slot rule above, including both refusals and the "down lands at `to - 1`" shift;
* the rows in the Shortcuts panel ask egui for a drag as well as a click, so a
  press-and-release in place is still an ordinary click (`row_tinted`);
* while a row is carried it is outlined and the pointer turns into a grabbing
  hand; the gap under the pointer gets a 2 px accent line with a dot at its left
  end, drawn from the row top when it is above a row and from the last row's
  bottom when it is past the end;
* dropping runs `move_shortcut` and says `Shortcut moved`; `Alt+1…9` follows the
  new order because the badges are read from the same list;
* `Move Up` / `Move Down` in the row's menu stay, so a person who would rather not
  drag can still reorder;
* only the person's own shortcuts move. The eight standard rows keep the order
  the original gives them, and a dropped standard row is refused, which is the
  same "same group only" clamp read out of `movePlace`.

**The colour.** The original has no coloured places at all: the only colour strings
in `/usr/bin/dolphin` belong to `KColorScheme` (theme handling), and no string
combines "place" with "colour". So this half is an addition.

* the palette is the folder-colour palette (`app/src/foldercolor.rs`, eight
  names and RGB values), and the menu itself is now one shared function,
  `theme::colour_menu`, used by both the folder menu in the file view and the
  shortcut rows, so the two cannot drift apart;
* the menu shows the colour in use with a 2 px white ring, and offers
  `Normal Colour` below the swatches, the same as the folder menu;
* a pinned shortcut's flag is filled with the colour (`PlaceIcon::Bookmark` is a
  filled polygon, so the whole flag takes it); a standard row's small icon takes
  it in the same way;
* the choice is stored in the rebuild's config under `shortcut_colors`, keyed by
  the folder the row points at, because a panel row has no file of its own to
  write to (a folder colour goes into that folder's `.directory`); picking
  `Normal Colour` removes the entry, and removing a shortcut removes its colour;
* a colour follows the shortcut, not the folder: the same folder shown twice
  (once as a standard row, once pinned) is coloured twice, deliberately, so a
  shortcut can look different from the folder it opens.

**Keeping the colour when the row is marked (reported by the person).** The
person said a shortcut "seems to lose its colour" when it is marked. It did: the
row painter drew a selected row's glyph in plain white —

    if selected { Color32::WHITE } else { tint.unwrap_or(PLACE) }

— so the moment a coloured row became the current folder the flag turned white,
and a row with no colour of its own lost its blue-grey too. The white came from
copying the original, where it costs nothing: measured in the original's own
window (`app/shots/orig-places.png`, fresh profile, Home row selected), every
Places icon is drawn at `#fcfcfc` whether selected or not, i.e. the original's
places are monochrome and cannot lose a colour when one is picked out. The
rebuild's places are tinted, so the same code threw information away.

The row now keeps its colour and only has its shade lifted, by
`theme::SELECTION_LIFT = 0.32` towards white, so it reads on the blue selection
band (`App::place_icon_colour`, used by `row_tinted`):

| row state | colour drawn |
| --- | --- |
| marked, colour `#c44842` (Red) | `#d7837e` |
| marked, no colour of its own | `#b8cbd8` (the place blue-grey, lifted) |
| unmarked | the colour exactly as chosen, or `#96b2c6` |

Measured in `app/shots/marked-colour.png` (61 px of `#d7837e` on the band) and
`app/shots/marked-plain.png` (60 px of `#b8cbd8`, no white glyph). `--selftest`
checks the rule: an unmarked row keeps its exact colour, a marked one stays red
rather than becoming white, and a row without a colour stays blue-grey.
`--keep-settings` was added so a picture can be taken with the person's own
shortcuts and colours instead of factory ones.

**Estimated (marked `estimated` in `mechanics.json`):**

* which of the two gaps a pointer is nearer to. `movePlace` only receives the
  chosen slot; the choice is made in Qt's item-view drop indicator, which this
  rebuild does not link. The rebuild compares the pointer's y with the row's
  centre line, the usual half-row rule;
* the width and alpha of the drop line: the original takes them from the theme's
  `Alternate` brush, and the exact values are not constants in the code read
  here. The rebuild uses its own accent colour at 2 px.


## Shortcut groups (asked for by the person)

The person asked for a row that holds other shortcuts — the same flag icon as a
shortcut, folding open to reveal what is inside it. The panel had one flat list
of bookmarks, addressed by index, so the model had to grow a level before the
drawing could.

**The shape.** A `Bookmark` gained `group`, `open` and `children`; all three
default, so a settings file written before groups loads exactly as it did — its
rows come back as plain shortcuts. A group keeps its own name and an empty
`path`: it stands for no folder, and the panel never navigates to it.

| what | how |
| --- | --- |
| address | `config::Spot::{Top(i), In(group, child)}` — one row of the person's list, wherever it sits. The index `len` is the gap after the last row, which is where a drop at the bottom lands |
| the move | `config::move_row(tree, from, to)` takes the row out, shifts the destination for the removal, and inserts it before `to`. It refuses a drop on its own place, on the gap right below it, and — one level is what the panel draws — a group inside a group |
| filling a group | a shortcut row dragged onto a group row is appended to it and the group opens, so the row does not disappear into a folded box; `Move to Group ▸` in a row's menu does the same without the pointer |
| emptying it | a child dragged to the top level lands at the gap the line marks; `Move out of Group` in its menu |
| folding | a click anywhere on the group row toggles `open`, which is saved with the list |
| removing | `Remove Group` dissolves the container and leaves its shortcuts at the top level, in their order, where the group stood — nothing the person pinned is thrown away by removing the box |
| drawing | the group row carries the same `PlaceIcon::Bookmark` every shortcut has, with the panel's `chevron_down`/`chevron_right` in front of it; its children sit 14 px in, so their icons line up under the group's name (`row_tinted_at` in `app/src/main.rs`) |
| the keys | a group takes no `Alt+N` slot: `shortcut_entries` leaves groups out, so the jump keys and the badges stay on real folders |
| duplicates | one folder, one row — `config::shortcut_paths` walks children too, and `App::save_shortcut` refuses a second row for a folder that is already inside a group |
| the editor | the same little window, with the folder field and the suggestions left out: `New Group` / `Rename Group` ask for a name and nothing else (`ShortcutEdit::group`) |

`--selftest` holds the model to it: a shortcut dropped on a group is in its
children and the group opens; dragged back out it is at the top level again; a
group is refused inside a group; `dissolve_group` leaves `[a, b]` where the group
stood; a folder inside a group can still be found by path; an older
`{"name": …, "path": …}` row loads as a plain shortcut; and a group with two
children and `open: false` comes back from the settings file exactly as it went
out.

## The location bar: click to type, paste an address (asked for by the person)

The original's own help text for the location bar, string at `0x132138` in
`/usr/bin/dolphin` (referenced from `sub_65ec0`, the "what's this" text):

> "This toggles the *Location Bar* to be editable so you can directly enter a
> location you want to go to. You can also switch to editing by clicking to the
> right of the location and switch back by confirming the edited location."

So the rule read out of the program is:

| what happens | rule | evidence |
| --- | --- | --- |
| a click on the bar that misses the breadcrumbs | the bar becomes a text field | string `0x132138`, `sub_65ec0` |
| confirming the text | the address is opened and the bar goes back to breadcrumbs | same string ("switch back by confirming") |
| the toggle action | `Make location bar editable`, string `0x12e6db`, wired in `sub_d5050`; the shortcut is the KDE standard `Ctrl+L` | strings `0x12e6db`, `0x12e6f6` |
| the bar's text when opened | the current folder's path (`DolphinView::url()` / `viewPropertiesUrl()` at `0x173f90`, `0x17f0f0`) | named symbols in `libdolphinprivate.so.6` |
| a file address, not a folder | `DolphinView::setUrl` (`0x17e9b0`) only ever loads a directory, so the view is opened at the file's folder and then `DolphinView::selectFileOnceAvailable` (`0x173b40`) selects the item as soon as the listing's `itemsInserted` signal arrives | pseudo-C of `0x17e9b0` (`loadDirectory`), pseudo-C of `0x173b40` (connect to `itemsInserted`, then select) |
| where the field is | the toolbar row, in a rounded 1 px box with the breadcrumbs inside it | live capture `checks/orig-live/live.png` |

What the rebuild does with that (`app/src/views.rs`, `app/src/state.rs`):

* `Pane::breadcrumb_ui` registers the bar's whole rect as a click target. A
  click that lands on a breadcrumb navigates, as before; any other click inside
  the bar calls `Pane::begin_location_edit`.
* `begin_location_edit` fills the field with the current path and selects all of
  it, so `Ctrl+V` replaces the address instead of appending to it.
* `Pane::navigate_input` → `resolve_location` accepts what people actually
  paste: plain paths, `~`, `~/…`, `$HOME/…`, quoted paths, and `file://` links
  with `%20` escapes. A folder opens. A file opens its folder and
  `Pane::apply_pending_select` selects it once the listing is there, which is
  the `selectFileOnceAvailable` behaviour above. Anything else keeps the field
  open and says "There is nothing at "…"." instead of showing an empty folder.
* `Escape` cancels, `Enter` confirms, `Ctrl+L` toggles — the same three ways in
  and out as the original.
* The whole-address-selected-on-open detail is not in the strings we read; it is
  standard behaviour of the original's text field and is marked "estimated" in
  `mechanics.json`.

Checked by driving the built window on a virtual display: a click at the empty
right end of the bar turns it into a field with the path highlighted
(`app/shots/ui-click.png`), a pasted `…/gallery/readme.md` fills it
(`app/shots/ui-paste2.png`), and Enter returns to breadcrumbs with `readme.md`
selected and the status bar reading "1 item selected (10 B)"
(`app/shots/ui-enter.png`). The same rules are covered by `--selftest`:
"a pasted address for a folder opens it", "…for a file opens its folder and
selects the file", "a file:// link and a home shortcut both resolve",
"an address that leads nowhere says so and stays put".

Two things that came out of testing the bar in a running window and are now fixed
in the code:

* A start is **one view**. Split is a choice made in the window (F3, the menu
  switch, or *In the other pane*) and is neither restored nor written back to the
  settings file, so the app never opens as two folders and never asks the person
  to undo a choice they did not make this run. An older file that says
  `split: true` opens single, and the next save clears the flag.
* A captured picture used to write the factory config back over the person's
  settings (pinned folders included). Saving is now skipped in `--screenshot`
  mode, which also keeps the check image identical from run to run.

Verified again in the running window at the time of this build: click on the
empty end of the bar → field with the path selected; `Ctrl+V` with a path on the
clipboard → `/home/mjbayes/Pictures` in the field; Enter → the folder opens with
breadcrumbs back and the other pane untouched.

**Asked for by the person: a small copy button at the right end of the bar.**
"I'd like next to the address bar a small copy button that copies the address."
It is drawn inside the bar's own last stretch — `LOCATION_COPY_W` (28 px) is
taken out of the crumbs' room and out of the hover plate's width first, so the
current folder can never be drawn under it — and it is the same widget in the
toolbar's bar and in a split view's per-pane bar, because both draw
`Pane::breadcrumb_ui`. A click copies `Pane::display_path()` through the very
call the crumb menu's *Copy Location* already makes (`ui.ctx().copy_text`), says
"Location copied." in the toast, and deliberately does **not** switch the bar to
a text field: the press is marked `copied` and the bar's own
`if bar.clicked() && !crumb_clicked && !copied { begin_location_edit() }` skips
it. The picture is a new glyph, `theme::draw_glyph("copy")` — two overlapping
sheets, drawn with a thinner 1.3 px line and a size up from the other glyphs,
because at this glyph's 11 px a 1.7 px stroke on a 6 px page fills it solid and
the pair read as a blob in the first screenshot.

Checked on a virtual display (`Xvfb :99`, a copy of the person's config): the
button draws as two sheets at the bar's right end with no overlap on the
breadcrumbs, and a click on it in a live window raises the "Location copied."
toast while the bar stays in breadcrumbs (`app/shots/` capture in the session
that made it). `--selftest` at that build: 180 PASS, "all checks passed".


**A path with `..` in it no longer leaves a phantom segment (fixed this round).**
Found by opening the rebuild with `--dir …/app/../checks/demo`: the breadcrumb is
built from the path's plain components, so it drew `… dolphin > app > checks >
demo` — the `app` that the address steps out of, with the `..` itself silently
dropped, because the breadcrumb only keeps `Component::Normal` parts. The
original never shows this: its location bar is built from the folder it is in
(`DolphinView::url()` / `viewPropertiesUrl()` at `0x173f90` / `0x17f0f0`, and the
KIO breadcrumb below them), not from the string that led there, so a folder has
exactly one breadcrumb trail however it was reached.

`fsutil::tidy_path` now resolves `.` and `..` lexically before the path is
stored, from `Pane::load` — the funnel every navigation already goes through
(places, tabs, address bar, Back/Forward, split view). Rules, as written:

| input | shown |
| --- | --- |
| `/usr/share/../lib` | `/usr/lib` |
| `/home//me/./notes/` | `/home/me/notes` |
| `/..` | `/` |
| `trash:/` (a virtual location, not a folder on disk) | unchanged |
| a relative path | unchanged |

It is lexical on purpose: resolving it with the filesystem would turn a symlink
into its target and change where Back and the breadcrumbs point. `--selftest`
covers all five rows above ("the location bar shows the folder itself, not a
path with dots in it"). Verified in the running window: started with
`--dir …/app/../checks/demo`, the bar reads
`/ home mjbayes Documents Craft Anything dolphin checks demo`
(`app/shots/tidy-crumb.png`), and the Add Shortcut dialog's pre-filled folder is
likewise the tidy path.


## The icon grid: how much space sits between columns (asked for by the person)

The person asked for the icons view to stop wasting horizontal space so more
icons fit on screen at once. Two kinds of evidence went into the change.

**The original, measured.** Two captures of dolphin 26.08.2 in icons view, same
window and same 592 px wide view, zoomed to 64 px and to 160 px
(`checks/orig-zoom/icons-64px.png`, `checks/orig-zoom/icons-160px.png`), were
measured pixel by pixel: five demo files lay out as 4 columns at 64 px with the
icon centres **148 px** apart, and as 3 columns at 160 px with centres **197 px**
apart. In both cases the pitch is the view width divided by the column count
(592 / 4 = 148, 592 / 3 = 197), i.e. the original distributes the free width
between the columns instead of leaving it all at the right edge.

**The original, in code.** `KItemListViewLayouter::doLayout()` @0x161bb0 does the
same arithmetic: it divides the usable view width by the item width
(`vdivsd` @0x161c79), truncates (`vcvttsd2si` @0x161c8a) and clamps the result to
at least one column (`cmovle` to 1 @0x161c90). The per-item width itself comes
from the size-hint resolver (`KItemListSizeHintResolver::sizeHint` @0x159820,
filled by `updateCache` @0x1597c0 → `KItemListView::calculateItemSizeHints`
@0x103120); how that hint mixes the icon size and the label width is not
traced, so the *effective* column counts above are quoted from the captures
rather than derived from the hint formula.

**What the rebuild does now** (`app/src/views.rs`, `views::icon_grid`):

* a cell needs `max(icon + 24, 88)` px — the width now follows the zoom instead
  of sitting on one fixed floor, which was the old bug: the previous code used
  `max(icon * 1.35, 96) + 18`, i.e. 114 px for every icon size from 16 to 64 px,
  so at 32 px icons the gap between columns was wider than two icons;
* the columns share the free width evenly (`pitch = width / columns`) with a 2 px
  gap, as the original does, so nothing is stranded at the right edge;
* the cell is `icon + 46` px tall when the label needs two lines and `icon + 32`
  when it needs one (below 32 px), because the old height clipped the second
  line at small zooms;
* labels now break after a space, hyphen, underscore, dot or slash and fall back
  to a hard split, so "archive-backup.zip" fills two lines instead of being cut
  to "archive-back…" (`views::wrap_label`).

Result at a 1000 px wide view: 11 icons per row at 64 px and 11 at 32 px, against
8 and 10 before. The original fits 4 per 592 px at 64 px (≈7 per 1000 px), so the
rebuild is deliberately tighter than the original here — that is what the person
asked for. `--selftest` guards it with "the icon grid packs many files into a
row", and `mechanics.json` carries the numbers under the `icons view` group.


## Portrait pictures: the cell follows the picture, not the square (asked for by the person)

The person said that a portrait picture still reserves a square slot, so the
space left and right of it is wasted. That is exactly what the original does,
and now the rebuild does not.

**The original, in code.** `KItemListViewLayouter::doLayout()` in
`libdolphinprivate.so.26.08.2` at **0x261bb0** (the same function sits at
0x161bb0 in `/usr/bin/dolphin`) works in two steps:

* the number of columns is `floor(view width / (item margin + item width))`,
  clamped to at least one (`vdivsd` at 0x261c79, `cvttsd2si` at 0x261c8a,
  clamp at 0x261c90), and then the leftover width is shared equally between the
  columns (`0x261cd0`–`0x261ce0`: `leftover / (columns + 1)` added to the pitch);
* every item in a row is given the *same* width: the size-hint width is raised
  to at least the configured item width (`vmaxsd` at 0x261ffb, stored once per
  column), and the row breaks after exactly `columns` items.

So the column is as wide as the square icon box no matter what is drawn in it.
Inside that box `KStandardItemListWidget::drawPixmap` @0x135bb0 fits the
preview with `KPixmapModifier::scale` @0x15e820: aspect kept, picture centred.
A 3:4 photo therefore fills 48 of a 64 px box and a 9:16 photo only 36, with the
rest empty on both sides — the person's complaint, confirmed in code.

**What the rebuild does now** (`app/src/views.rs`):

* `views::thumb_size(icon, aspect)` keeps the same aspect-fit rule as the
  original, so pictures are drawn at exactly the size the original would give
  them;
* `views::icon_cell_width(icon, aspect)` makes the *cell* that wide instead of
  square, plus 4 px of padding on each side (`ICON_CELL_PAD`). A cell never
  drops below `views::label_floor` = `clamp(icon × 0.75, 40, 96)` px, which is
  what keeps a two-line name from being squeezed to nothing;
* because cells now differ in width, the fixed column count is replaced by
  `views::pack_icon_rows`: a shelf layout that walks left to right and starts a
  new row when the next cell no longer fits. Row height stays `icon + 46` px
  (two label lines) or `icon + 32` px (one), so labels still share a baseline;
* the picture shape comes from `search::probe_image_size`, which reads the
  width and height out of the JPEG/PNG/GIF/BMP/WebP header once per file and
  caches it — no decoding, so a 300-photo folder still lays out instantly. A
  file whose header cannot be read is treated as square;
* a wide picture keeps the full cell width but is drawn shorter and centred
  vertically in the box, since its empty space is above and below rather than
  at the sides;
* when the list is long enough to scroll, the rows are packed a second time with
  the scroll bar's ~14 px strip taken off the width, so the last cell of a row is
  never pushed under the bar;
* a name that would leave one or two letters alone on the second line keeps a
  single, fuller line instead ("pic-000.jpg" stays on one line rather than
  breaking to "pic-000.jp" + "g").

Effect at 64 px icons and a 1000 px wide view: a square picture or a folder
still gets a 72 px cell (13 per row), while a 3:4 photo gets 56 px and a 9:16
photo 56 px as well (17 per row), against 72 px and 13 per row before this
change and 100 px in the version before that. In `~/Pictures` with phone
screenshots the first row went from 11 items to 15.

`--selftest` guards the rule with "a tall picture gets a tall, narrow cell"
(9:16 picture measured at 36×64 px, cell narrower than the square one, at least
17 per 1000 px row) and keeps the older "the icon grid packs many files into a
row" check. `mechanics.json` carries the numbers under the `icons view` group.

**Not done:** the cell width follows the picture only; the *row* height is still
one value for all items, so a very wide picture leaves vertical space above and
below itself. A justified gallery layout (rows stretched to fill the width)
would use that space too, but it would break the even label baseline this view
keeps with the details and compact views.

## The picture wall: rows that fill the width (asked for by the person)

The person liked the new *Pictures — thumbnails of this folder* button but said
the thumbnails sit on a square footprint, which leaves wasted space between
them. That square is the one the wall inherited from the image browser it was
rebuilt from: a card is `width: var(--thumb-size)`, and the picture is fitted
inside it. At 200 px a 16:9 shot is therefore drawn 200×112 — the card is 88 px
taller than the picture — and a 9:16 shot is drawn 112×200, so the card is 88 px
wider than the picture. Two portrait pictures consequently stood 44 + 12 + 44 =
**100 px** of empty wall apart, and two wide ones had the same 100 px between
their rows; the square card, not the picture, decided the spacing. Even two
square pictures were 11 + 12 + 11 = **34 px** apart, because each card carried
8 px of padding and a 3 px mat around a 194 px picture. The wall now leaves
exactly the 12 px gap between any two pictures, square or not.

Seen in the previous build's own window picture (`app/shots/gallery1.png`,
200 px cards): five cards in a row, five square wells, each holding a picture
with a band of empty wall above and below it or left and right of it.

**What the wall does now** (`app/src/gallery.rs`):

* every picture is laid out at its own aspect ratio; the frame around a
  thumbnail is the picture and nothing else, so the browser's 8 px card padding
  is gone (the 12 px gap between pictures is kept, `wall_rows`);
* a row takes pictures until the next one would no longer fit beside them at the
  slider's height, so every picture on the wall is exactly that tall (**changed
  in the pass described under "The picture wall keeps one size for every row"
  below — the earlier version stretched each row to the window width instead,
  which is what made the last row look bigger than the rest**);
* the slider now means *height of the pictures in a row* rather than the side of
  a square, still 50–400 px;
* the last row is packed like every other one, so it carries the same height as
  the rows above it; `ROW_STRETCH_MAX` (1.6 × the slider height), which used to
  cap a lone leftover photo, is gone with the stretching;
* the aspect ratio is held inside 1:5 … 6:1 (`ASPECT_MIN` / `ASPECT_MAX`) so a
  damaged header or a stitched panorama cannot take a whole row; folders and
  pictures whose header cannot be read are laid out square, as before;
* the packing is virtualised by the scroll area's clip rectangle: rows above or
  below the visible band are skipped, so a folder of a thousand pictures still
  only draws the dozen on screen.

At 200 px in a 1180 px pane the demo folder of 13 entries laid out **5 + 5 + 3**
across three rows, with no empty band inside any row (`app/shots/wall/mixed200.png`);
at 400 px the same folder gives rows of 3 (`mixed400.png`), at 50 px all 13 fit
in one row (`mixed50.png`). A folder of three pictures (`pair.png`) puts them
side by side at 1.6 × the asked height, flush left, instead of three square
wells with a picture in the middle of each.

`--selftest` guards the rule with "every picture is as wide as its own shape, so
no bands sit between them": it packs a wide, a tall, a square, a 4:3 and a 3:2
picture into a 1000 px wall, then checks that every row marked full adds up to
1000 px and that the wide picture is at least twice as wide as the tall one.
`mechanics.json` carries the numbers under the `picture wall` group.

**Left alone on purpose.** Only the added picture wall packs whole rows. The
icons view keeps its own shelf layout from the earlier change — a cell as wide
as its picture needs, with one height for the row — so a very wide picture there
still leaves a little wall above and below itself; the compact and details views
stay exactly as the original draws them. Stretching those rows too would break
the label baseline the icons view shares with the details view, which is the
trade-off noted above.

## Read out of the code with the decompiler: the status bar, the selection, the disk-space button

Everything in this section comes from `native_function_pseudocode` (Ghidra
12.1.4) on the two installed files — `/usr/bin/dolphin` (image base `0x100000`,
6865 procedures) and `/usr/lib/libdolphinprivate.so.6` (26.08.2, image addresses
equal to file offsets). The raw answers are kept in `rea/code/` and `rea/mcp2/`;
the shell script that asks for them is `rea/batch.py`.

### Status bar text — `DolphinView::emitStatusBarText` @0x272f40

The function takes `(int folderCount, int fileCount, unsigned long long
fileSize, DolphinView::Selection)` and builds the line from several plural
message ids instead of one string. What it does, in order:

| step | rule | string |
| --- | --- | --- |
| folder phrase | `folderCount == 1` → singular, else `%1 folders` | `1 folder` `0x1bf6ab`, `%1 folders` `0x1bf6a0` |
| file phrase | `fileCount == 1` → singular, else `%1 files` | `1 file` `0x1bf6bd`, `%1 files` `0x1bf6b4` |
| nothing at all | `fileCount < 1 && folderCount < 1` → the empty line, no size | `0 folders, 0 files` `0x1bf6ea` |
| folders only | `fileCount < 1` → the folder phrase **without any size** | — |
| files only | `folderCount < 1` → `"%1 (%2)"` with the file phrase and the size | `%1 (%2)` `0x1becea` |
| folders and files | otherwise → `"%1, %2 (%3)"` | `%1, %2 (%3)` `0x1bf6c4` |
| size | `KFormat::formatByteSize((double)fileSize, 1, …)` — one decimal, binary units | — |

So the earlier note in this sheet that quoted a single `%1 folders, %2 files (%3)`
string is wrong: no such string exists in either binary. The rebuild's
`status_counts` (`app/src/main.rs`) now follows the table above; `--selftest`
checks the four shapes.

### The same line when something is selected — same function, `Selection` flag

With the selection flag set (`param_5 == 0`) the very same composition runs, but
both phrases switch to their "selected" plural forms:

* `1 folder selected` `0x1bf66c`, `%1 folders selected` `0x1bf658`
* `1 file selected` `0x1bf690`, `%1 files selected` `0x1bf67e`

The consequences, all of which the rebuild now reproduces:

* a selection of files carries the size of the selected files —
  `2 files selected (1.5 KiB)`; the old code dropped the size;
* folders alone never carry a size — `1 folder selected`;
* a mixed selection is *not* collapsed to "%1 items selected":
  it reads `1 folder selected, 2 files selected (1.5 KiB)`;
* `%1 items selected` (`0x22ed75` in `/usr/bin/dolphin`) is used by the
  **Information panel**, not by the status bar (next but one section).

`--selftest` now checks all three shapes.

### The disk-space button — `FUN_001e6a00` @0x1e6a40 in `/usr/bin/dolphin`

This is the function that fills the status bar's free-space indicator. It reads
the total size at `+0x20` and the free size at `+0x28` of the space info object
and computes the used share as

     pct = (int)(((double)(total - free) * 100.0) / (double)total + 0.5)

i.e. **round half up** before truncating. A volume with 999 of 1000 bytes used
therefore shows `100%`, where the rebuild's old integer division
(`(t - f) * 100 / t`) showed `99%`. `fsutil::used_percent` carries the formula
and `--selftest` pins it (`999/1000 → 100%`, `510/1010 → 50%`).

The same function also settles what the bar *says*:

| element | text | string address |
| --- | --- | --- |
| button text | `%1 free` — `KIO::convertSize(free)` only | `0x12ec43` |
| tooltip | `%1 free out of %2 (%3% used)` | `0x12ec68`, and `0x137448` with the extra line `Press to manage disk space usage.` (`0x137465`) |

When the volume reports no size (`total == 0`) the widget is hidden outright
(`QWidget::hide`), so nothing is printed. The rebuild shows `355.6 GiB free`
in the bar with the full sentence in the hover text and nothing at all when the
total is unknown. The second line, "Press to manage disk space usage.", is now
true as well: since this pass the rebuild carries its own disk-usage window
(`src/space.rs`, "Manage Disk Space Usage" in the **Tools** menu), so the
sentence no longer points at something that cannot be opened here.

### Information panel with several items selected — `FUN_001f76f0` @0x1f76f0

The selection count is read at `+0x98`. When it is **greater than one** the
function builds a `dialog-information` icon (`QIcon::fromTheme`), sets the label
`%1 item selected` (plural form `%1 items selected`, string `0x22ed75`), clears
the per-file rows (`Baloo::FileMetaDataWidget::setItems`) and hides the widget —
so a multi-selection shows the information icon and the count, **without a
total size**. With exactly one item it shows that item's metadata instead, and
with none it falls back to `KIO::stat` of the folder URL.

The rebuild's Information panel used to append the size in brackets to the
count; it now shows the circled information mark and `N items selected`, and the
size of a selection lives only in the status bar, where the original puts it.

### Factory defaults — the three settings constructors

Read out of the KConfigSkeleton `ItemInt`/`ItemBool` calls (the last argument is
the default), not from the person's own `dolphinrc`:

| settings object | address | factory values |
| --- | --- | --- |
| `IconsModeSettings::IconsModeSettings` | `0x2b1ac0` | `IconSize` 32, `PreviewSize` 64, `TextWidthIndex` 1, `MaximumTextLines` 3 |
| `CompactModeSettings::CompactModeSettings` | `0x2af670` | `IconSize` 16, `PreviewSize` 48, `MaximumTextWidthIndex` 0 |
| `DetailsModeSettings::DetailsModeSettings` | `0x2b0f10` | `IconSize` 16 (at `+0x2c`), `PreviewSize` 48 (at `+0x30`), `LeftPadding` 20, `RightPadding` 20, `HighlightEntireRow` true, `ExpandableFolders` true |

`DolphinView::updateDefaultZoomLevel` @0x27dd60 then converts those sizes into
the zoom a fresh view opens with: it takes `PreviewSize` while previews are
shown and `IconSize` when they are off, and calls
`ZoomLevelInfo::zoomLevelForIconSize` @0x2a63a0. That gives **icons 4, compact 3,
details 3** with previews (64, 48, 48 px) and **icons 2, compact 0, details 0**
without (32, 16, 16 px). The earlier "estimated" defaults in this sheet are
replaced by these numbers, and a config file that predates the `zoom` key now
falls back to the same 4/3/3 instead of 4/0/0.

### Ctrl + wheel — `DolphinView::wheelEvent` @0x272710

Kept here because the person asked for wheel zoom: the handler first tests the
modifier byte (`param_1[0x23] & 4`, i.e. Qt's ControlModifier); without it the
event is accepted and nothing happens. With it, the wheel delta (Qt's
1/8-degree units) is added to a running sum at `+0xcc`; every `0x78` = **120**
units — one wheel notch — calls `slotIncreaseZoom` (or `slotDecreaseZoom`) once
and subtracts 120 from the sum, keeping the remainder for the next event.
`--selftest` and the rebuild's `state::wheel_zoom_steps` implement exactly that.

### The toolbar row: the location bar and the buttons beside it

The person reported that the sort menu overlapped the address bar. Two separate
faults produced that, and both are in the rebuild's own layout, not in the
original's:

1. **A guessed width for the right-hand cluster.** `App::top_toolbar` reserved a
   fixed 268 px for the buttons to the right of the location bar — menu, search,
   filter, split, the three view buttons and the sort control — while those
   controls actually need 317–327 px at the rebuild's metrics (7 × 30 px icon
   buttons, two 4 px separators, nine 2 px gaps, plus the sort button's measured
   text). `Layout::right_to_left` then started 50–60 px further left than the
   space it had been given and painted the sort label on top of the bar. At
   1440 px the overlap fell into the bar's empty right end; at 980 px it landed
   on the bar's border and text (`app/shots/toolbar-before.png`).
2. **A bar that grew to fit its contents.** The bar was an `egui::Frame` whose
   inner `Ui` got `set_min_width`; the breadcrumb buttons are unbreakable, so a
   long path made the frame's own rect wider than the row allotted to it and its
   background was painted underneath the sort control. The field's outline now
   has a fixed rect, its contents are clipped to it, and the breadcrumbs elide.

What the original does, from its own window (`checks/sort-bar/orig-760.png`):
the toolbar is Back / Forward / Up, then a rounded location box, then the
view-mode and view buttons; the box **ends before the buttons** and is the part
that gives way when the window narrows. That is the rule the rebuild now keeps.

| what | value | where it comes from |
| --- | --- | --- |
| toolbar row height | 46 px | live capture `checks/sort-bar/orig-760.png` |
| toolbar icon control | 30 × 30 px | `app/src/main.rs`, `toolbar_button` |
| gap between bar and cluster | 8 px | rebuild spacing, **estimated** |
| narrowest location bar worth drawing | 110 px | rebuild rule, **estimated** |
| sort control, wide window | label `Sort: Name` | rebuild |
| sort control, narrow window | icon only | rebuild |
| sort control, narrowest | hidden; sorting stays in the app menu's *Sort by* | rebuild |
| the two words (`Find`, `Menu`) | kept to the last; they go only when even a worded row with no sort button will not fit (about 460 px of window) | rebuild rule, changed this round: a row of bare glyphs is what the person could not read |
| long paths | segments drop from the left behind `…`; the current folder stays | rebuild, **estimated** (the original's elision lives in the KIO breadcrumb code) |

`toolbar_metrics(avail, label_w, show_bar)` in `app/src/main.rs` now owns that
arithmetic and keeps one invariant: `bar_w + 8 + cluster_w <= avail` whenever a
bar is drawn. `--selftest` checks it for every window width from 420 to 1800 px
and for four sort-label widths, and also checks that split view reserves no bar
at all.

Verified in the running window on a virtual display: with `FILE_CRAFT_TOOLBAR_DEBUG=1`
the app prints the real rects — at 980 px wide `avail=791`, bar 466.2 px ending at
x=647, cluster 316.8 px starting at x=663, sort button 663–740, no overlap; at
700 px `avail=511`, bar 186.2, sort 383–460. Screenshots at 1440, 980, 820, 700
and 620 px (`app/shots/toolbar-*.png`) show the label clear of the bar, then the
icon-only sort at 620 px, and the menu opening below the button, entirely under
the toolbar. Split view (F3) keeps its per-pane location bars and the sort
control in the toolbar with no bar to collide with. In a window that is not
maximised the app menu is capped to the window's own height and scrolls (its bar
always drawn), because the rows below the fold — About and Quit — were once
simply unreachable: the popup ran off the bottom of the screen and could not move.

**About and Quit are pinned below the scrolling part.** Scrolling kept the rows
reachable but not *findable*: the person asked for an About row that shows the
version, and the row was the one below the fold of a menu twelve tool rows long.
`App::app_menu_footer` is therefore drawn after the `ScrollArea` in the popup, not
inside it — a fixed footer at the popup's bottom edge — so both rows are on screen at
any window height. The row's label and its right-hand column come from
`about_menu_row()`: `About DolphinCraft` and `0.1.8`, so the number is readable in
the menu itself. Clicking it opens `about_dialog`, a small window (the original's
*Help → About Dolphin* is a dialog too) carrying the name at 17 px, `Version 0.1.8`,
the one line, the tag the binary was cut from, the licence, and a Close button;
Escape closes it through the same ladder in `handle_shortcuts` that closes the
other windows. `--selftest` asserts the row's two halves (`the app menu's About row names
the app and shows its release`).

### The buttons at the right end: what each one owns

The person sent a 163 x 60 crop of three unlabeled glyphs — a small triangle, a
magnifier and three lines — and asked what each one uniquely should do. The
triangle and its list have since been removed at his request, so the row now
carries the magnifier and the three lines. The
original's own strings and its settings constructor say what the trio is there:

| glyph | the original's string | what it does there | evidence |
| --- | --- | --- | --- |
| magnifier | `Toggle Search Bar` | opens a **search bar**: the tooltip promises to "find files and folders", and Enter looks below the folder | string at file offset `0x12d7de`, action built at `0x67fc8` |
| small triangle | `Open in New Tab` / `Open in New Window` / `Open in Split View` | a split button's destination list — where the picked item opens; the rebuild dropped that toolbar control altogether and keeps the destinations on the folder's right-click menu | strings at `0x12da05`, `0x12da26`, `0x12da39`, built at `0x6bf86`, `0x6c286`, `0x6c40a` |
| three lines | the application menu | the app's own switches, tools and settings | the toolbar's control button |

The confusion is the original's, and it is earned: the same window also carries
a **filter** bar, a different control with different wording — `FilterBar` is a
`GeneralSettings` bool at `this+0x82`, default false, added to kconfig in
`GeneralSettings::GeneralSettings` (string `FilterBar` @`0x002c0a90`, referenced
at `0x2b8853` and `0x2b8886`), with `Remove Filter` (string `0x12e119`, used at
`0xbcaef`) and `Keep Filter When Changing Folders` (`0x1350c8`). So "narrow
what I am looking at" and "search below this folder" are two controls in the
original, and the magnifier is the second one.

The rebuild gives each button **one job and the word for it** — two buttons, because
the person asked for the toolbar's `Open` (formerly `Open in` with its arrow) to go
as well, and opening a file or folder is what a double-click and the right-click
menu already do:

| button | word | the one job | what it must not do |
| --- | --- | --- | --- |
| Find | `Find` | narrows the list in place as you type; two chips, *This folder* / *In subfolders*, say how far the looking goes | never opens anything, never changes a setting |
| Menu | `Menu` | the app's own settings and tools, grouped New / Tools / View / Settings / Sort by | never touches the person's files |

Three faults were fixed to make that true:

1. **The Menu button was dead to an ordinary click.** It was wired to a
   right-click popup (`Response::context_menu`), so a left click closed a menu
   that had never opened. It is now `Popup::menu`, which toggles on a plain
   click; `--menu` opens it on the first frame so a picture can be taken.
2. **The find bar changed the words and not the list.** The startup path (and
   any path that set the words without a keystroke) never narrowed the listing;
   `Pane::refilter` is now called there too, and `--selftest` types "ap" into a
   four-item folder and asserts the three matching names, the selection count,
   and that closing the bar restores all four.
3. **The words gave way before the sort button.** The toolbar ladder now drops
   the sort key's name first, then the sort button (sorting stays in the
   menu), and only then the words — measured against the location bar's own
   110 px floor at every width from 360 to 1600 px.
4. **The find bar's close button was drawn off the edge and as an empty box.**
   The field's width was reserved from a guess at what followed it, so once a
   search was running — count, Stop, chips — the right-hand cluster was laid out
   past the window edge and the close button disappeared. The count, Stop and
   close now go in a child ui anchored to the row's right edge *first*, the two
   scope chips hang off that cluster's real left edge, and the field is sized
   from where the chips really ended (`FindBarLayout` reports both rects, and
   `--selftest` *"the find bar keeps its close button inside the bar, clear of
   the chips"* asserts `chips.right ≤ close.left` and `close.right ≤ width` at
   720, 900 and 1400 px). The glyph was the second half of the bug: `✕` is not in
   this app's font and drew as a missing-character box, so the button is drawn
   with `theme::draw_glyph("close")` — a line shape, like every other icon in
   the window.

The card that spelled the three jobs out is gone: the person asked for its row
(*What the Two Buttons Do…*) to be removed, so the dialog, its `guide_open` flag,
the F1 binding and the `--guide` flag went with it, and the app menu ends on
*Sort by* instead of a *Help* group that held nothing else.
`app/shots/now/guide2.png` is the last picture of it.

## The Path column in search results (asked for by the person)

An *In subfolders* search puts rows from different folders on one list, and the
details view named only the file, the size and the date — so two files called
`report.txt` were two identical-looking rows and the folder that told them apart
was nowhere on screen. The details view now grows a fourth column while that
search is showing.

| what | value |
| --- | --- |
| when | the pane is showing a search **and** the walk covers the subfolders (`search.is_some() && find_deep`); a *This folder* search has every row in the folder the bar already names, so the column would repeat one value down the list. It also stays away when every hit lies in the searched folder itself, because then there is no folder to name |
| where | between **Name** and **Type** — Name, Path, Type, Size, Modified — drawn by `Pane::column_rects` (`app/src/views.rs`) |
| width | **measured from what the two columns hold**, not from a share of the row. `Pane::measure_search_columns` lays out the widest name and the widest folder of the result with the very fonts the rows draw with (13 px name, 12 px folder) as the batches arrive, and `column_rects` gives each column that width plus its padding — the icon and its gaps live inside the name's. Any room left over is split evenly. Two earlier attempts were wrong in opposite directions: a fixed 42 % capped at 240 px cut deep folders off while the name column sat empty, and a character estimate with a 220 px floor for the name then cut long *names* off. When the row cannot hold both, the numeric columns hand their slack back first (Size and Modified shrink to what their own cells need, never below 44 / 64 px), then the name keeps 220 px if the folder still gets 90 px, and only a row that cannot physically hold both elides anything |
| the text | the folder relative to the folder the search started from (`2024/03`), because the bar above already names the root; `—` for a file lying directly in the searched folder; the file's own full folder if it somehow lies outside the root. `views::hit_folder` |
| the header | a plain label, not one of the four sort buttons: the rows are found by name, not ordered by folder, and a header that sorted nothing would be the lie |

`--selftest` *"a search's columns fit the longest name and folder, not a share of the
row"* builds a tree with a 44-character file name three folders down, runs the
search for real (a bounded wait on `wait_for_search`), measures in a live egui
frame, and at 1600 / 1084 / 700 / 260 px asserts the columns do not overlap and —
while the row is wide enough for both — that `theme::elide_name` returns the long
name and the long folder **unchanged**, i.e. nothing is cut. *"a search hit's folder
is written relative to the folder searched"* covers the three label cases
(relative, `—`, outside-the-root).

## Check for Updates (asked for by the person)

The person's words: *"build a mechanism that checks the github repo if there is a
newer release and offers the update. This should not be automatic but there should
be a 'Check for updates' option in the menu. once the new version is installed, the
app should restart."*

**The row.** `Check for Updates…` is the first row of `app_menu_footer`, above
*About* — the pinned part of the menu, outside the scrolling list, so it is there
whatever the menu's height. While a check or an install is running it says
*Checking for Updates…* / *Installing Update…* and is drawn disabled
(`menu_row_with(..., false)`).

**The check** (`src/update.rs`, `check`). `GET
https://api.github.com/repos/mjb73/DolphinCraft/releases/latest` with a
`User-Agent` (GitHub answers 403 without one) and a 30 s timeout, on a worker
thread; the reply comes back over an `mpsc` channel that `App::update` polls.
`DOLPHINCRAFT_UPDATE_ENDPOINT` points the check somewhere else — a test server,
a file — without a rebuild. The tag is compared numerically, so `0.1.10` is later
than `0.1.9`, which string order would get wrong. The release is read from
`tag_name`, `body`, `html_url` and `assets[].name`/`browser_download_url`; the
asset is `dolphincraft-<version>-<arch>-linux.tar.gz` with its `.sha256` beside
it, which is exactly what `packaging/linux-tarball.sh` and the release workflow
publish (checked against the real v0.1.6 release: eight assets, those names).

**The offer.** A window titled *DolphinCraft X is available*: the version you
have, the release notes in a 240 px scroll area, the tarball's name, and
*Later* / *Install and Restart*. Escape or *Later* puts it away. A release with
no build for this architecture is an error with the architecture named, not a
crash and not a silent offer.

**The install** (`download_and_install`, `install_archive`). Download the tarball
and the `.sha256`, hash the bytes, compare — a mismatch stops here, with the
build on disk untouched — then `tar -xzf` into a scratch folder, take
`<member>/dolphincraft`, copy it beside the running binary as `<name>.new`, make
it 755 and `rename` it over the old one. A running executable cannot be written
into (`ETXTBSY`) but can be replaced by a rename, which is why the new build is
staged and moved in one step.

**The restart** (`restart`). Spawn the installed path with the same arguments,
then close the window, so the next launch is the same folder with the same flags.
The path is carried in `Poll::Restart(PathBuf)` from before the rename: after it,
`current_exe()` answers `/…/dolphincraft (deleted)` — the running process's own
inode — and spawning that fails with `ENOENT`. That is not hypothetical: the first
build did exactly this and reported *"Updated, but the restart failed: the new
build would not start (No such file or directory)"* with the new file correctly in
place.

**The other fault the driving found.** The frame asks to be repainted while a job
runs, so the reply is noticed with the window idle. That request first sat at the
top of `App::update`, before `dialogs` — but the click that *starts* an install is
handled in `dialogs`, later in the same frame, so the request was never made for
that click and the window slept with the install finished and unread. The request
is at the end of the frame now.

**Proof, with a server on this machine.** A fixture release (tarball whose member
`dolphincraft` is a script that writes a marker file) served by
`python3 -m http.server` and reached through `DOLPHINCRAFT_UPDATE_ENDPOINT`, driven
by `xdotool` through the real menu: the offer appeared, *Install and Restart*
replaced the binary and the marker was written by the new build while the old
process exited. The same fixture with a wrong `.sha256` was refused — *"the
download does not match its checksum (70fc038dfc14 …, expected 000000000000)"* —
and the binary on disk still had its old size. Against the real GitHub, with no
override, the check answered *"DolphinCraft 0.1.6 is the latest version — this is
0.1.6."* `--selftest` covers the reply parsing, the numeric comparison, the
checksum file form and a real tar archive installed over a fixture binary
(executable, no `.new` left).

*About* said "Nothing dials out." — it now says it dials out only for this row,
when asked.

## The Type column, and the type written on the page (asked for by the person)

The person's words: *"the extension is different depending on the app chosen but
the icon for the document looks the same. Can you write the filetype into the
empty document thumbnail in a scalable way. Also add the filetype as a column in
the details view and allow it to be sorted ascending and descending like the other
columns."*

**The details column.** Name | [Path] | Type | Size | Modified, from
`Pane::column_rects`. Type takes 18 % of the row clamped to 56–150 px: its floor
holds the header, its share holds the usual labels ("Plain text document" is the
longest), and a longer one elides at its end. It **gives way** — zero width, no
header, no separator, no click target — when the row cannot hold it, because the
name keeps 110 px of its own before a fourth column is worth drawing: a 260 px
window shows Name/Path/Size/Modified, a 700 px one shows all five. The cell reads
`Entry::type_label`, the very function `sort_entries` sorts by, so the column and
the order cannot disagree. Clicking the header sorts by it, and a key that is not
the current one starts the way the original starts it (`descends_first`: Name and
Type ascending, Size and Modified descending), so a second click turns it round.

**The page.** `theme::draw_type_label` writes the extension in the band under the
kind glyph, upper-cased, in the mono face. It is sized rather than fixed:
`Painter::layout_no_wrap` measures the words at 10 px, and the page's own band
(`PAGE_W_FRAC` = 0.64 of the tile, `TYPE_AIR` = 0.92 of that, `TYPE_BAND_FRAC` =
0.12 of the tile's height) is solved for the size by `theme::type_label_px`, with
a 6 px floor and a 15 px cap. Measured: `VECTORCRAFT` 8.6 px on a 96 px tile and
below the floor on a 64 px one; `PCRAFT` and `BLEND` 11.5 px on 96 and 7.7 px on
64; all three capped at 15 px on a 200 px wall tile. A 48 px row icon gets no
label at all rather than a smudge — the Type column carries the words at that
size. The ink is a literal dark grey, not `c(..)`: `c` flips with the light
palette, and the paper this sits on is light in both modes.

`--selftest` *"the type written on a document's page is sized to the page"*
measures with the real font inside a live frame and asserts the drawn width still
fits the page; *"the Type column orders by type both ways, and keeps names ordered
inside a type"* checks that descending reverses ascending and that two files of
one type keep their name order.

## The deep pass: the main program read function by function

This round the original's **main program** `/usr/bin/dolphin` (26.08.2, stripped,
sha256 `341e417b…fad937`) was opened as the analysis target and read with the
decompiler, not with `strings` alone. REA imported it at image base `0x100000`,
so **a Ghidra address is the file offset plus `0x100000`** (a function at file
offset `0xe5750` is quoted as `0x1e5750`). The same base applies to
`libdolphinprivate.so.26.08.2`, whose dynamic symbols are real names.

Strings were found first, then their references were followed into functions:

| string | file offset (= analysed address − 0x100000) | read from |
| --- | --- | --- |
| `Natural` | 0x12eaf2 | `FUN_001e5750` |
| `Alphabetical, case insensitive` | 0x1372e0 | `FUN_001e5750` |
| `Alphabetical, case sensitive` | 0x12eafa | `FUN_001e5750` |
| `%1 items selected` | 0x12ed75 | `FUN_001f76f0` |
| `%1 free` | 0x12ec43 | `FUN_001e6a00` |
| `%1 free out of %2 (%3% used)` | 0x12ec68 | `FUN_001e6a00` |
| `Preview icon size:` | 0x12e777 | `FUN_001dcdb0` |
| `Show previews for` / `… for folders` | 0x12ef59 / 0x12efa6 | `FUN_00217c30` |

Functions read (pseudo-code kept under `rea/deep/`, whole-batch evidence
`ev_4d98f818…b70f97`, settings constructor `ev_e6212217…87f678eb`):

| function | address | what it is |
| --- | --- | --- |
| `FUN_001e5750` | 0x1e5750 | the **View → Display** page of the settings dialog (sorting mode, folder size, date style, permissions style, long names) |
| `FUN_001dcdb0` | 0x1dcdb0 | that dialog's view page: icon/preview size sliders, font, maximum width, details rows |
| `FUN_001f76f0` | 0x1f76f0 | Information panel update (selection count, icon, label) |
| `FUN_001e6a00` | 0x1e6a40 | status bar free-space widget (text, tooltip, capacity bar, hide) |
| `GeneralSettings::GeneralSettings` | 0x2b8630 (main program) | the stored sorting choice and its factory default |

### The three name comparisons, and which one is the default

`FUN_001e5750` builds three `QRadioButton`s in this order, each label passed to
`ki18ndc` with the dolphin context:

1. `Natural` — 0x12eaf2, stored at `this+0x28`
2. `Alphabetical, case insensitive` — 0x1372e0, stored at `this+0x38`
3. `Alphabetical, case sensitive` — 0x12eafa, stored at `this+0x30`

(the third is constructed last but kept at the lower offset, and
`QButtonGroup::addButton` is called in the order +0x28, +0x38, +0x30 — the row
order above is the order they are laid out in).

The value they set is `GeneralSettings::SortingChoice`, an `ItemEnum` created in
`GeneralSettings::GeneralSettings` @0x2b8630. Its three enum entries are built in
this order — `NaturalSorting`, `CaseInsensitiveSorting`, `CaseSensitiveSorting` —
and the `ItemEnum` constructor's last argument is `0`, i.e. **a fresh profile
sorts by `NaturalSorting`**. The three names are the config keys under
`[General]`, so a saved choice is `SortingChoice=NaturalSorting` etc.

What the rebuild now does: `state::NameSort` (Natural / CaseInsensitive /
CaseSensitive) with the same 0/1/2 order, `config.name_sort` written as
`NameSort::index()`, and the three rows in a *Name comparison* submenu of the
sort control **and** of the app menu's *Sort by*, carrying the original's exact
wording. `--selftest` checks the ordering each mode produces
(`file2 < file10`, `B.txt < a.txt`, `a.txt < B.txt`) and that the saved index
round-trips. Pictures: `app/shots/deep/11-sortmenu.png`, `12-submenu.png`.

### The rest of the page those radios sit on — `FUN_001e5750` @0x1e5750

The sorting radios are not a sort dialog of their own. The same widget builds
every row of the **View → Display** settings page, in this order, each label
followed by its `@title:group` heading:

| row | strings (analysed addresses in `/usr/bin/dolphin`) | what it sets |
| --- | --- | --- |
| sorting mode | `Sorting mode: ` 0x22eb17 → `Natural` 0x22eaf2, `Alphabetical, case insensitive` 0x2372e0, `Alphabetical, case sensitive` 0x22eafa | `GeneralSettings` key `SortingChoice` |
| folder size | `Folder size:` 0x22eb66 → `Show number of items` 0x22eb26, `Show size of contents, up to ` 0x22eb3b, `Show no size` 0x22eb59, plus a `QSpinBox` beside the middle row (`setRange(1, …)`, step 1) | `ContentDisplaySettings` keys `DirectorySizeMode` (0/1/2 in that row order) and `RecursiveDirectorySizeLimit` (the spin box) |
| date style | `Date style:` 0x22eb9d → `Relative (e.g. '%1')` 0x22eb73, `Absolute (e.g. '%1')` 0x22eb88 | `ContentDisplaySettings` key `UseShortRelativeDates` (true = relative) |
| permissions | `Permissions style:` 0x22ec01 → `Symbolic (e.g. 'drwxr-xr-x')`, `Numeric (Octal) (e.g. '755')`, `Combined (e.g. 'drwxr-xr-x (755)')` | `UsePermissionsFormat` (bool) with the three format strings `SymbolicFormat` / `NumericFormat` / `CombinedFormat`, all in the ctor below |
| long names | `Long file names:` 0x22ec32 → one radio labelled `Long file names` 0x22ec14 | not traced to a key: the page toggles a single radio, and the ctor's `ElidingMode` (`Right` / `Middle`) belongs to a different group |

The values those rows write are read out of `FUN_001e7af0` @0x1e7af0, the page's
save routine: it tests the three folder-size radios in turn and stores
`DirectorySizeMode = 0, 1, 2` (`0` = number of items, `1` = size of contents,
`2` = no size), stores the spin box in `RecursiveDirectorySizeLimit` and the
sorting radios as `SortingChoice = 0, 1, 2`. Every write is guarded by
`KCoreConfigSkeleton::isImmutable`, so a system-wide lock file wins over the
dialog — the same reason the rebuild's saved settings are only defaults.

The factory values live in the two settings constructors, both in the **main
program**, group `[General]` / `[ContentDisplay]` of `dolphinrc`:

| constructor | address | item | default |
| --- | --- | --- | --- |
| `GeneralSettings::GeneralSettings` | 0x2b8630 | `SortingChoice` (`ItemEnum`, at `this+0xac`) | 0 — `NaturalSorting` |
| | | `HideXTrashFile` (`ItemBool`) | false |
| `ContentDisplaySettings::ContentDisplaySettings` | 0x2b2b70 | `DirectorySizeMode` (`ItemEnum`, at `this+0x18`) | 0 — `ContentCount`, i.e. **a folder shows how many items it holds, not a size** |
| | | `RecursiveDirectorySizeLimit` (`ItemUInt`, at `this+0x1c`) | **10** |
| | | `UseShortRelativeDates` (`ItemBool`, at `this+0x20`) | **true** |

Evidence: `FUN_001e5750` references `ev_e22ccbc6…b84f89b` (string references),
`FUN_001e7af0` `ev_092db445…5202a7b`, `ContentDisplaySettings` ctor
`ev_2ee237b2…be05139a`, `GeneralSettings` ctor `ev_e6212217…87f678eb`; all from
REA's Ghidra 12.1.4 session on `/usr/bin/dolphin` (sha256 `341e417b…fad937`).

So the rebuild's folder rows already show the original's factory choice: a count
(`12 items`), never a recursive size, and the size only after the person asks for
it. The one behaviour this pass changed is the tie-break: in the original one
`SortingChoice` decides how two names compare wherever a name is the deciding
key, so sorting by size, type or date now breaks ties with
`NameSort::compare` rather than always with the natural comparison
(`state::sort_entries`). `--selftest` pins it: with
`Alphabetical, case sensitive` two same-size files order `B.txt, a.txt`, and with
`Natural` they order `a.txt, B.txt`.

### The free-space widget is a button, a bar and a tooltip — `FUN_001e6a00` @0x1e6a40

Read line by line, in this order:

* it returns early — `QWidget::hide()` — when the volume reports no total size
  (`total == 0`) or the widget is flagged invisible, so nothing is printed at all;
* `used% = (int)(((double)(total - free) * 100.0) / (double)total + 0.5)` — round
  half up, **then** truncate (the rebuild's `fsutil::used_percent`);
* the button text is the message id at 0x12ec43 (`%1 free`) with
  `KIO::convertSize(free)` — the free bytes only;
* the tooltip is 0x12ec68 (`%1 free out of %2 (%3% used)`) filled with free,
  total and that same rounded percentage;
* **and the widget also drives a `KCapacityBar`**: `KCapacityBar::setValue(iVar4)`
  with the identical percentage, i.e. a bar filled to the used share, next to the
  button. It is set inside the same `setUpdatesEnabled(false/true)` pair as the
  text, so bar and number always agree.

The rebuild had the text and the tooltip but no bar. It now draws one, 34 × 6 px,
filled to `fsutil::used_percent(free, total)` — visible in the status bar of
`app/shots/deep/10-window.png` between the `… GiB free` label and the `NN px`
zoom label. The tooltip still reads `%1 free out of %2 (%3% used)`.

### The Information panel with more than one item — `FUN_001f76f0` @0x1f76f0

The count is at `+0x98`. When it is **greater than one** the function:

* stops the preview job and any preview movie for the previously shown item;
* loads the `dialog-information` icon from the theme and puts it in the preview
  label (`QIcon::fromTheme("dialog-information")`, then `QIcon::pixmap`);
* sets the label from `ki18ndcp(..., "@label", "%1 item selected")` with the count
  as `%1` — the plural form is `%1 items selected` (string 0x12ed75);
* calls `Baloo::FileMetaDataWidget::setItems()` with an empty list and then
  `QWidget::hide()`, so **no per-file rows and no total size** are shown.

With exactly one item the item's metadata is shown; with none it falls back to
`KIO::stat` of the folder URL. The rebuild already behaved this way (circled
information mark + `N items selected`, size only in the status bar) — this pass
confirms it against the code instead of the capture.

### The view page behind the sort page — `FUN_001dcdb0` @0x1dcdb0

Same dialog, per view mode (`param_2`: 0 icons, 1 compact, 2 details). What it
builds, which is what the original lets a person set:

* two `QSlider`s — icon size and preview size — plus the font row (a combo with
  *system font* / *custom font* and a `Choose font…` button);
* icons mode: a `Maximum width:` combo whose entries are inserted in this order —
  `Unlimited`, `Small`, `Medium`, `Large` (message id `@item:inlistbox Maximum
  width`) — this is the `TextWidthIndex` the icon-cell formula uses;
* details mode: a `Folders:` row with an `Expandable` checkbox, and two radio
  rows, `By clicking anywhere on the row` / `By clicking on icon or name`
  (`@option:radio how files/folders are opened`), i.e. how a click opens an item.

The rebuild keeps its own single click model and does not expose the width steps;
both are recorded here rather than copied.

### Where the earlier "estimated" numbers stand

* name comparison default — **now measured**: `SortingChoice` default index 0 =
  `NaturalSorting` (see above); the note that called *Natural* an estimate is
  superseded;
* "show folders first" and the sort key/order defaults are **now measured** in the
  round below (`ViewProperties` ctor @0x29fdd0, `defaultSortOrderForRole` @0x273910);
  what is still estimated is only which key a brand-new folder opens with, because
  the role is not a constant: `KFileItemModel::loadSortingSettings` @0x194e20 leaves
  the model on the name comparator it builds, and a folder's own `sortRole` overrides
  it whenever the person has changed it;
* details row height 26 px, places 208 px, information panel 288 px stay
  approximations of the theme: the splitter sizes are **not** constants in the
  program — `QSplitter::setSizes` is fed either from the saved config or from the
  live widget widths (call sites at 0x90e2a, 0x927f3, 0x94673, 0x986eb), so the
  original remembers whatever the person dragged rather than opening at a fixed
  width.

## The Sort By menu, read out of the code (asked for by the person)

The person's words: *"if I choose to sort by date descending … this should carry
forward to the next time I open the app."* The sorting this build already had was
a guess in two places — clicking the key that was already chosen flipped the
order, and every key started ascending, so picking *Size* showed the smallest file
first and *Modified* the oldest date first. Neither is what the original does.

The original's sorting lives in `/usr/lib/libdolphinprivate.so.6` (the main program
`/usr/bin/dolphin` is a stripped shell around it: its own string pool holds only
`SortingChoice`, at 0x22cddc, and `SortOrderForUrl`, at 0x23b543). Strings were
found first, then their references were followed:

| string | analysed address | read from |
| --- | --- | --- |
| `SortingChoice` | `/usr/bin/dolphin` 0x22cddc | `FUN_001e7af0` (the View → Display page's write-back) |
| `Sort By` | lib 0x2bfcc6 | `DolphinViewActionHandler::createActions` @0x28e380 |
| `Folders First` | lib 0x2bf50d (`@action:inmenu Sort`) | same function |
| `Show folders first` | lib 0x2bf50d | same string, used as the settings-row wording |
| `Sort by Field` | lib 0x2bfa58 | `createFileItemRolesActionGroup` @0x28d3f0 |
| `Descending` / `ascending`, `descending` | lib 0x2bf502 / 0x2c0448, 0x2c0432 | `createActions` @0x28e380, `slotSortOrderChanged` @0x292640 |
| `Hidden Files Last` | lib 0x2c02fa (`hidden_last`) | `createActions` @0x28e380 |

Functions read with the decompiler (pseudo-code kept under `rea/deep3/`, whole-run
evidence `ev_b684ee56…fd5355` for the role default, `ev_8d30cf28…6e1aedb` for the
role list, `ev_bc293f78…8681c45` for the menu handler):

| function (libdolphinprivate.so.6) | address | what it is |
| --- | --- | --- |
| `DolphinViewActionHandler::createActions` | 0x28e380 | builds every action, including the Sort By menu |
| `DolphinViewActionHandler::createFileItemRolesActionGroup` | 0x28d3f0 | one tickable action per sortable role, role kept in the action's data |
| `DolphinViewActionHandler::slotSortTriggered` | 0x291f30 | a key was chosen: tick it, hand the role to the view |
| `DolphinViewActionHandler::slotSortOrderChanged` | 0x292640 | Ascending / Descending chosen: remember it for the current role |
| `DolphinView::setSortRole` | 0x2716d0 | applies a role and asks for that role's order |
| `DolphinView::preferredSortOrder` | 0x2859a0 | the order last chosen for a role, else its default |
| `DolphinView::defaultSortOrderForRole` | 0x273910 | is this role in the "descending first" set |
| `DolphinView::updateSortFoldersFirst` | 0x27d7c0 | writes the folders-first switch into the folder's properties |
| `KFileItemModel::loadSortingSettings` | 0x194e20 | turns the three name comparisons into two comparators |
| `ViewProperties::ViewProperties(QUrl const&)` | 0x29fdd0 | a folder's fresh defaults: order, folders-first, hidden-last |

**The menu is two radio groups and a switch, not a toggling list.**
`createActions` builds a `KActionMenu` named `sort`, titled *Sort By*
(`@action:inmenu View`, icon `view-sort`), fills it with the role actions from
`createFileItemRolesActionGroup("sort_by_")` — an **exclusive** `QActionGroup`, so
exactly one key is ticked — then `addSeparator()`, then a second exclusive group
holding *Ascending* (`ascending`) and *Descending* (`descending`), then the
*Folders First* toggle (`folders_first`, `toggleSortFoldersFirst`) and *Hidden Files
Last* (`hidden_last`, `toggleSortHiddenLast`).

`slotSortTriggered` is three lines of real work: tick the clicked action, read the
role out of `QAction::data()`, call `DolphinView::setSortRole(role)`. There is no
branch that reverses the order, so **clicking the key that is already ticked does
nothing**. Direction is only ever the pair underneath.

**A new key starts in its own direction.** `setSortRole` @0x2716d0 writes the role
into the folder's properties and then compares `preferredSortOrder(role)` with the
order in force; if they differ it stores the preferred one and pushes it into the
model. `preferredSortOrder` @0x2859a0 looks the role up in a hash of orders chosen
during the session (at `DolphinView+0x130`) and, when the role is not in it, returns
`defaultSortOrderForRole(role)`. That function is a static set built once from the
sixteen pointers at **0x2f3960** (up to `PTR_FUN_002f39e0`) and answers "is this role
in it". The sixteen strings, read out of the library:

    modificationtime  creationtime  accesstime  deletiontime  imageDateTime
    releaseYear       size          width       height        pageCount
    wordCount         lineCount     rating      duration      bitrate
    (the sixteenth pointer lands inside the string "Color Space" and reads "ace",
     so it can never match a role)

A member of that set is held **descending**; everything outside it — `name`, `type`,
`permissions`, `owner`, `group`, `path`, `tags`, `comment` — is **ascending**. So:

| key in this build | role | first direction in the original | in the build now |
| --- | --- | --- | --- |
| Name | `name` | ascending (A → Z) | ascending |
| Size | `size` | **descending** (biggest first) | descending |
| Type | `type` | ascending | ascending |
| Modified | `modificationtime` | **descending** (newest first) | descending |

**A direction chosen by hand stays with that key.** `slotSortOrderChanged`
@0x292640 ticks the two actions and calls `DolphinView::setPreferredSortOrder(role,
order)`, i.e. it writes the order into that per-role hash — for the current role
only. Switching to another key and back therefore comes back to the direction the
person last gave it, and a key that was never touched falls back to the table above.

**Folders First and the two fresh-folder defaults.** `updateSortFoldersFirst`
@0x27d7c0 stores the switch in the *current folder's* view properties
(`ViewProperties::setSortFoldersFirst`) and calls
`KFileItemModel::setSortDirectoriesFirst`. A folder that has never been given one
takes the `ViewProperties` constructor's defaults, and the constructor @0x29fdd0
writes the three bytes `0, 1, 0` at `this+8, +9, +10`: **sort order ascending, folders
first on, hidden files last off**. That is where "folders first is on by default"
comes from — the earlier sheet only guessed it.

**What the three name comparisons really do.** `loadSortingSettings` @0x194e20
reads `GeneralSettings+0xac` (`SortingChoice`) and sets two things: a natural-sort
flag at `this+0x60` and the `QCollator`'s case sensitivity at `this+0x58`.

| SortingChoice | natural compare | collator case |
| --- | --- | --- |
| 0 `NaturalSorting` (default) | **on** | insensitive |
| 1 `CaseInsensitiveSorting` | off | insensitive |
| 2 `CaseSensitiveSorting` | off | sensitive |

So *Natural* is not "the byte order with digits handled": it is natural order **with
case folded**, which is what `state::NameSort::Natural` does through
`fsutil::name_cmp`. The two alphabetical modes differ from each other only in that
one collator flag; this build compares case-folded strings and exact strings
respectively, because a `QCollator` is ICU-backed and the rebuild does not ship ICU —
that difference is recorded as an estimate, and only for accented letters.

**What changed in the build** (`app/src/state.rs`, `app/src/main.rs`):

* `SortKey::descends_first()` carries the table above, so `Pane::choose_sort` opens
  Size and Modified biggest/newest first and Name and Type A-first;
* `Pane::preferred_desc` is the per-key memory (`[Option<bool>; 4]`), written by
  `Pane::set_sort_dir` and read by `choose_sort` before the default — the same order
  of preference as `preferredSortOrder` → `defaultSortOrderForRole`;
* choosing the key that is already chosen no longer flips anything (`choose_sort`
  returns early), and the popup now has the original's *Ascending* / *Descending*
  pair under the key list, then the *Folders First* switch with the original's own
  wording (it used to read "Show folders first");
* `--selftest` gained three checks: the per-key first direction, "a second click on
  the chosen key keeps the order", and "a direction chosen for one key is still
  there when you come back to it".

Pictures of the new popup: `app/shots/sort/menu.png` and `sort/descending.png`.





## The name on the window (asked for by the person)

The person saw the window title still reading "Dolphin" and asked for
"DolphinCraft". The original does not paint its name inside the window; the name
lives in the title bar the window manager draws, and comes from the program's own
declared application title.

| what | original | this build | where it comes from |
| --- | --- | --- | --- |
| title bar text | `Dolphin` | `DolphinCraft` | original: the NUL-terminated string `"Dolphin"` at **0x12d350** in `/usr/bin/dolphin`, immediately after the `@title` tag of its KAboutData block (next to `"File Manager"` and the authors) — i.e. the program's declared name, not a translated label. Rename asked for by the person. |
| `WM_CLASS` / app id | `dolphin` | `dolphincraft` | the original's desktop file / QGuiApplication application id; the copy follows the new title so the task switcher groups it as its own app |
| name shown in the About row | — | `About DolphinCraft` with `0.1.8` in its right-hand column, opening a small window with the version | asked for by the person; the original's About box is a KAboutData dialog, which this build now answers with its own dialog rather than a toast |

Both the viewport title and the name handed to `eframe::run_native` were changed
together, so the X11 `_NET_WM_NAME` and the Wayland title agree. Checked on a
virtual X display: `xprop` on the running window reports
`_NET_WM_NAME(UTF8_STRING) = "DolphinCraft"` and `WM_CLASS = "", "dolphincraft"`,
and `xdotool search --name DolphinCraft` finds exactly that window. The saved
settings folder is deliberately left at its old name (`dolphin-remake`) so the
person's shortcut colours, order and window size survive the rename.

Nothing else in the window changed: the client area never carried the name, which
is why the screenshot check cannot see the rename — it is a title-bar change.
Estimated, in the sense that it cannot be read from the original's code: how the
title bar ellipsises a long name on a narrow window is the window manager's
business, not the program's.

The name lives in one place in the code (`APP_NAME` in `app/src/main.rs`); the
viewport title, the name handed to the window library, the app id and the About
row all read it, and `--selftest` has a case that fails if it stops being
`"DolphinCraft"`. The application-menu shortcut that was installed for this build
was renamed to match, and its window-class hint now says `dolphincraft` as well,
so the task bar groups the window under the right name instead of the original's.

## The picture wall, the viewer, the slideshow and the comparison (asked for by the person)

This is the second batch of additions: a wall of picture cards inside the file
manager, a full-window viewer that reads a generated picture's prompt out of the
file, a full-screen slideshow with a switchable fade, and a side-by-side picture
comparison.

**The viewer window (asked for by the person: *"moving the window around; open
multiple images and line the windows next to each other manually; drag the view
out of the main window to my other screen"*).** Each open viewer is an immediate
egui viewport — a top-level window with the window manager's own frame — so it
moves between monitors and tiles like any other window; the title bar names the
picture on screen. Several viewers can be open at once (the second cascades
+30 px from the first, `gallery::default_viewer_rect`); opening a picture that
is already on show raises its window instead of opening a second copy; Esc or
the window's close button closes that window only. Keys go to the viewer window
that has focus (each viewport gets its own input), and the main file window keeps
its shortcuts while viewers are open. **The zoom read-out is the real scale on
screen** (`gallery::shown_percent`: the size drawn as a share of the picture's
own pixels, fit included), not the zoom step: a 1600×900 picture fitted into an
800×450 pane reads 50 %, and its 2× upscale (3200×1800) in the same pane reads
25 %, so two windows showing the same content at the same size never both read
100 %. Compare mode reads the same way per pane (Side: half the canvas each;
Split/Overlay: the whole canvas). **+ and − step the real scale by one
percentage point** (`ZOOM_POINT_STEP` = 0.01, `Viewer::zoom_by_points`): the
buttons and the +/− keys add or subtract 1 % of the picture's own pixels from
the displayed scale, converted to the fit-relative zoom (clamped to
`ZOOM_MIN..ZOOM_MAX`), so 50 % fitted → 51 % → 52 %; the wheel keeps its
1.1× / 0.9× leaps. **The scale is device pixels**: `shown_percent` and
`Viewer::zoom_by_points` multiply the pane/source fit by
`ctx.pixels_per_point()` (`Viewer::last_ppp`), so 100 % is one picture pixel per
screen pixel — on a 200 % desktop the same fitted size reads twice what it did
before — and **key 1** (`Viewer::zoom_to_actual`) sets zoom so the drawn size is
exactly the picture's own pixel count; **0** still resets to Fit. **The top bar wraps when the window is
narrow** (`VIEWER_TOP_WRAP_W` = 760 px, `viewer_top_height`): below that width
the bar becomes two rows — the close button, file name (elided to the room left)
and counter on the first, the controls on the second — and each row is centred in
the window as a group. Widths are measured from the previous frame and kept in
`Viewer::top_row_w` / `bottom_row_w`; a width change requests one repaint to
re-centre. The bottom row is centred the same way when no comparison is open
(with Compare on it keeps the left/right split so the compare controls have the
right edge). The canvas starts below the taller bar. `--screenshot --viewer` captures the main
window only; immediate viewports do not receive the screenshot event.

None of these exist in the original. Checked, not assumed: the string table of
`/usr/bin/dolphin` and of `libdolphinprivate.so.6` has no "slideshow", no
"full screen" viewer and no image comparison — its only "Compare" is
`compareFiles` / "Compare Files", which diffs two text files. So there is no
original code to decompile for these features, and no dolphin constant to copy.
The numbers come from the person's own image browser
(`~/personal-files/python-projects/image-browser-styled`), which is what they
were comparing against; each value below was read from those sources, not
guessed, and the sources are the ones the browser uses at runtime.

| what | value | where it comes from |
| --- | --- | --- |
| thumbnail size slider | 50 … 400 px, first value 200 px | `templates/browser.html` `#sizeSlider` `min="50" max="400" value="200"` |
| grid gap between cards | 12 px | `static/css/browser.css` `.images { gap: 12px }` |
| padding inside a card | 8 px | `static/css/browser.css` `.image { padding: 8px }` |
| picture corner radius ("rounded") | 10 px | `static/css/browser.css` `.image img { border-radius: 10px }` |
| dimension line | `W×H:AR a.bc:MP d.dd` | `templates/browser.html` line 203, the `show_dims` block: `{{ width }}×{{ height }}:AR {{ aspect_ratio }}:MP {{ megapixels }}` |
| slideshow interval | 1.5 s first (person's request; the browser starts at 1 s), 0.5 s steps | the person asked for a 1.5 s default on 2026-11-07; the browser's `#slide-interval` is `min="0.5" value="1" step="0.5"` |
| slideshow fade | 300 ms | `static/js/browser.js` `startSlideshow`, the second `setTimeout(..., 300)` around the picture swap |
| comparison modes | side, split, overlay | `#compare-modal` toolbar |
| comparison overlay opacity | 50 % first | `#compareOpacitySlider` `min="0" max="100" value="50"` |
| comparison zoom | ×1.25 / ÷1.25 buttons, ×1.1 / ×0.9 per wheel notch, clamped 0.1 … 20 | `compareZoomIn`, `compareZoomOut`, `initCompareZoomWheel`, `stepCompareZoom` |

The original's own picture size ladder was measured for contrast: it stops at
**256 px** (`ZoomLevelInfo::maximumLevel()` @0x2a6370 returns 16 and
`ZoomLevelInfo::iconSizeForZoomLevel(int)` @0x2a6380 returns `level * 16` above
level 4), so a 400 px ceiling is an addition, not a copy. The 30 s upper limit of
the slideshow, the fade switch, and the "Hide names / Show dimensions / Rounded"
toggles as separate switches are this build's own: the browser carries those
choices as URL parameters (`hide=1`, `dims=1`) and always fades, so there was no
number to read for them. They are recorded as such in `mechanics.json`.

Two things the browser does that this build deliberately does not: its
"explode" folder mode (folders opened into the grid) and its browser-page
navigation buttons. Folders simply sit in the wall as folder cards, and the
file manager's own path bar does the navigation.

The prompt reader is not from the browser either — it reads the file format
itself: the PNG `tEXt` chunk named `parameters` (A1111 / Forge) or
`workflow`/`prompt` JSON (ComfyUI), and the JPEG `Exif` `UserComment`
(A1111-written JPEGs). Fields lifted out: prompt, negative prompt, steps,
sampler, CFG scale, seed, size, model, denoising strength. A picture with none
of these shows no Prompt panel rather than invented text.

Verified in the running window (pictures in `app/shots/final/`): `wall400.png`
(400 px cards), `wall-dims.png` (the dimension line under each name),
`viewer.png` (the Prompt panel with the 9 fields read from a hand-built PNG),
`compare3.png` (two pictures side by side with the Side/Split/Overlay bar).

## This pass: the 400 px ceiling and the picture switches in the file view

The person reported that thumbnails stopped at 256 px and that the rounded
corners and the other switches were missing. Both were real gaps in the last
build, and both are now closed where the person browses pictures.

**Where the 256 px came from.** It is the original's own ceiling, measured
again from the installed library:

| function | address | result |
| --- | --- | --- |
| `ZoomLevelInfo::minimumLevel()` | 0x2a6360 | 0 |
| `ZoomLevelInfo::maximumLevel()` | 0x2a6370 | **16** |
| `ZoomLevelInfo::iconSizeForZoomLevel(int)` | 0x2a6380 | levels 0..4 from the table at 0x2cd960 (16, 22, 32, 48, 64), level 5 and up `level * 16` |
| `DolphinItemListView::setZoomLevel(int)` | 0x26dec0 | clamps the incoming level to the 16 stored at 0x2c31c0 and then to 0, i.e. 0..=16 |

Level 16 is therefore 256 px, and that is the largest preview the original can
draw. The previous build copied that clamp into the file views (`clamp(16, 256)`
in the icon, compact and details drawing code) *and* stopped the zoom ladder at
level 16, so the added 400 px ceiling only existed inside the picture wall.

**What changed.** The ladder in `theme.rs` now continues the original's own
formula instead of stopping early: levels 17..=25 are 272, 288, 304, 320, 336,
352, 368, 384, 400 px. Nothing at or below level 16 moves, so every measured
size the original offers is unchanged; the four `clamp(16, 256)` calls became
`clamp(16, 400)`, and `Pane::zoom_by` clamps to the new top. `zoomLevelForIconSize`
(the inverse, 0x2a63a0) still maps 400 px back to level 25, so a saved size
round-trips. `--selftest` covers both directions.

**The switches.** `Names`, `Dimensions`, `Rounded` and `Previews` were only
reachable inside the picture wall. They are now also drawn in a one-row strip
above the icon grid whenever the folder holds at least one picture, and they
are repeated under the app menu's *Pictures* submenu, so they can be found
without knowing the wall exists. The flags themselves are the same pane fields
the wall uses (`gallery_names`, `gallery_dims`, `gallery_round`, `previews`),
which are saved in the settings file, so a choice holds across folders and
restarts.

* Corner radius in the file views is `clamp(icon * 0.035, 3, 10)` px: the wall's
  own 10 px (`PICTURE_CORNER`, from the browser's `.image img { border-radius:
  10px }`) at the 400 px top, scaled down so a 32 px icon is not rounded into a
  circle. The mask is painted in the colour actually behind the picture, so a
  selected or hovered cell keeps its tint in the corners.
* The dimension line is the wall's own caption format
  (`W×H:AR a.bc:MP d.dd`), drawn under the name in the name's own font, size
  and colour (see "The size line is written like the name" below), and the
  icon cell grows by a measured caption line when it is on so rows never
  overlap.
* Names off hides the label but keeps the cell, so pictures do not jump around
  when the switch is flipped.

Values are repeated as data in `mechanics.json` (`icons view` and `picture wall`
groups) with the addresses above as their source; the extended ladder's top is
marked as an addition, not as something the original does.

## The size line is written like the name (asked for by the person)

The person's words: *"the dimensions displayed should have the same colour, size
and font as the filenames"*.

Until this pass the two lines under a picture were drawn as two different
things. The name was 12 px in the ordinary text colour; the size line was
10.5 px in the faint colour, one size smaller and a shade dimmer, and in the
picture wall it also sat on a shorter line step (15 px against the name's 17).
The words are the same kind of caption, so they now share one definition:

| what | value | where |
| --- | --- | --- |
| caption font | proportional | `gallery::caption_font()` |
| caption size | **12 px** (the file name's own size) | `gallery::CAPTION_SIZE` |
| caption colour | `TEXT` (`#EFF0F1`), lifted to white on a marked cell | `gallery::caption_colour()` |
| caption line step | **17 px**, name and size alike | `gallery::CAPTION_STEP` |
| icon-grid size-line offset | 14 px below the last name line | `views::draw_icon_cell` |

* The names already used this font and size, so the *name* is unchanged; only
  the size line grew and brightened. The 10.5 px faint style is gone from both
  places a picture's size is printed under it — the icon grid (`views`) and the
  picture wall (`gallery::draw_gallery_card`).
* A marked cell still turns its whole caption white, name and size together, so
  one line never reads differently from the other.
* Room: the wall's caption block is now 17 px per line (`caption_height`), and
  the icon grid measures a caption line from the font itself and grows the cell
  by that much (`dims_extra`) instead of the old fixed 15 px that was sized for
  the smaller text. Nothing is clipped at 192 px or at 400 px.
* The information panel's `Dimensions:` row is a panel row, not a caption under
  a picture, and keeps the panel's own label/value styling.

`--selftest` checks the shared font, size, colour and line step, and
`mechanics.json` repeats them under the `picture wall` group with the person's
request as their source.

## The slideshow starts at 1.5 s (asked for by the person)

The person asked that the slideshow's default interval be 1.5 seconds. The
slideshow is an addition — neither `/usr/bin/dolphin` nor
`libdolphinprivate.so.6` contains the word or a timer that advances pictures, as
the string search recorded in the section above shows — so this number comes
from the person's request, not from the original's code. The image browser the
feature was modelled on starts its own `#slide-interval` at 1 s with 0.5 s steps;
only the starting value changes here.

* `SLIDE_DEFAULT` is 1.5 s (`app/src/gallery.rs`). It is the value a fresh
  settings file gets, and the value an older settings file gets when it has no
  interval key, because `config.rs` seeds that field from the same constant.
* A settings file written before this change still holds the old 1 s default.
  `Config::migrate` lifts exactly 1.0 s to 1.5 s once (`settings_version` goes
  from 0 to 1) and leaves any other saved interval alone, so a person who chose
  a different timing keeps it and a person who never touched the slider sees
  the new default.
* The slider runs 0.5 … 10 s in 0.5 s steps, so 1.5 s is one of its stops and the
  label above it reads `1.5s`; the clamp still accepts 0.5 … 30 s for a value
  restored from settings.
* The fade is unchanged at 300 ms and still starts on.
* Starting a show with Space or the player button now uses the interval and fade
  the person last set (`Slide::remembered`) instead of silently resetting them to
  the factory value; the 1.5 s default is therefore a first-run value, not a
  reset on every play.
* `--selftest` checks that the fresh interval is exactly 1.5 s, that a picture
  has not moved at 1.4 s but has at 1.6 s, and that a restarted show keeps a
  chosen 4 s interval with the fade off.

`mechanics.json` repeats the value under the `slideshow` group with the
person's request as its source.


## The prompt text block: selecting past the edge (asked for by the person)

The person's words: *"the prompt selection options should allow text to be
selected taking scrolling into account"*. Until this pass the prompt was a
read-only `TextEdit` inside a `ScrollArea`: the field clipped its own text, so
a drag could only ever reach the rows that happened to be on screen, and the
wheel scrolled the whole information panel out from under the pointer. Nothing
in `/usr/bin/dolphin` answers this, because the original has no prompt reader at
all — the whole block is an addition built for this remake — so the rules below
are this build's own, written down here so the checks and the sheet agree.

What the block does now (`app/src/selectable.rs`):

* The **whole** text is laid out once at the panel's width (proportional 11.5 px,
  wrap width = available − 2 × 6 px padding − 12 px scroll gutter) and the block
  owns its scroll offset. Selecting therefore works on every character, on
  screen or not.
* Dragging to within **12 px** of the top or bottom edge scrolls the block
  **10 px per frame** (≈600 px/s at 60 Hz) in that direction and keeps extending
  the selection, so a prompt longer than its box can be selected from the first
  word to the last in one gesture. The same drag can reverse direction and take
  the selection back.
* The wheel scrolls the text and **keeps the selection**: a click at the top, a
  wheel scroll and a Shift+click at the bottom join into one range. Shift+click
  moves the far end instead of restarting; a plain click restarts.
* Double-click selects the word under the pointer (letters, digits, `_`, `-`,
  `'`, `/` count as one word); Ctrl+A selects everything, Ctrl+C copies the
  selection, Esc drops it, and the right-click menu offers *Select all* and
  *Copy selection* so the keys do not have to be remembered.
* The box is capped at **150 px** for the prompt and **96 px** for the negative
  prompt, and its height is snapped to whole text rows, with the paint clipped
  one padding step above the bottom edge, so no row is ever left half-drawn.
* A hairline thumb down the right edge shows which part of the text is in view;
  it is drawn by the block itself because the box hides the scroll area's own
  bar to keep the text width predictable.
* The keys only act while the block has the focus, so Ctrl+A still selects the
  files in the list when the prompt is not focused.
* The row of options above the text (*Select all*, *Copy prompt*, *Copy all*,
  *Save*) wraps onto a second line when the column is too narrow to hold all
  four, so no option is ever clipped in a small window or a narrow Information
  panel.

`--selftest` drives the real widget headlessly for both halves of this: a drag
held on the bottom edge scrolls the box and copies from the first character to
the last (1 492 of 1 492 characters), and a click + wheel + Shift+click copies
from the first click to the last row after 174 px of scrolling.

`mechanics.json` repeats the numbers under the `prompt` group.

## The picture wall keeps one size for every row (asked for by the person)

The person's words: *"I noticed with the 'pictures - thumbnails of this folder'
view set to 400 px, the last row seems to be displayed in 400px but the rest is
not."* Measured on this build's own window picture before the change
(`app/shots/wall400-now.png`, five pictures, the slider at 400 px, a 1440 × 900
window whose wall is 1202 px wide):

| row | pictures in it | picture height drawn |
| --- | --- | --- |
| 1 | landscape 16:9, portrait 3:4, portrait 9:16 | **381 px** |
| 2 | scan-tall 1:2, square 1:1 (the leftover row) | **400 px** |

The cause was the packer, not the slider. `wall_rows` used to justify every
row: the height that makes the row exactly fill the window width was computed
from the sum of the aspects, and the row took whichever of "one more picture" or
"one fewer" came closer to the ask. A row of three pictures therefore landed
where the width said, not where the slider said — 1202 / (1.78 + 0.75 + 0.5625)
= 381 px — while the last row, which nothing had to justify, kept the full 400.
The same rule could also blow a short last row up to 1.6 × the slider height
(`ROW_STRETCH_MAX`), so the one row everybody notices at the end of a folder was
the one row that never matched the number on the slider.

**What the wall does now** (`app/src/gallery.rs`, `wall_rows`):

* every row is packed at **exactly** the slider's height, the last row included;
  a row takes pictures while `aspect × height + gap` still fits the wall width,
  and ends at the first picture that does not. The wall is a size, not an
  average;
* a picture is still as wide as its own shape, so the 12 px gap is still the only
  space between two pictures and the frames still follow a wide or a tall shot;
* the right-hand edge of a row may now stop short of the window edge — the price
  of one honest size for every row, and what any fixed-size thumbnail grid does;
* the one exception is a picture wider than the whole wall at that size (a
  stitched panorama, up to 6:1 = 2400 px at 400 px): alone in its row it is drawn
  as wide as the wall, so it comes out shorter than the rest. `ASPECT_MIN` /
  `ASPECT_MAX` (1:5 … 6:1) still hold the shapes;
* the 50–400 px range, 200 px at first, the 12 px gap, the round corners and the
  captions are unchanged (see the values in `mechanics.json`).

`--selftest` drives both halves: *"every row of the picture wall is the size the
person set, the last one too"* packs twelve mixed pictures into a 1400 px wall at
400 px and refuses to pass unless every row measures 400 px and no row is wider
than the wall; *"every picture is as wide as its own shape"* keeps the old
guard that no row overflows.

Measured after the change (`app/shots/wall400-fixed.png`, same folder and
window): row 1 = 398–400 px tall, row 2 = 400 px tall.

## The picture wall holds pictures only (asked for by the person)

The person's words: *"in the \"Pictures - thumbnails of this folder\" view only
pictures should be displayed."* That view is this build's own picture wall
(`app/src/gallery.rs`, `ui_pictures`), reached from the picture button in the
toolbar or **F4**; the original Dolphin has three view modes only — Icons, Compact
and Details. `DolphinView::setViewMode` (`@0x2710c0`) does nothing but store the
mode at `this+0x58` and hand it to `ViewProperties`; the mode names in
`ViewModeController` are exactly those three, and the only mention of browsing
pictures is the icons view note, "handy to browse through pictures when the
Preview option is enabled", in the documentation string table of
`/usr/lib/libdolphinprivate.so.6`. There is therefore no original listing rule to
copy here, and the wall's contents are decided by the person's request.

**What the wall does now** (`app/src/state.rs`, `Pane::shown_indices`;
`app/src/gallery.rs`, `ui_pictures`):

* the wall draws `shown_indices()` filtered to `!is_dir && is_image()`: a
  sub-folder or a document is not drawn at all. Before, the filter was
  `e.is_dir || e.is_image()`, so a folder sat on the wall as a square tile and a
  wall of letter tiles was possible in a folder of documents;
* a picture is recognised by its file name's extension, the same list the
  previews, the viewer and the slideshow already use: `png jpg jpeg gif bmp webp
  tif tiff svg ico heic avif xpm ppm` (`app/src/fsutil.rs`, `kind_for`). A symlink
  whose name ends in one of those is a picture too; a symlink to a folder is a
  folder and stays off the wall;
* hidden pictures still obey the *Show hidden files* switch, and the find bar
  still narrows the wall to the pictures whose names match, because the wall
  starts from `visible()` and then keeps the pictures;
* a folder with no pictures shows *"No pictures in this folder"* and *"The wall
  shows pictures only; the list views show every file."* The path bar above the
  wall is how the person steps into a sub-folder now that folders have no tile.

**The selection follows the wall.** Filtering the drawing was not enough: Ctrl+A,
Shift+click and the arrow keys walked the whole folder listing by index, so a
document hidden behind the wall could still be marked — and Delete would then
remove a file the person could not see. `Pane::shown_indices()` is now the one
list every one of those paths uses (`select_all`, `select_range`, `App::
move_cursor`), and `Pane::set_pictures(true)` drops any mark the wall does not
show, which is where the toolbar button, the app-menu row, the settings panel's
*Pictures (Gallery)* switch and the **F4** request all arrive.

`--selftest` checks it with a folder holding two pictures, a text file, a video
file and a sub-folder: *"the picture wall shows pictures and nothing else"*
requires exactly the two pictures on the wall, Ctrl+A to mark exactly two items, a
Shift+click from a document to mark the one picture clicked, and a folder marked
before the wall came on to be unmarked after it. Window pictures:
`app/shots/wall-only.png` (13 pictures, the 12-photo roll plus the prompt sample,
with `notes.txt`, `budget.csv` and `Subfolder` in the same folder but not on the
wall) and `app/shots/wall-none.png` (a folder with one document: the empty-wall
message).

## The prompt area folds away (asked for by the person)

The person's words: *"the prompt area should be collapsable as it is not always
needed."* The block that shows the recipe a picture was made with (fields,
prompt, negative prompt) used to take the whole right-hand column of the viewer
and a fair slice of the Information panel, whether or not the person was
interested in it that day.

**What it does now** (`app/src/gallery.rs`, `prompt_panel` / `prompt_header`):

* the block's title row is one hit target, **22 px** tall: a fold arrow, the word
  *Prompt* and, on the right, the tool that wrote the recipe (`parameters`,
  `Stable Diffusion` …). The arrow points down while the block is open and right
  while it is folded;
* a click folds it to the title row plus **one elided line** of the prompt, so a
  folded block still says what it holds; the fields, the *Copy prompt* / *Copy
  all* / *Save* buttons, the selectable text box and the negative prompt go away
  with it;
* the same switch sits in the picture viewer on the **P** key, next to **I** for
  the whole details panel, and both write the same setting; the status line says
  *Prompt folded away* / *Prompt shown*;
* the choice is kept between runs (`prompt_open` in the settings file, on by
  default), so a person who never wants the recipe sees a one-line block from
  then on;
* `--selftest` clicks the real title row headlessly and checks the text box
  disappears on the first click and comes back on the second.

`mechanics.json` repeats these numbers under the `prompt` group.

## The picture details panel: one scroll bar, a settings card, Ctrl+wheel

Asked for by the person: *"the text prompt does not entirely fit in the space
allotted"* and *"a much nicer formatted area with all the settings along with
the prompt that is scalable in the usual fashion with control + scroll wheel"*.

**What it does now** (`app/src/gallery.rs`, `Viewer.info_scale`, `prompt_panel_filled`):

* **One scroll bar for the whole panel.** The panel's contents sit in a
  `ScrollArea` with `ScrollBarVisibility::AlwaysVisible`, and the prompt and the
  negative prompt are drawn by `selectable::text_block_scaled(.., None, ..)` —
  laid out at their full height instead of in a 150 px box of their own. The old
  shape was a second scroll box inside a panel with no scroll bar at all, so the
  end of a long prompt could not be reached. The bar is drawn even when the
  content fits, because a panel that quietly runs off its own bottom edge reads
  as cut-off text.
* **The settings are a card, not a stack of lines.** `settings_card` measures the
  longest label at the current scale, gives the values the rest of the width and
  *wraps* them (a model name is routinely wider than the panel), with a hairline
  between rows. A section name sits over each part — `SETTINGS`, `PROMPT`,
  `NEGATIVE PROMPT` — in 9.5 px faint capitals.
* **The title row says what it holds.** The fold row reads *Prompt & settings* in
  the viewer and stays *Prompt* in the file view's information panel, which is
  the same block with `fill = false` — the same fold, the same buttons, the same
  150 px capped box as before.
* **Ctrl and the wheel scale the words.** `INFO_SCALE_STEP` = 1.12 per notch,
  clamped to 0.8 – 2.4 by `clamp_info_scale`, kept as `config.info_scale` and
  written out with the rest of the settings. The gesture acts only while the
  pointer is over the panel; the wheel events are removed from that frame so the
  panel's scroll bar does not also move, and the picture's own zoom is skipped
  while the pointer is over the panel (it used to zoom the picture *through* the
  panel).
* **The panel widens with its words.** `info_panel_rect(canvas, scale)` is the
  single answer to where the panel is — width `INFO_PANEL_W` (340 px) × scale,
  capped at the canvas width less 20 px — so a 240 % panel is 816 px wide, not
  20 px type crushed into a 312 px column. The readout in the title row says the
  percentage so the gesture is discoverable.
* **The panel's wheel state is its own** (`Viewer.info_wheel`), so scaling the
  words and zooming the picture cannot eat each other's notches.

`--selftest` holds it: *"the details panel lays the whole prompt out, and scales
with Ctrl and the wheel"* (24 prompt lines laid out at 636 px in a 344 px column,
1025 px at 160 %, where a 150 px cap could not have reported either) and *"the
details panel widens with its scale and stays inside the canvas"* (340 px at
100 %, 612 px at 180 %, a fitted 300 px in a 320 px window, and the clamp's
fallbacks).

## The picture details panel starts closed (asked for by the person)

The person's words: *"the picture details panel should be closed by default."*
Until this change the viewer opened the details panel by itself the first time a
picture carrying a generation recipe came up, so the recipe covered the
right-hand third of the picture whether or not it was wanted.

**What it does now** (`app/src/gallery.rs`, `Viewer::sync_meta`):

* the panel is shut every time a picture viewer opens, including from the
  command line and for slideshows and for a picture that carries a prompt;
* the recipe is still read behind the panel — `sync_meta` fills `Viewer::meta`
  once per picture, so opening the panel shows the prompt with no wait;
* the three ways in are the info button at the right of the viewer's top bar,
  the **I** key, and **P**. **P** now opens the panel first and folds the prompt
  inside it on the next press, because with the panel shut by default the old
  rule (fold only when the panel is open) made P do nothing on a fresh picture;
* paging from one picture to the next leaves the panel the way the person left
  it — shut if shut, open if open;
* the main window's Information panel was already off unless switched on (its
  `info_panel` default is false and nothing opens it on its own), so this change
  is the viewer's own panel only.

`--selftest` opens the viewer on a picture that carries a prompt, lets it read
the recipe exactly as the window does, pages to a second picture, and refuses to
pass if the panel comes up open at either point: *"the picture details panel is
closed when a picture opens, and stays closed when paging"*.

Measured after the change (`app/shots/details-closed2.png`, a 1200 × 760 window
on `testdata/mixed/prompt-sample.png`): picture fills the canvas, no panel, the
status line reads *832 × 1216 · 0.68:1 · 1.01 MP · 117.1 KiB*.

Two faults found while photographing it, both fixed in the same pass:

* **the size line could read nonsense.** The pixel size was read from a fixed
  offset, assuming the PNG image header was the first chunk. A picture whose text
  chunk came first gave *1885434465 × 1835365477 · 1:03:1 · 3460461326206.96 MP*
  (`app/shots/details-closed.png`, before). `search.rs` `png_size` now walks the
  chunk list to the `IHDR`, up to 64 chunks, stopping at the pixel data;
* **a picture the decoder refuses looked like one that was still arriving.** The
  viewer said *Loading picture…* for ever. `BigCache::has_failed` now lets it say
  *This file could not be opened as a picture*
  (`app/shots/details-closed4.png`).

`mechanics.json` repeats these under the `picture viewer` group.

## Paging keys: one screenful, in the viewer and in the views (asked for by the person)

The person's words, twice: *"add the usual behaviour for home, end, page up and
down for the picture view"*, then *"it should not be one image down but one page
down"*. The viewer only had the arrows (which wrap) and Space for the slideshow,
and the file views had no page keys at all — Home and End were the only two.

**In the viewer** (`app/src/gallery.rs`, `Viewer::viewer_keys`):

| key | what it does |
| --- | --- |
| ← / → | one picture back / on, wrapping — unchanged, because holding an arrow through the end of a folder is what a viewer is for |
| Page Down / Page Up | the same step: in a viewer one picture *is* the page |
| Home / End | the first and the last picture of the folder, clamped rather than wrapped — End on the last picture stays there instead of jumping back to the first |
| Space | still the slideshow |

`Viewer::step` and the new `Viewer::jump` share one `go_to`, so a jump resets
zoom, pan, fit and the slideshow's next tick exactly as a page does — otherwise
End would land on a picture still framed for the one before it.

**In the file views** (`app/src/state.rs`, `app/src/views.rs`, `app/src/gallery.rs`)
Page Down and Page Up move the cursor one *page* and the window with it:

* a page is **not a constant**. Each view records how many items it put in its
  window on the last frame (`Pane::per_page`): `show_rows` hands the details,
  icon and compact views the range they are showing, and the picture wall counts
  the pictures of the rows it actually drew. In a 900 × 500 window that is 9
  details rows, 72 icon cells and 8 wall cards — the same key, three different
  page sizes, each one a screenful;
* the **window moves too** (`Pane::scroll_pages`, applied by
  `Pane::page_area`): the scroll area is set to where it was plus its own
  height. This is the part that was wrong first. Moving only the cursor left the
  new row a screenful below the bottom edge, nothing was drawn differently, and
  the key looked dead — which is exactly what the person reported;
* the cursor still stops at the ends rather than wrapping, like every other
  key in the listing, and `step_cursor` is now shared by the arrows (one row),
  the page keys (one page) and `move_cursor` in `main.rs`;
* **Home and End had the same fault** (`Pane::jump_cursor`): they put the cursor
  on the first or the last entry and asked the view to scroll to it, but that
  request only lands if the entry is drawn, and on a long folder it is not — so
  from anywhere but the top they did nothing visible. They now take the window to
  the top or the bottom of the content itself (`Pane::scroll_edge`, applied in
  `Pane::page_area` from the content height each view knows), and the last entry
  is the last entry the view *shows*: on the picture wall that is the last
  picture, not whichever document sorts last.

`--selftest` *"Page Up and Page Down move one screenful of the view, not one row"*
draws all three views into real egui frames at 900 × 500, reads back the page
each reports, pages down, and fails unless the window's own scroll offset moved
by at least half a viewport, then pages up and fails unless it moved back; End
must move the window more than half a viewport and Home must bring it back to the
top. The
viewer's bindings were proved in a live window — `--viewer
testdata/pics400/landscape-16x9.jpg` on Xvfb, then End, Home, Page Down twice and
Page Up once, reading the bar's `n / 5`: 1/5 → 5/5 → 1/5 → 3/5 → 2/5 — and the
views' by paging a 200-picture folder: one Page Down took the wall from
`pic-000` to `pic-128` and scrolled the window a screenful.

`mechanics.json` records both under the `picture viewer` and `view` groups.


## Tabs, one session each (asked for by the person)

The person's words: *"it should be possible to add multiple tabs to the app
representing different sessions. This feature is available in windows
explorer."*

Tabs existed (`App.tabs`, `Ctrl+T`, the `+` on the strip, `Ctrl+W`), but a tab was
a folder and little else: it did not keep its view, its picture mode did not come
back, and nothing walked or managed the tabs. It is now a session.

| what | how |
| --- | --- |
| open | `Ctrl+T`, the **+**, a double click on the empty strip, the folder's menu |
| walk | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+Page Down` / `Ctrl+Page Up` — `cycle_tab_index` wraps both ways, one tab stays put |
| close | `Ctrl+W`, the tab's ✕, a middle click, or **Close Tab** / **Close Other Tabs** / **Close Tabs to the Right** in its right-click menu |
| duplicate | **Duplicate Tab** — `duplicate_tab` copies folder, sort, view and picture mode |
| reopen | `Ctrl+Shift+T`, or **Reopen Closed Tab** — the ten-deep `closed_tabs` list |
| remember | `SavedTab { path, sort_key, sort_desc, view, pictures }` per tab, plus `session_tab` |

The strip is the window's topmost row: `tab_strip` is added to the `egui::Context`
**before** `top_toolbar`, and a `TopBottomPanel::top` stack puts the first one
added at the top. Drawn after, it sat under the toolbar — the address bar above
the tabs that own it.

**The strip is the title bar.** Asked for exactly like that: *"can these 2 lines be
presented as one?"* — the compositor's bar (the window's name, minimize, maximize,
close) and the tab strip were two rows of chrome above one toolbar. The window is
now created with `.with_decorations(false)`, so the compositor draws no bar, and the
tab strip carries what that bar carried:

* the **window's name and its release** at its left end, before the first tab, with
  ten pixels of padding either side: `title_row_text()` gives the two strings,
  `DolphinCraft` at 12.5 px in `text()` and `0.1.8` six pixels after it at 11.5 px in
  `text_dim()`, so the number is on the bar itself and reads as a version rather
  than part of the name. The whole block drags and double-clicks like the strip's
  empty space, being part of the same bar;
* the **three window buttons** at its right end (`WINDOW_BUTTON_W` = 34 px each,
  glyphs `minimize` / `maximize` / `restore` added to `theme::draw_glyph`, the close
  one on `danger_fill` under the pointer) sending `ViewportCommand::Minimized`,
  `Maximized(!now)` and `Close`;
* **dragging**: a press-and-move on the strip's empty space *or on a tab* sends
  `ViewportCommand::StartDrag` (both responses are `Sense::click_and_drag`; a press
  and release is still a click, because egui only calls it a drag past its own
  threshold);
* **a double click on the empty space maximizes or restores** — this replaces the
  old double click that opened a tab, because the strip is a title bar now, and
  Ctrl+T and the `+` still open tabs;
* `App::window_frame`, drawn last in the foreground layer: a one-pixel `border()`
  edge round the window (none when maximized) and the eight six-pixel bands that
  send `ViewportCommand::BeginResize` — a frameless window has no edge of its own,
  so without them it could not be resized at all.

What that costs: the window loses the compositor's shadow, its rounded corners and,
on a narrow window, its title text; the name lives in the task switcher still
(`with_title(APP_NAME)`). The frame and the bands are drawn over the window, so the
outermost six pixels of the content are the edge's.

**A tab's own view was the piece that made it a session.** `SavedTab` used to
carry only the folder and the sort, so a window with details in one tab and the
picture wall in the next came back all icons. The session file now keeps `view`
and `pictures` per tab and `App::new` puts them back on that tab's pane, so the
pair of tabs in the picture above returns as it was left: `nametest` in details,
`walltest` on the wall.

**Closing must not lose the tab in front.** `index_after_close(len, active,
closed)` moves the front tab down when a tab to its left closes, leaves it when
one to its right does, and lands on the neighbour (the new last tab when the
closed one was last) when it closes itself. The old code only clamped
`active_tab` against the new length, so closing *Close Tabs to the Right* from
the front tab jumped to a tab that had nothing to do with the one in front.

**The tab in front carries a plate, not just a line.** Inactive tabs have no fill
of their own — they are the strip, `panel_bg` — so the active tab used to differ
from them by `header_bg`'s three levels (46 against 43) and the blue line was
doing all the work. `theme::tab_active_bg` is a step **above** the strip
(60,66,72 dark / 250,251,252 light: 1.33:1 and 1.09:1 on it) and
`theme::tab_hover_bg` stays under it (50,55,60 — the tint that was spelled
`c(50,55,60)` by hand, now a shading role so the light slider moves it with the
strip it lies on). Both are `shade_pair`, so the plate keeps its distance from
the view as the shading deepens; the `--selftest` palette check now fails if the
active tab stops being lighter than the strip, if the two are less than 1.06:1
apart, or if a hovered tab comes out as bright as the one in front.

**A context menu's `ui` does not constrain its width.** `menu_row` fills
`ui.available_width()`, which inside a context menu is the window's, so the row —
and the `Ctrl+W` hint drawn at its right edge — went past the popup and was
clipped. `set_min_width` alone does not fix it; the tab menus set both
`set_min_width(210.0)` and `set_max_width(210.0)`.

`--selftest` *"Ctrl+Tab walks the tabs both ways, and closing one keeps the front
tab"* holds both rules to six close cases and three steps each way, and the
session check now also fails if a tab's `view` or `pictures` is lost or leaks
into the tab beside it.

Driven live under Xvfb: `Ctrl+T` on `/tmp/nametest`, navigate the second tab to
`/tmp/walltest`, `Ctrl+Tab` back (each shows its own folder); the tab menu on the
last tab lists four rows and on the first lists five; *Duplicate Tab* made a
third; a double click on the strip made a fourth; *Close Tabs to the Right* left
one; `Ctrl+W` then `Ctrl+Shift+T` closed and brought it back. A written session
file (`view: 2, pictures: false` / `view: 0, pictures: true`) opened as details
in tab one and the picture wall in tab two (`app/shots/tabs-sessions.png`).

## Compact view: columns as wide as the longest name (asked for by the person)

The person's words: *"in the compact view - find a way so that the filenames are
not truncated."*

The compact cell was a fixed width from the original's `updateGridSize`
(`DolphinItemListView` @0x26d940: `iconSize + 8 + 5 * fontHeight`) and the name
was elided into it, so every row in a folder of photographs or backups showed
four characters and an ellipsis — the same four for every file, which tells you
nothing.

**What it does now** (`app/src/views.rs`, `ui_compact` and `measure_name_width`):

* the column is as wide as the widest name in the listing, measured in the
  cell's own font (12.5 pt proportional) and cached on the pane
  (`compact_name_px`, invalidated by `compact_stamp` — the entry count and the
  total bytes of names, so a reload, a filter or a rename measures again);
* a cell is `name + icon + 28` px: `label_x` is `left + icon + 18` and the label
  keeps 8 px off the right edge, so the name has its whole width, and the two
  spare pixels absorb layout rounding. The columns are counted from that width;
* **a short folder pays nothing**: the cell is `max(five-font-height, name + icon
  + 28)`, so `pic-000.png` keeps the dense 8-column grid it had;
* a name wider than the whole view cannot be helped — the cell stops at the view
  width and that one name elides in the middle (`theme::elide_name`), leaving the
  start and the extension visible.

Measuring is not free (each name is shaped), so a listing of more than 1500
entries measures the 1500 longest by character count and no others.

`--selftest` *"the compact view widens a column to the longest name instead of
cutting it"* draws the view at 900 × 500 with a 58-character name in the folder,
lays that name out with the same font, and fails unless the cell leaves it room
(`cell - icon - 26 >= name`); it also draws a folder of short names and fails if
the cell grew past the narrow width there. Measured: the name is 328 px, its cell
404 px — 2.2 columns at 900 px, and the short folder keeps 141 px cells.

Photographed (`app/shots/compact-names.png`) on a folder of fourteen names from
`db` to the 53-character one: two columns, every name complete.

## The view follows what the folder holds (asked for by the person)

The person's words: *"set the default view for each folder based on the
configuration. If there are more folders than files at the active address, choose
icons view when switching to that address. If there are more files (non image
files) than folders, choose the details view. If there are more images than folders
choose the Pictures view. The last selected zoom level for that view should be
remembered for the next time."*

The rule is one function — `state::view_for_contents(folders, files, images)` —
so `--selftest` holds the truth table instead of the window. Images are counted
apart from `files`, which is what "non image files" asks for; the folder that is
opened is the one that decides, and an image is `Entry::is_image()`, the same
predicate the viewer and the picture wall use.

| folders | other files | pictures | view |
| --- | --- | --- | --- |
| most | fewer | fewer | Icons |
| fewer | most | fewer | Details |
| fewer | fewer | most | Pictures (`pictures = true`) |
| equal, or an empty folder | | | Icons (the factory view) |

Order matters: **the pictures branch is asked first**, so a photo library sorted
into two sub-folders (`2 folders / 0 files / 500 pictures`) opens the wall rather
than the icon grid, where the literal "more folders than files" would have put it.
Otherwise the person's own order is kept — folders against other files, and the
details list when the files win.

Where it runs, and what it does not touch:

- **`Pane::load`** — the one step every address change goes through (`navigate`,
  `go_back`, `go_forward`, `go_up`, the Places rows, a double-click, a typed
  address, `--dir`), calls `Pane::apply_auto_view` after the listing. `reload` —
  a refresh, a sort, a delete — never re-picks, so a view chosen by hand holds for
  the visit.
- **The Trash keeps its view.** Its listing is not a folder's contents.
- **The four zoom memories are untouched** (`zoom[0..2]`, `thumb_px`): switching
  view is a pointer into the ladder that view already remembers, so the wall comes
  back at the thumbnail height it was left at. `--selftest` sets both ladders and
  `thumb_px`, navigates twice, and asserts they are byte-identical.
- **The starting address is an address**: `pane_from_config` applies the rule when
  `config.auto_view` is on, after the hidden-entry reload so the count sees the
  final listing. A restored tab keeps the view the tab was saved with — a session
  restore is not a switch.
- **The switch** is `View From Contents` in the app menu's *View* group
  (`config.auto_view`, `#[serde(default = "yes")]`, so a settings file written
  before the key exists turns it on). Ticking it re-picks the folder on screen and
  reaches every pane of every tab.
- **A check that sets a view by hand must turn the rule off first** — the compact
  column check was setting `pane.view = Compact` and then calling `load`, which now
  picks Details for four files and measures nothing.

## A zoom memory per view (asked for by the person)

The person's words: *"the zoom slider should have a different memory for the
different view types (icons view, compact view, Details View & Picture View) the
last user settings should be persistent across different sessions."*

**Four memories, one per view** (`app/src/state.rs`, `ZoomKind`):

| view | what is remembered | settings key |
| --- | --- | --- |
| icons | ladder step 0–25 | `zoom[0]` |
| compact | ladder step 0–25 | `zoom[1]` |
| details | ladder step 0–25 | `zoom[2]` |
| picture view | thumbnail height 50–400 px | `thumb_px` |

The three list views share the ladder but not the value; the wall is measured in
pixels, so it has a key of its own. All four are written the moment they change
(`App::sync_zoom_config` — every slider, the −/+ buttons, Ctrl+= / Ctrl+- and
Ctrl+wheel go through it) and read back at start-up by `pane_from_config`, so a
session starts with each view the size it was left.

**What was actually wrong**, found by driving the real window while reading
`config.json` after each step:

* **the view buttons copied the saved array over the pane's.** Choosing a view
  ran `pane.zoom = self.config.zoom`, so any memory the pane held that the
  settings file did not was thrown away — visible in a split window, where the
  second pane's sizes were replaced by the first pane's;
* **the picture view was a layer, not a view.** Clicking Icons while the wall was
  up left the wall up: the button did nothing, and the size bar went on editing
  the wall's thumbnails. Choosing a list view now leaves the picture view
  (`pane.set_pictures(false)`), and the wall is entered and left by its own
  button, as Details is by its own;
* **the zoom keys and Reset Zoom ignored the view on show.** They always moved
  the *list* ladder, so in the picture view Ctrl+= changed a size nobody could
  see, and Ctrl+0 reset all three list views at once. They now go through
  `Pane::view_zoom_by` / `Pane::view_zoom_reset`, which act on the view on show —
  the wall's 25 px steps included — and reset only that one;
* **the "Pictures:" size bar edited the previews-on ladder whatever was in
  force.** With thumbnails switched off it moved a value the view was not
  drawing with, so dragging it did nothing. It now sets the ladder in force
  (`set_zoom_level`).

`--selftest` *"each of the four views remembers its own zoom through a restart"*
sets icons 9, compact 5, details 1 and the wall 275 px, switches between all four
(the step that used to lose them), steps the zoom and checks only the view on
show moved, resets the compact view and checks the other three are untouched, and
takes the whole set through the settings file and `pane_from_config`.

Measured in a live window (`XDG_CONFIG_HOME` fresh, `config.json` read after each
step): three Ctrl+= in the icons view wrote `zoom [7,3,3]`; two in Details wrote
`[7,3,5]`; one in the picture view wrote `thumb_px 225` and left the ladder alone.
After quitting and starting again the bars read **icons 112 px, details 80 px,
picture view 225 px** — each its own, all three restored from the file.

`mechanics.json` records it under the `view` group.

## The side-by-side comparison: zoom and pan (reported by the person)

The person's words: *"in the side by side comparison view, the zoom and pan
behaviour is not working properly."* Four separate faults were behind that, and
all four were in this build's own compare view, not in the original program. The
comparison is an addition modelled on the person's image browser
(`~/personal-files/python-projects/image-browser-styled`), so its rules are that
browser's, read from its own functions:

| rule | value | where it comes from |
| --- | --- | --- |
| wheel zoom | ×1.1 in, ×0.9 out | `static/js/browser.js` `initCompareZoomWheel` → `stepCompareZoom(1.1 / 0.9, …)` |
| button zoom | ×1.25 / ÷1.25 | `compareZoomIn` / `compareZoomOut` |
| zoom range | 0.1 … 20 | `stepCompareZoom` clamp |
| which picture the wheel acts on | the pane under the pointer | `initCompareZoomWheel`, `e.target.closest('.compare-pane-a, .compare-pane-b')` |
| which picture a drag acts on | the pane the drag started in | `initComparePan`, same closest() test |
| Sync | side mode follows the switch; split and overlay are **always** synced | `isCompareSynced` returns true for `split-mode` and `overlay-mode` whatever the checkbox says |
| synced drag | the drag writes picture A and the copy is pushed to B | `initComparePan`, `if (isCompareSynced()) { … _compareZoomB.offsetX = _compareZoomA.offsetX … }` |
| read-out | one value when synced, `A% / B%` when not | `updateCompareZoomLabel` |

**Fault 1 — one wheel notch ran the zoom to its ceiling.**
`app/shots/cmp/before/01-wheel-right.png`: two notches took the read-out from
100 % to **2000 %**, the top of the 0.1 … 20 range. The handler read
`i.smooth_scroll_delta.y + i.raw_scroll_delta.y`; egui spreads one notch over a
dozen frames, and every frame that still had a delta bought a full step. Fixed
by reading the wheel as **events** (`gallery::wheel_units_in_frame`) and turning
them into steps through the same 120-units-per-notch arithmetic the file view
already used (`state::wheel_units`, `state::wheel_zoom_steps`). Measured in the
running window: one notch now gives 100 % → 110 %, two give 121 %.

**Fault 2 — one notch was counted twice.**
Even with events, two notches gave 146 % (four steps). The debug log shows one
physical notch arriving as **two line events 7 ms apart** — the press and the
release of X11 wheel button 4 — so `gallery::Wheel::steps` counts a notch once and
ignores a second line event of the same sign inside **20 ms**
(`WHEEL_DUPLICATE_S`). A touchpad's pixel-based events are still summed, so a
40 px glide is one step, exactly as in the file view.

**Fault 3 — the pictures were not clipped to their panes, so one hid the other.**
`draw_fit` painted the picture's rectangle with no clip rect: at 2000 % the
right-hand picture covered the whole window, and `app/shots/cmp/before/02-drag-right.png`
is a flat blue wash with the names still printed underneath. Every pane is now
painted through `Painter::with_clip_rect`.

**Fault 4 — the zoom drifted, the drag ignored the pointer, and a picture could
be lost.** In Side mode both pictures were drawn from one wheel/one drag over the
whole canvas; the second picture's pan was never written at all, so with Sync off
it could be zoomed but not moved, and with Sync on it stayed still while the first
one moved. The zoom was anchored on the middle of the **window**, so a notch over
the right-hand picture pushed the picture sideways. And nothing stopped a drag,
so the picture could be thrown out of the window entirely.

The rules the rebuild now keeps (`app/src/gallery.rs`):

* **one drag area per pane** (`cmp_pane_a`, `cmp_pane_b`, and for Split the two
  halves of the frame plus the divider's own strip), so a drag moves the picture
  it was started on;
* **the zoom is anchored on the pointer** (`gallery::zoom_about(zoom, pan,
  anchor, factor)`): a point `q` of the picture sits at `pan + q·zoom` from the
  pane's middle, so the new pan is `anchor − (anchor − pan) · (z′ / z)`. The point
  under the pointer does not move;
* **the pan stops at the picture's edges** (`gallery::clamp_pan`, limit
  `(|size| − |pane|) / 2`, never negative): a picture that still fits cannot be
  dragged, and one that is bigger can be pushed exactly until an edge meets the
  pane edge;
* **Sync means Sync**: `gallery::compare_synced(mode, sync)` is false only for
  Side with the switch off; Split and Overlay always move both pictures, as
  `isCompareSynced` does. While synced, the partner's zoom and pan are kept equal
  to the first picture's, so turning Sync off starts from the same framing;
* **the read-out names both pictures** while they are separate: `100% / 121%`;
* **the divider in Split is its own handle** (a 20 px strip with a grip dot), and
  the two drag areas stop 10 px short of it, so grabbing the divider never pans a
  picture and panning never moves the divider. The two names sit on dark tabs
  beside it;
* **a new comparison starts framed**: opening Compare, swapping the pair and
  choosing another mode all go back to 100 % in the middle, which is what
  `swapCompareImages` and `setCompareMode` do (`resetCompareZoomInternal(true)`);
* **paging keeps the pair together**: ← and → now move both pictures and their
  names, instead of leaving the old pair behind (the names under the pictures had
  been stale);
* the zoom buttons, the `+` / `−` keys and `0` (Fit) act on the first picture and
  carry the partner with them while synced, as the browser's buttons do.

**Checked by driving the real window** (virtual display, virtual mouse; pictures
in `app/shots/cmp/`):

* `cmp/after5/01-wheel-right.png` — two notches = **121 %**, both pictures still in
  their own halves;
* `cmp/side/01-right-zoomed.png` — Sync off, wheel over the right picture: read-out
  `100% / 121%`, the right picture grew, the left one did not;
* `cmp/side/02-right-dragged.png` — a drag on the right picture moved only the
  right picture; `03-left-zoomed.png` — `121% / 121%`, each panned on its own;
* `cmp/side/04-right-clamped.png` — a 700 px drag leaves the picture filling its
  pane, edge to edge, with no gap;
* `cmp/split2/01-zoomed.png` — Split: one frame across the divider, a grip dot and
  two readable name tabs; `cmp/split/03-divider.png` — the divider follows the
  pointer while both pictures keep their shared framing;
* `cmp/overlay2/01-zoomed.png` — Overlay: both pictures at the same zoom and pan,
  the caption on a dark tab;
* `cmp/one/01-two-notches.png` — the single-picture viewer takes the same event
  path, 121 % after two notches, and `02-drag-far.png` shows its clamp.

`--selftest` covers the arithmetic without a window:

* *"a wheel notch over a picture is exactly one zoom step"* — the two halves of one
  notch give 1 then 0 steps, a later notch gives 1, and two notches come to 121 %;
* *"zooming keeps the point under the pointer in place"* — the anchored point moves
  less than 0.01 px;
* *"a drag cannot throw a picture out of its pane"* — a 500 px drag on a picture
  that fits is refused, and at 200 % the pan stops at the edge;
* *"only the side-by-side pair has a Sync switch"* — Split and Overlay ignore it.

Estimated, and marked so in `mechanics.json`: the **20 ms** duplicate-notch window
(the press/release gap measured here was 7 ms; a real fast wheel could in
principle repeat inside 20 ms and lose one step) and the **pan clamp** itself —
the browser translates freely and can lose a picture, so the stop at the picture's
edges is this build's own rule, chosen to answer the person's report.

## Open With: the menu rows, the chooser, and remembering (asked for by the person)

The person asked for the everyday Dolphin menu on a file, not just the file
operations, so this pass added "Open With" to the right-click menu. Everything
below was read out of the libraries the original loads, then checked against
the original running under a virtual display (`checks/openwith-orig/`,
`file-menu.png` and `menu.png`).

**The strings, and the code that loads them** (`libKF6KIOWidgets.so.6.31.0`, the
file behind `/usr/lib/libKF6KIOWidgets.so.6`; offsets verified with
`strings -t x` and the references with `objdump -d`):

| string | address | loaded at | enclosing function |
| --- | --- | --- | --- |
| `&Open With` (submenu row) | 0x11c24a | 0x64b5e | 0x646d0 |
| `Open &with %1` (preferred row) | 0x11c258 | 0x64d34 | 0x646d0 |
| `&Open With` (window title) | 0x11c37c | 0x6e1ca | 0x6d980 |
| `&Other Application` (last row) | 0x11c387 | 0x6e028 | 0x6d980 |
| `&Remember application association for all files of type "%1" (%2)` | 0x120210 | 0x84731 | 0x834c0 |

So the menu is two functions, not one: 0x646d0 builds the rows inside the
right-click menu, 0x6d980 is the chooser window, and 0x834c0 draws the tick box
that writes the association. The `%1` in `Open &with %1` is the program's own
`Name=`; the `%2` in the tick box's sentence is the file type.

**The rules the rebuild keeps** (`app/src/apps.rs`, `app/src/panels.rs`,
`app/src/views.rs`):

* the first row is *"Open with <program>"*, naming the desktop's own preferred
  program for the file's type, read from `[Default Applications]` in
  `$XDG_CONFIG_HOME/mimeapps.list` — the same file every other program on the
  computer reads, so a choice made here is a choice made everywhere;
* below it *"Open With ▸"* lists the programs whose `.desktop` entry names the
  type in `MimeType=`, in name order, followed by *"Other Application…"*;
* that last row opens a chooser holding **every** program the desktop has: the
  ones that claim the type first, then the rest, each half in name order, with
  the text field narrowing on the name and ↑/↓, Enter and Escape working
  without the mouse. The desktop's preferred program is the row it opens on;
* the tick box is worded exactly as the original's, with the extension and the
  type filled in: *Remember this choice for all files of type ".md"
  (text/markdown)*;
* ticking it rewrites **one** line of `mimeapps.list` — the row for that type in
  `[Default Applications]` — and leaves every other row, every other section and
  the file's order alone, which is what makes the first row of the menu change
  the next time it is opened;
* `Exec=` is turned into arguments with the desktop-entry field codes filled in
  (`%f`, `%F`, `%u`, `%U`, `%i`, `%c`, `%k`, `%%`); a program with no file code
  gets the paths appended, so nothing opens empty;
* a file whose name says nothing (`Cargo.lock`, `Makefile`, a name with no
  extension) is read: the first kilobyte of plain text is `text/plain`, and a
  NUL or a control byte keeps it `application/octet-stream`. Without that,
  right-clicking a text file with an unusual extension offered *no* program at
  all, where the original offers editors — the type a desktop reports comes from
  the file's content as well as its name.

**Checked in the running window** (`app/shots/`): `ctx-file.png` is the file
menu with *Open* / *Open With ▸*; `ctx-submenu.png` is the submenu on
`Cargo.lock` reading **Kate, KWrite, Micro, Vim, Other Application…**;
`openwith3.png` is the chooser, opened on a `.md` file, led by the one program
that claims `text/markdown` and then every other program by name.

`--selftest` covers the parts without a window: *"a program's entry says what it
opens, and a hidden one is left out"*, *"the chosen files reach the program, and
no field codes are left behind"*, *"remembering a program rewrites only the row
for that kind of file"*, *"the tick box names the file type the way the original
does"*, *"the menu finds the programs this computer has for a kind of file"*,
*"a file whose name says nothing is read before its menu is built"* and *"the
chooser leads with the programs that open this kind of file"*.

Estimated, and marked so in `mechanics.json`: the **1024-byte** sniff window (the
original's test is shared-mime-info's, whose own rule is a priority question and
not a fixed length), and the **12-row cap** on the submenu — the original's
submenu was not measured with more than a handful of programs installed, so the
cap is this build's own choice to keep the menu on screen.

## The delete question: read out of Dolphin and out of KIO (this pass)

This round the original's **main program** `/usr/bin/dolphin` (26.08.2, sha256
`341e417b…fad937`) was opened again, and because the first three delete strings
turned out to be only half the story, the two libraries the program calls were
opened as well:

| target | why |
| --- | --- |
| `/usr/bin/dolphin` | the Confirmations settings page, the keys it writes, the action captions |
| `/usr/lib/libdolphinprivate.so.6` | `DolphinView::trashSelectedItems` @0x27f2e0 — hands the URLs over, asks nothing itself |
| `/usr/lib/libKF6KIOWidgets.so.6.31.0` | `KIO::DeleteOrTrashJob` and `KIO::JobUiDelegate` — where the question is really asked and worded |

A Ghidra address is the file offset plus `0x100000` for `/usr/bin/dolphin`
(stripped, no symbols); in the two libraries the addresses below are virtual
addresses and the symbol names are real.

**The finding that changes the picture: Dolphin never asks the delete question.
KIO does.** `DolphinView::trashSelectedItems` @0x27f2e0 builds a
`KIO::DeleteOrTrashJob`; its result comes back in
`DolphinView::slotTrashFileFinished` @0x27be30. Everything below — the switch,
its default, the sentences, the button labels — lives in `libKF6KIOWidgets`.

### The three switches and their defaults

`KIO::WidgetsAskUserActionHandler::askUserDelete` @0x1a7980
(`libKF6KIOWidgets.so.6.31.0`, pseudo-code `rea/deep4/114-pseudo-1a7a31.c`,
evidence `ev_c9bf156e…4544f6b`) reads the group **`[Confirmations]`** of
**`kiorc`** (both names UTF-16 in the library: group @0x21e8ac, file @0x21e8c8,
read back with `read_bytes`, `ev_ede36175…c22b5f`). Which key it reads depends on
the deletion type passed in:

| deletion type | key (string address) | default |
| --- | --- | --- |
| 0 — Delete | `ConfirmDelete` @0x21e8d4 (13 chars) | **true** |
| 1 — Move to Trash | `ConfirmTrash` @0x21e8f0 (12 chars) | **false** |
| 2 — Empty Trash | `ConfirmEmptyTrash` @0x21f2a8 (17 chars, `ev_daef67a0…f1ef99`) | **true** |
| 3, 4 (other delete kinds) | `ConfirmDelete` @0x21e8d4 again | **true** |

The default is the byte the function stores before the read: `local_101 = 1` at
the top, flipped to `0` only in the Trash branch. When the read says "do not
ask" the function calls `KIO::AskUserActionInterface::askUserDeleteResult` with
the first (yes) result and no dialog appears at all.

Dolphin's own settings page agrees, function by function:

* `FUN_00228ba0` @0x228ba0 (page load, `rea/deep4/033-pseudo-confirmtrash-ref2.c`,
  `ev_3cfcd8e2…80b950`) reads `ConfirmTrash`, `ConfirmEmptyTrash` and
  `ConfirmDelete` — in that order — and ticks the three boxes from them. The
  defaults it passes are three bytes at **0x243f00 = 1, 0x243f01 = 1,
  0x243f02 = 0** (read with `read_bytes`, `ev_b167d30b…b35b60` and
  `ev_baf8d6b4…c12bef`; they sit right after the string `sSettingsPage`).
* `FUN_002283f0` @0x2283f0 (page save, `rea/deep4/032-pseudo-confirmtrash-ref1.c`,
  `ev_5b21dd77…75469b`) writes the three `writeEntry` calls back into
  `[Confirmations]` of `kiorc`, and in the same page maps the *Executable
  scripts* combo box to `behaviourOnLaunch` = `alwaysAsk` / `open` / `execute`.
* `FUN_001d5010` @0x1d5010 (`rea/deep4/031-pseudo-confirmations-page.c`,
  `ev_9c70ab6e…2ed43`) is the page itself: **seven** checkboxes, the group
  header **"Ask for confirmation in Dolphin when:"** @0x236af0
  (`ev_b30c319c…ccbfe`), and the three delete lines **"Moving files or folders
  to trash"** @0x236aa0, **"Deleting files or folders"** @0x22e627 (used at
  0x1d57a0) and **"Emptying trash"** @0x22e618 (used at 0x1d572c). The other four
  are the tab, folder, terminal and admin questions.

### The sentences in the box

`KIO::JobUiDelegate::askDeleteConfirmation` @0x1a8a20 (`libKF6KIOWidgets`,
`rea/deep4/112-pseudo-askdelete.c`, `ev_d75520fb…a8554`):

* Moving to the Trash, one item — continue button **"Move to Trash"** (0x21e94c),
  cancel is the standard Cancel, and the text is
  `Do you really want to move this item to the Trash?` followed by
  `<nl/><filename>%1</filename>`, i.e. the item's name on its own line;
* moving several — the same question through `ki18ndp` (plural) and
  `KMessageBox::warningContinueCancelList`, which lists every marked name;
* deleting permanently — continue button **"Delete Permanently"**, text
  `Do you really want to permanently delete this item?`, the name line, a blank
  line, then `This action cannot be undone.` inside
  `<emphasis strong='true'>`; several items take the list form with the same
  warning;
* emptying the Trash — continue button **"Empty Trash"** with a theme icon. Its
  question text is **not** in the binary: the call is
  `kxi18ndc("kio6", "@info")`, a lookup in kio's translation catalogue, so the
  wording of that one sentence stays unknown here and the rebuild keeps its own;
* all three boxes pass flag `0x21` to `KMessageBox` — Dangerous plus a Continue
  button — which is why the continue button, not the cancel button, is the one
  that carries the warning colour.

### Inside the Trash, Delete means delete

`KIO::DeleteOrTrashJob::DeleteOrTrashJob` @0x1b0fa0
(`rea/deep4/103-pseudo-job-ctor.c`, `ev_e4af4735…bd4bdab03`): when the requested
type is Trash (1) and the first URL's scheme is `trash`, the job rewrites its
deletion type to Delete (0). So Delete on a row in the Trash skips the move and
asks the permanent-delete question, under the `ConfirmDelete` switch, never
`ConfirmTrash`. `KIO::DeleteOrTrashJob::start` @0x1b4970 then hands the work to
the `AskUserActionInterface` of the window's UI delegate.

### The captions on the row buttons

`FUN_001c81f0` @0x1c81f0 (`rea/deep4/034-pseudo-permadelete.c`,
`ev_beb9f0bf…dd1243b`) is the function that captions the buttons a row shows on
hover. The list, all from that one switch:

| case | caption | string |
| --- | --- | --- |
| 0 | `Copy %2 to the Clipboard` | — |
| 1 | `Copy the Location of %2 to the Clipboard` | — |
| 3 | `Cut %2 to the Clipboard` | — |
| 4 | `Permanently Delete %2` | 0x22e3b1 |
| 5 | `Duplicate %2` | — |
| 8 | `Move %2 to the Trash` | 0x22e3e6 |
| 10 | `Rename %2` | — |

The caption is measured with `QFontMetrics::averageCharWidth` and elided to
**20 × that width** (`imul …, 0x14`), so the button keeps the same width for
every name.

### What the rebuild took from this pass

* **The words.** Both questions now use the original's sentences and the item's
  own name on a line under the question (`app/src/main.rs`,
  `display_name` / `name_list`); the continue buttons read "Move to Trash",
  "Delete Permanently" and "Empty Trash" (`app/src/panels.rs`), and the Trash
  view's own rows already carried the last two.
* **The defaults.** `confirm_delete` now ships **on**, the original's default,
  so Shift+Delete asks first. `confirm_trash` stays **off**: it is off in the
  original too, and the person asked for a marked picture and a press of Delete
  to be the whole action. `confirm_empty_trash` stays on. This is the exact
  three-way state the original opens with, and `--selftest` now states it.
* **The Trash rule** (Delete inside the Trash is a permanent delete) was already
  in the build; it is now cited to `DeleteOrTrashJob`'s constructor instead of
  being described from behaviour.
* **Still the rebuild's own:** the wording of the Empty-Trash question (not in
  the binary), and the eight-name cap on the list under a multiple-item
  question, where the original lists every name in a scrolling
  `KMessageBox::warningContinueCancelList`.

**Checked in the running window** (`app/shots/delete-question.png`): the box
that Shift+Delete opens on three marked pictures, reading *Delete Permanently* /
*Do you really want to permanently delete these items?* / *3 items:* with the
three names under it / *This action cannot be undone.*, its continue button
carrying the original's label, and nothing deleted while it was up. With the
Trash switch turned on, `app/shots/trash-question.png` shows the other path:
*Move to Trash* / *Do you really want to move these items to the Trash?* / the
three names / a blue *Move to Trash* button.

`--selftest` covers this without a window: *"a fresh profile asks no question
before moving to the Trash, but does before a permanent delete and before
emptying the Trash"* and *"the delete question is worded the way the original
words it"*.

## The places panel's recent groups, and the shorter toolbar (this pass)

### What the original has

Two independent pieces of evidence, both looked at rather than assumed.

**The strings.** `libdolphinprivate.so.6` holds one run of empty-state sentences,
which is where the group's own wording was found. Offsets are file offsets,
verified by a byte search of the installed library:

| string | offset |
| --- | --- |
| `recentlyused` (KIO worker name) | 0x1bf92a |
| `No recently used items` | 0x1bf937 |
| `Trash is empty` | 0x1bf8f9 |
| `Folder is empty` | 0x1bf9de |
| `No items matching the search` | 0x1bf8dc |

The empty case has a sentence of its own, written in the same style as the
Trash's and an empty folder's — so *Recent Files* is a real place in the original,
not something invented here. This build shows that sentence word for word when
the group has nothing in it.

**The sidebar.** A capture of the installed program
(`rea/orig-default.png`, 1600×1000) shows the panel as: **Places** (Home,
Wastebin), **Remote** (Network), **Recent** (a document-with-clock row reading
*Recent Files*, and a folder-with-clock row reading *Recent Locatio…* — cut off by
the panel's width), then **Devices** (each with a free-space bar). So the original
has *one* heading, *Recent*, holding two rows, and each row is a place that opens
a list in the main view (`recentlyused:/` and the recent-locations place), not a
list drawn inside the panel.

The rebuild keeps the original's names and both of its rows' purposes but draws
them differently: two headings, *Recent Files* and *Recent Locations*, each of
which opens to show up to eight files or six folders **inside the panel**, and
folds shut when the person does not need it. That is a deliberate difference, made
because the panel is where the person already looks for a way back somewhere, and
because the build has no `recentlyused:` worker to navigate to. It is listed in
`mechanics.json` (`recent` group) as this build's arrangement, next to the
original's wording, so the two can be told apart.

The list itself is the freedesktop one, `~/.local/share/recently-used.xbel`: XML
`<bookmark href=…>` entries carrying `added`, `modified` and `visited` stamps.
KRecentDocument maintains it and KIO's `recentlyused:` worker sorts by `visited`,
which is the rule this build uses, so the two agree on what "recent" means and on
the order of the rows.

### The rules the rebuild keeps

* **Order: `visited` stamp, newest first** — not the file's modification date. A
  document written last year and opened this morning is the most recent thing to
  the person. The row's tooltip still shows the file's own date, read from the
  file, because that is what a file's date means everywhere else in the window.
* **One row per file.** A second bookmark for the same path is not a second row;
  the later visit is the one that counts.
* **Only files, and only files still there.** Folders belong to *Recent
  Locations*; a bookmark whose file has been moved or deleted is dropped rather
  than drawn as a row that opens nothing, and a non-local address (`smb://`,
  `trash:/`) is dropped because this build cannot open it.
* **Rows shown: 8** (`recent_rows()` in `src/config.rs`); **folders kept: 6**
  (`RECENT_LOCATIONS_MAX` in `src/main.rs`), newest first, each once — walking back
  into a folder moves it to the top instead of adding a duplicate.
* **Both headings fold on one click**, with the count at the right so a folded
  group still says how much is behind it.

The two counts, 8 and 6, are **this build's own** numbers. The original caps
nothing — its rows open a full view that scrolls — so there was no number in the
code to copy. They were picked to fill the panel without pushing *Devices* off the
bottom, and are written in `mechanics.json` as the build's values, not as
measurements.

### The toolbar

The same capture shows the original's row reading: back (with a dropdown), forward
(with a dropdown), up, then the breadcrumb bar, with the rest of the cluster to its
right. The rebuild's row had an extra *Open in* button at the left of the cluster,
whose menu listed a new tab, a new window, the other pane and a terminal — a second
way to do what a double-click, Enter and the right-click menu already do. It is
gone; opening is a double-click, Enter, or *Open* / *Open With* on the right-click
menu, and the row is shorter by one button and its menu.

The app menu is now a scrolling list capped to the window's height: in a window
that was not maximised its last rows (*About*, *Quit*) could sit below the
bottom edge with no way to reach them. *About* names the release the build came
from — the crate version, which is the GitHub tag without its `v` — so a picture of
the box says which build it is.

**Checked without a mouse:** `--selftest` *"the two button words survive an
ordinary window and give way in order"* walks the toolbar geometry from 360 to
1600 px and fails if the location bar and the buttons ever overlap, or if the words
go while they would still fit. The recent groups are covered by *"recent files come
newest visit first, without folders or files that have gone"*, *"a folder walked
into is remembered once, newest first, and the list stops at six"* and *"a recent
group folds with one click and opens with the next"*.

### The Remote group (the *Network* row)

The same sidebar capture shows a **Remote** heading holding a single **Network**
row, sitting between *Places* and *Recent*. In the original that row is a KIO
place: clicking it opens `network:/`, the worker that browses SMB, SFTP, NFS and
WebDAV through the system's own network stack, with its own device discovery.

This build has no KIO, so it cannot browse the network — and a row that opens an
empty folder would be worse than none. What it does instead: the group lists the
network folders the desktop **already has**, read from the two places Linux keeps
them.

* `/proc/mounts`, keeping only the network filesystem types: `cifs`, `smbfs`,
  `nfs`, `nfs4`, `afs`, `9p`, `davfs`, `davfs2`, `fuse.sshfs`, `fuse.rclone`,
  `fuse.s3fs`, `fuse.davfs2`. A mount point is listed only if the folder is really
  there. The name on the row is the share for an SMB mount (`//router/media` ->
  *media*), otherwise the last part of the mount point.
* `/run/user/<uid>/gvfs`, the folder of mounts the desktop's own file choosers
  create. Each folder is named after its parameters (`smb-share:server=…,share=…`,
  `sftp:host=…,user=…`); the row shows the share, or the host when there is no
  share, with the protocol in brackets for SFTP, FTP and WebDAV.

Escaping is handled the way the mount table writes it (`\040` for a space in
either the source or the mount point) — a share named *Team Share* must not read
as `Team\040Share`.

With nothing mounted the group shows the original's own sentence,
**No shared folders found** (`0x1bf952` in `libdolphinprivate.so.6`, in the same
run of empty-state strings as `0x1bf937` *No recently used items*). The heading
folds like the recent groups, so an empty Network group costs one line, not four.

A group that is always there is still not always wanted: on a computer with no
shares the heading plus one row of apology is a permanent two lines of nothing.
So the app menu's **View** group carries **Show Network Shared Folders** (ticked
on a fresh profile, which is the original's always-shown state). Switching it off
takes the heading away with the rows — a hidden group must not leave an orphan
heading — and the switch is in the menu rather than on the group's own header
because a hidden group has no header left to click. The choice is the config key
`network_visible`; absent from an older settings file, it means shown.

The group's own label in the original is *Remote* with a row called *Network*;
this build draws one folding group called *Network* directly. That is written in
`mechanics.json` (`network` group) next to the original's wording.

`--selftest` *"the Network group lists mounted shares and nothing else"* feeds the
parser a sample mount table — a local ext4 root, a tmpfs, an SMB share, an NFS
export, an sshfs mount and a local vfat with an escaped space — and fails unless
exactly the three shares come back, named *media*, *photos* and *data*, with the
escaped mount point unescaped and the local drive left out. It also checks the two
GIO folder names.

## The *Added tools* group folds, and starts folded (asked for by the person)

The tools this build adds lived in a plain section at the bottom of the panel —
seven rows that were always there, whether or not the person was on their way to
one. They are a menu of tools, not a place to walk to, so the section became one
more folding group, opened by its own heading and **folded on a fresh profile**:
the panel opens on the places, and the tools are one click away.

* The heading is the same `recent_group_header` the recent and Network groups
  use, so a click folds and the next click opens; the chevron is the same pair,
  `chevron_down` open and `chevron_right` folded.
* The count at the right of the heading is `ADDED_TOOLS.len()`, read from the same
  table that draws the rows (`ADDED_TOOLS` in `app/src/main.rs`), so the number
  cannot drift from what is inside. A row's press reports `ToolWhat`, so the
  group needs one variable rather than six flags.
* The fold state is the config key `tools_expanded`, **absent = folded**, so a
  settings file written by an older build lands folded rather than open.
* `--selftest` *"the Added tools group starts folded and counts its own rows"*
  checks the fresh default, the older-file default, that opening survives a save,
  that the choice reaches the settings file, and that no two rows share a label.
  *"the Network group is shown by default and stays hidden when switched off"*
  does the same for `network_visible`.

## This pass: the zoom, the grid and the three view modes re-read out of the installed 26.08.3

The original installed here today is Dolphin **26.08.3**. Every section above was
written against 26.08.2 addresses, and 26.08.3 moved every function this build
copies, so this pass opened the original again and read the functions behind the
zoom ladder, the icon grid and the three view-mode settings, line by line. The
numbers did not change. The addresses did — and one rule that the earlier tables
noted but the build did not yet follow turned up: the original keeps **two** sizes
per view mode, not one.

### How it was read

* `open_binary` (core target open) on `/usr/bin/dolphin`, sha256
  `e824c204f99c17d55a51943790522807f5224f044433d45937a6bcc41d7655ac`, then on
  `/usr/lib/libdolphinprivate.so.6`, sha256
  `88510538e747e866b2d75b295e1326ccf5a5739fced986ca56d0058b91c95df0`.
* `search_strings` in the main program for the panel's own words (`Add to Places`
  0x22d613, `Show Hidden Places` 0x22dafa, the panel help text at 0x2334d8 and
  0x233618). This is where the places panel's wording lives; `No shared folders
  found` is **not** in the main program, it is in the private library, which is
  why the earlier round found it there.
* `procedure_pseudo_code` on each function below. Results and their evidence ids
  are kept under `rea/deep5/` (`351-pseudo-updategridsize.json`,
  `357-pseudo-iconsize.json`, `354-pseudo-detailsmode.json`, …), one file per
  function, so a later pass can check any line quoted here.

### The functions, at the addresses 26.08.3 gives them

| function | 26.08.3 address | what the code says |
| --- | --- | --- |
| `ZoomLevelInfo::minimumLevel()` | 0x2a6360 | `return 0` |
| `ZoomLevelInfo::maximumLevel()` | 0x2a6370 | `return 0x10` — 16 levels, the ceiling this build extends on purpose |
| `ZoomLevelInfo::iconSizeForZoomLevel(int)` | 0x2a6380 | `size = level << 4`; for `level < 5` the five ints at **0x2cd960** win: 16, 22, 32, 48, 64 |
| `ZoomLevelInfo::zoomLevelForIconSize(QSize)` | 0x2a63a0 | `32→2`; under 33: `16→0`, `22→1`; `48→3`, `64→4`; anything else `(size − 64 >> 4) + 4` |
| `DolphinItemListView::setZoomLevel(int)` | 0x26dec0 | `min(16, level)` against the 16 at **0x2c31c0**, then `max(0, …)`; converts the level to a size; **writes that size to `PreviewSize` when previews are shown and to `IconSize` when they are not**; keeps the level at +0x1fc and the two sizes at +0x200 / +0x204; ends in `updateGridSize` |
| `DolphinItemListView::updateGridSize()` | 0x26d940 | picks the size in force — `PreviewSize` with previews, `IconSize` without; icons cell width `exp(zoom/13) × (TextWidthIndex << 6) × (avgCharWidth/9) + 48`, floored at `exp(zoom/13) × 4 + size`; compact cell width `size + 8 + 5 × fontHeight`; details width automatic (`0xffffffff`) |
| `DolphinItemListView::updateFont()` | 0x26d6b0 | `UseSystemFont` picks the widget font, otherwise the mode's `ViewFont`; the chosen font's metrics are what the grid formulas above divide by |
| `DolphinView::updateDefaultZoomLevel()` | 0x27dd60 | `zoom = zoomLevelForIconSize(previewsShown ? PreviewSize : IconSize)` for the current mode |
| `DetailsModeSettings::DetailsModeSettings()` | 0x2b0f10 | `[DetailsMode]` · `IconSize` **16** · `PreviewSize` **48** · `UseSystemFont` true · `ViewFont` · `ColumnPositions` · `LeftPadding` **20** · `RightPadding` **20** · `HighlightEntireRow` true · `ExpandableFolders` true |
| `IconsModeSettings::IconsModeSettings()` | 0x2b1ac0 | `[IconsMode]` · `IconSize` **32** · `PreviewSize` **64** · `TextWidthIndex` **1** · `UseSystemFont` true |
| `CompactModeSettings::CompactModeSettings()` | 0x2af670 | `[CompactMode]` · `IconSize` **16** · `PreviewSize` **48** · `MaximumTextWidthIndex` |
| `DolphinView::setZoomLevel(int)` | 0x271380 | applies a level, remembers it for the folder through `ViewProperties`, emits `zoomLevelChanged` |
| `ViewProperties::setZoomLevel(int)` | 0x29ce00 | stores the folder's own level, `-1` meaning "same as the mode's default" |
| `DolphinView::emitStatusBarText(...)` | 0x272f40 | the status-bar line; the rules in the earlier section are unchanged, only the address moved |

### The rule the build was missing: two sizes, one per previews state

`setZoomLevel` @0x26dec0 does not store one number. It asks
`KFileItemListView::previewsShown()` and then writes the new size into one of two
fields, `PreviewSize` (+0x200) or `IconSize` (+0x204), keeping the other one as it
was. `updateGridSize` @0x26d940 reads the same pair back:

    size = previewsShown ? PreviewSize : IconSize

So in the original, zooming a folder to 256 px *with pictures showing* and then
turning previews off drops the tiles back to the mode's icon size (32 px by
factory), and turning previews back on brings the 256 px tiles straight back. The
rebuild had a single ladder per view mode, so the 256 px survived the toggle and
the "off" state was never really the original's off state.

**What changed in the build** (`app/src/state.rs`, `app/src/config.rs`,
`app/src/main.rs`, `app/src/views.rs`):

* `Pane` now carries `zoom` (the previews-on ladder, `PreviewSize`) and
  `zoom_plain` (the previews-off ladder, `IconSize`), both indexed by view mode in
  Icons, Compact, Details order.
* `Pane::zoom_level()` returns the ladder in force; `Pane::set_zoom_level()` writes
  only that one, which is exactly what setZoomLevel does; `zoom_by()` steps the
  ladder in force. `icon_size()`, the status bar's slider, the `+` / `−` buttons,
  `Ctrl`+wheel and the `--zoom` start-up flag all go through those three, so they
  cannot drift apart.
* Factory levels are the measured sizes turned into levels by
  `zoomLevelForIconSize` @0x2a63a0: previews on **4, 3, 3** (64, 48, 48 px),
  previews off **2, 0, 0** (32, 16, 16 px). `theme::default_zoom(previews)` already
  computed both; the settings file now stores both, under `zoom` and `zoom_plain`.
* `--selftest` gained *"previews on and off each keep their own size"* — it opens an
  icon view at 64 px, steps to 80 px, turns previews off and expects 32 px, steps
  down twice to 16 px, turns previews back on and expects 80 px again, and fails if
  the plain ladder moved while previews were on — and *"a fresh window opens at the
  factory size of each view"*, which pins the three (IconSize, PreviewSize) pairs
  and the two starting ladders.

### The details view's side padding, measured and now used

The same constructor registers two `ItemUInt`s:

    LeftPadding  = 0x14   (+0x50 of the settings object)
    RightPadding = 0x14   (+0x54)

Those are not per-row gaps: `KItemListView::setSidePadding(double, double)` and
`KItemListWidget::setSidePadding` are the functions that consume them (both are
imported by the library, so the names are in its symbol table), and they inset
the header and the rows from the two edges of the view. 0x14 is **20 px** each
side.

The build had 8 px there, which was a guess. `theme::DETAILS_SIDE_PAD` is now
20 px, and both the header and each row's three columns come from one function,
`Pane::details_columns`, so the header and the rows can never disagree. The
screenshot `app/shots/after-deep5-details.png` shows the result (1440×900 at
1.6×): the list begins at x = 334 px and *Name* begins at 366 px — 32 screen px,
i.e. 20 points. `--selftest` *"the details rows sit in the original's 20 px side
padding"* checks that the name column starts 20 px in and the date column ends
20 px short of the edge.

### Addresses corrected in this pass

Every address below was read out of the installed 26.08.3 in this pass; the number
on the right is what the earlier sections of this sheet used to say.

| function | now | was |
| --- | --- | --- |
| `ZoomLevelInfo::minimumLevel` | 0x2a6360 | 0x1a6520 |
| `ZoomLevelInfo::maximumLevel` | 0x2a6370 | 0x1a6530 |
| `ZoomLevelInfo::iconSizeForZoomLevel` | 0x2a6380 | 0x1a6540 |
| `ZoomLevelInfo::zoomLevelForIconSize` | 0x2a63a0 | 0x1a6560 |
| the 16,22,32,48,64 table | 0x2cd960 | 0x1cd980 |
| the 16 `setZoomLevel` clamps against | 0x2c31c0 | 0x1c3350 |
| `DolphinItemListView::setZoomLevel` | 0x26dec0 | 0x16e100 / 0x26e100 |
| `DolphinItemListView::updateGridSize` | 0x26d940 | 0x26db80 |
| `DolphinView::updateDefaultZoomLevel` | 0x27dd60 | 0x27df20 |
| `DolphinView::setZoomLevel` | 0x271380 | 0x1715b0 / 0x2715b0 |
| `DolphinView::emitStatusBarText` | 0x272f40 | 0x273180 |
| `IconsModeSettings` ctor | 0x2b1ac0 | 0x2b1c80 |
| `CompactModeSettings` ctor | 0x2af670 | 0x2af830 |
| `DetailsModeSettings` ctor | 0x2b0f10 | 0x2b10d0 |

The code comments that carried those numbers (`app/src/theme.rs`,
`app/src/views.rs`, `app/src/state.rs`, `app/src/config.rs`, `app/src/main.rs`,
`app/src/selftest.rs`) have the new ones, so a reader who jumps from a line of
Rust to the original lands on the right function.

### What this pass did not re-read

* `DolphinView::wheelEvent` — a private override with no exported name in
  26.08.3, so the 120-wheel-unit rule in the earlier section is still the 26.08.2
  reading. The behaviour is unchanged in the rebuild (`state::wheel_zoom_steps`),
  but its address is not claimed for 26.08.3.
* The status-bar and Information-panel sections' **wording** rules: the function
  addresses are corrected, the sentence-by-sentence reading was not repeated.
* Anything in the places panel and the toolbar, which lives in `KFilePlacesModel`
  and `KFilePlacesView` (KF6 KIO) rather than in the two files opened here.

## Closing pass: the missing value, the strip slider, and the theme question

This pass finished what the previous one left half-written and fixed one visible
rough edge. Nothing here re-reads the original: the numbers are the ones already
on this sheet.

### The value that was missing from the ledger

`mechanics.json` now carries *details view side padding (rebuild)* — 20 px,
sourced to `app/src/theme.rs` (`DETAILS_SIDE_PAD`) and to
`DetailsModeSettings::DetailsModeSettings` @0x2b0f10's `LeftPadding` /
`RightPadding` of 0x14. The earlier *details row padding* value said the same
thing in prose; the new one states the number the code uses, which is what the
ledger is read for.

### A slider inside a one-row strip

egui sizes a slider's knob from the rectangle the slider is given, and that
rectangle is the row's interacting height — `Spacing::interact_size.y`, set to 24
in `theme::install`. The picture strip above the icon grid is 22 px tall and the
status bar 28 px, so a plain `egui::Slider` in either of them drew a knob taller
than the strip, standing out above and below the 4 px track (visible in
`app/shots/fin-small.png`, taken before the fix).

`theme::strip_slider(ui, value, range, width)` is now the only slider the bars
use: it lowers `interact_size.y` to 12 for the widget's scope and switches the
handle to `HandleShape::Circle`, so the knob is 14 px on an 18 px row and the
track stays inside the strip. It replaced four `ui.add_sized(...)` sliders:
the picture strip (`views::Pane::picture_options_bar`), the gallery size bar
(`gallery::Viewer::gallery_bar`), the status bar's zoom slider and its
thumbnail-size twin in the picture wall (`App::status_bar`).

Measured after the change (`app/shots/slider-big.png`, `slider-small.png`):
slider 18 px tall inside a 22 px strip, knob 14.2 px, nothing drawn outside the
row. The zoom slider's own geometry is Dolphin's: `ShowZoomSlider` in
`GeneralSettings` (`FUN_001ec540` @0x1ec540) is what shows or hides it, read
from the status bar's context menu.

`--selftest` gained *"a slider in a one-row strip stays inside the row"*: it
draws the slider in a 22 px row and fails if the slider keeps the 24 px
interacting height or reaches past the row's top or bottom. 90 checks pass.

### The theme question, settled from the desktop itself

The open question was whether the rebuild should follow the dark Breeze theme of
the live capture or the light theme of the shipped handbook screenshots. The
person's own `~/.config/kdeglobals` answers it: `[Colors:Window]`
`BackgroundNormal=32,35,38`, `ForegroundNormal=252,252,252`,
`DecorationFocus=61,174,233`, `[Icons] Theme=breeze-dark`. The rebuild's palette
sits on those values (`theme::VIEW_BG` 35,38,41, `theme::PANEL_BG` 43,47,51,
`theme::ACCENT` 61,174,233 exactly), so the dark theme is the right one and the
light handbook captures are simply older marketing shots.

## This pass: a disk-usage window, and two archive windows (added features)

Both windows here are additions, not rebuilds. The original has the *ideas* — a
free-space button that says "Press to manage disk space usage", a Tools-menu
action that launches Filelight, a right-click *Compress* submenu — but none of
the code that answers the question, so what follows separates what was read out
of the shipped programs from what this rebuild chose.

### What the original promises, and where

| element | text / behaviour | where it was read |
| --- | --- | --- |
| free-space tooltip, second line | `Press to manage disk space usage.` | `0x237458` in `/usr/bin/dolphin`, the same block as `0x137465` |
| Tools-menu action | `manage_disk_space`, label **Manage Disk Space Usage**, icon `filelight` | `0x22d931` in `/usr/bin/dolphin` |
| what that action does | a submenu, not a window: `DiskSpaceUsageMenu::aboutToShow` looks for `org.kde.filelight`, launches it on the folder, and offers to install it when it is missing | `FUN_001e8430` @`0x1e8430` |
| the submenu's other row | **Free Up Disk Space** | `0x22ec97` in `/usr/bin/dolphin` |

So the shipped program never adds anything up itself; it hands the question to
Filelight, which may not be installed. The rebuild answers it in its own window
(**Tools → Manage Disk Space Usage…**, and a click on the free-space figure),
runs no other program, and needs nothing installed.

### The rules the window keeps

| rule | value | source |
| --- | --- | --- |
| hidden files and folders | always counted | rebuild rule, **added** — a usage figure that skipped `.cache` would be wrong |
| symbolic links | never followed; counted at their own directory-entry size, like a file | rebuild rule, **added** — a link to `/` inside a home folder would otherwise make the total meaningless |
| an entry that cannot be read | counted in `skipped`, adds nothing to the total, and the window says how many | rebuild rule, **added** |
| row order | largest first, equal sizes by the file view's own name order (`fsutil::name_cmp`) | rebuild rule, **added** |
| the share column | whole percent, rounded half **up** (`space::share_percent`) | the formula in `FUN_001e6a00` @`0x1e6a00`, the same arithmetic `fsutil::used_percent` uses for the button |
| the shortlist | the 40 largest files below the folder, 14 of them listed | **estimated**: a "free up space" shortlist, not an inventory; 40 keeps a whole-home walk to a few dozen paths |
| walking into a folder | taken from the walk already done, no second read of the disk | rebuild rule, **added** |
| window size | 720 × 590, 640 minimum width | **estimated** from the rebuild's own metrics |
| the folder itself | not counted as one of the folders below it | rebuild rule, **added** — so the summary needs no correction |

`--selftest` checks these against real files: the walk adds up folders, files and
hidden files but never follows a link (`84 bytes over 3 folders and 5 files`);
the share rounds half up (`2/3 → 67%`, `999/1000 → 100%`, `0/0 → 0%`); the
shortlist keeps forty, biggest first, and turns away anything smaller; and the
window walks into a folder it has already summed and comes back up to the same
figure.

### Compress and Extract: the original's rows come from Ark, not from Dolphin

The right-click *Compress* and *Extract* rows a person sees in the original are
installed by two plugins that ship with **Ark**, the archive program:

| plugin | what it adds |
| --- | --- |
| `/usr/lib/qt6/plugins/kf6/kfileitemaction/compressfileitemaction.so` | the **Compress** submenu: `Compress to "%1"` for one item, `Compress to` for several, and `Archive` as "default name of a newly-created multi-file archive" |
| `/usr/lib/qt6/plugins/kf6/kfileitemaction/extractfileitemaction.so` | **Extract here**, **Extract to**, **Extract and trash archive**, with `setExtractToSubfolder` / `setExtractSingleFolder` behind them |

`/usr/bin/dolphin` itself carries nothing but the settings row `Browse
compressed files as folders`; a search of its strings for `compress` and
`extract` finds no other text. So both windows in the rebuild are additions, and
they keep the plugin's own naming where it exists.

| rule | value | source |
| --- | --- | --- |
| format written | one ZIP | **added**: the rebuild uses the `zip` program the desktop already has rather than shipping a compressor |
| name for one folder | that folder's name plus `.zip` | Ark's `Compress to "%1"` wording, **added** |
| name for one file | the file's stem plus `.zip` | **added** |
| name for several items | `Archive.zip` | the plugin's own default name for a multi-file archive |
| a name already taken | `photos (1).zip`, then `photos (2).zip` | **added**, and checked |
| what `zip` is asked for | `-r -q -y` — folders, quiet, and symbolic links stored as links instead of copied | **added**; the `-y` is the rule that stops an archive of a home folder swallowing another disk |
| name rules | no empty name, no slash, no leading dash (the archive program would read it as a switch) | **added**, and checked |
| where an archive unpacks | a folder named after the archive (`holiday.tar.gz` → `holiday`), or the folder on show when the tick box is cleared | the plugin's extract-to-subfolder behaviour, **added** here |
| which archives open | ZIP through `unzip -q -o … -d`, the tar family through `tar -xf … -C` | **added**; a missing program is reported as "… is not installed on this computer." |
| a folder named `.zip` | a folder, never an archive | **added**, and checked |
| the size shown in the window | counted on a background thread when the window opens, never on a drawing frame | **added**: walking a large folder while drawing would freeze the window |

`--selftest` runs the real round trip: a folder with a hidden file and a
sub-folder is compressed with the code the window uses, the archive is unpacked
again, and the three files are compared byte for byte — which is what makes the
pair of windows trustworthy rather than merely drawn.

## This pass: the disk-space control and the size text, read out of the main program

The earlier passes read the private library closely and the main program only in
parts. This pass opened **`/usr/bin/dolphin`** itself (sha256
`e824c204f99c17d55a51943790522807f5224f044433d45937a6bcc41d7655ac`, Ghidra
12.1.4) and walked the disk-space feature from its words to its code:

* core target open — `open_binary` on the main program;
* native strings find — `search_strings` for the sentences and labels;
* follow the references — `xrefs` on each string address;
* native function pseudocode — `procedure_pseudo_code` on every function those
  references landed in, one call per function, each answer waited for.

The full answers are kept under `rea/deep7/` (`720-open-main.json`,
`73x-str-*.json`, `75x-xrefs-*.json`, `77x-pseudo-*.json`, `78x`/`79x` for the
two libraries), so every number below can be checked against the same evidence.

### The words, and the functions they lead to

| string | address | used at | function |
| --- | --- | --- | --- |
| `%1 free` (`@info:status Free disk space`) | 0x22ec55 | 0x1e6ab7 | `FUN_001e6a00` @0x1e6a00 |
| `%1 free out of %2 (%3% used)` | 0x22ec7a | 0x1e6b6a | `FUN_001e6a00` @0x1e6a00 |
| the same sentence plus `Press to manage disk space usage.` | 0x237458 | 0x1e6c70 | `FUN_001e6a00` @0x1e6a00 |
| `Manage Disk Space Usage` | 0x22d931 | 0x16a9de | the main window's menu setup |
| `org.kde.filelight` | 0x22b768 | 0x1e8499 | `FUN_001e8430` @0x1e8430 |
| `Disk Usage Statistics - current folder` | 0x237538 | 0x1e853b | `FUN_001e8430` @0x1e8430 |
| `Disk Usage Statistics - current device` | 0x237560 | 0x1e8a80 | `FUN_001e8430` @0x1e8430 |
| `Disk Usage Statistics - all devices` | 0x237588 | 0x1e86a9 | `FUN_001e8430` @0x1e8430 |
| `Install additional software to view disk usage statistics…` | 0x2374c8 | 0x1e8d5f | `FUN_001e8430` @0x1e8430 |
| `<application>Filelight</application> installed successfully.` | 0x2375b0 | 0x1e92e5 | `FUN_001e90f0` @0x1e90f0 |

The first row settles an address this sheet had slightly wrong: **0x1e6a40 is not
a function entry**. `resolve_containing_procedure` on 0x1e6a40 and 0x1e6c70 both
report the function that starts at **0x1e6a00** (body 0x1e6a00–0x1e6de2 and two
further ranges). 0x1e6a40 is the first instruction of the block that computes the
percentage. The old address has been corrected here and in the code comment that
cited it.

### The free-space button, line by line — `FUN_001e6a00` @0x1e6a00

It returns through `QWidget::hide()` unless the widget is flagged visible
(`+0x49 == 1`) **and** the volume reports a total (`total != 0` at
`[+0x28]+0x20`). When it is shown it does all of this in one pass:

* `free` is `[+0x28]+0x28`, and the percentage is

      iVar4 = (int)(((double)(total - free) * 100.0) / (double)total + 0.5)

  i.e. half **up**, then truncate — exactly `fsutil::used_percent`;
* the button's text is the `@info:status Free disk space` message (`%1 free`,
  0x22ec55) filled with `KIO::convertSize(free)` — the free bytes only, never
  the total;
* the tooltip on the widget is `@info:tooltip for the free disk space button`
  (`%1 free out of %2 (%3% used)`, 0x22ec7a) with free, total and that same
  rounded percentage;
* a **second** tooltip, on the button itself (`+0x38`), is the long sentence at
  0x237458 — the same text plus `\nPress to manage disk space usage.`;
* between one `setUpdatesEnabled(false)` and `setUpdatesEnabled(true)` pair it
  calls `KCapacityBar::setValue(...)` with the same percentage, so the bar and
  the number can never disagree.

### The submenu — `FUN_001e8430` @0x1e8430 (`DiskSpaceUsageMenu::aboutToShow`)

It clears the menu first, then asks `KService::serviceByDesktopName` for
`org.kde.filelight` (0x22b768) and for `org.kde.kdf` (0x22cdf8, the older *KDE
Disk Free*). What it then builds depends on what is installed:

* **neither program installed** — it checks one more local condition
  (`FUN_00176ee0` @0x1e76ee0), then inserts a `QWidgetAction` carrying two
  labels and a push button. The paragraph above the button is the literal at
  0x2374c8; the button's icon is the theme icon `filelight` (0x22c47c) and its
  click goes to `FUN_001e2450`, which starts the install;
* **Filelight installed** — three rows, in this order:
  * `Disk Usage Statistics - current folder` (0x237538) →
    `FUN_001e9420` @0x1e9420, which launches Filelight with the current URL
    through `KIO::ApplicationLauncherJob::setUrls`;
  * `Disk Usage Statistics - current device` (0x237560), added only when the URL
    is a local file, → `FUN_001e95f0` @0x1e95f0, which builds a `QStorageInfo`
    for the path and launches only when it is valid **and** ready;
  * `Disk Usage Statistics - all devices` (0x237588) →
    `FUN_001ec2e0` @0x1ec2e0;
* **only KDF installed** — an *Open in KDF* row → `FUN_001ec430`.

The install job's finished lambda is `FUN_001e90f0` @0x1e90f0. On success
(`KJob::error() == 0`) it shows the info message (0x2375b0), hides the menu,
calls `FUN_001e8430` again so the rows are rebuilt, and shows it; on failure it
shows the job's own error text instead.

### The size text — `KIO::convertSize` @0x1f25f0 and `KFormat::formatByteSize` @0x1bb910

Every size Dolphin prints goes through `KIO::convertSize` (the free-space button
calls it twice in `FUN_001e6a00`). The function is 537 bytes and does one thing
before formatting: it reads `[Locale] BinaryUnitDialect` out of `kdeglobals`
once, keeps 0, 1 or 2, and clamps anything larger back to 0. It then constructs a
`KFormat` with the current locale and calls

    KFormat::formatByteSize(size, 1, dialect, DefaultBinaryUnits)

The exported `KFormat::formatByteSize` at 0x1bb910 is an 80-byte wrapper; the
ladder itself is `FUN_001ba880` @0x1ba880 in `libKF6CoreAddons.so.6`. Read from
that body:

* dialect 0 and 1 divide by **1024**; dialect 2 divides by **1000**;
* below one step the number is printed as a whole count of bytes and the unit is
  `B`;
* otherwise the value is scaled one step at a time and printed with the
  precision `convertSize` passed — **1 decimal** — through
  `QLocale::toString`;
* dialect 0 labels are `KiB, MiB, GiB, TiB, PiB, EiB, ZiB, YiB` (translate calls
  at 0x1cbe41); dialect 1 keeps the 1024 steps but uses `KB, MB, GB…`
  (0x1cbe28); dialect 2 uses `kB, MB, GB…` (0x1cbbf2).

A probe compiled against the installed `libKF6CoreAddons.so.6.31.0` (the same
library the decompiled body comes from) pins the exact output:

| bytes | text | what it shows |
| --- | --- | --- |
| 999 | `999 B` | no decimal below one step |
| 1000 | `1,000 B` | thousands commas in the byte count |
| 1023 | `1,023 B` | still bytes, comma included |
| 1024 | `1.0 KiB` | one decimal, IEC label |
| 1280 | `1.3 KiB` | 1.25 rounds **away from zero**, not to even |
| 2304 | `2.3 KiB` | 2.25 → 2.3, same rule |
| 1048575 | `1,024.0 KiB` | the unit changes only when the scaled value reaches it |
| 1048576 | `1.0 MiB` | exactly one MiB |
| 1099511627776 | `1.0 TiB` | the ladder continues |

### What the build now does

* `app/src/fsutil.rs` — `format_size_in(bytes, dialect)` implements the ladder
  and the text above: thousands commas, one decimal, half away from zero, the
  byte branch, and the IEC / legacy / SI labels. `size_dialect()` reads
  `[Locale] BinaryUnitDialect` from `kdeglobals` the way `KIO::convertSize`
  does (missing or unreadable file → 0, values above 2 → 0), and
  `format_size()` is now `format_size_in(bytes, size_dialect())`. Before this
  pass it used Rust's `{:.1}`, which rounds halves to even ("1.2 KiB") and never
  grouped digits ("1023 B").
* `app/src/panels.rs` — the disk-space window walks the **open folder**, so its
  heading now uses the original's own wording for that scope,
  `Disk Usage Statistics - current folder` (0x237538); it had borrowed the
  *current device* sentence for a scan that never looked at a device.
* `app/src/selftest.rs` — one new check, *"sizes are written the way the
  original's size formatter writes them"*, pins all nine probe values plus the
  legacy and SI labels; the free-space check now cites `FUN_001e6a00`; the
  status-bar check cites `DolphinView::emitStatusBarText` @0x272f40 (it still
  carried the 26.08.2 address 0x273180) and compares against `format_size`
  rather than a literal, so a person who changes the KDE unit dialect does not
  turn the app's own checks red.
* `app/mechanics.json` — the two free-space entries now carry `0x1e6a00`, and
  eight values record the formatter's step, precision, rounding, separators,
  labels and dialect source, plus the three submenu scopes.

The window picture `app/shots/deep7-space.png` (1440 × 900) shows the new
heading over a real walk of the home folder: `Disk Usage Statistics - current
folder`, `351.5 GiB free out of 1.8 TiB (81% used)` — the IEC labels, one
decimal, and the same percentage in the bar and the sentence.

`cargo build --release` succeeds and `--selftest` passes **110 of 110** checks;
the new one reads

    PASS  sizes are written the way the original's size formatter writes them
          (1,023 B, 1.3 KiB at the half, 1,024.0 KiB below the MiB step,
           1.0 MiB, 1.0 TiB)

### Honest limits of this pass

* The two `ki18nd`/`kxi18ndc` labels inside the missing-Filelight widget (the
  title and the install button's text) are looked up by message id and have no
  literal in the binary, so their exact words were not read; only the paragraph
  at 0x2374c8 and the success sentence at 0x2375b0 are literal strings.
* The legacy (1) and SI (2) unit labels come from the decompiled translate
  calls; the probe above measured dialect 0 only. The build's self-check pins
  the two labels as read from the code, not as measured from a probe.
* `FUN_001ec2e0` (the *all devices* action) was listed and its address read, but
  its body was not decompiled line by line; the rebuild does not offer that
  scope, so no rule depends on it.

## This pass: finding a phrase inside files (added feature)

The request for this round is again *same app but with added features*, and the
gap this pass fills is the one the find bar has always had here: it filters file
**names**. The original offers two more modes and names them in
`/usr/bin/dolphin`:

| what it says | where | read with |
| --- | --- | --- |
| `FileContents` | 0x22caf8 | `native_strings_find "Contents"` (Ghidra, ev_5e70a9dd4972bc0597c7868d29d1a9183cab926ed0f8cdd577960ea0bdaeaf2c) |
| `File names and contents` | 0x22e0db | same search |
| `File contents` | 0x22e10c | same search |
| `FileContents` (again, the enum value) | 0x22e145 | same search |
| the find bar's help paragraph — *"This helps you find files and folders by opening a search bar…"* | 0x231b48 | `native_strings_find "Find Files"` (ev_a9ddfae1b8a9b22cf71a010fc1bb514ffb499f59337d2c8fa0440326481708a8) |

Those four strings are the whole of the evidence for the wording used in the
new window: the mode buttons are labelled with the original's own two sentences
plus the plain name mode, in that order. What the strings do **not** contain is
any file-reading loop — the search work is done by the KIO search worker the
binary talks to, not by Dolphin itself, so there is nothing in this program to
decompile for the actual matching. That is why every number below is marked
*added* rather than measured: the reading rules in this rebuild are its own,
chosen to be defensible, and each one is stated in the window's summary line so
the person can see what was left out.

Rules the new window keeps (all in `app/src/findtext.rs`, each pinned by a check
in `app/selftest.rs`):

| rule | value | why |
| --- | --- | --- |
| phrase counting | non-overlapping, case-blind unless *Case sensitive* is ticked | `aaaa` holds `aa` twice, not three times |
| file read ceiling | 4 MiB (`MAX_BYTES`) | a stray disk image is not pulled into memory |
| binary test | a NUL byte in the first 8 KiB (`SNIFF_BYTES`) | the same crude test other desktop tools use |
| hidden files and folders | left out, and the summary says so | the original's find dialog leaves them out by default (help text 0x231b48) |
| hits kept | 300 (`MAX_HITS`) | a list a person can act on |
| files looked at | 20 000 (`MAX_FILES`) | a search in a home folder always ends, and says it stopped |
| matching line shown | first match, trimmed, 120 characters (`SNIPPET_CHARS`) + `…` | one row of the list |
| symbolic links | never followed | a link to `/` would make the walk endless |

The window is opened three ways: **Tools → Find in Files…**, the side panel's
*Find in Files* row in *Added tools*, and **Ctrl+Shift+F**. `--findtext <phrase>`
opens it with the phrase already searched, which is how the picture
`app/shots/findtext.png` was taken.

`cargo build` succeeds and `--selftest` passes **111 of 111** checks; the six
new ones read

    PASS  a phrase is counted in the text, in either case or in one  (3 loose, 2 exact)
    PASS  the matching line is reported with its number, trimmed and short  (line 2, 121 chars for a long one)
    PASS  a real walk finds the phrase, skips binaries, big files and hidden folders  (["report.txt", "notes.md"] on line 2, 3 matches)
    PASS  the binary switch reads a file the default walk passes over  (3 hits, binary read)
    PASS  the name mode answers from names alone, and the mixed mode from both  (["report.txt", "report-again.txt"] by name, ["report.txt", "notes.md"] by name or contents)
    PASS  an empty phrase starts no walk and says there is nothing to search for  (Nothing searched yet  ·  hidden folders left out)

`app/mechanics.json` gains six values for the same rules, each marked *added*.

## This pass: Resize Image, sized in megapixels (asked for by the person)

The person's words: *"add a new feature in the context menu to resize an image
keeping the aspect ratio but specifying MP"*.

### What the original has, before anything was written

Nothing to copy — and that was checked, not assumed. `strings -n 5` over both
`/usr/bin/dolphin` and `/usr/lib/libdolphinprivate.so.6`, in the 8-bit pass and
in the 16-bit pass Qt keeps its interface text in, finds **0** occurrences of
`Resize Image`, `resize image`, `megapixel`, `Megapixel`, `Rotate Image` and
`MP)`. The only "resize" text in either file is Qt's own `resizeEvent` symbol
name (11 lines in the program, 14 in the library): API names, not a row a person
can click. The probe and its counts are saved as
`checks/resize/strings-probe.txt`.

What the original's right-click menu on a picture does offer is *Open With* /
*Open with <program>* (KFileItemActions), the Service-menu/KIPI plugins,
*Compress…* (Ark's plugin), *Properties* and the file operations. No image
operation is among them, so there is no Dolphin constant to measure for this
feature and no function to decompile: the picture work of the original lives in
other programs.

What *is* taken from the original is the **unit**. Dolphin prints a file size in
bytes, but this build's size line under a picture already prints
`W×H:AR a.bc:MP d.dd`, and that `MP` is width × height ÷ 1 000 000 with two
decimals (`gallery::dims_caption`, adopted from the person's browser template —
see "The size line is written like the name" above). The new window counts a
megapixel the same way, so the number it asks for and the number it prints
afterwards agree with the caption under the thumbnail.

### The one number, and the arithmetic behind it

The window asks for one thing — a size in megapixels — and derives both sides
from it, so the shape cannot change while the size does:

    scale  = sqrt(target_MP ÷ (width × height ÷ 1 000 000))
    width' = round(width × scale)              (at least 1)
    height'= round(width' × height ÷ width)    (at least 1)

The pixel count grows with the square of a side, which is why the factor is a
square root. The height is then taken from the rounded width at the picture's
own ratio rather than rounded on its own: that is what keeps a 4:3 picture 4:3
instead of letting the two sides drift apart by a pixel in opposite directions.

| what | value | where it comes from |
| --- | --- | --- |
| megapixel unit | **1 000 000 pixels** | `imageresize::PIXELS_PER_MP`, the same reading as `gallery::megapixels` (the caption's `MP d.dd`) |
| step | `sqrt(target ÷ now)`, width rounded, height derived from the width | `imageresize::target_dims` |
| first value in the field | **2 MP**, or the picture's own size floored to 0.1 MP when that is smaller | `DEFAULT_MP`, chosen for this build (a 1920×1080 picture is 2.07 MP) |
| smallest target | **0.01 MP** (100×100 for a square) | `MIN_MP` |
| largest target | **200 MP** | `MAX_MP` |
| resampler | **Lanczos3** | `FILTER` |
| formats written | **PNG, JPEG, WebP (lossless), BMP, TIFF** | `SUPPORTED` |
| JPEG quality | **90** first, slider 40…100 | `DEFAULT_QUALITY` |
| copy name | `<stem>-<n>MP.<ext>`, stepping aside to `<stem>-<n>MP (1).<ext>` | `output_path`, `step_aside` |
| replace the original | **off**; when on, encoded to `.<name>.part-<pid>` and renamed over it | `write_picture` |
| Exif orientation | applied before scaling, so a sideways phone photograph comes out upright | `ImageDecoder::orientation` + `DynamicImage::apply_orientation` |

Every row above except the megapixel unit is this build's own choice and is
marked *added* in `mechanics.json`; none of them pretends to be a Dolphin
measurement.

**The rounding, stated plainly.** Because both sides are whole pixels, the ratio
can move by at most half a pixel on the shorter side. The measured round trip:
900×1200 (1.0800 MP, ratio 0.750000) at *1 MP* came out **866×1155** —
1.0002 MP, ratio 0.749784, which is 0.03 % away from 0.75, one pixel on the
short side. Every picture in the checks lands within 0.1 % of the number asked
for and within a pixel of its own shape.

### Where it sits in the window

| way in | row | acts on |
| --- | --- | --- |
| right-click a picture | **Resize Image…** (between *Picture Slideshow* and *Open in New Tab*) | every picture in the selection, so a batch goes in one go |
| right-click, several marked | **Resize Images…** | the whole selection |
| app menu | *Tools → Resize Image…*, greyed out with the reason in its tooltip when no picture is marked | the selection |
| side panel | *Added tools → Resize Image* | the selection, with a toast when none is marked |
| command line | `--resize <picture>` | that picture's folder is shown and the window opens on it (how `app/shots/resize-dialog.png` was taken) |

The window itself shows the picture's size *now* and the size it will be *after*
the number is typed, with the shape named between them (`0.75:1 kept`), the
megapixel field with six one-click presets (1, 2, 4, 8, 12, 24), the name the
copy will get, a JPEG quality slider that only appears when a JPEG is in the
batch, and a *Replace the original* box that says in words that there is no
copy when it is ticked. Anything in the selection that cannot go through — a
text file, a GIF, an SVG — is named with the reason instead of being dropped
silently.

### What was verified

* `cargo build --release` succeeds.
* `--selftest`: **118 of 118** checks pass. The seven new ones read

      PASS  a size in megapixels comes out at the picture's own shape  (4000×3000 → 1633×1225 (2.00 MP, 1.3331), 1080×1920 → 1061×1886, 8000×500 → 4000×250)
      PASS  the megapixel field accepts what a person types and refuses nothing useful  (2, 2.5, 2,5 and "8 MP" read; empty, words, negative, 0 and 9999 refused; smallest target 115×86)
      PASS  a real picture is scaled to the megapixels asked for, beside the original  (400×300 → 200×150, 3844 bytes, original untouched)
      PASS  a second resize steps aside instead of overwriting the first  (photo-0.03MP (1).png, both copies kept)
      PASS  replacing the original leaves one good picture and no part file  (320×240 → 163×122 (0.02 MP))
      PASS  a JPEG copy is written as a JPEG at the size asked for  (173×115 JPEG, 2539 bytes)
      PASS  a file that is not a picture is named instead of quietly dropped  (This is not a picture this window can read (TXT file). left as it is; 1 picture planned)

  The full run is saved as `checks/resize/selftest.txt`.
* The whole path through the real window, not just the engine: a live run on a
  private X display, a right-click on `shot.jpg` → *Resize Image…* → *Resize*,
  produced `shot-1MP.jpg` beside the untouched `shot.jpg`, selected it, and
  showed the toast `Picture resized to 1 MP.` The dialog before and the window
  after are `checks/resize/live-dialog.png` and `checks/resize/live-after.png`;
  the numbers are in `checks/resize/roundtrip.txt`.
* The capture that Craft Anything takes after a build is unchanged and green:
  `--screenshot` draws the window and writes a 1400×900 PNG (checked by eye).

### What it deliberately does not do

* Animated GIFs, SVG, ICO, HEIC and AVIF are refused with a sentence rather than
  flattened to one frame or guessed at.
* Upscaling is allowed (a person may want it) but the window says in amber that
  the extra pixels are made up by the scaler, not recovered.
* The picture is decoded whole into memory; 200 MP is the ceiling the field
  enforces so a target cannot be asked for that this machine cannot hold.

`mechanics.json` gains nine values for the same table, each with its source or
marked *added*.

## This pass: Convert to MP3 (asked for by the person)

The person's words: *"for dolphincraft in the tool section, I'd like to add a
tool for conversion from m4a to mp3"*.

The original has no audio conversion action at all, so every string, the
bitrates and the file naming here are this build's own. What is not this build's
is the encoder: an m4a is AAC inside an MP4 container, and decoding it here
would mean a Rust decoder per input format, so the work goes to **ffmpeg**, the
same program the video previews already use (`video.rs`), encoding with
`libmp3lame` — verified present on this machine
(`ffmpeg -encoders | grep libmp3lame` → `A....D libmp3lame`). Without ffmpeg the
window says so in its own sentence instead of failing silently, the way the
archive tools say when `zip` is missing.

| what | value | source |
| --- | --- | --- |
| program | **ffmpeg** from `PATH`, `libmp3lame` | `audioconvert::ffmpeg` (reuses `video::ffmpeg`) |
| inputs | **m4a, m4b, aac, wav, flac, ogg, opus, wma** | `audioconvert::INPUTS` |
| refused inputs | `mp3` (already converted), `mp4`/`mkv`/`mov`/`webm`/`avi` (a video container — the sound is not extracted), anything else | `Item::read`'s own sentence per file |
| bitrates | **128, 192, 256, 320 kbps**, one click each and the one in force drawn as the choice (`selectable_label`, so a press is visibly a press); 192 on a fresh window | `BITRATES` / `DEFAULT_BITRATE` |
| clamped range | **32–320 kbps** | `MIN_BITRATE` / `MAX_BITRATE`, MPEG-1 layer 3's own range |
| output name | `<stem>.mp3` beside the source, stepping aside to `<stem> (1).mp3` | `audioconvert::output_path` |
| arguments | `-v error -nostdin -y -i <src> -vn -map_metadata 0 -c:a libmp3lame -b:a <n>k -id3v2_version 3 -f mp3 <part>` | `convert_args` (`-vn` drops a cover picture or video track; ID3 is 2.3, which every player reads) |

| where the row lives | row | what it acts on |
| --- | --- | --- |
| app menu | *Tools → Convert to MP3…*, greyed out with the reason in its tooltip when no audio file is marked | the audio files in the selection |
| side panel | *Added tools → Convert to MP3* (the group's heading now counts eight rows) | the selection, with a toast when none is marked |

The window is the same shape as *Resize Image*: the file (or "N files, starting
with …"), a source line (`M4A · 15.5 kB → MP3 · 192 kbps`), the four bitrate
buttons — the selected one highlighted, because four identical plain buttons
looked like a row that could not be set (the person's report: *"it will not let me
select a bitrate"*) — the name the copy will get, and *Convert* / *Cancel*. A file that cannot
be converted is named with its reason rather than quietly dropped, and the run
goes on a worker thread one file at a time — thirty tracks do not start thirty
ffmpeg processes. The MP3 is written to a `.part` file beside the target and
renamed into place only once ffmpeg has finished, so a half-written file never
takes the place of a good one, and the source is never touched: a converted copy
is an addition, not a replacement (hence no *Replace the original* box).

Proved by `--selftest` (168 checks, was 165):

```
PASS  the MP3 row takes audio files and names its copy after the source  (8 inputs taken, mp3/mp4 refused, holiday.m4a → holiday.mp3 at 320 kbps)
PASS  a real m4a is converted to a playable MP3 beside it  (tone.m4a (15919 bytes) → tone.mp3 (42983 bytes))
PASS  a second conversion steps aside instead of overwriting the first  (tone (1).mp3, both copies kept (42983 / 25846 bytes))
```

The second check makes its own one-second 440 Hz m4a with ffmpeg, converts it
through `audioconvert::Convert` at 320 kbps, then reads the file **the plan
named** back: it must start with an ID3 tag or an MP3 frame, `ffprobe` must call
its audio stream `mp3`, the source's byte count must be unchanged, and no
`.part` file may be left behind.

### What it deliberately does not do

* It does not touch the original. There is no *replace* box, because overwriting
  an m4a with an mp3 of the same name would lose the source to a lossy copy.
* It does not extract sound from a video container: an `mp4` in the selection is
  named with that reason. Dropping a picture out of a film is not what a row
  called *Convert to MP3* should do silently.
* It does not resample, normalise or re-tag beyond copying the source's own
  metadata; the tags ride across as they are.

`mechanics.json` gains five values for the same table, each marked *added*, and
the *Added tools* entry now reads eight rows.

## This pass: Join Images (asked for by the person)

The person's words: *"Join image - based on selected images join them together
horizontally and save as a new file in the same folder"*, then *"add a second
version for vertical joins "Join Images (V)" and rename the first "Join Images
(H)""* — the inner pairs are his own labels.

### What the original has, before anything was written

Nothing. The same probe that found no *Resize Image* in `/usr/bin/dolphin` and
`/usr/lib/libdolphinprivate.so.6` finds no *Join* row either; the original hands
picture work to other programs, so there is no constant to measure and no
function to decompile. Everything below is this build's own choice.

### The rules the join keeps, and why

| what | value | where it comes from |
| --- | --- | --- |
| fewest pictures | **2** — one picture has nothing to be joined to | `imagejoin::MIN_PICTURES` |
| directions | **two rows**: (H) horizontal, the widths added up left to right; (V) vertical, the heights added up top to bottom | asked for in those words |
| order | **the order the rows are drawn**: the marks are a `BTreeSet` of row indices, so `selected_paths` answers in view order (left to right in the icon grid, top to bottom in a list) | `Pane::selected_paths`; nothing is re-sorted by name |
| canvas | (H) the **scaled** widths added up × the **tallest** picture; (V) the **widest** picture × the **scaled** heights added up | `imagejoin::plan`, `Direction` |
| scaling | **every picture is brought to the join's common side**: (H) its height becomes the tallest picture's height, (V) its width becomes the widest picture's width, the other side following its own aspect ratio (`round(w·target/h)`, never under 1 px), resampled with **Catmull-Rom**. A picture already at that length is not touched | `imagejoin::join`, `Piece::to`, `drawn_size` / `keep_ratio` |
| alignment | each picture is centred **across** the join — down the canvas for (H), across it for (V). With every piece drawn at the canvas's own length there this is 0 px; the canvas is still filled **white** (255, 255, 255, 255) first, so any sub-pixel rounding left at that edge reads as a hairline rather than black | `RgbaImage::from_pixel` before each `imageops::overlay` |
| copy name | `<first stem>-joined.<first extension>` for (H), `<first stem>-joined-v.<first extension>` for (V), beside the first picture; each steps aside to `… (1).<ext>` | `imagejoin::output_path` + `Direction::suffix`, reusing `imageresize::step_aside` |
| formats | the first picture's: **PNG, JPEG, WebP, BMP, TIFF** | `imageresize::write_picture`, so a join and a resize write the same way |
| ceiling | **200 MP** on the finished canvas | `imageresize::MAX_MP` |
| Exif orientation | applied before the picture is placed, so a sideways phone photograph goes in upright | `ImageDecoder::orientation` + `apply_orientation` |

The pictures are scaled to one another at the person's request (*"should adjust
the images so that the height matches the tallest image whilst preserving the
aspect ratio before joining"*), so a row is one clean band and the small picture
is no longer left sitting in a white trough. White rather than transparent
because the copy can be a JPEG, and a JPEG would flatten whatever alpha the
canvas had to the encoder's choice rather than this window's. A picture's header is read first for the plan (`imageresize::probe`),
and the decoded picture is then refused if its size no longer matches — a file
that changed between the two reads would otherwise be smeared across its
neighbour.

### Where it sits in the window

| way in | row | acts on |
| --- | --- | --- |
| right-click, two or more pictures marked | **Join Images (H)** and **Join Images (V)** (below *Resize Image*, above *Convert to MP3*) | every picture in the selection |
| app menu | *Tools → Join Images (H)* / *(V)*, greyed out with the reason in their tooltips below two pictures | the selection |
| side panel | *Added tools → Join Images (H)* / *Join Images (V)* | the selection, with a toast when fewer than two are marked |

There is no window: a row does the work and the new file appears selected in
the folder, with the toast `N pictures joined side by side into <name>.` or
`N pictures joined one above the other into <name>.` The *Added tools* group's
heading now counts ten rows.

The two directions name their copies differently (`-joined` and `-joined-v`)
rather than sharing one name and stepping aside, so a row of pictures and a
stack of the same ones can sit in one folder without either being pushed to
`(1)` — a name is what tells them apart at a glance.

### What was verified

* `cargo build --release` succeeds; no new warnings.
* `--selftest`: **175 of 175** checks pass. The five join ones read (the
  arithmetic as it stood when the row was added is in the section's history; the
  lines below are the scaling pass)

      PASS  the marked pictures are laid out left to right, each brought to the tallest's height  (967×500, 400×300 drawn at 667×500 and 300×500 kept)
      PASS  the joined picture is written beside the first, at the size planned  (967×500, the band filled edge to edge, 12350 bytes)
      PASS  a second join steps aside instead of overwriting the first  (left-joined (1).png, both kept)
      PASS  the vertical row stacks the same pictures, each brought to the widest's width  (400×967 stack, both directions kept apart by name, 11266 bytes)
      PASS  one picture and a file that is not a picture are both refused, naming why  (Mark at least two pictures to join them. · notes.txt is not a picture)

  The first check is the arithmetic for the 400×300 and 300×500 pair: the first
  is drawn 667×500 (its height brought to the taller one, its width following
  `400·500/300`), the second keeps 300×500, the canvas is 967×500, and the two
  sit at x = 0 and x = 667, so neither is placed at its own former width; the second reads
  pixels back out of the written file and requires the fixture's blue 128 at the
  first corner, the seam and the far edge, top and bottom — no white left in the
  band; the fourth does the same for the stack (400 wide, 300 then 667 down, the
  narrower picture brought to the widest's 400) and proves the name is
  `left-joined-v.png`; the third proves the naming steps aside; the last proves
  a refusal names the file and writes nothing.
* The whole path through the real window, three times over — the sizes below are
  the ones that run produced, *before* the scaling pass (the same folder now
  writes 967×500 and 400×967): a live run on a
  private X display showing a folder of `alpha.png` 400×300 and `beta.png`
  300×500, both marked. *Menu → Tools → Join Images (H)* produced
  `alpha-joined.png` (700×500, 9.3 KiB) with the toast `2 pictures joined side by
  side into alpha-joined.png.`; the side panel's *Added tools → Join Images (H)*
  produced `alpha-joined (1).png`; *Menu → Tools → Join Images (V)* produced
  `alpha-joined-v.png` (400×800, 9.7 KiB) with `2 pictures joined one above the
  other into alpha-joined-v.png.` Each run selected the new file. The written
  pixels were read back every time — each picture's own corner where the plan
  put it, white in the room the shorter (or narrower) picture leaves — and the
  two directions wrote two names into one folder without either stepping aside.
  The captures are `checks/join/menu-tools-row.png`, `checks/join/menu-joined.png`,
  `checks/join/sidebar-joined.png`, `checks/join/menu-vertical.png` and
  `checks/join/sidebar-both-rows.png`; the run is `checks/join/selftest.txt`.

### What it deliberately does not do

* No choice of fit: the scaling is always *to the join's common side*, never a
  crop to a fixed canvas, a letterbox, or a per-picture size.
* No grid, no per-picture gaps or borders, and no window to choose any of them —
  each row does one thing, which is easier to trust than a dialog with six
  switches. Only the two directions exist, because those are the two asked for.
* A GIF, SVG, ICO, HEIC or AVIF in the selection is refused with the file named,
  rather than flattened to one frame or guessed at.

`mechanics.json` gains five values for the same table, each marked *added*.

## The light palette (asked for by the person)

The window had one palette, written as eighteen constants sampled from the
reference window and used by roughly three hundred drawing calls, plus some
ninety colour literals scattered through the same code. A second hand-written
palette would have been a second thing to keep in step with every colour added
later, and the first one to drift, so the first light palette was *derived*: the
colours were written once, as the dark values, and `theme::c()` flipped them.

It looked washed out, and the measurements say why. `L' = 1 − L^1.6` maps the
near-black surface ladder into about five RGB levels — view 243, panel 238,
toolbar 235, so 1.05:1 and 1.09:1 apart where the dark window has 1.13 and 1.25 —
turns the window border `(27,30,33)` into the *brightest* line in the window
(`#f6f7f7`, 1.04 against the view), leaves the accent at 2.24:1 on paper so the
focus ring, the sort arrow and the active toolbar icons all fall under the 3:1
floor, and paints a filled button pastel under white text (2.49:1). One flip
cannot hold a ladder, a hairline, a frame or an accent.

So every **role** now declares a pair — its dark value and the light value
written for paper — and `theme::c()` keeps the old rule only for the icon glyphs
and one-off tints, whose mid-tones survive a flip.

| what | how |
| --- | --- |
| the switch | app menu → **View** → *Light Mode* (`Panels::app_menu`). Config key `light`; absent from an older settings file it means dark, which is how the window has always looked. `--light` opens a window light for one session without touching the file |
| the pairs | `theme::pair(dark, light)`. Light: view `#fbfcfd`, header `#eff3f6`, panel `#eef2f5`, toolbar `#e6ebf0`, hover `#e1e7ed`, selection band `#2f79ac` (inactive `#d0dbe5`), ink `#1a1d20`, dim `#565e64`, faint `#626b73`, accent `#1b6e9e`, window edge `#c4ccd4`, hairline `#d6dde4`, folder `#3a86bb` with a lighter top (`#5ba1d0`) and a darker shade (`#2b6c99`), paper `#fffdf8` with a grey edge, widget fills `#e8edf2` / `#dbe2e9` |
| what still derives | `theme::c(r, g, b)`: hue kept, saturation ×0.92, `L' = 1 − L^1.6` — for the icon glyphs (the green hill in a picture, the red of a PDF) and the viewer's near-black scrims, where a flip is the right move |
| what does not flip | the selection band, a filled button (`action_fill()`, `danger_fill()`) and the white text on either (`on_band()`), the viewer's black scrim (`on_scrim()`), and white itself |
| egui's own colours | `theme::install` used to set the fonts *and* the whole `Visuals`; the style half is now `theme::apply_style`, which the switch calls again. A switch that only repainted the view would leave the menus, buttons and text fields in the old palette |
| the startup order | the settings are read before anything is styled, so a light window is light on its first frame rather than opening dark and repainting |
| the shading slider | app menu → **View** → *Shading*, shown while the light palette is on (config key `shade`, 0–100, remembered). The view is the anchor; every other shading role is pulled further away from it by `1 + 2t`, so the panel's step below the paper grows from 13 levels to 39 and the toolbar's from 21 to 63 (panel `#eef2f5` → `#d4dee5`, toolbar `#e6ebf0` → `#bcc9d6`, hairline `#d6dde4` → `#8c9fb2`, window edge `#c4ccd4` → `#566c82`). Scaling a surface's distance *from white* was the first try and it was invisible: half again on the panel's 13 levels is 6. Because deepening the panel spends the captions' contrast, `theme::ink_pair` darkens `text_dim` and `text_faint` in linear light until the strictest of their grounds' floors is met (dim `#565e64` → `#4c5459`, faint `#626b73` → `#535b62`) — never darker than needed, and at 0 not at all. Nothing that is not shading — ink, the accent, the band, the folder icon, the document page — takes part. A *shading* role is `theme::shade_pair`; the rest stay `theme::pair`. The shortcuts panel is not a special case: its fill is `panel_bg()`, its rows `row_hover()`, its selected pill the band at 75 % alpha (so it darkens with the panel it lies on), and its keycaps `theme::key_badge()` — the last was the one piece left at a fixed near-white, and it now deepens with the panel while staying a step above it |

### The targets both modes are held to

`--selftest` *"both palettes hold the same contrast targets"* walks both palettes
and fails on any of these:

| pairing | target | light before |
| --- | --- | --- |
| view ↔ toolbar | ≥ 1.12:1 | 1.09 |
| view ↔ panel | ≥ 1.05:1 | 1.05 |
| ink on the view | ≥ 7:1 | 16.5 |
| dim on the panel, faint on the panel | ≥ 4.5:1 | faint 3.72 |
| faint on the toolbar | ≥ 4.0:1 | 3.5 |
| hairline on the view | ≥ 1.18:1 | 1.12 |
| window edge against the toolbar | ≥ 1.25:1 | 1.04 (it was brighter) |
| hover against the view | ≥ 1.10:1 | 1.15 |
| selection band against the view / white on the band | ≥ 1.9:1 / ≥ 4.5:1 | 1.42 / 12.5 on near-black text |
| accent on the view | ≥ 3:1 | 2.24 |
| white on a filled / destructive button | ≥ 4.5:1 | 2.49 |
| any role | never `#000` or `#fff` | paper `#fff`, band text `#0a0a0a` |

The same check also holds the folder's lit edge lighter than its body in both
modes, and proves the switch reaches the settings signature, survives a round
trip, and that a settings file without the key opens dark.

### What `c()` must **not** be used for

A derived colour is only right for a mid-tone icon. A surface, a text role or a
fill that carries text needs its own light value; a blanket conversion of every
literal got four kinds of site wrong, and each one was visible on screen before
it was put right:

| kind of site | what happened | the rule now |
| --- | --- | --- |
| **a picture's tint** | a thumbnail is drawn with `painter.image(.., tint)` and the tint *multiplies* the picture. The old code passed white; the sweep turned that into `c(255, 255, 255)`, which is near-white in dark and **black** in light — so every preview in the icons view, the gallery and the viewer came out black | image tints are `Color32::WHITE`, always |
| **white or black used as maths** | `blend(base, white, 0.22)` (lifting a folder's own colour) and `blend(base, black, 0.20)` (its shaded edge) — in light mode the "white" end became black and the highlight turned into a shadow | `Color32::WHITE` / `Color32::BLACK` for the maths, never `c()` |
| **text that inherits a widget's colour** | `RichText::strong()` takes its colour from `Visuals::widgets.active.fg_stroke`. That was a dark literal, which in light mode became near-white: the location bar's **current folder name** and every emphasised name (a file's name in its properties, the disk-space heading) were white on white — the bar looked empty | `active.fg_stroke` is `text()`, and text on a band or a filled button is `on_band()` — white in both modes, because the band and the button are dark in both |
| **text on a dark scrim** | the viewer writes picture names on a `from_black_alpha` strip; that strip stays black in both modes, so its text must stay light in both | `on_scrim()` — a fixed light colour, never `c()` |

Two smaller ones from the same pass: a document page was a white shape on a white
view with no edge, so most file types read as a floating glyph (the page now has
`paper_edge()`, which is the page's own colour in dark mode — invisible, as before
— and a grey line in light mode); and the toast and the viewer's control panel
were hard-coded dark surfaces carrying palette text, which made their labels
dark-on-dark (both now take their fill from `c()`).

`--selftest` also holds the things a palette cannot derive: *"the band, the scrim
and white itself do not change with the mode"* proves `on_band()` is white in both
palettes, that a filled button no longer follows the accent's lightness, that the
scrim's text stays light, that the document page has an edge in light mode and is
not a pure white, and that `RichText::strong()` still lands on `text()`.

## Drag and drop with other programs

The original gets both directions from its toolkit; this build has to speak the
protocol itself. What is *added*, and what was measured:

* **Drag out** — a press on an item becomes a drag once the pointer has
  travelled **8 px** (`dragout::THRESHOLD`), and the drag then offers
  `text/uri-list`, `UTF8_STRING` and `text/plain` (three types, so they fit in
  the `XdndEnter` message without a type list). The list is `file://` addresses,
  percent-escaped, each line ending `\r\n`; above **96 KB** it is sent with
  `INCR` in **64 KB** chunks, and the transfer is closed by a zero-length
  property *after* the receiver has taken the last piece.
* **Drag in** — the files a drag carries are copied into the folder on screen,
  never overwritten: a taken name steps aside by the same rule pasting uses
  (`name (1).ext`). The Trash refuses drops.
* **The item follows the pointer** (added, asked for: *"there should be a little
  icon that moves with the mouse cursor indicating you are carrying a file"*) —
  a 30 × 34 tile on the `Tooltip` layer, offset 12 × 10 from the pointer so it
  never covers the row being aimed at: the item's own kind icon on a toolbar
  plate with an accent edge, a second plate behind it when more than one item is
  carried, and the count in a 15 px accent badge. The pointer also becomes
  `Grabbing` for the duration. Painted on that layer because the pane's
  `ScrollArea` would otherwise clip it at the view's edge.
* **A row drag no longer scrolls the view** (bug, fixed). The pane's
  `ScrollArea` registers its whole rect with `Sense::drag()` *before* the rows
  (egui does that for touch drag-scrolling), and a row that sensed only clicks
  left that drag to the area — so pressing a row and moving scrolled the list
  under the pointer instead of carrying the item. All four views' rows now take
  `Sense::click_and_drag()`, which makes the row the widget egui reports as
  dragged (`hits.drag` is the topmost drag-sensing widget), so the area is never
  dragged. Clicks, double clicks, inline rename and the middle-click tab row all
  still work: egui only calls a press a drag past its own threshold.
* **Dropping onto a folder in the same view** (added, asked for) — an item
  dragged out of the list and let go over a folder row is **moved** into it, the
  way the original's own in-window drags behave; **Ctrl** held at the drop makes
  a copy instead. The folder under the pointer is ringed in the accent colour
  while the drag is held over it (`Pane::drop_tick`), and the drop names that row
  and no other: a file row takes nothing, and neither does a folder that is
  itself carried or sits inside one that is — `copymove::plan` skips both, so the
  ring must not promise them either (`Pane::drop_target`). Letting go anywhere
  else, or **Escape**, puts the drag down and the items stay where they were.
  The move is `copymove::run`, the same work *Move To…* does, so a drop and the
  menu cannot disagree about a taken name or a cross-disk move (`EXDEV` becomes
  copy-then-remove). Rows record their own rects each frame (`Pane::row_hits`)
  because a row cannot see the other rows' geometry while it is being drawn.
  A drag carried **out of the window** is still handed to another program: the
  in-view drop only ever applies inside the window's own rect, and the
  hand-over starts the moment the pointer leaves it.
* **No grab.** The window being dragged from already holds the pointer for the
  duration of the button press, so a second X connection cannot take a grab; the
  drag polls `QueryPointer` (`pointer.mask`, buttons 1–3) instead. That is also
  how the release is noticed.
* **X11 only.** winit has no drag code on Wayland at all — neither as a
  destination nor as a source — so on a Wayland session with XWayland the window
  opens as an X11 one; KWin bridges drags in both directions between its X11 and
  Wayland programs. `DOLPHINCRAFT_BACKEND=wayland` opts out.
* The original's own right-click rows and its `strings` (see the Resize Image
  section) hold nothing for this: Dolphin's drags come from Qt, so there is no
  interface text to copy and no measured offset to match. What *is* taken from
  the original is the shape of the data — `text/uri-list`, the format a file
  manager puts on the selection — and the `name (1)` convention for a copy.

`mechanics.json` gains five values for the same table, each marked *added*.

## A video's first frame

Added, since Dolphin gets this from its thumbnailers and this build has none:

* **The frame** is taken by `ffmpeg` from `PATH` (`video::ffmpeg`) and comes back
  as a PNG on the command's standard output, so nothing else has to be linked in:
  `-frames:v 1` at the start of the file, scaled with
  `scale='min(N,iw)':'min(N,ih)':force_original_aspect_ratio=decrease` so a 4K
  frame is not carried across the pipe for a 96 px tile. The ceiling is **2048**
  px (`video::MAX_PX`, the thumbnail cache's own limit) and a frame gets **30 s**
  (`video::BUDGET`) before ffmpeg is killed, which only ever happens on a damaged
  file.
* **The extensions** are the ones `kind_for` already sorts into `Kind::Video`
  (ten of them, `fsutil::VIDEO_EXT`), so the previews and the file type can never
  drift apart.
* **No ffmpeg** is not an error: the item keeps its kind icon, exactly as before,
  the way the archive tools fall back when `zip` is missing.
* The frame is cached under the same key as a picture thumbnail (path, modified
  time, size), so switching views or coming back to the folder costs nothing.

## An SVG shows itself

Added: an `.svg` file used to draw its kind icon, because an SVG is text rather
than pixels and the `image` crate has no decoder for it. It now previews like a
picture.

* **What rasterises it**: `resvg` + `usvg`, pure Rust, linked into the binary.
  A C library (`librsvg`) would have to be installed on every tarball user's
  machine; this is the same reason the archive tools prefer a Rust crate to a
  shared library. `text` is on so an SVG that writes words draws them (the font
  index is built lazily, only when a file actually has `<text>`), and `svgz`
  reads the gzipped form, which is how the Breeze icon themes ship.
* **The size it draws at is the caller's, not the file's.** `decode_picture_at`
  takes an edge and the renderer scales the vector to it: a tile asks for its
  own thumbnail size (`job.size.max(64)`), the viewer asks for **2048**
  (`gallery::SVG_VIEWER_EDGE`, not `BIG_MAX_EDGE` — 4096 px of texture from a
  24 px icon is 64 MB for a picture drawn at window size), and anything with no
  size of its own gets `fsutil::SVG_EDGE` = 1024. Rendering at the tile size is
  what keeps a zoomed grid sharp; upscaling a small raster would not.
* **`tiny-skia` paints premultiplied**, so the buffer is un-premultiplied before
  it becomes an `image::RgbaImage`. Without that every translucent edge comes out
  dark, and the PNG the preview cache writes carries the same error.
* **The shape comes from the root tag**: `fsutil::svg_size_of` reads `width` and
  `height` when they are px (or unitless), else the `viewBox`, else answers
  nothing — a percentage or a `cm` is not a pixel count, and the tile then keeps
  the square it had. `search::probe_image_size` asks it before the magic-number
  branches, because an SVG has no magic to sniff.
* **`svgz` had to be added to `kind_for`'s image list** as well: without it the
  file was classified `File`, so `has_preview()` was false and the preview never
  even asked for — the two lists are the same fact written twice.
* **A refusal is not an error**: over `SVG_MAX_BYTES` (8 MiB), malformed, or an
  invalid size, the file keeps its kind icon, exactly as a video without `ffmpeg`
  does. The thumbnail cache key is unchanged (path, mtime in ns, byte length,
  size), so a PNG written from an SVG invalidates like any other preview.
* `--selftest` holds both halves: a 120 × 60 red plate must rasterise to
  1024 × 512 with the fill intact and tile at 64 × 32, and the root-tag reader
  is checked on `width`/`height`, on a `viewBox` behind a percentage width, and
  on a centimetre that must not be read as pixels.

## Two builds: the platform layer and the Windows one

Added: the app ships as a Linux tarball and a Windows zip, built from the same
tag by the same workflow.

* **`src/platform.rs` owns every difference** and nothing else in the tree asks
  which OS it is on: `file_mode`, `owner`, `is_executable`, `set_executable`,
  `free_space`, `mounts`, `network_places`, `symlink`, `writable`,
  `move_to_trash`, `open_with_default`, `open_terminal`, `open_url`, plus
  `home`, `config_home`, `cache_home` and the two capability constants
  (`CAN_SELF_UPDATE`, `IS_LINUX`). The Linux bodies are the code that used to sit
  in `fsutil`, so no behaviour moved; the Windows ones are the platform's own
  calls.
* **Windows answers with the platform, not with a stub where the platform has an
  answer**: Delete is `SHFileOperationW` with `FOF_ALLOWUNDO` (the Recycle Bin),
  free space is `GetDiskFreeSpaceExW`, the drive list is `GetLogicalDrives` +
  `GetDriveTypeW`, *Open* and *Open Terminal* and the release page are
  `ShellExecuteW`, a symlink is `std::os::windows::fs::symlink_dir/file`, and
  "can I write here" is a probe file, because there is no `access(2)` for a
  folder. `libc` moved to `[target.'cfg(unix)'.dependencies]` and `windows-sys`
  to the Windows one, so neither build carries the other's bindings.
* **Where there is no answer, the app says so** instead of inventing one: the
  Properties window has no Owner row (no uid), the mode column shows `644`/`444`
  (writable or read-only), the freedesktop Trash view stays empty because the
  Recycle Bin is not a folder, and *Check for Updates…* offers the release page
  — Windows holds the image it is running from, so `install_archive` would fail
  where Linux's rename-over succeeds.
* **A path without its drive prefix lists nothing.** `tidy_path` rebuilt every
  absolute path from `/`, so `C:\Users\me` became `\Users\me` — relative to
  whatever drive the process last used — and the location bar, a shortcut, or a
  dropped folder all landed on an empty listing. It now keeps `Component::Prefix`
  and `Component::RootDir` as they come, and `Pane::breadcrumbs` is written from
  `Path::ancestors` instead of a hand-built `/`, which is what makes the crumbs
  read `C:` → `Users` → `me` there.
* **`--selftest` is the proof on both systems.** The checks that cannot apply are
  reported as `SKIP` with the reason (the freedesktop Trash, the `.desktop`
  document catalog, the tarball self-install, the recent-files list), and the
  ones that are platform-shaped assert the platform: `tidy_path` keeps its drive,
  the release reply is matched against `update::asset_name`, and the disk-usage
  walk expects the link's own entry size only when the link could be made. On
  this machine the Windows exe runs under wine: `WINEPREFIX=… wine
  dolphincraft.exe --selftest` passes.
* **The exe is linked with `-C target-feature=+crt-static`** (`RUSTFLAGS` in the
  Windows job), or it imports `VCRUNTIME140.dll`, which a clean Windows does not
  have. The workflow greps the built exe for that string and for `api-ms-win-crt`
  and fails the job if either is there, and `packaging/windows-zip.sh` refuses to
  package an exe that carries them.
* `packaging/windows-zip.sh <version> x86_64 [exe]` writes
  `dist/dolphincraft-<version>-x86_64-windows.zip` (`dolphincraft.exe`, README,
  LICENSE, `HOW TO RUN.txt`) and its `.sha256`. It uses `zip`, `7z` or python for
  the archive, so it runs unchanged on the Windows runner.

## Create New: a folder or an empty text file (asked for by the person)

The person's words: *"should have the option in the active directory to create
a new folder or text file"*. The menu the original answers that with is **Create
New**, and it belongs to the view, not to an item — a right-click on the folder's
own space, which is also the only way to make anything in a folder that has
nothing in it yet.

**What is measured** (strings in `libKF6KIOFileWidgets.so.6`, the library that
draws KIO's new-file menu; the action names are in `/usr/bin/dolphin`):

| string | meaning |
| --- | --- |
| `@item:inmenu Create New` | the submenu's label |
| `Create New Folder` | the folder window's title (recorded; this build has no such window) |
| `Create New File` | the file window's title (likewise) |
| `Enter file name` | the file field's own hint (the field is the view's own now) |
| `Name=Text File...` | the file row in the menu, from the embedded template |
| `create_dir`, `create_file` | the two action names, next to each other in the binary |

`create_dir` is already the `F10` row in `mechanics.json`; `create_file` is what
the second row runs.

**What this build does**

* The empty space of the view is one widget (`Id::new(("dir_background",
  pane.id))`) that covers everything below the location and find bars and is
  registered *before* the rows. egui hands a click to the topmost widget of the
  same kind, so a row keeps its own menu and only a press that lands on nothing
  reaches the background. It is not offered in the Trash.
* The menu is the original's shape: **Create New ▸ Folder / Text File** —
  `crate::menu_row`, so the shortcut column works like every other menu here.
  `Folder` carries `F10`, the key the app menu's *New Folder* row already shows.
  The submenu sets **both** `set_min_width` and `set_max_width` (200 px, the width
  the *View* and *Sort By* popups come out at): a submenu's `ui` answers
  `available_width` with the whole window, so `menu_row` sized this one at ~600 px,
  put the `F10` hint at the far edge, and made egui flip it to the left of its
  parent. `menu_row` in a top-level menu is safe because that menu already sets its
  own two bounds.
* **Neither row opens a window** (the person's second word on it: *"no additional
  popup window is needed … just created in the current folder with an editable
  filename"*). `App::make_new` makes the thing at once, marks it, scrolls to it and
  sets `Pane::rename` on it, so the row is the whole of the asking and the name is
  the only thing left to type. That is the flow the folder case already had, now
  for both kinds; the editor is the one every view draws, so it works in icons,
  compact and details alike.
* **The name is picked, not asked for.** `NewKind::create_here` takes
  `copymove::free_target`'s suggestion — `New Folder`, then `New Folder (1)`,
  `New Folder (2)`; `New Text File.txt`, then `New Text File (1).txt` — so a second
  *Create New* never collides and never refuses. `create_new(true)` is still what
  makes the file, so a name taken between the check and the write is reported
  rather than the existing file being emptied.
* Escape leaves the name it was made with; the toast (*Folder created.* / *Text
  file created.*) says it is on disk while the editor is still open.
* The app menu's *New* group carries both rows and runs the same `make_new`, and
  `F10` is the folder one; neither is reachable only by right-click.
* `--selftest` covers the making, the emptiness of the file, and the free-name
  rule — `Create New makes an empty text file and a folder, and the second one
  picks a free name` reads both names off the disk.

## A window that comes back on the monitor it opened on

A size and a place are saved between runs (`window_px`, `window_pos`). Saved on a
larger screen, or under a scale that turns the same points into more pixels, they
leave part of the window outside the desktop — and the toolbar is the right-hand
end of the window, so what falls off is *Find* and *Menu*. The symptom is a
button that does nothing: the popup opens, but off the screen, and nothing on
screen says why. `startup_position` only rejected absurd values (±32 000), so the
place was honoured however far off it was.

The place is now checked rather than trusted: `window_monitor` records the size
of the monitor the place belongs to, and `startup_position` reuses the place only
when the whole saved window fits inside that monitor. A file with no
`window_monitor` (anything written before this) cannot be checked at all, so its
place is dropped and the window manager picks — which is what a first run does.
The runtime net (`fit_window_to_monitor`) measures the window from `inner_rect`,
because a frameless window under KWin's XWayland bridge does not always report an
`outer_rect`; it keeps watching for `FIT_FRAMES` (900) frames instead of latching
on the first one, since the window manager reports the monitor a frame or two
after the first paint.

**Two screens broke that net, and the maximize button is where it showed.**
`ViewportInfo::monitor_size` is the *size* of the monitor under the window and
carries no origin, while `inner_rect`/`outer_rect` are in screen coordinates. The
net compared the window's far edge with that size — `outer.max.x <= monitor.x` —
which every window on a right-hand monitor fails: the person's own window is
1202 × 1053 at x = 1921 on a 2409 × 1355 second screen, and 1921 + 1202 > 2409.
Because the check re-ran whenever the geometry changed, the first change after a
maximize (the window manager filling the screen) shrank the window to the
monitor's width minus its margins and moved it to the primary screen's corner.
Maximize therefore "worked sometimes": whether it survived depended on when the
geometry change landed inside the watch. Three rules replace it:

* `window_fits` compares **only the extent** — a window is too big when it is
  bigger than the monitor it is on — and questions the place **only when the
  origin is negative**, above or left of every screen. `--selftest` holds the
  person's own numbers: 1202 × 1053 at 1921 on a 2409-wide screen fits, 3000 wide
  does not, an origin at y = -200 does not, and an unreported place is not a
  reason to resize.
* **A maximized window is never touched**: `fit_window_to_monitor` returns
  before it measures anything when `maximized == Some(true)`, because the window
  manager owns that geometry.
* **The watch ends at the first press on the window** — a title-bar drag, the
  maximize or minimize button, a double click on the header, a resize edge — so
  the geometry is the person's from then on. It also ends when the window is
  maximized.

The place is no longer corrected by centring it in the monitor: that needed the
monitor's origin, which egui does not report, and the guess is what put windows
on the wrong screen. A maximized window's geometry is not saved either: the next
run would open a screen-sized *restored* window that the startup fit then shrinks
by its margins.

`startup_position` keeps its own rule unchanged, and on a second screen it
declines (the place is in screen coordinates, the monitor is only a size), so
KWin's own per-window memory places the window there.

The menu's own height follows the same rule: the popup is capped to the smaller
of the window's height and the monitor's, minus 96 px. A popup taller than the
screen is a popup that gets clamped out of sight.

**Do not photograph or click the app against the person's real settings.** A test
run that took the real `config.json` wrote a 1200 × 1303 window at x = 1084 into
it, and their next launch opened with the toolbar off the desktop. `--screenshot`
already loads a fresh config; a *live* run needs `XDG_CONFIG_HOME` pointing at a
temporary copy.

## Document types in Create New, read from the applications themselves

The person's words: *"in the settings to be able to select types of documents
that can be created under new like photocraft, vectorcraft documents — these
should be checkboxes based on the list of applications registered"*, and then,
after a first pass that only ever showed those two examples: *"it was supposed to
be dynamic based on the app list installed on the computer"*.

**Where the list comes from.** No application is named in the code. For each
entry `apps::catalog` reads out of the data directories, `docs::catalog`:

1. takes the application's short name — the last part of its desktop id, with
   `.desktop` removed (`ai.storyteller.photocraft` → `photocraft`);
2. reads every type the entry declares in `MimeType=` out of the MIME packages —
   `~/.local/share/flatpak/exports/share/mime/packages` first, then the user's
   own, then each `XDG_DATA_DIRS` entry, then the system-wide flatpak store —
   with a small reader for the `<mime-type …><comment>…</comment><glob
   pattern="*.x"/><icon name="…"/>` block (`docs::parse_mime_types`). The whole
   registry is read once and kept; the first package that describes a type wins,
   and a hidden entry (`NoDisplay=true`) never reaches the list at all, which is
   why `wine-extension-msp.desktop` is absent;
3. **keeps the type only when the desktop's own records say it is that
   application's format.** Three pieces of evidence say so and any one is
   enough, none of them a table of names:
   * the type is named after the application — `application/x-<short>`, or that
     with a word after it (`application/x-soundcraft-session`), which is how the
     Craft applications, Blender and Qt Designer declare theirs;
   * the type's package names the application's own icon — `<icon
     name="org.gnome.Meld"/>` beside `Icon=org.gnome.Meld`;
   * the type's description opens with the application's name —
     "FreeCAD document files", "FreeFileSync Batch File".
   A `-template` type is a form to start from, not a document, and a shared type
   (`image/png`, the OpenDocument formats) is declared by many programs and is no
   one's own;
4. keeps only a type with a description and a plain extension: the first `*.x`
   glob is the extension, and a glob with a wildcard anywhere but the front names
   a family, not a name;
5. titles the comment (`PhotoCraft document` → `PhotoCraft Document`), which is
   both the row's label and, with `New ` in front, the file's name.

On this machine that is fifteen types — Blender Scene, DeckCraft Presentation,
DesignCraft Document, FilmCraft Project, FLUID GUI Design, FontForge's Spline
Font Database, FreeCAD Document Files, FreeFileSync's Configuration and Batch
File, Meld Comparison Description, PhotoCraft Document, Qt Designer Interface
Document, RealTimeSync Configuration, SoundCraft Session and VectorCraft
Document — and each appears because its application is installed and says so,
not because it was written down. `DOLPHINCRAFT_DOCS_TRACE=1` prints that list
with the entry each row came from, which is how another machine's registry can be
asked what it offered.

**Why the file associations are not the list.** The obvious "standard" source is
the desktop's own assignment — which program is the default for which type, as
`~/.config/mimeapps.list` and `mimeinfo.cache` record it. It answers the wrong
question: *who opens this* rather than *who makes a new one*. Measured here, that
assignment names 77 types, 54 of them with a description and an extension; 27 of
those are video containers assigned to VLC, 24 are text formats assigned to the
editor, and PhotoCraft's own type has no line there at all. A catalog built from
it would offer "New MPEG video" beside "New C source code" and still not offer a
PhotoCraft document. So the assignment is deliberately not consulted: the
catalog is what each application says is its own format, joined to the entry
that declares it.

A consequence worth knowing: an application that only opens shared formats
(WordCraft's `.docx`, GridCraft's `.xlsx`, PdfCraft's `.pdf`) has no type of its
own to name a new file with, so it gets no row. That is the same reason the
OpenDocument writer next door gets none — a new file of that type made by a file
manager would be an empty file pretending to be a document.

**How the file is made** (`docs::create`). An empty file named `.pcraft` is a
corrupt bundle, not a document, so the format is never faked:

* VectorCraft is JSON, so its skeleton is written here — instant, and it works in
  a folder the flatpak sandbox was never given. `vectorcraft-cli run --in … --export
  …svg` reads the result back with no warnings;
* everything else is asked of the application that owns the format, through the
  CLI that ships beside it: PhotoCraft `run --new {} --out`, DeckCraft `run --save`,
  SoundCraft `run --save`, DesignCraft `run --cmd file.new --export`, FilmCraft
  `--save-as <file> exec file.newProject`. The file is the only thing this build
  fills in. PhotoCraft answers in about 80 ms, so the row does not freeze the
  window;
* **the CLI is looked for in two places, because there are two ways to install
  one application**: `<short>-cli` on the `PATH` (a distribution package), then
  `flatpak run --command=<short>-cli <id>` (the store). The store is tried second
  so that a machine with the application as a package is not asked to have
  flatpak at all; a plan that fails is reported with its own first line of
  complaint, and the next plan still gets its turn;
* the command runs in the document's own folder: a `flatpak run` whose working
  directory the sandbox cannot enter fails before the application starts;
* success means the file exists **and holds something**. An exit code of 0 that
  wrote nothing is a failure and the application's own first line of complaint is
  the toast — which is what happens when `XDG_CONFIG_HOME` points somewhere
  PhotoCraft's CLI does not like (it exits 0 and writes nothing, its own bug);
* a type with no known command still gets a row, and `create` makes the empty
  file a file manager can always make — the toast says so (*"Message Catalog
  created empty — Qt Linguist could not start one here"*), so the person is told
  which of the two they got.

Two sandboxes write only where they have been given: SoundCraft has `xdg-music`
alone and DeckCraft `xdg-documents` alone, so a document made anywhere else
reports the application's refusal instead of leaving a broken file behind.

**The settings.** `config.new_docs` holds MIME types, not indices and not
application names, so a format added to or removed from this build cannot move a
tick onto a different type. It starts empty, so the menu is the two kinds it
always had until the person asks for a document; `App::make_new` and the app
menu's rows both read it through `docs::enabled`.

**The menu, after it grew.** Nine document types inline pushed everything below
them — *Settings*, *Sort by*, *Quit* — off a laptop window, so the list is one
row, *Document Types (n/N)*, whose submenu holds the checkboxes, and every
setting moved into *Settings* ▸ *Appearance / Panels / Previews and sizes /
Starting / Deleting*. **The rows that make the documents are a submenu too**
(*New Document ▸*, one row per ticked type, drawn only when something is
ticked): the previous cut put them back inline as "New PhotoCraft Document" …,
which is a list of the person's own length sitting in a menu of fixed groups —
the same clutter the ticks had just been moved out of. *New* is now New Window /
New Tab / Recently Closed Tabs / New Folder / New Text File / New Document ▸ /
Document Types ▸ / Add Shortcut / Open Terminal Here whatever the ticks are.
Each submenu sets *both* `set_min_width` and `set_max_width` (`panels::menu_box`)
for the reason the *Create New* popup documents: a submenu's `ui` reports the
whole window's width. The folder's own *Create New* keeps its rows flat, because
that menu is already the submenu and a third level would be worse than the rows.

`--selftest` covers the reading (a fixture MIME package, the title-cased label,
the template and family-glob exclusions), the settings round-trip through the
JSON file, and the two kinds of creation — a real VectorCraft document read back
as JSON, and an unknown application's type falling back to an empty file.

**One plain click per step: mark, rename, close, let go.** The person's rule, as
they put it: *"1st click select, 2nd click rename (edit), 3rd click close rename
edit, 4th click de-select"* — Explorer's and Finder's way, walked one step at a
time. `views::handle_row_interaction` is the one place that answers it, and every
view goes through it (details, icons, compact), so the four cannot drift. The
decision is `views::next_click_stage(previous, path, marked)`:

* **The cycle remembers the item by path**, not by row number
  (`Pane::click_cycle: Option<(PathBuf, u8)>`): a folder change, a new search or a
  deleted file renumbers every row, and the fourth click on one file must never
  arrive as the second click on another.
* **1 — mark.** `select_single`, nothing else.
* **2 — rename.** The same `rename_editor` every view draws, opened with the
  whole name in the box and the part before the extension picked out, so typing
  over `alpha.txt` gives `beta.txt` rather than `beta`.
* **3 — close the edit.** The field goes and *what was typed in it is kept*
  (`commit_rename` → `renamed_to` → `Request::Rename`), which is what a click away
  from a name means. The row stays marked.
* **4 — let go.** The edit closed the same way, then `clear_selection`, and the
  cycle is forgotten: the fifth click starts again at the mark.
* **Not part of the cycle:** Shift and Ctrl clicks (they extend or toggle the mark),
  a double click (it opens — and it forgets the cycle, so the next plain click
  starts again) and the file dialog's rows (`ViewCtx::pick`). `views::click_walks_cycle`
  is that whole rule in one place, and it is `!pick && !double`: **all four views
  walk the cycle, the picture wall included** (the person asked for the same four
  steps there). The wall was left out for as long as it drew no name field; it
  draws one now, and its double click still opens the viewer because the `double`
  half of the rule skips that press.
* **The cycle follows the item through a rename.** It is keyed by path, and a
  rename changes the path, so `Request::Rename` moves the pane's `click_cycle`
  entry to the new name: without that the fourth click compared a new path with
  the old one, saw a *different* item, and opened the field again instead of
  letting the marking go.
* **A row already marked takes step 2 on its first click** — an item reached by the
  arrow keys is marked without any click, so the click that lands on it is a click
  on the name, exactly as it behaved before the cycle existed.
* **A press on the view's own empty space ends the cycle** along with the marking,
  so coming back to a row starts at step 1 again.

`--selftest` walks the four steps and then round again (*plain clicks on one item
walk mark, rename, close, let go*), checks that another item's half-walked cycle is
not picked up, and holds `renamed_to`'s rule (*closing the name field keeps a
changed name and asks for nothing else*).

Photographed under `Xvfb :97`, one plain click per step with the pointer left on the
row, reading the status bar back with `tesseract`:

| view | 1st click | 2nd click | 3rd click | 4th click |
| --- | --- | --- | --- | --- |
| details, `alpha.txt` | *1 file selected (6 B)* | name field, whole name selected | field gone, row still marked | *3 files (18 B)* |
| icons, folder `sub` | *1 folder selected* | name field, name selected | field gone, cell still marked | *1 folder, 3 files (18 B)* |
| compact, folder `sub` | *1 folder selected* | name field, name selected | field gone, cell still marked | *1 folder, 3 files (18 B)* |

A double click still opens: two clicks on `sub` in the icon view put the breadcrumb
at `…/deselect-demo/sub`.

## Renaming on the picture wall (the person's report)

*"For dolphincraft when in pictures view, the rename feature does not work
properly."* Two faults, and they read as one because either alone leaves a rename
that appears to do nothing:

* **The wall never drew the name field.** `rename_editor` was called by the details
  row, the icon cell and the compact cell only, so F2 and the item menu's
  *Rename…* still set `Pane::rename` while no view rendered it: the card kept its
  caption and the file kept its name. `draw_gallery_card` now draws the same field
  on the card's name line (or on the picture's bottom edge when *Names* is off,
  because there is then no line outside the card to draw on) and commits through
  the same `commit_rename` every other view uses, so the wall cannot drift from
  them again.
* **The field opened on the stem alone, so a renamed picture lost its extension.**
  `Request::BeginRename` and F2 both handed the field `entry.file_stem()`; typing
  `sunset` over `square.jpg` produced a file called `sunset` — a picture no
  viewer would open again. `RenameState::for_name` now puts the **whole name** in
  the box and records how much of it to pick out (`RenameState::select`, the span
  before the extension via `state::stem_len`), which is what the original's F2
  does: typing lands in front of `.jpg`. A folder, a dot file (`.bashrc`) and a
  name with no dot all get the whole name picked out. `select` = 0 still means
  "everything", which is what *Create New* uses.

`--selftest` holds both: *"the picture wall draws the name field, as the other
three views do"* runs a real egui frame on a folder of pictures with
`Pane::rename` set and asserts the field's own `focus` flag went up (it is raised
only inside `rename_editor`, so the check fails on the build that drew nothing),
and *"the name field holds the whole name and picks out only the part before the
extension"* is the truth table — `square.jpg` → 6 characters picked out,
`archive.tar.gz` → 11, `.bashrc`/`README`/a folder → the whole name.

The wall also walks the four-step click cycle the other views have (select →
rename → commit → deselect): `views::click_walks_cycle` no longer excludes it, and
a double click on a card still opens the viewer, because that press is the one
the rule excludes.

Driven live under `Xvfb :99` — F2 on the wall opened the field on the card's
caption with `scan-tal` picked out of `scan-tall.png`, typing `sunset-tall` +
Enter left `sunset-tall.png` on disk, right-click → *Rename…* did the same for
`panorama.jpg`, and Escape left the old name alone. The four clicks were then
walked on the wall with the pointer left on the card: mark, field, `fourstep` +
click renamed it to `fourstep.jpg` with the card still marked, and the fourth
click let the marking go with no field.

## The desktop's file manager: `org.freedesktop.FileManager1`

Other programs do not look a file manager up in `mimeapps.list` when they want a
folder put on screen — a browser's *Show in folder*, a mount the device notifier
just made, a chat client's *Open containing folder*. They call the D-Bus name
`org.freedesktop.FileManager1`, which on a stock Plasma session is answered by
`plasma-dolphin.service` (`/usr/bin/dolphin --daemon`, activated by
`/usr/share/dbus-1/services/org.kde.dolphin.FileManager1.service`, and holding
the name `org.freedesktop.FileManager1` in `busctl`). Every file association here
already named DolphinCraft; those three requests still opened Dolphin, because
the association answers *who opens this type*, not *who shows me a folder*.

`src/fm1.rs` answers the interface on the window's own thread budget:

* `ShowFolders(as uris)` — the first `file://` URI that is a folder is navigated
  to. `ShowItems(as uris, s startup_id)` — a folder is shown itself, a file is
  shown **marked in the folder that holds it** (`Pane::pending_select` +
  `apply_pending_select`, the same mechanism a typed address for a file uses).
  `ShowItemProperties(as uris, s startup_id)` — the same, then
  `Request::Properties`. `DesktopName` answers `DolphinCraft`.
* URI handling is deliberately narrow: `file://`, an empty or `localhost`
  authority, `%XX` unescaping; a `smb://` or `sftp://` request is dropped rather
  than opened as a local path, because this window browses the file system.
* the bus runs on its own thread with a blocking `zbus` connection (`zbus` with
  `async-io` + `blocking-api`); what arrives crosses to the window as an
  `Fm1Call` on a channel drained once a frame, and the bus thread calls
  `ctx.request_repaint()` itself — the window only repaints on input otherwise,
  so a request that arrives while it sits still would wait for the next click.
* a name another manager already holds is reported on stderr and the window
  carries on without the service; `request_name` refuses rather than stealing.
* a `--screenshot` run does not claim the name, so a captured picture can never
  take it from the live window.

Proved on this machine with the daemon stopped: `busctl --user list` showed
`org.freedesktop.FileManager1 … dolphincraft`; `dbus-send … ShowFolders
array:string:"file:///home/mjbayes/Pictures"` moved a window opened in `/tmp` to
Pictures; `ShowItems` on a picture left the status bar reading *1 file selected
(1.0 MiB)* in `~/Pictures`; `ShowItemProperties` opened the Properties window for
that picture; and with nothing running at all, the same `ShowFolders` call
auto-started the window through `plasma-dolphin.service`, which now runs
DolphinCraft instead of Dolphin (the unit keeps its old name only because the
session bus caches the service file it read at startup; from the next login the
bus reads `~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service`
and starts `org.freedesktop.FileManager1.service`).

## The file dialog: `--pick`, and the portal backend that answers with it

A file dialog is the one thing every program has to ask the desktop for. On this
machine the answer was `xdg-desktop-portal-kde`'s own QML dialog, and there is no
setting anywhere for "which application draws the dialog" — the portal's
`FileChooser` is an *implementation interface*, not a launcher. So the feature is
two halves: the window learned to be a dialog, and a backend was written to hand
the portal's questions to it.

**The contract is stdout, not D-Bus.** `dolphincraft --pick open|save` prints the
chosen paths, one absolute path per line, and leaves: status 0 when something was
chosen, 1 when the dialog was put away. The backend runs the binary, reads those
lines and turns them into `file://` URIs. Both halves can therefore be tested
apart — a shell script uses the picker exactly as the backend does:

```sh
file=$(dolphincraft --pick open --dir ~/Documents --filter "Images:*.png")
```

- `--pick open` answers files, `--pick save` answers the folder on screen plus
  the name field, `--folder` answers a folder (the portal's `directory` option),
  `--multi` allows more than one (its `multiple`), `--name` and `--title` carry
  its `current_name` and title, `--filter "Label:*.png;*.jpg"` repeats per row of
  its `a(sa(us))` filters, and `--dir` is its `current_folder`.
- **The listing is narrowed by the filter in `Pane::refilter`, and folders are
  never narrowed away** — a dialog you cannot walk through is not a dialog. There
  the picker's patterns are applied first and the find bar's own text second, so
  two narrowings cannot disagree about what the cursor and the marks point into.
  The matcher is `pick::glob_matches`: `*`, `?`, case-insensitive, a two-pointer
  walk with a remembered star — patterns arrive from another program, and a dialog
  must not be able to hang on one.
- **One function decides the answer**: `pick::candidate(pick, dir, marked, cursor)`
  returns the paths the button would print, and the button's enabled state, the
  double click, Enter and the save hint all read it. A file a filter refuses is
  never the marked candidate, and a folder request never answers a file.
- **A dialog offers no destructive chrome.** The row's right-click menu is one row
  ("Open"), the folder's own menu and the location bar's menu are not drawn, the
  second click that turns a row into a name field is off (`ViewCtx::pick`), the
  file window's key map is not read at all (a dialog answers Enter, Escape, the
  arrows, the page keys, Home/End, Alt+Left/Up), and the window writes no settings
  — the dialog is another program's question, not a session.
- **Closing the window is a cancel**: `on_exit` prints nothing and exits 1, so a
  window closed from the title bar and one answered with Cancel reach the asking
  program the same way.

**The backend** (`packaging/portal/dolphincraft-portal`, Python + Gio) implements
`org.freedesktop.impl.portal.FileChooser` version 3 — `OpenFile`, `SaveFile`,
`SaveFiles` — on the name
`org.freedesktop.impl.portal.desktop.dolphincraft`, runs the picker for each
question, and also implements `org.freedesktop.impl.portal.Request.Close` on the
per-call handle, so a program that cancels ends the window. No paths is
`RESPONSE_CANCELLED` (1) whatever ended it; paths are `RESPONSE_SUCCESS` (0) with
`{"uris": as}`.

Three pieces of plumbing are what make it the system's dialog, and each of them
fails in a way that looks like a broken backend:

- **`portals.conf` is per interface, and the desktop's own file is the base.**
  `~/.config/xdg-desktop-portal/portals.conf` is written from the copy taken
  before the first install (`portals.conf.dolphincraft-backup`, else whatever is
  there, else `${XDG_CURRENT_DESKTOP}-portals.conf` from `/usr/share`) with one
  line appended: `org.freedesktop.impl.portal.FileChooser=dolphincraft`. A second
  run that re-derives from its own output dropped
  `Secret=kwallet`/`Settings=kde;gtk;`/`Notification=plasmanotify` and left the
  keyring on `default=kde` — the fix is the backup as the base, always.
- **`XDG_CURRENT_DESKTOP` is empty in a shell started by a service.** The desktop
  is then read from the running backend instead, with `pgrep -f
  "/xdg-desktop-portal-<impl>$"` — `pgrep -x` cannot see it, because a process
  name is cut to fifteen characters and `xdg-desktop-portal-kde` reads as
  `xdg-desktop-portal`.
- **A `.service` file written while the session bus is running is not
  activatable.** This session's bus is dbus-broker, which reads
  `~/.local/share/dbus-1/services` once at start; until it is told, every call
  fails with *The name is not activatable*, which reads exactly like a backend
  that crashes. One `busctl --user call org.freedesktop.DBus /
  org.freedesktop.DBus ReloadConfig` is the whole fix, and the install script
  does it before restarting `xdg-desktop-portal`.

**Proved** on this machine. Under Xvfb, with `xdotool`: `--pick open --filter
"Images:*.png"` on a folder holding `shot.png`, `notes.txt` and `sub/` listed only
the picture and the folder, Enter on the picture printed `/tmp/picktest/shot.png`
and exited 0, Escape printed nothing, `--pick save --name "typed name.png"` printed
`/tmp/picktest/typed name.png`, and `--folder` answered the folder shown. Then the
whole stack in a private D-Bus session (`dbus-run-session` + `/usr/lib/xdg-desktop-portal`
+ a Gio client): `OpenFile` answered `file:///tmp/picktest/shot.png` with response
0, `SaveFile` answered `file:///tmp/picktest/client%20typed.png` from the client's
own `current_name`, and a cancel answered response 1. On the live session after
`install-portal.sh`, the same call started
`dolphincraft --pick open --dir /tmp/picktest --title "Live routing check"
--filter Images:*.png` — the client's options as this build's arguments — and
answered 1 when the window was put away.

## The system clipboard: copy goes out, paste comes in (asked for by the person)

The person's words: *"this should be a general capability not hard wired to these
2 apps."* Copying used to fill only `state::Clipboard` — a list inside the process
— so a copied file could not leave the window, and nothing copied elsewhere could
come in. `src/clipboard.rs` makes it the desktop's clipboard; `Request::Copy`,
`Cut` and `Paste` in `main.rs` go through it.

- On copy or cut the window takes the X `CLIPBOARD` selection with a 1x1 helper
  window and serves it from a thread until another program takes it (its
  `SelectionClear` ends the thread). Offered targets: `text/uri-list`,
  `UTF8_STRING`, `text/plain`, `text/plain;charset=utf-8` and
  `x-special/gnome-copied-files`, whose first line is `copy` or `cut` — the only
  form that carries "move" between programs. A list over 96 KB goes out with
  `INCR`, the same chunking the drag uses.
- Paste asks the *system* clipboard first (`x-special` → `text/uri-list` →
  `UTF8_STRING`, 700 ms cap, `INCR` reads) and falls back to the internal list, so
  a file copied in Dolphin or anywhere else lands in the folder on screen.
- Plain text is accepted as well: an absolute path and a `file://` address mean
  the same thing to `parse_paths`.

Measured on this machine (KWin 6.8, Xwayland 24.1) with `wl-paste` from a Wayland
client while the window held the clipboard:

| target | arrives on the Wayland side |
| --- | --- |
| `text/uri-list` | yes — `file:///home/…/bridge%20probe.png` |
| `x-special/gnome-copied-files` | yes — `copy` and the address |
| `text/plain;charset=utf-8` | yes — the plain path |
| `text/plain` | listed by the bridge, but the read comes back empty |

That last row is the bridge's own mapping rather than the served list, and nothing
that takes a *file* asks for it: browsers and GTK ask `text/uri-list` or the
charset form.

**Why this matters for where a drag can land.** KWin's Xwayland drag bridge
(`kwin/src/xwayland/dnd.h`) states what it implements: *"start and end Wl native
client drags (Wl -> Xwl)"*. A drag that starts in an X11 window therefore cannot
be received by a Wayland-native one — a browser, for instance — while the
clipboard is bridged in **both** directions. Copy here, paste there is the route
that works; the old comment in `dragout.rs` claiming "both directions" was wrong
and is corrected.

Proved: `cargo test --release clipboard` runs
`the_clipboard_round_trips_through_x` (takes `CLIPBOARD` on the live display,
reads it back — two paths and the cut intent intact) plus
`hold_the_clipboard_for_inspection`, `#[ignore]`d, which holds the selection for
20 s so `wl-paste -l` can be pointed at it; that is how the table above was read.

## The pointer on the window (reported by the person: "the mouse pointer is very small")

The window had no cursor of its own. winit's X11 backend starts out holding
`Named(CursorIcon::Default)` and its `set_cursor` returns early when the icon
asked for equals the one it already holds (`winit-0.30.13/src/platform_impl/
linux/x11/window.rs`), and egui only ever *asks* for `Default` on a plain pane —
so `XDefineCursor` was never called, the window inherited the root window's
cursor, and what the person pointed with was not the theme's arrow at all:

* a bare X server (Xvfb) hands back its 16 px core arrow;
* this desktop is `Scale: 2` in kscreen (`Xft.dpi 192`), and KWin's Xwayland
  root arrow is the unscaled one — small next to every Wayland-native window,
  which draws the theme cursor at `48` px.

`App::cursor_setup` (`app/src/main.rs`, at the end of `App::update`) fixes it
once, on the first frame the pointer is over the window: `CursorIcon::None` for
one frame, then `CursorIcon::Default`. The hide/show pair is the one winit path
that *reloads* the cursor — `set_cursor_visible(true)` passes the held
`selected_cursor` to `set_cursor_icon` unconditionally, so libXcursor loads
`Xcursor.theme` at `Xcursor.size` instead of the call being skipped. It sits at
the end of the frame so a widget's own `on_hover_cursor` cannot overwrite the
step, and asks for a repaint, because the window otherwise sleeps until the next
mouse move and the second half of the pair would wait for one.

Measured here: `Xcursor.size 48`, `Xcursor.theme breeze_cursors`; libXcursor
answers `default` at 48 with the theme's 64 px image (probed through
`XcursorLibraryLoadImages`), so the desktop's own X11 cursors are what this
window now gets. Under `Xvfb :99` before the change `XFixesGetCursorImage`
reported `16 x 16` (the core arrow) with the pointer over the window; after it
reports `24 x 24`, named `default` (scale 1, so 24 is the right size there).
`--selftest`: 170 PASS, all checks passed.

## What is inside a folder, written on the folder (asked for: "labels onto the folders including the size … the number of files and subfolders")

The icon view's folder tiles carry three numbers on the folder's **front face**:
the total size below it, the file count, the sub-folder count. Two design facts
were measured on the way there, and both are the reason the first attempt was
thrown away:

- **A caption under the name does not fit.** At the factory zoom the icons view
  draws 64 px pictures in cells 72 px wide (`icon_cell_width(64, 1.0)` =
  `max(thumb 64, label_floor 48) + 2 × ICON_CELL_PAD 4`), which leaves the caption
  `rect.width() - 6` = **66 px** of text room. `3 files · 2 folders` measured at
  the 12 px caption font needs ~95 px, so it elided to `3 files · 2 f…` on every
  tile. Three short lines under the name fitted the width and cost 50 px of row
  height instead — which is why the numbers went **on the folder**.
- **The folder's face is a rectangle the drawing already knows.** `draw_folder`
  insets the body by 5 % of the icon's width on each side, 22 % of its height from
  the top (the tab sits above it) and 8 % from the bottom: at 64 px the plate is
  **57.6 × 44.8 px**. `theme::folder_face` returns that rect and `draw_folder`
  fills the same one, so the writing and the plate cannot drift.

The words are **sized in proportion to the folder**, 12.5 % of the tile's height:
8 px on the default 64 px tile, 16 px at 128 px, 25 px at 200 px, 32 px at 256 px.
The line pitch is `1.34 x px`, and the writing rect is the face inset by 8 % of its
width and 8 % of its height — 48.4 x 37.6 px at a 64 px tile, 193.5 x 150.5 px at
256. Every tile at one zoom therefore carries the same size (the row reads as one
block), and the block fills the face the same way at every zoom. Under 6 px —
a tile smaller than about 48 px — the letters are a smudge and the folder keeps
its plain icon. Nothing is forced to fit: a line wider than the writing rect goes
through the label's own `fit_left` and ends in an ellipsis, and the tooltip
carries the whole sentence. The lines are **left justified** on one margin, so the
three read as a column of figures; `Empty` is left justified there too.

Three corrections were made to this label, and all three are the person's words:

- *"the font size should not vary"* — the first cut solved the size from the face
  by the extension label's rule (6–15 px), which gave 9.6 px on a 64 px folder.
  The constant that replaced it (9 px everywhere) held a row level but stayed 9 px
  on a 200 px folder.
- *"when the folders are bigger, the text size is not updated"* — hence the ratio
  in `FOLDER_FACE_RATIO`. It is the one rule that satisfies both: same size across
  a row, bigger words on a bigger tile.
- *"slightly smaller to give a bit more buffer space to the edge of the folder"* —
  the ratio came down from 14 % to **12.5 %**, and the writing rect's side inset
  went from 6 % to 8 % of the face's width. The rule is unchanged; only the two
  numbers move, so every zoom keeps its margin instead of the block ending on the
  plate's own edge.

The counting itself:

| rule | value |
| --- | --- |
| span | recursive: every file and every sub-folder at every depth |
| links | not followed — `DirEntry::metadata` reports the link, so a link to a folder counts as one entry, never as its target's contents |
| unreadable entry | adds nothing, never fails the total |
| thread | two worker threads behind one queue; `FolderInfo::get` queues on first ask and answers `None` until the walk lands, so no frame ever waits on a disk |
| kept for | the session, keyed by path |
| rescanned when | the folder's own mtime (ns) moves, i.e. an entry was added, removed or renamed; the old answer is shown until the new one arrives |
| caption | `3.3 MiB` / `3 files` / `2 folders`, singulars honest; one word — **Empty** — for a folder with nothing in it |
| ink | literal `(26, 32, 38)`: the plate is blue in both palettes and `c(..)` would flip the words to near-white in light mode |
| switch | *Settings → Previews and sizes → Size and contents under folders* (`config.folder_info`, on by default) |

`--selftest` holds the walk (16 bytes / 3 files / 2 folders in a known tree), the
wording (singulars, `Empty`), the mtime invalidation, and the fit: 9.6 px words on
a 64 px face, and no label at all on a 16 px one.


## The Rotate Image rows, and the tool list without Quick Look and Disk Space

Asked for by the person: *"the tools quick look and disk space can be removed. In
their place I'd like a clockwise rotate tool and an anti-clockwise tool for
images — put those tools that are image related in the list"*. So the request
was two changes to the *Added tools* table (`ADDED_TOOLS`, `app/src/main.rs`),
not to the app's reach:

* **Quick Look and Disk Space left the list; neither feature left the window.**
  Quick Look still opens on **Space** (`Key::Space` in the main view) and from
  the *Quick Look* button at the foot of the information panel; *Manage Disk
  Space Usage…* is still the first row of *Tools*. The list is a shortcut list,
  not the feature set — a row removed there is a row you no longer have to scroll
  past.
* **Rotate Image (CW)** and **Rotate Image (CCW)** took their place, and sit with
  the other picture tools — after *Resize Image*, before *Join Images (H)/(V)* —
  in the side panel's group and in *Tools* alike, because both lists are drawn
  from the same table.
* **The group still counts ten rows**, read from `ADDED_TOOLS.len()`: Duplicates,
  Find in Files, Bulk Rename, Compress, Resize Image, Rotate Image (CW), Rotate
  Image (CCW), Join Images (H), Join Images (V), Convert to MP3.

The turn itself is `app/src/imagerotate.rs`, built the way every picture tool
here is: the same formats (`imageresize::SUPPORTED`), the same Exif-upright
reading, the same writer (`imageresize::write_picture`) and the same
step-aside naming (`imageresize::step_aside`). Two rules are its own:

| rule | value |
| --- | --- |
| the turn | exactly a quarter: `DynamicImage::rotate90` clockwise, `rotate270` anti-clockwise, so no pixel is invented |
| the copy's name | `<stem>-rotated-cw.<ext>` / `<stem>-rotated-ccw.<ext>` beside the source, stepping aside to `(1)`; the two directions never share a base name, so turning one picture both ways leaves both copies |
| the format | the picture's own — PNG, JPEG, WebP, BMP, TIFF — at `imageresize::DEFAULT_QUALITY` (90) for JPEG |
| a sideways photograph | `apply_orientation` first, so the copy is what the viewer showed plus one quarter turn |
| the batch | every marked picture, one file each, in one press; no window to fill in, the first copy comes back selected, and the toast says how many were written and how many could not be |

Where it sits in the window:

| way in | row | acts on |
| --- | --- | --- |
| right-click, a picture marked | **Rotate Image (CW)** / **Rotate Image (CCW)** (below *Resize Image…*, above *Join Images*) | every picture in the selection |
| app menu | *Tools → Rotate Image (CW)* / *(CCW)*, greyed out with the reason in their tooltips when no picture is marked | the selection |
| side panel | *Added tools → Rotate Image (CW)* / *(CCW)* | the selection, with a toast when none is marked |

### What was verified

* `cargo build --release` succeeds; no new warnings from `imagerotate.rs`.
* `--selftest`: **185 of 185** checks pass, three of them new —
  *"a clockwise turn swaps the sides and runs the top edge down the right"*
  (40×80 → 80×40, six pixels read back against the source's own `(y, h−1−x)`),
  *"the anti-clockwise turn is the other way, and the two copies never collide"*
  (the `(w−1−y, x)` reading, and the clockwise copy turned half a turn equal to
  the anti-clockwise one), and *"a file that is not a picture is refused by name,
  and nothing is written"*.
* Photographed under `Xvfb :99` with a copy of the settings: *Tools* lists
  Manage Disk Space Usage…, Compress…, Extract…, Resize Image…, **Rotate Image
  (CW)**, **Rotate Image (CCW)**, Join Images (H), Join Images (V) — and no
  Quick Look row; the side panel's *Added tools (10)* heading opens on the ten
  rows above, Quick Look and Disk Space gone from it.


## A press on the empty space lets go of the marking (reported by the person)

*"If I click on an empty space it should de-select. It does not do this."* It was
true: the view's own background — `Id::new(("dir_background", pane.id))` in
`Pane::ui` — existed only for the *Create New* right-click menu, so a left press
that landed between the items did nothing at all and a marked file stayed marked.

`Pane::clear_selection` (`app/src/state.rs`) is the rule. **The press itself is the
evidence, not the background widget's `Response`.** The first cut used
`bg.clicked()`, and it was not robust: the rows' own widgets and the scroll area
sit above the background, so which of them egui hands a press to depends on the
view and on what is under the pointer — a press on the 2 px gap between two icon
cells reached the neighbouring cell, so the gap selected instead of letting go.
Now `Pane::ui` answers from the pointer:

* `Pane::view_area` is the scroll area's own viewport (`ScrollAreaOutput::inner_rect`,
  scroll bars excluded), recorded by each of the four views at the end of its draw —
  icon, compact, details and the picture wall. Everything drawn *before* the scroll
  area (the details header, the picture options bar, the gallery bar) is therefore
  outside it, and a press there is never a press on the view.
* `views::press_is_empty_space(pos, area, rows)` (`app/src/views.rs`) is the whole
  rule: inside that viewport, and on none of the rects the view recorded in
  `Pane::row_hits` — the same rects the drag-and-drop hit test uses, so a press the
  view treats as "on an item" for a drag is never a press that lets the marking go.
  A row's rect is grown by a pixel, because a press on a cell's own edge is a press
  on the cell.
* **A press that belongs to a menu or a window is never a press on the view**:
  `egui::Popup::is_any_open` and `Context::layer_id_at` both have to agree that
  nothing is on top. `layer_id_at` answers `None` for the window's own background
  layer (the panels are not egui areas), which is why `None` counts as clear — the
  first attempt compared it with `Some(ui.layer_id())`, never matched, and cleared
  nothing at all.
* **Every mark goes; the cursor and the anchor stay.** A press on empty space ends
  the *marking*, not the place the keyboard was walking from, so the arrow keys
  carry on from the row that was current.
* **An open inline rename closes with the marks** (`Pane::rename = None`), and a
  press on a row still keeps its own click, double click, Shift/Ctrl mark and drag.
* **All four views and both panes get it from one place**: the check sits once in
  `Pane::ui`, after the views have drawn and after `drop_tick`. The Trash gets it
  the same way, alongside its *Empty Trash* background menu.

`--selftest` holds it twice — *"a press on the view's empty space lets go of the
marking, and the cursor stays"* (two rows marked, both let go, the cursor unchanged,
a second press with nothing marked answering `false`) and *"a press on empty space
is told apart from a press on a row"* (above, below and beside the rows are empty;
on a row, on a row's corner, and outside the viewport are not).

Photographed under `Xvfb :97` with a copy of the settings, reading the status bar
back with `tesseract`:

| folder, view | press | status bar |
| --- | --- | --- |
| 3 files, details | first row (400, 130) | *1 file selected (6 B)* |
| 3 files, details | empty space (700, 700) | *3 files (18 B)* — let go |
| 3 files, icon grid | first tile (300, 200) | *1 file selected (6 B)* |
| 3 files, icon grid | empty space beside the grid (800, 200) | *3 files (18 B)* — let go |
| 4 pictures, picture wall | a card | *1 file selected (1.0 KiB)* |
| 20 files, details | the list fills the window, so (700, 700) is a row | selects that row — there is no empty space to press |

The negative case that matters most: a right-click on a marked file, then a press on
*Properties* in that menu, leaves the file marked (*1 file selected (6 B)*) — the
menu's own layer keeps the press from reaching the view's rule.

### The background menu is opened the same way (reported next)

*"Right clicking in an empty space does not always give the context menu."* The
same fault as the deselect, in the other direction: `bg.context_menu()` asks the
background *widget* whether it was right-clicked, and the rows and the scroll area
sit above it, so a right-click that landed on the 2 px gap between cells, on the
strip right of the last cell of a row, or anywhere the scroll area's own widget
covers, opened nothing.

The fix is one rule shared with the deselect: the pointer is the evidence.

* The background widget is still registered **before** the rows (`Id::new(("dir_background"/"trash_background", pane.id))`), so a row keeps its own presses and its own item menu.
* The menu is now shown **after** the views have drawn, from
  `egui::Popup::menu(&bg).at_pointer_fixed()` with the open state set explicitly:
  `SetOpenCommand::Bool(true)` when the secondary click landed on empty space by
  the same `press_is_empty_space` test, `Bool(false)` on a plain press on the
  background, and `None` otherwise so the popup's own memory keeps the state.
  `bg.secondary_clicked()` remains as the fallback for the case the test cannot see —
  a folder with nothing in it has no viewport to test against, and there the
  background widget is the only thing under the pointer anyway.
* Both menus keep their content: a folder's is the original's *Create New* menu, the
  Trash's is *Empty Trash* alone (`FUN_0018db20`).
* Marking is untouched by a right-click: the rule above only reacts to a *primary*
  press, so the folder menu opens *with* the file still marked (Cut/Copy enabled),
  which is what the original does.

Photographed under `Xvfb :97`: right-click on the 60 px strip right of the last icon
of a full 20-file grid opened *View / Sort By / Refresh / Cut / Copy / Paste / Create
New / Copy Location / Open in Terminal*; right-click on empty space in an empty
folder opened the same menu with Cut and Copy greyed; right-click below the rows of a
3-file details list opened it with a file already marked, and the status bar still
read *1 file selected (6 B)*. A left press outside the menu closes it and keeps the
marking (Dolphin's behaviour); the next press on empty space lets the marking go.


## This pass: Crop Image (asked for by the person)

The person's words: *"I'd like another tool in the list that will help me crop
images before I join them. This should be similar to the feature in the app
image processor (rust)"*. The reference is `~/personal-files/rust-projects/image-processor-rs`,
whose crop tab (`src/tab_crop.rs`) is a picture under a **frame dragged with the
mouse** — a handle on each corner and edge, the inside to move, a ratio lock —
with a read-out of what survives. This pass brings that shape into the
DolphinCraft *Added tools* list, one picture at a time.

### What the original has, before anything was written

Nothing. The same probe that found no *Resize Image*, *Join* or *Rotate* row in
`/usr/bin/dolphin` finds no *Crop* row either; the original hands picture work to
other programs. Everything below is this build's own choice, shaped after the
Image Processor tab.

### The rules the crop keeps, and why

| what | value | where it comes from |
| --- | --- | --- |
| fewest pictures | **1** — a crop acts on one picture; the row is greyed with the reason when none is marked | `imagecrop::Crop::new` |
| the frame | in the picture's **own pixels, upright** (the Exif note is applied first, as the other picture tools do) | `imagecrop::read_upright`, `CropBox` |
| grabbing it | a corner or an edge midpoint within **11 px**, the inside to **move**, nothing outside the frame | `imagecrop::grab_at`, `HANDLE_GRAB` |
| the limits | the frame stays inside the picture and never comes out under **8 px** on either side | `imagecrop::clamp`, `MIN_SIDE` |
| shape lock | **Free, Original, 1:1, 4:3, 3:2, 16:9**, or a **custom shape typed in** as `9:16`, `9/16` or a decimal like `0.5625` (width ÷ height, read on Enter or when the field is left, locked with *Lock*); held while dragging (from the frame's top-left) and the frame is refitted about its centre when the lock is chosen | `imagecrop::RATIOS`, `parse_ratio`, `Crop::ratio`, `lock_shape`, `refit_shape` |
| flat-border trim | whole rows and columns at the edge that are all near-black (**max channel ≤ 24**) or all near-white (**min channel ≥ 231**) are dropped; the picture **opens on that box** when it has one, `Reset` returns to the whole picture, `Trim borders` re-detects | `imagecrop::detect_borders`, `FLAT_TOLERANCE` |
| canvas | the picture fitted to a 528 px canvas, capped 400 px tall, the part outside the frame veiled, the frame stroked in the accent colour with eight handles | `panels::crop_dialog`, `imagecrop::fit_rect` / `frame_rect` |
| copy name | `<stem>-cropped.<ext>` beside the source, stepping aside to `<stem>-cropped (1).<ext>` | `imagecrop::output_path`, reusing `imageresize::step_aside` |
| formats | the picture's own: **PNG, JPEG, WebP, BMP, TIFF**, at the Resize Image JPEG quality (90) | `imageresize::write_picture` |
| several marked | the arrows step between them, each keeps its own frame, *Crop* writes the one on show and moves to the next | `imagecrop::Crop::step`, `crop_current` |

The flat-border rule is the one the request came out of. A joined picture came
back with black bars above and below its middle band because the **source**
`images (1).jpeg` carries 72 px of flat black at the top and bottom (its content
is 415×595 inside a 415×739 file) — the H join scaled the other two to the tallest
and drew that one at its own size, bars and all. The join was faithful; the file
was letterboxed. This tool is the fix at the source: it opens that picture with
the frame already at `0,72` of `415×595`, so the crop is one press.

### Where it sits in the window

| way in | row | acts on |
| --- | --- | --- |
| right-click, a picture marked | **Crop Image…** (below *Join Images (V)*, above *Convert to MP3*) | every picture in the selection, one at a time |
| app menu | *Tools → Crop Image…*, greyed out with the reason in its tooltip when no picture is marked | the selection |
| side panel | *Added tools → Crop Image* | the selection, with a toast when none is marked |

The *Added tools* group's heading now counts **eleven** rows, read from
`ADDED_TOOLS.len()`: Duplicates, Find in Files, Bulk Rename, Compress, Resize
Image, Crop Image, Rotate Image (CW), Rotate Image (CCW), Join Images (H), Join
Images (V), Convert to MP3.

### What was verified

* `cargo build --release` succeeds; no new warnings from `imagecrop.rs`.
* `cargo test --release imagecrop`: 9 unit checks pass (border trim, clamp
  floor, shape lock, the canvas mapping, grabbing a corner, dragging one edge,
  reading a typed ratio, the custom lock taking over).
* `--selftest`: **198 PASS, 0 FAIL**, the five crop ones reading

      PASS  the crop window opens a letterboxed picture on its content box  (30 px bars top and bottom, frame 300×140)
      PASS  a picture with no flat border keeps its whole frame, and Reset restores it
      PASS  the crop is written beside the source as -cropped and is the frame's own size  (300×140, bars gone, second copy steps aside)
      PASS  the crop refuses a frame that is the whole picture, and names a file it cannot crop  (whole-picture frame refused, notes.txt noted)
      PASS  a shape typed as 9:16 locks the frame to it, and a bad one is refused  (79×140, shape 0.564)

* The window photographed on the person's own letterboxed file, under
  `Xvfb :99`: `--screenshot crop.png --crop <copy of images (1).jpeg>` shows the
  Crop Image window reading `415 × 595 px · 0.25 MP · at 0, 72 of 415 × 739 ·
  flat borders trimmed`, the frame clear of both 72 px bars.


## This pass: a right-click marks the row it lands on (reported by the person)

The person's words: *"dolphincraft - there is a bug with cut and paste. I have a
tab Youtube open with one folder - I press cut, then jump to another tab in
Music and look for paste and it is not active"*.

The clipboard is one `state::Clipboard` on the `App` (`main.rs`), shared by every
tab, and `views::background_menu` / the item menu enable *Paste* on
`!clipboard.paths.is_empty()`. So the clipboard was simply never filled: the
item menu's *Cut* and *Copy* push `Request::Cut` / `Request::Copy`, which read
`Pane::selected_paths()` — the marking — and a **secondary click never marked
the row** (`handle_row_interaction` only reacted to `resp.clicked()`, a primary
press). Right-clicking an unmarked folder and choosing *Cut* therefore cut
nothing (or, worse, cut a stale marking elsewhere in the same pane), and *Paste*
stayed greyed in every tab.

The fix is one rule in `views::Pane::handle_row_interaction`, before any click
handling: `resp.secondary_clicked() && !self.sel.contains(&idx)` marks that row
(`select_single`), closes a name editor open on another row and resets the
click cycle. A row already in a marking keeps it, so a multi-selection's menu
still acts on the whole marking. The background menu's rule is untouched: a
right-click on empty space does not clear the marking.

`--selftest`: **199 PASS, 0 FAIL**; the new check drives a real secondary press
and release on the single folder row:

    PASS  right-clicking an unmarked row marks it, so the item menu's Cut has something to cut  (right-click marked Youtube)

(removing the rule makes that check fail with `right-click on the row left []
marked`).

### Follow-up: the folder left behind reloads too

The person's next words: *"ok worked just that switching back to the original
folder after paste still shows the old folder untile I press refresh"*.

`Request::Paste` reloaded only `self.pane_mut()` — the pane it pasted into. The
pane the items were cut *from* is normally in another tab, so its listing still
showed the moved folder until Refresh. On a cut, the paste now hands the
sources' parent folders to `main::reload_panes_showing(&mut self.tabs, &left)`,
which reloads every pane on every tab (both views) whose `current_dir()` is one
of those folders; panes on other folders are untouched, and a copy passes
nothing because it leaves its source as it was.

`--selftest`: **200 PASS, 0 FAIL**; the new check builds two tabs (Youtube,
Music), renames the folder out of Youtube as the paste does, runs the helper and
reads both listings back:

    PASS  a cut-paste reloads the folder it took the item from, on whichever tab shows it  (source tab reloaded (0 items), destination tab untouched (2 items))
