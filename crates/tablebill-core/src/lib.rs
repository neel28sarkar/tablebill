//! # TableBill core
//!
//! Everything that makes TableBill work, with no user interface attached:
//! the encrypted database, menu and table data, live orders, bill maths
//! (GST, service charge, round-off), bill numbering, kitchen tickets,
//! reports, thermal-printer output (ESC/POS), PDF bills, UPI QR codes,
//! email and the event / webhook system used by extensions.
//!
//! Each concern lives in its own module behind a small public API so it can
//! be changed or replaced without touching the rest.

pub mod billing;
pub mod db;
pub mod error;
pub mod escpos;
pub mod events;
pub mod keystore;
pub mod location;
pub mod mail;
pub mod model;
pub mod money;
pub mod pdf;
pub mod print;
pub mod receipt;
pub mod security;
pub mod settings;
pub mod store;
pub mod tally;
pub mod upi;

pub use error::{Error, Result};
pub use store::Store;

/// Version of the core, shown in the app's About box and sent to extensions.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Version of the extension API (REST + webhooks). Bumped only for breaking changes.
pub const EXTENSION_API_VERSION: u32 = 1;
