//! One printer-independent layout for bills, kitchen tickets and reports.
//! The same layout is turned into ESC/POS bytes (thermal printers), a PDF,
//! or HTML for the print dialog — so every output looks the same.

use serde::Serialize;

use crate::model::{Bill, BillStatus, CreditNote, DaySummary, SalesReport};
use crate::money::{self, Paise};
use crate::settings::Settings;
use crate::upi;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// Free text, wrapped to the paper width. `big` = double width + height.
    Text {
        text: String,
        align: Align,
        bold: bool,
        big: bool,
    },
    /// Left text and right text on one line (right text never wraps). `tall` = double height.
    Row {
        left: String,
        right: String,
        bold: bool,
        tall: bool,
    },
    /// Pre-formatted text in fixed columns: never re-wrapped, cut at the paper width.
    Pre {
        text: String,
        bold: bool,
    },
    /// A full-width line made of one character.
    Rule {
        ch: char,
    },
    /// A QR code with an optional caption under it.
    Qr {
        data: String,
    },
    Blank,
    /// Small print, centred (the printer's smaller font).
    Small {
        text: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct Receipt {
    pub columns: usize,
    pub paper_width_mm: u32,
    pub blocks: Vec<Block>,
}

fn text(t: impl Into<String>, align: Align, bold: bool, big: bool) -> Block {
    Block::Text {
        text: t.into(),
        align,
        bold,
        big,
    }
}
fn pre(t: impl Into<String>, bold: bool) -> Block {
    Block::Pre {
        text: t.into(),
        bold,
    }
}
fn row(l: impl Into<String>, r: impl Into<String>) -> Block {
    Block::Row {
        left: l.into(),
        right: r.into(),
        bold: false,
        tall: false,
    }
}

/// "2026-12-08T22:30:05+05:30" → "08-12-2026 22:30"
pub fn display_time(rfc3339: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(rfc3339)
        .map(|d| d.format("%d-%m-%Y %H:%M").to_string())
        .unwrap_or_else(|_| rfc3339.to_string())
}

/// Split text into lines of at most `width` characters, breaking at spaces.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let mut word = word.to_string();
        while word.chars().count() > width {
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            let head: String = word.chars().take(width).collect();
            word = word.chars().skip(width).collect();
            out.push(head);
        }
        let needed = if line.is_empty() {
            word.chars().count()
        } else {
            line.chars().count() + 1 + word.chars().count()
        };
        if needed > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

fn pad_left(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n >= w {
        s.to_string()
    } else {
        format!("{}{}", " ".repeat(w - n), s)
    }
}
fn pad_right(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n >= w {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(w - n))
    }
}

/// One row of the item table.
pub struct ItemRow {
    pub name: String,
    pub qty: i64,
    pub rate: Paise,
    /// Discount in ₹ (0 = none).
    pub discount: Paise,
    /// Discount as a percentage, when it was given as one.
    pub discount_bp: Option<i64>,
    /// After discount.
    pub amount: Paise,
}

/// Lay out item lines as fixed columns.
/// 80 mm: Item | Qty | Rate | Disc | Amount  (Disc column only when a discount exists)
/// 58 mm: Item | Qty | Amount, with the discount on its own line under the item.
fn item_table(cols: usize, items: &[ItemRow], show_rate: bool) -> Vec<Block> {
    let any_disc = items.iter().any(|i| i.discount != 0);
    let wide = cols >= 42 && show_rate;
    let disc_col = wide && any_disc;
    let (qty_w, rate_w, disc_w, amt_w) = (
        4usize,
        if wide { 9usize } else { 0 },
        if disc_col { 9usize } else { 0 },
        10usize,
    );
    let name_w = cols - qty_w - rate_w - disc_w - amt_w;
    let mut blocks = Vec::new();
    let mut head = format!("{}{}", pad_right("Item", name_w), pad_left("Qty", qty_w));
    if wide {
        head.push_str(&pad_left("Rate", rate_w));
    }
    if disc_col {
        head.push_str(&pad_left("Disc", disc_w));
    }
    head.push_str(&pad_left("Amount", amt_w));
    blocks.push(pre(head, true));
    blocks.push(Block::Rule { ch: '-' });
    for it in items {
        let lines = wrap(&it.name, name_w - 1);
        for (i, l) in lines.iter().enumerate() {
            let mut s = pad_right(l, name_w);
            if i == 0 {
                s.push_str(&pad_left(&it.qty.to_string(), qty_w));
                if wide {
                    s.push_str(&pad_left(&money::format(it.rate), rate_w));
                }
                if disc_col {
                    let d = if it.discount != 0 {
                        format!("-{}", money::format(it.discount))
                    } else {
                        String::new()
                    };
                    s.push_str(&pad_left(&d, disc_w));
                }
                s.push_str(&pad_left(&money::format(it.amount), amt_w));
            }
            blocks.push(pre(s.trim_end(), false));
        }
        if it.discount != 0 {
            let bp = it
                .discount_bp
                .unwrap_or_else(|| crate::billing::effective_bp(it.discount, it.qty * it.rate));
            let detail = if disc_col {
                match it.discount_bp {
                    Some(_) => format!("  {}% off", money::bp_label(bp)),
                    None => format!(
                        "  ₹{} off ({}%)",
                        money::format(it.discount).trim_end_matches(".00"),
                        money::bp_label(bp)
                    ),
                }
            } else {
                format!(
                    "  Disc {}%: -{}",
                    money::bp_label(bp),
                    money::format(it.discount)
                )
            };
            blocks.push(pre(detail, false));
        }
    }
    blocks
}

