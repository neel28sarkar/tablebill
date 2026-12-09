//! Revising printed bills (every copy kept), credit notes, "sent to
//! accounting" marks, practice data and onboarding flags.

use super::*;

/// One line on a revised bill.
#[derive(Debug, Clone, Deserialize)]
pub struct ReviseLine {
    /// Index of a line on the bill being revised (keeps its name and price).
    #[serde(default)]
    pub from_line: Option<usize>,
    /// …or a menu item to add.
    #[serde(default)]
    pub item_id: Option<i64>,
    #[serde(default)]
    pub portion: String,
    pub qty: i64,
    #[serde(default)]
    pub discount: Discount,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviseInput {
    pub lines: Vec<ReviseLine>,
    #[serde(default)]
    pub discount: Discount,
    #[serde(default)]
    pub service_charge: bool,
    #[serde(default)]
    pub customer_name: Option<String>,
    #[serde(default)]
    pub customer_phone: Option<String>,
    pub reason: String,
}

fn map_credit_note(r: &Row) -> rusqlite::Result<CreditNote> {
    Ok(CreditNote {
        id: r.get("id")?,
        number: r.get("number")?,
        gstin: r.get("gstin")?,
        bill_id: r.get("bill_id")?,
        bill_number: r.get("bill_number")?,
        created_at: r.get("created_at")?,
        created_by: r.get("created_by_name")?,
        reason: r.get("reason")?,
        taxable: r.get("taxable")?,
        cgst: r.get("cgst")?,
        sgst: r.get("sgst")?,
        gst_rate_bp: r.get("gst_rate_bp")?,
        total: r.get("total")?,
        refund_mode: r.get("refund_mode")?,
        exported_at: r.get("exported_at")?,
    })
}

fn map_kot(r: &Row) -> rusqlite::Result<KitchenTicket> {
    let lines: String = r.get("lines")?;
    Ok(KitchenTicket {
        id: r.get("id")?,
        order_id: r.get("order_id")?,
        kot_no: r.get("kot_no")?,
        place: r.get("place")?,
        takeaway: r.get("takeaway")?,
        lines: serde_json::from_str(&lines).unwrap_or_default(),
        sent_by: r.get("sent_by")?,
        created_at: r.get("created_at")?,
        status: r.get("status")?,
        ready_at: r.get("ready_at")?,
    })
}

fn map_device(r: &Row) -> rusqlite::Result<Device> {
    Ok(Device {
        id: r.get("id")?,
        name: r.get("name")?,
        code: r.get("code")?,
        status: r.get("status")?,
        user_agent: r.get("user_agent")?,
        ip: r.get("ip")?,
        created_at: r.get("created_at")?,
        approved_at: r.get("approved_at")?,
        last_seen: r.get("last_seen")?,
    })
}

const CN_SELECT: &str =
    "SELECT c.*, u.name AS created_by_name FROM credit_notes c LEFT JOIN users u ON u.id = c.created_by";

impl Store {
    // ======================= revisions =======================

    /// Every copy of a bill, oldest first.
    pub fn bill_versions(&self, bill_id: i64) -> Result<Vec<Bill>> {
        let root = self.bill(bill_id)?.root();
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{BILL_SELECT} WHERE b.id = ?1 OR b.root_id = ?1 ORDER BY b.revision"
        ))?;
        let rows = st.query_map([root], map_bill)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Why a bill can't be revised right now (None = it can).
    pub fn revise_blocker(&self, a: &Actor, bill: &Bill) -> Option<String> {
        let s = self.settings();
        if !(a.is_owner() || s.features.staff_can_revise) {
            return Some("Only the owner can revise bills".into());
        }
        if bill.superseded_by.is_some() {
            return Some("This is an old copy. Open the latest copy to revise it".into());
        }
        if bill.status == BillStatus::Cancelled {
            return Some("A cancelled bill cannot be revised".into());
        }
        if bill.exported_at.is_some() {
            return Some(
                "This bill was already sent to accounting. Make a credit note instead".into(),
            );
        }
        match s.features.revise_window.as_str() {
            "before_payment" if bill.status == BillStatus::Paid => {
                Some("Paid bills can't be revised (Settings → Bill, tax & discounts). Make a credit note instead".into())
            }
            "same_day" if bill.created_at.get(..10) != Some(&chrono::Local::now().format("%Y-%m-%d").to_string()) => {
                Some("Only today's bills can be revised (Settings → Bill, tax & discounts)".into())
            }
            _ => None,
        }
    }

