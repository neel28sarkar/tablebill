//! Online orders (Swiggy, Zomato and others) and merging tables.
//!
//! Swiggy and Zomato give their order APIs only to approved partners, so
//! TableBill takes online orders two ways: the counter types the platform's
//! order number and the items (works for everyone, today), or a connector
//! (a small program with an API token) sends them in through
//! [`Store::import_online_order`].

use super::*;

/// An online order sent in by a connector.
#[derive(Debug, Clone, Deserialize)]
pub struct OnlineOrderInput {
    /// Platform name as set up in Settings, e.g. "Swiggy".
    pub platform: String,
    /// The platform's order number.
    pub order_ref: String,
    pub items: Vec<OnlineItem>,
    /// Send the kitchen ticket at once.
    #[serde(default)]
    pub send_kot: bool,
    /// The customer paid the platform: make the bill and mark it paid (mode "online").
    #[serde(default)]
    pub bill_now: bool,
    #[serde(default)]
    pub customer_name: Option<String>,
}

/// One item of an online order. Give the menu item's id or its short code;
/// an item not on the menu needs a name and a price.
#[derive(Debug, Clone, Deserialize)]
pub struct OnlineItem {
    #[serde(default)]
    pub item_id: Option<i64>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub portion: String,
    pub qty: i64,
    /// Rupees in paise, for items not on the menu.
    #[serde(default)]
    pub price: Option<Paise>,
    #[serde(default)]
    pub addons: Vec<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OnlineOrderResult {
    pub order: Order,
    pub bill: Option<Bill>,
}

fn clean_ref(r: &str) -> Result<String> {
    let r = r.trim().trim_start_matches('#').trim();
    if r.is_empty() || r.chars().count() > 30 {
        return Err(Error::invalid(
            "Type the platform's order number (up to 30 characters)",
        ));
    }
    if !r
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/' || c == '_')
    {
        return Err(Error::invalid(
            "The order number can only use letters, numbers, - / and _",
        ));
    }
    Ok(r.to_string())
}

impl Store {
    /// The platform as written in Settings (so "swiggy" becomes "Swiggy").
    fn platform_name(&self, platform: &str) -> Result<String> {
        let s = self.settings();
        if !s.features.online_orders {
            return Err(Error::invalid(
                "Online orders are switched off. Switch them on in Settings → Features",
            ));
        }
        s.features
            .online_platforms
            .iter()
            .find(|p| p.active && p.name.trim().eq_ignore_ascii_case(platform.trim()))
            .map(|p| p.name.trim().to_string())
            .ok_or_else(|| {
                Error::invalid(format!(
                    "'{}' is not in the list of online platforms (Settings → Features)",
                    platform.trim()
                ))
            })
    }

    /// Start an online order: like a takeaway, labelled with the platform and
    /// its order number. The same order number cannot be entered twice.
    pub fn new_online_order(&self, a: &Actor, platform: &str, order_ref: &str) -> Result<Order> {
        let platform = self.platform_name(platform)?;
        let order_ref = clean_ref(order_ref)?;
        let dup: bool = self.db().query_row(
            "SELECT EXISTS(SELECT 1 FROM orders WHERE source = ?1 AND source_ref = ?2 AND status != 'void')",
            params![platform, order_ref],
            |r| r.get(0),
        )?;
        if dup {
            return Err(Error::Conflict(format!(
                "{platform} order #{order_ref} is already in TableBill"
            )));
        }
        self.new_takeaway_from(a, &platform, &order_ref)
    }

