//! UPI payment links and QR codes.
//!
//! A shop's printed UPI QR is a fixed `upi://pay?pa=...` link. TableBill
//! reads the UPI ID out of it once, then makes a fresh QR for every bill
//! with the amount and the bill number already filled in.

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use qrcode::{EcLevel, QrCode};

use crate::money::{self, Paise};

const QUERY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'@');

pub fn is_valid_vpa(vpa: &str) -> bool {
    let vpa = vpa.trim();
    let mut parts = vpa.split('@');
    let (Some(user), Some(handle), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
    };
    ok(user) && ok(handle) && vpa.len() <= 255
}

/// Pull the UPI ID and payee name out of a scanned `upi://pay?...` link.
pub fn parse_upi_link(link: &str) -> Option<(String, String)> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    if !lower.starts_with("upi://pay") {
        return None;
    }
    let query = link.split_once('?')?.1;
    let mut vpa = None;
    let mut name = String::new();
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = percent_encoding::percent_decode_str(&v.replace('+', " "))
            .decode_utf8_lossy()
            .to_string();
        match k.to_ascii_lowercase().as_str() {
            "pa" => vpa = Some(v),
            "pn" => name = v,
            _ => {}
        }
    }
    let vpa = vpa?;
    is_valid_vpa(&vpa).then_some((vpa, name))
}

/// Characters allowed in the transaction reference.
pub fn reference_from_bill_number(number: &str) -> String {
    number
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Build the `upi://pay` link for one bill.
///
/// * **Personal UPI ID** (`merchant = false`): only `pa`, `pn`, `am`, `cu`
///   and `tn` (the bill number goes in the note). Adding a transaction
///   reference or merchant code to a personal ID makes many payment apps
///   treat it as a suspicious merchant payment and decline it.
/// * **Business / merchant UPI ID** (`merchant = true`): also sends `tr`
///   (bill number, for matching payments in the bank statement) and `mc`.
pub fn payment_link(
    vpa: &str,
    payee_name: &str,
    amount: Paise,
    bill_number: &str,
    mcc: &str,
    merchant: bool,
) -> String {
    let mut s = format!(
        "upi://pay?pa={}&pn={}&am={}&cu=INR&tn={}",
        utf8_percent_encode(vpa.trim(), QUERY),
        utf8_percent_encode(payee_name.trim(), QUERY),
        money::plain(amount),
        utf8_percent_encode(&format!("Bill {bill_number}"), QUERY),
    );
    if merchant {
        s.push_str(&format!(
            "&tr={}",
            utf8_percent_encode(&reference_from_bill_number(bill_number), QUERY)
        ));
        if !mcc.trim().is_empty() && mcc.trim().chars().all(|c| c.is_ascii_digit()) {
            s.push_str(&format!("&mc={}", mcc.trim()));
        }
    }
    s
}

/// QR modules as rows of booleans (true = dark), without the quiet zone.
pub fn qr_matrix(data: &str) -> crate::Result<Vec<Vec<bool>>> {
    let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M)
        .map_err(|e| crate::Error::Other(format!("QR code: {e}")))?;
    let w = code.width();
    let colors = code.to_colors();
    Ok((0..w)
        .map(|y| {
            (0..w)
                .map(|x| colors[y * w + x] == qrcode::Color::Dark)
                .collect()
        })
        .collect())
}

/// A small SVG of the QR, for the screen.
pub fn qr_svg(data: &str) -> crate::Result<String> {
    let m = qr_matrix(data)?;
    let n = m.len() + 8;
    let mut path = String::new();
    for (y, row) in m.iter().enumerate() {
        for (x, dark) in row.iter().enumerate() {
            if *dark {
                path.push_str(&format!("M{} {}h1v1h-1z", x + 4, y + 4));
            }
        }
    }
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n} {n}" shape-rendering="crispEdges"><rect width="{n}" height="{n}" fill="#fff"/><path d="{path}" fill="#000"/></svg>"##
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vpa() {
        assert!(is_valid_vpa("demo.cafe-1@tablebill"));
        assert!(!is_valid_vpa("mycafe"));
        assert!(!is_valid_vpa("a@b@c"));
        assert!(!is_valid_vpa("a b@tablebill"));
    }
    #[test]
    fn parse_scanned() {
        let (v, n) = parse_upi_link("upi://pay?pa=demo@tablebill&pn=Chai%20Point&cu=INR").unwrap();
        assert_eq!(v, "demo@tablebill");
        assert_eq!(n, "Chai Point");
        assert!(parse_upi_link("https://example.com").is_none());
    }
    #[test]
    fn link() {
        // Personal ID: no transaction reference, no merchant code.
        let l = payment_link(
            "demo@tablebill",
            "Chai Point",
            25_050,
            "26-27/0042",
            "5812",
            false,
        );
        assert_eq!(
            l,
            "upi://pay?pa=demo@tablebill&pn=Chai%20Point&am=250.50&cu=INR&tn=Bill%2026-27%2F0042"
        );
        // Business ID: adds the bill number as reference and the merchant code.
        let m = payment_link(
            "demo@tablebill",
            "Chai Point",
            25_050,
            "26-27/0042",
            "5812",
            true,
        );
        assert_eq!(m, format!("{l}&tr=26270042&mc=5812"));
        assert!(qr_matrix(&l).unwrap().len() >= 21);
    }
}
