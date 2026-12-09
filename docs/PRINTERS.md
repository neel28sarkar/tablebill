# Printer guide

TableBill prints with the **ESC/POS** command set that almost every thermal receipt printer understands: Epson TM series, TVS RP series, Rugtek, Xprinter, Everycom, Posiflex, Retsol, Hoin, Munbyn, Rongta and others.

## Paper width

| Paper | Characters per line | Notes |
|---|---|---|
| 58 mm (2″) | 32 | Item discounts print on their own line under the item |
| 80 mm (3″) | 48 | Adds *Rate* and *Disc* columns |
| Other | worked out from the width | Set it under *Settings → Printing → Paper width → Other* |

If lines wrap or look short, set *Characters per line* yourself, e.g. 42 for some 76 mm printers. Then use **Print a test page**: its row of digits should exactly fill one line.

## Ways to connect

**USB or Bluetooth (installed printer).** Install the driver from the maker (Windows), or add the printer in System Settings (Mac) / Printers (Linux). In TableBill, choose *USB / installed* and pick it from the list. TableBill sends the job "raw", so there is no print window, bills come out in about a second, and the paper is cut.
- On Windows, a Bluetooth printer usually appears as an installed printer after pairing.
- On Linux/Mac, if the printer has no driver, add it in CUPS as a *Raw* queue.

**Network (Ethernet / Wi-Fi).** Hold FEED while switching the printer on to print its self-test page, which shows its IP address. Enter it in TableBill (port 9100 is added automatically). Give the printer a fixed IP in your router so the address doesn't change.

**Print dialog.** Works with *any* printer, even A4, and from waiters' phones. The usual print window opens, so choose the receipt printer and set margins to *None* once.

## Kitchen printer

Turn on *Kitchen tickets* in *Settings → Bill, tax & discounts*. By default kitchen tickets go to the bill printer. Switch off *Kitchen tickets on the bill printer* to set up a second printer.

## Known limits

- In direct (USB / network) mode, printers can only print English letters. Item names in Hindi, Bengali or other scripts print as `?`. Use English names, or use *Print dialog* mode, which prints any language. Image-mode printing for Indian scripts is on the roadmap.
- `₹` prints as `Rs` in direct mode, because most printers don't have the rupee sign.
- A cash drawer connected to the printer is not opened yet (planned).

## Bluetooth and USB-serial printers

Most low-cost 58 mm / 80 mm thermal printers with Bluetooth use **Bluetooth Classic (SPP)**: once paired with the computer they appear as a serial port —
`COMx` on Windows ("Standard Serial over Bluetooth link"), `/dev/cu.<name>` on macOS, `/dev/rfcomm0` on Linux (`rfcomm bind`).
Some USB printers also appear as a serial port (`COMx`, `/dev/ttyUSB0`, `/dev/ttyACM0`) instead of a printer.

Choose **Bluetooth** in Settings → Printing, press **Refresh** and pick the port. TableBill writes the ESC/POS bytes straight to the port
(in 512-byte pieces, so small Bluetooth buffers don't overflow). **Speed** matters only for USB-serial (usually 9600 or 115200).

Not supported: printers that only speak **Bluetooth Low Energy** through their own phone app — computers can't reach them as a printer. Use their USB port instead.
