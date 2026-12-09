# Changelog

## 0.2.0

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
