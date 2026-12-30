# DolphinCraft

A desktop file manager written in Rust with [egui](https://github.com/emilk/egui).
It rebuilds the everyday experience of the KDE file manager Dolphin — places
sidebar, tabs, breadcrumb path bar, icon and detail views, zoom, sorting,
drag and drop, the information panel — and adds a few tools of its own.

**Repo:** [github.com/mjb73/DolphinCraft](https://github.com/mjb73/DolphinCraft) (public)

## Download

Prebuilt binaries are on the [releases page](https://github.com/mjb73/DolphinCraft/releases),
each with a `.sha256`:

| platform | download | how |
| --- | --- | --- |
| Linux x86_64 / aarch64 | `dolphincraft-<version>-<arch>-linux.tar.gz` (and an identical `.zip`) | `install.sh` below, or unpack and run |
| Windows x86_64 | `dolphincraft-<version>-x86_64-windows.zip` | unzip anywhere, run `dolphincraft.exe` |

The Windows exe is self-contained (a static C runtime, so no Visual C++
redistributable) and needs no installer. It is not code-signed, so SmartScreen may
ask *More info* → *Run anyway* the first time. Settings live in
`%APPDATA%\dolphin-remake\config.json` and previews in
`%LOCALAPPDATA%\file-craft\thumbs`.

Everything the platform has a real answer for is the platform's own on Windows:
Delete uses the **Recycle Bin**, *Open* starts the registered program, *Open
Terminal* opens `cmd` in the folder, and the Places panel lists the drive letters
that exist. The parts Windows has no equivalent for say so rather than pretending:
no owner row in Properties (no uid), no executable bit, an empty Trash view (the
Recycle Bin is not a folder), and *Check for Updates…* offers the release page
instead of replacing a running exe.

```sh
curl -fsSL https://raw.githubusercontent.com/mjb73/DolphinCraft/main/install.sh | sh
```

`install.sh` needs no root: it unpacks the release into `~/.local/bin/dolphincraft`, writes
`~/.local/share/applications/dolphincraft.desktop` with an absolute path, and refreshes the
release. Set `PREFIX` to install elsewhere, or `DOLPHINCRAFT_VERSION=v0.1.11` to pin a
release.

The tarballs are built on Debian 12 on purpose, so the binary asks for glibc 2.35 — Debian 12,
Ubuntu 22.04+, Mint 21+, Fedora 36+ and newer. A Wayland or X11 session plus an OpenGL driver
(libglvnd + mesa) is all it needs at runtime.

## What it does

- **Places sidebar**: Home, Desktop, Documents, Downloads, Music, Pictures,
  Videos, Trash, plus removable drives and your own shortcuts. The list is split
  into **Standard** (the folders the original fixes) and **Custom** (everything
  you pinned, groups included), and each half folds with a click on its heading;
  **Devices** folds the same way.
  Shortcuts can be given a colour, renamed, reordered by dragging, and removed.
  **Shortcut groups** hold them: right-click the Shortcuts heading for *New
  Group…*, then drag shortcuts onto the group or use *Move to Group*. A group
  folds with a click and shows the same flag as the shortcuts it holds; removing
  it keeps them.
- **Tabs**, one per browsing session, in the window's own title row across the very
  top — the tab strip *is* the title bar, so there is one line where there used to be
  two: the window's name and its release (`DolphinCraft 0.1.11`) sit at its left end,
  before the first tab; drag the bar to move the window, double-click its empty
  space to maximize, and the
  minimize/maximize/close buttons sit at its right end (the toolbar below it belongs
  to the tab in front): **Ctrl+T** opens
  one on the folder you are looking at, **Ctrl+W** closes it, **Ctrl+Tab** and
  **Ctrl+Shift+Tab** walk them (Ctrl+Page Down / Page Up do the same), a
  double-click on the empty part of the strip opens one, and the **+** at its
  right end always does. Each tab keeps its own folder, sort, view and picture
  mode, so details in one and the picture wall in the next do not argue — and
  all of that comes back next session, in the order it was left. Right-clicking
  a tab offers *Close Tab*, *Close Other Tabs*, *Close Tabs to the Right*,
  *Duplicate Tab* and *Reopen Closed Tab*; hovering one shows the full path
  behind the elided name. The tab in front sits on a lighter plate than the strip
  behind it, so it reads as raised even before the blue line under it is noticed.
  Closing a tab is never final: *File → Recently Closed Tabs* lists the ten
  folders closed since the window opened, newest first, and
  **Ctrl+Shift+T** brings the last one straight back where it was.
- **The type, where it is needed**: the details view carries a *Type* column —
  *PhotoCraft Document*, *BLEND file*, *PDF document* — between the name and the
  size, and clicking its header sorts by it ascending or descending like the other
  columns; the cell and the sort read the same string, so they cannot disagree, and
  the column gives way on a window too narrow to hold it. On a document's icon the
  page itself carries the extension (*PCRAFT*, *VECTORCRAFT*, *BLEND*) in letters
  sized to the tile, so two documents made by two applications no longer wear the
  same blank page; a tile too small to read keeps the plain page.
- **Copy the address in one click**: a small copy button sits at the right end of
  the path bar, in the toolbar's bar and in each split view's own bar. One click
  puts the folder's full path on the desktop's clipboard and says *Location
  copied.* — the same thing the bar's right-click *Copy Location* does, without
  opening the menu, and the bar stays in breadcrumbs rather than turning into a
  field. The button's room is taken out of the bar before the breadcrumbs are
  laid out, so the current folder is never drawn under it.
- **Three view modes**: icons, details and compact (a column of names), each with
  its own zoom level and sort order. Compact sizes its columns from the longest
  name in the listing, so a name is not cut off at a fixed five-font-height cell —
  a short folder keeps its narrow columns, and only a name wider than the whole
  view has to elide. The measured ladder is 0–16 zoom steps (16–256 px);
  the icons and compact views continue the same ladder to level 25 = 400 px.
  **Every view keeps its own zoom** — icons, compact, details and the picture
  view — so switching to Details does not shrink the grid you sized for
  photographs, and the wall's thumbnail height (50–400 px) is a memory of its
  own, apart from the icon ladder. All four are written to the settings as you
  change them, so the next session opens with each view at the size you left it.
  The zoom keys, the −/+ buttons and **Ctrl+wheel** all act on the view on show —
  the wheel steps the picture wall's own 25 px size as readily as an icon ladder —
  and *View → Reset
  Zoom* (Ctrl+0) resets only that one.
- **The view follows what the folder holds** (`View From Contents`, on by default).
  Opening an address counts what is in it: more folders than other files draws the
  icon grid, more files than folders the details list, and a folder whose pictures
  outnumber both opens the picture view. Equal counts and an empty folder keep the
  icon grid. A view you pick by hand holds while you stay in that folder — a refresh
  (F5) does not replace it — and the next address is chosen afresh. The four zoom
  memories are untouched, so each view still comes up at the size you left it.
  The arrow keys walk the listing one row at a time, **Home** and **End** take
  the first and the last item, and **Page Down** / **Page Up** move one *page* —
  a screenful of whatever the view is showing, measured from the view itself, so
  a page of the picture wall is the pictures in the window and a page of details
  rows is the rows in it. The window moves with the cursor every time: by exactly
  its own height for a page, and to its top or its bottom for Home and End.
- **Folders say what is inside them**: in the icon view every folder carries its
  contents **on the folder itself** — the total size of everything below it, its
  file count and its sub-folder count (`3.3 MiB` / `3 files` / `2 folders`), or
  just **Empty** for a folder with nothing in it. The numbers are counted on
  background threads, so a folder holding a build tree or a photo library never
  holds the window; an answer is reused for the session and counted again when
  the folder changes. The three lines are left justified on the folder's own
  margin, set in the window's monospace font, and **sized in proportion to the
  folder** — 8 px on the default 64 px tile, and bigger as you zoom in, so every
  tile at one zoom carries the same size and a folder zoomed up carries words to
  match. A line too wide for the face elides rather than shrinking the type, a
  folder too small to read keeps its plain icon, and the whole sentence is
  repeated on hover. *Settings → Previews and sizes → Size and
  contents under folders* switches it off.
- **Video previews**: a video shows its **first frame** wherever a picture shows
  itself — the icon grid, the compact and details rows, and the picture wall —
  instead of a generic film icon. The frame is taken by `ffmpeg` (the one your
  machine already has for video) and scaled down to the tile before it is read,
  so a 4K film costs about as much as a photo. Without `ffmpeg` installed the
  item simply keeps its kind icon; thumbnails are cached the same way a
  picture's are, so a folder of films fills once and stays filled.
- **SVG previews**: an `.svg` or `.svgz` file draws **itself** — the vector is
  rasterised in-process by [resvg](https://github.com/linebender/resvg) (pure
  Rust, so no `librsvg` to install) at the size the tile is drawn at, which is
  what keeps a 24 px icon crisp when you zoom the view. That covers the icon
  grid, the compact and details rows, the picture wall and the picture viewer.
  The tile keeps the file's own shape — the size its root tag declares, or its
  `viewBox` — rather than the square a video gets. Nothing else changes: an SVG
  still opens in the picture viewer like any other picture, and a file over
  8 MiB is left as its kind icon rather than rasterised.
- **Picture controls in the file view**: above the icon grid of any folder that
  holds pictures, a one-row strip carries the thumbnail size slider (50–400 px
  in the picture wall, the same 16–400 px ladder here), plus switches for
  **Names**, **Dimensions**, **Rounded** corners and **Previews**. The same
  switches are in the app menu under *Pictures*.
- **Find in Files** (Ctrl+Shift+F): the find bar filters *names*; this window
  reads inside them. Three modes worded the way Dolphin words them — *File
  names*, *File names and contents*, *File contents* — with a *Case sensitive*
  switch and an *Include binary files* switch, one row per file carrying the
  line the phrase was written on, and **Show** / **Open** beside every row. It
  never follows links, leaves hidden folders out, skips anything over 4 MB, and
  its summary line says exactly what it passed over.
- **Picture wall**: a wall of picture cards from 50 to 400 px. Every thumbnail is
  cut to its picture's own shape and every row is packed at exactly the size on
  the slider — the last row too, so no row jumps out bigger than the rest — with
  the same 12 px gap between pictures instead of each reserving a square with a
  band of empty wall around it. Rounded corners, an optional size line under each
  name (width × height, aspect ratio, megapixels), drawn in the file name's own
  font, size and colour, and a switch to hide the file
  names. Enter it with the picture button in the toolbar. The wall holds the
  folder's pictures and nothing else: sub-folders and documents stay in the icon
  and list views, and the path bar above the wall is how you step into a
  sub-folder. A **Sub-folders** switch reaches into the folders below the one you
  are in — pictures only, every level down — so a library sorted into year or
  month folders reads as one wall; untick it to come back to this folder alone. Marking, Ctrl+A, Shift+click and the arrow keys follow the pictures
  on screen, so a hidden document can never be caught up in a selection.
  **Renaming works on the wall too**, and by the same four clicks the other views
  use — click to mark, click again for the name field, click to keep the name,
  click to let go — or F2, or right-click → *Rename…*. The field opens on the
  card's own caption with the part before the extension picked out, so typing a
  new name into `square.jpg` gives `sunset.jpg` and never a file with no
  extension at all.
- **Picture viewer and slideshow**: the viewer opens as a window of its own — a
  real top-level window, so it can be dragged to another monitor, resized and
  tiled by the window manager — and any number of pictures can be open at once,
  each in its own window, so two can be lined up side by side by hand. Opening
  a picture that is already on show brings that window to the front instead of
  duplicating it. The zoom read-out in the bar is the **real scale on screen** —
  the size drawn as a share of the picture's own pixels — so a fitted picture
  and a 2× upscale of it lined up the same size read different percentages
  (half, for the upscale), and resizing a window updates the figure. The **+**
  and **−** buttons (and keys) move that real scale by **one percentage point**
  per click — 50 % to 51 %, not a 25 % leap — so a specific value is easy to
  reach; the wheel still makes the bigger jumps. The percentage is in real
  screen pixels, not scaled window points: on a display set to 200 % a picture
  drawn at one point per source pixel is twice its own size on screen and reads
  **100 %** only when each picture pixel is one screen pixel. Key **1** jumps
  straight to that 100 % (actual size); **0** still fits it to the window. When the
  window is made narrow (under 760 px) the bar wraps onto a second line — the
  file name and counter keep the first, the buttons move below — instead of the
  information overlapping. In that two-row state each row is centred in the
  window: the name row, the controls row, and the bottom Previous / Next and
  dimensions row. Open a
  picture and page through the folder,
  zoom, and read the generation prompt, negative prompt, steps, sampler, CFG
  scale, seed, size, model and denoising strength straight out of the file
  (PNG text chunk or JPEG comment). The prompt can be selected with the mouse —
  a drag that reaches the edge of its box keeps scrolling and keeps selecting,
  so a long prompt can be copied whole; the wheel scrolls it without losing the
  selection, Shift+click extends, Ctrl+A and Ctrl+C work, and the right-click
  menu offers Select all and Copy selection. The whole block folds away behind
  its own title row — one click, or **P** in the viewer — leaving a single line
  instead of the full recipe, and it remembers which way you left it. The
  viewer's details panel lays the recipe out in three parts — the settings as a
  two-column card (labels and values, a hairline between rows, a long model name
  wrapping rather than being cut), then the prompt, then the negative prompt —
  inside one scroll bar, so the end of a long prompt is reached by scrolling the
  panel rather than by hunting a second scroll box. **Ctrl and the wheel** over
  the panel scales its words from 80 % to 240 % and widens the panel with them;
  the size is kept between runs. The
  details panel itself starts **closed**: the picture comes up clean, and the
  info button in the bar, **I**, or **P** opens it when you want it. The
  slideshow fills the screen,
  moves on every 1.5 seconds to start (a number you can change while it plays)
  and cross-fades over 300 ms; the fade can be switched off. Paging works the way
  it does in every viewer: the arrows step and wrap, **Page Down** and **Page Up**
  step one picture (in the viewer a picture *is* the page), and **Home** and
  **End** take the first and the last picture of the folder.
- **Compare two pictures** side by side, split or overlaid, with synced zoom.
  Each picture zooms where the mouse is pointing and can be dragged to its edges
  but never out of its half; **Sync** locks the two together (Split and Overlay
  are always locked), and the read-out shows one percentage, or two once they are
  separate.
- **Sorting** by name, size, type or date, with folders-first and reverse options.
- **Split view** for two folders side by side, with the information panel
  showing size, type, date and a preview for the current selection. The window
  always starts as one view; **F3** (or the menu switch) splits it, and the
  next start is one view again.
- **Search** inside the current folder, with the results in place of the list.
  *In subfolders* looks through everything below as well, and while it does the
  details view gains a **Path** column between the name and the size, so results
  from different folders can be told apart — the folder is written relative to
  the one you searched, and a file sitting in that folder itself shows a dash.
- **Added tools**
  - The sidebar keeps them in one **Added tools** group at the bottom of the
    panel, folded until you click its heading; the heading counts the rows so you
    can see what is inside without opening it, and it remembers being opened.
  - **Find Duplicates** — groups identical files by content hash.
  - **Bulk Rename** — renames many files at once from a pattern.
  - **Quick Look** — a fast preview window for a single file: press **Space** on
    it, or use the *Quick Look* button in the information panel. It is not a row
    in the group.
  - **Open Terminal Here** — a shell in the folder you are looking at.
  - **Manage Disk Space Usage** (*Tools → Manage Disk Space Usage…*, not a row in
    the group) — adds up everything below the folder and lists
    what takes the room, largest first, with a *Free Up Disk Space* shortlist of
    the biggest files and a **Show** button for each. The original hands this
    question to Filelight and offers to install it; this window answers it
    itself, so nothing has to be installed. Hidden files count, a symbolic link
    is never followed, and a folder you cannot read is reported instead of being
    quietly left out.
  - **Compress…** — marks items (or the folder on show) and turns them into one
    ZIP in the folder they came from, with the name filled in and editable
    first. It writes `photos.zip` for one folder, `Archive.zip` for several
    items, and steps aside to `photos (1).zip` rather than overwrite anything.
  - **Extract…** — unpacks a ZIP or a tar archive into a folder named after the
    file (or into this folder, if you untick *Into a folder of its own*) and
    takes you there afterwards. Both archive tools use the `zip`, `unzip` and
    `tar` programs your computer already has, and say so plainly when one is
    missing.
  - **Resize Image…** — right-click one picture, or a whole selection of them,
    and give a size in **megapixels** (1, 2, 4, 8, 12, 24 with one click, or any
    number typed in). The width and the height are scaled by the same factor, so
    each picture keeps its own shape; the window shows the size it will come out
    at while you type. A copy is written beside the original as
    `name-2MP.jpg` (stepping aside to `name-2MP (1).jpg` rather than overwriting
    anything), or the picture itself is replaced if you tick that box. PNG, JPEG,
    WebP, BMP and TIFF are written; JPEG gets a quality slider. It works from the
    right-click menu, from *Tools → Resize Image…*, and from the side panel's
    *Added tools* group.
  - **Crop Image…** — mark one picture (or a selection) and pick *Crop Image…*
    from the right-click menu, *Tools →*, or the side panel's *Added tools*
    group. The window puts the picture under a **crop frame** you drag with the
    mouse: a handle on each corner and each edge, and the inside to move it.
    **Shape** locks the frame to Free, Original, 1:1, 4:3, 3:2 or 16:9 while you
    drag, and **Custom shape** takes a ratio you type — `9:16`, `3:2`, `2.39:1`,
    or a decimal like `0.5625` — locked with *Lock* or by pressing Enter. A picture with **flat borders** — a screenshot with black bars, a
    video still with a pillarbox — **opens with the frame already on its
    content**, and *Trim borders* / *Reset* put it back on that box or on the
    whole picture. The line under the picture says how big the crop is in pixels
    and megapixels and where the frame sits. *Crop* writes the result beside the
    source as `name-cropped.jpg` (stepping aside to `name-cropped (1).jpg`), in
    the picture's own format, with the phone-photo rotation applied first. Mark
    several pictures and the arrows step between them, each keeping its own
    frame, *Crop* moving on to the next.
  - **Rotate Image (CW)** and **Rotate Image (CCW)** — mark one picture, or a
    whole selection, and pick either row (right click, *Tools →*, or the side
    panel's *Added tools* group) to turn them a **quarter turn**, clockwise or
    anti-clockwise. Each copy is written beside its own source as
    `name-rotated-cw.jpg` / `name-rotated-ccw.jpg` (stepping aside to
    `name-rotated-cw (1).jpg` rather than overwriting anything), in the picture's
    own format — PNG, JPEG, WebP, BMP or TIFF. The two directions name their
    copies differently, so turning one picture both ways leaves both copies side
    by side. A sideways phone photograph is turned upright first, so the copy is
    what you saw plus one quarter turn. There is no window to fill in: the row
    does the work and the copies appear in the folder, the first one selected.
  - **Convert to MP3…** — right-click a set of **m4a** files (m4b, aac, wav,
    FLAC, Ogg, Opus and WMA too) and each one is written out as an MP3 beside
    itself, at 128, 192, 256 or 320 kbps. The tags are copied over, a cover
    picture or video track is dropped, and the original file is left exactly
    where it is: a name already taken steps aside to `song (1).mp3` rather than
    overwriting anything. The encoding is done by `ffmpeg`, which your computer
    already has for video previews; without it the window says so instead of
    failing quietly. It works from *Tools → Convert to MP3…* and from the side
    panel's *Added tools* group.
  - **Join Images (H)** and **Join Images (V)** — mark two or more pictures and
    pick either row (right click, *Tools →*, or the side panel's *Added tools*
    group) and they are written as one new file beside the first one, in the
    order the rows are shown: **(H)** lays them side by side, left to right,
    **(V)** stacks them one above the other. `a.png` + `b.png` →
    `a-joined.png` (H) or `a-joined-v.png` (V), stepping aside to `a-joined (1).png`
    rather than overwriting anything, so a row of pictures and a stack of the
    same ones can sit in one folder. **Every picture is brought to the join
    before it goes in**: for (H) each one is scaled so its height is the tallest
    picture's height, for (V) so its width is the widest picture's width, always
    keeping its own shape — a small photograph beside a large one is fitted to
    it rather than left in a white trough, and the band comes out edge to edge.
    The copy takes the first picture's format (PNG, JPEG, WebP, BMP or TIFF).
    There is no window
    to fill in: the row does the work and the new file appears selected in the
    folder.
  - **Copy, cut and paste work outside the window** — a copy marks the files on
    the system clipboard as well as in here, in the forms a desktop program reads
    (`text/uri-list`, `text/plain`, and `x-special/gnome-copied-files`, which
    carries the cut), so what you copy here pastes into another program and what
    you copy there pastes here. This is the route into a **Wayland-native** window
    such as a browser: an X11 drag (below) reaches other X11 windows only, because
    the compositor bridges a drag in one direction and a clipboard in both.
  - **Drag and drop, both ways** — a file or a picture dragged out of the window
    is handed to whatever X11 program takes it (a chat window, a browser, an image
    editor, another file manager): the drop carries the usual `text/uri-list`,
    so the other program gets the file itself, not a copy of its contents. A
    selection goes in one drag, and a long list — hundreds of pictures — is
    transferred in chunks rather than cut short. Dragging *into* the window
    copies the files into the folder on screen: a wash names that folder while
    the drag is held over it, a name already taken steps aside, and nothing is
    ever overwritten. An item can also be dragged **onto a folder in the same
    view**: a small tile of the item follows the pointer so the carry is always
    visible, the folder is ringed while the drag is held over it, letting go
    moves the items into it (hold **Ctrl** to copy), and letting go anywhere
    else — or pressing Escape — leaves them where they are. On a Wayland session
    the window opens as an X11 one so the drags can reach the desktop
    (`DOLPHINCRAFT_BACKEND=wayland` keeps the compositor's own path at the cost
    of them).
- **Copy to Other View / Move to Other View** (**Shift+F5** / **Shift+F6**), and
    **Copy To… / Move To…** from the right-click menu: the marked items go into the
    view beside this one, or into a folder picked in a small window with a field to
    narrow the list. Both refuse in the original's own words — nothing marked, the
    other view already holding them, a folder that cannot be written, a move out of
    a folder that cannot be written — and neither ever overwrites: a name already
    taken steps aside to `name (1)`.
- **Cut, Copy and Paste** (`Ctrl+X` / `Ctrl+C` / `Ctrl+V`, or the rows in the
  right-click menu): right-clicking a row that is not marked marks it first, as
  Explorer and Dolphin do, so the menu acts on the row under the pointer; the
  clipboard is shared by every tab, so a folder cut in one tab can be pasted in
  any other, and a cut paste clears it. The folder a cut took its items from is
  reloaded at once on whichever tab shows it, so switching back never shows the
  moved item in its old place.
- **Open With**, the way the original does it: right-click a file and the first
  row opens it in the program your desktop already prefers, *Open With ▸* lists
  the other programs that claim that kind of file, and **Other Application…**
  opens a chooser with every installed program — the ones for that type first,
  the rest by name, a text field to narrow them. Ticking *Remember this choice
  for all files of type…* writes that preference into your desktop's own
  `mimeapps.list`, so the first row changes here and in every other program. A
  file whose name says nothing (a `Makefile`, a `Cargo.lock`) is read, so editors
  are offered for it instead of nothing.
- **The desktop's file manager**, on `org.freedesktop.FileManager1`: another
  program's *Show in folder* — a finished download, a mounted device — opens
  DolphinCraft with the file marked in its folder, *Show item properties* opens
  it with the Properties window up, and a request that arrives with no window
  open starts one. `DesktopName` answers `DolphinCraft`. This is the service
  Plasma's Dolphin daemon answered before, so nothing has to be set for it: the
  window claims the name when it starts.
- **The system's file dialog**, asked for on purpose: `dolphincraft --pick open`
  (or `--pick save`) is this window as an *Open* / *Save* dialog — the places,
  the views, the find bar and the type-ahead, with a footer carrying the
  question, the type filter, the save field and Cancel / Open. It prints what was
  chosen, one path per line, and leaves; `--folder` asks for a folder instead,
  `--multi` allows several, `--filter "Images:*.png;*.jpg"` repeats for each row,
  `--name` fills the save field and `--title` says what is being asked. With the
  small backend in `packaging/portal/` the desktop's own file dialogs are
  answered by it: every program that asks `xdg-desktop-portal` for a file — a
  Flatpak or Snap always, a GTK, Electron or Firefox program when it has been
  told to use the portal — gets this window instead of plasma's, while
  everything else (secrets, settings, notifications) stays on the desktop's own
  backends. See *Making it the file dialog* below.
- **Network group** in the sidebar, where the original's *Remote* group is: it
  lists the network folders this computer already has — SMB, NFS and SSH shares in
  the mount table, and shares opened through the desktop's own file choosers —
  each named after its share. Nothing is mounted from here; with none mounted it
  says *No shared folders found*, and the heading folds away. A computer with no
  shares at all can take the group off the panel altogether: the app menu's
  **View** group carries *Show Network Shared Folders*, so the heading and its rows
  leave together, and the same switch brings them back.
- **Light mode**, from the app menu's **View** group: *Light Mode* switches the
  whole window — view, panel, toolbar, dialogs, icons, text — from the dark
  palette to a light one, and back. Each colour role carries its own light value
  beside its dark one, so the light window is designed rather than flipped: paper
  at #fbfcfd with panel and toolbar steps you can see, a hairline that survives,
  a window frame darker than what it holds, an accent that still reads on white,
  a filled button that stays a button, and a selection band that stays a band
  under white text. `--selftest` holds both modes to the same contrast targets.
  Under *Light Mode* the menu carries a **Shading** slider: it deepens the steps
  between the light window's surfaces — the shortcuts panel and everything drawn
  on it (its headings, rows, hover, the selected row and its keycaps), the toolbar,
  the hovered row, the column header, the hairlines and the window edge — so they
  stay visible on a display that does not show subtle tones. The file view is the
  anchor and does not move; everything below it is pulled further away, up to three
  times its designed step at 100 % (the panel goes from 13 levels below the view to
  39), and the sizes, dates and counts darken with the surfaces they sit on so they
  keep their contrast. 0 % is the designed palette exactly.
  Your choice is remembered; a window that has never been switched stays dark,
  which is how it has always looked.
- **Two recent groups in the sidebar**, under your shortcuts: **Recent Files**
  lists what you have actually opened lately, newest visit first, read from the
  desktop's own recently-used list — a row opens the file, its menu can show it
  in its folder or copy its path, and files that have since been moved or deleted
  are left out rather than offered as dead rows. **Recent Locations** remembers
  the six folders you have walked into this window, newest first, so the way back
  to a deep folder is one click; either heading folds away when you don't need it.
- ***Check for Updates…*** in the app menu, above *About*, asks GitHub whether a
  newer release exists — only when you pick it; nothing looks for one on its own,
  and while a check or an install runs the row says so and does nothing. A newer
  release opens a window with its notes and the version you have, and *Install and
  Restart* downloads the tarball, checks it against the release's sha256 before
  anything is replaced, puts the new build in place and starts it with the same
  folder and flags — the window comes back on the new version in a second. A
  download that does not match its checksum is refused and the build you have is
  left alone. *About* now says it dials out, because it does.
- ***About DolphinCraft*** sits pinned at the bottom of the app menu, with the
  release number in its right-hand column, and opens a small window carrying the
  name, the version, the tag the build was cut from and the licence. Escape or
  *Close* dismisses it.
- Copy, cut, paste, rename, move to trash, delete, new folder, and file
  properties, all with the shortcuts you already know from Dolphin. One plain
  click per step on the same item: the first marks it, the second opens its name
  in place with the text selected, the third closes the edit and keeps what was
  typed, the fourth lets the marking go — and the fifth starts again. A double
  click still opens the file or folder.
- **Create New, on the folder itself**: right-click the empty space in the view
  — or anywhere in a folder that has nothing in it yet — and the menu offers
  *Create New → Folder* and *Create New → Text File*. Neither asks anything: the
  folder or the empty text file appears at once in the folder on show and its
  name opens for editing in place, already selected, so typing replaces it and
  Enter keeps it (Escape keeps the suggestion). A second one takes the next free
  name (`New Folder`, `New Folder (1)`) instead of refusing. F10 makes a folder
  the same way, and the app menu's *New* group carries both kinds.
- **Documents from the applications on this computer**: every installed
  application that keeps a document type of its own is offered under
  *Document Types* in the app menu's *New* group — its `.desktop` entry names the
  format and its MIME package describes it, so ticking PhotoCraft puts
  *PhotoCraft Document* under *New → New Document*; the count on the row says how
  many are on. That creation list is a submenu rather than rows in *New*, so the
  menu stays the same height however many types are ticked. Nothing in the list
  is written down here, so it is whatever the computer has: the same rows
  appear on another machine with the same applications installed, and an
  application this build has never heard of appears when its own package names
  its format. The file is a real document, not an empty file wearing the
  extension: the format's own application is asked to start it through the CLI
  that ships beside it — `<name>-cli` on the PATH when the application came from
  a package, inside the sandbox when it came from the flatpak store — and
  VectorCraft's JSON is written directly. A type whose application has no such
  command still gets its tick and its row, and the toast says the file it made
  is empty.
- **The window comes back where you can reach it**: a size saved on a bigger
  screen (or at a different scale) is corrected on the first frame, so the
  toolbar — and *Menu* on it — is never left outside the desktop; a window that
  is already usable on either of two screens is left exactly where it is, and
  *Maximize* or a double click on the header is the window manager's to answer.
- **A menu that fits**: everything that is a setting rather than an action now
  lives under *Settings* — *Appearance* (light mode and its shading), *Panels*,
  *Previews and sizes*, *Starting*, *Deleting* — so the menu opens on *New*,
  *Tools*, *View*, *Settings* and *Sort by* instead of a list as tall as
  the window.
- **Deleting asks nothing first** (as you asked): mark the pictures — or any
  files — and press Delete; they are in the Trash before you let go of the key.
  Shift+Delete removes them for good the same way. What replaces the question is
  a way back: the toast at the bottom offers **Undo** for eight seconds, and
  **Ctrl+Z** or the app menu's *Undo Move to Trash* still brings the items back
  afterwards. If you ever want the question back, all three of Dolphin's
  confirmation switches live in the app menu under *Deleting*.
- **Emptying the Trash** is one right-click away from anywhere: the Places
  panel's **Trash** row carries *Empty Trash*, the Trash view's own background
  carries it as its single row, and a right-click on an item in the Trash offers
  it beside *Restore* and *Delete Permanently*. It is greyed out while the Trash
  is empty, and the question it asks counts what is actually on the disk.

## Running it

You need a Rust toolchain (`rustup` from <https://rustup.rs>) and a Linux
desktop session with either X11 or Wayland.

```
cargo run --release
```

To build a standalone binary and put it on your application menu:

```
cargo build --release
```

then copy `dolphincraft.desktop.example` to `~/.local/share/applications/dolphincraft.desktop`
and change the two paths in it to where `target/release/dolphincraft` ended up on
your machine. `start.sh` does the same thing in one step:

```
./start.sh          # builds if needed, then launches the app
```

Options:

```
--screenshot <file.png>   draw a few frames, save a picture of the window and exit
--dir <path>              start in a folder instead of the remembered one
--view icons|compact|details   start in a given view
--zoom <0-16>             start at a given zoom level
--pictures               start in the picture wall
--thumbs <50-400>        start the wall at a given thumbnail size
--dims                   start the wall with the size line showing
--viewer <picture>       open a picture in the viewing window
--details                open the viewer's details panel at once (it starts closed)
--play                   start the viewer's slideshow
--compare side|split|overlay   open the comparison beside the viewer
--keep-settings           use the saved layout instead of factory settings
--find <text>             open the find bar with these words already narrowing the list
--deep                   with --find, look through every folder below as well
--menu                    open the app's own menu (used to photograph it)
--open-with <file>        open the Open With chooser on that file at once
                          (used to photograph it)
--trash-demo <folder>     move that folder's contents to the Trash once, so the
                          Undo toast can be photographed; nothing is deleted for good
--space                   open the disk-usage window at once
--compress                open the archive window on the folder at once
--extract <archive>       open the unpack window on that archive at once
--resize <picture>        open the Resize Image window on that picture at once
                          (used to photograph it)
--crop <picture>          open the Crop Image window on that picture at once
                          (used to photograph it)
--convert-mp3 <file>      open the Convert to MP3 window on that audio file at
                          once (used to photograph it)
--drag-out <file>...       hand those files to another program as a drag, for
                          checking the hand-over without a mouse
--pick open|save          be a file dialog: choose a file (or save one), print the
                          answer on stdout, one path per line, and exit 0; exit 1
                          when the dialog is put away
--folder                  with --pick, the answer is a folder
--multi                   with --pick, more than one file may be answered
--title <text>            with --pick, the words in the dialog's footer
--name <text>             with --pick save, the name the field starts with
--filter "Label:*.png;*.jpg"  with --pick, one filter row (repeatable)
--size <WxH>              open the window at a given size
--light                   open in the light palette for this run, without changing
                          the saved setting
--selftest                run the built-in checks and exit
```

## Making it the file dialog

`packaging/portal/` holds the small backend that answers the desktop portal's
file chooser with this window. Nothing there needs root:

```
cargo build --release
sh packaging/portal/install-portal.sh                  # or: … /path/to/dolphincraft
sh packaging/portal/install-portal.sh --uninstall      # put it back as it was
```

It installs the backend under `~/.local/share/dolphincraft/`, registers its
D-Bus name, and writes `~/.config/xdg-desktop-portal/portals.conf` with exactly
one line changed — `org.freedesktop.impl.portal.FileChooser=dolphincraft` — so
secrets, settings and notifications keep the backends the desktop gave them.
The desktop's own `portals.conf` is kept beside it as
`portals.conf.dolphincraft-backup` and restored by `--uninstall`. Then it
restarts `xdg-desktop-portal` and reloads the session bus, because a service
file written while the bus is running is not noticed until it is told.

Which programs this reaches: Flatpak and Snap applications always (their
dialogs can only come through the portal); GTK, Electron and Firefox programs
when they have been told to use it (`GTK_USE_PORTAL=1`,
`widget.use-xdg-desktop-portal.file-picker=1`, `--enable-features=…Portal`).
KDE and Qt programs draw their own dialog from KIO inside their own process and
never ask the portal, so they keep it — replacing that would mean forking KIO.

## Where the numbers come from

`MECHANICS.md` is the measurement sheet: the zoom ladder, view defaults, layout
margins, status-bar wording and other constants, each with the function address
it was read from in the original program. `mechanics.json` repeats the same
values as data for the build checks. Where something could not be measured it is
marked as estimated, and the reason is written next to it.

## Project layout

| file | what lives there |
| --- | --- |
| `src/main.rs` | the window, the keyboard handling, the main view and the entry point |
| `src/state.rs` | what survives a restart: tabs, folders, view settings, shortcuts |
| `src/views.rs` | drawing the file views (icons, details, columns) |
| `src/theme.rs` | colours, icons drawn in code, fonts |
| `src/panels.rs` | sidebar, information panel, menus, Quick Look, Bulk Rename, duplicates |
| `src/imageresize.rs` | the Resize Image window's engine: megapixels in, same shape out |
| `src/imagecrop.rs` | the Crop Image window: the frame on the picture, flat-border trimming, the crop itself |
| `src/imagejoin.rs` | the Join Images engine: marked pictures side by side or stacked, one new file |
| `src/imagerotate.rs` | the Rotate Image engine: marked pictures a quarter turn either way, one new file each |
| `src/dragout.rs` | the drag out of the window: XDND spoken to the X server directly |
| `src/search.rs` | searching a folder and filtering the results |
| `src/fsutil.rs` | file operations, sizes, dates, thumbnails, trash |
| `src/config.rs` | reading and writing the settings file |
| `src/selftest.rs` | the app's own checks (`--selftest`) |

## Backup

**Last backup:** 2026-12-30 09:33 (hourly) · 2026-12-12 14:15 (GitHub)

- Mirrored off-machine hourly by Backup Sync to `mjb_server@oldmacmini:/home/mjb_server/backups/craft-anything/dolphin/app/` — Rust `target/`, `node_modules/`, `.git`, caches and logs excluded, so the copy is the source alone
- Source tree `~/Documents/Craft Anything/dolphin/app`
- Code is also in the GitHub repo `mjb73/DolphinCraft`, last pushed 2026-12-12 14:15

Compare mode keeps the two pictures clean: the names of the pair are shown in the
bottom bar (`A ↔ B`), never floating over the photographs, in Side, Split and
Overlay alike.
