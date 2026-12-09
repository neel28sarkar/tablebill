//! Table bookings (reservations).

use chrono::{Duration, Local, NaiveDateTime};

use super::*;

/// How long a table is held for a booking, either side of its time.
const HOLD_MINUTES: i64 = 90;

fn parse_at(at: &str) -> Result<NaiveDateTime> {
    NaiveDateTime::parse_from_str(at.trim(), "%Y-%m-%dT%H:%M")
        .map_err(|_| Error::invalid("Choose the date and time"))
}

fn map_booking(r: &Row) -> rusqlite::Result<Reservation> {
    Ok(Reservation {
        id: r.get("id")?,
        name: r.get("name")?,
        phone: r.get("phone")?,
        guests: r.get("guests")?,
        at: r.get("at")?,
        table_id: r.get("table_id")?,
        table_name: r.get("table_name")?,
        note: r.get("note")?,
        status: r.get("status")?,
        created_at: r.get("created_at")?,
        created_by: r.get("created_by_name")?,
    })
}

const BOOKING_SELECT: &str =
    "SELECT r.*, t.name AS table_name, u.name AS created_by_name FROM reservations r
     LEFT JOIN dining_tables t ON t.id = r.table_id LEFT JOIN users u ON u.id = r.created_by";

impl Store {
    fn require_bookings(&self) -> Result<()> {
        if self.settings().features.reservations {
            Ok(())
        } else {
            Err(Error::invalid(
                "Table bookings are switched off. Switch them on in Settings → Features",
            ))
        }
    }

