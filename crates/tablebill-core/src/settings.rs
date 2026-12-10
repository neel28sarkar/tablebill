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
    pub tally: Tally,
    /// Things done during "Getting started" (shown as a checklist).
    pub onboarding: Onboarding,
    /// True only in the practice (training) data. Bills say PRACTICE.
    pub practice: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Onboarding {
    pub printer_tested: bool,
    pub upi_checked: bool,
    pub checklist_hidden: bool,
}

/// How bills go into Tally (or any software that imports Tally XML).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    /// Tally's address for direct sending. Tally → F1 Help → Settings → Connectivity:
    /// "TallyPrime acts as Server", port 9000.
    pub host: String,
    /// Company name exactly as in Tally (empty = the company open in Tally).
    pub company: String,
    /// "per_bill" = one Sales voucher per bill; "daily" = one per day per payment mode.
    pub voucher_mode: String,
    pub sales_voucher_type: String,
    pub credit_note_voucher_type: String,
    pub ledgers: TallyLedgers,
    /// Also send bills that are not paid yet (to the "unpaid" ledger).
    pub include_unpaid: bool,
    /// Send cancelled bills as cancelled vouchers (keeps the number series complete).
    pub include_cancelled: bool,
}
impl Default for Tally {
    fn default() -> Self {
        Self {
            host: "127.0.0.1:9000".into(),
            company: String::new(),
            voucher_mode: "per_bill".into(),
            sales_voucher_type: "Sales".into(),
            credit_note_voucher_type: "Credit Note".into(),
            ledgers: TallyLedgers::default(),
            include_unpaid: false,
            include_cancelled: false,
        }
    }
}

