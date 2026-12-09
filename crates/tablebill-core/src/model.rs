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
}
impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Staff => "staff",
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "owner" => Some(Role::Owner),
            "staff" => Some(Role::Staff),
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
}
impl OrderLine {
    /// qty × rate, before discount.
    pub fn gross(&self) -> Paise {
        self.unit_price * self.qty
    }
    pub fn discount_amount(&self) -> Paise {
        self.discount.on(self.gross())
    }
    /// After the line discount.
    pub fn amount(&self) -> Paise {
        self.gross() - self.discount_amount()
    }
    pub fn display_name(&self) -> String {
        if self.portion.is_empty() {
            self.item_name.clone()
        } else {
            format!("{} ({})", self.item_name, self.portion)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub table_id: i64,
    pub table_name: String,
    pub status: String,
    pub guests: Option<i64>,
    pub opened_at: String,
    pub opened_by: Option<String>,
    pub kot_count: i64,
    pub lines: Vec<OrderLine>,
    pub subtotal: Paise,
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
    pub order_id: i64,
    pub table_name: String,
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
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CancelledBill {
    pub number: String,
    pub total: Paise,
    pub reason: String,
    pub cancelled_at: String,
}
