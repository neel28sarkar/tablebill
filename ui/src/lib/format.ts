// Money is paise (integer). Percentages are basis points (500 = 5%).

export function rupees(paise: number | null | undefined, symbol = true): string {
  const p = paise || 0;
  const neg = p < 0;
  const a = Math.abs(p);
  const r = Math.floor(a / 100).toString();
  const ps = (a % 100).toString().padStart(2, '0');
  let grouped = r;
  if (r.length > 3) {
    const last3 = r.slice(-3);
    let head = r.slice(0, -3);
    const parts: string[] = [];
    while (head.length > 2) {
      parts.unshift(head.slice(-2));
      head = head.slice(0, -2);
    }
    if (head) parts.unshift(head);
    grouped = parts.join(',') + ',' + last3;
  }
  return (neg ? '−' : '') + (symbol ? '₹' : '') + grouped + '.' + ps;
}

export function toPaise(s: string | number): number | null {
  const t = String(s).replace(/[₹,\s]/g, '');
  if (!/^-?\d+(\.\d{1,2})?$/.test(t)) return null;
  return Math.round(parseFloat(t) * 100);
}
export function fromPaise(p: number): string {
  return (p / 100).toFixed(2).replace(/\.00$/, '');
}
export function bpLabel(bp: number): string {
  return (bp / 100).toFixed(2).replace(/\.?0+$/, '');
}
export function toBp(s: string | number): number | null {
  const t = String(s).replace(/[%\s]/g, '');
  if (!/^\d+(\.\d{1,2})?$/.test(t)) return null;
  return Math.round(parseFloat(t) * 100);
}

export function time(iso?: string | null): string {
  if (!iso) return '';
  const d = new Date(iso);
  return d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
}
export function dateTime(iso?: string | null): string {
  if (!iso) return '';
  const d = new Date(iso);
  const dd = String(d.getDate()).padStart(2, '0');
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  return `${dd}-${mm}-${d.getFullYear()} ${time(iso)}`;
}
export function since(iso?: string | null): string {
  if (!iso) return '';
  const mins = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60000));
  if (mins < 60) return `${mins} min`;
  const h = Math.floor(mins / 60);
  return `${h} h ${mins % 60} min`;
}

/** Local midnight of a date, as RFC 3339 with offset (what the server expects). */
export function isoLocal(d: Date): string {
  const off = -d.getTimezoneOffset();
  const sign = off >= 0 ? '+' : '-';
  const p = (n: number) => String(Math.floor(Math.abs(n))).padStart(2, '0');
  return (
    `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}` +
    `${sign}${p(off / 60)}:${p(off % 60)}`
  );
}
export function dayRange(from: Date, toInclusive: Date): { from: string; to: string } {
  const a = new Date(from.getFullYear(), from.getMonth(), from.getDate());
  const b = new Date(toInclusive.getFullYear(), toInclusive.getMonth(), toInclusive.getDate() + 1);
  return { from: isoLocal(a), to: isoLocal(b) };
}
export function ymd(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

export function discountText(d: { type: string; value?: number } | undefined): string {
  if (!d || d.type === 'none' || !d.value) return '';
  return d.type === 'percent' ? `${bpLabel(d.value)}% off` : `${rupees(d.value)} off`;
}

/** GSTIN check: shape plus check character (same rule as the server). Returns an error message, or '' if fine. */
export function gstinProblem(raw: string): string {
  const g = (raw || '').trim().toUpperCase();
  if (!g) return '';
  if (!/^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][1-9A-Z]Z[0-9A-Z]$/.test(g)) return 'A GSTIN has 15 characters, like 27AAPFU0939F1ZV.';
  const C = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ';
  let sum = 0;
  for (let i = 0; i < 14; i++) {
    const p = C.indexOf(g[i]) * (i % 2 === 0 ? 1 : 2);
    sum += Math.floor(p / 36) + (p % 36);
  }
  return C[(36 - (sum % 36)) % 36] === g[14] ? '' : "This GSTIN doesn't look right — please check for a typing mistake.";
}
