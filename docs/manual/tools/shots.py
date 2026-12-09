#!/usr/bin/env python3
"""
Takes the screenshots for the user guide from a running TableBill, with
numbered red markings, and saves them to docs/manual/img/.

  1. Start a fresh TableBill:   TABLEBILL_NO_KEYCHAIN=1 tablebill-server --data-dir /tmp/tb-manual --lan
  2. Run:                       python3 docs/manual/tools/shots.py [--chrome /path/to/chrome]

Needs: pip install playwright (and a Chrome / Chromium).
"""

import json
import sys
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

B = "http://127.0.0.1:8765"
OUT = Path(__file__).resolve().parent.parent / "img"
OUT.mkdir(exist_ok=True)
CHROME = sys.argv[sys.argv.index("--chrome") + 1] if "--chrome" in sys.argv else "/usr/bin/google-chrome"
MENU = """Category,Item,Portion,Price,Veg,Code
Beverages,Masala Chai,,30,veg,MC
Beverages,Cold Coffee,,120,veg,CC
Beverages,Fresh Lime Soda,,80,veg,FLS
Snacks,Veg Club Sandwich,,150,veg,VCS
Snacks,Chicken Momos,6 pcs,160,non-veg,CM
Snacks,Chicken Momos,10 pcs,240,non-veg,CM
Mains,Paneer Butter Masala,Half,160,veg,PBM
Mains,Paneer Butter Masala,Full,280,veg,PBM
Mains,Butter Chicken,Half,220,non-veg,BC
Mains,Butter Chicken,Full,380,non-veg,BC
Mains,Dal Makhani,,220,veg,DM
Rice & Breads,Jeera Rice,,140,veg,JR
Rice & Breads,Butter Naan,,50,veg,BN
Rice & Breads,Garlic Naan,,60,veg,GN
Desserts,Gulab Jamun,2 pcs,70,veg,GJ
"""

TOKEN = None


def api(method, path, body=None):
    req = urllib.request.Request(
        B + "/api" + path,
        method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"Content-Type": "application/json", **({"Authorization": "Bearer " + TOKEN} if TOKEN else {})},
    )
    raw = urllib.request.urlopen(req).read()
    return json.loads(raw) if raw[:1] in (b"{", b"[") else raw


MARK_JS = """
(marks) => {
  document.querySelectorAll('.tb-mark').forEach(e => e.remove());
  for (const m of marks) {
    const box = document.createElement('div');
    box.className = 'tb-mark';
    Object.assign(box.style, {position:'fixed', left:(m.x-5)+'px', top:(m.y-5)+'px', width:(m.w+10)+'px', height:(m.h+10)+'px',
      border:'3px solid #e03131', borderRadius:'10px', zIndex:99999, pointerEvents:'none', boxShadow:'0 0 0 2px rgba(255,255,255,.7)'});
    const n = document.createElement('div');
    n.className = 'tb-mark';
    n.textContent = m.n;
    const bx = Math.max(4, Math.min(innerWidth - 32, m.x - 18)), by = Math.max(4, Math.min(innerHeight - 32, m.y - 18));
    Object.assign(n.style, {position:'fixed', left:bx+'px', top:by+'px', width:'28px', height:'28px', borderRadius:'50%',
      background:'#e03131', color:'#fff', font:'700 15px/28px system-ui, sans-serif', textAlign:'center', zIndex:100000,
      boxShadow:'0 2px 6px rgba(0,0,0,.35)', border:'2px solid #fff'});
    document.body.append(box, n);
  }
}
"""


def mark(page, items):
    """items: list of (selector, number). Draws a red box and a numbered badge on each."""
    marks = []
    for sel, n in items:
        loc = page.locator(sel).first
        try:
            loc.wait_for(state="visible", timeout=4000)
            b = loc.bounding_box()
        except Exception:
            print("  ! not found:", sel)
            continue
        if b:
            marks.append({"x": b["x"], "y": b["y"], "w": b["width"], "h": b["height"], "n": n})
    page.evaluate(MARK_JS, marks)


