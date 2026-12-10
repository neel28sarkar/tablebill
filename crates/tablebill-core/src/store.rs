//! The `Store` is the single entry point to TableBill's data and rules.
//! The server, the desktop app and tests all go through it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::billing::{self, Charges, Discount, LineAmount, Totals};
use crate::events::{self, Delivery, Event, EventListener};
use crate::keystore::{self, KeyLocation};
use crate::model::*;
use crate::money::Paise;
use crate::receipt::{self, KotLine, Receipt};
use crate::settings::Settings;
use crate::{db, security, Error, Result};

use crate::location::DB_FILE;

/// Who is doing something. Every change is written to the audit log with this.
#[derive(Debug, Clone, Serialize)]
pub struct Actor {
    pub user_id: Option<i64>,
    pub name: String,
    pub role: Role,
}
impl Actor {
    pub fn is_owner(&self) -> bool {
        self.role == Role::Owner
    }
    pub fn system() -> Actor {
        Actor {
            user_id: None,
            name: "System".into(),
            role: Role::Owner,
        }
    }
    pub fn extension(name: &str) -> Actor {
        Actor {
            user_id: None,
            name: format!("Extension: {name}"),
            role: Role::Staff,
        }
    }
}

fn require_discount_allowed(a: &Actor, s: &Settings) -> Result<()> {
    if !s.features.discounts_enabled {
        return Err(Error::invalid("Discounts are switched off in Settings"));
    }
    if a.is_owner() || s.features.staff_can_discount {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

fn require_owner(a: &Actor) -> Result<()> {
    if a.is_owner() {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// Financial year label for a date: 8 Dec 2026 → "26-27", 1 Mar 2027 → "26-27".
pub fn financial_year(d: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let start = if d.month() >= 4 {
        d.year()
    } else {
        d.year() - 1
    };
    format!("{:02}-{:02}", start % 100, (start + 1) % 100)
}

/// Make a string safe for a file name.
pub fn file_safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// `YYYY-MM-DD_name.ext` — every file TableBill writes starts with the date.
pub fn dated_file_name(name: &str, ext: &str) -> String {
    format!(
        "{}_{}.{}",
        chrono::Local::now().format("%Y-%m-%d"),
        file_safe(name),
        ext
    )
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct BillOptions {
    #[serde(default)]
    pub discount: Discount,
    /// None = use the default from settings.
    #[serde(default)]
    pub service_charge: Option<bool>,
    #[serde(default)]
    pub customer_name: Option<String>,
    #[serde(default)]
    pub customer_phone: Option<String>,
    /// Split bill: only these items (and quantities). None = everything not yet billed.
    #[serde(default)]
    pub items: Option<Vec<SplitItem>>,
}

/// One item (and how many of it) to put on a split bill.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SplitItem {
    pub line_id: i64,
    pub qty: i64,
}

/// Check a list of extras from the menu editor.
fn clean_addons(list: &[Addon]) -> Result<Vec<Addon>> {
    if list.len() > 30 {
        return Err(Error::invalid("At most 30 extras"));
    }
    let mut out: Vec<Addon> = Vec::new();
    for a in list {
        let name = clean_name(&a.name, "Extra name", 30)?;
        if !(0..=1_000_000).contains(&a.price) {
            return Err(Error::invalid(format!(
                "Price for the extra '{name}' looks wrong"
            )));
        }
        if out.iter().any(|o| o.name.eq_ignore_ascii_case(&name)) {
            return Err(Error::invalid(format!("Extra '{name}' is listed twice")));
        }
        out.push(Addon {
            name,
            price: a.price,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize)]
pub struct SetupResult {
    pub user: User,
    pub recovery_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupFile {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub modified: String,
}

pub enum OpenOutcome {
    Ready(Box<Store>),
    /// Data exists but its key is missing (e.g. moved to a new computer).
    NeedsRecoveryKey,
}

pub struct Store {
    conn: Mutex<Connection>,
    key: String,
    key_location: KeyLocation,
    data_dir: PathBuf,
    settings: RwLock<Settings>,
    listeners: RwLock<Vec<Arc<dyn EventListener>>>,
    webhooks: Mutex<Sender<Delivery>>,
}

// ---------- row mappers ----------

fn map_user(r: &Row) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get("id")?,
        name: r.get("name")?,
        role: Role::parse(&r.get::<_, String>("role")?).unwrap_or(Role::Staff),
        active: r.get("active")?,
    })
}
fn map_table(r: &Row) -> rusqlite::Result<DiningTable> {
    Ok(DiningTable {
        id: r.get("id")?,
        name: r.get("name")?,
        seats: r.get("seats")?,
        section: r.get("section")?,
        sort: r.get("sort")?,
        active: r.get("active")?,
    })
}
fn map_category(r: &Row) -> rusqlite::Result<Category> {
    Ok(Category {
        id: r.get("id")?,
        name: r.get("name")?,
        sort: r.get("sort")?,
        active: r.get("active")?,
        addons: serde_json::from_str(&r.get::<_, String>("addons")?).unwrap_or_default(),
    })
}
fn map_item(r: &Row) -> rusqlite::Result<MenuItem> {
    let portions: String = r.get("portions")?;
    Ok(MenuItem {
        id: r.get("id")?,
        category_id: r.get("category_id")?,
        name: r.get("name")?,
        code: r.get("code")?,
        veg: r.get("veg")?,
        portions: serde_json::from_str(&portions).unwrap_or_default(),
        active: r.get("active")?,
        sort: r.get("sort")?,
        addons: serde_json::from_str(&r.get::<_, String>("addons")?).unwrap_or_default(),
    })
}
fn map_line(r: &Row) -> rusqlite::Result<OrderLine> {
    Ok(OrderLine {
        id: r.get("id")?,
        item_id: r.get("item_id")?,
        item_name: r.get("item_name")?,
        portion: r.get("portion")?,
        unit_price: r.get("unit_price")?,
        qty: r.get("qty")?,
        kot_qty: r.get("kot_qty")?,
        note: r.get("note")?,
        discount: serde_json::from_str(&r.get::<_, String>("discount")?).unwrap_or_default(),
        billed_qty: r.get("billed_qty")?,
        addons: serde_json::from_str(&r.get::<_, String>("addons")?).unwrap_or_default(),
    })
}
fn map_bill(r: &Row) -> rusqlite::Result<Bill> {
    let lines: String = r.get("lines")?;
    let total: Paise = r.get("total")?;
    let status: String = r.get("status")?;
    let payment_mode: Option<String> = r.get("payment_mode")?;
    let payment_ref: Option<String> = r.get("payment_ref")?;
    let mut payments: Vec<PaymentPart> =
        serde_json::from_str(&r.get::<_, String>("payments")?).unwrap_or_default();
    // Bills paid before split payments existed: one part, the whole amount.
    if payments.is_empty() && status == "paid" {
        if let Some(m) = &payment_mode {
            payments.push(PaymentPart {
                mode: m.clone(),
                amount: total,
                reference: payment_ref.clone().unwrap_or_default(),
            });
        }
    }
    Ok(Bill {
        payments,
        source: r.get("source")?,
        source_ref: r.get("source_ref")?,
        split_part: r.get("split_part")?,
        id: r.get("id")?,
        number: r.get("number")?,
        gstin: r.get("gstin")?,
        revision: r.get("revision")?,
        root_id: r.get("root_id")?,
        superseded_by: r.get("superseded_by")?,
        revise_reason: r.get("revise_reason")?,
        revised_at: r.get("revised_at")?,
        exported_at: r.get("exported_at")?,
        order_id: r.get("order_id")?,
        order_kind: r.get("order_kind")?,
        table_name: r.get("table_name")?,
        created_at: r.get("created_at")?,
        created_by: r.get("created_by_name")?,
        guests: r.get("guests")?,
        lines: serde_json::from_str(&lines).unwrap_or_default(),
        subtotal: r.get("subtotal")?,
        item_discount: r.get("item_discount")?,
        discount: r.get("discount")?,
        discount_label: r.get("discount_label")?,
        service_charge: r.get("service_charge")?,
        service_charge_bp: r.get("service_charge_bp")?,
        taxable: r.get("taxable")?,
        cgst: r.get("cgst")?,
        sgst: r.get("sgst")?,
        gst_rate_bp: r.get("gst_rate_bp")?,
        prices_include_gst: r.get("prices_include_gst")?,
        round_off: r.get("round_off")?,
        total,
        status: BillStatus::parse(&status),
        payment_mode,
        payment_ref,
        payment_provider: r.get("payment_provider")?,
        paid_at: r.get("paid_at")?,
        cancel_reason: r.get("cancel_reason")?,
        cancelled_at: r.get("cancelled_at")?,
        print_count: r.get("print_count")?,
        customer_name: r.get("customer_name")?,
        customer_phone: r.get("customer_phone")?,
    })
}

const BILL_SELECT: &str =
    "SELECT b.*, u.name AS created_by_name FROM bills b LEFT JOIN users u ON u.id = b.created_by";

/// Can TableBill create this folder and write a file in it?
/// Is a daily backup due? It is when no backup was made since the most
/// recent backup time (today's, or yesterday's if today's hasn't come yet).
pub fn backup_due(
    last: Option<chrono::NaiveDateTime>,
    now: chrono::NaiveDateTime,
    at: chrono::NaiveTime,
) -> bool {
    let today = now.date().and_time(at);
    let latest = if now >= today {
        today
    } else {
        today - chrono::Duration::days(1)
    };
    match last {
        None => true,
        Some(l) => l < latest,
    }
}

pub fn check_folder_writable(dir: &std::path::Path) -> std::io::Result<()> {
    if !dir.is_absolute() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a full folder path",
        ));
    }
    std::fs::create_dir_all(dir)?;
    let probe = dir.join(".tablebill-write-check");
    std::fs::write(&probe, b"ok")?;
    std::fs::remove_file(&probe)
}

fn clean_name(s: &str, what: &str, max: usize) -> Result<String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(Error::invalid(format!("{what} cannot be empty")));
    }
    if s.chars().count() > max {
        return Err(Error::invalid(format!(
            "{what} is too long (max {max} characters)"
        )));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(Error::invalid(format!(
            "{what} has characters that are not allowed"
        )));
    }
    Ok(s.to_string())
}

impl Store {
    // ======================= opening =======================

    /// The data folder to open: the one the owner chose, or the standard one.
    pub fn default_data_dir() -> PathBuf {
        crate::location::resolve()
    }

