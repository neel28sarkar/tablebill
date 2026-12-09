# 10. Troubleshooting

| Problem | What to do |
|---|---|
| **Printer prints nothing** | Settings → Printing → Print a test page and read the message. Check power, paper and cable. For USB printers, print a test page from the computer's own printer settings first. |
| **Lines wrap or look short** | Settings → Printing → Characters per line: try 32 (58 mm) or 48 (80 mm), then print a test page. |
| **Hindi / Bengali names print as ?** | Use English item names, or choose *Print dialog* as the printing method. |
| **Owner forgot the PIN** | On the main computer: tap your name, then **Forgot your PIN?**, type the **recovery key** from setup and choose a new PIN. Staff who forget theirs: the owner sets a new one in Settings → People & PINs. |
| **Phone can't open TableBill** | Phone and computer on the same Wi-Fi; TableBill open on the computer; *Allow phones and tablets* switched on and saved; on Windows allow TableBill on private networks. |
| **Phone says "not secure" or "connection is not private"** | The certificate isn't installed or trusted yet. Open the plain address from the QR code again and follow the steps (on iPhone/iPad, also switch it on under *Certificate Trust Settings*). If you pressed *Replace certificate*, install the new one. |
| **Phone keeps showing "Connect this phone"** | The owner hasn't approved it yet, or removed it. Approve it in Settings → Waiter phones & kitchen. |
| **Kitchen screen has no sound** | Tap *Tap to start the kitchen screen* after opening it, check the speaker icon at the top is on, and turn up the tablet's media volume. |
| **Customer's UPI app shows an error** | Settings → UPI payments: choose *Personal* for a personal UPI ID; scan the ₹1 test QR from another phone. |
| **"Could not reach Tally"** | Open TallyPrime with the company; F1 → Settings → Connectivity → acts as Server, port 9000; check the address in Settings → Accounting. Or use Save XML file. |
| **Tally says a ledger does not exist** | Create the ledger in Tally with exactly that name, or change the name in Settings → Accounting. |
| **Forgot a staff PIN** | The owner sets a new one in Settings → People & PINs. |
| **Forgot the owner PIN** | Another owner can reset it. If you are the only owner, contact whoever set up TableBill — PINs can't be read back. |
| **TableBill asks for a recovery key** | The data was moved or the computer's key store was reset. Type the recovery key you saved at setup. |
| **"Windows protected your PC" / Mac "cannot check it" or "unidentified developer"** | Windows: More info → Run anyway. Mac: click Done, then System Settings → Privacy & Security → Open Anyway (macOS 14 or older: right-click TableBill → Open). Only needed the first time. |

## Getting help

- Press **?** on any screen.
- Report a problem at **github.com/neel28sarkar/tablebill/issues** — include your TableBill version (Settings → About) and, for printing, the printer model.
