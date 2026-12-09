// Print-dialog printing: turns the server's receipt layout into HTML sized
// to the thermal paper and opens the system print dialog.

import { qrSvg } from './qr';
import { isDesktopApp } from './theme';

type Block =
  | { kind: 'text'; text: string; align: string; bold: boolean; big: boolean }
  | { kind: 'row'; left: string; right: string; bold: boolean; tall: boolean }
  | { kind: 'pre'; text: string; bold: boolean }
  | { kind: 'rule'; ch: string }
  | { kind: 'qr'; data: string }
  | { kind: 'blank' }
  | { kind: 'small'; text: string };

export interface Receipt {
  columns: number;
  paper_width_mm: number;
  blocks: Block[];
}

function esc(s: string) {
  return s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
}

function wrap(s: string, width: number): string[] {
  const out: string[] = [];
  let line = '';
  for (let word of s.split(/\s+/).filter(Boolean)) {
    while (word.length > width) {
      if (line) out.push(line), (line = '');
      out.push(word.slice(0, width));
      word = word.slice(width);
    }
    if ((line ? line.length + 1 : 0) + word.length > width) out.push(line), (line = '');
    line = line ? line + ' ' + word : word;
  }
  if (line || !out.length) out.push(line);
  return out;
}

// Keep in step with receipt.rs (SMALL_PT, QR_MM, printable_mm).
const SMALL_PT = 6;
const MM_PER_PT = 25.4 / 72;
const QR_MM = 25;
function printableMm(paper: number) {
  const w = Math.min(120, Math.max(40, paper));
  return w <= 60 ? w - 10 : w - 8;
}
/** Size of one em of the main text, in mm on paper. */
function baseMm(r: Receipt) {
  return printableMm(r.paper_width_mm) / (r.columns * 0.6);
}
function smallColumns(paper: number) {
  return Math.floor(printableMm(paper) / (SMALL_PT * MM_PER_PT * 0.6));
}

export function receiptHtml(r: Receipt): string {
  const cols = r.columns;
  const lines: string[] = [];
  for (const b of r.blocks) {
    if (b.kind === 'text') {
      const w = b.big ? Math.floor(cols / 2) : cols;
      for (const l of wrap(b.text, w)) {
        const cls = [b.bold ? 'b' : '', b.big ? 'big' : '', b.align === 'center' ? 'c' : ''].join(' ');
        lines.push(`<div class="${cls}">${esc(l) || '&nbsp;'}</div>`);
      }
    } else if (b.kind === 'row') {
      const rw = b.right.length;
      const ls = wrap(b.left, Math.max(1, cols - rw - 1));
      ls.forEach((l, i) => {
        const t = i === ls.length - 1 ? l.padEnd(Math.max(0, cols - rw)) + b.right : l;
        lines.push(`<div class="${b.bold ? 'b' : ''} ${b.tall ? 'tall' : ''}">${esc(t)}</div>`);
      });
    } else if (b.kind === 'pre') {
      lines.push(`<div class="${b.bold ? 'b' : ''}">${esc(b.text.slice(0, cols)) || '&nbsp;'}</div>`);
    } else if (b.kind === 'rule') {
      lines.push(`<div>${esc(b.ch.repeat(cols))}</div>`);
    } else if (b.kind === 'small') {
      // 6 pt, sized against the main text so previews scale with it.
      const em = (SMALL_PT * MM_PER_PT) / baseMm(r);
      for (const l of wrap(b.text, smallColumns(r.paper_width_mm))) {
        lines.push(`<div class="c small" style="font-size:${em.toFixed(3)}em">${esc(l)}</div>`);
      }
    } else if (b.kind === 'qr') {
      const em = QR_MM / baseMm(r);
      lines.push(`<div class="qr"><div style="width:${em.toFixed(2)}em">${qrSvg(b.data, 1)}</div></div>`);
    } else {
      lines.push('<div>&nbsp;</div>');
    }
  }
  return lines.join('');
}

/** Font size so that `columns` characters fill the printable width. */
function fontSizeMm(r: Receipt) {
  const printable = r.paper_width_mm <= 60 ? r.paper_width_mm - 10 : r.paper_width_mm - 8;
  return { printable, font: printable / (r.columns * 0.6) };
}

export function printReceipt(r: Receipt) {
  const area = document.getElementById('print-area')!;
  const { printable, font } = fontSizeMm(r);
  area.innerHTML =
    `<style>@page { size: ${r.paper_width_mm}mm auto; margin: 0 }` +
    ` #print-area .receipt { width: ${printable}mm; margin: 4mm auto; font-size: ${font.toFixed(2)}mm }</style>` +
    `<div class="receipt">${receiptHtml(r)}</div>`;
  const tauri = (window as any).__TAURI_INTERNALS__;
  if (isDesktopApp() && tauri?.invoke) {
    tauri.invoke('print_page').catch(() => window.print());
  } else {
    window.print();
  }
}

/** On-screen preview (same HTML, scaled to fit). */
export function previewStyle(r: Receipt, widthPx: number) {
  const charPx = widthPx / r.columns / 0.6;
  return `font-size:${charPx.toFixed(2)}px;width:${widthPx}px`;
}