/// Shop name, address, phone, GSTIN and FSSAI. `gstin` is the one stored on
/// the document (bills and credit notes keep the GSTIN they were issued with).
fn header(s: &Settings, blocks: &mut Vec<Block>, gstin: &str) {
    let b = &s.business;
    if !b.name.trim().is_empty() {
        blocks.push(text(b.name.trim(), Align::Center, true, true));
    }
    for l in b.address_lines() {
        blocks.push(text(l, Align::Center, false, false));
    }
    if !b.phone.trim().is_empty() {
        blocks.push(text(
            format!("Ph: {}", b.phone.trim()),
            Align::Center,
            false,
            false,
        ));
    }
    if !gstin.trim().is_empty() {
        blocks.push(text(
            format!("GSTIN: {}", gstin.trim().to_uppercase()),
            Align::Center,
            false,
            false,
        ));
    }
    if !b.fssai.trim().is_empty() {
        blocks.push(text(
            format!("FSSAI Lic. No: {}", b.fssai.trim()),
            Align::Center,
            false,
            false,
        ));
    }
}

/// The customer bill.
pub fn bill(s: &Settings, bill: &Bill, duplicate: bool) -> Receipt {
    let cols = s.printing.columns();
    let mut b = Vec::new();
    practice_banner(s, &mut b);
    header(s, &mut b, &bill.gstin);
    b.push(Block::Rule { ch: '-' });
    let title = if bill.status == BillStatus::Cancelled {
        "CANCELLED BILL"
    } else if bill.gst_rate_bp > 0 && !bill.gstin.trim().is_empty() {
        "TAX INVOICE"
    } else {
        "BILL"
    };
    b.push(text(title, Align::Center, true, false));
    if bill.superseded_by.is_some() {
        b.push(text(
            "OLD COPY - REPLACED BY A REVISED BILL",
            Align::Center,
            true,
            false,
        ));
    } else if bill.revision > 0 {
        b.push(text(
            format!("REVISED BILL (Rev {})", bill.revision),
            Align::Center,
            true,
            false,
        ));
    }
    if duplicate {
        b.push(text("(DUPLICATE COPY)", Align::Center, false, false));
    }
    b.push(row(
        format!("Bill No: {}", bill.display_number()),
        if bill.order_kind == "takeaway" {
            bill.table_name.to_uppercase()
        } else {
            format!("Table: {}", bill.table_name)
        },
    ));
    if bill.split_part > 0 {
        b.push(row(format!("Split bill {}", bill.split_part), ""));
    }
    let guests = bill
        .guests
        .map(|g| format!("Guests: {g}"))
        .unwrap_or_default();
    b.push(row(
        format!("Date: {}", display_time(&bill.created_at)),
        guests,
    ));
    if let Some(by) = &bill.created_by {
        b.push(row(format!("Billed by: {by}"), ""));
    }
    if let (Some(at), Some(reason)) = (&bill.revised_at, &bill.revise_reason) {
        b.push(row(format!("Revised: {}", display_time(at)), ""));
        b.push(text(format!("Reason: {reason}"), Align::Left, false, false));
    }
    if let Some(name) = bill.customer_name.as_ref().filter(|n| !n.is_empty()) {
        b.push(row(format!("Customer: {name}"), ""));
    }
    b.push(Block::Rule { ch: '-' });
    let items: Vec<ItemRow> = bill
        .lines
        .iter()
        .map(|l| ItemRow {
            name: {
                let base = if l.portion.is_empty() {
                    l.name.clone()
                } else {
                    format!("{} ({})", l.name, l.portion)
                };
                if l.addons.is_empty() {
                    base
                } else {
                    let a: Vec<&str> = l.addons.iter().map(|a| a.name.as_str()).collect();
                    format!("{base} + {}", a.join(", "))
                }
            },
            qty: l.qty,
            rate: l.unit_price,
            discount: l.discount,
            discount_bp: l.discount_bp,
            amount: l.amount,
        })
        .collect();
    b.extend(item_table(cols, &items, true));
    b.push(Block::Rule { ch: '-' });
    let qty: i64 = bill.lines.iter().map(|l| l.qty).sum();
    b.push(row(
        format!("Items: {qty}    Subtotal"),
        money::format(bill.subtotal),
    ));
    if bill.item_discount != 0 {
        b.push(row(
            "Item discounts",
            format!("-{}", money::format(bill.item_discount)),
        ));
    }
    if bill.discount != 0 {
        let label = if bill.discount_label.is_empty() {
            "Discount".to_string()
        } else {
            bill.discount_label.clone()
        };
        b.push(row(label, format!("-{}", money::format(bill.discount))));
    }
    if bill.item_discount != 0 && bill.discount != 0 {
        let total_disc = bill.item_discount + bill.discount;
        b.push(row(
            format!(
                "Total discount ({}%)",
                money::bp_label(crate::billing::effective_bp(total_disc, bill.subtotal))
            ),
            format!("-{}", money::format(total_disc)),
        ));
    }
    if bill.service_charge != 0 {
        b.push(row(
            format!(
                "Service charge {}%",
                money::bp_label(bill.service_charge_bp)
            ),
            money::format(bill.service_charge),
        ));
    }
    if bill.gst_rate_bp > 0 {
        let half = money::bp_label(bill.gst_rate_bp / 2);
        if bill.prices_include_gst || bill.discount != 0 || bill.service_charge != 0 {
            b.push(row("Taxable value", money::format(bill.taxable)));
        }
        b.push(row(format!("CGST {half}%"), money::format(bill.cgst)));
        b.push(row(format!("SGST {half}%"), money::format(bill.sgst)));
        if bill.prices_include_gst {
            b.push(text("(Prices include GST)", Align::Left, false, false));
        }
    }
    if bill.round_off != 0 {
        b.push(row("Round off", money::format(bill.round_off)));
    }
    b.push(Block::Rule { ch: '=' });
    b.push(Block::Row {
        left: "TOTAL".into(),
        right: format!("₹ {}", money::format(bill.total)),
        bold: true,
        tall: true,
    });
    b.push(Block::Rule { ch: '=' });
    match bill.status {
        BillStatus::Paid => {
            if bill.payments.len() > 1 {
                b.push(text("PAID", Align::Center, true, false));
                for p in &bill.payments {
                    b.push(row(
                        format!("  {}", mode_label(&p.mode)),
                        money::format(p.amount),
                    ));
                }
            } else {
                let mode = bill.payment_mode.clone().unwrap_or_default();
                let mut line = format!("PAID - {}", mode_label(&mode).to_uppercase());
                if mode == "online" && !bill.source.is_empty() {
                    line = format!(
                        "PAID ONLINE - {} #{}",
                        bill.source.to_uppercase(),
                        bill.source_ref
                    );
                }
                b.push(text(line, Align::Center, true, false));
            }
        }
        BillStatus::Cancelled => {
            if let Some(r) = &bill.cancel_reason {
                b.push(text(format!("Reason: {r}"), Align::Left, false, false));
            }
        }
        BillStatus::Unpaid => {
            if s.upi.enabled
                && !s.practice
                && bill.superseded_by.is_none()
                && s.printing.print_qr
                && upi::is_valid_vpa(&s.upi.vpa)
                && bill.total > 0
            {
                let payee = if s.upi.payee_name.trim().is_empty() {
                    &s.business.name
                } else {
                    &s.upi.payee_name
                };
                b.push(Block::Blank);
                b.push(Block::Qr {
                    data: upi::payment_link(
                        &s.upi.vpa,
                        payee,
                        bill.total,
                        &bill.display_number(),
                        &s.upi.mcc,
                        s.upi.merchant,
                    ),
                });
                b.push(text(
                    format!(
                        "Scan to pay ₹ {} with any UPI app",
                        money::format(bill.total)
                    ),
                    Align::Center,
                    false,
                    false,
                ));
                b.push(text(
                    format!("UPI: {}", s.upi.vpa),
                    Align::Center,
                    false,
                    false,
                ));
            }
        }
    }
    if !s.business.footer.trim().is_empty() {
        b.push(Block::Blank);
        for l in s.business.footer.lines() {
            b.push(text(l.trim(), Align::Center, false, false));
        }
    }
    if s.printing.show_branding && !s.practice {
        b.push(Block::Blank);
        for line in branding_lines(s.printing.paper_width_mm) {
            b.push(Block::Small { text: line });
        }
    }
    practice_banner(s, &mut b);
    Receipt {
        columns: cols,
        paper_width_mm: s.printing.paper_width_mm,
        blocks: b,
    }
}

