#!/usr/bin/env python3
"""
Builds the printable guides from the same text as the in-app help:

  docs/manual/pdf/TableBill-User-Guide.pdf          (A4, every chapter, marked screenshots)
  docs/manual/pdf/TableBill-Counter-Cheat-Sheet.pdf (A4, one page to stick near the counter)
  docs/manual/pdf/TableBill-Waiter-Card.pdf         (A6 card for staff phones)

Run after tools/shots.py:  python3 docs/manual/tools/build_pdf.py [--chrome /path/to/chrome]
Needs: pip install playwright markdown
"""

import base64
import datetime
import re
import sys
from pathlib import Path

import markdown
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent
REPO = ROOT.parent.parent
OUT = ROOT / "pdf"
OUT.mkdir(exist_ok=True)
CHROME = sys.argv[sys.argv.index("--chrome") + 1] if "--chrome" in sys.argv else "/usr/bin/google-chrome"
VERSION = re.search(r'^version = "([^"]+)"', (REPO / "Cargo.toml").read_text(), re.M).group(1)
ICON = (REPO / "ui" / "public" / "icon.svg").read_text()

CSS = """
@page { size: A4; margin: 16mm 15mm 18mm; }
* { box-sizing: border-box; }
body { font-family: 'Segoe UI', 'Noto Sans', 'Helvetica Neue', Arial, sans-serif; font-size: 10.5pt; line-height: 1.5; color: #1b1b1b; }
h1 { font-size: 21pt; color: #c2410c; margin: 0 0 8pt; padding-bottom: 6pt; border-bottom: 2px solid #f3d9c9; page-break-before: always; }
h2 { font-size: 13.5pt; margin: 16pt 0 5pt; color: #222; page-break-after: avoid; }
p, li { margin: 0 0 5pt; }
ol, ul { padding-left: 18pt; margin: 0 0 6pt; }
img { display: block; max-width: 100%; max-height: 118mm; margin: 6pt auto 8pt; border: 1px solid #ddd; border-radius: 6px;
      box-shadow: 0 2px 8px rgba(0,0,0,.12); page-break-inside: avoid; }
table { border-collapse: collapse; width: 100%; margin: 6pt 0 10pt; font-size: 9.5pt; page-break-inside: avoid; }
th, td { border: 1px solid #ccc; padding: 4pt 6pt; text-align: left; vertical-align: top; }
th { background: #fbeee6; }
code { background: #f3f3f3; padding: 0 3pt; border-radius: 3px; font-size: 9pt; }
blockquote { margin: 8pt 0; padding: 6pt 10pt; background: #fff7ed; border-left: 4px solid #e8590c; border-radius: 0 6px 6px 0; }
strong { color: #000; }
.cover { height: 250mm; display: flex; flex-direction: column; justify-content: center; align-items: center; text-align: center; }
.cover svg { width: 46mm; height: 46mm; }
.cover h1 { border: none; page-break-before: avoid; font-size: 34pt; margin: 10mm 0 2mm; }
.cover .sub { font-size: 14pt; color: #555; }
.cover .meta { margin-top: 18mm; color: #777; font-size: 10pt; }
.toc { page-break-before: always; }
.toc h2 { font-size: 18pt; color: #c2410c; }
.toc ol { font-size: 12pt; line-height: 2; }
.legend { font-size: 9pt; color: #666; }
"""


def md_to_html(md: str) -> str:
    html = markdown.markdown(md, extensions=["tables", "sane_lists"])
    # Embed screenshots so the PDF is self-contained.
    def embed(m):
        p = ROOT / m.group(1)
        if not p.exists():
            return ""
        return 'src="data:image/jpeg;base64,' + base64.b64encode(p.read_bytes()).decode() + '"'
    return re.sub(r'src="(img/[^"]+)"', embed, html)


def guide_html() -> str:
    chapters = sorted(ROOT.glob("[0-9][0-9]-*.md"))
    titles = [re.search(r"^#\s+(.+)$", c.read_text(), re.M).group(1) for c in chapters]
    body = [
        f"""<div class="cover">{ICON}<h1>TableBill</h1><div class="sub">User guide</div>
        <div class="sub" style="font-size:11pt;margin-top:4mm">Free billing for restaurants and cafés</div>
        <div class="meta">Version {VERSION} · {datetime.date.today():%B %Y}<br>Windows · macOS · Linux · phones</div></div>""",
        '<div class="toc"><h2>Contents</h2><ol>' + "".join(f"<li>{re.sub(r'^[0-9]+\\.\\s*', '', t)}</li>" for t in titles) + "</ol>"
        '<p class="legend">Red numbered circles on the pictures match the numbered lists in the text.</p></div>',
    ]
    for c in chapters:
        body.append(md_to_html(c.read_text()))
    return f"<!doctype html><html><head><meta charset='utf-8'><style>{CSS}</style></head><body>{''.join(body)}</body></html>"


