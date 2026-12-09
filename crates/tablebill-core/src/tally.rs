//! Export to Tally (TallyPrime / Tally.ERP 9) as accounting vouchers.
//!
//! * One **Sales** voucher per bill, or one per day per payment mode.
//! * **Credit notes** as Credit Note vouchers.
//! * Either written to an XML file (Tally: Import → Transactions) or sent
//!   straight to Tally's XML server (port 9000 by default).
//!
//! Tally signs: a debit is a negative AMOUNT with ISDEEMEDPOSITIVE = Yes;
//! a credit is a positive AMOUNT with ISDEEMEDPOSITIVE = No. Every voucher
//! built here balances to zero (checked in tests).

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Serialize;

use crate::model::{Bill, BillStatus, CreditNote};
use crate::money::{self, Paise};
use crate::settings::Tally;
use crate::{Error, Result};

#[derive(Debug, Clone, Serialize)]
pub struct Export {
    pub xml: String,
    pub vouchers: usize,
    pub bill_ids: Vec<i64>,
    pub credit_note_ids: Vec<i64>,
    /// Ledger names the vouchers use (must exist in Tally).
    pub ledgers: Vec<String>,
    /// Bills left out and why (e.g. not paid yet).
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ImportResult {
    pub created: i64,
    pub altered: i64,
    pub errors: i64,
    pub messages: Vec<String>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn tally_date(rfc3339: &str) -> String {
    rfc3339.get(..10).unwrap_or("").replace('-', "")
}

/// One ledger line. `amount` > 0 = credit, < 0 = debit.
struct Entry {
    ledger: String,
    amount: Paise,
}

struct Voucher {
    vch_type: String,
    remote_id: String,
    date: String,
    number: String,
    party: String,
    narration: String,
    cancelled: bool,
    entries: Vec<Entry>,
}

impl Voucher {
    fn xml(&self) -> String {
        let mut x = format!(
            "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER REMOTEID=\"{}\" VCHTYPE=\"{}\" ACTION=\"Create\" OBJVIEW=\"Accounting Voucher View\">\
<DATE>{}</DATE><VOUCHERTYPENAME>{}</VOUCHERTYPENAME><VOUCHERNUMBER>{}</VOUCHERNUMBER><REFERENCE>{}</REFERENCE>\
<PARTYLEDGERNAME>{}</PARTYLEDGERNAME><NARRATION>{}</NARRATION><PERSISTEDVIEW>Accounting Voucher View</PERSISTEDVIEW>",
            esc(&self.remote_id),
            esc(&self.vch_type),
            self.date,
            esc(&self.vch_type),
            esc(&self.number),
            esc(&self.number),
            esc(&self.party),
            esc(&self.narration),
        );
        if self.cancelled {
            x.push_str("<ISCANCELLED>Yes</ISCANCELLED>");
        }
        for e in &self.entries {
            let debit = e.amount < 0;
            x.push_str(&format!(
                "<ALLLEDGERENTRIES.LIST><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>{}</ISDEEMEDPOSITIVE>\
<ISPARTYLEDGER>{}</ISPARTYLEDGER><AMOUNT>{}</AMOUNT></ALLLEDGERENTRIES.LIST>",
                esc(&e.ledger),
                if debit { "Yes" } else { "No" },
                if e.ledger == self.party { "Yes" } else { "No" },
                money::plain(e.amount),
            ));
        }
        x.push_str("</VOUCHER></TALLYMESSAGE>");
        x
    }
}

/// Amounts of one sale (a bill, or a day's bills added together).
#[derive(Default, Clone, Copy)]
struct Sums {
    subtotal: Paise,
    discount: Paise,
    service_charge: Paise,
    taxable: Paise,
    cgst: Paise,
    sgst: Paise,
    round_off: Paise,
    total: Paise,
}
impl Sums {
    fn add(&mut self, b: &Bill) {
        self.subtotal += b.subtotal;
        self.discount += b.item_discount + b.discount;
        self.service_charge += b.service_charge;
        self.taxable += b.taxable;
        self.cgst += b.cgst;
        self.sgst += b.sgst;
        self.round_off += b.round_off;
        self.total += b.total;
    }
}

impl Sums {
    /// This sum's share for `part` of `whole` (for a bill paid in parts).
    /// Round-off absorbs the paise so the share still balances.
    fn share(&self, part: Paise, whole: Paise) -> Sums {
        if whole == 0 {
            return *self;
        }
        let f = |v: Paise| ((v as i128 * part as i128) / whole as i128) as Paise;
        let mut s = Sums {
            subtotal: f(self.subtotal),
            discount: f(self.discount),
            service_charge: f(self.service_charge),
            taxable: f(self.taxable),
            cgst: f(self.cgst),
            sgst: f(self.sgst),
            round_off: 0,
            total: part,
        };
        s.round_off = s.total - s.taxable - s.cgst - s.sgst;
        s
    }
    fn minus(&self, o: &Sums) -> Sums {
        Sums {
            subtotal: self.subtotal - o.subtotal,
            discount: self.discount - o.discount,
            service_charge: self.service_charge - o.service_charge,
            taxable: self.taxable - o.taxable,
            cgst: self.cgst - o.cgst,
            sgst: self.sgst - o.sgst,
            round_off: self.round_off - o.round_off,
            total: self.total - o.total,
        }
    }
}

/// Who owes / paid for a bill: one ledger per payment mode (several for a
/// split payment), or the unpaid ledger. Empty = nothing to post.
fn parties_for(cfg: &Tally, b: &Bill) -> Vec<(String, Paise)> {
    let l = &cfg.ledgers;
    match b.status {
        BillStatus::Paid => {
            let mut out: Vec<(String, Paise)> = Vec::new();
            for p in &b.payments {
                let ledger = l.for_mode(&p.mode).to_string();
                match out.iter_mut().find(|(n, _)| *n == ledger) {
                    Some(e) => e.1 += p.amount,
                    None => out.push((ledger, p.amount)),
                }
            }
            if out.is_empty() {
                out.push((
                    l.for_mode(b.payment_mode.as_deref().unwrap_or("other"))
                        .to_string(),
                    b.total,
                ));
            }
            out
        }
        BillStatus::Unpaid if cfg.include_unpaid => vec![(l.unpaid.clone(), b.total)],
        _ => vec![],
    }
}

/// A bill's amounts shared out over its payment parts (last part takes the remainder).
fn split_sums(b: &Bill, parties: &[(String, Paise)]) -> Vec<(String, Sums)> {
    let mut whole = Sums::default();
    whole.add(b);
    let mut left = whole;
    let mut out = Vec::new();
    for (i, (ledger, amount)) in parties.iter().enumerate() {
        let s = if i + 1 == parties.len() {
            left
        } else {
            whole.share(*amount, whole.total)
        };
        left = left.minus(&s);
        out.push((ledger.clone(), s));
    }
    out
}

/// Sales voucher lines. Sales is the value before discount and tax, so the
/// voucher always balances: party = sales − discount + service + taxes ± round-off.
fn sale_entries(cfg: &Tally, party: &str, s: &Sums) -> Vec<Entry> {
    sale_entries_multi(cfg, &[(party.to_string(), s.total)], s)
}

/// Like `sale_entries`, with several paying ledgers (split payment).
fn sale_entries_multi(cfg: &Tally, parties: &[(String, Paise)], s: &Sums) -> Vec<Entry> {
    let l = &cfg.ledgers;
    let use_disc = !l.discount.trim().is_empty() && s.discount != 0;
    let sales = s.taxable - s.service_charge + if use_disc { s.discount } else { 0 };
    let mut e: Vec<Entry> = parties
        .iter()
        .map(|(p, amt)| Entry {
            ledger: p.clone(),
            amount: -amt,
        })
        .collect();
    e.push(Entry {
        ledger: l.sales.clone(),
        amount: sales,
    });
    if use_disc {
        e.push(Entry {
            ledger: l.discount.clone(),
            amount: -s.discount,
        });
    }
    for (ledger, amount) in [
        (&l.service_charge, s.service_charge),
        (&l.cgst, s.cgst),
        (&l.sgst, s.sgst),
        (&l.round_off, s.round_off),
    ] {
        if amount != 0 {
            e.push(Entry {
                ledger: ledger.clone(),
                amount,
            });
        }
    }
    e
}

fn envelope(company: &str, body: &str) -> String {
    let company = if company.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<STATICVARIABLES><SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY></STATICVARIABLES>",
            esc(company.trim())
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER>\
<BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>Vouchers</REPORTNAME>{company}</REQUESTDESC><REQUESTDATA>{body}</REQUESTDATA>\
</IMPORTDATA></BODY></ENVELOPE>\n"
    )
}

/// Build the Tally XML for these bills and credit notes.
/// `bills` should be the latest copy of each bill (old revised copies are never sent).
/// One day's totals, the bill numbers in it, and their ids.
type DayGroup = (Sums, Vec<String>, Vec<i64>);

pub fn build(
    cfg: &Tally,
    business: &str,
    bills: &[Bill],
    credit_notes: &[CreditNote],
) -> Result<Export> {
    let l = &cfg.ledgers;
    for (name, v) in [
        ("Sales", &l.sales),
        ("Cash", &l.cash),
        ("UPI", &l.upi),
        ("Card", &l.card),
    ] {
        if v.trim().is_empty() {
            return Err(Error::invalid(format!(
                "Set the Tally ledger for {name} in Settings → Accounting"
            )));
        }
    }
    let mut vouchers = Vec::new();
    let mut bill_ids = Vec::new();
    let mut skipped = Vec::new();

    if cfg.voucher_mode == "daily" {
        // date → party → (sums, bill numbers, ids)
        let mut days: BTreeMap<(String, String), DayGroup> = BTreeMap::new();
        for b in bills.iter().filter(|b| b.superseded_by.is_none()) {
            if b.status == BillStatus::Cancelled {
                bill_ids.push(b.id); // nothing to post; mark as handled
                continue;
            }
            let parties = parties_for(cfg, b);
            if parties.is_empty() {
                skipped.push(format!("{} (not paid yet)", b.display_number()));
                continue;
            }
            for (party, sums) in split_sums(b, &parties) {
                let e = days.entry((tally_date(&b.created_at), party)).or_default();
                let t = &mut e.0;
                t.subtotal += sums.subtotal;
                t.discount += sums.discount;
                t.service_charge += sums.service_charge;
                t.taxable += sums.taxable;
                t.cgst += sums.cgst;
                t.sgst += sums.sgst;
                t.round_off += sums.round_off;
                t.total += sums.total;
                e.1.push(b.display_number());
                e.2.push(b.id);
            }
        }
        for ((date, party), (sums, numbers, ids)) in days {
            let mode = party
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>();
            vouchers.push(Voucher {
                vch_type: cfg.sales_voucher_type.clone(),
                remote_id: format!("TableBill-{business}-{date}-{mode}"),
                date: date.clone(),
                number: format!("TB-{date}-{mode}"),
                party: party.clone(),
                narration: format!(
                    "TableBill: {} bills ({} to {})",
                    numbers.len(),
                    numbers.first().cloned().unwrap_or_default(),
                    numbers.last().cloned().unwrap_or_default()
                ),
                cancelled: false,
                entries: sale_entries(cfg, &party, &sums),
            });
            bill_ids.extend(ids);
        }
        // A bill paid in parts appears under each mode: mark it once.
        bill_ids.sort_unstable();
        bill_ids.dedup();
    } else {
        for b in bills.iter().filter(|b| b.superseded_by.is_none()) {
            if b.status == BillStatus::Cancelled {
                if cfg.include_cancelled {
                    vouchers.push(Voucher {
                        vch_type: cfg.sales_voucher_type.clone(),
                        remote_id: format!("TableBill-{business}-bill-{}", b.root()),
                        date: tally_date(&b.created_at),
                        number: b.number.clone(),
                        party: l.cash.clone(),
                        narration: format!(
                            "Cancelled: {}",
                            b.cancel_reason.clone().unwrap_or_default()
                        ),
                        cancelled: true,
                        entries: vec![],
                    });
                }
                bill_ids.push(b.id);
                continue;
            }
            let parties = parties_for(cfg, b);
            if parties.is_empty() {
                skipped.push(format!("{} (not paid yet)", b.display_number()));
                continue;
            }
            let party = parties[0].0.clone();
            let mut sums = Sums::default();
            sums.add(b);
            let mut narration = format!(
                "TableBill bill {} · Table {}",
                b.display_number(),
                b.table_name
            );
            if let Some(r) = &b.payment_ref {
                narration.push_str(&format!(" · Ref {r}"));
            }
            if let Some(c) = &b.customer_name {
                narration.push_str(&format!(" · {c}"));
            }
            vouchers.push(Voucher {
                vch_type: cfg.sales_voucher_type.clone(),
                remote_id: format!("TableBill-{business}-bill-{}", b.root()),
                date: tally_date(&b.created_at),
                number: b.number.clone(),
                party: party.clone(),
                narration,
                cancelled: false,
                entries: sale_entries_multi(cfg, &parties, &sums),
            });
            bill_ids.push(b.id);
        }
    }

    let mut credit_note_ids = Vec::new();
    for cn in credit_notes {
        let party = l.for_mode(&cn.refund_mode).to_string();
        let mut entries = vec![Entry {
            ledger: party.clone(),
            amount: cn.total,
        }];
        entries.push(Entry {
            ledger: l.sales.clone(),
            amount: -cn.taxable,
        });
        for (ledger, amount) in [(&l.cgst, cn.cgst), (&l.sgst, cn.sgst)] {
            if amount != 0 {
                entries.push(Entry {
                    ledger: ledger.clone(),
                    amount: -amount,
                });
            }
        }
        vouchers.push(Voucher {
            vch_type: cfg.credit_note_voucher_type.clone(),
            remote_id: format!("TableBill-{business}-cn-{}", cn.id),
            date: tally_date(&cn.created_at),
            number: cn.number.clone(),
            party,
            narration: format!("Against bill {} — {}", cn.bill_number, cn.reason),
            cancelled: false,
            entries,
        });
        credit_note_ids.push(cn.id);
    }

    for v in &vouchers {
        let sum: Paise = v.entries.iter().map(|e| e.amount).sum();
        if sum != 0 {
            return Err(Error::Other(format!(
                "Voucher {} does not balance by {}",
                v.number,
                money::plain(sum)
            )));
        }
    }
    let mut ledgers: Vec<String> = vouchers
        .iter()
        .flat_map(|v| v.entries.iter().map(|e| e.ledger.clone()))
        .collect();
    ledgers.sort();
    ledgers.dedup();
    let body: String = vouchers.iter().map(|v| v.xml()).collect();
    Ok(Export {
        xml: envelope(&cfg.company, &body),
        vouchers: vouchers.len(),
        bill_ids,
        credit_note_ids,
        ledgers,
        skipped,
    })
}

// ---------------------------------------------------------------- talking to Tally

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout(Duration::from_secs(60))
        .build()
}

