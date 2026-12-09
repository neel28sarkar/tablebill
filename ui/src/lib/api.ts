// Small client for the TableBill local server.

const TOKEN_KEY = 'tablebill.token';

function readToken(): string {
  try {
    return localStorage.getItem(TOKEN_KEY) || '';
  } catch {
    return '';
  }
}
let token = readToken();

export function setToken(t: string) {
  token = t;
  try {
    if (t) localStorage.setItem(TOKEN_KEY, t);
    else localStorage.removeItem(TOKEN_KEY);
  } catch {
    /* storage can be unavailable (private mode); stay signed in for this visit */
  }
}
export function hasToken() {
  return !!token;
}

export class ApiError extends Error {
  status: number;
  kind: string;
  constructor(status: number, kind: string, message: string) {
    super(message);
    this.status = status;
    this.kind = kind;
  }
}

let onUnauthorized: () => void = () => {};
export function whenSignedOut(fn: () => void) {
  onUnauthorized = fn;
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = {};
  if (token) headers['Authorization'] = 'Bearer ' + token;
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  let res: Response;
  try {
    res = await fetch('/api' + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
  } catch {
    throw new ApiError(0, 'network', 'Cannot reach TableBill. Check that it is running and you are on the same Wi-Fi.');
  }
  if (res.status === 401) {
    setToken('');
    onUnauthorized();
  }
  const type = res.headers.get('content-type') || '';
  if (!res.ok) {
    let kind = 'error';
    let message = res.statusText || 'Something went wrong';
    if (type.includes('json')) {
      const j = await res.json().catch(() => null);
      if (j) {
        kind = j.error || kind;
        message = j.message || message;
      }
    }
    throw new ApiError(res.status, kind, message);
  }
  if (type.includes('json')) return (await res.json()) as T;
  return (await res.blob()) as unknown as T;
}

export const api = {
  get: <T = any>(p: string) => request<T>('GET', p),
  post: <T = any>(p: string, b: unknown = {}) => request<T>('POST', p, b),
  put: <T = any>(p: string, b: unknown) => request<T>('PUT', p, b),
  del: <T = any>(p: string) => request<T>('DELETE', p),
  blob: (p: string) => request<Blob>('GET', p),
};

/** Live updates: calls `fn` for every event; reconnects by itself. */
export function subscribe(fn: (e: { event: string; data: any }) => void): () => void {
  let stopped = false;
  let ctrl: AbortController | null = null;
  async function loop() {
    while (!stopped) {
      ctrl = new AbortController();
      try {
        const res = await fetch('/api/events', {
          headers: { Authorization: 'Bearer ' + token, Accept: 'text/event-stream' },
          signal: ctrl.signal,
        });
        if (!res.ok || !res.body) throw new Error('stream');
        fn({ event: 'connected', data: {} });
        const reader = res.body.getReader();
        const dec = new TextDecoder();
        let buf = '';
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          buf += dec.decode(value, { stream: true });
          let i;
          while ((i = buf.indexOf('\n\n')) >= 0) {
            const chunk = buf.slice(0, i);
            buf = buf.slice(i + 2);
            const data = chunk
              .split('\n')
              .filter((l) => l.startsWith('data:'))
              .map((l) => l.slice(5).trimStart())
              .join('\n');
            if (data) {
              try {
                fn(JSON.parse(data));
              } catch {
                /* ignore */
              }
            }
          }
        }
      } catch {
        /* fall through to retry */
      }
      if (!stopped) {
        fn({ event: 'disconnected', data: {} });
        await new Promise((r) => setTimeout(r, 2000));
      }
    }
  }
  loop();
  return () => {
    stopped = true;
    ctrl?.abort();
  };
}