    /// Bookings on a date (YYYY-MM-DD), by time.
    pub fn reservations(&self, day: &str) -> Result<Vec<Reservation>> {
        let d = chrono::NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d")
            .map_err(|_| Error::invalid("The day should look like 2026-12-09"))?;
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{BOOKING_SELECT} WHERE substr(r.at, 1, 10) = ?1 ORDER BY r.at, r.id"
        ))?;
        let rows = st.query_map([d.format("%Y-%m-%d").to_string()], map_booking)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn reservation(&self, id: i64) -> Result<Reservation> {
        self.db()
            .query_row(
                &format!("{BOOKING_SELECT} WHERE r.id = ?1"),
                [id],
                map_booking,
            )
            .optional()?
            .ok_or_else(|| Error::not_found("Booking not found"))
    }

    /// Bookings the floor plan should show: from 90 minutes ago (guests may
    /// be late) to 3 hours ahead, not yet seated.
    pub(crate) fn bookings_for_floor(&self) -> Result<Vec<Reservation>> {
        let now = Local::now().naive_local();
        let from = (now - Duration::minutes(HOLD_MINUTES))
            .format("%Y-%m-%dT%H:%M")
            .to_string();
        let to = (now + Duration::hours(3))
            .format("%Y-%m-%dT%H:%M")
            .to_string();
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{BOOKING_SELECT} WHERE r.status = 'booked' AND r.table_id IS NOT NULL AND r.at >= ?1 AND r.at <= ?2 ORDER BY r.at"
        ))?;
        let rows = st.query_map(params![from, to], map_booking)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Add or change a booking. A table can't be booked twice within 90 minutes.
    pub fn save_reservation(&self, a: &Actor, r: &Reservation) -> Result<Reservation> {
        self.require_bookings()?;
        let name = clean_name(&r.name, "Name", 60)?;
        let phone: String = r
            .phone
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '+' || *c == ' ')
            .take(20)
            .collect::<String>()
            .trim()
            .to_string();
        if !(1..=500).contains(&r.guests) {
            return Err(Error::invalid("Guests must be between 1 and 500"));
        }
        let at = parse_at(&r.at)?;
        let at_s = at.format("%Y-%m-%dT%H:%M").to_string();
        if r.id == 0 && at < Local::now().naive_local() - Duration::hours(1) {
            return Err(Error::invalid("That time has already passed"));
        }
        let note = r.note.trim().chars().take(200).collect::<String>();
        let db = self.db();
        if let Some(t) = r.table_id {
            let ok: Option<bool> = db
                .query_row(
                    "SELECT active AND kind = 'table' FROM dining_tables WHERE id = ?1",
                    [t],
                    |r| r.get(0),
                )
                .optional()?;
            if ok != Some(true) {
                return Err(Error::not_found("Table not found"));
            }
            let lo = (at - Duration::minutes(HOLD_MINUTES))
                .format("%Y-%m-%dT%H:%M")
                .to_string();
            let hi = (at + Duration::minutes(HOLD_MINUTES))
                .format("%Y-%m-%dT%H:%M")
                .to_string();
            let clash = db
                .query_row(
                    &format!(
                        "{BOOKING_SELECT} WHERE r.table_id = ?1 AND r.status = 'booked' AND r.id != ?2 AND r.at > ?3 AND r.at < ?4 LIMIT 1"
                    ),
                    params![t, r.id, lo, hi],
                    map_booking,
                )
                .optional()?;
            if let Some(c) = clash {
                return Err(Error::Conflict(format!(
                    "{} is already booked for {} at {}. Choose another table or time",
                    c.table_name.unwrap_or_default(),
                    c.name,
                    c.at.get(11..16).unwrap_or("")
                )));
            }
        }
        let id = if r.id == 0 {
            db.execute(
                "INSERT INTO reservations (name, phone, guests, at, table_id, note, status, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'booked', ?7, ?8)",
                params![name, phone, r.guests, at_s, r.table_id, note, now(), a.user_id],
            )?;
            db.last_insert_rowid()
        } else {
            let n = db.execute(
                "UPDATE reservations SET name = ?1, phone = ?2, guests = ?3, at = ?4, table_id = ?5, note = ?6
                 WHERE id = ?7 AND status = 'booked'",
                params![name, phone, r.guests, at_s, r.table_id, note, r.id],
            )?;
            if n == 0 {
                return Err(Error::Conflict(
                    "Only bookings still waiting can be changed".into(),
                ));
            }
            r.id
        };
        Self::audit(
            &db,
            a,
            if r.id == 0 {
                "booking.add"
            } else {
                "booking.change"
            },
            format!("{name}, {} guests, {at_s}", r.guests),
        )?;
        let out = db.query_row(
            &format!("{BOOKING_SELECT} WHERE r.id = ?1"),
            [id],
            map_booking,
        )?;
        drop(db);
        self.emit("booking.updated", json!({ "booking": out }));
        Ok(out)
    }

    /// Cancelled, no-show, or back to booked.
    pub fn set_reservation_status(&self, a: &Actor, id: i64, status: &str) -> Result<Reservation> {
        if !["booked", "cancelled", "no_show"].contains(&status) {
            return Err(Error::invalid("Unknown booking status"));
        }
        let r = self.reservation(id)?;
        if r.status == "seated" {
            return Err(Error::Conflict("These guests are already seated".into()));
        }
        let db = self.db();
        db.execute(
            "UPDATE reservations SET status = ?1 WHERE id = ?2",
            params![status, id],
        )?;
        Self::audit(&db, a, "booking.status", format!("{} → {status}", r.name))?;
        let out = db.query_row(
            &format!("{BOOKING_SELECT} WHERE r.id = ?1"),
            [id],
            map_booking,
        )?;
        drop(db);
        self.emit("booking.updated", json!({ "booking": out }));
        Ok(out)
    }

    /// The guests have arrived: open their table (the booked one, or another
    /// free one) with the number of guests filled in.
    pub fn seat_reservation(&self, a: &Actor, id: i64, table_id: Option<i64>) -> Result<Order> {
        self.require_bookings()?;
        let r = self.reservation(id)?;
        if r.status != "booked" {
            return Err(Error::Conflict(
                "This booking is not waiting to be seated".into(),
            ));
        }
        let table = table_id
            .or(r.table_id)
            .ok_or_else(|| Error::invalid("Choose a table for these guests"))?;
        let db = self.db();
        let busy: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM orders WHERE table_id = ?1 AND status = 'open')",
            [table],
            |r| r.get(0),
        )?;
        if busy {
            return Err(Error::Conflict(
                "That table is occupied. Choose another table".into(),
            ));
        }
        let tx = db.unchecked_transaction()?;
        let order_id = Self::ensure_open_order(&tx, a, table)?;
        tx.execute(
            "UPDATE orders SET guests = ?1 WHERE id = ?2",
            params![r.guests, order_id],
        )?;
        tx.execute(
            "UPDATE reservations SET status = 'seated', order_id = ?1, table_id = ?2 WHERE id = ?3",
            params![order_id, table, id],
        )?;
        Self::audit(
            &tx,
            a,
            "booking.seat",
            format!("{} ({} guests)", r.name, r.guests),
        )?;
        tx.commit()?;
        let order = Self::load_order(&db, order_id)?;
        drop(db);
        self.order_changed(&order);
        self.emit("booking.updated", json!({ "id": id, "status": "seated" }));
        Ok(order)
    }
}