/// The small print at the end of bills (can be switched off in Settings → Printing).
pub const BRANDING_NAME: &str = "Billing on TableBill";
pub const BRANDING_URL: &str = "neel28sarkar.github.io/tablebill";

/// "Billing on TableBill | neel28sarkar.github.io/tablebill" on one line
/// when it fits; otherwise the two parts on their own lines, without the "|".
pub fn branding_lines(paper_width_mm: u32) -> Vec<String> {
    let one = format!("{BRANDING_NAME} | {BRANDING_URL}");
    if one.chars().count() <= small_columns(paper_width_mm) {
        vec![one]
    } else {
        vec![BRANDING_NAME.into(), BRANDING_URL.into()]
    }
}

/// "upi" → "UPI", "cash" → "Cash".
pub fn mode_label(mode: &str) -> String {
    match mode {
        "upi" => "UPI".into(),
        "cash" => "Cash".into(),
        "card" => "Card".into(),
        "online" => "Online".into(),
        "split" => "Split".into(),
        "" => "".into(),
        m => {
            let mut c = m.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        }
    }
}

fn practice_banner(s: &Settings, b: &mut Vec<Block>) {
    if s.practice {
        b.push(Block::Rule { ch: '*' });
        b.push(text("PRACTICE - NOT A BILL", Align::Center, true, false));
        b.push(Block::Rule { ch: '*' });
    }
}