    /// Work out the corrected lines and totals without saving anything.
    fn revised_bill_parts(
        &self,
        old: &Bill,
        input: &ReviseInput,
    ) -> Result<(Vec<BillLine>, Charges, Totals)> {
        let s = self.settings();
        let mut lines = Vec::new();
        {
            let db = self.db();
            for l in input.lines.iter().filter(|l| l.qty != 0) {
                if !(1..=999).contains(&l.qty) {
                    return Err(Error::invalid("Quantity must be between 1 and 999"));
                }
                l.discount.validate()?;
                let (name, portion, unit_price, addons) = match (l.from_line, l.item_id) {
                    (Some(i), _) => {
                        let b = old
                            .lines
                            .get(i)
                            .ok_or_else(|| Error::invalid("Unknown line on the bill"))?;
                        (
                            b.name.clone(),
                            b.portion.clone(),
                            b.unit_price,
                            b.addons.clone(),
                        )
                    }
                    (None, Some(id)) => {
                        let item = db
                            .query_row(
                                "SELECT * FROM menu_items WHERE id = ?1 AND active = 1",
                                [id],
                                map_item,
                            )
                            .optional()?
                            .ok_or_else(|| {
                                Error::not_found("This item is no longer on the menu")
                            })?;
                        let p = item
                            .portions
                            .iter()
                            .find(|p| p.name == l.portion)
                            .or_else(|| {
                                if item.portions.len() == 1 {
                                    item.portions.first()
                                } else {
                                    None
                                }
                            })
                            .ok_or_else(|| Error::invalid("Choose a portion"))?
                            .clone();
                        (item.name, p.name, p.price, Vec::new())
                    }
                    _ => {
                        return Err(Error::invalid(
                            "Each line must be from the bill or the menu",
                        ))
                    }
                };
                let gross = unit_price * l.qty;
                if let Discount::Amount(v) = l.discount {
                    if v > gross {
                        return Err(Error::invalid(format!(
                            "The discount on {name} is more than its amount"
                        )));
                    }
                }
                let disc = l.discount.on(gross);
                lines.push(BillLine {
                    name,
                    portion,
                    qty: l.qty,
                    unit_price,
                    amount: gross - disc,
                    discount: disc,
                    discount_bp: match l.discount {
                        Discount::Percent(bp) if bp > 0 => Some(bp),
                        _ => None,
                    },
                    addons,
                });
            }
        }
        if lines.is_empty() {
            return Err(Error::invalid(
                "A bill needs at least one item. To void it, cancel the bill",
            ));
        }

        let sc_bp = if old.service_charge_bp > 0 {
            old.service_charge_bp
        } else {
            s.features.service_charge_bp
        };
        let charges = Charges {
            discount: input.discount,
            service_charge_bp: input.service_charge.then_some(sc_bp),
            gst_rate_bp: (old.gst_rate_bp > 0).then_some(old.gst_rate_bp),
            prices_include_gst: old.prices_include_gst,
            round_off: s.features.round_off,
        };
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
        Ok((lines, charges, t))
    }

    /// What the revised bill will come to, before it is saved.
    pub fn revise_preview(&self, bill_id: i64, input: &ReviseInput) -> Result<Totals> {
        let old = self.bill(bill_id)?;
        Ok(self.revised_bill_parts(&old, input)?.2)
    }

