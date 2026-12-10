# 1. Getting started

TableBill is billing software for restaurants and cafés. It runs on your own computer — Windows, Mac or Linux — and works without internet. Waiters can also use it on their phones over your Wi-Fi.

## What you need

- A computer with **Windows 10 or 11**, **macOS 10.15 or newer**, or a recent **Linux** (Ubuntu 22.04+, Linux Mint 21+). An old PC with 4 GB RAM is enough.
- **Windows 7, Windows 8 or 32-bit Windows?** Use the **web app** instead of the installer (see "No installation" below). It needs **Google Chrome** (109 is the last version for Windows 7/8) or **Firefox**; Internet Explorer cannot run TableBill.
- A thermal receipt printer, 58 mm or 80 mm (optional — you can also print to any printer, or not print at all).
- Your shop's **UPI QR** picture (optional — for the payment QR on bills).

## Install

Download TableBill from **neel28sarkar.github.io/tablebill**. The page picks the right file for your computer. Everything is ready-made: nothing needs to be built.

- **Windows:** open `TableBill_…_x64-setup.exe` and click **Install**. No administrator password is needed. If Windows says *"Windows protected your PC"*, click **More info → Run anyway**.
- **Mac:** open `TableBill_…_universal.dmg` and drag **TableBill** into **Applications**, then open it. The first time, the Mac says it can't check the app: click **Done**. Then open **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to TableBill, and enter your Mac password. (macOS 14 or older: right-click TableBill → **Open** instead.)
- **Linux:** install the `.deb` (Ubuntu / Mint), the `.rpm` (Fedora), or make the `.AppImage` executable and open it.
- **Windows on ARM laptops** (Snapdragon): use `TableBill_…_arm64-setup.exe`. Every TableBill download runs natively on its chip.
- **No installation:** download the *web app* (`TableBill_…_web-app.zip`, one download for Windows, Mac and Linux), unzip it, and double-click **Start TableBill (web)** — `.bat` on Windows, `.command` on Mac. It runs only on this computer and opens in your web browser.

The computer asks this only once; after that TableBill opens like any other app.

## First setup (3 steps)

![First setup](img/01-setup.jpg)

1. **Your restaurant and PIN** — type the restaurant name, your name and a 4–8 digit PIN. You will use this PIN to open TableBill.
2. **Your recovery key** — TableBill encrypts your data. Write down or print the recovery key and keep it safe. It is needed to open your data on a new computer. **Nobody can recover it for you.**
3. **Quick setup** — **how you serve** (tables and takeaway, **takeaway only** with no tables, or tables only), how many **2-, 4-, 6- and 8-chair tables** you have, paper width, your UPI ID and GST. Then **where your data and daily backups go** and the **backup time** (your closing time). The standard places are fine for most; a backup folder in OneDrive, Google Drive or on a pen drive keeps a copy safe if the computer breaks. Everything can be changed later.

> **No GSTIN? No problem.** A GSTIN is optional. TableBill works fully without one and prints a plain **BILL**. Switch on GST only if you are GST-registered — then the bill prints as a **TAX INVOICE** with your GSTIN.

![Recovery key](img/02-recovery.jpg)

## Signing in

Each time TableBill opens, tap your name and enter your PIN. Press **Lock** (bottom of the side bar) when you leave the counter.

## The screen

![Main screen](img/10-tables.jpg)

1. **Side bar** — Tables, Bills, Reports, Menu, Settings and Help.
2. **Getting started** — what is left to set up. Each step ticks itself.
3. **Tables** — tap one to take an order.
4. **Practice mode** — a pretend restaurant for training.
5. **?** — help for the screen you are on, with **Show me** for each part.
6. **New takeaway** — an order with no table (parcel / counter), with a token number.

> **Tip:** the guided tour starts by itself the first time. Replay it from **Help → Guided tour**.
