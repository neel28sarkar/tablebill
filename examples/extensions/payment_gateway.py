#!/usr/bin/env python3
"""
Example TableBill extension: a payment-gateway bridge (Python 3.9+, standard library only).

It shows the two halves every payment extension needs:

  1. Receive TableBill webhooks (bill.created) and check their signature.
     -> here you would create a payment link / dynamic QR with your gateway.
  2. When the gateway confirms the payment, mark the bill paid in TableBill.
     -> simulated with:  POST /gateway/paid  {"bill_id": 42, "payment_id": "pay_123", "amount": 45360}

Setup in TableBill (Settings -> Extensions):
  * New extension key, permissions: bills:read, payments:write  -> TABLEBILL_KEY
  * New webhook, address http://localhost:9900/tablebill, event bill.created -> TABLEBILL_WEBHOOK_SECRET

Run:
  TABLEBILL_KEY=tbk_... TABLEBILL_WEBHOOK_SECRET=whsec_... python3 payment_gateway.py
"""

import hashlib
import hmac
import json
import os
import urllib.request
from http.server import BaseHTTPRequestHandler, HTTPServer

TABLEBILL = os.environ.get("TABLEBILL_URL", "http://127.0.0.1:8765")
KEY = os.environ["TABLEBILL_KEY"]
SECRET = os.environ["TABLEBILL_WEBHOOK_SECRET"].encode()
seen = set()  # delivery ids already handled (retries repeat the same id)


def tablebill(method, path, body=None):
    req = urllib.request.Request(
        TABLEBILL + path,
        method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": "Bearer " + KEY, "Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=10) as r:
        return json.loads(r.read())


def signature_ok(raw: bytes, header: str) -> bool:
    expected = "sha256=" + hmac.new(SECRET, raw, hashlib.sha256).hexdigest()
    return hmac.compare_digest(expected, header or "")


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))

        if self.path == "/tablebill":
            if not signature_ok(raw, self.headers.get("X-TableBill-Signature")):
                return self.reply(401, {"error": "bad signature"})
            delivery = self.headers.get("X-TableBill-Delivery")
            if delivery in seen:
                return self.reply(200, {"ok": True, "duplicate": True})
            seen.add(delivery)
            event = json.loads(raw)
            if event["event"] == "bill.created":
                bill = event["data"]["bill"]
                rupees = bill["total"] / 100
                # Real extension: create a payment link with your gateway here,
                # passing bill["number"] as the order reference.
                print(f"New bill {bill['number']} for Rs {rupees:.2f} (id {bill['id']})")
            return self.reply(200, {"ok": True})

        if self.path == "/gateway/paid":
            # Real extension: this is your gateway's webhook. Verify ITS signature here.
            p = json.loads(raw)
            bill = tablebill(
                "POST",
                f"/api/v1/bills/{p['bill_id']}/payments",
                {"mode": "upi", "reference": p["payment_id"], "amount": p["amount"]},
            )
            print(f"Bill {bill['number']} is now {bill['status']}")
            return self.reply(200, {"ok": True})

        self.reply(404, {"error": "not found"})

    def reply(self, code, obj):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    info = tablebill("GET", "/api/v1/info")
    print(f"Connected to {info['business']['name']} (TableBill {info['version']}) as '{info['extension']}'")
    HTTPServer(("127.0.0.1", 9900), Handler).serve_forever()
