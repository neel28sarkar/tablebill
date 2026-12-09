# Extending TableBill

TableBill keeps a small, dependable core: tables, menu, orders, bills, printing, UPI QR, PDF, backups. Everything else plugs in from the outside, through:

1. the **extension REST API** (`/api/v1/...`), which an extension calls with a key the owner creates, and
2. **webhooks**: TableBill calls *your* address when something happens.

An extension can be written in any language and can run anywhere: on the same computer, on a server or as a cloud function. It never needs to change TableBill's code, so restaurants can update TableBill without breaking extensions.

> **API version: 1.** Fields may be added within version 1. Anything that would break an extension gets a new version (`/api/v2`), and version 1 keeps working alongside it.

---

## 1. Getting a key

The owner opens **Settings → Extensions → New extension key**, names it (e.g. *Razorpay payments*) and ticks only the permissions it needs:

| Permission | Allows |
|---|---|
| `menu:read` | Read the menu, categories and tables (with live totals) |
| `orders:read` | Read open orders |
| `orders:write` | Add online orders (see [ONLINE-ORDERS.md](ONLINE-ORDERS.md)) |
| `bills:read` | Read bills and download bill PDFs |
| `payments:write` | Mark a bill as paid (the amount must match exactly) |
| `reports:read` | Read sales reports |

The key looks like `tbk_…` and is shown **once**. TableBill stores only a hash of it. The owner can revoke it at any time.

Every request sends it as a bearer token:

```
Authorization: Bearer tbk_1f2e…
```

TableBill listens on `http://127.0.0.1:8765` (the next free port if that one is taken). It is also on `http://<computer's Wi-Fi IP>:8765` when **Settings → Waiter phones** is on. An extension on another machine must therefore be on the same network, or connect through a tunnel the restaurant sets up.

## 2. Money and time

- **Amounts are integers in paise**: `45360` means ₹453.60. There are never floats.
- **Percentages are basis points**: `500` means 5%, `250` means 2.5%.
- **Times** are RFC 3339 with the local offset: `2026-12-08T21:14:05+05:30`.

## 3. Endpoints

| Method & path | Permission | Returns |
|---|---|---|
| `GET /api/v1/info` | any | App version, API version, this key's name and permissions, business name and GSTIN |
| `GET /api/v1/menu` | `menu:read` | `{ categories: [...], items: [...] }` |
| `GET /api/v1/tables` | `menu:read` | Tables with live status: `order_id`, `amount`, `items`, `pending_kot` |
| `GET /api/v1/orders` | `orders:read` | Open orders with their lines |
| `POST /api/v1/online-orders` | `orders:write` | Add a Swiggy / Zomato / other app order (with KOT and paid bill if asked) |
| `GET /api/v1/bills?from=&to=&status=` | `bills:read` | Bills in a time range (default: today). `status` = `unpaid` \| `paid` \| `cancelled` |
| `GET /api/v1/bills/{id}` | `bills:read` | One bill |
| `GET /api/v1/bills/by-number/{number}` | `bills:read` | One bill by its number (URL-encode `/`) |
| `GET /api/v1/bills/{id}/pdf` | `bills:read` | The bill as a PDF (thermal-receipt size) |
| `POST /api/v1/bills/{id}/payments` | `payments:write` | Marks the bill paid. Body below |
| `GET /api/v1/reports/sales?from=&to=` | `reports:read` | Sales summary, payment modes, items sold, cancellations |

### Recording a payment

```http
POST /api/v1/bills/42/payments
Content-Type: application/json
Authorization: Bearer tbk_…

{ "mode": "upi", "reference": "pay_NyX81Kj2", "amount": 45360 }
```

- `mode`: `cash` · `upi` · `card` · `other`
- `amount` **must equal** the bill total in paise. Otherwise the call fails with `422`, so a partial or wrong payment can never close a bill.
- The extension's name is stored as the payment provider, and the activity log records it.
- A cancelled or already-paid bill returns `409`.

### A bill

```json
{
  "id": 42,
  "number": "26-27/0042",
  "table_name": "T3",
  "created_at": "2026-12-08T21:14:05+05:30",
  "lines": [
    { "name": "Paneer Butter Masala", "portion": "Full", "qty": 2, "unit_price": 28000,
      "discount": 5600, "discount_bp": 1000, "amount": 50400 }
  ],
  "subtotal": 90000, "item_discount": 5600, "discount": 4220, "discount_label": "Discount 5%",
  "service_charge": 0, "service_charge_bp": 0,
  "taxable": 80180, "cgst": 2005, "sgst": 2004, "gst_rate_bp": 500, "prices_include_gst": false,
  "round_off": 11, "total": 84200,
  "status": "unpaid", "payment_mode": null, "payment_ref": null, "payment_provider": null,
  "customer_name": null, "customer_phone": "9876543210"
}
```

