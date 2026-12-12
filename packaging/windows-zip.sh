#!/bin/sh
# Build the Windows archive that goes on a DolphinCraft release.
#
#     packaging/windows-zip.sh <version> <arch> [exe]
#
# Writes dist/dolphincraft-<version>-<arch>-windows.zip with the .sha256 beside it.
# The zip holds dolphincraft.exe, README.md, LICENSE and a one-page HOW TO RUN.txt:
# an exe beside nothing but a licence leaves the person guessing what to do with it,
# and a Windows user who has never seen a portable zip expects an installer.
#
# The version is the release without its leading "v" (0.1.2 for tag v0.1.2), the arch is
# x86_64 (the Windows job builds that one). The exe is built with
# `-C target-feature=+crt-static` so it does not need the VC++ redistributable.
set -eu

VERSION=${1:?usage: windows-zip.sh <version> <arch> [exe]}
ARCH=${2:?usage: windows-zip.sh <version> <arch> [exe]}

here=$(cd "$(dirname "$0")/.." && pwd)
EXE=${3:-$here/target/$ARCH-pc-windows-gnu/release/dolphincraft.exe}
[ -f "$EXE" ] || EXE=$here/target/release/dolphincraft.exe
NAME="dolphincraft-$VERSION-$ARCH-windows"
OUT=$here/dist

[ -f "$EXE" ] || {
    echo "no executable at $EXE — build it with 'cargo build --release --target $ARCH-pc-windows-gnu'" >&2
    exit 1
}

# A static exe is the whole point: the MSVC build imports VCRUNTIME140.dll, which a
# clean Windows does not have. Refuse to package a build that would fail at start.
if grep -a -q 'VCRUNTIME140' "$EXE"; then
    echo "$EXE imports VCRUNTIME140.dll — rebuild with RUSTFLAGS='-C target-feature=+crt-static'" >&2
    exit 1
fi

rm -rf "$OUT/$NAME" "$OUT/$NAME.zip" "$OUT/$NAME.zip.sha256"
mkdir -p "$OUT/$NAME"
cp "$EXE" "$OUT/$NAME/dolphincraft.exe"
cp "$here/README.md" "$OUT/$NAME/README.md"
[ -f "$here/LICENSE" ] && cp "$here/LICENSE" "$OUT/$NAME/LICENSE"

cat > "$OUT/$NAME/HOW TO RUN.txt" <<'TXT'
DolphinCraft — Windows
======================

1. Unzip this folder anywhere you like (Documents, a USB stick, Program Files).
2. Run dolphincraft.exe.

There is no installer and nothing to register. The exe is self-contained: no
Visual C++ redistributable is needed, and no files are written beside it.

The first time it runs, Windows SmartScreen may say "Windows protected your PC"
because the exe is not code-signed. Choose "More info" and then "Run anyway".

Settings are kept in %APPDATA%\dolphin-remake\config.json; previews are cached
in %LOCALAPPDATA%\file-craft\thumbs.

To keep it on the Start menu, right-click dolphincraft.exe and choose
"Pin to Start", or send a shortcut to the Desktop.
TXT

if command -v zip >/dev/null 2>&1; then
    ( cd "$OUT" && zip -qr "$NAME.zip" "$NAME" )
elif command -v 7z >/dev/null 2>&1; then
    ( cd "$OUT" && 7z a -bso0 -bsp0 "$NAME.zip" "$NAME" )
elif command -v python3 >/dev/null 2>&1 || command -v python >/dev/null 2>&1; then
    # A Windows runner has python, not necessarily `zip`; the archive must not
    # depend on which of the three happens to be installed.
    PY=$(command -v python3 || command -v python)
    ( cd "$OUT" && "$PY" -c "import shutil,sys; shutil.make_archive(sys.argv[1], 'zip', '.', sys.argv[2])" "$NAME" "$NAME" )
else
    echo "no zip, 7z or python on PATH — cannot build the Windows archive" >&2
    exit 1
fi
rm -rf "$OUT/$NAME"

(
    cd "$OUT"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$NAME.zip" > "$NAME.zip.sha256"
    else
        PY=$(command -v python3 || command -v python)
        "$PY" - "$NAME.zip" > "$NAME.zip.sha256" <<'PYEOF'
import hashlib, sys
name = sys.argv[1]
with open(name, "rb") as f:
    print(hashlib.sha256(f.read()).hexdigest() + "  " + name)
PYEOF
    fi
)

ls -l "$OUT/$NAME"*
