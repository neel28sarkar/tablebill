# Changelog

## 0.2.2
- **Choose where the live data is kept**, during first-time setup and in Settings → Backup & security (**Move…**). TableBill backs up, copies, checks the copy, switches over and removes the old copy. If the chosen folder is missing at start (drive not plugged in), it waits and says so instead of starting empty.
- **Choose the backup folder during setup** too (it was in Settings only).
- **Daily backup at a set time** — your closing time (11 pm by default). If TableBill isn't open then, it backs up as soon as it opens next. Also backs up when the day is closed (can be switched off). Before, the daily backup ran at the first bill of the day, before that day's sales.
- Windows code signing through SignPath Foundation's free open-source programme is set up in the release workflow; it switches on once the project is approved. Policy: docs/CODE-SIGNING.md.

## 0.2.1
- **Windows 7, 8 and 32-bit Windows:** the web app now runs there (programs made for Windows 7/8, 64-bit and 32-bit; the launcher picks the right one). Use Chrome 109+ or Firefox 115+.
- The download page sees Windows 7/8 or 32-bit Windows and offers the web app with simple steps; the Windows installer explains the same if it is opened there, instead of failing.
- Old browsers (Internet Explorer, very old Chrome) show "open TableBill in Chrome or Firefox" instead of a blank page; colours fall back properly in Chrome 109 and Safari 15.
- **Split bill:** bill only some items of a table now and the rest later; each split bill has its own number and prints "Split bill 1, 2…". ₹ discounts on an item are shared fairly between the bills.
- **Split payment:** pay one bill in parts (cash + UPI, or each guest pays a share with "Share equally"); every part prints on the bill, and reports, the day closing and Tally count each part under its own mode.
- **Merge tables:** bring another table's order onto this table; the kitchen status is kept and the other table is freed.
- **Extras (add-ons):** extras on an item or a whole category (Extra cheese on all pizzas), chosen with tick-boxes; shown on the KOT and bill; extras sold in reports.
- **Day closing:** the day's total sales, payment modes, dine-in / takeaway / each online app, hour by hour, items and extras; cash drawer with opening cash, money in / out and the counted cash (short / extra); a printed day-closing report to sign; reopen with a reason; business day starts at 4 am for late nights.
- **Online orders (Swiggy, Zomato…):** type in an order with the app's order number, or let a connector send it (`POST /api/v1/online-orders`, see docs/ONLINE-ORDERS.md); "Paid online"; each app's sales and estimated commission in reports; Tally ledger for online receipts.
- **Table bookings:** bookings by day with name, mobile, guests, time and table; booked tables show on the Tables screen; seat in one tap; no-show / cancel.
- **Bill numbers YYYYMM/0001:** a count that restarts every month (or every 1 April, or never); TableBill checks the 16-character GST limit. Credit notes follow: CN/202612/0001.
- **Small print at the end of bills: "Billing on TableBill | neel28sarkar.github.io/tablebill"** (6 pt; two lines without the "|" on 58 mm paper). Can be switched off in Settings → Printing.
- **Smaller UPI QR on bills**: about 2.5 cm square, still easy to scan.

- **Encrypted Wi-Fi:** phones and tablets connect over HTTPS (TLS 1.2/1.3) with a certificate TableBill makes for the restaurant. It works offline and is locked to local addresses. A one-minute set-up page covers Android and iPhone/iPad.
- **Phone approval:** each phone asks once with a 4-digit code, and the owner approves it at the counter. It can be removed at any time and stops working at once.
- **Kitchen screen:** live KOTs on a kitchen tablet with a chime, a waiting timer, ADD/CANCEL marks and a **Ready** button that tells the waiter. There is a new **Kitchen** role that sees only this screen, and KOT printing can be switched off.
- **Takeaway-only cafés:** choose "Takeaway only" during set-up — no tables, every order gets a token number.
- **Table sizes:** set-up adds 2-, 4-, 6- and 8-chair tables in one go; quick size buttons when adding tables later.
- **Bluetooth printers:** print to Bluetooth thermal printers (and USB printers that appear as a serial/COM port) — pair, pick from the list, print. No driver needed.
- **Choose where backups go:** pick any folder (pen drive, OneDrive, Google Drive, iCloud) with a folder picker; the same for saved PDFs and reports. TableBill checks it can write there before saving.
- **GSTIN on GST bills:** every GST bill and credit note keeps the GSTIN it was issued with, for good (reprints never change it); GSTINs are checked for typing mistakes; the GSTIN box sits right in the GST settings.
- **Print preview:** bills, reprints and reports show on screen exactly as they will print before printing; nothing is saved until you press Print. Can be switched off in Settings → Printing.
- **Forgot your PIN?** The owner can set a new PIN on the main computer using the recovery key.
- **Home-screen app:** "Add to Home Screen" / "Install app" opens TableBill full screen on phones.
- **Hardening:** internet connections are dropped, other websites' requests are refused, PINs lock per person as well as per device, there are connection and slow-request limits, and a crash in one request can't stop the app. `tools/security-check.sh` runs the attacks.
- **Takeaway:** orders with no table, with a token number for the day (Takeaway #12) on the bill and kitchen ticket; no service charge by default; counter-only mode (tables switched off); dine-in / takeaway split in reports.
- **Revise a printed bill:** the printed copy is kept unchanged and marked replaced; the new copy prints as "Rev 1" with the reason. Window: before payment / same day / until sent to Tally. Owner only unless allowed.
- **Credit notes** (CN/26-27/0001) for money given back after a bill went to accounting.
- **Tally export:** one Sales voucher per bill or a daily summary; credit notes; send straight to TallyPrime (port 9000) or save an XML file; ledger check; every bill sent only once.
- **GSTIN is optional:** without it bills print as a plain BILL; charging GST needs a GSTIN and prints a TAX INVOICE.
- **Help everywhere:** guided tour on first start, a "?" help panel on every screen with "Show me", a Getting-started checklist, a searchable Help centre and tooltips.
- **Practice mode:** a pretend restaurant for training staff; nothing is real or counted.
- **User guide (PDF)** with marked screenshots, a counter cheat sheet and a waiter card — in the app, in the installers and on GitHub.
- **Web-app launchers** (Windows .bat, Mac .command, Linux .sh) and one-click installer build scripts for Windows and Mac.

## 0.1.0 — first release

- Tables with chairs and areas; live floor view.
- Menu with categories, portions, veg/non-veg and codes; CSV import.
- Live orders saved on every tap; move table; clear table with reason.
- Kitchen tickets (only new items, with cancellations).
- Bills for 58 mm, 80 mm or any paper width; UPI QR with amount and bill number, for personal or business UPI IDs.
- Discounts per item and per bill, as % or ₹, with a Disc column on the bill.
- Optional GST (CGST + SGST, inclusive or exclusive prices), service charge and round-off.
- Financial-year bill numbering.
- PDF, email (SMTP) and WhatsApp sharing.
- Sales reports with payment modes, items, discounts, GST and cancellations; print and CSV.
- Owner and staff PINs; activity log; encrypted database; recovery key; daily encrypted backups and restore.
- Waiter phones over local Wi-Fi.
- Extension API v1 with scoped keys and signed webhooks.
- Windows 11, macOS and GNOME looks, light and dark.
