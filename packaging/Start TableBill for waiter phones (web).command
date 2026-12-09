#!/bin/bash
# Same as "Start TableBill (web)", and lets phones on the same Wi-Fi connect (each still needs a PIN).
exec "$(cd "$(dirname "$0")" && pwd)/Start TableBill (web).command" --lan