/// A credit note (money given back against a bill).
pub fn credit_note(s: &Settings, cn: &CreditNote) -> Receipt {
    let cols = s.printing.columns();
    let mut b = Vec::new();
    practice_banner(s, &mut b);
    header(s, &mut b, &cn.gstin);
    b.push(Block::Rule { ch: '-' });
    b.push(text("CREDIT NOTE", Align::Center, true, false));
    b.push(row(format!("No: {}", cn.number), ""));
    b.push(row(format!("Date: {}", display_time(&cn.created_at)), ""));
    b.push(row(format!("Against bill: {}", cn.bill_number), ""));
    b.push(text(
        format!("Reason: {}", cn.reason),
        Align::Left,
        false,
        false,
    ));
    b.push(Block::Rule { ch: '-' });
    if cn.gst_rate_bp > 0 {
        let half = money::bp_label(cn.gst_rate_bp / 2);
        b.push(row("Taxable value", money::format(cn.taxable)));
        b.push(row(format!("CGST {half}%"), money::format(cn.cgst)));
        b.push(row(format!("SGST {half}%"), money::format(cn.sgst)));
    }
    b.push(Block::Rule { ch: '=' });
    b.push(Block::Row {
        left: "AMOUNT RETURNED".into(),
        right: format!("₹ {}", money::format(cn.total)),
        bold: true,
        tall: true,
    });
    b.push(Block::Rule { ch: '=' });
    b.push(text(
        format!("Refunded by {}", cn.refund_mode.to_uppercase()),
        Align::Center,
        false,
        false,
    ));
    b.push(Block::Blank);
    b.push(text(
        "Customer signature: ____________",
        Align::Left,
        false,
        false,
    ));
    practice_banner(s, &mut b);
    Receipt {
        columns: cols,
        paper_width_mm: s.printing.paper_width_mm,
        blocks: b,
    }
}

