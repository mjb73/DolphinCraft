DolphinCraft — a desktop file manager in Rust and egui, rebuilt from Dolphin with a few tools of its own.

## What's new in 0.1.10

* **The view now follows what a folder holds.** Opening an address counts what
  is in it, and the view that suits it comes up on its own: more folders than
  other files draws the **icon grid**, more other files than folders the
  **details list**, and a folder whose pictures outnumber both opens the
  **picture view**. Pictures are counted apart from other files, and the picture
  test comes first, so a photo library sorted into a couple of sub-folders opens
  the wall instead of burying the photographs behind folder tiles. Equal counts
  and an empty folder keep the icon grid. *View → View From Contents* switches it
  off, and it is on by default.
  A view you pick by hand holds while you stay in that folder — a refresh (F5)
  never replaces it — and the next address you open is chosen afresh. The Trash
  keeps whatever view it was in.
  **Each view still keeps its own zoom**: the pick moves between the four sizes
  the window already remembers (icons, compact, details and the wall's thumbnail
  height), so the folder you zoomed the pictures to comes back exactly that size
  the next time it opens in the picture view.
* **A copy button in the location bar.** A small copy glyph sits at the right end
  of the bar — in the toolbar's bar and in a split view's own one — and copies the
  folder's path to the clipboard without turning the bar into a text field. It is
  the same thing the bar's right-click *Copy Location* does, one click away.
* **About** names the release this build came from — 0.1.10 — and says it dials
  out only for *Check for Updates…*, when asked.
* 181 built-in checks (`dolphincraft --selftest`), all passing — the new one holds
  the contents rule's truth table, drives a real pane through a photograph
  folder, a document folder and a folder-only folder, and asserts both zoom
  ladders and the wall's thumbnail size are untouched by the pick.

**Linux** — `install.sh` (no root), or the tarball for your architecture.
```sh
curl -fsSL https://raw.githubusercontent.com/mjb73/DolphinCraft/main/install.sh | sh
```
It installs `dolphincraft` to `~/.local/bin`, writes the menu entry, and refreshes the launcher.
The menu's *Check for Updates…* does the same job without the shell command.

**Archives** — `dolphincraft-0.1.10-x86_64-linux.tar.gz` (or `aarch64` for ARM) and an identical
`.zip`, each with a `.sha256`:

```sh
tar xzf dolphincraft-0.1.10-x86_64-linux.tar.gz
./dolphincraft-0.1.10-x86_64-linux/dolphincraft
```

The tarballs are built on Debian 12, so they ask for glibc 2.35 — Ubuntu 22.04+,
Mint 21+, Fedora 36+ and anything newer. A Wayland or X11 session and an OpenGL driver
(libglvnd + mesa) are the only runtime requirements.

**Windows** — `dolphincraft-0.1.10-x86_64-windows.zip`, with a `.sha256`. Unzip it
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
