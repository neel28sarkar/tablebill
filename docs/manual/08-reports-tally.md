# 8. Reports, day closing and Tally

## Day closing

Press **Close day** in the menu on the left. It shows the whole day at a glance:

![Day closing](img/32-day-closing.jpg)

- **Total sales** for the day, the number of bills, the average bill and the first and last bill numbers.
- **How it was paid** — Cash, UPI, Card, Online (a split payment counts each part under its own mode).
- **Where it came from** — dine-in, takeaway and each online app, with its commission.
- **Cash drawer** — the opening cash, cash sales, money in and out (*Money out* for the milk bill, *Money in* for change from the bank) and what **should be in the drawer**.
- **Hour by hour**, **items sold** and **extras**.
- Warnings if a table is still open or a bill is not marked paid.

At the end of the day the owner presses **Close the day**, counts the cash and types the amount. TableBill shows whether the drawer is **short** or has **extra**, saves the closing, makes a backup and prints the **day-closing report** to sign. A late bill? **Reopen** the day (with a reason) and close it again. Earlier closings are listed at the bottom.

![Day-closing report](img/33-day-report.jpg)

If you are open past midnight, the business day starts at **4 am** (change it in Settings → Bill, tax & discounts → *Day closing*): a bill at 1 am counts towards the evening before. Don't want to count cash? Switch off *Count the cash drawer*.

## Sales reports

![Reports](img/22-reports.jpg)

1. **Period** — today, yesterday, this week, this month, or any dates.
2. **Print / Save Excel** — print the day-end report on the receipt printer, or save every bill as a CSV file for Excel.
3. **Send to accounting (Tally)** — see below.
4. **Summary** — items total, discounts, service charge, GST, revised bills, credit notes and net sales.
5. **By payment** and **Items sold** — what came in by Cash / UPI / Card, and your best sellers.

## Sending bills to Tally

**Once:** Settings → **Accounting (Tally)**.

![Tally settings](img/23-tally-settings.jpg)

1. **Tally address** — `127.0.0.1:9000` if Tally is on the same computer; otherwise that PC's IP and port 9000. In TallyPrime: *F1 Help → Settings → Connectivity → TallyPrime acts as Server, port 9000*.
2. **Vouchers** — **one per bill** (matches GST returns bill by bill) or a **daily summary** (one voucher per day per payment mode).
3. **Ledger names** — must match the ledgers in Tally exactly. Create any that don't exist in Tally first.

**Then, whenever you want:** Reports → choose the period → **Check Tally** → **Send to Tally**.

- Each bill and credit note is sent **only once**. Revised bills go as their latest copy.
- Unpaid bills wait until they are paid (unless you switch on *Also send bills not paid yet*).
- After a bill is sent, it can no longer be revised — use a credit note.
- **No connection?** Press **Save XML file** and give the file to your accountant. In Tally: *Import → Transactions*.
- **Other software** (Busy, Marg, Zoho Books, Vyapar): use **Save Excel (CSV)**.