    /// Make a corrected copy of a printed bill. The old copy is kept exactly as
    /// it was, marked as replaced; the new copy has the same number with
    /// "(Rev n)". Any payment on the old copy must be settled again.
    pub fn revise_bill(&self, a: &Actor, bill_id: i64, input: &ReviseInput) -> Result<Bill> {
        let s = self.settings();
        let old = self.bill(bill_id)?;
        if let Some(why) = self.revise_blocker(a, &old) {
            return Err(if why.starts_with("Only the owner") {
                Error::Forbidden
            } else {
                Error::Conflict(why)
            });
        }
        let reason = input.reason.trim();
        if reason.chars().count() < 3 {
            return Err(Error::invalid("Please give a reason for the change"));
        }
        input.discount.validate()?;
        let any_discount = !input.discount.is_none()
            || input
                .lines
                .iter()
                .any(|l| !l.discount.is_none() && l.qty > 0);
        if any_discount {
            require_discount_allowed(a, &s)?;
        }

        let (lines, charges, t) = self.revised_bill_parts(&old, input)?;
        let root = old.root();
        let clean = |o: &Option<String>, max: usize| {
            o.as_ref()
                .map(|v| v.trim().chars().take(max).collect::<String>())
                .filter(|v| !v.is_empty())
        };

        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let (series, seq): (String, i64) = tx.query_row(
            "SELECT series, seq FROM bills WHERE id = ?1",
            [old.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let revision: i64 = tx.query_row(
            "SELECT MAX(revision) + 1 FROM bills WHERE id = ?1 OR root_id = ?1",
            [root],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO bills (number, series, seq, revision, root_id, revise_reason, revised_at, order_id, table_name,
                guests, created_at, created_by, lines, subtotal, item_discount, discount, discount_label, service_charge,
                service_charge_bp, taxable, cgst, sgst, gst_rate_bp, prices_include_gst, round_off, total,
                customer_name, customer_phone, order_kind, gstin, source, source_ref, split_part)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33)",
            params![
                old.number,
                series,
                seq,
                revision,
                root,
                reason.chars().take(200).collect::<String>(),
                now(),
                old.order_id,
                old.table_name,
                old.guests,
                old.created_at,
                a.user_id,
                serde_json::to_string(&lines)?,
                t.subtotal,
                t.item_discount,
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
                clean(&input.customer_name, 60).or(old.customer_name.clone()),
                clean(&input.customer_phone, 20).or(old.customer_phone.clone()),
                old.order_kind,
                // A revised copy keeps the GSTIN the bill was issued with.
                if charges.gst_rate_bp.unwrap_or(0) == 0 {
                    String::new()
                } else if !old.gstin.is_empty() {
                    old.gstin.clone()
                } else {
                    s.business.gstin.trim().to_uppercase()
                },
                old.source,
                old.source_ref,
                old.split_part,
            ],
        )?;
        let new_id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE bills SET superseded_by = ?1 WHERE id = ?2",
            params![new_id, old.id],
        )?;
        let mut detail = format!(
            "{} Rev {}: {} → {} — {}",
            old.number,
            revision,
            crate::money::format(old.total),
            crate::money::format(t.total),
            reason
        );
        if old.status == BillStatus::Paid {
            detail.push_str(&format!(
                " (earlier payment {} by {} to be settled again)",
                crate::money::format(old.total),
                old.payment_mode.clone().unwrap_or_default().to_uppercase()
            ));
        }
        Self::audit(&tx, a, "bill.revise", detail)?;
        tx.commit()?;
        let bill = db.query_row(
            &format!("{BILL_SELECT} WHERE b.id = ?1"),
            [new_id],
            map_bill,
        )?;
        drop(db);
        self.emit("bill.revised", json!({ "previous": old, "bill": bill }));
        Ok(bill)
    }

    // ======================= credit notes =======================

