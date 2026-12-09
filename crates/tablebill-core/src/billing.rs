//! Bill maths. Pure functions, no database — easy to test and to reuse.
//!
//! Order of calculation (prices exclusive of GST):
//!   subtotal (qty × rate of every line)
//!   − item discounts (each line: % or ₹)
//!   − bill discount (% or ₹, on what is left) = net
//!   service charge = net × SC%
//!   taxable value = net + service charge   (service charge is taxable)
//!   CGST = SGST = taxable × GST% ÷ 2
//!   total = taxable + CGST + SGST, then optional round-off to the rupee.
//!
//! When menu prices *include* GST, the GST is taken out of the net amount
//! first, then service charge and tax are worked out on the pre-tax value.

use serde::{Deserialize, Serialize};

use crate::money::{self, BasisPoints, Paise};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Discount {
    #[default]
    None,
    /// Percentage in basis points (1000 = 10%).
    Percent(BasisPoints),
    /// Flat amount in paise.
    Amount(Paise),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Charges {
    pub discount: Discount,
    /// Service charge in basis points, or None when not applied.
    pub service_charge_bp: Option<BasisPoints>,
    /// GST rate in basis points, or None when GST is off.
    pub gst_rate_bp: Option<BasisPoints>,
    pub prices_include_gst: bool,
    pub round_off: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Totals {
    pub subtotal: Paise,
    /// Sum of all per-item discounts.
    pub item_discount: Paise,
    /// Bill-level discount.
    pub discount: Paise,
    pub service_charge: Paise,
    pub taxable: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub round_off: Paise,
    pub total: Paise,
}

impl Discount {
    /// The discount in paise on `amount` (never more than the amount).
    pub fn on(&self, amount: Paise) -> Paise {
        match *self {
            Discount::None => 0,
            Discount::Percent(bp) => money::percent_of(amount, bp.clamp(0, 10_000)).min(amount),
            Discount::Amount(a) => a.clamp(0, amount.max(0)),
        }
    }
    pub fn is_none(&self) -> bool {
        match *self {
            Discount::None => true,
            Discount::Percent(bp) => bp == 0,
            Discount::Amount(a) => a == 0,
        }
    }
    pub fn validate(&self) -> crate::Result<()> {
        match *self {
            Discount::Percent(bp) if !(0..=10_000).contains(&bp) => Err(crate::Error::invalid(
                "Discount must be between 0% and 100%",
            )),
            Discount::Amount(a) if a < 0 => {
                Err(crate::Error::invalid("Discount cannot be negative"))
            }
            _ => Ok(()),
        }
    }
}

/// Effective percentage of a discount, in basis points (for showing ₹ discounts as % too).
pub fn effective_bp(discount: Paise, on: Paise) -> BasisPoints {
    if on <= 0 {
        0
    } else {
        ((discount as i128 * 10_000 + on as i128 / 2) / on as i128) as BasisPoints
    }
}

/// Label for the bill-level discount line, showing both % and ₹:
/// "Discount 10%" or "Discount ₹50 (5.21%)".
pub fn discount_label(d: Discount, amount: Paise, on: Paise) -> String {
    match d {
        Discount::None => String::new(),
        Discount::Percent(bp) => format!("Discount {}%", money::bp_label(bp)),
        Discount::Amount(_) => format!(
            "Discount ₹{} ({}%)",
            money::format(amount).trim_end_matches(".00"),
            money::bp_label(effective_bp(amount, on))
        ),
    }
}

/// One line going into a bill: qty × rate, and the discount on that line.
#[derive(Debug, Clone, Copy)]
pub struct LineAmount {
    pub gross: Paise,
    pub discount: Paise,
}

/// Work out every figure on a bill from its lines and the charges.
pub fn compute(lines: &[LineAmount], c: &Charges) -> Totals {
    let subtotal: Paise = lines.iter().map(|l| l.gross).sum();
    let item_discount: Paise = lines
        .iter()
        .map(|l| l.discount.clamp(0, l.gross.max(0)))
        .sum();
    let after_items = subtotal - item_discount;
    let discount = c.discount.on(after_items);
    let net = after_items - discount;
    let rate = c.gst_rate_bp.unwrap_or(0);

    // Pre-tax value of the food.
    let base = if rate > 0 && c.prices_include_gst {
        // net = base × (1 + rate) → base = net ÷ (1 + rate)
        let num = net as i128 * 10_000;
        let den = (10_000 + rate) as i128;
        ((num + den / 2) / den) as Paise
    } else {
        net
    };

    let service_charge = c
        .service_charge_bp
        .map(|bp| money::percent_of(base, bp))
        .unwrap_or(0);
    let taxable = base + service_charge;

    let (cgst, sgst) = if rate > 0 {
        let tax = if c.prices_include_gst {
            // Tax on the food is what's left inside the inclusive price,
            // plus tax on the service charge.
            (net - base) + money::percent_of(service_charge, rate)
        } else {
            money::percent_of(taxable, rate)
        };
        let half = tax / 2;
        (tax - half, half)
    } else {
        (0, 0)
    };

    let gross = taxable + cgst + sgst;
    let total = if c.round_off {
        money::round_to_rupee(gross)
    } else {
        gross
    };
    Totals {
        subtotal,
        item_discount,
        discount,
        service_charge,
        taxable,
        cgst,
        sgst,
        round_off: total - gross,
        total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(v: &[Paise]) -> Vec<LineAmount> {
        v.iter()
            .map(|g| LineAmount {
                gross: *g,
                discount: 0,
            })
            .collect()
    }

    #[test]
    fn plain_bill() {
        let t = compute(
            &l(&[12_000, 8_050]),
            &Charges {
                round_off: true,
                ..Default::default()
            },
        );
        assert_eq!(t.subtotal, 20_050);
        assert_eq!(t.total, 20_100);
        assert_eq!(t.round_off, 50);
    }

    #[test]
    fn gst_exclusive_with_service_charge_and_discount() {
        let c = Charges {
            discount: Discount::Percent(1_000),
            service_charge_bp: Some(500),
            gst_rate_bp: Some(500),
            prices_include_gst: false,
            round_off: false,
        };
        let t = compute(&l(&[100_000]), &c); // ₹1000
        assert_eq!(t.discount, 10_000); // ₹100
        assert_eq!(t.service_charge, 4_500); // 5% of 900
        assert_eq!(t.taxable, 94_500);
        assert_eq!(t.cgst + t.sgst, 4_725); // 5% of 945
        assert_eq!(t.cgst, 2_363);
        assert_eq!(t.sgst, 2_362);
        assert_eq!(t.total, 99_225);
    }

    #[test]
    fn gst_inclusive() {
        let c = Charges {
            gst_rate_bp: Some(500),
            prices_include_gst: true,
            ..Default::default()
        };
        let t = compute(&l(&[10_500]), &c); // ₹105 including 5% GST
        assert_eq!(t.taxable, 10_000);
        assert_eq!(t.cgst + t.sgst, 500);
        assert_eq!(t.total, 10_500);
    }

    #[test]
    fn flat_discount_never_exceeds_subtotal() {
        let t = compute(
            &l(&[5_000]),
            &Charges {
                discount: Discount::Amount(9_000),
                ..Default::default()
            },
        );
        assert_eq!(t.discount, 5_000);
        assert_eq!(t.total, 0);
    }

    #[test]
    fn item_and_bill_discounts() {
        // ₹240 with 10% item discount + ₹100 with ₹20 off, then ₹50 off the bill, GST 5%.
        let lines = [
            LineAmount {
                gross: 24_000,
                discount: Discount::Percent(1_000).on(24_000),
            },
            LineAmount {
                gross: 10_000,
                discount: Discount::Amount(2_000).on(10_000),
            },
        ];
        let c = Charges {
            discount: Discount::Amount(5_000),
            gst_rate_bp: Some(500),
            ..Default::default()
        };
        let t = compute(&lines, &c);
        assert_eq!(t.subtotal, 34_000);
        assert_eq!(t.item_discount, 4_400);
        assert_eq!(t.discount, 5_000);
        assert_eq!(t.taxable, 24_600);
        assert_eq!(t.cgst + t.sgst, 1_230);
        assert_eq!(t.total, 25_830);
        assert_eq!(
            discount_label(c.discount, 5_000, 29_600),
            "Discount ₹50 (16.89%)"
        );
        assert_eq!(effective_bp(5_000, 29_600), 1_689);
    }
}
