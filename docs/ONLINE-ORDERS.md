# Online orders (Swiggy, Zomato and other apps)

TableBill keeps online orders apart from your own takeaway, so the bill, the
kitchen ticket, the reports and the day closing all show which app an order
came from and what the app's commission comes to.

## Switch it on

Settings → Bill, tax & discounts → *How you serve* → **Online orders**. List
the apps you use (Swiggy and Zomato are there already) and the commission %
each one takes. The % is used only to estimate commission in reports.

## Way 1 — type the order in (works for everyone)

Swiggy and Zomato give their order systems only to approved integration
partners, so the simplest way is the counter:

1. A new order arrives in the Swiggy / Zomato partner app.
2. In TableBill press **Online order**, choose the app and type its order
   number, e.g. `4417`.
3. Add the items and press **Kitchen** as usual. The ticket says *SWIGGY #4417*.
4. Print the bill and press **Paid online to Swiggy** (the customer paid in the app).

TableBill refuses the same order number twice, so an order can't be entered
twice by mistake.

## Way 2 — a connector sends orders in automatically

If you use an integration service that receives your Swiggy / Zomato orders
(or you write your own small program), it can send each order to TableBill:

1. Settings → Extensions → **New key**, tick **Add online orders**, copy the key.
2. The connector sends:

```http
POST http://<TableBill computer>:8765/api/v1/online-orders
Authorization: Bearer tbk_…
Content-Type: application/json

{
  "platform": "Swiggy",
  "order_ref": "4417",
  "items": [
    { "code": "PBM", "portion": "Full", "qty": 1, "addons": ["Extra butter"] },
    { "name": "Masala Chai", "qty": 2 },
    { "name": "Chef's special", "price": 25000, "qty": 1 }
  ],
  "send_kot": true,
  "bill_now": true,
  "customer_name": "Asha"
}
```

- `platform` must be one of the apps in Settings.
- Each item is found by `item_id`, its short `code`, or its `name`. An item not
  on the menu needs a `name` and a `price` (in paise: ₹250 = `25000`).
- `send_kot: true` sends the kitchen ticket at once.
- `bill_now: true` makes the bill and marks it **paid online**.
- If anything is wrong (an unknown item, a duplicate order number) nothing is
  saved and the reply explains why.

The reply has the order (and the bill, with `bill_now`). A ready-to-run
example is in `examples/extensions/online-orders/send_order.py`.

Keep the connector on the restaurant's network: TableBill only accepts
connections from this computer and the local Wi-Fi, never from the internet.
