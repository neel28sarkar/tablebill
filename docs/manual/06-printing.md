# 6. Printers

**Print preview.** When you press **Print Bill**, **Print again** or **Print** on a report, TableBill first shows the slip on screen exactly as it will print, at your paper width. Check it, then press **Print**, or **Cancel** to go back and change something; nothing is saved and no bill number is used until you print. Kitchen tickets always print straight away. To print without the preview, switch off **Show a preview before printing** in Settings → Printing.

![Printing settings](img/19-printing.jpg)

1. **Paper width** — 58 mm, 80 mm, or any other width.
2. **Bill printer** — how TableBill reaches the printer.
3. **Print a test page** — always do this after a change. The row of digits should exactly fill one line.
4. **Options** — UPI QR on bills, paper cut, copies, kitchen printer.

## Ways to connect

| Method | Use when | Notes |
|---|---|---|
| **USB (installed)** | A USB printer installed on this computer with its driver | Fastest. No print window, paper is cut. Install the printer's driver first. |
| **Bluetooth** | A Bluetooth thermal printer, or a USB printer that shows up as a serial/COM port | Pair the printer in the computer's Bluetooth settings first (PIN usually 0000 or 1234), then press **Refresh** and pick it. No driver needed. |
| **Network (LAN / Wi-Fi)** | The printer has a network cable or Wi-Fi | Enter its IP address. Print the printer's self-test page (hold FEED while switching it on) to find it. |
| **Print dialog** | Any printer, including A4 printers, and from phones | The usual print window opens. One extra click per bill. |

## If nothing prints

- Check the printer is on, has paper and the cover is closed.
- Print the test page from Settings → Printing and read the message TableBill shows.
- USB printers: make sure Windows / Mac can print a test page from its own printer settings first.
- Network printers: the computer and printer must be on the same network.
- Bluetooth printers: keep the printer near the computer and make sure it's **paired** (not just "seen"). Only one app or device can use it at a time — disconnect it from your phone. Printers that work only through their own phone app ("Bluetooth LE") can't be used by computers; connect those by USB instead.
- USB printers that show as a serial/COM port: if the test page prints rubbish, change **Speed** (9600 or 115200).
- Item names in Hindi / Bengali print as **?** in direct mode — use English names, or **Print dialog** mode.
