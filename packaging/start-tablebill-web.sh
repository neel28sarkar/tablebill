#!/bin/sh
# Start TableBill as a web app and open it in your browser.  Add --lan for waiter phones.
HERE="$(cd "$(dirname "$0")" && pwd)"
case "$(uname -m)" in aarch64|arm64) ARCH=linux-arm64 ;; *) ARCH=linux-x64 ;; esac
BIN="$HERE/bin/$ARCH/tablebill-server"
[ -f "$BIN" ] || { echo "TableBill for $ARCH is not in this folder. Download it again from https://neel28sarkar.github.io/tablebill/"; exit 1; }
chmod +x "$BIN" 2>/dev/null
echo "TableBill is starting. Press Ctrl+C to stop."
exec "$BIN" --open "$@"