### Errors

Errors are JSON: `{ "error": "<kind>", "message": "<plain words>" }`. The status codes are `401` (bad or revoked key), `403` / `422` (permission missing or invalid input), `404`, `409` (conflict, e.g. already paid) and `429` (too many bad keys from one address).

## 4. Webhooks

The owner adds a webhook in **Settings → Extensions → New webhook**: a name, an address and the events to send. The address must be `https://…`, or `http://localhost…` for an extension running on the same computer.

TableBill `POST`s JSON like this:

```json
{
  "id": "evt_9b1c…",
  "event": "bill.created",
  "at": "2026-12-08T21:14:05+05:30",
  "api_version": 1,
  "data": { "bill": { … } }
}
```

with headers:

| Header | |
|---|---|
| `X-TableBill-Event` | Event name |
| `X-TableBill-Delivery` | Unique id, the same on retries, so you can ignore duplicates |
| `X-TableBill-Signature` | `sha256=<hex HMAC-SHA256 of the raw body, keyed with the webhook secret>` |

**Always verify the signature** with a constant-time comparison before trusting a webhook. Deliveries come from a background queue: a failure is retried after 2 s and 10 s, and billing is never slowed down by a slow extension.

| Event | `data` | Typical use |
|---|---|---|
| `order.updated` | `{ order }` or `{ order_id, table_id, status }` | Kitchen display, live dashboards |
| `kot.sent` | `{ order_id, table, kot_no, lines }` | Kitchen display, KOT to a second printer |
| `bill.created` | `{ bill }` | Start a payment, sync to accounting |
| `bill.paid` | `{ bill }` | Loyalty points, accounting |
| `bill.cancelled` | `{ bill }` | Reverse in accounting |
| `bill.share_requested` | `{ channel, phone, bill, pdf_path }` | **WhatsApp / SMS senders** (see below) |
| `menu.updated`, `tables.updated`, `settings.updated` | `{}` or the changed item | Sync menus to online ordering |
| `*` | everything | Logging |

### Taking over "Send on WhatsApp"

If any active webhook subscribes to `bill.share_requested`, pressing **WhatsApp** on a bill does *not* open WhatsApp. TableBill sends this event instead, and the cashier sees *"Sent by your WhatsApp extension"*. Your extension then:

1. downloads `pdf_path` (`GET /api/v1/bills/{id}/pdf`, permission `bills:read`), and
2. sends it with the WhatsApp Business / Cloud API (or any SMS gateway) to `phone`. It is digits only, with country code, e.g. `919876543210`.

The restaurant's own WhatsApp Business account and API costs belong to the extension. TableBill never holds them.

### Payment gateways

A typical flow:

1. Subscribe to `bill.created`. Create a payment link or dynamic QR with your gateway for `bill.total` (paise), using `bill.number` as the reference.
2. When the gateway confirms the payment (its own webhook to you), call `POST /api/v1/bills/{id}/payments` with `mode`, the gateway's payment id as `reference`, and the exact `amount`.
3. The bill turns **Paid** on every screen instantly.

## 5. Examples

- [`examples/extensions/payment_gateway.py`](../examples/extensions/payment_gateway.py): verifies TableBill webhooks and records gateway payments (Python, standard library only).
- [`examples/extensions/whatsapp_sender.mjs`](../examples/extensions/whatsapp_sender.mjs): sends bill PDFs with the WhatsApp Cloud API (Node.js 20+, no packages).

## 6. Rules for extensions

- Ask only for the permissions you need.
- Never ask the owner for their TableBill PIN or recovery key.
- Store the extension key and webhook secret like passwords.
- Treat bills as read-only facts. The only change an extension can make is recording a payment.
- If you publish an extension, open a pull request adding it to [`docs/EXTENSIONS-LIST.md`](EXTENSIONS-LIST.md).

## 7. Changing the core instead

Some features belong in the core: new bill fields, printer languages, languages of the interface. Open an issue first to agree the design, then see [ARCHITECTURE.md](ARCHITECTURE.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).
