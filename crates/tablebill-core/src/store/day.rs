//! Day closing: the whole day's sales, the cash drawer, and the Z report.
//!
//! A "business day" starts at `features.day_starts_hour` (4 am by default),
//! so a bill at 1 am still belongs to the evening before.

use chrono::{Duration, Local, NaiveDate, TimeZone, Timelike};

use super::*;

fn parse_day(day: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d")
        .map_err(|_| Error::invalid("The day should look like 2026-12-09"))
}

/// Local time as stored on bills (RFC 3339 with offset), for a day and hour.
fn at_hour(d: NaiveDate, hour: u32) -> String {
    let naive = d.and_hms_opt(hour, 0, 0).expect("valid hour");
    let t = Local
        .from_local_datetime(&naive)
        .earliest()
        .unwrap_or_else(|| Local.from_utc_datetime(&naive));
    t.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

impl Store {
    /// The business day it is right now (YYYY-MM-DD).
    pub fn business_day(&self) -> String {
        let h = self.settings().features.day_starts_hour.min(11);
        let now = Local::now();
        let d = if now.hour() < h {
            now.date_naive() - Duration::days(1)
        } else {
            now.date_naive()
        };
        d.format("%Y-%m-%d").to_string()
    }

    /// Start and end (RFC 3339) of a business day.
    pub fn day_bounds(&self, day: &str) -> Result<(String, String)> {
        let d = parse_day(day)?;
        let h = self.settings().features.day_starts_hour.min(11);
        Ok((at_hour(d, h), at_hour(d + Duration::days(1), h)))
    }

    /// Everything about a day: sales, open orders, the cash drawer and
    /// whether (and how) it was closed.
    pub fn day_summary(&self, day: &str) -> Result<DaySummary> {
        let day = parse_day(day)?.format("%Y-%m-%d").to_string();
        let (from, to) = self.day_bounds(&day)?;
        let sales = self.sales_report(&from, &to)?;
        let mut sum = DaySummary {
            day: day.clone(),
            from: from.clone(),
            to: to.clone(),
            sales,
            ..Default::default()
        };
        if day == self.business_day() {
            for o in self.open_orders()? {
                if o.lines.iter().any(|l| l.open_qty() > 0) {
                    sum.open_orders += 1;
                    sum.open_amount += o.subtotal;
                }
            }
        }
        let db = self.db();
        // Cash taken: cash parts of bills paid during the day.
        let mut st = db.prepare(&format!(
            "{BILL_SELECT} WHERE b.status = 'paid' AND b.superseded_by IS NULL AND b.paid_at >= ?1 AND b.paid_at < ?2"
        ))?;
        let paid: Vec<Bill> = st
            .query_map(params![from, to], map_bill)?
            .collect::<rusqlite::Result<_>>()?;
        sum.cash_sales = paid
            .iter()
            .flat_map(|b| b.payments.iter())
            .filter(|p| p.mode == "cash")
            .map(|p| p.amount)
            .sum();
        sum.cash_refunds = db.query_row(
            "SELECT COALESCE(SUM(total), 0) FROM credit_notes WHERE refund_mode = 'cash' AND created_at >= ?1 AND created_at < ?2",
            params![from, to],
            |r| r.get(0),
        )?;
        let mut st = db.prepare(
            "SELECT m.*, u.name AS by_name FROM cash_moves m LEFT JOIN users u ON u.id = m.by WHERE m.day = ?1 ORDER BY m.id",
        )?;
        sum.moves = st
            .query_map([&day], |r| {
                Ok(CashMove {
                    id: r.get("id")?,
                    day: r.get("day")?,
                    kind: r.get("kind")?,
                    amount: r.get("amount")?,
                    reason: r.get("reason")?,
                    at: r.get("at")?,
                    by: r.get("by_name")?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        sum.cash_in = sum
            .moves
            .iter()
            .filter(|m| m.kind == "in")
            .map(|m| m.amount)
            .sum();
        sum.cash_out = sum
            .moves
            .iter()
            .filter(|m| m.kind == "out")
            .map(|m| m.amount)
            .sum();
        let row = db
            .query_row(
                "SELECT d.*, uo.name AS opened_name, uc.name AS closed_name FROM cash_days d
                 LEFT JOIN users uo ON uo.id = d.opened_by LEFT JOIN users uc ON uc.id = d.closed_by WHERE d.day = ?1",
                [&day],
                |r| {
                    let closed_at: Option<String> = r.get("closed_at")?;
                    Ok((
                        r.get::<_, Paise>("opening")?,
                        r.get::<_, Option<String>>("opened_at")?,
                        r.get::<_, Option<String>>("opened_name")?,
                        match closed_at {
                            Some(at) => Some(DayClosed {
                                at,
                                by: r.get("closed_name")?,
                                counted_cash: r.get::<_, Option<Paise>>("counted")?.unwrap_or(0),
                                expected_cash: r.get::<_, Option<Paise>>("expected")?.unwrap_or(0),
                                difference: 0,
                                note: r.get("note")?,
                                total: r.get::<_, Option<Paise>>("total")?.unwrap_or(0),
                                bills: r.get::<_, Option<i64>>("bills")?.unwrap_or(0),
                            }),
                            None => None,
                        },
                    ))
                },
            )
            .optional()?;
        if let Some((opening, opened_at, opened_by, closed)) = row {
            sum.opening_cash = opening;
            sum.opened_at = opened_at;
            sum.opened_by = opened_by;
            sum.closed = closed.map(|mut c| {
                c.difference = c.counted_cash - c.expected_cash;
                c
            });
        }
        sum.expected_cash =
            sum.opening_cash + sum.cash_sales + sum.cash_in - sum.cash_out - sum.cash_refunds;
        Ok(sum)
    }

    fn day_is_closed(db: &Connection, day: &str) -> Result<bool> {
        Ok(db
            .query_row(
                "SELECT closed_at IS NOT NULL FROM cash_days WHERE day = ?1",
                [day],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    /// Cash in the drawer at the start of today.
    pub fn set_opening_cash(&self, a: &Actor, amount: Paise) -> Result<DaySummary> {
        if !(0..=100_000_000).contains(&amount) {
            return Err(Error::invalid("Check the opening cash"));
        }
        let day = self.business_day();
        {
            let db = self.db();
            if Self::day_is_closed(&db, &day)? {
                return Err(Error::Conflict("Today is already closed".into()));
            }
            db.execute(
                "INSERT INTO cash_days (day, opening, opened_at, opened_by) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(day) DO UPDATE SET opening = ?2, opened_at = ?3, opened_by = ?4",
                params![day, amount, now(), a.user_id],
            )?;
            Self::audit(
                &db,
                a,
                "day.opening_cash",
                format!("{day}: {}", crate::money::format(amount)),
            )?;
        }
        self.emit("day.updated", json!({ "day": day }));
        self.day_summary(&day)
    }

    /// Money put into the drawer ("in": change from the bank) or taken out
    /// ("out": paid the vegetable seller). Entries are kept for good.
    pub fn cash_move(
        &self,
        a: &Actor,
        kind: &str,
        amount: Paise,
        reason: &str,
    ) -> Result<DaySummary> {
        if kind != "in" && kind != "out" {
            return Err(Error::invalid("Choose money in or money out"));
        }
        if !(1..=100_000_000).contains(&amount) {
            return Err(Error::invalid("Enter the amount"));
        }
        let reason = reason.trim();
        if reason.chars().count() < 2 {
            return Err(Error::invalid("Write what the money was for"));
        }
        let day = self.business_day();
        {
            let db = self.db();
            if Self::day_is_closed(&db, &day)? {
                return Err(Error::Conflict(
                    "Today is already closed. The owner can reopen it".into(),
                ));
            }
            db.execute(
                "INSERT INTO cash_moves (day, kind, amount, reason, at, by) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![day, kind, amount, reason.chars().take(80).collect::<String>(), now(), a.user_id],
            )?;
            Self::audit(
                &db,
                a,
                "day.cash_move",
                format!(
                    "{} {} — {reason}",
                    if kind == "in" { "In" } else { "Out" },
                    crate::money::format(amount)
                ),
            )?;
        }
        self.emit("day.updated", json!({ "day": day }));
        self.day_summary(&day)
    }

    /// Close a day: records the sales total and, with the cash drawer on,
    /// the cash counted against what should be there. Owner only.
    pub fn close_day(
        &self,
        a: &Actor,
        day: &str,
        counted_cash: Option<Paise>,
        note: &str,
    ) -> Result<DaySummary> {
        require_owner(a)?;
        let s = self.settings();
        let sum = self.day_summary(day)?;
        if sum.closed.is_some() {
            return Err(Error::Conflict("This day is already closed".into()));
        }
        if parse_day(&sum.day)? > parse_day(&self.business_day())? {
            return Err(Error::invalid("That day has not started yet"));
        }
        let counted = if s.features.cash_drawer {
            let c = counted_cash
                .ok_or_else(|| Error::invalid("Count the cash in the drawer and enter it"))?;
            if !(0..=100_000_000).contains(&c) {
                return Err(Error::invalid("Check the cash counted"));
            }
            Some(c)
        } else {
            None
        };
        let note = note.trim().chars().take(200).collect::<String>();
        {
            let db = self.db();
            db.execute(
                "INSERT INTO cash_days (day, opening, closed_at, closed_by, counted, expected, note, total, bills)
                 VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(day) DO UPDATE SET closed_at = ?2, closed_by = ?3, counted = ?4, expected = ?5,
                    note = ?6, total = ?7, bills = ?8",
                params![
                    sum.day,
                    now(),
                    a.user_id,
                    counted,
                    counted.map(|_| sum.expected_cash),
                    note,
                    sum.sales.net_after_credit_notes,
                    sum.sales.bills
                ],
            )?;
            let mut detail = format!(
                "{}: {} bills, net sales {}",
                sum.day,
                sum.sales.bills,
                crate::money::format(sum.sales.net_after_credit_notes)
            );
            if let Some(c) = counted {
                detail.push_str(&format!(
                    ", cash counted {} (expected {}, difference {})",
                    crate::money::format(c),
                    crate::money::format(sum.expected_cash),
                    crate::money::format(c - sum.expected_cash)
                ));
            }
            Self::audit(&db, a, "day.close", detail)?;
        }
        let out = self.day_summary(&sum.day)?;
        self.emit("day.closed", json!({ "day": out.day, "total": out.sales.net_after_credit_notes, "bills": out.sales.bills }));
        if self.settings().backup.on_day_close {
            let _ = self.backup_now();
        }
        Ok(out)
    }

    /// Undo a day closing (e.g. a late bill came in). Owner only; logged.
    pub fn reopen_day(&self, a: &Actor, day: &str, reason: &str) -> Result<DaySummary> {
        require_owner(a)?;
        let day = parse_day(day)?.format("%Y-%m-%d").to_string();
        if reason.trim().chars().count() < 3 {
            return Err(Error::invalid("Please give a reason for reopening"));
        }
        {
            let db = self.db();
            let n = db.execute(
                "UPDATE cash_days SET closed_at = NULL, closed_by = NULL, counted = NULL, expected = NULL, total = NULL, bills = NULL
                 WHERE day = ?1 AND closed_at IS NOT NULL",
                [&day],
            )?;
            if n == 0 {
                return Err(Error::Conflict("This day is not closed".into()));
            }
            Self::audit(&db, a, "day.reopen", format!("{day} — {}", reason.trim()))?;
        }
        self.emit("day.updated", json!({ "day": day }));
        self.day_summary(&day)
    }

    /// Recent days with closings, newest first.
    pub fn day_closings(&self, limit: i64) -> Result<Vec<(String, DayClosed)>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT d.*, u.name AS closed_name FROM cash_days d LEFT JOIN users u ON u.id = d.closed_by
             WHERE d.closed_at IS NOT NULL ORDER BY d.day DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit.clamp(1, 400)], |r| {
            let counted: Option<Paise> = r.get("counted")?;
            let expected: Option<Paise> = r.get("expected")?;
            Ok((
                r.get::<_, String>("day")?,
                DayClosed {
                    at: r.get("closed_at")?,
                    by: r.get("closed_name")?,
                    counted_cash: counted.unwrap_or(0),
                    expected_cash: expected.unwrap_or(0),
                    difference: counted.unwrap_or(0) - expected.unwrap_or(0),
                    note: r.get("note")?,
                    total: r.get::<_, Option<Paise>>("total")?.unwrap_or(0),
                    bills: r.get::<_, Option<i64>>("bills")?.unwrap_or(0),
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The day-closing (Z) report for the thermal printer.
    pub fn day_receipt(&self, day: &str) -> Result<Receipt> {
        let s = self.settings();
        let sum = self.day_summary(day)?;
        Ok(receipt::day_close(&s, &sum))
    }
}