CHEAT = """<!doctype html><html><head><meta charset='utf-8'><style>
@page { size: A4; margin: 12mm; }
body { font-family: 'Segoe UI', 'Noto Sans', Arial, sans-serif; color: #1b1b1b; margin: 0; }
.head { display: flex; align-items: center; gap: 12px; border-bottom: 3px solid #e8590c; padding-bottom: 8px; }
.head svg { width: 18mm; height: 18mm; } .head h1 { margin: 0; font-size: 22pt; } .head p { margin: 0; color: #666; }
.grid { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: 12px; }
.box { border: 2px solid #eee; border-radius: 10px; padding: 10px 12px; break-inside: avoid; }
.box h2 { margin: 0 0 6px; font-size: 14pt; color: #c2410c; } .box ol { margin: 0; padding-left: 18px; font-size: 11pt; line-height: 1.55; }
.n { display: inline-block; background: #e8590c; color: #fff; border-radius: 50%; width: 22px; height: 22px; text-align: center; font-weight: 700; margin-right: 6px; }
.foot { margin-top: 12px; font-size: 10pt; color: #555; text-align: center; }
</style></head><body>
<div class="head">ICON<div><h1>TableBill · Counter cheat sheet</h1><p>Keep this near the counter</p></div></div>
<div class="grid">
<div class="box"><h2><span class="n">1</span>Take an order</h2><ol><li>Tap the table (or <b>New takeaway</b>).</li><li>Tap items on the menu. Half / Full asks which.</li><li>Use <b>−</b> / <b>+</b> to change quantity.</li><li>Tap an item for a kitchen note or discount.</li></ol></div>
<div class="box"><h2><span class="n">2</span>Kitchen</h2><ol><li>Press <b>Kitchen</b> to print new items.</li><li>Reduced items print <b>CANCEL</b> for the cook.</li><li>Orange edge on a table = not sent yet.</li></ol></div>
<div class="box"><h2><span class="n">3</span>Bill</h2><ol><li>Press <b>Print Bill</b>.</li><li>Add a discount (% or ₹) if allowed.</li><li>Service charge: switch off if the guest asks.</li><li>Press <b>Print Bill</b> again — the table is now free.</li><li>Separate bills? <b>Split bill</b> → choose the items.</li></ol></div>
<div class="box"><h2><span class="n">4</span>Payment</h2><ol><li>Customer scans the QR on the bill with any UPI app.</li><li>Check the money arrived, then press <b>UPI</b>.</li><li>Cash or card: press <b>Cash</b> / <b>Card</b>.</li><li>Part cash, part UPI? <b>Split payment</b>.</li><li>Swiggy / Zomato: <b>Paid online</b>.</li></ol></div>
<div class="box"><h2><span class="n">5</span>Wrong bill?</h2><ol><li>Bills → open the bill → <b>Revise bill</b>.</li><li>Fix the items, give a reason, print.</li><li>The old copy is kept automatically.</li><li>Already sent to Tally? Ask the owner for a <b>credit note</b>.</li></ol></div>
<div class="box"><h2><span class="n">6</span>End of day</h2><ol><li><b>Close day</b> — see the day's total sales.</li><li>Owner: count the cash → <b>Close the day</b>. The report prints; sign it.</li><li>Owner: <b>Send to Tally</b>.</li><li>Press <b>Lock</b> when you leave.</li></ol></div>
</div>
<div class="foot">Stuck? Press <b>?</b> on any screen · Printer problem? Settings → Printing → Print a test page · TableBill VERSION</div>
</body></html>"""

CARD = """<!doctype html><html><head><meta charset='utf-8'><style>
@page { size: A6; margin: 8mm; }
body { font-family: 'Segoe UI', 'Noto Sans', Arial, sans-serif; margin: 0; color: #1b1b1b; }
.head { display: flex; gap: 8px; align-items: center; } .head svg { width: 12mm; height: 12mm; } h1 { font-size: 15pt; margin: 0; }
ol { padding-left: 16px; font-size: 9.5pt; line-height: 1.38; margin: 8px 0; } .qr { border: 2px dashed #e8590c; border-radius: 8px; height: 30mm; display: flex;
align-items: center; justify-content: center; text-align: center; color: #c2410c; font-size: 9pt; padding: 6px; }
</style></head><body>
<div class="head">ICON<h1>Take orders on your phone</h1></div>
<ol>
<li>Connect to the restaurant's <b>staff Wi-Fi</b>.</li>
<li>Scan the QR code below with the camera.</li>
<li><b>First time only:</b> install the certificate as the page shows (Android: Chrome · iPhone/iPad: Safari), then tap <b>Ask for approval</b>. The owner approves it at the counter.</li>
<li>Tap your name and enter <b>your PIN</b>.</li>
<li>Tip: <b>Add to Home Screen</b> / <b>Install app</b>, so it opens like an app.</li>
</ol>
<div class="qr">Stick the QR code from<br>Settings → Waiter phones &amp; kitchen here</div>
</body></html>"""


def main():
    with sync_playwright() as p:
        b = p.chromium.launch(executable_path=CHROME, args=["--no-sandbox"])
        page = b.new_page()
        page.set_content(guide_html(), wait_until="load")
        page.pdf(path=str(OUT / "TableBill-User-Guide.pdf"), format="A4", print_background=True,
                 display_header_footer=True, header_template="<span></span>",
                 footer_template="<div style='font-size:8px;width:100%;text-align:center;color:#888'>TableBill user guide · page <span class='pageNumber'></span> of <span class='totalPages'></span></div>",
                 margin={"top": "16mm", "bottom": "18mm", "left": "15mm", "right": "15mm"})
        page.set_content(CHEAT.replace("ICON", ICON).replace("VERSION", VERSION))
        page.pdf(path=str(OUT / "TableBill-Counter-Cheat-Sheet.pdf"), format="A4", print_background=True)
        page.set_content(CARD.replace("ICON", ICON))
        page.pdf(path=str(OUT / "TableBill-Waiter-Card.pdf"), width="105mm", height="148mm", print_background=True)
        b.close()
    for f in sorted(OUT.glob("*.pdf")):
        print(f"{f.name}: {f.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
