<p align="center"><img src="ui/public/icon.svg" width="88" alt="TableBill logo"></p>

<h1 align="center">TableBill</h1>
<p align="center"><b>Free, open-source billing for restaurants and cafés.</b><br>
Tables · menu · live orders · kitchen tickets · GST bills on thermal printers with UPI QR · PDF, email and WhatsApp.<br>
Works offline. Your data stays on your computer, encrypted.</p>

<p align="center"><a href="https://neel28sarkar.github.io/tablebill/"><b>⬇ Download for Windows, Mac or Linux</b></a> · <a href="../../releases/latest/download/TableBill-User-Guide.pdf">User Guide</a> · free for everyone</p>

---

## What it does

- **Tables and chairs — or takeaway only.** Add 2-, 4-, 6- or 8-chair tables (or any size, in areas like *AC hall* or *Terrace*), or run as a takeaway-only counter. The Tables screen shows which are free, which are occupied, how much each one has ordered and for how long.
- **Your menu, with portions.** Items with one price or several portions (*Half / Full*, *Small / Large*), veg / non-veg marks and short codes for fast search. Import the whole menu from Excel or Google Sheets (CSV).
- **Takeaway.** Parcel and counter orders with no table, each with a token number for the day. Counter-only cafés can switch tables off.
- **Live orders.** Pick a table, tap items. Every tap is saved immediately, so a power cut or a crash loses nothing. The order stays on the table until you press **Print Bill**.
- **Waiter phones (optional).** Staff take orders on Android phones, iPhones or iPads over the restaurant's Wi-Fi; orders appear on the counter at once. Every connection is **encrypted** (HTTPS with the restaurant's own certificate, no internet needed), every phone is **approved by the owner**, and every person has their own PIN. Add it to the home screen and it opens like an app.
- **Kitchen screen (optional).** A tablet in the kitchen shows each KOT live with a chime and a waiting timer. The cook taps **Ready** and the waiter is told. The Kitchen sign-in can see nothing else.
- **Split bills and payments.** Bill part of a table now and the rest later, or pay one bill in parts — cash + UPI, or each guest pays a share.
- **Merge tables, extras, bookings.** Merge one table's order into another; extras like *Extra cheese* on items or whole categories; table bookings that show on the Tables screen.
- **Online orders.** Swiggy, Zomato or any app — typed in with the app's order number, or sent in by a connector. Reports show each app's sales and commission.
- **Day closing.** The whole day's sales by payment mode, by source and hour by hour, the cash drawer (short / extra) and a printed day-closing report.
- **Kitchen tickets (KOT, optional).** Sends only *new* items to the kitchen, and prints a *CANCEL* line if an item is reduced after the kitchen has it.
- **Bills on thermal paper.** USB, **Bluetooth** or network printers, or the print dialog — with a print preview. 58 mm, 80 mm or any width you set. Every bill gets a **UPI QR with the amount and bill number already filled in**. The customer scans it with any UPI app. It works with **personal** UPI IDs (plain QR, bill number in the payment note) and with **business / merchant** IDs (the bill number is also sent as the payment reference for easy matching).
- **Discounts.** On single items and on the whole bill, as **% or ₹**. They show in a *Disc* column on the bill, with both the % and the ₹ amount. Owner only, unless you allow staff.
- **GST and service charge (optional).** No GSTIN needed to use TableBill — unregistered shops get a plain *BILL*; GST-registered ones get a *TAX INVOICE*. CGST + SGST, prices with or without GST, service charge that can be removed on request, and round-off. Bill numbers like *202612/0001* (year, month, count), within the GST 16-character limit.
- **Correct mistakes safely.** *Revise* a printed bill: the printed copy is kept and the new one prints as *Rev 1* with the reason. After a bill reaches accounting, use a **credit note**.
- **Tally export.** Send bills and credit notes straight into TallyPrime, or as an XML file. Choose one voucher per bill or a daily summary. Each bill is sent only once.
- **Help built in.** A guided tour, a *?* help panel on every screen, a Getting-started checklist, **Practice mode** for training staff, and a full PDF user guide with marked screenshots.
- **Share.** Save the bill as PDF, email it from your own email account, or open WhatsApp with the bill ready to send.
- **Reports.** Day / week / month sales, payment modes, items sold, discounts, GST and cancelled bills. Print them or export to Excel (CSV).
- **Looks native.** A Windows 11 look on Windows, an Apple look on Mac, and a GNOME look on Linux, in light and dark mode.

## Safe and reliable

- **Encrypted data.** Everything is stored in an encrypted database (SQLCipher, AES-256). The key lives in your computer's secure store (Windows Credential Manager, macOS Keychain, Linux Secret Service). You get a **recovery key** once, at setup.
- **Bills can't be tampered with.** After printing, a bill's amounts can never be changed or deleted. This rule is enforced inside the database itself. A wrong bill can only be *cancelled* by the owner, with a reason, and it stays in the records.
- **Activity log.** Every discount, cancellation, reduced item, price change and setting change is recorded, and the log itself can't be edited.
- **PINs.** Each person has their own PIN; wrong PINs lock the device out for a while. Owners and staff have different permissions.
- **Automatic backups.** An encrypted backup is made every day — into any folder you choose, such as a pen drive or OneDrive — and you can restore it in one click.
- **No cloud required.** Nothing leaves your computer unless you set up email or add an extension.

