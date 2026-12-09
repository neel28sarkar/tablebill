//! Encrypted SQLite (SQLCipher) database: opening, schema migrations,
//! backups and restore.
//!
//! Safety rules enforced *inside the database* so no code path (or
//! extension) can get around them:
//! * bills can never be deleted, and their amounts can never be changed;
//! * the audit log can never be edited or deleted;
//! * a table can only have one open order at a time.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::{Error, Result};

/// Each entry upgrades the schema by one version. Never edit a released
/// entry — add a new one at the end.
const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

    CREATE TABLE users (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        role TEXT NOT NULL CHECK (role IN ('owner','staff','kitchen')),
        pin_hash TEXT NOT NULL,
        active INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL
    );

    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id),
        device TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        last_seen TEXT NOT NULL
    );

    CREATE TABLE dining_tables (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        seats INTEGER NOT NULL DEFAULT 4,
        section TEXT NOT NULL DEFAULT '',
        sort INTEGER NOT NULL DEFAULT 0,
        active INTEGER NOT NULL DEFAULT 1,
        -- 'table' = a real table; 'takeaway' = a hidden slot for a takeaway order.
        kind TEXT NOT NULL DEFAULT 'table' CHECK (kind IN ('table','takeaway'))
    );

    CREATE TABLE categories (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        sort INTEGER NOT NULL DEFAULT 0,
        active INTEGER NOT NULL DEFAULT 1
    );

    CREATE TABLE menu_items (
        id INTEGER PRIMARY KEY,
        category_id INTEGER REFERENCES categories(id),
        name TEXT NOT NULL,
        code TEXT NOT NULL DEFAULT '',
        veg INTEGER,
        portions TEXT NOT NULL,
        active INTEGER NOT NULL DEFAULT 1,
        sort INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE orders (
        id INTEGER PRIMARY KEY,
        table_id INTEGER NOT NULL REFERENCES dining_tables(id),
        status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','billed','void')),
        guests INTEGER,
        opened_at TEXT NOT NULL,
        opened_by INTEGER REFERENCES users(id),
        closed_at TEXT,
        kot_count INTEGER NOT NULL DEFAULT 0,
        -- 'dine_in' or 'takeaway'; takeaway orders get a token number for the day.
        kind TEXT NOT NULL DEFAULT 'dine_in' CHECK (kind IN ('dine_in','takeaway')),
        token INTEGER
    );
    CREATE UNIQUE INDEX one_open_order_per_table ON orders(table_id) WHERE status = 'open';

    CREATE TABLE order_lines (
        id INTEGER PRIMARY KEY,
        order_id INTEGER NOT NULL REFERENCES orders(id),
        item_id INTEGER,
        item_name TEXT NOT NULL,
        portion TEXT NOT NULL DEFAULT '',
        unit_price INTEGER NOT NULL CHECK (unit_price >= 0),
        qty INTEGER NOT NULL CHECK (qty >= 0),
        kot_qty INTEGER NOT NULL DEFAULT 0,
        note TEXT NOT NULL DEFAULT '',
        discount TEXT NOT NULL DEFAULT '{"type":"none"}',
        added_at TEXT NOT NULL
    );
    CREATE INDEX order_lines_order ON order_lines(order_id);

    CREATE TABLE bills (
        id INTEGER PRIMARY KEY,
        number TEXT NOT NULL,
        series TEXT NOT NULL,
        seq INTEGER NOT NULL,
        -- 0 = first print; 1, 2… = revised copies. Every version is kept.
        revision INTEGER NOT NULL DEFAULT 0,
        -- First version of this bill (NULL on the first version itself).
        root_id INTEGER REFERENCES bills(id),
        -- Set on an old version when a newer one replaces it.
        superseded_by INTEGER REFERENCES bills(id),
        revise_reason TEXT,
        revised_at TEXT,
        order_id INTEGER NOT NULL REFERENCES orders(id),
        table_name TEXT NOT NULL,
        order_kind TEXT NOT NULL DEFAULT 'dine_in',
        guests INTEGER,
        created_at TEXT NOT NULL,
        created_by INTEGER REFERENCES users(id),
        lines TEXT NOT NULL,
        subtotal INTEGER NOT NULL,
        item_discount INTEGER NOT NULL DEFAULT 0,
        discount INTEGER NOT NULL,
        discount_label TEXT NOT NULL DEFAULT '',
        service_charge INTEGER NOT NULL,
        service_charge_bp INTEGER NOT NULL,
        taxable INTEGER NOT NULL,
        cgst INTEGER NOT NULL,
        sgst INTEGER NOT NULL,
        gst_rate_bp INTEGER NOT NULL,
        prices_include_gst INTEGER NOT NULL,
        round_off INTEGER NOT NULL,
        total INTEGER NOT NULL,
        status TEXT NOT NULL DEFAULT 'unpaid' CHECK (status IN ('unpaid','paid','cancelled')),
        payment_mode TEXT,
        payment_ref TEXT,
        payment_provider TEXT,
        paid_at TEXT,
        cancel_reason TEXT,
        cancelled_at TEXT,
        cancelled_by INTEGER REFERENCES users(id),
        print_count INTEGER NOT NULL DEFAULT 0,
        customer_name TEXT,
        customer_phone TEXT,
        -- When this bill was sent to Tally / accounting.
        exported_at TEXT,
        UNIQUE (number, revision),
        UNIQUE (series, seq, revision)
    );
    CREATE INDEX bills_created ON bills(created_at);
    CREATE INDEX bills_current ON bills(superseded_by);

    CREATE TRIGGER bills_no_delete BEFORE DELETE ON bills
    BEGIN SELECT RAISE(ABORT, 'Bills can never be deleted. Cancel the bill instead.'); END;

    CREATE TRIGGER bills_amounts_locked BEFORE UPDATE OF
        number, series, seq, revision, root_id, order_id, table_name, created_at, lines, subtotal,
        item_discount, discount, service_charge, service_charge_bp, taxable, cgst, sgst, gst_rate_bp,
        round_off, total, revise_reason, revised_at
    ON bills
    BEGIN SELECT RAISE(ABORT, 'A printed bill cannot be changed. Revise it: the old copy is kept and a new copy is made.'); END;

    CREATE TRIGGER bills_no_uncancel BEFORE UPDATE OF status ON bills
    WHEN OLD.status = 'cancelled'
    BEGIN SELECT RAISE(ABORT, 'A cancelled bill cannot be reopened.'); END;

    CREATE TRIGGER bills_superseded_final BEFORE UPDATE ON bills
    WHEN OLD.superseded_by IS NOT NULL
    BEGIN SELECT RAISE(ABORT, 'This is an old copy of a revised bill and cannot be changed.'); END;

    CREATE TABLE credit_notes (
        id INTEGER PRIMARY KEY,
        number TEXT NOT NULL UNIQUE,
        series TEXT NOT NULL,
        seq INTEGER NOT NULL,
        bill_id INTEGER NOT NULL REFERENCES bills(id),
        bill_number TEXT NOT NULL,
        created_at TEXT NOT NULL,
        created_by INTEGER REFERENCES users(id),
        reason TEXT NOT NULL,
        taxable INTEGER NOT NULL,
        cgst INTEGER NOT NULL,
        sgst INTEGER NOT NULL,
        gst_rate_bp INTEGER NOT NULL,
        total INTEGER NOT NULL CHECK (total > 0),
        refund_mode TEXT NOT NULL,
        exported_at TEXT,
        UNIQUE (series, seq)
    );
    CREATE TRIGGER credit_notes_no_delete BEFORE DELETE ON credit_notes
    BEGIN SELECT RAISE(ABORT, 'Credit notes can never be deleted.'); END;
    CREATE TRIGGER credit_notes_locked BEFORE UPDATE OF
        number, series, seq, bill_id, created_at, reason, taxable, cgst, sgst, total, refund_mode
    ON credit_notes
    BEGIN SELECT RAISE(ABORT, 'A credit note cannot be changed.'); END;

    CREATE TABLE audit_log (
        id INTEGER PRIMARY KEY,
        at TEXT NOT NULL,
        user_id INTEGER,
        actor TEXT NOT NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT ''
    );
    CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
    BEGIN SELECT RAISE(ABORT, 'The audit log cannot be changed.'); END;
    CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
    BEGIN SELECT RAISE(ABORT, 'The audit log cannot be changed.'); END;

    CREATE TABLE api_tokens (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        scopes TEXT NOT NULL,
        created_at TEXT NOT NULL,
        last_used TEXT,
        active INTEGER NOT NULL DEFAULT 1
    );

    -- Phones / tablets allowed to reach TableBill over Wi-Fi (the main computer
    -- never needs this). A device asks, the owner approves it at the counter.
    CREATE TABLE devices (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        code TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','revoked')),
        user_agent TEXT NOT NULL DEFAULT '',
        ip TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        approved_at TEXT,
        approved_by INTEGER REFERENCES users(id),
        last_seen TEXT
    );

    -- Every KOT sent, for the kitchen screen.
    CREATE TABLE kots (
        id INTEGER PRIMARY KEY,
        order_id INTEGER NOT NULL REFERENCES orders(id),
        kot_no INTEGER NOT NULL,
        place TEXT NOT NULL,
        takeaway INTEGER NOT NULL DEFAULT 0,
        lines TEXT NOT NULL,
        sent_by TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new','ready','served')),
        ready_at TEXT,
        ready_by TEXT
    );
    CREATE INDEX kots_status ON kots (status, created_at);

    CREATE TABLE webhooks (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        url TEXT NOT NULL,
        events TEXT NOT NULL,
        secret TEXT NOT NULL,
        active INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL
    );
    "#,
    // v2 — every GST bill and credit note keeps the GSTIN it was issued
    // with, for good (the law requires it on the invoice; later changes to
    // the settings must never alter an issued bill).
    r#"
    ALTER TABLE bills ADD COLUMN gstin TEXT NOT NULL DEFAULT '';
    ALTER TABLE credit_notes ADD COLUMN gstin TEXT NOT NULL DEFAULT '';
    CREATE TRIGGER bills_gstin_locked BEFORE UPDATE OF gstin ON bills
    BEGIN SELECT RAISE(ABORT, 'The GSTIN on an issued bill cannot be changed'); END;
    CREATE TRIGGER credit_notes_gstin_locked BEFORE UPDATE OF gstin ON credit_notes
    BEGIN SELECT RAISE(ABORT, 'The GSTIN on an issued credit note cannot be changed'); END;
    "#,
    // v3 — split bills and payments, extras, online orders, day closing,
    // table bookings.
    r#"
    -- Split bill: how much of each line is already on a bill.
    ALTER TABLE order_lines ADD COLUMN billed_qty INTEGER NOT NULL DEFAULT 0;
    -- Extras chosen with the item, JSON [{name, price}]. The price is in unit_price.
    ALTER TABLE order_lines ADD COLUMN addons TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE menu_items ADD COLUMN addons TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE categories ADD COLUMN addons TEXT NOT NULL DEFAULT '[]';

    -- Online orders: platform name and its order number.
    ALTER TABLE orders ADD COLUMN source TEXT NOT NULL DEFAULT '';
    ALTER TABLE orders ADD COLUMN source_ref TEXT NOT NULL DEFAULT '';
    ALTER TABLE bills ADD COLUMN source TEXT NOT NULL DEFAULT '';
    ALTER TABLE bills ADD COLUMN source_ref TEXT NOT NULL DEFAULT '';

    -- Split bill number within the order (0 = whole order).
    ALTER TABLE bills ADD COLUMN split_part INTEGER NOT NULL DEFAULT 0;
    -- Split payment: JSON [{mode, amount, reference}]. Older paid bills have
    -- '[]' and are read from payment_mode.
    ALTER TABLE bills ADD COLUMN payments TEXT NOT NULL DEFAULT '[]';
    CREATE TRIGGER bills_payments_locked BEFORE UPDATE OF payments ON bills
    WHEN OLD.status <> 'unpaid'
    BEGIN SELECT RAISE(ABORT, 'The payment on this bill is already recorded'); END;
    CREATE TRIGGER bills_source_locked BEFORE UPDATE OF source, source_ref, split_part ON bills
    BEGIN SELECT RAISE(ABORT, 'A printed bill cannot be changed'); END;
    CREATE INDEX bills_order ON bills(order_id);

    -- Day closing.
    CREATE TABLE cash_days (
        day TEXT PRIMARY KEY,
        opening INTEGER NOT NULL DEFAULT 0 CHECK (opening >= 0),
        opened_at TEXT,
        opened_by INTEGER REFERENCES users(id),
        closed_at TEXT,
        closed_by INTEGER REFERENCES users(id),
        counted INTEGER,
        expected INTEGER,
        note TEXT NOT NULL DEFAULT '',
        total INTEGER,
        bills INTEGER
    );
    CREATE TABLE cash_moves (
        id INTEGER PRIMARY KEY,
        day TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('in','out')),
        amount INTEGER NOT NULL CHECK (amount > 0),
        reason TEXT NOT NULL,
        at TEXT NOT NULL,
        by INTEGER REFERENCES users(id)
    );
    CREATE INDEX cash_moves_day ON cash_moves(day);
    CREATE TRIGGER cash_moves_no_change BEFORE UPDATE ON cash_moves
    BEGIN SELECT RAISE(ABORT, 'Cash entries cannot be changed. Add another entry to correct one.'); END;
    CREATE TRIGGER cash_moves_no_delete BEFORE DELETE ON cash_moves
    BEGIN SELECT RAISE(ABORT, 'Cash entries cannot be deleted. Add another entry to correct one.'); END;

    -- Table bookings.
    CREATE TABLE reservations (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        phone TEXT NOT NULL DEFAULT '',
        guests INTEGER NOT NULL CHECK (guests BETWEEN 1 AND 500),
        at TEXT NOT NULL,
        table_id INTEGER REFERENCES dining_tables(id),
        note TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'booked' CHECK (status IN ('booked','seated','cancelled','no_show')),
        order_id INTEGER REFERENCES orders(id),
        created_at TEXT NOT NULL,
        created_by INTEGER REFERENCES users(id)
    );
    CREATE INDEX reservations_at ON reservations(at);
    "#,
];