    /// For connectors: create an online order with its items in one go,
    /// optionally send the KOT and make a paid bill.
    pub fn import_online_order(
        &self,
        a: &Actor,
        input: &OnlineOrderInput,
    ) -> Result<OnlineOrderResult> {
        if input.items.is_empty() || input.items.len() > 100 {
            return Err(Error::invalid("An online order needs 1 to 100 items"));
        }
        let menu = self.menu(false)?;
        // Check every item before anything is saved.
        enum Pick {
            Menu(i64),
            Custom(String, Paise),
        }
        let mut picks = Vec::new();
        for it in &input.items {
            if !(1..=999).contains(&it.qty) {
                return Err(Error::invalid("Quantity must be between 1 and 999"));
            }
            let found = if let Some(id) = it.item_id {
                menu.iter().find(|m| m.id == id)
            } else if let Some(code) = it.code.as_deref().filter(|c| !c.trim().is_empty()) {
                menu.iter()
                    .find(|m| m.code.eq_ignore_ascii_case(code.trim()))
            } else {
                it.name
                    .as_deref()
                    .and_then(|n| menu.iter().find(|m| m.name.eq_ignore_ascii_case(n.trim())))
            };
            match (found, &it.name, it.price) {
                (Some(m), _, _) => picks.push(Pick::Menu(m.id)),
                (None, Some(n), Some(p)) => picks.push(Pick::Custom(n.clone(), p)),
                _ => {
                    return Err(Error::invalid(format!(
                        "Item {} is not on the menu: send its name and price",
                        it.item_id
                            .map(|i| i.to_string())
                            .or(it.code.clone())
                            .or(it.name.clone())
                            .unwrap_or_default()
                    )))
                }
            }
        }
        let order = self.new_online_order(a, &input.platform, &input.order_ref)?;
        let table = order.table_id;
        let result = (|| -> Result<OnlineOrderResult> {
            for (it, pick) in input.items.iter().zip(&picks) {
                match pick {
                    Pick::Menu(id) => {
                        self.add_item(a, table, *id, &it.portion, it.qty, &it.note, &it.addons)?;
                    }
                    Pick::Custom(name, price) => {
                        self.add_custom_item(a, table, name, *price, it.qty)?;
                    }
                }
            }
            if input.send_kot && self.settings().features.kot_enabled {
                self.send_kot(a, order.id)?;
            }
            let bill = if input.bill_now {
                let b = self.create_bill(
                    a,
                    order.id,
                    &BillOptions {
                        customer_name: input.customer_name.clone(),
                        ..Default::default()
                    },
                )?;
                let reference = format!("{} #{}", order.source, order.source_ref);
                Some(self.mark_paid(a, b.id, "online", Some(&reference), None, None)?)
            } else {
                None
            };
            Ok(OnlineOrderResult {
                order: self.order(order.id)?,
                bill,
            })
        })();
        if result.is_err() {
            // Don't leave half an order behind.
            let _ = self.void_order(
                &Actor::system(),
                order.id,
                "Online order could not be added",
            );
        }
        result
    }

    /// Merge another table's order into this one: all its items (with what
    /// the kitchen already has) move here and the other table is freed.
    pub fn merge_orders(&self, a: &Actor, from_order: i64, into_order: i64) -> Result<Order> {
        if !self.settings().features.merge_tables {
            return Err(Error::invalid("Merging tables is switched off in Settings"));
        }
        if from_order == into_order {
            return Err(Error::invalid("Choose another table to merge"));
        }
        let db = self.db();
        let from = Self::load_order(&db, from_order)?;
        let into = Self::load_order(&db, into_order)?;
        if from.status != "open" || into.status != "open" {
            return Err(Error::Conflict(
                "One of these orders is already billed".into(),
            ));
        }
        if !from.source.is_empty() || !into.source.is_empty() {
            return Err(Error::invalid("Online orders cannot be merged"));
        }
        if from.lines.iter().any(|l| l.billed_qty > 0) || !from.bills.is_empty() {
            return Err(Error::Conflict(format!(
                "Part of {} is already billed. Bill the rest of it on its own",
                from.table_name
            )));
        }
        let tx = db.unchecked_transaction()?;
        tx.execute(
            "UPDATE order_lines SET order_id = ?1 WHERE order_id = ?2",
            params![into_order, from_order],
        )?;
        let guests = match (from.guests, into.guests) {
            (Some(x), Some(y)) => Some(x + y),
            (x, y) => x.or(y),
        };
        tx.execute(
            "UPDATE orders SET guests = ?1, kot_count = kot_count + ?2 WHERE id = ?3",
            params![guests, from.kot_count, into_order],
        )?;
        tx.execute(
            "UPDATE orders SET status = 'void', closed_at = ?1 WHERE id = ?2",
            params![now(), from_order],
        )?;
        Self::audit(
            &tx,
            a,
            "order.merge",
            format!(
                "{} ({} items, {}) merged into {}",
                from.table_name,
                from.lines.len(),
                crate::money::format(from.subtotal),
                into.table_name
            ),
        )?;
        tx.commit()?;
        let order = Self::load_order(&db, into_order)?;
        drop(db);
        self.emit(
            "order.updated",
            json!({ "order_id": from_order, "table_id": from.table_id, "status": "void", "merged_into": into.table_id }),
        );
        self.order_changed(&order);
        Ok(order)
    }
}
