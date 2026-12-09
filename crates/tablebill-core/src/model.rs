//! Plain data types shared by the store, the server, the UI and extensions.

use serde::{Deserialize, Serialize};

use crate::billing::Discount;
use crate::money::{BasisPoints, Paise};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Owner / manager: settings, menu, cancelling bills, reports.
    Owner,
    /// Staff / waiter: take orders, print bills, mark paid.
    Staff,
    /// Kitchen screen only: sees KOTs and marks them ready. Nothing else.
    Kitchen,
}
impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Staff => "staff",
            Role::Kitchen => "kitchen",
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "owner" => Some(Role::Owner),
            "staff" => Some(Role::Staff),
            "kitchen" => Some(Role::Kitchen),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub role: Role,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiningTable {
    pub id: i64,
    pub name: String,
    pub seats: i64,
    /// Area such as "Ground floor", "AC hall", "Terrace". Empty = main area.
    pub section: String,
    pub sort: i64,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub sort: i64,
    pub active: bool,
    /// Extras offered on every item in this category (e.g. "Extra cheese" on all pizzas).
    #[serde(default)]
    pub addons: Vec<Addon>,
}

/// An extra a customer can add to an item, e.g. "Extra cheese" ₹40.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Addon {
    pub name: String,
    pub price: Paise,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Portion {
    /// "Regular", "Half", "Full", "Small", "500 ml"… Empty name = single price.
    pub name: String,
    pub price: Paise,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: i64,
    pub category_id: Option<i64>,
    pub name: String,
    /// Optional short code for quick search, e.g. "PBM" for Paneer Butter Masala.
    pub code: String,
    /// Some(true) = veg, Some(false) = non-veg, None = not shown.
    pub veg: Option<bool>,
    pub portions: Vec<Portion>,
    pub active: bool,
    pub sort: i64,
    /// Extras for this item only (the category's extras are offered too).
    #[serde(default)]
    pub addons: Vec<Addon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderLine {
    pub id: i64,
    pub item_id: Option<i64>,
    pub item_name: String,
    pub portion: String,
    pub unit_price: Paise,
    pub qty: i64,
    /// How many of `qty` have already been sent to the kitchen.
    pub kot_qty: i64,
    pub note: String,
    /// Discount on this line (% or ₹ on qty × rate).
    #[serde(default)]
    pub discount: Discount,
    /// How many of `qty` are already on a split bill.
    #[serde(default)]
    pub billed_qty: i64,
    /// Extras chosen with this item. `unit_price` already includes them.
    #[serde(default)]
    pub addons: Vec<Addon>,
}
impl OrderLine {
    /// Still to be billed.
    pub fn open_qty(&self) -> i64 {
        (self.qty - self.billed_qty).max(0)
    }
    /// open qty × rate, before discount.
    pub fn gross(&self) -> Paise {
        self.unit_price * self.open_qty()
    }
    /// Discount on `k` more units, after the units already billed. A ₹
    /// discount is shared out across all units of the line, so the split
    /// bills add up to exactly the discount given.
    pub fn discount_for(&self, k: i64) -> Paise {
        match self.discount {
            Discount::Amount(v) if self.qty > 0 => {
                v * (self.billed_qty + k) / self.qty - v * self.billed_qty / self.qty
            }
            Discount::Amount(_) => 0,
            d => d.on(self.unit_price * k),
        }
    }
    pub fn discount_amount(&self) -> Paise {
        self.discount_for(self.open_qty())
    }
    /// After the line discount (open quantity only).
    pub fn amount(&self) -> Paise {
        self.gross() - self.discount_amount()
    }
    /// "Pizza + Extra cheese, Olives" — the name as billed (no portion).
    pub fn billed_name(&self) -> String {
        if self.addons.is_empty() {
            self.item_name.clone()
        } else {
            let a: Vec<&str> = self.addons.iter().map(|a| a.name.as_str()).collect();
            format!("{} + {}", self.item_name, a.join(", "))
        }
    }
    pub fn display_name(&self) -> String {
        let base = if self.portion.is_empty() {
            self.item_name.clone()
        } else {
            format!("{} ({})", self.item_name, self.portion)
        };
        if self.addons.is_empty() {
            base
        } else {
            let a: Vec<&str> = self.addons.iter().map(|a| a.name.as_str()).collect();
            format!("{base} + {}", a.join(", "))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub table_id: i64,
    /// Table name, or "Takeaway #12" for takeaway orders.
    pub table_name: String,
    /// "dine_in" or "takeaway".
    pub kind: String,
    /// Takeaway token number for the day.
    pub token: Option<i64>,
    pub status: String,
    pub guests: Option<i64>,
    pub opened_at: String,
    pub opened_by: Option<String>,
    pub kot_count: i64,
    pub lines: Vec<OrderLine>,
    /// Still to be billed (after item discounts).
    pub subtotal: Paise,
    /// "" for the restaurant's own orders, or the online platform ("Swiggy").
    #[serde(default)]
    pub source: String,
    /// The platform's order number.
    #[serde(default)]
    pub source_ref: String,
    /// Bills already made from this order (split bills).
    #[serde(default)]
    pub bills: Vec<BillRef>,
}

/// A bill made from an order that is still open (split bill).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillRef {
    pub id: i64,
    pub number: String,
    pub total: Paise,
    pub status: BillStatus,
}

/// What the floor plan shows for each table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableStatus {
    pub table: DiningTable,
    pub order_id: Option<i64>,
    pub opened_at: Option<String>,
    pub guests: Option<i64>,
    pub items: i64,
    pub amount: Paise,
    /// Items not yet sent to the kitchen.
    pub pending_kot: i64,
    /// A takeaway order (the "table" is a hidden slot named "Takeaway #n").
    pub takeaway: bool,
    /// Online platform, for online orders.
    #[serde(default)]
    pub source: String,
    /// Part of the order is already billed (split bill).
    #[serde(default)]
    pub part_billed: bool,
    /// The next booking for this table (soon, or guests not seated yet).
    #[serde(default)]
    pub booking: Option<Reservation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BillLine {
    pub name: String,
    pub portion: String,
    pub qty: i64,
    pub unit_price: Paise,
    /// qty × rate − discount.
    pub amount: Paise,
    /// Discount on this line in ₹ (paise).
    #[serde(default)]
    pub discount: Paise,
    /// Set when the discount was given as a percentage.
    #[serde(default)]
    pub discount_bp: Option<BasisPoints>,
    /// Extras chosen with the item (their price is in `unit_price`).
    #[serde(default)]
    pub addons: Vec<Addon>,
}
impl BillLine {
    pub fn gross(&self) -> Paise {
        self.unit_price * self.qty
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BillStatus {
    Unpaid,
    Paid,
    Cancelled,
}
impl Bill {
    /// "26-27/0042" or "26-27/0042 (Rev 1)".
    pub fn display_number(&self) -> String {
        if self.revision > 0 {
            format!("{} (Rev {})", self.number, self.revision)
        } else {
            self.number.clone()
        }
    }
    pub fn root(&self) -> i64 {
        self.root_id.unwrap_or(self.id)
    }
}

impl BillStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            BillStatus::Unpaid => "unpaid",
            BillStatus::Paid => "paid",
            BillStatus::Cancelled => "cancelled",
        }
    }
    pub fn parse(s: &str) -> BillStatus {
        match s {
            "paid" => BillStatus::Paid,
            "cancelled" => BillStatus::Cancelled,
            _ => BillStatus::Unpaid,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bill {
    pub id: i64,
    pub number: String,
    /// Seller's GSTIN printed on this bill (empty when no GST was charged).
    #[serde(default)]
    pub gstin: String,
    /// 0 = first print, 1, 2… = revised copies.
    pub revision: i64,
    /// First version of this bill (None on the first version).
    pub root_id: Option<i64>,
    /// Set on old copies: the id of the version that replaced it.
    pub superseded_by: Option<i64>,
    pub revise_reason: Option<String>,
    pub revised_at: Option<String>,
    /// When the bill was sent to Tally / accounting.
    pub exported_at: Option<String>,
    pub order_id: i64,
    pub table_name: String,
    /// "dine_in" or "takeaway".
    pub order_kind: String,
    pub created_at: String,
    pub created_by: Option<String>,
    pub guests: Option<i64>,
    pub lines: Vec<BillLine>,
    pub subtotal: Paise,
    /// Sum of per-item discounts.
    pub item_discount: Paise,
    /// Bill-level discount.
    pub discount: Paise,
    pub discount_label: String,
    pub service_charge: Paise,
    pub service_charge_bp: BasisPoints,
    pub taxable: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub gst_rate_bp: BasisPoints,
    pub prices_include_gst: bool,
    pub round_off: Paise,
    pub total: Paise,
    pub status: BillStatus,
    pub payment_mode: Option<String>,
    pub payment_ref: Option<String>,
    pub payment_provider: Option<String>,
    pub paid_at: Option<String>,
    pub cancel_reason: Option<String>,
    pub cancelled_at: Option<String>,
    pub print_count: i64,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    /// How the bill was paid. One part normally; several for a split payment.
    #[serde(default)]
    pub payments: Vec<PaymentPart>,
    /// Online platform ("Swiggy"), or empty.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub source_ref: String,
    /// 0 = the whole order; 1, 2… = split bill number for this order.
    #[serde(default)]
    pub split_part: i64,
}

/// One payment towards a bill (a split payment has several).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PaymentPart {
    /// cash, upi, card, online or other.
    pub mode: String,
    pub amount: Paise,
    #[serde(default)]
    pub reference: String,
}

/// A credit note: money given back (fully or partly) against a paid bill,
/// e.g. a wrong charge found after the bill went to accounting.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreditNote {
    pub id: i64,
    pub number: String,
    /// Seller's GSTIN, taken from the bill (empty when no GST).
    #[serde(default)]
    pub gstin: String,
    pub bill_id: i64,
    pub bill_number: String,
    pub created_at: String,
    pub created_by: Option<String>,
    pub reason: String,
    pub taxable: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub gst_rate_bp: BasisPoints,
    pub total: Paise,
    pub refund_mode: String,
    pub exported_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: i64,
    pub at: String,
    pub actor: String,
    pub action: String,
    pub detail: String,
}

/// Scopes an extension token can be given. The owner approves each one.
pub const SCOPES: &[(&str, &str)] = &[
    ("menu:read", "Read the menu and tables"),
    ("orders:read", "Read open orders"),
    ("bills:read", "Read bills and download bill PDFs"),
    ("payments:write", "Mark bills as paid (payment gateways)"),
    ("reports:read", "Read sales reports"),
    (
        "orders:write",
        "Add online orders (Swiggy, Zomato… connectors)",
    ),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiToken {
    pub id: i64,
    pub name: String,
    pub scopes: Vec<String>,
    pub created_at: String,
    pub last_used: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Webhook {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub events: Vec<String>,
    pub active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModeTotal {
    pub mode: String,
    pub bills: i64,
    pub amount: Paise,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ItemTotal {
    pub name: String,
    pub qty: i64,
    pub amount: Paise,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SalesReport {
    pub from: String,
    pub to: String,
    pub bills: i64,
    pub guests: i64,
    pub subtotal: Paise,
    pub item_discount: Paise,
    pub discount: Paise,
    pub service_charge: Paise,
    pub taxable: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub round_off: Paise,
    pub total: Paise,
    pub unpaid_bills: i64,
    pub unpaid_amount: Paise,
    pub by_mode: Vec<ModeTotal>,
    pub items: Vec<ItemTotal>,
    pub cancelled: Vec<CancelledBill>,
    pub takeaway_bills: i64,
    pub takeaway_total: Paise,
    /// Bills changed after printing (latest copy counted, old copies kept).
    pub revised_bills: i64,
    pub credit_notes: i64,
    pub credit_note_total: Paise,
    /// Net sales minus credit notes.
    pub net_after_credit_notes: Paise,
    #[serde(default)]
    pub dine_in_bills: i64,
    #[serde(default)]
    pub dine_in_total: Paise,
    /// Online orders (Swiggy, Zomato…), one row per platform.
    #[serde(default)]
    pub by_source: Vec<SourceTotal>,
    /// Sales hour by hour (only hours with bills).
    #[serde(default)]
    pub by_hour: Vec<HourTotal>,
    /// Bills paid in more than one way.
    #[serde(default)]
    pub split_payments: i64,
    /// First and last bill numbers in the period.
    #[serde(default)]
    pub first_bill: String,
    #[serde(default)]
    pub last_bill: String,
    /// Extras sold.
    #[serde(default)]
    pub addons: Vec<ItemTotal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceTotal {
    pub source: String,
    pub bills: i64,
    pub amount: Paise,
    /// Platform commission, from the % set in Settings (an estimate).
    pub commission: Paise,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HourTotal {
    /// 0–23, local time.
    pub hour: u32,
    pub bills: i64,
    pub amount: Paise,
}

/// Money put into or taken out of the cash drawer during the day.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashMove {
    pub id: i64,
    pub day: String,
    /// "in" or "out".
    pub kind: String,
    pub amount: Paise,
    pub reason: String,
    pub at: String,
    pub by: Option<String>,
}

/// Everything about one business day: sales and the cash drawer.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DaySummary {
    /// YYYY-MM-DD.
    pub day: String,
    pub from: String,
    pub to: String,
    pub sales: SalesReport,
    /// Orders still open (not billed) right now.
    pub open_orders: i64,
    pub open_amount: Paise,
    pub opening_cash: Paise,
    pub cash_sales: Paise,
    pub cash_refunds: Paise,
    pub cash_in: Paise,
    pub cash_out: Paise,
    /// opening + cash sales + money in − money out − cash refunds.
    pub expected_cash: Paise,
    pub moves: Vec<CashMove>,
    pub opened_at: Option<String>,
    pub opened_by: Option<String>,
    pub closed: Option<DayClosed>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DayClosed {
    pub at: String,
    pub by: Option<String>,
    pub counted_cash: Paise,
    pub expected_cash: Paise,
    /// counted − expected (negative = short).
    pub difference: Paise,
    pub note: String,
    /// Net sales when the day was closed.
    pub total: Paise,
    pub bills: i64,
}

/// A table booking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reservation {
    pub id: i64,
    pub name: String,
    pub phone: String,
    pub guests: i64,
    /// Local date and time, "YYYY-MM-DDTHH:MM".
    pub at: String,
    pub table_id: Option<i64>,
    #[serde(default)]
    pub table_name: Option<String>,
    pub note: String,
    /// booked, seated, cancelled or no_show.
    pub status: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CancelledBill {
    pub number: String,
    pub total: Paise,
    pub reason: String,
    pub cancelled_at: String,
}

/// A phone or tablet that may use TableBill over Wi-Fi.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: i64,
    pub name: String,
    /// 4-digit code shown on the device and at the counter, to match them up.
    pub code: String,
    /// "pending" | "approved" | "revoked"
    pub status: String,
    pub user_agent: String,
    pub ip: String,
    pub created_at: String,
    pub approved_at: Option<String>,
    pub last_seen: Option<String>,
}

/// A KOT as the kitchen screen shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KitchenTicket {
    pub id: i64,
    pub order_id: i64,
    /// 1 for the first KOT of an order; 2, 3 … are additions ("ADD").
    pub kot_no: i64,
    /// "Table 4" or "Takeaway #12".
    pub place: String,
    pub takeaway: bool,
    pub lines: Vec<crate::receipt::KotLine>,
    pub sent_by: String,
    pub created_at: String,
    /// "new" (cooking) | "ready" | "served"
    pub status: String,
    pub ready_at: Option<String>,
}