fn apply_key(conn: &Connection, key_hex: &str) -> Result<()> {
    if key_hex.len() != 64 || !key_hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::invalid("Bad database key"));
    }
    // Raw 256-bit key: no password-based key derivation needed.
    conn.execute_batch(&format!("PRAGMA key = \"x'{key_hex}'\";"))?;
    Ok(())
}

/// Open (or create) the encrypted database and bring the schema up to date.
pub fn open(path: &Path, key_hex: &str) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    apply_key(&conn, key_hex)?;
    // Fails with "file is not a database" if the key is wrong.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    })
    .map_err(|_| Error::Invalid("The data could not be unlocked with this key".into()))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )?;
    migrate(&conn)?;
    Ok(conn)
}

/// True if the file can be opened with the key (used for recovery).
pub fn key_opens(path: &Path, key_hex: &str) -> bool {
    let Ok(conn) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return false;
    };
    apply_key(&conn, key_hex).is_ok()
        && conn
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| {
                r.get::<_, i64>(0)
            })
            .is_ok()
}

fn migrate(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let v = i as i64 + 1;
        if v > version {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version = {v}"))?;
            tx.commit()?;
            tracing::info!("database upgraded to version {v}");
        }
    }
    Ok(())
}

pub fn schema_version(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Copy the live database to `dest` (encrypted with the same key).
pub fn backup_to(conn: &Connection, dest: &Path, key_hex: &str) -> Result<()> {
    let tmp = dest.with_extension("partial");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut out = Connection::open(&tmp)?;
        apply_key(&out, key_hex)?;
        let backup = rusqlite::backup::Backup::new(conn, &mut out)?;
        backup.run_to_completion(256, std::time::Duration::from_millis(5), None)?;
    }
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

/// Replace the live database contents with a backup file.
pub fn restore_from(conn: &mut Connection, src: &Path, key_hex: &str) -> Result<()> {
    if !key_opens(src, key_hex) {
        return Err(Error::invalid(
            "This backup could not be opened. It may be from another computer: enter its recovery key first.",
        ));
    }
    let input = Connection::open_with_flags(src, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    apply_key(&input, key_hex)?;
    {
        let backup = rusqlite::backup::Backup::new(&input, conn)?;
        backup.run_to_completion(256, std::time::Duration::from_millis(5), None)?;
    }
    migrate(conn)?;
    Ok(())
}
