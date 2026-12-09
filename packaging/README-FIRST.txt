TableBill — free billing for restaurants and cafés
===================================================

What's in this folder
---------------------
  Installers/   Install TableBill as an app.
                  Windows: ..._x64-setup.exe  (ARM laptops: ..._arm64-setup.exe)
                  Mac:     ..._Mac-universal.dmg  (Intel and Apple Silicon)
                  Linux:   .deb (Ubuntu, Mint, Debian), .rpm (Fedora), .AppImage (any)
                If the Windows or Mac installer is missing, double-click
                "Build installer (Windows).bat" on the Windows PC, or
                "Build installer (Mac).command" on the Mac. They set everything
                up and put the installer in Installers/ (first time: 20-40 minutes).

  Web app/      Use TableBill in your web browser without installing:
                  Windows: "Start TableBill (web).bat"
                  Mac:     "Start TableBill (web).command"
                  Linux:   start-tablebill-web.sh
                The "...for waiter phones" versions also let phones and tablets
                on the same Wi-Fi connect (see "Waiter phones & kitchen" below).
                Keep the window open while you use TableBill.

  Guides/       TableBill-User-Guide.pdf        - how to use everything, with pictures
                TableBill-Counter-Cheat-Sheet.pdf - print and keep at the counter
                TableBill-Waiter-Card.pdf       - for staff phones

  Source/       The full source code (Apache 2.0 licence) - for GitHub and developers.

First time
----------
  1. Install from Installers/ (or start the Web app).
  2. Follow the 3 setup steps. SAVE YOUR RECOVERY KEY.
  3. Tick off the "Getting started" list on the main screen.
  4. Press ? on any screen for help. Train staff in Practice mode.

Waiter phones & kitchen screen
------------------------------
  Android phones, iPhones, iPads and a kitchen tablet can join over the
  restaurant Wi-Fi - no internet needed. Every connection is encrypted, every
  phone is approved once by the owner at the counter, and every person signs
  in with their own PIN. Settings -> Waiter phones & kitchen shows a QR code;
  the phone's set-up page walks through the one-minute certificate step.
  Chapter 7 of the User Guide has the pictures.

Windows says "Windows protected your PC": click More info -> Run anyway.
Mac says it can't check TableBill: click Done, then System Settings ->
Privacy & Security -> Open Anyway (macOS 14 or older: right-click -> Open).