def shot(page, name, marks=(), wait=0.4):
    time.sleep(wait)
    if marks:
        mark(page, marks)
        time.sleep(0.15)
    page.screenshot(path=str(OUT / f"{name}.jpg"), type="jpeg", quality=82)
    page.evaluate("document.querySelectorAll('.tb-mark').forEach(e => e.remove())")
    print("  saved", name)


def main():
    global TOKEN
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, args=["--no-sandbox"])
        ctx = browser.new_context(viewport={"width": 1280, "height": 800}, device_scale_factor=1.5)
        page = ctx.new_page()

        # ---- first setup ----
        page.goto(B)
        page.wait_for_selector("text=Welcome to TableBill")
        page.fill("input[placeholder='e.g. Chai Point']", "Chai Point Cafe")
        page.fill("input[placeholder='Owner / manager']", "Neel")
        pw = page.locator("input[type=password]")
        pw.nth(0).fill("4821")
        pw.nth(1).fill("4821")
        shot(page, "01-setup", [("form label:nth-of-type(1)", 1), (".grid2", 2), ("form .btn.primary", 3)])
        page.click("text=Continue")
        page.wait_for_selector("text=Your recovery key")
        shot(page, "02-recovery", [(".key", 1), ("button:has-text('Print')", 2), ("label.row", 3)])
        page.check("input[type=checkbox]")
        page.click("text=Continue")
        page.wait_for_selector("text=Quick setup")
        page.fill("input[placeholder='name@bank']", "demo@tablebill")
        page.click("text=Start using TableBill")
        page.wait_for_selector("text=Getting started")
        TOKEN = page.evaluate("localStorage.getItem('tablebill.token')")
        # Skip the automatic tour for the remaining shots.
        page.evaluate("Object.keys(localStorage).forEach(k => k.startsWith('tablebill.tour') || 0); localStorage.setItem('tablebill.tour.Chai Point Cafe.1','1')")

        # ---- data ----
        api("POST", "/menu/import", {"csv": MENU})
        s = api("GET", "/settings")
        s["business"].update({"address_line1": "14 Park Street", "city": "Kolkata", "pin": "700016", "state": "West Bengal",
                              "country": "India", "phone": "98300 12345", "footer": "Thank you! Visit again"})
        s["features"].update({"kot_enabled": True, "kitchen_screen": True, "service_charge_enabled": True})
        s["appearance"]["theme"] = "windows"
        api("PUT", "/settings", s)
        menu = {m["name"]: m for m in api("GET", "/menu")}

        def add(t, name, portion="", qty=1):
            return api("POST", f"/tables/{t}/items", {"item_id": menu[name]["id"], "portion": portion, "qty": qty})

        add(2, "Masala Chai", qty=3); add(2, "Veg Club Sandwich", qty=2)
        o5 = add(5, "Butter Chicken", "Full"); add(5, "Garlic Naan", qty=4); add(5, "Fresh Lime Soda", qty=2)
        api("POST", f"/orders/{o5['id']}/kot", {})
        add(7, "Cold Coffee", qty=2)
        o3 = add(3, "Paneer Butter Masala", "Full", 2); add(3, "Jeera Rice"); o3 = add(3, "Butter Naan", qty=4)
        api("POST", f"/lines/{o3['lines'][0]['id']}", {"discount": {"type": "percent", "value": 1000}})
        ta = api("POST", "/takeaway")
        add(ta["table_id"], "Chicken Momos", "6 pcs", 2); add(ta["table_id"], "Cold Coffee")

        page.goto(B + "/#/")
        page.wait_for_selector("text=Getting started")
        page.reload()
        page.wait_for_selector("[data-tour='table-tile']")
        shot(page, "10-tables", [("[data-tour='nav']", 1), ("[data-tour='checklist']", 2), ("[data-tour='table-tile']", 3),
                                 ("[data-tour='practice']", 4), ("[data-tour='help-button']", 5), ("[data-tour='takeaway']", 6)])
        page.evaluate("window.scrollTo(0, 0)")
        page.locator(".content").evaluate("e => e.scrollTo(0, e.scrollHeight)")
        shot(page, "25-takeaway", [("[data-tour='takeaway']", 1), (".tile.takeaway", 2)])

        page.goto(B + "/#/table/3")
        page.wait_for_selector("text=Print Bill")
        shot(page, "11-order", [("[data-tour='menu-search']", 1), ("[data-tour='menu-cats']", 2), ("[data-tour='menu-items']", 3),
                                ("[data-tour='order-lines']", 4), ("[data-tour='btn-kitchen']", 5), ("[data-tour='btn-bill']", 6),
                                ("[data-tour='order-tools']", 7)])
        page.click(".lmain >> nth=0")
        page.wait_for_selector("text=Discount on this item")
        shot(page, "12-line-discount", [(".dialog .lbl:has-text('Discount on this item')", 1)])
        page.click(".dialog footer .btn:has-text('Cancel')")

        page.click("[data-tour='btn-bill']")
        page.wait_for_selector("text=Discount on the whole bill")
        page.click(".dialog .seg button:has-text('%')")
        page.fill(".dialog input[placeholder='10']", "5")
        page.fill(".dialog .grid2 input >> nth=1", "9876543210")
        time.sleep(0.6)
        shot(page, "13-bill-dialog", [(".dialog .lbl:has-text('whole bill')", 1), (".dialog .switch", 2), (".dialog .grid2", 3),
                                      (".dialog .summary", 4), (".dialog footer .btn.primary", 5)])
        page.click(".dialog footer .btn.primary")
        page.wait_for_selector("text=Payment received by")
        time.sleep(0.8)
        shot(page, "14-payment", [(".upi", 1), (".paygrid", 2), (".dialog .section-title:has-text('Share') + .row", 3),
                                  (".dialog .section-title:has-text('Correct') + .row", 4)])
        page.click(".paygrid button:has-text('Cash')")
        time.sleep(0.5)
        page.click(".dialog footer .btn.primary")

        # Revise the bill: remove a naan, add a reason.
        page.goto(B + "/#/bills/1")
        page.wait_for_selector("text=Correct this bill")
        page.click("button:has-text('Revise bill')")
        page.wait_for_selector("text=Reason for the change")
        page.locator(".dialog tbody tr >> nth=2").locator("button[title='One less']").click()
        page.select_option(".dialog select.grow", index=3)
        page.click(".dialog button:has-text('Add')")
        page.fill(".dialog input[placeholder^='e.g. Service charge']", "One naan returned, Cold Coffee added")
        time.sleep(0.8)
        shot(page, "16-revise", [(".dialog .card:has(table)", 1), (".dialog .row:has(select.grow)", 2), (".dialog .grid2", 3),
                                 (".dialog label:has-text('Reason')", 4), (".dialog .compare", 5)])
        page.click(".dialog footer .btn.primary")
        time.sleep(1)
        page.goto(B + "/#/bills")
        page.wait_for_selector("table.tbl")
        shot(page, "15-bills", [("[data-tour='bill-filters'] > .row", 1), ("[data-tour='bill-filters'] .seg", 2),
                                ("[data-tour='bill-search']", 3), ("td .badge.warn", 4)])
        page.click("tr.click >> nth=0")
        page.wait_for_selector("text=Copies:")
        page.click(".dialog .seg button:has-text('Original')")
        time.sleep(0.8)
        shot(page, "17-copies", [(".dialog .seg", 1), (".warnnote", 2), (".paper", 3)])

        page.goto(B + "/#/menu")
        page.wait_for_selector("[data-tour='menu-add']")
        shot(page, "18-menu", [("[data-tour='menu-categories']", 1), ("[data-tour='menu-add']", 2), ("[data-tour='menu-import']", 3),
                               ("table.tbl", 4)])

        page.goto(B + "/#/settings/printing")
        page.wait_for_selector("text=Paper width")
        shot(page, "19-printing", [(".lbl:has-text('Paper width') .seg", 1), (".card:has-text('Print dialog') .seg", 2),
                                   ("button:has-text('Print a test page')", 3), (".section-title:has-text('Options')", 4)])

        s = api("GET", "/settings"); s["devices"]["lan_enabled"] = True; api("PUT", "/settings", s)
        page.goto(B + "/#/settings/devices")
        page.wait_for_selector("text=Allow phones")
        page.reload()
        page.wait_for_selector("text=Allow phones")
        time.sleep(1)
        shot(page, "20-waiter-setup", [(".switch", 1), (".qrprev", 2), ("div.qrprev + div.stack", 3),
                                       (".section-title:has-text('Phones and tablets')", 4)])

        page.goto(B + "/#/reports")
        page.wait_for_selector("text=Items sold")
        shot(page, "22-reports", [("[data-tour='report-range']", 1), ("[data-tour='report-actions']", 2), ("[data-tour='tally-card']", 3),
                                  (".cols > .card >> nth=0", 4), (".cols > .card >> nth=1", 5)])
        page.goto(B + "/#/settings/accounting")
        page.wait_for_selector("text=Ledger names")
        shot(page, "23-tally-settings", [(".card:has-text('Tally address')", 1), (".card:has-text('One voucher per bill')", 2),
                                         (".card:has-text('Output CGST')", 3)])
        page.goto(B + "/#/settings/security")
        page.wait_for_selector("text=Back up now")
        page.click("button:has-text('Back up now')")
        time.sleep(1)
        shot(page, "24-backup", [(".switch:has-text('Back up automatically')", 1), (".row:has(button:has-text('Back up now'))", 2),
                                 (".list.small", 3), (".card:has-text('Show recovery key')", 4)])

        # ---- phone ----
        phone = browser.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=2)
        phone.add_init_script(f"localStorage.setItem('tablebill.token','{TOKEN}'); localStorage.setItem('tablebill.tour.Chai Point Cafe.1','1')")
        pp = phone.new_page()
        s = api("GET", "/settings"); s["appearance"]["theme"] = "macos"; api("PUT", "/settings", s)
        pp.goto(B + "/#/table/5")
        pp.wait_for_selector("button.fab")
        shot(pp, "21-phone", [("[data-tour='menu-items']", 1), ("button.fab", 2), (".tabbar", 3)])
        s = api("GET", "/settings"); s["appearance"]["theme"] = "auto"; api("PUT", "/settings", s)

        # ---- kitchen screen (tablet signed in as Kitchen) ----
        api("POST", "/users", {"name": "Kitchen", "role": "kitchen", "pin": "7788"})
        kid = [u for u in api("GET", "/users") if u["role"] == "kitchen"][0]["id"]
        add(2, "Masala Chai")
        order2 = add(2, "Veg Club Sandwich")
        api("POST", f"/lines/{order2['lines'][-1]['id']}", {"qty": order2['lines'][-1]['qty'], "note": "no onion"})
        api("POST", f"/orders/{order2['id']}/kot", {})
        add(5, "Butter Naan", qty=2)
        api("POST", f"/orders/{o5['id']}/kot", {})
        ktoken = api("POST", "/login", {"user_id": kid, "pin": "7788"})["token"]
        tab = browser.new_context(viewport={"width": 1180, "height": 760})
        tab.add_init_script(f"localStorage.setItem('tablebill.token','{ktoken}')")
        kp = tab.new_page()
        kp.goto(B + "/")
        kp.wait_for_selector(".kstart")
        kp.click(".kstart")
        kp.wait_for_selector(".kot")
        time.sleep(1)
        shot(kp, "22-kitchen", [(".kot >> nth=0", 1), (".kot .wait >> nth=0", 2), (".tags:has-text('ADD')", 3),
                                ("button.ready >> nth=0", 4)])
        browser.close()


if __name__ == "__main__":
    main()
