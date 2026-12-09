# How TableBill is built

```
            ┌──────────────── Desktop app (apps/desktop) ────────────────┐
            │  Native window (Tauri): WebView2 / WebKit, ~10 MB installer │
            │         │ shows http://127.0.0.1:8765                       │
            └─────────┼───────────────────────────────────────────────────┘
                      ▼
 Browser / phones ─► Local server (crates/tablebill-server) ──► Extensions (REST + webhooks)
   (same screens)    axum · REST API · live updates (SSE)
                     LAN listener only when "waiter phones" is on
                      │
                      ▼
                    Core (crates/tablebill-core) — no UI, no network server
                    store · billing · receipt · escpos · pdf · upi · print · mail · events
                      │
                      ▼
                    Encrypted SQLite (SQLCipher) + key in the OS secure store
```

**One app, two ways in.** The desktop app and the web app are the *same* screens (`ui/`), served by the *same* server. The desktop app only adds a native window, a single-instance lock and the native print dialog. That is why both always look and behave the same.

## Folders

| Path | What lives there |
|---|---|
| `crates/tablebill-core` | All data and rules. It has no knowledge of HTTP or the screens. |
| `crates/tablebill-server` | HTTP API for the screens, the extension API (`ext.rs`), sign-in and rate limits (`auth.rs`), waiter-phone listeners (`net.rs`), and the screens packed into the binary (`assets.rs`). |
| `apps/desktop` | Tauri shell: starts the server in-process and opens a window to it. |
| `ui/` | Svelte 5 screens. `src/styles.css` holds the three native looks. |
| `examples/extensions` | Sample extensions in Python and Node. |

## Core modules: one job each

| Module | Job | Depends on |
|---|---|---|
| `money` | Paise arithmetic, Indian number formatting, basis points | – |
| `billing` | Pure bill maths: item discounts → bill discount → service charge → GST → round-off | money |
| `settings` | Every owner setting, with defaults (new settings need no migration) | – |
| `model` | Plain data types shared with the API | billing, money |
| `db` | Open/encrypt, schema migrations, backup/restore, **database-level rules** | – |
| `keystore` | Where the encryption key lives; recovery key format | security |
| `security` | PIN hashing (Argon2id), tokens, HMAC signatures | – |
| `store` | The only entry point to data: every action, its permission check and audit entry | most of the above |
| `receipt` | One printer-independent layout for bills, KOTs and reports | model, settings |
| `escpos` / `pdf` | Turn a receipt into printer bytes / a PDF | receipt |
| `print` | Send bytes to a network, Windows-spooler or CUPS printer | – |
| `upi` | UPI links and QR codes | – |
| `mail` | SMTP email with the PDF attached | settings |
| `events` | Event names, webhook delivery thread, URL rules | security |

Dependencies point one way only: UI → server → core. Nothing in the core knows about the screens, so the core can be reused, for example by a future mobile app.

## Rules worth knowing before changing things

- **Money is integer paise.** Never use floats for money, anywhere.
- **Bills are immutable.** SQL triggers stop any change to a bill's amounts and stop deletion. Fix a mistake by cancelling the bill (owner, with a reason). Don't weaken these triggers.
- **Migrations are append-only.** Add a new entry to `db::MIGRATIONS`; never edit a released one.
- **Every change of state goes through `Store`**, which checks permissions, writes the audit log and emits an event.
- **Settings are one JSON document** with `#[serde(default)]`, so adding a setting needs no migration.
- **File names start with the date**: `YYYY-MM-DD_…` (PDFs, CSVs, backups).

## Security model

- Data at rest: SQLCipher (AES-256) with a random 256-bit key held in the OS secure store. The fallback is a user-only key file, which the app reports in *Backup & security*.
- People: per-person PINs (Argon2id). Sessions are random 256-bit tokens, stored hashed, that expire after 14 days unused. After 5 wrong PINs a device waits, and the wait doubles each time.
- Network: the server listens only on `127.0.0.1` unless *waiter phones* is switched on. Then it adds only private-network addresses. It answers only to its own host names (which blocks DNS rebinding), sends a strict Content-Security-Policy, and refuses first-time setup, recovery-key display and restore from any other device.
- Waiter phones: on private addresses the same port speaks HTTPS (TLS 1.2/1.3, rustls) and answers a plain-HTTP visit only with a set-up page that offers the certificate. The certificate authority is made per restaurant on first use and kept inside the encrypted database. It is name-constrained to 10/8, 172.16/12, 192.168/16 and the DNS name `tablebill.invalid`, so it can never vouch for an internet site. A fresh server certificate (390 days, IP SANs only) is issued at every start or address change. Connections from public addresses are dropped before a byte is read; at most 256 connections are allowed, and half-sent headers time out after 15 s.
- Device approval: every non-loopback `/api` call (except status, the approval request and extension `tbk_` keys) needs an `X-TableBill-Device` key that the owner approved at the counter. Keys are random 256-bit values, stored hashed. Pending requests are capped (3 per address, 10 in total, expiring after an hour). Removing a device locks it out immediately.
- Cross-site: state-changing requests carrying an `Origin` from another site are refused. Responses send `Cross-Origin-Resource-Policy: same-origin`, `X-Frame-Options: DENY` and `no-store` for the API.
- Roles: `owner`, `staff` and `kitchen`. A kitchen session is refused by the server on every route except `/api/kitchen*`, `/api/me`, `/api/logout` and `/api/events`. A per-person lockout (10 wrong PINs → 15 minutes) works alongside the per-device one.
- Extensions: scoped keys stored hashed, HMAC-signed webhooks, `https` only (or localhost). Payments must match the bill exactly.