/// One line on a kitchen ticket. Negative qty = cancelled.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct KotLine {
    pub name: String,
    pub qty: i64,
    pub note: String,
}

pub fn kot(
    s: &Settings,
    table: &str,
    kot_no: i64,
    at: &str,
    by: Option<&str>,
    lines: &[KotLine],
) -> Receipt {
    let cols = s.printing.columns();
    let mut b = Vec::new();
    practice_banner(s, &mut b);
    b.extend([
        text(format!("KOT #{kot_no}"), Align::Center, true, true),
        text(
            if table.starts_with("Takeaway") {
                table.to_uppercase()
            } else {
                format!("TABLE {table}")
            },
            Align::Center,
            true,
            true,
        ),
        row(display_time(at), by.unwrap_or("").to_string()),
        Block::Rule { ch: '-' },
    ]);
    for l in lines {
        let label = if l.qty < 0 {
            format!("CANCEL {} x {}", -l.qty, l.name)
        } else {
            format!("{} x {}", l.qty, l.name)
        };
        b.push(text(label, Align::Left, true, true));
        if !l.note.trim().is_empty() {
            b.push(text(
                format!("   >> {}", l.note.trim()),
                Align::Left,
                false,
                false,
            ));
        }
    }
    b.push(Block::Rule { ch: '-' });
    Receipt {
        columns: cols,
        paper_width_mm: s.printing.paper_width_mm,
        blocks: b,
    }
}

pub fn report(s: &Settings, r: &SalesReport, title: &str) -> Receipt {
    let cols = s.printing.columns();
    let mut b = Vec::new();
    if !s.business.name.trim().is_empty() {
        b.push(text(s.business.name.trim(), Align::Center, true, false));
    }
    b.push(text(title, Align::Center, true, false));
    b.push(text(
        format!("{} to {}", display_time(&r.from), display_time(&r.to)),
        Align::Center,
        false,
        false,
    ));
    b.push(Block::Rule { ch: '-' });
    b.push(row("Bills", r.bills.to_string()));
    if r.guests > 0 {
        b.push(row("Guests", r.guests.to_string()));
    }
    b.push(row("Item total", money::format(r.subtotal)));
    if r.item_discount != 0 {
        b.push(row(
            "Item discounts",
            format!("-{}", money::format(r.item_discount)),
        ));
    }
    if r.discount != 0 {
        b.push(row(
            "Bill discounts",
            format!("-{}", money::format(r.discount)),
        ));
    }
    if r.service_charge != 0 {
        b.push(row("Service charge", money::format(r.service_charge)));
    }
    if r.cgst + r.sgst != 0 {
        b.push(row("Taxable value", money::format(r.taxable)));
        b.push(row("CGST", money::format(r.cgst)));
        b.push(row("SGST", money::format(r.sgst)));
    }
    if r.round_off != 0 {
        b.push(row("Round off", money::format(r.round_off)));
    }
    b.push(Block::Row {
        left: "NET SALES".into(),
        right: money::format(r.total),
        bold: true,
        tall: false,
    });
    b.push(Block::Rule { ch: '-' });
    b.push(text("By payment mode", Align::Left, true, false));
    for m in &r.by_mode {
        b.push(row(
            format!("{} ({})", m.mode, m.bills),
            money::format(m.amount),
        ));
    }
    if r.unpaid_bills > 0 {
        b.push(row(
            format!("Not yet paid ({})", r.unpaid_bills),
            money::format(r.unpaid_amount),
        ));
    }
    if !r.by_source.is_empty() {
        b.push(Block::Rule { ch: '-' });
        b.push(text("Online orders", Align::Left, true, false));
        for o in &r.by_source {
            b.push(row(
                format!("{} ({})", o.source, o.bills),
                money::format(o.amount),
            ));
        }
    }
    if !r.items.is_empty() {
        b.push(Block::Rule { ch: '-' });
        let items: Vec<ItemRow> = r
            .items
            .iter()
            .map(|i| ItemRow {
                name: i.name.clone(),
                qty: i.qty,
                rate: 0,
                discount: 0,
                discount_bp: None,
                amount: i.amount,
            })
            .collect();
        let mut t = item_table(cols, &items, false);
        b.append(&mut t);
    }
    if !r.cancelled.is_empty() {
        b.push(Block::Rule { ch: '-' });
        b.push(text(
            format!("Cancelled bills ({})", r.cancelled.len()),
            Align::Left,
            true,
            false,
        ));
        for c in &r.cancelled {
            b.push(row(c.number.clone(), money::format(c.total)));
            b.push(text(format!("  {}", c.reason), Align::Left, false, false));
        }
    }
    b.push(Block::Rule { ch: '-' });
    b.push(text(
        format!("Printed {}", chrono::Local::now().format("%d-%m-%Y %H:%M")),
        Align::Center,
        false,
        false,
    ));
    Receipt {
        columns: cols,
        paper_width_mm: s.printing.paper_width_mm,
        blocks: b,
    }
}

