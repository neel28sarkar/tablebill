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
        role TEXT NOT NULL CHECK (role IN ('owner','staff')),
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
        active INTEGER NOT NULL DEFAULT 1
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
        kot_count INTEGER NOT NULL DEFAULT 0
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
        number TEXT NOT NULL UNIQUE,
        series TEXT NOT NULL,
        seq INTEGER NOT NULL,
        order_id INTEGER NOT NULL REFERENCES orders(id),
        table_name TEXT NOT NULL,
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
        UNIQUE (series, seq)
    );
    CREATE INDEX bills_created ON bills(created_at);

    CREATE TRIGGER bills_no_delete BEFORE DELETE ON bills
    BEGIN SELECT RAISE(ABORT, 'Bills can never be deleted. Cancel the bill instead.'); END;

    CREATE TRIGGER bills_amounts_locked BEFORE UPDATE OF
        number, series, seq, order_id, table_name, created_at, lines, subtotal, item_discount, discount,
        service_charge, service_charge_bp, taxable, cgst, sgst, gst_rate_bp, round_off, total
    ON bills
    BEGIN SELECT RAISE(ABORT, 'A bill cannot be changed after it is made. Cancel it and make a new one.'); END;

    CREATE TRIGGER bills_no_uncancel BEFORE UPDATE OF status ON bills
    WHEN OLD.status = 'cancelled'
    BEGIN SELECT RAISE(ABORT, 'A cancelled bill cannot be reopened.'); END;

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