    /// Copy the live data to another folder and check the copy opens with
    /// the same bills. A backup is made first. Returns the store for the new
    /// folder; the caller switches to it and then removes the old copy.
    pub fn copy_to(&self, new_dir: &Path) -> Result<Store> {
        crate::location::check_new_dir(new_dir, &self.data_dir)?;
        std::fs::create_dir_all(new_dir)
            .map_err(|e| Error::invalid(format!("Can't use that folder: {e}")))?;
        check_folder_writable(new_dir)?;
        self.backup_now()?;
        let count = |db: &Connection| -> Result<(i64, i64, i64)> {
            Ok(db.query_row(
                "SELECT (SELECT count(*) FROM bills), (SELECT count(*) FROM orders), (SELECT count(*) FROM audit_log)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        };
        let before = count(&self.db())?;
        let dest = new_dir.join(DB_FILE);
        let result = (|| -> Result<Store> {
            db::backup_to(&self.db(), &dest, &self.key)?;
            let loc = keystore::store(new_dir, &self.key)?;
            let store = Self::open_with_key(new_dir, self.key.clone(), loc)?;
            let after = count(&store.db())?;
            if after.0 != before.0 || after.1 != before.1 || after.2 < before.2 {
                return Err(Error::Other(
                    "The copy in the new folder did not match. Nothing was changed".into(),
                ));
            }
            Ok(store)
        })();
        if result.is_err() {
            for f in crate::location::data_files(new_dir) {
                let _ = std::fs::remove_file(f);
            }
            keystore::forget(new_dir);
        }
        result
    }

    pub fn open(data_dir: &Path) -> Result<OpenOutcome> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join(DB_FILE);
        let exists = db_path.exists();
        let (key, loc) = match keystore::load(data_dir) {
            Some(k) => k,
            None if exists => return Ok(OpenOutcome::NeedsRecoveryKey),
            None => {
                let k = keystore::generate();
                let loc = keystore::store(data_dir, &k)?;
                (k, loc)
            }
        };
        if exists && !db::key_opens(&db_path, &key) {
            return Ok(OpenOutcome::NeedsRecoveryKey);
        }
        Ok(OpenOutcome::Ready(Box::new(Self::open_with_key(
            data_dir, key, loc,
        )?)))
    }

    /// Unlock existing data with the owner's recovery key (new computer, reinstall).
    pub fn open_with_recovery_key(data_dir: &Path, recovery_key: &str) -> Result<Store> {
        let key = keystore::from_recovery_key(recovery_key)?;
        let db_path = data_dir.join(DB_FILE);
        if !db::key_opens(&db_path, &key) {
            return Err(Error::invalid(
                "This recovery key does not unlock the data on this computer",
            ));
        }
        let loc = keystore::store(data_dir, &key)?;
        Self::open_with_key(data_dir, key, loc)
    }

    fn open_with_key(data_dir: &Path, key: String, loc: KeyLocation) -> Result<Store> {
        let conn = db::open(&data_dir.join(DB_FILE), &key)?;
        let settings: Settings = conn
            .query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Ok(Store {
            conn: Mutex::new(conn),
            key,
            key_location: loc,
            data_dir: data_dir.to_path_buf(),
            settings: RwLock::new(settings),
            listeners: RwLock::new(Vec::new()),
            webhooks: Mutex::new(events::start_webhook_worker()),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
    pub fn key_location(&self) -> KeyLocation {
        self.key_location
    }

    // ======================= events & audit =======================

    pub fn add_listener(&self, l: Arc<dyn EventListener>) {
        self.listeners.write().unwrap().push(l);
    }

    pub fn emit(&self, name: &str, data: serde_json::Value) {
        let event = Event::new(name, data);
        for l in self.listeners.read().unwrap().iter() {
            l.on_event(&event);
        }
        let hooks: Vec<(String, String, String, String)> = {
            let db = self.db();
            let mut st = match db
                .prepare("SELECT name, url, secret, events FROM webhooks WHERE active = 1")
            {
                Ok(s) => s,
                Err(_) => return,
            };
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .map(|rows| rows.filter_map(|r| r.ok()).collect())
                .unwrap_or_default()
        };
        let tx = self.webhooks.lock().unwrap();
        for (hook_name, url, secret, evs) in hooks {
            let list: Vec<String> = serde_json::from_str(&evs).unwrap_or_default();
            if list.iter().any(|e| e == "*" || e == name) {
                let _ = tx.send(Delivery {
                    url,
                    secret,
                    hook_name,
                    event: event.clone(),
                });
            }
        }
    }

    /// Record something done outside the store (e.g. the data folder moved).
    pub fn log_event(&self, a: &Actor, action: &str, detail: impl Into<String>) -> Result<()> {
        Self::audit(&self.db(), a, action, detail)
    }

    fn audit(db: &Connection, a: &Actor, action: &str, detail: impl Into<String>) -> Result<()> {
        db.execute(
            "INSERT INTO audit_log (at, user_id, actor, action, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![now(), a.user_id, a.name, action, detail.into()],
        )?;
        Ok(())
    }

    pub fn audit_log(&self, a: &Actor, limit: i64) -> Result<Vec<AuditEntry>> {
        require_owner(a)?;
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, at, actor, action, detail FROM audit_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit.clamp(1, 5_000)], |r| {
            Ok(AuditEntry {
                id: r.get(0)?,
                at: r.get(1)?,
                actor: r.get(2)?,
                action: r.get(3)?,
                detail: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ======================= setup & users =======================

    pub fn is_setup(&self) -> Result<bool> {
        Ok(self.db().query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'owner' AND active = 1)",
            [],
            |r| r.get(0),
        )?)
    }

    /// First run: create the owner and save the restaurant name.
    pub fn setup(&self, business_name: &str, owner_name: &str, pin: &str) -> Result<SetupResult> {
        if self.is_setup()? {
            return Err(Error::Conflict("TableBill is already set up".into()));
        }
        let business_name = clean_name(business_name, "Restaurant name", 80)?;
        let owner_name = clean_name(owner_name, "Your name", 40)?;
        security::check_pin_format(pin)?;
        let hash = security::hash_pin(pin)?;
        let user = {
            let db = self.db();
            db.execute(
                "INSERT INTO users (name, role, pin_hash, created_at) VALUES (?1, 'owner', ?2, ?3)",
                params![owner_name, hash, now()],
            )?;
            let id = db.last_insert_rowid();
            let user = User {
                id,
                name: owner_name.clone(),
                role: Role::Owner,
                active: true,
            };
            Self::audit(
                &db,
                &Actor {
                    user_id: Some(id),
                    name: owner_name,
                    role: Role::Owner,
                },
                "setup",
                "TableBill set up",
            )?;
            user
        };
        let mut s = self.settings();
        s.business.name = business_name.clone();
        s.upi.payee_name = business_name;
        self.write_settings(&s)?;
        Ok(SetupResult {
            user,
            recovery_key: keystore::to_recovery_key(&self.key),
        })
    }

    pub fn recovery_key(&self, a: &Actor, pin: &str) -> Result<String> {
        require_owner(a)?;
        let id = a.user_id.ok_or(Error::Forbidden)?;
        let hash: String =
            self.db()
                .query_row("SELECT pin_hash FROM users WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
        if !security::verify_pin(pin, &hash) {
            return Err(Error::invalid("Wrong PIN"));
        }
        Ok(keystore::to_recovery_key(&self.key))
    }

    /// Names shown on the sign-in screen (no PINs, no roles).
    pub fn login_users(&self) -> Result<Vec<User>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT * FROM users WHERE active = 1 ORDER BY role = 'kitchen', role = 'staff', name",
        )?;
        let rows = st.query_map([], map_user)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn users(&self, a: &Actor) -> Result<Vec<User>> {
        require_owner(a)?;
        let db = self.db();
        let mut st = db.prepare("SELECT * FROM users ORDER BY active DESC, role, name")?;
        let rows = st.query_map([], map_user)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Check a PIN; returns a new session token. Rate limiting is done by the server.
    pub fn login(&self, user_id: i64, pin: &str, device: &str) -> Result<(String, User)> {
        let row: Option<(User, String)> = self
            .db()
            .query_row(
                "SELECT * FROM users WHERE id = ?1 AND active = 1",
                [user_id],
                |r| Ok((map_user(r)?, r.get::<_, String>("pin_hash")?)),
            )
            .optional()?;
        let Some((user, hash)) = row else {
            return Err(Error::Unauthorized);
        };
        if !security::verify_pin(pin, &hash) {
            return Err(Error::invalid("Wrong PIN"));
        }
        let token = security::random_hex(32);
        let db = self.db();
        db.execute(
            "INSERT INTO sessions (token_hash, user_id, device, created_at, last_seen) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![security::sha256_hex(&token), user.id, device.chars().take(120).collect::<String>(), now()],
        )?;
        Ok((token, user))
    }

    /// "Forgot PIN?": an owner sets a new PIN by proving they hold the
    /// recovery key shown at setup. Signs that owner out everywhere.
    pub fn reset_owner_pin(&self, user_id: i64, recovery_key: &str, new_pin: &str) -> Result<()> {
        let key = keystore::from_recovery_key(recovery_key).map_err(|_| {
            Error::invalid("That recovery key is not right. Check the letters and numbers.")
        })?;
        if !security::constant_eq(&key, &self.key) {
            return Err(Error::invalid(
                "That recovery key is not right. Check the letters and numbers.",
            ));
        }
        security::check_pin_format(new_pin)?;
        let db = self.db();
        let role: Option<String> = db
            .query_row(
                "SELECT role FROM users WHERE id = ?1 AND active = 1",
                [user_id],
                |r| r.get(0),
            )
            .optional()?;
        if role.as_deref() != Some("owner") {
            return Err(Error::invalid(
                "Only an owner's PIN can be reset with the recovery key. Staff: ask the owner.",
            ));
        }
        let hash = security::hash_pin(new_pin)?;
        db.execute(
            "UPDATE users SET pin_hash = ?1 WHERE id = ?2",
            params![hash, user_id],
        )?;
        db.execute("DELETE FROM sessions WHERE user_id = ?1", [user_id])?;
        let a = Actor {
            user_id: Some(user_id),
            name: "Recovery key".into(),
            role: Role::Owner,
        };
        Self::audit(
            &db,
            &a,
            "user.pin_reset",
            "PIN reset with the recovery key".to_string(),
        )?;
        Ok(())
    }

    pub fn session(&self, token: &str) -> Result<Actor> {
        let db = self.db();
        let hash = security::sha256_hex(token);
        let row: Option<(User, String)> = db
            .query_row(
                "SELECT u.*, s.last_seen FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token_hash = ?1 AND u.active = 1",
                [&hash],
                |r| Ok((map_user(r)?, r.get::<_, String>("last_seen")?)),
            )
            .optional()?;
        let Some((user, last_seen)) = row else {
            return Err(Error::Unauthorized);
        };
        // Sessions end after 14 days without use.
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&last_seen) {
            let idle = chrono::Local::now().signed_duration_since(t);
            if idle > chrono::Duration::days(14) {
                db.execute("DELETE FROM sessions WHERE token_hash = ?1", [&hash])?;
                return Err(Error::Unauthorized);
            }
            if idle > chrono::Duration::minutes(5) {
                db.execute(
                    "UPDATE sessions SET last_seen = ?1 WHERE token_hash = ?2",
                    params![now(), hash],
                )?;
            }
        }
        Ok(Actor {
            user_id: Some(user.id),
            name: user.name,
            role: user.role,
        })
    }

    pub fn logout(&self, token: &str) -> Result<()> {
        self.db().execute(
            "DELETE FROM sessions WHERE token_hash = ?1",
            [security::sha256_hex(token)],
        )?;
        Ok(())
    }

    pub fn save_user(
        &self,
        a: &Actor,
        id: Option<i64>,
        name: &str,
        role: Role,
        pin: Option<&str>,
        active: bool,
    ) -> Result<User> {
        require_owner(a)?;
        let name = clean_name(name, "Name", 40)?;
        let hash = match pin.filter(|p| !p.is_empty()) {
            Some(p) => {
                security::check_pin_format(p)?;
                Some(security::hash_pin(p)?)
            }
            None => None,
        };
        let db = self.db();
        let id = match id {
            None => {
                let hash = hash.ok_or_else(|| Error::invalid("Choose a PIN for the new person"))?;
                db.execute(
                    "INSERT INTO users (name, role, pin_hash, active, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![name, role.as_str(), hash, active, now()],
                )?;
                let id = db.last_insert_rowid();
                Self::audit(&db, a, "user.create", format!("{name} ({})", role.as_str()))?;
                id
            }
            Some(id) => {
                let owners: i64 = db.query_row(
                    "SELECT count(*) FROM users WHERE role = 'owner' AND active = 1 AND id != ?1",
                    [id],
                    |r| r.get(0),
                )?;
                if owners == 0 && (role != Role::Owner || !active) {
                    return Err(Error::invalid(
                        "There must always be at least one active owner",
                    ));
                }
                db.execute(
                    "UPDATE users SET name = ?1, role = ?2, active = ?3 WHERE id = ?4",
                    params![name, role.as_str(), active, id],
                )?;
                if let Some(h) = hash {
                    db.execute(
                        "UPDATE users SET pin_hash = ?1 WHERE id = ?2",
                        params![h, id],
                    )?;
                    db.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
                }
                if !active {
                    db.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
                }
                Self::audit(
                    &db,
                    a,
                    "user.update",
                    format!("{name} ({}, active: {active})", role.as_str()),
                )?;
                id
            }
        };
        Ok(db.query_row("SELECT * FROM users WHERE id = ?1", [id], map_user)?)
    }

    pub fn change_own_pin(&self, a: &Actor, old_pin: &str, new_pin: &str) -> Result<()> {
        let id = a.user_id.ok_or(Error::Forbidden)?;
        security::check_pin_format(new_pin)?;
        let db = self.db();
        let hash: String = db.query_row("SELECT pin_hash FROM users WHERE id = ?1", [id], |r| {
            r.get(0)
        })?;
        if !security::verify_pin(old_pin, &hash) {
            return Err(Error::invalid("Current PIN is wrong"));
        }
        db.execute(
            "UPDATE users SET pin_hash = ?1 WHERE id = ?2",
            params![security::hash_pin(new_pin)?, id],
        )?;
        Self::audit(&db, a, "user.pin", "Changed own PIN")?;
        Ok(())
    }

    // ======================= settings =======================

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    fn write_settings(&self, s: &Settings) -> Result<()> {
        let json = serde_json::to_string(s)?;
        self.db().execute(
            "INSERT INTO meta (key, value) VALUES ('settings', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [json],
        )?;
        *self.settings.write().unwrap() = s.clone();
        Ok(())
    }

    pub fn save_settings(&self, a: &Actor, mut s: Settings) -> Result<Settings> {
        require_owner(a)?;
        s.validate()?;
        let old = self.settings();
        // The UI never sees the email password; keep the stored one unless a new one is typed.
        if s.email.password == "********" || s.email.password.is_empty() {
            s.email.password = old.email.password.clone();
        }
        s.business.gstin = s.business.gstin.trim().to_uppercase();
        // A folder the owner picked must exist (or be creatable) and accept files.
        for (dir, what) in [(&s.backup.folder, "backup"), (&s.export_dir, "save")] {
            let changed = if what == "backup" {
                *dir != old.backup.folder
            } else {
                *dir != old.export_dir
            };
            if changed && !dir.trim().is_empty() {
                check_folder_writable(std::path::Path::new(dir.trim())).map_err(|e| {
                    Error::invalid(format!(
                        "TableBill can't use that {what} folder ({e}). Choose another one"
                    ))
                })?;
            }
        }
        self.write_settings(&s)?;
        Self::audit(&self.db(), a, "settings.update", "Settings saved")?;
        self.emit("settings.updated", json!({}));
        Ok(s)
    }

    // ======================= tables =======================

    pub fn tables(&self, include_inactive: bool) -> Result<Vec<DiningTable>> {
        let db = self.db();
        let sql = if include_inactive {
            "SELECT * FROM dining_tables WHERE kind = 'table' ORDER BY active DESC, section, sort, id"
        } else {
            "SELECT * FROM dining_tables WHERE active = 1 AND kind = 'table' ORDER BY section, sort, id"
        };
        let mut st = db.prepare(sql)?;
        let rows = st.query_map([], map_table)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_table(&self, a: &Actor, t: &DiningTable) -> Result<DiningTable> {
        require_owner(a)?;
        let name = clean_name(&t.name, "Table name", 20)?;
        if !(1..=100).contains(&t.seats) {
            return Err(Error::invalid("Chairs must be between 1 and 100"));
        }
        let db = self.db();
        let id = if t.id == 0 {
            db.execute(
                "INSERT INTO dining_tables (name, seats, section, sort, active) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, t.seats, t.section.trim(), t.sort, t.active],
            )?;
            db.last_insert_rowid()
        } else {
            if !t.active {
                let open: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id = ?1 AND status = 'open')",
                    [t.id],
                    |r| r.get(0),
                )?;
                if open {
                    return Err(Error::Conflict(
                        "This table has an open order. Bill it first".into(),
                    ));
                }
            }
            db.execute(
                "UPDATE dining_tables SET name = ?1, seats = ?2, section = ?3, sort = ?4, active = ?5 WHERE id = ?6",
                params![name, t.seats, t.section.trim(), t.sort, t.active, t.id],
            )?;
            t.id
        };
        Self::audit(&db, a, "table.save", format!("{name} ({} chairs)", t.seats))?;
        let out = db.query_row("SELECT * FROM dining_tables WHERE id = ?1", [id], map_table)?;
        drop(db);
        self.emit("tables.updated", json!({ "table": out }));
        Ok(out)
    }

    /// Quick setup: add `count` tables named prefix1, prefix2…
    pub fn add_tables(
        &self,
        a: &Actor,
        count: i64,
        seats: i64,
        prefix: &str,
        section: &str,
    ) -> Result<Vec<DiningTable>> {
        require_owner(a)?;
        if !(1..=200).contains(&count) {
            return Err(Error::invalid("Add between 1 and 200 tables at a time"));
        }
        let start: i64 = self.db().query_row(
            "SELECT count(*) FROM dining_tables WHERE kind = 'table'",
            [],
            |r| r.get(0),
        )?;
        let prefix = if prefix.trim().is_empty() {
            "T"
        } else {
            prefix.trim()
        };
        let mut out = Vec::new();
        for i in 1..=count {
            let t = DiningTable {
                id: 0,
                name: format!("{prefix}{}", start + i),
                seats,
                section: section.to_string(),
                sort: start + i,
                active: true,
            };
            out.push(self.save_table(a, &t)?);
        }
        Ok(out)
    }

    pub fn delete_table(&self, a: &Actor, id: i64) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        let used: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id = ?1)",
            [id],
            |r| r.get(0),
        )?;
        if used {
            let open: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id = ?1 AND status = 'open')",
                [id],
                |r| r.get(0),
            )?;
            if open {
                return Err(Error::Conflict(
                    "This table has an open order. Bill it first".into(),
                ));
            }
            // Keep history: hide instead of deleting.
            db.execute("UPDATE dining_tables SET active = 0 WHERE id = ?1", [id])?;
        } else {
            db.execute("DELETE FROM dining_tables WHERE id = ?1", [id])?;
        }
        Self::audit(&db, a, "table.delete", format!("table #{id}"))?;
        drop(db);
        self.emit("tables.updated", json!({ "deleted": id }));
        Ok(())
    }