/// Day-closing (Z) report: the whole day's sales and the cash drawer.
pub fn day_close(s: &Settings, d: &DaySummary) -> Receipt {
    let cols = s.printing.columns();
    let r = &d.sales;
    let mut b = Vec::new();
    practice_banner(s, &mut b);
    if !s.business.name.trim().is_empty() {
        b.push(text(s.business.name.trim(), Align::Center, true, false));
    }
    b.push(text("DAY CLOSING", Align::Center, true, true));
    let day = chrono::NaiveDate::parse_from_str(&d.day, "%Y-%m-%d")
        .map(|x| x.format("%a %d-%m-%Y").to_string())
        .unwrap_or_else(|_| d.day.clone());
    b.push(text(day, Align::Center, true, false));
    b.push(text(
        format!("{} to {}", display_time(&d.from), display_time(&d.to)),
        Align::Center,
        false,
        false,
    ));
    if d.closed.is_none() {
        b.push(text("(DAY NOT CLOSED YET)", Align::Center, false, false));
    }
    b.push(Block::Rule { ch: '=' });
    b.push(Block::Row {
        left: "TOTAL SALES".into(),
        right: format!("₹ {}", money::format(r.net_after_credit_notes)),
        bold: true,
        tall: true,
    });
    b.push(Block::Rule { ch: '=' });
    b.push(row("Bills", r.bills.to_string()));
    if !r.first_bill.is_empty() {
        b.push(row("Bill numbers", format!("{} to", r.first_bill)));
        b.push(row("", r.last_bill.clone()));
    }
    if r.guests > 0 {
        b.push(row("Guests", r.guests.to_string()));
    }
    if r.bills > 0 {
        b.push(row("Average bill", money::format(r.total / r.bills)));
    }
    b.push(Block::Rule { ch: '-' });
    b.push(row("Item total", money::format(r.subtotal)));
    let disc = r.item_discount + r.discount;
    if disc != 0 {
        b.push(row("Discounts", format!("-{}", money::format(disc))));
    }
    if r.service_charge != 0 {
        b.push(row("Service charge", money::format(r.service_charge)));
    }
    if r.cgst + r.sgst != 0 {
        b.push(row("Taxable value", money::format(r.taxable)));
        b.push(row("CGST", money::format(r.cgst)));
        b.push(row("SGST", money::format(r.sgst)));
    }
    if r.round_off != 0 {
        b.push(row("Round off", money::format(r.round_off)));
    }
    b.push(Block::Row {
        left: "Net sales".into(),
        right: money::format(r.total),
        bold: true,
        tall: false,
    });
    if r.credit_notes > 0 {
        b.push(row(
            format!("Credit notes ({})", r.credit_notes),
            format!("-{}", money::format(r.credit_note_total)),
        ));
        b.push(Block::Row {
            left: "After credit notes".into(),
            right: money::format(r.net_after_credit_notes),
            bold: true,
            tall: false,
        });
    }
    b.push(Block::Rule { ch: '-' });
    b.push(text("Where it came from", Align::Left, true, false));
    if r.dine_in_bills > 0 {
        b.push(row(
            format!("Dine-in ({})", r.dine_in_bills),
            money::format(r.dine_in_total),
        ));
    }
    if r.takeaway_bills > 0 {
        b.push(row(
            format!("Takeaway ({})", r.takeaway_bills),
            money::format(r.takeaway_total),
        ));
    }
    for o in &r.by_source {
        b.push(row(
            format!("{} ({})", o.source, o.bills),
            money::format(o.amount),
        ));
        if o.commission > 0 {
            b.push(row(
                "  less commission (est.)",
                format!("-{}", money::format(o.commission)),
            ));
        }
    }
    b.push(Block::Rule { ch: '-' });
    b.push(text("How it was paid", Align::Left, true, false));
    for m in &r.by_mode {
        b.push(row(
            format!("{} ({})", mode_label(&m.mode.to_lowercase()), m.bills),
            money::format(m.amount),
        ));
    }
    if r.unpaid_bills > 0 {
        b.push(row(
            format!("NOT PAID ({})", r.unpaid_bills),
            money::format(r.unpaid_amount),
        ));
    }
    if r.split_payments > 0 {
        b.push(text(
            format!(
                "({} bill{} paid in parts)",
                r.split_payments,
                if r.split_payments == 1 { "" } else { "s" }
            ),
            Align::Left,
            false,
            false,
        ));
    }
    if s.features.cash_drawer {
        b.push(Block::Rule { ch: '-' });
        b.push(text("Cash drawer", Align::Left, true, false));
        b.push(row("Opening cash", money::format(d.opening_cash)));
        b.push(row("+ Cash sales", money::format(d.cash_sales)));
        if d.cash_in != 0 {
            b.push(row("+ Money in", money::format(d.cash_in)));
        }
        if d.cash_out != 0 {
            b.push(row("- Money out", money::format(d.cash_out)));
        }
        if d.cash_refunds != 0 {
            b.push(row("- Cash refunds", money::format(d.cash_refunds)));
        }
        b.push(Block::Row {
            left: "Should be in drawer".into(),
            right: money::format(d.expected_cash),
            bold: true,
            tall: false,
        });
        for m in &d.moves {
            b.push(text(
                format!(
                    "  {} {} {}",
                    if m.kind == "in" { "In " } else { "Out" },
                    money::format(m.amount),
                    m.reason
                ),
                Align::Left,
                false,
                false,
            ));
        }
        if let Some(c) = &d.closed {
            b.push(row("Counted", money::format(c.counted_cash)));
            let diff = c.counted_cash - c.expected_cash;
            let label = if diff == 0 {
                "Difference".to_string()
            } else if diff > 0 {
                "EXTRA".to_string()
            } else {
                "SHORT".to_string()
            };
            b.push(Block::Row {
                left: label,
                right: money::format(diff),
                bold: true,
                tall: false,
            });
        }
    }
    if !r.by_hour.is_empty() {
        b.push(Block::Rule { ch: '-' });
        b.push(text("Hour by hour", Align::Left, true, false));
        for h in &r.by_hour {
            b.push(row(
                format!("{:02}:00-{:02}:00 ({})", h.hour, (h.hour + 1) % 24, h.bills),
                money::format(h.amount),
            ));
        }
    }
    if !r.items.is_empty() {
        b.push(Block::Rule { ch: '-' });
        b.push(text("Items sold", Align::Left, true, false));
        let items: Vec<ItemRow> = r
            .items
            .iter()
            .map(|i| ItemRow {
                name: i.name.clone(),
                qty: i.qty,
                rate: 0,
                discount: 0,
                discount_bp: None,
                amount: i.amount,
            })
            .collect();
        b.append(&mut item_table(cols, &items, false));
    }
    if !r.addons.is_empty() {
        b.push(text("Extras", Align::Left, true, false));
        for x in &r.addons {
            b.push(row(
                format!("{} x {}", x.qty, x.name),
                money::format(x.amount),
            ));
        }
    }
    if !r.cancelled.is_empty() {
        b.push(Block::Rule { ch: '-' });
        b.push(text(
            format!("Cancelled bills ({})", r.cancelled.len()),
            Align::Left,
            true,
            false,
        ));
        for c in &r.cancelled {
            b.push(row(c.number.clone(), money::format(c.total)));
            b.push(text(format!("  {}", c.reason), Align::Left, false, false));
        }
    }
    if d.open_orders > 0 {
        b.push(Block::Rule { ch: '*' });
        b.push(text(
            format!(
                "{} ORDERS STILL OPEN ({}), NOT IN THESE SALES",
                d.open_orders,
                money::format(d.open_amount)
            ),
            Align::Center,
            true,
            false,
        ));
        b.push(Block::Rule { ch: '*' });
    }
    b.push(Block::Rule { ch: '-' });
    if let Some(c) = &d.closed {
        b.push(text(
            format!(
                "Closed {} by {}",
                display_time(&c.at),
                c.by.clone().unwrap_or_default()
            ),
            Align::Left,
            false,
            false,
        ));
        if !c.note.is_empty() {
            b.push(text(format!("Note: {}", c.note), Align::Left, false, false));
        }
    }
    b.push(text(
        format!("Printed {}", chrono::Local::now().format("%d-%m-%Y %H:%M")),
        Align::Left,
        false,
        false,
    ));
    b.push(Block::Blank);
    b.push(Block::Blank);
    b.push(row("Signature", "______________"));
    practice_banner(s, &mut b);
    Receipt {
        columns: cols,
        paper_width_mm: s.printing.paper_width_mm,
        blocks: b,
    }
}

