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
- Extensions: scoped keys stored hashed, HMAC-signed webhooks, `https` only (or localhost). Payments must match the bill exactly.
