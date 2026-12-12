DolphinCraft — a desktop file manager in Rust and egui, rebuilt from Dolphin with a few tools of its own.

## What's new in 0.1.9

* **It runs on Windows.** The same window, the same four views, the same tools:
  `dolphincraft-0.1.9-x86_64-windows.zip` holds one self-contained
  `dolphincraft.exe` — no installer, no Visual C++ redistributable, nothing
  written beside it. Unzip and run. Everything the platform has a real answer for
  answers with the platform's own: Delete goes to the **Recycle Bin**, *Open*
  uses the file's registered program, *Open Terminal* opens `cmd` in the folder,
  and the free-space line and the Places panel read the drive letters that are
  there. What Windows has no equivalent for says so rather than pretending: a
  file has no owner row in Properties, there is no executable bit, the
  freedesktop Trash view stays empty because the Recycle Bin is not a folder,
  and *Check for Updates…* offers the release page instead of replacing a running
  exe (Windows holds the file the program is running from).
* **Every platform difference now lives in one module**, `src/platform.rs`:
  permission bits, owner names, free space, the mount table, symbolic links, the
  Trash and the three "start something else" verbs. Nothing else in the tree asks
  which OS it is on, which is what let the Windows build happen in one pass and
  keeps the Linux build identical.
* **An SVG shows a preview of itself.** `.svg` and `.svgz` files used to draw
  their kind icon: an SVG is text, not pixels, and the `image` crate has no
  decoder for it. The vector is now rasterised in-process by `resvg` (pure Rust,
  so there is no `librsvg` to install) at the size the tile is drawn at, which is
  what keeps a 24 px icon crisp when you zoom the view. That covers the icon
  grid, the compact and details rows, the picture wall and the picture viewer;
  the tile keeps the file's own shape, read from its `width`/`height` or its
  `viewBox`, instead of the square a video gets. A file over 8 MiB keeps its kind
  icon.
* **Folders say what is inside them.** In the icon view every folder carries its
  contents on the folder itself — the total size below it, its file count and its
  sub-folder count — written on the folder's face and sized in proportion to the
  tile, so the words grow with the zoom. *Settings → Previews and sizes → Size and
  contents under folders* switches it off.
* **The system clipboard, both ways.** Copy and Cut in this window can be pasted
  in another program and a copy made there can be pasted here — the route that
  works into a Wayland-native window, where an X11 drag cannot land. An item can
  also be dragged onto a folder **in the same view**, with a small tile carrying
  the item under the pointer.
* **Two more tools.** *Join Images (H)* and *Join Images (V)* lay the marked
  pictures side by side or one above the other, every picture resampled to the
  join's common side so the seams line up. *Convert to MP3…* turns the marked
  m4a/m4b/aac/wav files into MP3s beside them, written to a `.part` file and
  renamed only when ffmpeg has finished.
* **Emptying the Trash is one right-click away** from anywhere: the Places panel's
  *Trash* row and the Trash view's own empty space both carry it, and the question
  says how many items are in there.
* **The Places panel splits its shortcuts into two foldable halves** — *Standard*
  (the folders the original fixes) and *Custom* (everything pinned) — so a long
  list stops burying what is below it. *Devices* folds the same way.
* **About** names the release this build came from — 0.1.9 — and says it dials out
  only for *Check for Updates…*, when asked.
* 180 built-in checks (`dolphincraft --selftest`), all passing — the new ones cover
  SVG rasterising and its shape, the folder-face figures, the join directions and
  the MP3 conversion plan.

**Linux** — `install.sh` (no root), or the tarball for your architecture.
```sh
curl -fsSL https://raw.githubusercontent.com/mjb73/DolphinCraft/main/install.sh | sh
```
It installs `dolphincraft` to `~/.local/bin`, writes the menu entry, and refreshes the launcher.
The menu's *Check for Updates…* does the same job without the shell command.

**Archives** — `dolphincraft-0.1.9-x86_64-linux.tar.gz` (or `aarch64` for ARM) and an identical
`.zip`, each with a `.sha256`:

```sh
tar xzf dolphincraft-0.1.9-x86_64-linux.tar.gz
./dolphincraft-0.1.9-x86_64-linux/dolphincraft
```

The tarballs are built on Debian 12, so they ask for glibc 2.35 — Ubuntu 22.04+,
Mint 21+, Fedora 36+ and anything newer. A Wayland or X11 session and an OpenGL driver
(libglvnd + mesa) are the only runtime requirements.

**Windows** — `dolphincraft-0.1.9-x86_64-windows.zip`, with a `.sha256`. Unzip it
anywhere and run `dolphincraft.exe`; there is no installer and nothing to register.
The exe is built with a static C runtime, so no Visual C++ redistributable is
needed. It is not code-signed, so SmartScreen may say *Windows protected your PC*:
choose *More info* → *Run anyway*. Settings live in
`%APPDATA%\dolphin-remake\config.json`.

Build it yourself if you prefer: `cargo build --release` on Linux (needs a Rust
toolchain from https://rustup.rs and `libxkbcommon-dev libwayland-dev
libgl1-mesa-dev`), or `cargo build --release` on Windows with the MSVC toolchain
and `RUSTFLAGS=-C target-feature=+crt-static` for a self-contained exe.

Every file you see stays on your machine. The only request DolphinCraft ever makes is the
update check, and only when *Check for Updates…* is picked.
