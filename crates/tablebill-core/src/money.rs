//! Money is always held as whole **paise** in an `i64` — never as a float —
//! so totals can never drift by a paisa. Percentages are held in
//! **basis points** (1% = 100 bp, 5% = 500 bp, 2.5% = 250 bp).

pub type Paise = i64;
pub type BasisPoints = i64;

/// `amount × bp / 10 000`, rounded half away from zero.
pub fn percent_of(amount: Paise, bp: BasisPoints) -> Paise {
    let num = amount as i128 * bp as i128;
    let q = if num >= 0 {
        (num + 5_000) / 10_000
    } else {
        (num - 5_000) / 10_000
    };
    q as Paise
}

/// Round to the nearest whole rupee (50 paise rounds up).
pub fn round_to_rupee(amount: Paise) -> Paise {
    let r = amount.rem_euclid(100);
    if r >= 50 {
        amount - r + 100
    } else {
        amount - r
    }
}

/// Indian digit grouping: 1,23,45,678.50
pub fn format(amount: Paise) -> String {
    let neg = amount < 0;
    let a = amount.unsigned_abs();
    let rupees = a / 100;
    let paise = a % 100;
    let digits = rupees.to_string();
    let grouped = if digits.len() <= 3 {
        digits
    } else {
        let (head, last3) = digits.split_at(digits.len() - 3);
        let mut parts: Vec<String> = Vec::new();
        let mut h = head.to_string();
        while h.len() > 2 {
            let split = h.len() - 2;
            parts.insert(0, h[split..].to_string());
            h.truncate(split);
        }
        if !h.is_empty() {
            parts.insert(0, h);
        }
        format!("{},{}", parts.join(","), last3)
    };
    format!("{}{}.{:02}", if neg { "-" } else { "" }, grouped, paise)
}

/// Plain format for machine use: 1234.50
pub fn plain(amount: Paise) -> String {
    let neg = amount < 0;
    let a = amount.unsigned_abs();
    format!("{}{}.{:02}", if neg { "-" } else { "" }, a / 100, a % 100)
}

/// Parse "120", "120.5", "1,20,000.75" into paise.
pub fn parse(s: &str) -> Option<Paise> {
    let s: String = s
        .trim()
        .chars()
        .filter(|c| *c != ',' && *c != '₹' && !c.is_whitespace())
        .collect();
    if s.is_empty() {
        return None;
    }
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s),
    };
    let mut it = s.splitn(2, '.');
    let whole: i64 = it.next()?.parse().ok()?;
    let frac = match it.next() {
        None => 0,
        Some("") => 0,
        Some(f) if f.len() == 1 => f.parse::<i64>().ok()? * 10,
        Some(f) if f.len() == 2 => f.parse::<i64>().ok()?,
        _ => return None,
    };
    let v = whole.checked_mul(100)?.checked_add(frac)?;
    Some(if neg { -v } else { v })
}

/// "5%" style label from basis points: 500 → "5", 250 → "2.5"
pub fn bp_label(bp: BasisPoints) -> String {
    if bp % 100 == 0 {
        format!("{}", bp / 100)
    } else if bp % 10 == 0 {
        format!("{}.{}", bp / 100, (bp % 100) / 10)
    } else {
        format!("{}.{:02}", bp / 100, bp % 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouping() {
        assert_eq!(format(0), "0.00");
        assert_eq!(format(12_345), "123.45");
        assert_eq!(format(123_456_789), "12,34,567.89");
        assert_eq!(format(100_000), "1,000.00");
        assert_eq!(format(-5_050), "-50.50");
    }
    #[test]
    fn parsing() {
        assert_eq!(parse("120"), Some(12_000));
        assert_eq!(parse("120.5"), Some(12_050));
        assert_eq!(parse("₹ 1,20,000.75"), Some(12_000_075));
        assert_eq!(parse("1.234"), None);
        assert_eq!(parse("abc"), None);
    }
    #[test]
    fn percent_and_rounding() {
        assert_eq!(percent_of(10_000, 500), 500);
        assert_eq!(percent_of(333, 250), 8); // 8.325 → 8
        assert_eq!(percent_of(1_010, 500), 51); // 50.5 → 51
        assert_eq!(round_to_rupee(10_049), 10_000);
        assert_eq!(round_to_rupee(10_050), 10_100);
        assert_eq!(bp_label(250), "2.5");
        assert_eq!(bp_label(500), "5");
    }
}
