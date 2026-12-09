//! All owner-editable settings. Stored as one JSON document so new settings
//! can be added with a default without a database migration.

use serde::{Deserialize, Serialize};

use crate::money::BasisPoints;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub business: Business,
    pub upi: Upi,
    pub printing: Printing,
    pub features: Features,
    pub numbering: Numbering,
    pub email: Email,
    pub appearance: Appearance,
    pub devices: Devices,
    /// Folder where PDFs, CSVs and backups are saved. Empty = Documents/TableBill.
    pub export_dir: String,
    pub backup: Backup,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Business {
    pub name: String,
    pub address_line1: String,
    pub address_line2: String,
    pub city: String,
    pub pin: String,
    pub state: String,
    pub country: String,
    pub phone: String,
    pub email: String,
    pub gstin: String,
    pub fssai: String,
    /// Printed at the bottom of every bill, e.g. "Thank you! Visit again".
    pub footer: String,
}

impl Business {
    /// Address lines in the house style:
    /// line 1, line 2, "City - PIN", "State, Country".
    pub fn address_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for l in [&self.address_line1, &self.address_line2] {
            if !l.trim().is_empty() {
                out.push(l.trim().to_string());
            }
        }
        let city_pin = match (self.city.trim(), self.pin.trim()) {
            ("", "") => String::new(),
            (c, "") => c.to_string(),
            ("", p) => p.to_string(),
            (c, p) => format!("{c} - {p}"),
        };
        if !city_pin.is_empty() {
            out.push(city_pin);
        }
        let state_country = [self.state.trim(), self.country.trim()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if !state_country.is_empty() {
            out.push(state_country);
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Upi {
    pub enabled: bool,
    /// UPI ID / VPA, e.g. "name@bank". Read from the uploaded QR or typed in.
    pub vpa: String,
    /// true = business / merchant UPI ID (adds bill reference and merchant code
    /// to the QR); false = personal UPI ID (plain QR that personal IDs accept).
    pub merchant: bool,
    /// Name shown in the customer's payment app.
    pub payee_name: String,
    /// Merchant category code, only for merchant UPI IDs (optional).
    pub mcc: String,
}
impl Default for Upi {
    fn default() -> Self {
        Self {
            enabled: true,
            vpa: String::new(),
            merchant: false,
            payee_name: String::new(),
            mcc: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PrinterKind {
    /// A printer installed in the operating system (USB / Bluetooth / shared).
    #[default]
    System,
    /// A network (LAN / Wi-Fi) thermal printer reached at ip:9100.
    Network,
    /// Use the browser / OS print dialog (works everywhere, one extra click).
    Dialog,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterTarget {
    pub kind: PrinterKind,
    /// OS printer name (System) or "192.168.1.50:9100" (Network).
    pub name: String,
}
impl Default for PrinterTarget {
    fn default() -> Self {
        Self {
            kind: PrinterKind::Dialog,
            name: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Printing {
    /// Thermal paper width in millimetres (58 and 80 are the common sizes).
    pub paper_width_mm: u32,
    /// Characters per line. 0 = work it out from the paper width.
    pub chars_per_line: u32,
    pub bill_printer: PrinterTarget,
    /// Kitchen printer. If `kind` is Dialog and `name` empty, the bill printer is used.
    pub kitchen_printer: PrinterTarget,
    pub kitchen_same_as_bill: bool,
    pub cut_paper: bool,
    pub bill_copies: u32,
    /// Lines of blank paper fed before cutting.
    pub feed_lines: u32,
    /// Print the UPI QR on bills.
    pub print_qr: bool,
}
impl Default for Printing {
    fn default() -> Self {
        Self {
            paper_width_mm: 80,
            chars_per_line: 0,
            bill_printer: PrinterTarget::default(),
            kitchen_printer: PrinterTarget::default(),
            kitchen_same_as_bill: true,
            cut_paper: true,
            bill_copies: 1,
            feed_lines: 4,
            print_qr: true,
        }
    }
}
impl Printing {
    /// Printable width in mm: 58 mm paper prints 48 mm, 80 mm paper prints 72 mm.
    fn printable_mm(&self) -> u32 {
        let w = self.paper_width_mm.clamp(40, 120);
        if w <= 60 {
            w - 10
        } else {
            w - 8
        }
    }
    /// Printable characters per line (Font A is 12 dots = 1.5 mm wide at 203 dpi).
    pub fn columns(&self) -> usize {
        if self.chars_per_line >= 16 {
            return self.chars_per_line as usize;
        }
        ((self.printable_mm() as f64 / 1.5).floor() as usize).max(24)
    }
    /// Printable width in dots (8 dots per mm at 203 dpi), a multiple of 8.
    pub fn dots(&self) -> usize {
        (self.printable_mm() as usize * 8) / 8 * 8
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Features {
    pub gst_enabled: bool,
    /// GST rate in basis points (500 = 5%). Split equally into CGST + SGST.
    pub gst_rate_bp: BasisPoints,
    /// Menu prices already include GST.
    pub prices_include_gst: bool,
    pub service_charge_enabled: bool,
    pub service_charge_bp: BasisPoints,
    /// Add service charge to new bills by default (can be removed per bill).
    pub service_charge_default_on: bool,
    pub kot_enabled: bool,
    pub reports_enabled: bool,
    pub round_off: bool,
    pub discounts_enabled: bool,
    /// Let staff (not only the owner) give discounts.
    pub staff_can_discount: bool,
    /// Ask for the number of guests when a table is opened.
    pub ask_guests: bool,
}
impl Default for Features {
    fn default() -> Self {
        Self {
            gst_enabled: false,
            gst_rate_bp: 500,
            prices_include_gst: false,
            service_charge_enabled: false,
            service_charge_bp: 500,
            service_charge_default_on: false,
            kot_enabled: false,
            reports_enabled: true,
            round_off: true,
            discounts_enabled: true,
            staff_can_discount: false,
            ask_guests: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    /// Text before the number, e.g. "CAFE/". Keep it short: GST allows 16 characters.
    pub prefix: String,
    /// Restart numbering every financial year (1 April) and include the year.
    pub financial_year: bool,
    pub digits: u32,
}
impl Default for Numbering {
    fn default() -> Self {
        Self {
            prefix: String::new(),
            financial_year: true,
            digits: 4,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SmtpSecurity {
    #[default]
    StartTls,
    Tls,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Email {
    pub enabled: bool,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub security: SmtpSecurity,
    pub username: String,
    /// Stored inside the encrypted database; never sent back to the UI.
    pub password: String,
    pub from_name: String,
    pub from_address: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// "auto" | "windows" | "macos" | "linux"
    pub theme: String,
    /// "auto" | "light" | "dark"
    pub mode: String,
    /// UI text size: "normal" | "large"
    pub text_size: String,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            mode: "auto".into(),
            text_size: "normal".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Devices {
    /// Allow phones / tablets on the same Wi-Fi to open TableBill (waiter mode).
    pub lan_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    /// Make an encrypted backup automatically once a day.
    pub daily: bool,
    /// Backup folder. Empty = <export_dir>/Backups
    pub folder: String,
    /// How many daily backups to keep.
    pub keep: u32,
}
impl Default for Backup {
    fn default() -> Self {
        Self {
            daily: true,
            folder: String::new(),
            keep: 30,
        }
    }
}

impl Settings {
    /// A copy that is safe to send to the UI or extensions (no secrets).
    pub fn redacted(&self) -> Settings {
        let mut s = self.clone();
        if !s.email.password.is_empty() {
            s.email.password = "********".into();
        }
        s
    }

    /// Basic validation before saving.
    pub fn validate(&self) -> crate::Result<()> {
        use crate::Error;
        let f = &self.features;
        if !(0..=2_800).contains(&f.gst_rate_bp) {
            return Err(Error::invalid("GST rate must be between 0% and 28%"));
        }
        if !(0..=2_000).contains(&f.service_charge_bp) {
            return Err(Error::invalid("Service charge must be between 0% and 20%"));
        }
        if !(40..=120).contains(&self.printing.paper_width_mm) {
            return Err(Error::invalid(
                "Paper width must be between 40 mm and 120 mm",
            ));
        }
        if self.numbering.prefix.chars().count() > 6 {
            return Err(Error::invalid(
                "Bill number prefix can be at most 6 characters",
            ));
        }
        if !self
            .numbering
            .prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-')
        {
            return Err(Error::invalid(
                "Bill number prefix can only use letters, numbers, / and -",
            ));
        }
        if !self.upi.vpa.is_empty() && !crate::upi::is_valid_vpa(&self.upi.vpa) {
            return Err(Error::invalid(
                "UPI ID looks wrong. It should look like name@bank",
            ));
        }
        let gstin = self.business.gstin.trim();
        if !gstin.is_empty()
            && (gstin.len() != 15 || !gstin.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err(Error::invalid("GSTIN must be 15 letters and numbers"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_style() {
        let b = Business {
            address_line1: "12 Park Street".into(),
            city: "Kolkata".into(),
            pin: "700016".into(),
            state: "West Bengal".into(),
            country: "India".into(),
            ..Default::default()
        };
        assert_eq!(
            b.address_lines(),
            vec!["12 Park Street", "Kolkata - 700016", "West Bengal, India"]
        );
    }
    #[test]
    fn columns() {
        let mut p = Printing {
            paper_width_mm: 58,
            ..Default::default()
        };
        assert_eq!(p.columns(), 32);
        assert_eq!(p.dots(), 384);
        p.paper_width_mm = 80;
        assert_eq!(p.columns(), 48);
        assert_eq!(p.dots(), 576);
    }
}
