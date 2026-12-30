DolphinCraft — a desktop file manager in Rust and egui, rebuilt from Dolphin with a few tools of its own.

## What's new in 0.1.11

* **The picture viewer opens in a window of its own.** It is a real top-level
  window with the window manager's own frame, so it can be dragged to another
  monitor, resized and tiled beside another window like any other window. Its
  title bar names the picture on screen, and paging renames it too.
* **Several pictures open at once, one window each.** Open a second picture and
  it comes up in a second window, stepped down and right from the first so it
  does not land on top of it; drag the windows where you want them and line them
  up side by side by hand. Opening a picture that is already on show brings that
  window to the front instead of opening a duplicate. Each window keeps its own
  zoom, pan, comparison and slideshow; Esc or the window's close button closes
  just that window, and the keyboard goes to whichever viewer window has focus —
  the file manager keeps its own shortcuts while viewers are open.
* **A window you place stays placed**: its position and size are handed to the
  window manager once, when it opens, and are not forced again.
* **About** names the release this build came from — 0.1.11 — and says it dials
  out only for *Check for Updates…*, when asked.
* Built-in checks (`dolphincraft --selftest`), all passing — the new one holds
  the contents rule's truth table, drives a real pane through a photograph
  folder, a document folder and a folder-only folder, and asserts both zoom
  ladders and the wall's thumbnail size are untouched by the pick.

**Linux** — `install.sh` (no root), or the tarball for your architecture.
```sh
curl -fsSL https://raw.githubusercontent.com/mjb73/DolphinCraft/main/install.sh | sh
```
It installs `dolphincraft` to `~/.local/bin`, writes the menu entry, and refreshes the launcher.
The menu's *Check for Updates…* does the same job without the shell command.

**Archives** — `dolphincraft-0.1.11-x86_64-linux.tar.gz` (or `aarch64` for ARM) and an identical
`.zip`, each with a `.sha256`:

```sh
tar xzf dolphincraft-0.1.11-x86_64-linux.tar.gz
./dolphincraft-0.1.11-x86_64-linux/dolphincraft
```

The tarballs are built on Debian 12, so they ask for glibc 2.35 — Ubuntu 22.04+,
Mint 21+, Fedora 36+ and anything newer. A Wayland or X11 session and an OpenGL driver
(libglvnd + mesa) are the only runtime requirements.

**Windows** — `dolphincraft-0.1.11-x86_64-windows.zip`, with a `.sha256`. Unzip it
anywhere and run `dolphincraft.exe`; there is no installer and nothing to register.
The exe is built with a static C runtime, so no Visual C++ redistributable is
needed. It is not code-signed, so SmartScreen may say *Windows protected your PC*:
choose *More info* → *Run anyway*. Settings live in
`%APPDATA%\dolphin-remake\config.json`.

Build it yourself if you prefer: `cargo build --release` on Linux (needs a Rust
toolchain from https://rustup.rs and `libxkbcommon-dev libwayland-dev`
`libgl1-mesa-dev`), or `cargo build --release` on Windows with the MSVC toolchain
and `RUSTFLAGS=-C target-feature=+crt-static` for a self-contained exe.

Every file you see stays on your machine. The only request DolphinCraft ever makes is the
update check, and only when *Check for Updates…* is picked.
