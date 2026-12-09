#!/bin/sh
# Start TableBill as a web app and open it in your browser.  Add --lan for waiter phones.
HERE="$(cd "$(dirname "$0")" && pwd)"
case "$(uname -m)" in aarch64|arm64) ARCH=linux-arm64 ;; *) ARCH=linux-x64 ;; esac
BIN="$HERE/bin/$ARCH/tablebill-server"
[ -x "$BIN" ] || { echo "TableBill for $ARCH is not in this folder."; exit 1; }
echo "TableBill is starting. Press Ctrl+C to stop."
exec "$BIN" --open "$@"
