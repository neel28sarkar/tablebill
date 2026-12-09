#!/bin/bash
# TableBill — build the Mac installer (one universal app for Intel and Apple Silicon).
# Double-click this file in Finder. The first run sets up the build tools (about 10–20 minutes).
# Building happens in ~/.tablebill-build (outside OneDrive), the finished .dmg is copied to "Installers".

set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
SRC="$HERE/Source"
WORK="$HOME/.tablebill-build"
OUT="$HERE/Installers"
# Everything shown here is also saved in build-log.txt next to this file.
exec > >(tee "$HERE/build-log.txt") 2>&1
echo ""
echo "  TableBill — building the Mac installer"
echo "  ======================================"
echo ""

if [ ! -d "$SRC" ]; then echo "The Source folder is missing next to this file."; read -p "Press Return to close."; exit 1; fi

# The build needs about 5 GB of free space while it runs (it is all removed at the end).
FREE_GB=$(df -g "$HOME" | awk 'NR==2 {print $4}')
if [ "${FREE_GB:-0}" -lt 6 ]; then
  echo "Your Mac has only ${FREE_GB} GB free. The build needs about 6 GB while it runs."
  echo "Empty the Bin or remove some large files, then run this again."
  read -p "Press Return to close."; exit 1
fi

# 1. Apple's command line tools
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Installing Apple's command line tools (a window opens — click Install)."
  xcode-select --install || true
  echo "When that finishes, double-click this file again."
  read -p "Press Return to close."; exit 1
fi
# 2. Rust
if ! command -v cargo >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  echo "Installing Rust…"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
source "$HOME/.cargo/env"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
# 3. Node.js
if ! command -v npm >/dev/null 2>&1; then
  echo "Node.js is needed. The download page opens now — install the LTS version, then run this again."
  open "https://nodejs.org/en/download"
  read -p "Press Return to close."; exit 1
fi

echo "Copying the source to $WORK…"
mkdir -p "$WORK"
rsync -a --delete --exclude target --exclude node_modules --exclude 'ui/dist' "$SRC/" "$WORK/src/"
cd "$WORK/src"

echo "Building the screens…"
npm ci --prefix ui --no-fund --no-audit
npm run build --prefix ui
npm ci --prefix apps/desktop --no-fund --no-audit

echo "Building the app (universal: Intel + Apple Silicon)…"
CARGO_TARGET_DIR="$WORK/target" npm run tauri --prefix apps/desktop -- build --target universal-apple-darwin

echo "Building the web-app program (universal)…"
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  CARGO_TARGET_DIR="$WORK/target" cargo build --release -p tablebill-server --target $t
done
mkdir -p "$HERE/Web app/bin/macos"
lipo -create -output "$HERE/Web app/bin/macos/tablebill-server" \
  "$WORK/target/aarch64-apple-darwin/release/tablebill-server" "$WORK/target/x86_64-apple-darwin/release/tablebill-server"
chmod +x "$HERE/Web app/bin/macos/tablebill-server"

mkdir -p "$OUT"
DMG=$(ls "$WORK/target/universal-apple-darwin/release/bundle/dmg/"*.dmg | head -1)
VER=$(basename "$DMG" | sed -E 's/TableBill_([0-9.]+)_.*/\1/')
cp "$DMG" "$OUT/$(date +%Y-%m-%d)_TableBill_${VER}_Mac-universal.dmg"
# Also keep the ready app itself, so it can be tried straight away.
APP=$(ls -d "$WORK/target/universal-apple-darwin/release/bundle/macos/"*.app | head -1)
rm -rf "$OUT/TableBill.app"; ditto "$APP" "$OUT/TableBill.app"

echo "Removing the temporary build files (about 4-5 GB)…"
rm -rf "$WORK/target" "$WORK/src/ui/node_modules" "$WORK/src/apps/desktop/node_modules"
echo ""
echo "  Done! The installer is in: $OUT"
open "$OUT"
read -p "Press Return to close."