    // ======================= menu =======================

    pub fn categories(&self, include_inactive: bool) -> Result<Vec<Category>> {
        let db = self.db();
        let sql = if include_inactive {
            "SELECT * FROM categories ORDER BY sort, name"
        } else {
            "SELECT * FROM categories WHERE active = 1 ORDER BY sort, name"
        };
        let mut st = db.prepare(sql)?;
        let rows = st.query_map([], map_category)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_category(&self, a: &Actor, c: &Category) -> Result<Category> {
        require_owner(a)?;
        let name = clean_name(&c.name, "Category name", 40)?;
        let addons = serde_json::to_string(&clean_addons(&c.addons)?)?;
        let db = self.db();
        let id = if c.id == 0 {
            db.execute(
                "INSERT INTO categories (name, sort, active, addons) VALUES (?1, ?2, ?3, ?4)",
                params![name, c.sort, c.active, addons],
            )?;
            db.last_insert_rowid()
        } else {
            db.execute(
                "UPDATE categories SET name = ?1, sort = ?2, active = ?3, addons = ?4 WHERE id = ?5",
                params![name, c.sort, c.active, addons, c.id],
            )?;
            c.id
        };
        Self::audit(&db, a, "category.save", name)?;
        let out = db.query_row("SELECT * FROM categories WHERE id = ?1", [id], map_category)?;
        drop(db);
        self.emit("menu.updated", json!({}));
        Ok(out)
    }

    pub fn delete_category(&self, a: &Actor, id: i64) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        let items: i64 = db.query_row(
            "SELECT count(*) FROM menu_items WHERE category_id = ?1 AND active = 1",
            [id],
            |r| r.get(0),
        )?;
        if items > 0 {
            return Err(Error::Conflict(format!(
                "Move or remove the {items} item(s) in this category first"
            )));
        }
        db.execute("UPDATE categories SET active = 0 WHERE id = ?1", [id])?;
        Self::audit(&db, a, "category.delete", format!("category #{id}"))?;
        drop(db);
        self.emit("menu.updated", json!({}));
        Ok(())
    }

    pub fn menu(&self, include_inactive: bool) -> Result<Vec<MenuItem>> {
        let db = self.db();
        let sql = if include_inactive {
            "SELECT * FROM menu_items ORDER BY sort, name"
        } else {
            "SELECT * FROM menu_items WHERE active = 1 ORDER BY sort, name"
        };
        let mut st = db.prepare(sql)?;
        let rows = st.query_map([], map_item)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn validate_item(item: &MenuItem) -> Result<(String, Vec<Portion>)> {
        let name = clean_name(&item.name, "Item name", 80)?;
        if item.portions.is_empty() {
            return Err(Error::invalid("Add a price"));
        }
        if item.portions.len() > 10 {
            return Err(Error::invalid("An item can have at most 10 portions"));
        }
        let mut portions = Vec::new();
        for p in &item.portions {
            if p.price < 0 || p.price > 10_000_000 {
                return Err(Error::invalid(format!("Price for '{name}' looks wrong")));
            }
            let pname = p.name.trim().to_string();
            if pname.chars().count() > 20 {
                return Err(Error::invalid("Portion names can be at most 20 characters"));
            }
            if portions
                .iter()
                .any(|q: &Portion| q.name.eq_ignore_ascii_case(&pname))
            {
                return Err(Error::invalid(format!("Portion '{pname}' is listed twice")));
            }
            portions.push(Portion {
                name: pname,
                price: p.price,
            });
        }
        if portions.len() > 1 && portions.iter().any(|p| p.name.is_empty()) {
            return Err(Error::invalid(
                "When an item has more than one portion, give each portion a name",
            ));
        }
        Ok((name, portions))
    }

    pub fn save_item(&self, a: &Actor, item: &MenuItem) -> Result<MenuItem> {
        require_owner(a)?;
        let (name, portions) = Self::validate_item(item)?;
        let portions_json = serde_json::to_string(&portions)?;
        let addons = serde_json::to_string(&clean_addons(&item.addons)?)?;
        let db = self.db();
        let id = if item.id == 0 {
            db.execute(
                "INSERT INTO menu_items (category_id, name, code, veg, portions, active, sort, addons) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![item.category_id, name, item.code.trim(), item.veg, portions_json, item.active, item.sort, addons],
            )?;
            db.last_insert_rowid()
        } else {
            db.execute(
                "UPDATE menu_items SET category_id = ?1, name = ?2, code = ?3, veg = ?4, portions = ?5, active = ?6, sort = ?7, addons = ?8 WHERE id = ?9",
                params![item.category_id, name, item.code.trim(), item.veg, portions_json, item.active, item.sort, addons, item.id],
            )?;
            item.id
        };
        Self::audit(&db, a, "menu.save", name)?;
        let out = db.query_row("SELECT * FROM menu_items WHERE id = ?1", [id], map_item)?;
        drop(db);
        self.emit("menu.updated", json!({ "item": out }));
        Ok(out)
    }

    pub fn delete_item(&self, a: &Actor, id: i64) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        db.execute("UPDATE menu_items SET active = 0 WHERE id = ?1", [id])?;
        Self::audit(&db, a, "menu.delete", format!("item #{id}"))?;
        drop(db);
        self.emit("menu.updated", json!({ "deleted": id }));
        Ok(())
    }

