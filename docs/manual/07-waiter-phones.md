# 7. Waiter phones, tablets and the kitchen screen

Staff can take orders on **Android phones, iPhones and iPads**. Orders appear on the counter immediately. A tablet in the kitchen can show every KOT. There is no app to download, and **no internet is needed**: everything stays on the restaurant's Wi-Fi.

## How it stays safe

- **Encrypted.** Every connection between a phone and the counter is encrypted (HTTPS), like a banking website. TableBill makes its own certificate on the counter computer. Each phone trusts it once.
- **Approved phones only.** A phone on the Wi-Fi sees nothing until the owner approves it at the counter.
- **A PIN for every person.** Wrong PINs lock that phone for a while, and 10 wrong PINs lock that person on every phone.
- **Never from the internet.** TableBill only answers phones on the local Wi-Fi.
- Lost a phone? Remove it in Settings. It stops working immediately.

![Waiter phones](img/20-waiter-setup.jpg)

## Switch it on (once)

On the counter computer go to **Settings → Waiter phones & kitchen**, switch on **Allow phones and tablets on this Wi-Fi**, then press **Save**. A **QR code** appears. Windows may ask once whether TableBill may use private networks: choose **Allow**.

## Set up each phone (once, about a minute)

1. Connect the phone to the **restaurant Wi-Fi**, then scan the QR code with its camera.
2. The set-up page opens. Check that its **check code** matches the one on the counter screen.
3. Install the certificate. The page shows the steps for the phone in your hand:
    - **Android (Chrome):** tap **Download certificate**. Then open **Settings**, search for **CA certificate**, tap **Install anyway** and pick **TableBill-certificate**.
    - **iPhone / iPad (Safari):** tap **Download certificate** → **Allow**. Then **Settings → Profile Downloaded → Install**. Finally, **Settings → General → About → Certificate Trust Settings** and switch on the TableBill certificate.
4. Tap **Open TableBill**, type a name such as *Ravi's phone*, and tap **Ask for approval**.
5. The counter shows **Approve this phone?** with a 4-digit code. Check that it matches the phone, then tap **Approve**.
6. Each person signs in with **their own PIN**.
7. Optional: **Add to Home Screen** (iPhone/iPad, from the Share button) or **Install app** (Android Chrome menu). TableBill then opens full screen like an app.

![Phone](img/21-phone.jpg)

On a phone, tap a table, add items, then tap the **Order** button at the bottom to see the order and send the KOT. Bills print on the counter printer.

## Kitchen screen

![Kitchen screen](img/22-kitchen.jpg)

1. Under **Settings → Bill, tax & discounts**, switch on **Kitchen tickets (KOT)** and **Kitchen screen**. You can also switch off **Also print KOT slips** if you only want the screen.
2. Under **People & PINs**, add a person with the **Kitchen** role, for example "Kitchen".
3. Set up the kitchen tablet the same way as a phone (above), then sign in as **Kitchen**.
4. Tap **Tap to start the kitchen screen**. This switches on the chime and keeps the screen awake.

Each KOT shows the table or **TAKEAWAY** number, the items and notes, and how long it has waited. The timer turns orange after 15 minutes and red after 25. Extra items come as a new KOT marked **ADD**, and reduced items show as **CANCEL**. The cook taps **Ready**: the waiter's phone and the counter show "T4 is ready". **Undo** puts a KOT back if it was tapped by mistake. A Kitchen sign-in can never see bills, cash, reports or settings.

## Good habits

- Keep a **separate Guest Wi-Fi** for customers (most routers have one) and give the staff Wi-Fi password only to staff.
- Remove phones of staff who leave, and change their PIN.
- If you think the certificate was copied, use **Replace certificate**. Every phone must then install the new one.
- The counter computer must be on with TableBill open.
