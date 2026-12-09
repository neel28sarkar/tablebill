// What every screen does, in plain words. Used by the "?" help panel and the
// guided tours. The full manual (docs/manual) says the same things in more detail.

export interface HelpItem {
  label: string;
  text: string;
  /** CSS selector of the thing being described (used by "Show me"). */
  target?: string;
}
export interface ScreenHelp {
  title: string;
  intro: string;
  items: HelpItem[];
}

export const SCREEN_HELP: Record<string, ScreenHelp> = {
  floor: {
    title: 'Tables',
    intro: 'Your dining room at a glance. Tap a table to take an order or make its bill.',
    items: [
      { label: 'Table tiles', text: 'White = free. Coloured = occupied, with the amount so far and how long the guests have been seated.', target: '[data-tour="table-tile"]' },
      { label: 'Orange edge', text: 'Items on this table have not been sent to the kitchen yet (only when Kitchen tickets is on).', target: '[data-tour="legend"]' },
      { label: 'Getting started', text: 'The checklist shows what is left to set up. It disappears when everything is done.', target: '[data-tour="checklist"]' },
      { label: 'New takeaway', text: 'Starts an order with no table. It gets a token number for the day (Takeaway #12), shown on the bill and kitchen ticket.', target: '[data-tour="takeaway"]' },
      { label: 'Areas', text: 'Tables can be grouped into areas like AC hall or Terrace — set this in Settings → Tables.' },
      { label: 'Online order', text: 'An order from Swiggy, Zomato or another app: choose the app, type its order number, add the items. Switch it on in Settings → Bill, tax & discounts.' },
      { label: 'Booked tables', text: 'With Table bookings on, a free table shows the next booking (time, name, guests) until the guests are seated.' },
    ],
  },
  day: {
    title: 'Day closing',
    intro: 'The whole day at a glance — total sales, how it was paid, where it came from — and the cash drawer. The owner closes the day at night.',
    items: [
      { label: 'Total sales', text: 'Net sales for the business day, the number of bills, the average bill and the first and last bill numbers.' },
      { label: 'How it was paid', text: 'Cash, UPI, Card and Online. A bill paid in parts counts each part under its own mode.' },
      { label: 'Cash drawer', text: 'Enter the opening cash; record money taken out (milk, gas) or put in (change from the bank). TableBill works out what should be in the drawer.' },
      { label: 'Close the day', text: 'Count the cash and type it in. TableBill shows if the drawer is short or has extra, saves the closing, makes a backup and prints the day-closing report.' },
      { label: 'Reopen', text: 'A late bill? The owner can reopen the day (with a reason) and close it again.' },
      { label: 'After midnight', text: 'The business day starts at 4 am by default, so a 1 am bill counts towards the evening before. Change it in Settings → Bill, tax & discounts → Day closing.' },
    ],
  },
  bookings: {
    title: 'Table bookings',
    intro: 'Who is coming when, at which table. Seat them in one tap when they arrive.',
    items: [
      { label: 'New booking', text: 'Name, mobile, date, time, guests and (if you know it) the table. A table is held for 90 minutes either side of the time.' },
      { label: 'Seat', text: 'The guests are here: their table opens with the number of guests filled in. If the table is busy, choose another.' },
      { label: 'No-show / cancel', text: 'Marks the booking; it stays in the list. Undo puts it back.' },
    ],
  },
  order: {
    title: 'Taking an order',
    intro: 'Tap items on the menu to add them to this table. Everything is saved as you tap — nothing is lost if the power goes off.',
    items: [
      { label: 'Menu', text: 'Tap an item to add one. Items with portions (Half / Full) or extras (Extra cheese) ask which ones.', target: '[data-tour="menu-items"]' },
      { label: 'Search', text: 'Type part of a name or the short code (e.g. PBM) to find an item quickly.', target: '[data-tour="menu-search"]' },
      { label: 'Categories', text: 'Show only one section of the menu. "Other item" adds something not on the menu, with its own price.', target: '[data-tour="menu-cats"]' },
      { label: 'Order', text: 'Use − and + to change quantities. Tap an item name to add a kitchen note or a discount.', target: '[data-tour="order-lines"]' },
      { label: 'Kitchen', text: 'Sends only the new items to the kitchen printer. Reducing an item later prints a CANCEL line.', target: '[data-tour="btn-kitchen"]' },
      { label: 'Print Bill', text: 'Choose any whole-bill discount or service charge, then print. The table becomes free. "Split bill" bills only the items you choose; the rest stays for the next bill.', target: '[data-tour="btn-bill"]' },
      { label: 'Move / merge / clear', text: 'Move the order to another table, merge another table’s order into this one, or clear the table without a bill (with a reason).', target: '[data-tour="order-tools"]' },
    ],
  },
  bills: {
    title: 'Bills',
    intro: 'Every bill, by day. Open a bill to take payment, print it again, share it, revise it or cancel it.',
    items: [
      { label: 'Day and filters', text: 'Pick a day, or show only unpaid, paid or cancelled bills.', target: '[data-tour="bill-filters"]' },
      { label: 'Search', text: 'Find a bill by its number, the customer’s mobile number or the table.', target: '[data-tour="bill-search"]' },
      { label: 'Payment', text: 'Open a bill and press Cash, UPI or Card when the money is received. "Split payment" takes it in parts — e.g. cash + UPI, or each guest pays a share.' },
      { label: 'Revise', text: 'Correct a wrong charge. The old copy is kept, marked "replaced", and a new copy prints as "Rev 1". Allowed until the bill is sent to accounting (Settings → Bill, tax & discounts).' },
      { label: 'Credit note', text: 'After a bill is sent to accounting, give money back with a credit note instead of changing the bill.' },
      { label: 'Cancel', text: 'Owner only, with a reason. The bill stays in the records and is left out of sales.' },
    ],
  },
  reports: {
    title: 'Reports and accounting',
    intro: 'Sales for any period, and sending bills to Tally or your accountant.',
    items: [
      { label: 'Period', text: 'Today, yesterday, this week, this month, or any dates.', target: '[data-tour="report-range"]' },
      { label: 'Summary', text: 'Items total, discounts, service charge, GST, revised bills, credit notes and net sales.' },
      { label: 'Print / Excel', text: 'Print the day-end report on the receipt printer, or save every bill as a CSV file for Excel.', target: '[data-tour="report-actions"]' },
      { label: 'Send to Tally', text: 'Sends the bills and credit notes of this period that have not been sent yet. Set ledger names first in Settings → Accounting (Tally).', target: '[data-tour="tally-card"]' },
    ],
  },
  menu: {
    title: 'Menu',
    intro: 'Everything on your menu card, with prices. Changes show on every device at once.',
    items: [
      { label: 'Categories', text: 'Sections of the menu (Starters, Mains…). Use + to add one and the pencil to rename.', target: '[data-tour="menu-categories"]' },
      { label: 'Add item', text: 'Name, category, veg / non-veg, short code and price. Add portions for Half / Full or Small / Large.', target: '[data-tour="menu-add"]' },
      { label: 'Import', text: 'Bring the whole menu from Excel or Google Sheets as a CSV file.', target: '[data-tour="menu-import"]' },
      { label: 'Hide an item', text: 'Open it and switch off "Show on the menu" when it is not available. Old bills keep their names and prices.' },
    ],
  },
  settings: {
    title: 'Settings',
    intro: 'Set TableBill up the way your restaurant works. Changes apply on every device after you press Save.',
    items: [
      { label: 'Restaurant', text: 'Name, address, GSTIN and FSSAI number printed on the bill.' },
      { label: 'Bill, tax & discounts', text: 'GST, service charge, discounts, kitchen tickets, rounding, bill numbers and who may revise bills.' },
      { label: 'UPI payments', text: 'Your UPI ID (read it from your QR picture) and whether it is personal or business.' },
      { label: 'Printing', text: 'Paper width and printers. Always print a test page after changing.' },
      { label: 'Accounting (Tally)', text: 'Tally address and ledger names for sending bills.' },
      { label: 'Waiter phones & kitchen', text: 'Let phones and tablets on your Wi-Fi take orders or show the kitchen screen. Encrypted; you approve each phone once.' },
      { label: 'Backup & security', text: 'Daily backups, restore, your recovery key and the activity log.' },
    ],
  },
  kitchen: {
    title: 'Kitchen screen',
    intro: 'Every KOT appears here as soon as it is sent, with a chime.',
    items: [
      { label: 'Ready', text: 'Tap when the food is ready; the waiter and the counter are told.' },
      { label: 'Timer', text: 'How long the KOT has waited. Orange after 15 minutes, red after 25.' },
      { label: 'ADD / CANCEL', text: 'ADD is extra food for the same table. CANCEL lines are struck through in red.' },
      { label: 'Undo / Served', text: 'Undo puts a ticket back if Ready was tapped by mistake; Served clears it.' },
    ],
  },
  help: {
    title: 'Help',
    intro: 'The full user guide, tours and practice mode.',
    items: [],
  },
};

