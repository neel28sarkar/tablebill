// Shared app state (Svelte 5 runes).
import { api, ApiError } from './api';
import { applyAppearance } from './theme';

export interface Me {
  id: number;
  name: string;
  role: 'owner' | 'staff' | 'kitchen';
}

export const app = $state({
  status: null as any,
  me: null as Me | null,
  local: false,
  settings: null as any,
  online: true,
  route: parse(location.hash),
});

export interface Toast {
  id: number;
  kind: 'ok' | 'error' | 'info';
  text: string;
}
export const toasts = $state<Toast[]>([]);
let tid = 0;
export function toast(text: string, kind: Toast['kind'] = 'info', ms = 3500) {
  const id = ++tid;
  toasts.push({ id, kind, text });
  setTimeout(() => {
    const i = toasts.findIndex((t) => t.id === id);
    if (i >= 0) toasts.splice(i, 1);
  }, ms);
}
export function fail(e: unknown) {
  const msg = e instanceof ApiError ? e.message : e instanceof Error ? e.message : String(e);
  toast(msg, 'error', 6000);
}

// ---- print preview: show the slip before it prints ----
export interface PrintPreview {
  title: string;
  receipt: any;
  doPrint: () => Promise<void> | void;
}
export const printPreview = $state<{ current: PrintPreview | null }>({ current: null });
/** Show the slip first (unless switched off in Settings → Printing), then print. */
export async function withPreview(title: string, load: () => Promise<any>, doPrint: () => Promise<void> | void) {
  if (app.settings?.printing?.preview_before_print === false) return doPrint();
  try {
    const receipt = await load();
    printPreview.current = { title, receipt, doPrint };
  } catch (e) {
    fail(e);
  }
}

export function isOwner() {
  return app.me?.role === 'owner';
}
export function canDiscount() {
  const f = app.settings?.features;
  return !!f?.discounts_enabled && (isOwner() || !!f?.staff_can_discount);
}

// ---- routing (hash based, so Back works in browsers) ----
export type Route = { name: string; id?: number; tab?: string };
function parse(h: string): Route {
  const parts = h.replace(/^#\/?/, '').split('/').filter(Boolean);
  switch (parts[0]) {
    case 'table':
      return { name: 'order', id: Number(parts[1]) };
    case 'bills':
      return { name: 'bills', id: parts[1] ? Number(parts[1]) : undefined };
    case 'reports':
    case 'menu':
    case 'help':
    case 'kitchen':
    case 'day':
    case 'bookings':
      return { name: parts[0] };
    case 'settings':
      return { name: 'settings', tab: parts[1] || 'restaurant' };
    default:
      return { name: 'floor' };
  }
}
export function go(path: string) {
  if (location.hash !== '#' + path) location.hash = path;
  else app.route = parse(location.hash);
}
window.addEventListener('hashchange', () => {
  app.route = parse(location.hash);
});

export async function loadSettings() {
  app.settings = await api.get('/settings');
  applyAppearance(app.settings.appearance);
}
export async function saveSettings(patch: (s: any) => void) {
  const s = JSON.parse(JSON.stringify(app.settings));
  patch(s);
  app.settings = await api.put('/settings', s);
  applyAppearance(app.settings.appearance);
}