## Runs on new and old computers

| | Works on |
|---|---|
| **Windows** | Windows 10 and 11 · Intel/AMD (x64) and ARM |
| **Windows 7, 8 and 32-bit Windows** | The **web app** (no install), in Chrome 109+ or Firefox 115+ · 64-bit and 32-bit |
| **macOS** | macOS 10.15 Catalina or newer · one universal app for Intel and Apple Silicon |
| **Linux** | Ubuntu 22.04+, Linux Mint 21+, Debian 12+, Fedora · x64 and ARM (Raspberry Pi 4/5) |
| **Phones / tablets** | Android (Chrome) and iPhone / iPad (Safari), waiter mode and kitchen screen |

The installer is small (around 10–15 MB) and uses the computer's own web engine, so a 10–15-year-old PC with 4 GB RAM runs it comfortably. *The limit is the operating system, not the hardware.* The installed app needs 64-bit Windows 10 or 11 (Microsoft's WebView2 is not available for Windows 7/8). On Windows 7, 8 or 32-bit Windows, use the web app: the download page offers it by itself, the launcher picks the program made for that Windows, and the Windows installer explains this if it is opened there. Windows 7 and 8 no longer get security updates, so where you can, move such a PC to Windows 10 or a free Linux such as Linux Mint.

## Download

### 👉 [**neel28sarkar.github.io/tablebill**](https://neel28sarkar.github.io/tablebill/) — picks the right file for your computer

Or choose from the [**latest release**](../../releases/latest):

| Your computer | File |
|---|---|
| **Windows** (Intel / AMD) | `TableBill_x.y.z_x64-setup.exe` |
| **Windows on ARM** (Snapdragon) | `TableBill_x.y.z_arm64-setup.exe` |
| **Mac** (Intel or Apple chip — one universal app) | `TableBill_x.y.z_universal.dmg` |
| **Linux** x64 / ARM | `.deb` (Ubuntu / Mint / Debian), `.rpm` (Fedora) or `.AppImage` (any) — `amd64`/`x86_64` or `arm64`/`aarch64` |
| **No install** (web app) | `TableBill_x.y.z_web-app.zip` — **one download for every computer**: unzip, double-click *Start TableBill (web)* (`.bat` Windows, `.command` Mac, `.sh` Linux) |

Every build runs **natively** — Intel/AMD and ARM, no emulation anywhere.
| **Phones and tablets** | Nothing to download — switch on *Waiter phones* on the counter computer |

**First open:** TableBill isn't code-signed yet, so your computer asks once.
- **Windows:** "Windows protected your PC" → **More info** → **Run anyway**.
- **Mac:** open it once, click **Done**, then **System Settings → Privacy & Security → Open Anyway**.

Then follow the three setup steps: your restaurant name and PIN, saving your recovery key, then tables, paper size and UPI ID. The [User Guide (PDF)](../../releases/latest/download/TableBill-User-Guide.pdf) shows every step with pictures.

## Printers

TableBill talks to thermal printers directly, without any vendor software. It works with Epson, TVS, Rugtek, Xprinter, Everycom, Posiflex, Retsol and most other ESC/POS printers:

- **USB / Bluetooth:** install the printer as usual, then pick it in *Settings → Printing*. Bills print instantly, without a print window, and the paper is cut.
- **Network (LAN / Wi-Fi):** enter the printer's IP address.
- **Print dialog:** works with any printer, including A4. You get one extra click per bill.

See [docs/PRINTERS.md](docs/PRINTERS.md) for tips.

## Extending TableBill

TableBill has a small core and a public, versioned **extension API**, so developers can add to it without touching the core:

- **Payment gateways** (Razorpay, PhonePe, Cashfree, Paytm…) can confirm payments, and the bill is marked paid automatically.
- **WhatsApp / SMS senders** (WhatsApp Cloud API, Interakt, Gupshup…) can send the bill PDF when someone presses *Send*.
- **Accounting, inventory and kitchen screens** can read bills, orders and the menu, and react to events.

Extensions use a REST API with scoped keys the owner approves, plus signed webhooks. Start with [docs/EXTENDING.md](docs/EXTENDING.md) and the [examples](examples/extensions).

## Build from source

You need [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 20+. On Linux, also install the Tauri system libraries:

```bash
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
```

Then:

```bash
git clone https://github.com/neel28sarkar/tablebill && cd tablebill
npm ci --prefix ui && npm run build --prefix ui     # the screens
cargo run -p tablebill-server -- --open             # web app in your browser
cargo test -p tablebill-core -p tablebill-server    # tests

# desktop app
npm ci --prefix apps/desktop
npm run dev --prefix apps/desktop                   # run
npm run build --prefix apps/desktop                 # make an installer
```

While working on the screens, run `npm run dev` in `ui/` (with the server running) for instant reloads at <http://localhost:5173>.

How the code is organised: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Contributing

Bug reports, translations, printer reports and code are all welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md). Security problems: see [SECURITY.md](SECURITY.md); please don't open a public issue for those. Windows code signing: see the [code signing policy](docs/CODE-SIGNING.md).

## License

[Apache License 2.0](LICENSE). Anyone, including businesses, may use, change and share TableBill, and build services on it.

TableBill is not legal or tax advice. Check GST rates and invoice rules for your business with your accountant.