/// Render a receipt to plain text lines (used by ESC/POS and PDF, and for tests).
/// Returns (line, bold, big, tall) for text-ish blocks and the QR data separately.
pub enum Rendered {
    Line {
        text: String,
        bold: bool,
        big: bool,
        tall: bool,
        align: Align,
    },
    Qr(String),
    Blank,
    /// Small-font line, centred.
    Small(String),
}

/// Small print size in points. 6 pt is the thermal printer's own small
/// font (font B, 17 dots tall at 203 dpi): still sharp, but much smaller.
pub const SMALL_PT: f64 = 6.0;

/// The part of the paper the printer can print on, in mm.
pub fn printable_mm(paper_width_mm: u32) -> f64 {
    let w = paper_width_mm.clamp(40, 120);
    (if w <= 60 { w - 10 } else { w - 8 }) as f64
}

/// Characters of small print per line (6 pt Courier is 1.27 mm a character):
/// 37 on 58 mm paper, 56 on 80 mm paper.
pub fn small_columns(paper_width_mm: u32) -> usize {
    (printable_mm(paper_width_mm) / (SMALL_PT * 25.4 / 72.0 * 0.6)).floor() as usize
}

/// Width of the UPI QR on paper: about 2.5 cm, enough for any phone to scan
/// from a bill held in the hand.
pub const QR_MM: f64 = 25.0;

