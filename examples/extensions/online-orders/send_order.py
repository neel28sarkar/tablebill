#!/usr/bin/env python3
"""
Send one online order into TableBill — a starting point for a Swiggy /
Zomato connector. Run it on a computer on the restaurant's Wi-Fi.

  python3 send_order.py --key tbk_... [--host http://127.0.0.1:8765]

Make the key in TableBill: Settings → Extensions → New key → tick
"Add online orders". Switch on Settings → Online orders first.
"""

import argparse
import json
import urllib.error
import urllib.request

ORDER = {
    "platform": "Swiggy",
    "order_ref": "DEMO-1001",
    "items": [
        {"name": "Masala Chai", "qty": 2},
        {"name": "Chef's special", "price": 25000, "qty": 1},
    ],
    "send_kot": True,
    "bill_now": True,
    "customer_name": "Demo customer",
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--key", required=True, help="TableBill extension key (tbk_...)")
    ap.add_argument("--host", default="http://127.0.0.1:8765")
    a = ap.parse_args()
    req = urllib.request.Request(
        a.host.rstrip("/") + "/api/v1/online-orders",
        method="POST",
        data=json.dumps(ORDER).encode(),
        headers={"Authorization": "Bearer " + a.key, "Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            out = json.load(r)
    except urllib.error.HTTPError as e:
        print("TableBill said:", e.read().decode())
        raise SystemExit(1)
    o = out["order"]
    print(f"Added {o['table_name']} with {len(o['lines'])} items.")
    if out.get("bill"):
        print(f"Bill {out['bill']['number']} for ₹{out['bill']['total'] / 100:.2f}, paid online.")


if __name__ == "__main__":
    main()