    /// Import a menu from CSV: Category, Item, Portion, Price[, Veg][, Code].
    /// Rows with the same Category + Item become one item with several portions.
    pub fn import_menu_csv(&self, a: &Actor, csv: &str) -> Result<usize> {
        require_owner(a)?;
        type Group = (Vec<Portion>, Option<bool>, String, usize);
        let mut grouped: BTreeMap<(String, String), Group> = BTreeMap::new();
        for (n, raw) in csv.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            let cols = split_csv_line(line);
            if n == 0
                && cols
                    .first()
                    .map(|c| c.eq_ignore_ascii_case("category"))
                    .unwrap_or(false)
            {
                continue;
            }
            if cols.len() < 4 {
                return Err(Error::invalid(format!(
                    "Line {}: needs at least 4 columns: Category, Item, Portion, Price",
                    n + 1
                )));
            }
            let price = crate::money::parse(&cols[3]).ok_or_else(|| {
                Error::invalid(format!(
                    "Line {}: price '{}' is not a number",
                    n + 1,
                    cols[3]
                ))
            })?;
            let veg = cols
                .get(4)
                .and_then(|v| match v.trim().to_ascii_lowercase().as_str() {
                    "veg" | "v" | "yes" | "y" | "1" | "true" => Some(true),
                    "non-veg" | "nonveg" | "nv" | "no" | "n" | "0" | "false" | "egg" => Some(false),
                    _ => None,
                });
            let code = cols.get(5).cloned().unwrap_or_default();
            let entry = grouped
                .entry((cols[0].trim().to_string(), cols[1].trim().to_string()))
                .or_insert((Vec::new(), veg, code, n));
            entry.0.push(Portion {
                name: cols[2].trim().to_string(),
                price,
            });
        }
        let mut cats: BTreeMap<String, i64> = self
            .categories(true)?
            .into_iter()
            .map(|c| (c.name.to_lowercase(), c.id))
            .collect();
        let mut sorted: Vec<_> = grouped.into_iter().collect();
        sorted.sort_by_key(|(_, v)| v.3);
        let mut count = 0;
        for ((cat, name), (portions, veg, code, order)) in sorted {
            let category_id = if cat.is_empty() {
                None
            } else if let Some(id) = cats.get(&cat.to_lowercase()) {
                Some(*id)
            } else {
                let c = self.save_category(
                    a,
                    &Category {
                        id: 0,
                        name: cat.clone(),
                        sort: cats.len() as i64,
                        active: true,
                        addons: vec![],
                    },
                )?;
                cats.insert(cat.to_lowercase(), c.id);
                Some(c.id)
            };
            self.save_item(
                a,
                &MenuItem {
                    id: 0,
                    category_id,
                    name,
                    code,
                    veg,
                    portions,
                    active: true,
                    sort: order as i64,
                    addons: vec![],
                },
            )?;
            count += 1;
        }
        Ok(count)
    }

    // ======================= orders =======================

    fn load_order(db: &Connection, order_id: i64) -> Result<Order> {
        let mut order = db
            .query_row(
                "SELECT o.*, t.name AS table_name, u.name AS opened_by_name FROM orders o
                 JOIN dining_tables t ON t.id = o.table_id LEFT JOIN users u ON u.id = o.opened_by WHERE o.id = ?1",
                [order_id],
                |r| {
                    let kind: String = r.get("kind")?;
                    let token: Option<i64> = r.get("token")?;
                    let source: String = r.get("source")?;
                    let source_ref: String = r.get("source_ref")?;
                    Ok(Order {
                        id: r.get("id")?,
                        table_id: r.get("table_id")?,
                        table_name: if !source.is_empty() {
                            format!("{source} #{source_ref}")
                        } else if kind == "takeaway" {
                            format!("Takeaway #{}", token.unwrap_or(0))
                        } else {
                            r.get("table_name")?
                        },
                        source,
                        source_ref,
                        bills: Vec::new(),
                        kind,
                        token,
                        status: r.get("status")?,
                        guests: r.get("guests")?,
                        opened_at: r.get("opened_at")?,
                        opened_by: r.get("opened_by_name")?,
                        kot_count: r.get("kot_count")?,
                        lines: Vec::new(),
                        subtotal: 0,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::not_found("Order not found"))?;
        let mut st = db.prepare("SELECT * FROM order_lines WHERE order_id = ?1 ORDER BY id")?;
        order.lines = st
            .query_map([order_id], map_line)?
            .collect::<rusqlite::Result<_>>()?;
        order.subtotal = order.lines.iter().map(|l| l.amount()).sum();
        let mut st = db.prepare(
            "SELECT id, number, revision, total, status FROM bills WHERE order_id = ?1 AND superseded_by IS NULL ORDER BY id",
        )?;
        order.bills = st
            .query_map([order_id], |r| {
                let number: String = r.get(1)?;
                let rev: i64 = r.get(2)?;
                Ok(BillRef {
                    id: r.get(0)?,
                    number: if rev > 0 {
                        format!("{number} (Rev {rev})")
                    } else {
                        number
                    },
                    total: r.get(3)?,
                    status: BillStatus::parse(&r.get::<_, String>(4)?),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(order)
    }

    pub fn order(&self, order_id: i64) -> Result<Order> {
        Self::load_order(&self.db(), order_id)
    }

    pub fn open_order_for_table(&self, table_id: i64) -> Result<Option<Order>> {
        let db = self.db();
        let id: Option<i64> = db
            .query_row(
                "SELECT id FROM orders WHERE table_id = ?1 AND status = 'open'",
                [table_id],
                |r| r.get(0),
            )
            .optional()?;
        id.map(|id| Self::load_order(&db, id)).transpose()
    }

    pub fn open_orders(&self) -> Result<Vec<Order>> {
        let db = self.db();
        let ids: Vec<i64> = db
            .prepare("SELECT id FROM orders WHERE status = 'open' ORDER BY id")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids.into_iter()
            .map(|id| Self::load_order(&db, id))
            .collect()
    }

    /// Floor plan: every table with its live order total (after item discounts),
    /// then every open takeaway order.
    pub fn floor(&self) -> Result<Vec<TableStatus>> {
        let tables = self.tables(false)?;
        let orders = self.open_orders()?;
        let bookings = if self.settings().features.reservations {
            self.bookings_for_floor()?
        } else {
            Vec::new()
        };
        let booking_for =
            |t: &DiningTable| bookings.iter().find(|b| b.table_id == Some(t.id)).cloned();
        let status = |t: DiningTable, o: Option<&Order>| match o {
            Some(o) => TableStatus {
                order_id: Some(o.id),
                opened_at: Some(o.opened_at.clone()),
                guests: o.guests,
                items: o.lines.iter().map(|l| l.open_qty()).sum(),
                amount: o.subtotal,
                pending_kot: o.lines.iter().filter(|l| l.qty != l.kot_qty).count() as i64,
                takeaway: o.kind == "takeaway",
                source: o.source.clone(),
                part_billed: o.lines.iter().any(|l| l.billed_qty > 0),
                booking: None,
                table: t,
            },
            None => TableStatus {
                booking: booking_for(&t),
                table: t,
                order_id: None,
                opened_at: None,
                guests: None,
                items: 0,
                amount: 0,
                pending_kot: 0,
                takeaway: false,
                source: String::new(),
                part_billed: false,
            },
        };
        let mut out: Vec<TableStatus> = tables
            .into_iter()
            .map(|t| {
                let o = orders.iter().find(|o| o.table_id == t.id);
                status(t, o)
            })
            .collect();
        for o in orders.iter().filter(|o| o.kind == "takeaway") {
            let t = DiningTable {
                id: o.table_id,
                name: o.table_name.clone(),
                seats: 0,
                section: if o.source.is_empty() {
                    "Takeaway".into()
                } else {
                    "Online".into()
                },
                sort: o.token.unwrap_or(0),
                active: true,
            };
            out.push(status(t, Some(o)));
        }
        Ok(out)
    }

    /// Start a takeaway order (no table). Returns the new order with its token number.
    pub fn new_takeaway(&self, a: &Actor) -> Result<Order> {
        self.new_takeaway_from(a, "", "")
    }

    /// A takeaway order, or an online order when `source` names the platform.
    pub(crate) fn new_takeaway_from(
        &self,
        a: &Actor,
        source: &str,
        source_ref: &str,
    ) -> Result<Order> {
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let free: Option<i64> = tx
            .query_row(
                "SELECT t.id FROM dining_tables t WHERE t.kind = 'takeaway'
                 AND NOT EXISTS (SELECT 1 FROM orders o WHERE o.table_id = t.id AND o.status = 'open')
                 ORDER BY t.id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let slot = match free {
            Some(id) => id,
            None => {
                let n: i64 = tx.query_row(
                    "SELECT count(*) FROM dining_tables WHERE kind = 'takeaway'",
                    [],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "INSERT INTO dining_tables (name, seats, section, sort, active, kind) VALUES (?1, 0, 'Takeaway', ?2, 1, 'takeaway')",
                    params![format!("TA{}", n + 1), n + 1],
                )?;
                tx.last_insert_rowid()
            }
        };
        let id = Self::ensure_open_order(&tx, a, slot)?;
        if !source.is_empty() {
            tx.execute(
                "UPDATE orders SET source = ?1, source_ref = ?2 WHERE id = ?3",
                params![source, source_ref, id],
            )?;
            Self::audit(&tx, a, "order.online", format!("{source} #{source_ref}"))?;
        }
        tx.commit()?;
        let order = Self::load_order(&db, id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    fn ensure_open_order(db: &Connection, a: &Actor, table_id: i64) -> Result<i64> {
        let active: Option<bool> = db
            .query_row(
                "SELECT active FROM dining_tables WHERE id = ?1",
                [table_id],
                |r| r.get(0),
            )
            .optional()?;
        if active != Some(true) {
            return Err(Error::not_found("Table not found"));
        }
        if let Some(id) = db
            .query_row(
                "SELECT id FROM orders WHERE table_id = ?1 AND status = 'open'",
                [table_id],
                |r| r.get(0),
            )
            .optional()?
        {
            return Ok(id);
        }
        let kind: String = db.query_row(
            "SELECT kind FROM dining_tables WHERE id = ?1",
            [table_id],
            |r| r.get(0),
        )?;
        if kind == "takeaway" {
            // Token numbers start again at 1 every day.
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            let token: i64 = db.query_row(
                "SELECT COALESCE(MAX(token), 0) + 1 FROM orders WHERE kind = 'takeaway' AND substr(opened_at, 1, 10) = ?1",
                [today],
                |r| r.get(0),
            )?;
            db.execute(
                "INSERT INTO orders (table_id, status, opened_at, opened_by, kind, token) VALUES (?1, 'open', ?2, ?3, 'takeaway', ?4)",
                params![table_id, now(), a.user_id, token],
            )?;
        } else {
            db.execute(
                "INSERT INTO orders (table_id, status, opened_at, opened_by) VALUES (?1, 'open', ?2, ?3)",
                params![table_id, now(), a.user_id],
            )?;
        }
        Ok(db.last_insert_rowid())
    }

    fn order_changed(&self, order: &Order) {
        self.emit("order.updated", json!({ "order": order }));
    }

    /// Add a menu item (with any extras chosen) to a table. Opens the table if needed.
    #[allow(clippy::too_many_arguments)]
    pub fn add_item(
        &self,
        a: &Actor,
        table_id: i64,
        item_id: i64,
        portion: &str,
        qty: i64,
        note: &str,
        addons: &[String],
    ) -> Result<Order> {
        if !(1..=999).contains(&qty) {
            return Err(Error::invalid("Quantity must be between 1 and 999"));
        }
        let note = note.trim().chars().take(120).collect::<String>();
        let db = self.db();
        let item = db
            .query_row(
                "SELECT * FROM menu_items WHERE id = ?1 AND active = 1",
                [item_id],
                map_item,
            )
            .optional()?
            .ok_or_else(|| Error::not_found("This item is no longer on the menu"))?;
        let p = item
            .portions
            .iter()
            .find(|p| p.name == portion)
            .or_else(|| {
                if portion.is_empty() && item.portions.len() == 1 {
                    item.portions.first()
                } else {
                    None
                }
            })
            .ok_or_else(|| Error::invalid("Choose a portion"))?
            .clone();
        // Extras: the item's own plus its category's, in the order chosen.
        let mut offered = item.addons.clone();
        if let Some(cid) = item.category_id {
            let cat: Option<String> = db
                .query_row("SELECT addons FROM categories WHERE id = ?1", [cid], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(c) = cat {
                for x in serde_json::from_str::<Vec<Addon>>(&c).unwrap_or_default() {
                    if !offered.iter().any(|o| o.name.eq_ignore_ascii_case(&x.name)) {
                        offered.push(x);
                    }
                }
            }
        }
        let mut chosen: Vec<Addon> = Vec::new();
        for name in addons {
            let x = offered
                .iter()
                .find(|o| o.name.eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| {
                    Error::invalid(format!("'{}' is not an extra for this item", name.trim()))
                })?;
            if !chosen.iter().any(|c| c.name == x.name) {
                chosen.push(x.clone());
            }
        }
        let unit_price = p.price + chosen.iter().map(|x| x.price).sum::<Paise>();
        let addons_json = serde_json::to_string(&chosen)?;
        let tx = db.unchecked_transaction()?;
        let order_id = Self::ensure_open_order(&tx, a, table_id)?;
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM order_lines WHERE order_id = ?1 AND item_id = ?2 AND portion = ?3 AND note = ?4 AND unit_price = ?5
                 AND discount = '{\"type\":\"none\"}' AND addons = ?6",
                params![order_id, item.id, p.name, note, unit_price, addons_json],
                |r| r.get(0),
            )
            .optional()?;
        match existing {
            Some(line) => {
                tx.execute(
                    "UPDATE order_lines SET qty = qty + ?1 WHERE id = ?2",
                    params![qty, line],
                )?;
            }
            None => {
                tx.execute(
                    "INSERT INTO order_lines (order_id, item_id, item_name, portion, unit_price, qty, note, added_at, addons)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![order_id, item.id, item.name, p.name, unit_price, qty, note, now(), addons_json],
                )?;
            }
        }
        tx.commit()?;
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    /// An item not on the menu ("open item"), e.g. a special of the day.
    pub fn add_custom_item(
        &self,
        a: &Actor,
        table_id: i64,
        name: &str,
        price: Paise,
        qty: i64,
    ) -> Result<Order> {
        let name = clean_name(name, "Item name", 80)?;
        if !(0..=10_000_000).contains(&price) || !(1..=999).contains(&qty) {
            return Err(Error::invalid("Check the price and quantity"));
        }
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let order_id = Self::ensure_open_order(&tx, a, table_id)?;
        tx.execute(
            "INSERT INTO order_lines (order_id, item_id, item_name, portion, unit_price, qty, note, added_at)
             VALUES (?1, NULL, ?2, '', ?3, ?4, '', ?5)",
            params![order_id, name, price, qty, now()],
        )?;
        Self::audit(
            &tx,
            a,
            "order.custom_item",
            format!("{name} @ {}", crate::money::format(price)),
        )?;
        tx.commit()?;
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    fn line_order(db: &Connection, line_id: i64) -> Result<(i64, OrderLine)> {
        let (order_id, status): (i64, String) = db
            .query_row(
                "SELECT o.id, o.status FROM order_lines l JOIN orders o ON o.id = l.order_id WHERE l.id = ?1",
                [line_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Error::not_found("Item not found on this order"))?;
        if status != "open" {
            return Err(Error::Conflict("This order has already been billed".into()));
        }
        let line = db.query_row(
            "SELECT * FROM order_lines WHERE id = ?1",
            [line_id],
            map_line,
        )?;
        Ok((order_id, line))
    }

    /// Change quantity. 0 removes the item (kept as a cancellation if the kitchen already has it).
    pub fn set_line_qty(&self, a: &Actor, line_id: i64, qty: i64) -> Result<Order> {
        if !(0..=999).contains(&qty) {
            return Err(Error::invalid("Quantity must be between 0 and 999"));
        }
        let db = self.db();
        let (order_id, line) = Self::line_order(&db, line_id)?;
        if qty < line.billed_qty {
            return Err(Error::Conflict(format!(
                "{} of this item are already on a bill",
                line.billed_qty
            )));
        }
        if qty == 0 && line.kot_qty == 0 {
            db.execute("DELETE FROM order_lines WHERE id = ?1", [line_id])?;
        } else {
            db.execute(
                "UPDATE order_lines SET qty = ?1 WHERE id = ?2",
                params![qty, line_id],
            )?;
        }
        if qty < line.kot_qty {
            Self::audit(
                &db,
                a,
                "order.reduce_after_kot",
                format!(
                    "{}: {} → {} (kitchen already had {})",
                    line.display_name(),
                    line.qty,
                    qty,
                    line.kot_qty
                ),
            )?;
        }
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    pub fn set_line_note(&self, _a: &Actor, line_id: i64, note: &str) -> Result<Order> {
        let db = self.db();
        let (order_id, _) = Self::line_order(&db, line_id)?;
        let note = note.trim().chars().take(120).collect::<String>();
        db.execute(
            "UPDATE order_lines SET note = ?1 WHERE id = ?2",
            params![note, line_id],
        )?;
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    /// Discount on one item, as % or ₹ (on qty × rate of that line).
    pub fn set_line_discount(&self, a: &Actor, line_id: i64, discount: Discount) -> Result<Order> {
        discount.validate()?;
        if !discount.is_none() {
            require_discount_allowed(a, &self.settings())?;
        }
        let db = self.db();
        let (order_id, line) = Self::line_order(&db, line_id)?;
        if line.billed_qty > 0 {
            return Err(Error::Conflict(
                "Part of this item is already on a bill, so its discount cannot change".into(),
            ));
        }
        if let Discount::Amount(v) = discount {
            if v > line.gross() {
                return Err(Error::invalid(
                    "The discount is more than the item's amount",
                ));
            }
        }
        db.execute(
            "UPDATE order_lines SET discount = ?1 WHERE id = ?2",
            params![serde_json::to_string(&discount)?, line_id],
        )?;
        if !discount.is_none() {
            Self::audit(
                &db,
                a,
                "order.item_discount",
                format!(
                    "{}: -{}",
                    line.display_name(),
                    crate::money::format(discount.on(line.gross()))
                ),
            )?;
        }
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    pub fn set_guests(&self, a: &Actor, table_id: i64, guests: Option<i64>) -> Result<Order> {
        if let Some(g) = guests {
            if !(1..=500).contains(&g) {
                return Err(Error::invalid("Guests must be between 1 and 500"));
            }
        }
        let db = self.db();
        let order_id = Self::ensure_open_order(&db, a, table_id)?;
        db.execute(
            "UPDATE orders SET guests = ?1 WHERE id = ?2",
            params![guests, order_id],
        )?;
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        Ok(order)
    }

    /// Move an open order to another (free) table.
    pub fn move_order(&self, a: &Actor, order_id: i64, to_table: i64) -> Result<Order> {
        let db = self.db();
        let busy: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id = ?1 AND status = 'open')",
            [to_table],
            |r| r.get(0),
        )?;
        if busy {
            return Err(Error::Conflict("That table already has an order".into()));
        }
        let before = Self::load_order(&db, order_id)?;
        if before.status != "open" {
            return Err(Error::Conflict("This order has already been billed".into()));
        }
        let target_kind: String = db
            .query_row(
                "SELECT kind FROM dining_tables WHERE id = ?1 AND active = 1",
                [to_table],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::not_found("Table not found"))?;
        if target_kind != "table" {
            return Err(Error::invalid("Choose a table"));
        }
        // A takeaway order moved to a table becomes a dine-in order (guests decided to sit).
        db.execute(
            "UPDATE orders SET table_id = ?1, kind = 'dine_in', token = NULL WHERE id = ?2",
            params![to_table, order_id],
        )?;
        let order = Self::load_order(&db, order_id)?;
        Self::audit(
            &db,
            a,
            "order.move",
            format!("{} → {}", before.table_name, order.table_name),
        )?;
        drop(db);
        self.order_changed(&order);
        self.emit(
            "order.updated",
            json!({ "order": before, "moved_to": order.table_id }),
        );
        Ok(order)
    }

    /// Clear a table without a bill (customer left, order entered by mistake).
    pub fn void_order(&self, a: &Actor, order_id: i64, reason: &str) -> Result<()> {
        let db = self.db();
        let order = Self::load_order(&db, order_id)?;
        if order.status != "open" {
            return Err(Error::Conflict("This order has already been billed".into()));
        }
        let sent = order.lines.iter().any(|l| l.kot_qty > 0);
        let has_items = order.lines.iter().any(|l| l.open_qty() > 0);
        let part_billed = order.lines.iter().any(|l| l.billed_qty > 0);
        if (sent || has_items) && !a.is_owner() {
            return Err(Error::Forbidden);
        }
        if has_items && reason.trim().is_empty() {
            return Err(Error::invalid("Please give a reason"));
        }
        if part_billed {
            // Some items are already on bills: drop only what is left and
            // close the order as billed.
            db.execute(
                "UPDATE order_lines SET qty = billed_qty WHERE order_id = ?1",
                [order_id],
            )?;
            db.execute(
                "UPDATE orders SET status = 'billed', closed_at = ?1 WHERE id = ?2",
                params![now(), order_id],
            )?;
        } else {
            db.execute(
                "UPDATE orders SET status = 'void', closed_at = ?1 WHERE id = ?2",
                params![now(), order_id],
            )?;
        }
        Self::audit(
            &db,
            a,
            "order.void",
            format!(
                "{}: {} items, {} — {}",
                order.table_name,
                order.lines.len(),
                crate::money::format(order.subtotal),
                reason.trim()
            ),
        )?;
        drop(db);
        self.emit(
            "order.updated",
            json!({ "order_id": order_id, "table_id": order.table_id, "status": "void" }),
        );
        Ok(())
    }

    /// Kitchen ticket for everything new (and anything cancelled) since the last one.
    /// Returns None if there is nothing new.
    pub fn send_kot(&self, a: &Actor, order_id: i64) -> Result<Option<Receipt>> {
        let s = self.settings();
        let db = self.db();
        let order = Self::load_order(&db, order_id)?;
        if order.status != "open" {
            return Err(Error::Conflict("This order has already been billed".into()));
        }
        let lines: Vec<KotLine> = order
            .lines
            .iter()
            .filter(|l| l.qty != l.kot_qty)
            .map(|l| KotLine {
                name: l.display_name(),
                qty: l.qty - l.kot_qty,
                note: l.note.clone(),
            })
            .collect();
        if lines.is_empty() {
            return Ok(None);
        }
        let tx = db.unchecked_transaction()?;
        tx.execute(
            "UPDATE order_lines SET kot_qty = qty WHERE order_id = ?1",
            [order_id],
        )?;
        tx.execute(
            "UPDATE orders SET kot_count = kot_count + 1 WHERE id = ?1",
            [order_id],
        )?;
        let kot_no: i64 = tx.query_row(
            "SELECT kot_count FROM orders WHERE id = ?1",
            [order_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO kots (order_id, kot_no, place, takeaway, lines, sent_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                order_id,
                kot_no,
                order.table_name,
                order.kind == "takeaway",
                serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into()),
                a.name,
                now()
            ],
        )?;
        let kot_id = tx.last_insert_rowid();
        tx.commit()?;
        let at = now();
        let r = receipt::kot(&s, &order.table_name, kot_no, &at, Some(&a.name), &lines);
        drop(db);
        self.emit("kot.sent", json!({ "kot_id": kot_id, "order_id": order_id, "table": order.table_name, "kot_no": kot_no, "lines": lines }));
        Ok(Some(r))
    }

    // ======================= bills =======================

    fn charges(s: &Settings, opts: &BillOptions) -> Charges {
        let f = &s.features;
        let sc_on =
            f.service_charge_enabled && opts.service_charge.unwrap_or(f.service_charge_default_on);
        Charges {
            discount: if f.discounts_enabled {
                opts.discount
            } else {
                Discount::None
            },
            service_charge_bp: sc_on.then_some(f.service_charge_bp),
            gst_rate_bp: (f.gst_enabled && f.gst_rate_bp > 0).then_some(f.gst_rate_bp),
            prices_include_gst: f.prices_include_gst,
            round_off: f.round_off,
        }
    }

    /// The items (and how many of each) going on this bill.
    fn bill_selection(order: &Order, opts: &BillOptions) -> Result<Vec<(OrderLine, i64)>> {
        let Some(items) = &opts.items else {
            return Ok(order
                .lines
                .iter()
                .filter(|l| l.open_qty() > 0)
                .map(|l| (l.clone(), l.open_qty()))
                .collect());
        };
        let mut out: Vec<(OrderLine, i64)> = Vec::new();
        for it in items {
            if it.qty == 0 {
                continue;
            }
            let l = order
                .lines
                .iter()
                .find(|l| l.id == it.line_id)
                .ok_or_else(|| Error::invalid("That item is not on this order"))?;
            if out.iter().any(|(o, _)| o.id == l.id) {
                return Err(Error::invalid("An item is listed twice"));
            }
            if it.qty < 0 || it.qty > l.open_qty() {
                return Err(Error::invalid(format!(
                    "Only {} of {} are left to bill",
                    l.open_qty(),
                    l.display_name()
                )));
            }
            out.push((l.clone(), it.qty));
        }
        if out.is_empty() {
            return Err(Error::invalid("Choose the items for this bill"));
        }
        Ok(out)
    }

    /// Takeaway bills have no service charge unless it is asked for.
    fn opts_for(order: &Order, opts: &BillOptions) -> BillOptions {
        let mut o = opts.clone();
        if order.kind == "takeaway" && o.service_charge.is_none() {
            o.service_charge = Some(false);
        }
        o
    }

    /// What the bill will come to, before it is made.
    pub fn preview_bill(&self, order_id: i64, opts: &BillOptions) -> Result<Totals> {
        let s = self.settings();
        let order = self.order(order_id)?;
        let amounts: Vec<LineAmount> = Self::bill_selection(&order, opts)?
            .iter()
            .map(|(l, k)| LineAmount {
                gross: l.unit_price * k,
                discount: l.discount_for(*k),
            })
            .collect();
        Ok(billing::compute(
            &amounts,
            &Self::charges(&s, &Self::opts_for(&order, opts)),
        ))
    }

    /// Make the bill. The table is freed and the bill can no longer change.
    pub fn create_bill(&self, a: &Actor, order_id: i64, opts: &BillOptions) -> Result<Bill> {
        let s = self.settings();
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let (bill, table_id) = Self::write_bill(&tx, &s, a, order_id, opts)?;
        tx.commit()?;
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.emit("bill.created", json!({ "bill": bill }));
        if order.status == "open" {
            self.order_changed(&order);
        } else {
            self.emit(
                "order.updated",
                json!({ "order_id": order_id, "table_id": table_id, "status": "billed" }),
            );
        }
        let _ = self.daily_backup_if_due();
        Ok(bill)
    }

    /// The bill exactly as "Print Bill" would make it, for the print
    /// preview — built by the same code, then thrown away (nothing is saved,
    /// no number is used up).
    pub fn bill_preview_receipt(
        &self,
        a: &Actor,
        order_id: i64,
        opts: &BillOptions,
    ) -> Result<Receipt> {
        let s = self.settings();
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let (bill, _) = Self::write_bill(&tx, &s, a, order_id, opts)?;
        drop(tx); // rolled back
        Ok(receipt::bill(&s, &bill, false))
    }

    /// Writes a bill inside the caller's transaction (no commit, no events).
    fn write_bill(
        tx: &rusqlite::Transaction,
        s: &Settings,
        a: &Actor,
        order_id: i64,
        opts: &BillOptions,
    ) -> Result<(Bill, i64)> {
        opts.discount.validate()?;
        if !opts.discount.is_none() {
            require_discount_allowed(a, s)?;
        }
        let order = Self::load_order(tx, order_id)?;
        if order.status != "open" {
            return Err(Error::Conflict("This order has already been billed".into()));
        }
        if opts.items.is_some() && !s.features.split_bills {
            return Err(Error::invalid("Split bills are switched off in Settings"));
        }
        let picked = Self::bill_selection(&order, opts)?;
        let lines: Vec<BillLine> = picked
            .iter()
            .map(|(l, k)| BillLine {
                name: l.item_name.clone(),
                portion: l.portion.clone(),
                qty: *k,
                unit_price: l.unit_price,
                amount: l.unit_price * k - l.discount_for(*k),
                discount: l.discount_for(*k),
                discount_bp: match l.discount {
                    Discount::Percent(bp) if bp > 0 => Some(bp),
                    _ => None,
                },
                addons: l.addons.clone(),
            })
            .collect();
        if lines.is_empty() {
            return Err(Error::invalid("There is nothing to bill on this table"));
        }
        let opts = &Self::opts_for(&order, opts);
        let charges = Self::charges(s, opts);
        let t = billing::compute(
            &lines
                .iter()
                .map(|l| LineAmount {
                    gross: l.gross(),
                    discount: l.discount,
                })
                .collect::<Vec<_>>(),
            &charges,
        );
        let series = s.numbering.series(chrono::Local::now().date_naive());
        let mut seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM bills WHERE series = ?1",
            [&series],
            |r| r.get(0),
        )?;
        let number = loop {
            let n = s.numbering.format(&series, seq);
            let taken: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM bills WHERE number = ?1)",
                [&n],
                |r| r.get(0),
            )?;
            if !taken {
                break n;
            }
            seq += 1;
        };
        let clean = |o: &Option<String>, max: usize| {
            o.as_ref()
                .map(|v| v.trim().chars().take(max).collect::<String>())
                .filter(|v| !v.is_empty())
        };
        // Does this bill take everything that is left? Then the table is freed.
        let closes = order.lines.iter().all(|l| {
            l.open_qty()
                == picked
                    .iter()
                    .find(|(p, _)| p.id == l.id)
                    .map_or(0, |(_, k)| *k)
        });
        let earlier: i64 = tx.query_row(
            "SELECT count(*) FROM bills WHERE order_id = ?1 AND root_id IS NULL",
            [order_id],
            |r| r.get(0),
        )?;
        let split_part = if earlier > 0 || !closes {
            earlier + 1
        } else {
            0
        };
        tx.execute(
            "INSERT INTO bills (number, series, seq, order_id, table_name, guests, created_at, created_by, lines,
                subtotal, discount, discount_label, service_charge, service_charge_bp, taxable, cgst, sgst, gst_rate_bp,
                prices_include_gst, round_off, total, customer_name, customer_phone, item_discount, order_kind, gstin,
                source, source_ref, split_part)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29)",
            params![
                number,
                series,
                seq,
                order_id,
                order.table_name,
                order.guests,
                now(),
                a.user_id,
                serde_json::to_string(&lines)?,
                t.subtotal,
                t.discount,
                billing::discount_label(charges.discount, t.discount, t.subtotal - t.item_discount),
                t.service_charge,
                charges.service_charge_bp.unwrap_or(0),
                t.taxable,
                t.cgst,
                t.sgst,
                charges.gst_rate_bp.unwrap_or(0),
                charges.prices_include_gst,
                t.round_off,
                t.total,
                clean(&opts.customer_name, 60),
                clean(&opts.customer_phone, 20),
                t.item_discount,
                order.kind,
                if charges.gst_rate_bp.unwrap_or(0) > 0 {
                    s.business.gstin.trim().to_uppercase()
                } else {
                    String::new()
                },
                order.source,
                order.source_ref,
                split_part,
            ],
        )?;
        let bill_id = tx.last_insert_rowid();
        for (l, k) in &picked {
            tx.execute(
                "UPDATE order_lines SET billed_qty = billed_qty + ?1 WHERE id = ?2",
                params![k, l.id],
            )?;
        }
        if closes {
            tx.execute(
                "UPDATE orders SET status = 'billed', closed_at = ?1 WHERE id = ?2",
                params![now(), order_id],
            )?;
        }
        Self::audit(
            tx,
            a,
            "bill.create",
            format!(
                "{number} {} {}",
                order.table_name,
                crate::money::format(t.total)
            ),
        )?;
        let bill = tx.query_row(
            &format!("{BILL_SELECT} WHERE b.id = ?1"),
            [bill_id],
            map_bill,
        )?;
        Ok((bill, order.table_id))
    }

    pub fn bill(&self, id: i64) -> Result<Bill> {
        self.db()
            .query_row(&format!("{BILL_SELECT} WHERE b.id = ?1"), [id], map_bill)
            .optional()?
            .ok_or_else(|| Error::not_found("Bill not found"))
    }

    pub fn bill_by_number(&self, number: &str) -> Result<Bill> {
        self.db()
            .query_row(
                &format!("{BILL_SELECT} WHERE b.number = ?1 AND b.superseded_by IS NULL"),
                [number],
                map_bill,
            )
            .optional()?
            .ok_or_else(|| Error::not_found("Bill not found"))
    }

    /// Bills between two times (RFC 3339), newest first.
    pub fn bills(
        &self,
        from: &str,
        to: &str,
        status: Option<&str>,
        limit: i64,
    ) -> Result<Vec<Bill>> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{BILL_SELECT} WHERE b.created_at >= ?1 AND b.created_at < ?2 AND (?3 IS NULL OR b.status = ?3)
             AND b.superseded_by IS NULL
             ORDER BY b.id DESC LIMIT ?4"
        ))?;
        let rows = st.query_map(params![from, to, status, limit.clamp(1, 10_000)], map_bill)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Search by bill number or customer phone.
    pub fn search_bills(&self, q: &str, limit: i64) -> Result<Vec<Bill>> {
        let like = format!("%{}%", q.trim().replace(['%', '_'], ""));
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{BILL_SELECT} WHERE (b.number LIKE ?1 OR b.customer_phone LIKE ?1 OR b.table_name = ?2) AND b.superseded_by IS NULL ORDER BY b.id DESC LIMIT ?3"
        ))?;
        let rows = st.query_map(params![like, q.trim(), limit.clamp(1, 500)], map_bill)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub const PAYMENT_MODES: &'static [&'static str] = &["cash", "upi", "card", "online", "other"];

    /// Mark a bill paid. `amount`, if given, must match the bill (payment gateways).
    pub fn mark_paid(
        &self,
        a: &Actor,
        bill_id: i64,
        mode: &str,
        reference: Option<&str>,
        provider: Option<&str>,
        amount: Option<Paise>,
    ) -> Result<Bill> {
        let mode = mode.trim().to_lowercase();
        if !Self::PAYMENT_MODES.contains(&mode.as_str()) {
            return Err(Error::invalid(
                "Payment mode must be cash, upi, card, online or other",
            ));
        }
        let bill = self.bill(bill_id)?;
        if let Some(amt) = amount {
            if amt != bill.total {
                return Err(Error::invalid(format!(
                    "Amount paid ({}) does not match the bill ({})",
                    crate::money::format(amt),
                    crate::money::format(bill.total)
                )));
            }
        }
        let part = PaymentPart {
            mode,
            amount: bill.total,
            reference: reference.unwrap_or("").to_string(),
        };
        self.record_payment(a, bill, vec![part], provider)
    }

    /// Pay a bill in several ways (e.g. ₹500 cash + ₹700 UPI). The parts
    /// must add up to the bill exactly.
    pub fn pay_split(&self, a: &Actor, bill_id: i64, parts: Vec<PaymentPart>) -> Result<Bill> {
        if parts.len() > 1 && !self.settings().features.split_bills {
            return Err(Error::invalid(
                "Split payments are switched off in Settings",
            ));
        }
        let bill = self.bill(bill_id)?;
        self.record_payment(a, bill, parts, None)
    }

    fn record_payment(
        &self,
        a: &Actor,
        bill: Bill,
        parts: Vec<PaymentPart>,
        provider: Option<&str>,
    ) -> Result<Bill> {
        let bill_id = bill.id;
        match bill.status {
            BillStatus::Cancelled => return Err(Error::Conflict("This bill was cancelled".into())),
            BillStatus::Paid => return Err(Error::Conflict("This bill is already paid".into())),
            BillStatus::Unpaid => {}
        }
        if bill.superseded_by.is_some() {
            return Err(Error::Conflict(
                "This is an old copy of a revised bill. Pay the new copy".into(),
            ));
        }
        if parts.is_empty() || parts.len() > 10 {
            return Err(Error::invalid("Split the payment into 1 to 10 parts"));
        }
        let mut clean_parts = Vec::new();
        for p in parts {
            let mode = p.mode.trim().to_lowercase();
            if !Self::PAYMENT_MODES.contains(&mode.as_str()) {
                return Err(Error::invalid(
                    "Payment mode must be cash, upi, card, online or other",
                ));
            }
            if p.amount < 0 || (p.amount == 0 && bill.total != 0) {
                return Err(Error::invalid("Each part must be more than ₹0"));
            }
            clean_parts.push(PaymentPart {
                mode,
                amount: p.amount,
                reference: p.reference.trim().chars().take(80).collect(),
            });
        }
        let paid: Paise = clean_parts.iter().map(|p| p.amount).sum();
        if paid != bill.total {
            return Err(Error::invalid(format!(
                "The parts add up to {}, but the bill is {}",
                crate::money::format(paid),
                crate::money::format(bill.total)
            )));
        }
        let first = clean_parts[0].mode.clone();
        let mode = if clean_parts.iter().all(|p| p.mode == first) {
            first
        } else {
            "split".to_string()
        };
        let refs: Vec<&str> = clean_parts
            .iter()
            .map(|p| p.reference.as_str())
            .filter(|r| !r.is_empty())
            .collect();
        let reference =
            (!refs.is_empty()).then(|| refs.join("; ").chars().take(80).collect::<String>());
        let provider = provider
            .map(|v| v.trim().chars().take(40).collect::<String>())
            .filter(|v| !v.is_empty());
        let detail = clean_parts
            .iter()
            .map(|p| format!("{} {}", p.mode, crate::money::format(p.amount)))
            .collect::<Vec<_>>()
            .join(" + ");
        let db = self.db();
        db.execute(
            "UPDATE bills SET status = 'paid', payment_mode = ?1, payment_ref = ?2, payment_provider = ?3, paid_at = ?4, payments = ?5 WHERE id = ?6",
            params![mode, reference, provider, now(), serde_json::to_string(&clean_parts)?, bill_id],
        )?;
        Self::audit(&db, a, "bill.paid", format!("{} {}", bill.number, detail))?;
        let bill = db.query_row(
            &format!("{BILL_SELECT} WHERE b.id = ?1"),
            [bill_id],
            map_bill,
        )?;
        drop(db);
        self.emit("bill.paid", json!({ "bill": bill }));
        Ok(bill)
    }

    /// Owner only. The bill stays in the records, marked cancelled, with the reason.
    pub fn cancel_bill(&self, a: &Actor, bill_id: i64, reason: &str) -> Result<Bill> {
        require_owner(a)?;
        let reason = reason.trim();
        if reason.len() < 3 {
            return Err(Error::invalid("Please give a reason for cancelling"));
        }
        let bill = self.bill(bill_id)?;
        if bill.status == BillStatus::Cancelled {
            return Err(Error::Conflict("This bill is already cancelled".into()));
        }
        let db = self.db();
        db.execute(
            "UPDATE bills SET status = 'cancelled', cancel_reason = ?1, cancelled_at = ?2, cancelled_by = ?3 WHERE id = ?4",
            params![reason.chars().take(200).collect::<String>(), now(), a.user_id, bill_id],
        )?;
        Self::audit(
            &db,
            a,
            "bill.cancel",
            format!(
                "{} {} — {}",
                bill.number,
                crate::money::format(bill.total),
                reason
            ),
        )?;
        let bill = db.query_row(
            &format!("{BILL_SELECT} WHERE b.id = ?1"),
            [bill_id],
            map_bill,
        )?;
        drop(db);
        self.emit("bill.cancelled", json!({ "bill": bill }));
        Ok(bill)
    }

    /// Receipt layout for a bill. Second and later prints say DUPLICATE.
    pub fn bill_receipt(&self, bill_id: i64, count_as_print: bool) -> Result<Receipt> {
        let s = self.settings();
        let bill = self.bill(bill_id)?;
        let duplicate = bill.print_count > 0;
        if count_as_print {
            self.db().execute(
                "UPDATE bills SET print_count = print_count + 1 WHERE id = ?1",
                [bill_id],
            )?;
        }
        Ok(receipt::bill(&s, &bill, duplicate))
    }

    pub fn bill_pdf(&self, bill_id: i64) -> Result<(String, Vec<u8>)> {
        let s = self.settings();
        let bill = self.bill(bill_id)?;
        let r = receipt::bill(&s, &bill, false);
        let name = format!(
            "{}_Bill_{}.pdf",
            &bill.created_at[..10],
            file_safe(&bill.number)
        );
        Ok((
            name,
            crate::pdf::render(&r, &format!("Bill {}", bill.number)),
        ))
    }

    // ======================= reports =======================

    pub fn sales_report(&self, from: &str, to: &str) -> Result<SalesReport> {
        let settings = self.settings();
        let bills = self.bills(from, to, None, 10_000)?;
        let mut r = SalesReport {
            from: from.into(),
            to: to.into(),
            ..Default::default()
        };
        let mut modes: BTreeMap<String, ModeTotal> = BTreeMap::new();
        let mut items: BTreeMap<String, ItemTotal> = BTreeMap::new();
        let mut extras: BTreeMap<String, ItemTotal> = BTreeMap::new();
        let mut sources: BTreeMap<String, SourceTotal> = BTreeMap::new();
        let mut hours: BTreeMap<u32, HourTotal> = BTreeMap::new();
        for b in bills.iter().rev() {
            if r.first_bill.is_empty() {
                r.first_bill = b.display_number();
            }
            r.last_bill = b.display_number();
            if b.status == BillStatus::Cancelled {
                r.cancelled.push(CancelledBill {
                    number: b.number.clone(),
                    total: b.total,
                    reason: b.cancel_reason.clone().unwrap_or_default(),
                    cancelled_at: b.cancelled_at.clone().unwrap_or_default(),
                });
                continue;
            }
            r.bills += 1;
            if !b.source.is_empty() {
                let e = sources.entry(b.source.clone()).or_insert(SourceTotal {
                    source: b.source.clone(),
                    ..Default::default()
                });
                e.bills += 1;
                e.amount += b.total;
            } else if b.order_kind == "takeaway" {
                r.takeaway_bills += 1;
                r.takeaway_total += b.total;
            } else {
                r.dine_in_bills += 1;
                r.dine_in_total += b.total;
            }
            let hour = b
                .created_at
                .get(11..13)
                .and_then(|h| h.parse::<u32>().ok())
                .unwrap_or(0);
            let h = hours.entry(hour).or_insert(HourTotal {
                hour,
                ..Default::default()
            });
            h.bills += 1;
            h.amount += b.total;
            r.guests += b.guests.unwrap_or(0);
            r.subtotal += b.subtotal;
            r.item_discount += b.item_discount;
            r.discount += b.discount;
            r.service_charge += b.service_charge;
            r.taxable += b.taxable;
            r.cgst += b.cgst;
            r.sgst += b.sgst;
            r.round_off += b.round_off;
            r.total += b.total;
            if b.status == BillStatus::Paid {
                if b.payments.len() > 1 {
                    r.split_payments += 1;
                }
                for p in &b.payments {
                    let m = p.mode.to_uppercase();
                    let e = modes.entry(m.clone()).or_insert(ModeTotal {
                        mode: m,
                        ..Default::default()
                    });
                    e.bills += 1;
                    e.amount += p.amount;
                }
            } else {
                r.unpaid_bills += 1;
                r.unpaid_amount += b.total;
            }
            for l in &b.lines {
                let name = if l.portion.is_empty() {
                    l.name.clone()
                } else {
                    format!("{} ({})", l.name, l.portion)
                };
                let e = items.entry(name.clone()).or_insert(ItemTotal {
                    name,
                    ..Default::default()
                });
                e.qty += l.qty;
                e.amount += l.amount;
                for x in &l.addons {
                    let e = extras.entry(x.name.clone()).or_insert(ItemTotal {
                        name: x.name.clone(),
                        ..Default::default()
                    });
                    e.qty += l.qty;
                    e.amount += x.price * l.qty;
                }
            }
        }
        r.by_mode = modes.into_values().collect();
        for (_, mut st) in sources {
            if let Some(p) = settings
                .features
                .online_platforms
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&st.source))
            {
                st.commission = crate::money::percent_of(st.amount, p.commission_bp);
            }
            r.by_source.push(st);
        }
        r.by_hour = hours.into_values().collect();
        r.revised_bills = bills
            .iter()
            .filter(|b| b.revision > 0 && b.status != BillStatus::Cancelled)
            .count() as i64;
        for cn in self.credit_notes(from, to)? {
            r.credit_notes += 1;
            r.credit_note_total += cn.total;
        }
        r.net_after_credit_notes = r.total - r.credit_note_total;
        let mut items: Vec<ItemTotal> = items.into_values().collect();
        items.sort_by(|a, b| b.amount.cmp(&a.amount).then(a.name.cmp(&b.name)));
        r.items = items;
        let mut extras: Vec<ItemTotal> = extras.into_values().collect();
        extras.sort_by(|a, b| b.qty.cmp(&a.qty).then(a.name.cmp(&b.name)));
        r.addons = extras;
        Ok(r)
    }

    /// Bills as CSV (opens in Excel / Google Sheets / Tally import tools).
    pub fn bills_csv(&self, from: &str, to: &str) -> Result<String> {
        let bills = self.bills(from, to, None, 10_000)?;
        let mut out = String::from(
            "Bill No,Date,Table,Guests,Items Total,Item Discounts,Bill Discount,Service Charge,Taxable Value,CGST,SGST,Round Off,Total,Status,Payment Mode,Payment Ref,Customer,Phone,Cancel Reason\n",
        );
        let m = crate::money::plain;
        let q = |s: &str| {
            let s = s.replace('"', "\"\"");
            // Stop spreadsheet formula injection.
            let s = if s.starts_with(['=', '+', '-', '@']) {
                format!("'{s}")
            } else {
                s
            };
            format!("\"{s}\"")
        };
        for b in bills.iter().rev() {
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                q(&b.number),
                q(&receipt::display_time(&b.created_at)),
                q(&b.table_name),
                b.guests.map(|g| g.to_string()).unwrap_or_default(),
                m(b.subtotal),
                m(b.item_discount),
                m(b.discount),
                m(b.service_charge),
                m(b.taxable),
                m(b.cgst),
                m(b.sgst),
                m(b.round_off),
                m(b.total),
                b.status.as_str(),
                q(b.payment_mode.as_deref().unwrap_or("")),
                q(b.payment_ref.as_deref().unwrap_or("")),
                q(b.customer_name.as_deref().unwrap_or("")),
                q(b.customer_phone.as_deref().unwrap_or("")),
                q(b.cancel_reason.as_deref().unwrap_or("")),
            ));
        }
        Ok(out)
    }

    // ======================= files, backups =======================

    pub fn export_dir(&self) -> Result<PathBuf> {
        let s = self.settings();
        let dir = if s.export_dir.trim().is_empty() {
            dirs::document_dir()
                .unwrap_or_else(|| self.data_dir.clone())
                .join("TableBill")
        } else {
            PathBuf::from(s.export_dir.trim())
        };
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    pub fn backup_dir(&self) -> Result<PathBuf> {
        let s = self.settings();
        let dir = if s.backup.folder.trim().is_empty() {
            self.export_dir()?.join("Backups")
        } else {
            PathBuf::from(s.backup.folder.trim())
        };
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Save a file into the export folder (sub-folder optional). Returns the full path.
    pub fn save_export(&self, sub: &str, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        let dir = if sub.is_empty() {
            self.export_dir()?
        } else {
            self.export_dir()?.join(file_safe(sub))
        };
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(file_safe(name));
        std::fs::write(&path, bytes)?;
        Ok(path)
    }

    pub fn backup_now(&self) -> Result<PathBuf> {
        let dir = self.backup_dir()?;
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S");
        let mut path = dir.join(format!("{stamp}_TableBill-backup.tablebill"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{stamp}-{n}_TableBill-backup.tablebill"));
            n += 1;
        }
        db::backup_to(&self.db(), &path, &self.key)?;
        self.db().execute(
            "INSERT INTO meta (key, value) VALUES ('last_backup', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [now()],
        )?;
        self.prune_backups()?;
        Ok(path)
    }

    /// The daily backup, at the time set in Settings (the closing time).
    /// If TableBill was closed at that time, it is made as soon as it opens.
    pub fn daily_backup_if_due(&self) -> Result<Option<PathBuf>> {
        let s = self.settings();
        if !s.backup.daily || !self.is_setup()? {
            return Ok(None);
        }
        let last: Option<String> = self
            .db()
            .query_row(
                "SELECT value FROM meta WHERE key = 'last_backup'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let last = last
            .and_then(|l| chrono::DateTime::parse_from_rfc3339(&l).ok())
            .map(|t| t.with_timezone(&chrono::Local).naive_local());
        let at = chrono::NaiveTime::parse_from_str(s.backup.time.trim(), "%H:%M")
            .unwrap_or_else(|_| chrono::NaiveTime::from_hms_opt(23, 0, 0).unwrap());
        if !backup_due(last, chrono::Local::now().naive_local(), at) {
            return Ok(None);
        }
        self.backup_now().map(Some)
    }

    pub fn backups(&self) -> Result<Vec<BackupFile>> {
        let dir = self.backup_dir()?;
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir)?.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("tablebill") {
                let meta = e.metadata()?;
                let modified: chrono::DateTime<chrono::Local> = meta.modified()?.into();
                out.push(BackupFile {
                    name: e.file_name().to_string_lossy().to_string(),
                    path: p.to_string_lossy().to_string(),
                    bytes: meta.len(),
                    modified: modified.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
                });
            }
        }
        out.sort_by(|a, b| b.name.cmp(&a.name));
        Ok(out)
    }

    fn prune_backups(&self) -> Result<()> {
        let keep = self.settings().backup.keep.max(3) as usize;
        for old in self.backups()?.into_iter().skip(keep) {
            let _ = std::fs::remove_file(old.path);
        }
        Ok(())
    }

    /// Owner only. Makes a safety backup first, then replaces all data.
    pub fn restore_backup(&self, a: &Actor, file_name: &str) -> Result<()> {
        require_owner(a)?;
        let path = self.backup_dir()?.join(file_safe(file_name));
        if !path.exists() {
            return Err(Error::not_found("Backup file not found"));
        }
        self.backup_now()?;
        {
            let mut db = self.db();
            db::restore_from(&mut db, &path, &self.key)?;
        }
        let settings: Settings = self
            .db()
            .query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        *self.settings.write().unwrap() = settings;
        Self::audit(&self.db(), a, "backup.restore", file_name.to_string())?;
        self.emit("settings.updated", json!({ "restored": true }));
        Ok(())
    }

    // ======================= extensions =======================

    pub fn create_api_token(
        &self,
        a: &Actor,
        name: &str,
        scopes: &[String],
    ) -> Result<(ApiToken, String)> {
        require_owner(a)?;
        let name = clean_name(name, "Extension name", 60)?;
        for s in scopes {
            if !SCOPES.iter().any(|(k, _)| k == s) {
                return Err(Error::invalid(format!("Unknown permission '{s}'")));
            }
        }
        let raw = format!("tbk_{}", security::random_hex(24));
        let db = self.db();
        db.execute(
            "INSERT INTO api_tokens (name, token_hash, scopes, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                name,
                security::sha256_hex(&raw),
                serde_json::to_string(scopes)?,
                now()
            ],
        )?;
        let id = db.last_insert_rowid();
        Self::audit(
            &db,
            a,
            "extension.token",
            format!("{name}: {}", scopes.join(", ")),
        )?;
        drop(db);
        Ok((
            self.api_tokens(a)?
                .into_iter()
                .find(|t| t.id == id)
                .expect("just created"),
            raw,
        ))
    }

    pub fn api_tokens(&self, a: &Actor) -> Result<Vec<ApiToken>> {
        require_owner(a)?;
        let db = self.db();
        let mut st = db.prepare("SELECT id, name, scopes, created_at, last_used, active FROM api_tokens ORDER BY id DESC")?;
        let rows = st.query_map([], |r| {
            Ok(ApiToken {
                id: r.get(0)?,
                name: r.get(1)?,
                scopes: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
                created_at: r.get(3)?,
                last_used: r.get(4)?,
                active: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn revoke_api_token(&self, a: &Actor, id: i64) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        db.execute("UPDATE api_tokens SET active = 0 WHERE id = ?1", [id])?;
        Self::audit(&db, a, "extension.revoke", format!("token #{id}"))?;
        Ok(())
    }

    /// Check an extension's token. Returns its name and permissions.
    pub fn auth_api_token(&self, raw: &str) -> Result<ApiToken> {
        if !raw.starts_with("tbk_") {
            return Err(Error::Unauthorized);
        }
        let db = self.db();
        let hash = security::sha256_hex(raw);
        let tok = db
            .query_row(
                "SELECT id, name, scopes, created_at, last_used, active FROM api_tokens WHERE token_hash = ?1 AND active = 1",
                [&hash],
                |r| {
                    Ok(ApiToken {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        scopes: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(),
                        created_at: r.get(3)?,
                        last_used: r.get(4)?,
                        active: r.get(5)?,
                    })
                },
            )
            .optional()?
            .ok_or(Error::Unauthorized)?;
        db.execute(
            "UPDATE api_tokens SET last_used = ?1 WHERE id = ?2",
            params![now(), tok.id],
        )?;
        Ok(tok)
    }

    pub fn create_webhook(
        &self,
        a: &Actor,
        name: &str,
        url: &str,
        events: &[String],
    ) -> Result<(Webhook, String)> {
        require_owner(a)?;
        let name = clean_name(name, "Webhook name", 60)?;
        events::check_webhook_url(url)?;
        if events.is_empty() || events.iter().any(|e| !events::is_known_event(e)) {
            return Err(Error::invalid("Choose at least one known event"));
        }
        let secret = format!("whsec_{}", security::random_hex(24));
        let db = self.db();
        db.execute(
            "INSERT INTO webhooks (name, url, events, secret, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, url.trim(), serde_json::to_string(events)?, secret, now()],
        )?;
        let id = db.last_insert_rowid();
        Self::audit(
            &db,
            a,
            "extension.webhook",
            format!("{name} → {}", url.trim()),
        )?;
        drop(db);
        Ok((
            self.webhooks(a)?
                .into_iter()
                .find(|w| w.id == id)
                .expect("just created"),
            secret,
        ))
    }

    pub fn webhooks(&self, a: &Actor) -> Result<Vec<Webhook>> {
        require_owner(a)?;
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, name, url, events, active, created_at FROM webhooks ORDER BY id DESC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Webhook {
                id: r.get(0)?,
                name: r.get(1)?,
                url: r.get(2)?,
                events: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                active: r.get(4)?,
                created_at: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_webhook(&self, a: &Actor, id: i64) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        db.execute("DELETE FROM webhooks WHERE id = ?1", [id])?;
        Self::audit(&db, a, "extension.webhook_delete", format!("webhook #{id}"))?;
        Ok(())
    }

    /// Is any active webhook listening for this event? (Lets the UI say
    /// "Sent via WhatsApp extension" instead of opening WhatsApp itself.)
    pub fn has_subscriber(&self, event: &str) -> bool {
        let db = self.db();
        let Ok(mut st) = db.prepare("SELECT events FROM webhooks WHERE active = 1") else {
            return false;
        };
        st.query_map([], |r| r.get::<_, String>(0))
            .map(|rows| {
                rows.filter_map(|r| r.ok()).any(|e| {
                    serde_json::from_str::<Vec<String>>(&e)
                        .unwrap_or_default()
                        .iter()
                        .any(|x| x == event || x == "*")
                })
            })
            .unwrap_or(false)
    }
}

/// Minimal CSV field splitter supporting "quoted, fields".
fn split_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

mod bookings;
mod day;
pub mod online;
mod revise;
pub use revise::{ReviseInput, ReviseLine};

#[cfg(test)]
mod tests;