pub fn render_lines(r: &Receipt) -> Vec<Rendered> {
    let cols = r.columns;
    let mut out = Vec::new();
    for b in &r.blocks {
        match b {
            Block::Text {
                text,
                align,
                bold,
                big,
            } => {
                let w = if *big { cols / 2 } else { cols };
                for l in wrap(text, w) {
                    out.push(Rendered::Line {
                        text: l,
                        bold: *bold,
                        big: *big,
                        tall: false,
                        align: *align,
                    });
                }
            }
            Block::Row {
                left,
                right,
                bold,
                tall,
            } => {
                let rw = right.chars().count();
                let lw = cols.saturating_sub(rw + 1).max(1);
                let lines = wrap(left, lw);
                let last = lines.len() - 1;
                for (i, l) in lines.into_iter().enumerate() {
                    let t = if i == last {
                        format!("{}{}", pad_right(&l, cols.saturating_sub(rw)), right)
                    } else {
                        l
                    };
                    out.push(Rendered::Line {
                        text: t,
                        bold: *bold,
                        big: false,
                        tall: *tall,
                        align: Align::Left,
                    });
                }
            }
            Block::Pre { text, bold } => out.push(Rendered::Line {
                text: text.chars().take(cols).collect(),
                bold: *bold,
                big: false,
                tall: false,
                align: Align::Left,
            }),
            Block::Rule { ch } => out.push(Rendered::Line {
                text: ch.to_string().repeat(cols),
                bold: false,
                big: false,
                tall: false,
                align: Align::Left,
            }),
            Block::Qr { data } => out.push(Rendered::Qr(data.clone())),
            Block::Blank => out.push(Rendered::Blank),
            Block::Small { text } => {
                for l in wrap(text, small_columns(r.paper_width_mm)) {
                    out.push(Rendered::Small(l));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapping() {
        assert_eq!(
            wrap("Paneer Butter Masala Full", 10),
            vec!["Paneer", "Butter", "Masala", "Full"]
        );
        assert_eq!(
            wrap("Supercalifragilistic", 8),
            vec!["Supercal", "ifragili", "stic"]
        );
        assert_eq!(wrap("", 8), vec![""]);
    }
}
