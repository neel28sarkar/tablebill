#!/bin/bash
# Start TableBill as a web app and open it in your browser. Keep this window open while you use TableBill.
# Add --lan to let waiter phones on the same Wi-Fi connect.
HERE="$(cd "$(dirname "$0")" && pwd)"
BIN="$HERE/bin/macos/tablebill-server"
if [ ! -x "$BIN" ]; then
  BUILD="$HERE/../Build installer (Mac).command"
  echo ""
  echo "  TableBill for Mac has to be built on this Mac once."
  echo "  This makes the Mac app (in Installers) and the web app together."
  echo "  First time: about 20-40 minutes, and it needs the internet."
  echo ""
  read -p "  Build it now? [Y/n] " ans
  case "$ans" in [nN]*) exit 0 ;; esac
  if [ ! -f "$BUILD" ]; then echo "  Download the web app again from https://neel28sarkar.github.io/tablebill/"; read -p "Press Return to close."; exit 1; fi
  bash "$BUILD" || { read -p "The build stopped. Press Return to close."; exit 1; }
  [ -x "$BIN" ] || exit 1
fi
xattr -dr com.apple.quarantine "$BIN" 2>/dev/null
echo ""
echo "  TableBill is starting. Your browser opens in a moment."
echo "  Close this window to stop TableBill."
echo ""
"$BIN" --open "$@"