fn url(host: &str) -> Result<String> {
    let h = host
        .trim()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if h.is_empty() || h.contains(['/', ' ', '@']) {
        return Err(Error::invalid(
            "Tally address should look like 127.0.0.1:9000",
        ));
    }
    Ok(format!("http://{h}"))
}

fn post(host: &str, xml: &str) -> Result<String> {
    agent()
        .post(&url(host)?)
        .set("Content-Type", "text/xml; charset=utf-8")
        .send_string(xml)
        .map_err(|_| {
            Error::Other(
                "Could not reach Tally. Open TallyPrime with your company, and turn on F1 Help → Settings → Connectivity → \"TallyPrime acts as Server\" (port 9000)".into(),
            )
        })?
        .into_string()
        .map_err(|e| Error::Other(e.to_string()))
}

/// Pull the text of every <TAG>…</TAG> (simple, Tally's replies are flat).
fn all_tags(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        match after.find(&close) {
            Some(j) => {
                out.push(after[..j].trim().to_string());
                rest = &after[j + close.len()..];
            }
            None => break,
        }
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Every ledger name in the company open in Tally.
pub fn fetch_ledgers(host: &str, company: &str) -> Result<Vec<String>> {
    let company = if company.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<SVCURRENTCOMPANY>{}</SVCURRENTCOMPANY>",
            esc(company.trim())
        )
    };
    let req = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>TableBillLedgers</ID></HEADER>\
<BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>{company}</STATICVARIABLES>\
<TDL><TDLMESSAGE><COLLECTION NAME=\"TableBillLedgers\" ISMODIFY=\"No\"><TYPE>Ledger</TYPE><FETCH>Name</FETCH></COLLECTION></TDLMESSAGE></TDL>\
</DESC></BODY></ENVELOPE>"
    );
    Ok(parse_ledgers(&post(host, &req)?))
}

pub fn parse_ledgers(xml: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<LEDGER NAME=\"") {
        let after = &rest[i + 14..];
        if let Some(j) = after.find('"') {
            names.push(unescape(&after[..j]));
            rest = &after[j..];
        } else {
            break;
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Send vouchers to Tally and read its reply.
pub fn push(host: &str, xml: &str) -> Result<ImportResult> {
    Ok(parse_import(&post(host, xml)?))
}

pub fn parse_import(xml: &str) -> ImportResult {
    let num = |t: &str| {
        all_tags(xml, t)
            .first()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    ImportResult {
        created: num("CREATED"),
        altered: num("ALTERED"),
        errors: num("ERRORS"),
        messages: all_tags(xml, "LINEERROR")
            .into_iter()
            .map(|m| unescape(&m))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BillLine;

    pub(crate) fn bill(
        id: i64,
        total_parts: (Paise, Paise, Paise, Paise),
        status: BillStatus,
        mode: &str,
    ) -> Bill {
        let (subtotal, discount, sc, rate_bp) = total_parts;
        let net = subtotal - discount;
        let taxable = net + sc;
        let tax = crate::money::percent_of(taxable, rate_bp);
        let gross = taxable + tax;
        let total = crate::money::round_to_rupee(gross);
        Bill {
            payments: if status == BillStatus::Paid {
                vec![crate::model::PaymentPart {
                    mode: mode.into(),
                    amount: total,
                    reference: String::new(),
                }]
            } else {
                vec![]
            },
            source: String::new(),
            source_ref: String::new(),
            split_part: 0,
            gstin: String::new(),
            id,
            number: format!("26-27/{id:04}"),
            revision: 0,
            root_id: None,
            superseded_by: None,
            revise_reason: None,
            revised_at: None,
            exported_at: None,
            order_id: id,
            table_name: "T1".into(),
            order_kind: "dine_in".into(),
            created_at: "2026-12-08T21:00:00+05:30".into(),
            created_by: None,
            guests: None,
            lines: vec![BillLine {
                name: "X".into(),
                portion: String::new(),
                qty: 1,
                unit_price: subtotal,
                amount: subtotal,
                discount: 0,
                discount_bp: None,
                addons: vec![],
            }],
            subtotal,
            item_discount: 0,
            discount,
            discount_label: String::new(),
            service_charge: sc,
            service_charge_bp: 500,
            taxable,
            cgst: tax - tax / 2,
            sgst: tax / 2,
            gst_rate_bp: rate_bp,
            prices_include_gst: false,
            round_off: total - gross,
            total,
            status,
            payment_mode: Some(mode.into()),
            payment_ref: None,
            payment_provider: None,
            paid_at: None,
            cancel_reason: None,
            cancelled_at: None,
            print_count: 1,
            customer_name: None,
            customer_phone: None,
        }
    }

    #[test]
    fn per_bill_vouchers_balance() {
        let cfg = Tally::default();
        let bills = vec![
            bill(1, (90_000, 4_220, 0, 500), BillStatus::Paid, "cash"),
            bill(2, (54_000, 0, 2_700, 500), BillStatus::Paid, "upi"),
            bill(3, (10_000, 0, 0, 0), BillStatus::Unpaid, "cash"),
        ];
        let x = build(&cfg, "Chai Point", &bills, &[]).unwrap();
        assert_eq!(x.vouchers, 2);
        assert_eq!(x.skipped, vec!["26-27/0003 (not paid yet)"]);
        assert!(x.xml.contains("<VOUCHERNUMBER>26-27/0001</VOUCHERNUMBER>"));
        assert!(x.xml.contains("<LEDGERNAME>UPI Receipts</LEDGERNAME>"));
        assert!(x.ledgers.contains(&"Discount Allowed".to_string()));
    }

    #[test]
    fn daily_summary_and_credit_note() {
        let cfg = Tally {
            voucher_mode: "daily".into(),
            include_unpaid: true,
            ..Default::default()
        };
        let bills = vec![
            bill(1, (90_000, 4_220, 0, 500), BillStatus::Paid, "cash"),
            bill(2, (54_000, 0, 2_700, 500), BillStatus::Paid, "cash"),
            bill(3, (10_000, 0, 0, 500), BillStatus::Unpaid, "cash"),
        ];
        let cn = CreditNote {
            gstin: String::new(),
            id: 7,
            number: "CN/26-27/0001".into(),
            bill_id: 1,
            bill_number: "26-27/0001".into(),
            created_at: "2026-12-09T10:00:00+05:30".into(),
            created_by: None,
            reason: "Wrong charge".into(),
            taxable: 9_524,
            cgst: 238,
            sgst: 238,
            gst_rate_bp: 500,
            total: 10_000,
            refund_mode: "upi".into(),
            exported_at: None,
        };
        let x = build(&cfg, "Chai Point", &bills, &[cn]).unwrap();
        assert_eq!(x.vouchers, 3); // cash day, unpaid day, credit note
        assert_eq!(x.bill_ids.len(), 3);
        assert!(x
            .xml
            .contains("TableBill: 2 bills (26-27/0001 to 26-27/0002)"));
        assert!(x.xml.contains("VCHTYPE=\"Credit Note\""));
    }

    #[test]
    fn replies() {
        let r = parse_import("<RESPONSE><CREATED>3</CREATED><ALTERED>0</ALTERED><ERRORS>1</ERRORS><LINEERROR>Ledger &apos;Output CGST&apos; does not exist!</LINEERROR></RESPONSE>");
        assert_eq!((r.created, r.errors), (3, 1));
        assert_eq!(r.messages, vec!["Ledger 'Output CGST' does not exist!"]);
        let l = parse_ledgers("<ENVELOPE><LEDGER NAME=\"Cash\" RESERVEDNAME=\"\"></LEDGER><LEDGER NAME=\"Sales &amp; Co\"></LEDGER></ENVELOPE>");
        assert_eq!(l, vec!["Cash", "Sales & Co"]);
    }
}