/// Tally ledger names. They must exist in Tally with exactly these names.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TallyLedgers {
    pub sales: String,
    pub cgst: String,
    pub sgst: String,
    pub service_charge: String,
    /// Empty = discounts are netted off the sales amount.
    pub discount: String,
    pub round_off: String,
    pub cash: String,
    pub upi: String,
    pub card: String,
    pub other: String,
    /// Party for bills not paid yet.
    pub unpaid: String,
    /// Party for online orders paid to the platform (Swiggy, Zomato…).
    pub online: String,
}
impl Default for TallyLedgers {
    fn default() -> Self {
        Self {
            sales: "Restaurant Sales".into(),
            cgst: "Output CGST".into(),
            sgst: "Output SGST".into(),
            service_charge: "Service Charge".into(),
            discount: "Discount Allowed".into(),
            round_off: "Round Off".into(),
            cash: "Cash".into(),
            upi: "UPI Receipts".into(),
            card: "Card Receipts".into(),
            other: "Other Receipts".into(),
            unpaid: "Restaurant Debtors".into(),
            online: "Online Orders Receivable".into(),
        }
    }
}
impl TallyLedgers {
    pub fn for_mode(&self, mode: &str) -> &str {
        match mode {
            "cash" => &self.cash,
            "upi" => &self.upi,
            "card" => &self.card,
            "online" => &self.online,
            _ => &self.other,
        }
    }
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
    /// A Bluetooth printer paired with the computer, or a USB printer that
    /// shows up as a serial (COM) port. Raw ESC/POS to the port.
    Serial,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterTarget {
    pub kind: PrinterKind,
    /// OS printer name (System), "192.168.1.50:9100" (Network), or the
    /// port (Serial): "COM5" on Windows, "/dev/cu.Printer" on Mac, "/dev/rfcomm0" on Linux.
    pub name: String,
    /// Serial speed. Bluetooth ignores it; USB-serial printers are usually 9600 or 115200.
    pub baud: u32,
}
impl Default for PrinterTarget {
    fn default() -> Self {
        Self {
            kind: PrinterKind::Dialog,
            name: String::new(),
            baud: 9600,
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
    /// Show the slip on screen before it prints (bills, reprints, reports).
    pub preview_before_print: bool,
    /// Small print at the end of bills: "Billing on TableBill | …".
    pub show_branding: bool,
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
            preview_before_print: true,
            print_qr: true,
            show_branding: true,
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
    /// Show KOTs on a kitchen screen (tablet / phone signed in as "Kitchen").
    pub kitchen_screen: bool,
    /// Also print KOT slips (switch off to use only the kitchen screen).
    pub kot_print: bool,
    /// Show the "New takeaway" button.
    pub takeaway_enabled: bool,
    /// Show tables (switch off for counter-only cafés).
    pub dine_in_enabled: bool,
    pub reports_enabled: bool,
    pub round_off: bool,
    pub discounts_enabled: bool,
    /// Let staff (not only the owner) give discounts.
    pub staff_can_discount: bool,
    /// How long a printed bill can be revised:
    /// "before_payment" | "same_day" | "until_exported" (until it goes to Tally).
    pub revise_window: String,
    /// Let staff (not only the owner) revise bills.
    pub staff_can_revise: bool,
    /// Ask for the number of guests when a table is opened.
    pub ask_guests: bool,
    /// Bill part of a table's items, or pay one bill in several ways.
    pub split_bills: bool,
    /// Merge two tables' orders into one.
    pub merge_tables: bool,
    /// Online orders (Swiggy, Zomato and others).
    pub online_orders: bool,
    pub online_platforms: Vec<OnlinePlatform>,
    /// Table bookings.
    pub reservations: bool,
    /// Count cash in the drawer when closing the day.
    pub cash_drawer: bool,
    /// The business day starts at this hour (0–11). 4 = sales up to 3:59 am
    /// count towards the day before, for places open after midnight.
    pub day_starts_hour: u32,
}

/// An online ordering platform and the commission it takes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OnlinePlatform {
    pub name: String,
    /// Commission in basis points (1800 = 18%). Used for the report only.
    pub commission_bp: BasisPoints,
    pub active: bool,
}
impl Default for OnlinePlatform {
    fn default() -> Self {
        Self {
            name: String::new(),
            commission_bp: 0,
            active: true,
        }
    }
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
            kitchen_screen: false,
            kot_print: true,
            takeaway_enabled: true,
            dine_in_enabled: true,
            reports_enabled: true,
            round_off: true,
            discounts_enabled: true,
            staff_can_discount: false,
            revise_window: "until_exported".into(),
            staff_can_revise: false,
            ask_guests: false,
            split_bills: true,
            merge_tables: true,
            online_orders: false,
            online_platforms: vec![
                OnlinePlatform {
                    name: "Swiggy".into(),
                    ..Default::default()
                },
                OnlinePlatform {
                    name: "Zomato".into(),
                    ..Default::default()
                },
            ],
            reservations: false,
            cash_drawer: true,
            day_starts_hour: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    /// Text before the number, e.g. "CAFE/". Keep it short: GST allows 16 characters.
    pub prefix: String,
    pub style: NumberStyle,
    pub digits: u32,
}
impl Default for Numbering {
    fn default() -> Self {
        Self {
            prefix: String::new(),
            style: NumberStyle::Monthly,
            digits: 4,
        }
    }
}

/// How bill numbers are made.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NumberStyle {
    /// 202612/0001 — year and month, counting from 1 every month.
    #[default]
    Monthly,
    /// 26-27/0001 — financial year, counting from 1 every 1 April.
    FinancialYear,
    /// 0001 — one count that never restarts.
    Running,
}
impl Numbering {
    /// The series a bill made on `d` belongs to: "202612", "26-27" or "all".
    pub fn series(&self, d: chrono::NaiveDate) -> String {
        match self.style {
            NumberStyle::Monthly => d.format("%Y%m").to_string(),
            NumberStyle::FinancialYear => crate::store::financial_year(d),
            NumberStyle::Running => "all".into(),
        }
    }
    /// The full bill number, e.g. "CP/202612/0042".
    pub fn format(&self, series: &str, seq: i64) -> String {
        let digits = self.digits.clamp(1, 8) as usize;
        match self.style {
            NumberStyle::Running => format!("{}{:0digits$}", self.prefix, seq),
            _ => format!("{}{}/{:0digits$}", self.prefix, series, seq),
        }
    }
    /// Longest number this setting can make (GST allows 16 characters).
    pub fn max_len(&self) -> usize {
        let prefix = self.prefix.chars().count();
        let digits = self.digits.clamp(1, 8) as usize;
        prefix
            + digits
            + match self.style {
                NumberStyle::Monthly => 7,
                NumberStyle::FinancialYear => 6,
                NumberStyle::Running => 0,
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
    /// When the daily backup is made ("HH:MM", local time) — the closing
    /// time works well. If TableBill is not open then, the backup is made as
    /// soon as it opens next.
    pub time: String,
    /// Also back up when the day is closed.
    pub on_day_close: bool,
    /// Backup folder. Empty = <export_dir>/Backups
    pub folder: String,
    /// How many daily backups to keep.
    pub keep: u32,
}
impl Default for Backup {
    fn default() -> Self {
        Self {
            daily: true,
            time: "23:00".into(),
            on_day_close: true,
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
        if !["before_payment", "same_day", "until_exported"]
            .contains(&self.features.revise_window.as_str())
        {
            return Err(Error::invalid("Unknown setting for revising bills"));
        }
        if chrono::NaiveTime::parse_from_str(self.backup.time.trim(), "%H:%M").is_err() {
            return Err(Error::invalid("Choose the backup time like 23:00"));
        }
        if !["per_bill", "daily"].contains(&self.tally.voucher_mode.as_str()) {
            return Err(Error::invalid("Tally vouchers must be per bill or daily"));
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
        if self.numbering.max_len() > 16 {
            return Err(Error::invalid(format!(
                "Bill numbers would be {} characters long, like {}. GST allows at most 16: use a shorter prefix or fewer digits",
                self.numbering.max_len(),
                self.numbering.format(
                    &self.numbering.series(chrono::Local::now().date_naive()),
                    1
                )
            )));
        }
        if f.day_starts_hour > 11 {
            return Err(Error::invalid(
                "The business day must start between midnight and 11 am",
            ));
        }
        let mut seen = std::collections::HashSet::new();
        for p in &f.online_platforms {
            let n = p.name.trim();
            if n.is_empty() || n.chars().count() > 20 {
                return Err(Error::invalid(
                    "Each online platform needs a name of up to 20 characters",
                ));
            }
            if !seen.insert(n.to_lowercase()) {
                return Err(Error::invalid(format!("{n} is listed twice")));
            }
            if !(0..=5_000).contains(&p.commission_bp) {
                return Err(Error::invalid(
                    "Platform commission must be between 0% and 50%",
                ));
            }
        }
        if !self.upi.vpa.is_empty() && !crate::upi::is_valid_vpa(&self.upi.vpa) {
            return Err(Error::invalid(
                "UPI ID looks wrong. It should look like name@bank",
            ));
        }
        let gstin = self.business.gstin.trim();
        // A GSTIN is optional. Only GST-registered businesses may charge GST, so
        // charging GST needs one; without it TableBill prints a plain "BILL".
        if self.features.gst_enabled && gstin.is_empty() {
            return Err(Error::invalid(
                "GST can only be charged with a GSTIN. Add your GSTIN under Restaurant, or switch GST off",
            ));
        }
        if !gstin.is_empty() {
            check_gstin(gstin)?;
        }
        Ok(())
    }
}

/// A GSTIN is 15 characters: state code (2 digits), PAN (5 letters,
/// 4 digits, 1 letter), entity number, "Z", and a check character that
/// catches most typing mistakes.
pub fn check_gstin(gstin: &str) -> crate::Result<()> {
    const CH: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let g: Vec<u8> = gstin.trim().to_ascii_uppercase().into_bytes();
    let digit = |c: u8| c.is_ascii_digit();
    let letter = |c: u8| c.is_ascii_uppercase();
    let shape_ok = g.len() == 15
        && g[..2].iter().all(|&c| digit(c))
        && g[2..7].iter().all(|&c| letter(c))
        && g[7..11].iter().all(|&c| digit(c))
        && letter(g[11])
        && (digit(g[12]) || letter(g[12]))
        && g[12] != b'0'
        && g[13] == b'Z'
        && (digit(g[14]) || letter(g[14]));
    if !shape_ok {
        return Err(crate::Error::invalid(
            "GSTIN should be 15 characters, like 27AAPFU0939F1ZV (state code, PAN, entity number, Z, check letter)",
        ));
    }
    let sum: usize = g[..14]
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let v = CH.iter().position(|x| x == c).unwrap_or(0) * if i % 2 == 0 { 1 } else { 2 };
            v / 36 + v % 36
        })
        .sum();
    if CH[(36 - sum % 36) % 36] != g[14] {
        return Err(crate::Error::invalid(
            "This GSTIN doesn't look right — please check it for a typing mistake",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gstin_check() {
        assert!(check_gstin("27AAPFU0939F1ZV").is_ok());
        assert!(check_gstin("27aapfu0939f1zv").is_ok());
        assert!(check_gstin("24AAACC1206D1ZM").is_ok());
        assert!(check_gstin("27AAPFU0939F1ZW").is_err()); // wrong check letter
        assert!(check_gstin("27AAPFU0939F1Z").is_err()); // too short
        assert!(check_gstin("27AAPFU093XF1ZV").is_err()); // letter in the PAN digits
        assert!(check_gstin("27AAPFU0939F1YV").is_err()); // no Z
    }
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
