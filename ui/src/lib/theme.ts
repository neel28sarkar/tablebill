// Pick the native look for the device this screen runs on.

export type Os = 'windows' | 'mac' | 'linux';

export function detectOs(): Os {
  const nav = navigator as any;
  const p: string = (nav.userAgentData?.platform || navigator.platform || '').toLowerCase();
  const ua = navigator.userAgent.toLowerCase();
  if (p.includes('win') || ua.includes('windows')) return 'windows';
  if (p.includes('mac') || /iphone|ipad|ipod|mac os/.test(ua)) return 'mac';
  return 'linux';
}

let media: MediaQueryList | null = null;

export function applyAppearance(a?: { theme?: string; mode?: string; text_size?: string }) {
  const html = document.documentElement;
  const theme = a?.theme && a.theme !== 'auto' ? (a.theme === 'macos' ? 'mac' : a.theme) : detectOs();
  html.dataset.os = theme;
  const setMode = () => {
    const want = a?.mode && a.mode !== 'auto' ? a.mode : media?.matches ? 'dark' : 'light';
    html.dataset.mode = want;
    const meta = document.querySelector('meta[name="theme-color"]');
    meta?.setAttribute('content', getComputedStyle(html).getPropertyValue('--bg-sidebar').trim() || '#f3f3f3');
  };
  if (!media && window.matchMedia) {
    media = window.matchMedia('(prefers-color-scheme: dark)');
    const listener = () => setMode();
    if (media.addEventListener) media.addEventListener('change', listener);
    else (media as any).addListener(listener);
  }
  setMode();
  html.dataset.size = a?.text_size === 'large' ? 'large' : 'normal';
}

/** Running inside the TableBill desktop window? */
export function isDesktopApp(): boolean {
  return !!(window as any).__TAURI_INTERNALS__;
}