export interface TourStep {
  route?: string;
  target?: string;
  title: string;
  text: string;
}

export const OWNER_TOUR: TourStep[] = [
  { route: '/', title: 'Welcome to TableBill 👋', text: 'This short tour shows where everything is. It takes one minute. You can replay it any time from Help.' },
  { route: '/', target: '[data-tour="nav"]', title: 'Main sections', text: 'Tables for taking orders, Bills for payments and corrections, Reports for sales and Tally, Menu and Settings.' },
  { route: '/', target: '[data-tour="checklist"]', title: 'Getting started', text: 'These steps finish setting up your restaurant. Each one ticks itself when it is done.' },
  { route: '/', target: '[data-tour="table-tile"]', title: 'Your tables', text: 'Tap a table to open it. Free tables are white; occupied tables show the amount and time.' },
  { route: '/', target: '[data-tour="takeaway"]', title: 'Takeaway', text: 'For parcels and counter orders with no table. Each one gets a token number for the day.' },
  { route: '/menu', target: '[data-tour="menu-add"]', title: 'Your menu', text: 'Add items here, or Import your whole menu from Excel.' },
  { route: '/settings/printing', target: '[data-tour="settings-main"]', title: 'Printer', text: 'Choose paper width and printer, then press "Print a test page".' },
  { route: '/', target: '[data-tour="help-button"]', title: 'Help is always here', text: 'Press ? on any screen to see what each part does, with a "Show me" for every item.' },
  { route: '/', target: '[data-tour="practice"]', title: 'Practice safely', text: 'Practice mode is a pretend restaurant for training staff. Nothing there is real or counted.' },
];

export const STAFF_TOUR: TourStep[] = [
  { route: '/', title: 'Welcome to TableBill 👋', text: 'A quick look at taking orders and printing bills.' },
  { route: '/', target: '[data-tour="table-tile"]', title: 'Tables', text: 'Tap a table to take its order.' },
  { route: '/', target: '[data-tour="takeaway"]', title: 'Takeaway', text: 'For parcels and counter orders: press New takeaway.' },
  { route: '/', target: '[data-tour="help-button"]', title: 'Help', text: 'Press ? on any screen to see what each button does.' },
  { route: '/', target: '[data-tour="practice"]', title: 'Practice', text: 'Try everything in Practice mode first — nothing there is real.' },
];
