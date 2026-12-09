// Example TableBill extension: send bill PDFs on WhatsApp with Meta's WhatsApp Cloud API.
// Node.js 20+, no packages needed.
//
// TableBill (Settings -> Extensions):
//   * Extension key with permission bills:read            -> TABLEBILL_KEY
//   * Webhook http://localhost:9901/tablebill, event bill.share_requested -> TABLEBILL_WEBHOOK_SECRET
// WhatsApp Cloud API (developers.facebook.com):
//   * WA_TOKEN (access token) and WA_PHONE_ID (phone number id)
//
// Once the webhook exists, the WhatsApp button on every bill sends the PDF
// through this extension instead of opening WhatsApp on the counter PC.
//
// Run: TABLEBILL_KEY=... TABLEBILL_WEBHOOK_SECRET=... WA_TOKEN=... WA_PHONE_ID=... node whatsapp_sender.mjs

import { createServer } from 'node:http';
import { createHmac, timingSafeEqual } from 'node:crypto';

const TABLEBILL = process.env.TABLEBILL_URL ?? 'http://127.0.0.1:8765';
const { TABLEBILL_KEY, TABLEBILL_WEBHOOK_SECRET, WA_TOKEN, WA_PHONE_ID } = process.env;
const GRAPH = `https://graph.facebook.com/v21.0/${WA_PHONE_ID}`;

function signatureOk(raw, header = '') {
  const expected = Buffer.from('sha256=' + createHmac('sha256', TABLEBILL_WEBHOOK_SECRET).update(raw).digest('hex'));
  const got = Buffer.from(header);
  return got.length === expected.length && timingSafeEqual(got, expected);
}

async function sendBill(bill, phone) {
  // 1. Get the PDF from TableBill.
  const pdf = await fetch(`${TABLEBILL}/api/v1/bills/${bill.id}/pdf`, {
    headers: { Authorization: `Bearer ${TABLEBILL_KEY}` },
  });
  if (!pdf.ok) throw new Error('TableBill PDF: ' + pdf.status);
  const fileName = `Bill-${bill.number.replace(/[^\w-]/g, '-')}.pdf`;

  // 2. Upload it to WhatsApp.
  const form = new FormData();
  form.append('messaging_product', 'whatsapp');
  form.append('file', new Blob([await pdf.arrayBuffer()], { type: 'application/pdf' }), fileName);
  const up = await fetch(`${GRAPH}/media`, { method: 'POST', headers: { Authorization: `Bearer ${WA_TOKEN}` }, body: form });
  const { id: mediaId } = await up.json();

  // 3. Send it. (Outside the 24-hour customer window WhatsApp needs an approved template instead.)
  const total = (bill.total / 100).toFixed(2);
  const res = await fetch(`${GRAPH}/messages`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${WA_TOKEN}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({
      messaging_product: 'whatsapp',
      to: phone,
      type: 'document',
      document: { id: mediaId, filename: fileName, caption: `Your bill ${bill.number} for ₹${total}. Thank you!` },
    }),
  });
  if (!res.ok) throw new Error('WhatsApp: ' + (await res.text()));
}

createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const raw = Buffer.concat(chunks);
  if (req.url !== '/tablebill' || !signatureOk(raw, req.headers['x-tablebill-signature'])) {
    res.writeHead(401).end();
    return;
  }
  res.writeHead(200).end('{"ok":true}'); // answer fast; work continues below
  const event = JSON.parse(raw);
  if (event.event === 'bill.share_requested' && event.data.channel === 'whatsapp' && event.data.phone) {
    try {
      await sendBill(event.data.bill, event.data.phone);
      console.log('Sent', event.data.bill.number, 'to', event.data.phone);
    } catch (e) {
      console.error('Could not send', event.data.bill.number, e.message);
    }
  }
}).listen(9901, '127.0.0.1', () => console.log('WhatsApp sender listening on http://127.0.0.1:9901/tablebill'));