    /// Money given back against a paid bill (owner only). GST is split in the
    /// same proportion as the bill.
    pub fn create_credit_note(
        &self,
        a: &Actor,
        bill_id: i64,
        amount: Paise,
        reason: &str,
        refund_mode: &str,
    ) -> Result<CreditNote> {
        require_owner(a)?;
        let reason = reason.trim();
        if reason.chars().count() < 3 {
            return Err(Error::invalid("Please give a reason"));
        }
        let mode = refund_mode.trim().to_lowercase();
        if !Self::PAYMENT_MODES.contains(&mode.as_str()) {
            return Err(Error::invalid(
                "Refund mode must be cash, upi, card or other",
            ));
        }
        let bill = self.bill(bill_id)?;
        if bill.superseded_by.is_some() {
            return Err(Error::Conflict("Open the latest copy of this bill".into()));
        }
        if bill.status != BillStatus::Paid {
            return Err(Error::Conflict(
                "Credit notes are for paid bills. Revise or cancel an unpaid bill instead".into(),
            ));
        }
        let given: Paise = self
            .credit_notes_for_bill(bill_id)?
            .iter()
            .map(|c| c.total)
            .sum();
        if amount <= 0 || given + amount > bill.total {
            return Err(Error::invalid(format!(
                "The credit note can be at most {} (bill {} less {} already credited)",
                crate::money::format(bill.total - given),
                crate::money::format(bill.total),
                crate::money::format(given)
            )));
        }
        let rate = bill.gst_rate_bp;
        let taxable = if rate > 0 {
            let den = (10_000 + rate) as i128;
            ((amount as i128 * 10_000 + den / 2) / den) as Paise
        } else {
            amount
        };
        let tax = amount - taxable;
        let (cgst, sgst) = (tax - tax / 2, tax / 2);
        let series = self
            .settings()
            .numbering
            .series(chrono::Local::now().date_naive());
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM credit_notes WHERE series = ?1",
            [&series],
            |r| r.get(0),
        )?;
        let number = if series == "all" {
            format!("CN/{seq:04}")
        } else {
            format!("CN/{series}/{seq:04}")
        };
        tx.execute(
            "INSERT INTO credit_notes (number, series, seq, bill_id, bill_number, created_at, created_by, reason,
                taxable, cgst, sgst, gst_rate_bp, total, refund_mode, gstin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                number,
                series,
                seq,
                bill_id,
                bill.display_number(),
                now(),
                a.user_id,
                reason.chars().take(200).collect::<String>(),
                taxable,
                cgst,
                sgst,
                rate,
                amount,
                mode,
                if rate > 0 { bill.gstin.clone() } else { String::new() }
            ],
        )?;
        let id = tx.last_insert_rowid();
        Self::audit(
            &tx,
            a,
            "credit_note.create",
            format!(
                "{number} against {}: {} by {mode} — {reason}",
                bill.display_number(),
                crate::money::format(amount)
            ),
        )?;
        tx.commit()?;
        let cn = db.query_row(
            &format!("{CN_SELECT} WHERE c.id = ?1"),
            [id],
            map_credit_note,
        )?;
        drop(db);
        self.emit("credit_note.created", json!({ "credit_note": cn }));
        Ok(cn)
    }

    pub fn credit_note(&self, id: i64) -> Result<CreditNote> {
        self.db()
            .query_row(
                &format!("{CN_SELECT} WHERE c.id = ?1"),
                [id],
                map_credit_note,
            )
            .optional()?
            .ok_or_else(|| Error::not_found("Credit note not found"))
    }

    pub fn credit_notes(&self, from: &str, to: &str) -> Result<Vec<CreditNote>> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{CN_SELECT} WHERE c.created_at >= ?1 AND c.created_at < ?2 ORDER BY c.id"
        ))?;
        let rows = st.query_map([from, to], map_credit_note)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Credit notes for every copy of a bill.
    pub fn credit_notes_for_bill(&self, bill_id: i64) -> Result<Vec<CreditNote>> {
        let root = self.bill(bill_id)?.root();
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{CN_SELECT} WHERE c.bill_id IN (SELECT id FROM bills WHERE id = ?1 OR root_id = ?1) ORDER BY c.id"
        ))?;
        let rows = st.query_map([root], map_credit_note)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn credit_note_receipt(&self, id: i64) -> Result<Receipt> {
        let s = self.settings();
        Ok(receipt::credit_note(&s, &self.credit_note(id)?))
    }

    pub fn credit_note_pdf(&self, id: i64) -> Result<(String, Vec<u8>)> {
        let cn = self.credit_note(id)?;
        let r = self.credit_note_receipt(id)?;
        let name = format!(
            "{}_Credit-Note_{}.pdf",
            &cn.created_at[..10],
            file_safe(&cn.number)
        );
        Ok((
            name,
            crate::pdf::render(&r, &format!("Credit note {}", cn.number)),
        ))
    }

    // ======================= accounting export marks =======================

    /// Record that these bills / credit notes went to Tally or another accounting app.
    pub fn mark_exported(
        &self,
        a: &Actor,
        bill_ids: &[i64],
        credit_note_ids: &[i64],
        target: &str,
    ) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        let tx = db.unchecked_transaction()?;
        let at = now();
        for id in bill_ids {
            tx.execute(
                "UPDATE bills SET exported_at = ?1 WHERE id = ?2 AND exported_at IS NULL AND superseded_by IS NULL",
                params![at, id],
            )?;
        }
        for id in credit_note_ids {
            tx.execute(
                "UPDATE credit_notes SET exported_at = ?1 WHERE id = ?2 AND exported_at IS NULL",
                params![at, id],
            )?;
        }
        Self::audit(
            &tx,
            a,
            "accounting.export",
            format!(
                "{} bills and {} credit notes sent to {target}",
                bill_ids.len(),
                credit_note_ids.len()
            ),
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Latest copies of bills and the credit notes in a period that still need
    /// to go to accounting (or all of them when `include_exported`).
    pub fn export_candidates(
        &self,
        from: &str,
        to: &str,
        include_exported: bool,
    ) -> Result<(Vec<Bill>, Vec<CreditNote>)> {
        let mut bills = self.bills(from, to, None, 10_000)?;
        bills.retain(|b| include_exported || b.exported_at.is_none());
        bills.reverse();
        let mut cns = self.credit_notes(from, to)?;
        cns.retain(|c| include_exported || c.exported_at.is_none());
        Ok((bills, cns))
    }

    // ======================= approved devices (Wi-Fi) =======================

    /// A phone asks to be allowed in. Returns (device, secret device key).
    pub fn request_device(
        &self,
        name: &str,
        user_agent: &str,
        ip: &str,
    ) -> Result<(Device, String)> {
        let name = clean_name(name, "Device name", 40)?;
        let db = self.db();
        // Forget requests nobody approved within an hour, and stop floods.
        let cutoff = (chrono::Local::now() - chrono::Duration::hours(1))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        db.execute(
            "DELETE FROM devices WHERE status = 'pending' AND created_at < ?1",
            [cutoff],
        )?;
        let pending: i64 = db.query_row(
            "SELECT count(*) FROM devices WHERE status = 'pending'",
            [],
            |r| r.get(0),
        )?;
        let from_here: i64 = db.query_row(
            "SELECT count(*) FROM devices WHERE status = 'pending' AND ip = ?1",
            [ip],
            |r| r.get(0),
        )?;
        if from_here >= 3 {
            return Err(Error::Conflict(
                "This phone already asked. Wait for the owner to approve it".into(),
            ));
        }
        if pending >= 10 {
            return Err(Error::Conflict(
                "Too many devices are waiting for approval. Ask the owner to approve or clear them"
                    .into(),
            ));
        }
        let raw = format!("tbd_{}", security::random_hex(32));
        // Evenly random 0000–9999 (rejection sampling avoids any bias).
        let code = loop {
            let n = u32::from_str_radix(&security::random_hex(4), 16).unwrap_or(0) % 16384;
            if n < 10_000 {
                break format!("{n:04}");
            }
        };
        db.execute(
            "INSERT INTO devices (name, token_hash, code, user_agent, ip, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![name, security::sha256_hex(&raw), code, user_agent.chars().take(200).collect::<String>(), ip, now()],
        )?;
        let id = db.last_insert_rowid();
        let d = db.query_row("SELECT * FROM devices WHERE id = ?1", [id], map_device)?;
        drop(db);
        self.emit("device.requested", json!({ "device": d }));
        Ok((d, raw))
    }

    /// Look up a device by its secret key (any status).
    pub fn device_by_key(&self, raw: &str) -> Result<Option<Device>> {
        if !raw.starts_with("tbd_") {
            return Ok(None);
        }
        let db = self.db();
        let d = db
            .query_row(
                "SELECT * FROM devices WHERE token_hash = ?1",
                [security::sha256_hex(raw)],
                map_device,
            )
            .optional()?;
        if let Some(d) = &d {
            if d.status == "approved" {
                db.execute(
                    "UPDATE devices SET last_seen = ?1 WHERE id = ?2",
                    params![now(), d.id],
                )?;
            }
        }
        Ok(d)
    }

    pub fn devices(&self, a: &Actor) -> Result<Vec<Device>> {
        require_owner(a)?;
        let db = self.db();
        let mut st = db.prepare(
            "SELECT * FROM devices WHERE status != 'revoked' ORDER BY status = 'approved', id DESC",
        )?;
        let rows = st.query_map([], map_device)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Owner approves (true) or refuses / removes (false) a device.
    pub fn decide_device(&self, a: &Actor, id: i64, approve: bool) -> Result<()> {
        require_owner(a)?;
        let db = self.db();
        let name: String = db
            .query_row("SELECT name FROM devices WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| Error::not_found("Device not found"))?;
        if approve {
            db.execute(
                "UPDATE devices SET status = 'approved', approved_at = ?1, approved_by = ?2 WHERE id = ?3 AND status = 'pending'",
                params![now(), a.user_id, id],
            )?;
        } else {
            db.execute("UPDATE devices SET status = 'revoked' WHERE id = ?1", [id])?;
        }
        Self::audit(
            &db,
            a,
            if approve {
                "device.approve"
            } else {
                "device.remove"
            },
            name,
        )?;
        drop(db);
        self.emit("device.updated", json!({ "id": id }));
        Ok(())
    }

    /// This restaurant's own certificate authority for encrypted Wi-Fi
    /// connections: (certificate PEM, private key PEM). Kept inside the
    /// encrypted database, never in a plain file.
    pub fn tls_authority(&self) -> Result<Option<(String, String)>> {
        let db = self.db();
        let get = |k: &str| -> Result<Option<String>> {
            Ok(db
                .query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get(0))
                .optional()?)
        };
        Ok(match (get("tls_ca_cert")?, get("tls_ca_key")?) {
            (Some(c), Some(k)) => Some((c, k)),
            _ => None,
        })
    }

    /// Save a new certificate authority (first use, or "Replace certificate").
    pub fn set_tls_authority(
        &self,
        a: Option<&Actor>,
        cert_pem: &str,
        key_pem: &str,
    ) -> Result<()> {
        if let Some(a) = a {
            require_owner(a)?;
        }
        let db = self.db();
        for (k, v) in [("tls_ca_cert", cert_pem), ("tls_ca_key", key_pem)] {
            db.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![k, v],
            )?;
        }
        if let Some(a) = a {
            Self::audit(
                &db,
                a,
                "certificate.replace",
                "Wi-Fi certificate replaced".to_string(),
            )?;
        }
        Ok(())
    }

    // ======================= kitchen screen =======================

    /// KOTs still cooking, plus those marked ready in the last 2 hours.
    /// Voided orders drop off at once.
    pub fn kitchen_board(&self) -> Result<Vec<KitchenTicket>> {
        let cutoff = (chrono::Local::now() - chrono::Duration::hours(2))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        let db = self.db();
        let mut st = db.prepare(
            "SELECT k.* FROM kots k JOIN orders o ON o.id = k.order_id
             WHERE o.status != 'void'
               AND (k.status = 'new' OR (k.status = 'ready' AND k.ready_at >= ?1))
             ORDER BY k.status = 'ready', k.created_at, k.id",
        )?;
        let rows = st.query_map([cutoff], map_kot)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Kitchen marks a KOT ready (or back to cooking, or served).
    pub fn set_kot_status(&self, a: &Actor, id: i64, status: &str) -> Result<KitchenTicket> {
        if !matches!(status, "new" | "ready" | "served") {
            return Err(Error::invalid("Unknown KOT status"));
        }
        let db = self.db();
        let changed = db.execute(
            "UPDATE kots SET status = ?1,
                ready_at = CASE WHEN ?1 = 'ready' THEN ?2 WHEN ?1 = 'new' THEN NULL ELSE ready_at END,
                ready_by = CASE WHEN ?1 = 'ready' THEN ?3 WHEN ?1 = 'new' THEN NULL ELSE ready_by END
             WHERE id = ?4",
            params![status, now(), a.name, id],
        )?;
        if changed == 0 {
            return Err(Error::not_found("KOT not found"));
        }
        let k = db.query_row("SELECT * FROM kots WHERE id = ?1", [id], map_kot)?;
        drop(db);
        self.emit(
            if status == "ready" {
                "kot.ready"
            } else {
                "kot.updated"
            },
            json!({ "kot_id": k.id, "order_id": k.order_id, "place": k.place, "kot_no": k.kot_no }),
        );
        Ok(k)
    }

    // ======================= onboarding & practice =======================

    /// Tick an item on the "Getting started" list (printer_tested, upi_checked).
    pub fn mark_onboarding(&self, key: &str) -> Result<()> {
        let mut s = self.settings();
        match key {
            "printer_tested" => s.onboarding.printer_tested = true,
            "upi_checked" => s.onboarding.upi_checked = true,
            "checklist_hidden" => s.onboarding.checklist_hidden = true,
            _ => return Err(Error::invalid("Unknown step")),
        }
        self.write_settings(&s)
    }

    /// Start a session without a PIN. Used only for the practice data, which
    /// has no real money in it.
    pub fn practice_session(&self, device: &str) -> Result<String> {
        if !self.settings().practice {
            return Err(Error::Forbidden);
        }
        let user_id: i64 = self.db().query_row(
            "SELECT id FROM users WHERE role = 'owner' ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        let token = security::random_hex(32);
        self.db().execute(
            "INSERT INTO sessions (token_hash, user_id, device, created_at, last_seen) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![security::sha256_hex(&token), user_id, device.chars().take(120).collect::<String>(), now()],
        )?;
        Ok(token)
    }

    /// Fill new practice data: sample tables and menu, settings copied from the real restaurant.
    pub fn seed_practice(&self, real: &Settings) -> Result<()> {
        if self.is_setup()? {
            return Ok(());
        }
        // A random PIN nobody uses: practice sign-in happens without a PIN.
        let pin: String = security::random_hex(8)
            .chars()
            .filter(|c| c.is_ascii_digit())
            .chain("73915824".chars())
            .take(8)
            .collect();
        let r = self.setup(
            &format!("{} (Practice)", real.business.name),
            "Trainee",
            &pin,
        )?;
        let a = Actor {
            user_id: Some(r.user.id),
            name: "Trainee".into(),
            role: Role::Owner,
        };
        let mut s = real.clone();
        s.practice = true;
        s.business.name = format!("{} (Practice)", real.business.name);
        s.email = Default::default();
        s.devices.lan_enabled = false;
        s.backup.daily = false;
        s.upi.enabled = false;
        s.onboarding = Default::default();
        s.export_dir = self
            .data_dir()
            .join("exports")
            .to_string_lossy()
            .to_string();
        self.write_settings(&s)?;
        self.add_tables(&a, 8, 4, "T", "")?;
        self.import_menu_csv(&a, PRACTICE_MENU)?;
        Ok(())
    }
}

/// Sample menu for practice mode.
pub const PRACTICE_MENU: &str = "Category,Item,Portion,Price,Veg,Code
Beverages,Masala Chai,,30,veg,MC
Beverages,Cold Coffee,,120,veg,CC
Beverages,Fresh Lime Soda,,80,veg,FLS
Snacks,Veg Sandwich,,120,veg,VS
Snacks,Chicken Momos,6 pcs,160,non-veg,CM
Snacks,Chicken Momos,10 pcs,240,non-veg,CM
Mains,Paneer Butter Masala,Half,160,veg,PBM
Mains,Paneer Butter Masala,Full,280,veg,PBM
Mains,Butter Chicken,Half,220,non-veg,BC
Mains,Butter Chicken,Full,380,non-veg,BC
Mains,Dal Makhani,,220,veg,DM
Breads & Rice,Butter Naan,,50,veg,BN
Breads & Rice,Jeera Rice,,140,veg,JR
Desserts,Gulab Jamun,2 pcs,70,veg,GJ
";
