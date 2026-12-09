//! Events let other parts of the app and outside extensions react to what
//! happens: an order changes, a kitchen ticket is sent, a bill is made,
//! paid or cancelled.
//!
//! * In-process listeners (the live-update stream used by every open screen).
//! * Webhooks: an HTTPS POST with a JSON body, signed with HMAC-SHA256 in the
//!   `X-TableBill-Signature` header, retried up to 3 times.

use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::security;

/// Every event name an extension can subscribe to.
pub const EVENT_NAMES: &[(&str, &str)] = &[
    (
        "order.updated",
        "Items added, changed or removed on a table",
    ),
    ("kot.sent", "A kitchen ticket was sent"),
    ("kot.ready", "The kitchen marked a KOT ready"),
    ("bill.created", "A bill was made (Print Bill)"),
    ("bill.paid", "A bill was marked paid"),
    ("bill.cancelled", "A bill was cancelled"),
    (
        "bill.revised",
        "A printed bill was corrected (the old copy is kept)",
    ),
    (
        "credit_note.created",
        "A credit note (refund) was made against a bill",
    ),
    (
        "bill.share_requested",
        "Someone pressed Send for a bill (for WhatsApp / SMS extensions)",
    ),
    ("menu.updated", "The menu changed"),
    ("tables.updated", "Tables were added, changed or removed"),
    ("settings.updated", "Settings changed"),
];

pub fn is_known_event(name: &str) -> bool {
    name == "*" || EVENT_NAMES.iter().any(|(n, _)| *n == name)
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub id: String,
    pub event: String,
    pub at: String,
    pub api_version: u32,
    pub data: Value,
}

impl Event {
    pub fn new(name: &str, data: Value) -> Self {
        Event {
            id: format!("evt_{}", security::random_hex(12)),
            event: name.to_string(),
            at: chrono::Local::now().to_rfc3339(),
            api_version: crate::EXTENSION_API_VERSION,
            data,
        }
    }
}

/// Anything inside the app that wants to hear about events.
pub trait EventListener: Send + Sync {
    fn on_event(&self, event: &Event);
}

/// Only HTTPS, or plain HTTP to this same computer (for local extensions).
pub fn check_webhook_url(url: &str) -> crate::Result<()> {
    let lower = url.trim().to_ascii_lowercase();
    let ok = lower.starts_with("https://")
        || lower.starts_with("http://localhost:")
        || lower.starts_with("http://localhost/")
        || lower.starts_with("http://127.0.0.1:")
        || lower.starts_with("http://127.0.0.1/");
    if !ok || url.len() > 2_000 || url.contains(char::is_whitespace) {
        return Err(crate::Error::invalid(
            "Webhook address must start with https:// (or http://localhost for an extension on this computer)",
        ));
    }
    Ok(())
}

pub(crate) struct Delivery {
    pub url: String,
    pub secret: String,
    pub hook_name: String,
    pub event: Event,
}

/// Sends webhooks on a background thread so billing is never slowed down
/// by a slow or offline extension.
pub(crate) fn start_webhook_worker() -> Sender<Delivery> {
    let (tx, rx) = mpsc::channel::<Delivery>();
    std::thread::Builder::new()
        .name("tablebill-webhooks".into())
        .spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout(Duration::from_secs(10))
                .user_agent(&format!("TableBill/{}", crate::VERSION))
                .build();
            for d in rx {
                let body = match serde_json::to_vec(&d.event) {
                    Ok(b) => b,
                    Err(_) => continue,
                };
                let sig = security::sign(&d.secret, &body);
                for (attempt, wait) in [0u64, 2, 10].into_iter().enumerate() {
                    if wait > 0 {
                        std::thread::sleep(Duration::from_secs(wait));
                    }
                    let res = agent
                        .post(&d.url)
                        .set("Content-Type", "application/json")
                        .set("X-TableBill-Event", &d.event.event)
                        .set("X-TableBill-Delivery", &d.event.id)
                        .set("X-TableBill-Signature", &sig)
                        .send_bytes(&body);
                    match res {
                        Ok(_) => break,
                        Err(e) => tracing::warn!(
                            "webhook '{}' {} attempt {} failed: {}",
                            d.hook_name,
                            d.event.event,
                            attempt + 1,
                            e
                        ),
                    }
                }
            }
        })
        .expect("start webhook thread");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls() {
        assert!(check_webhook_url("https://example.com/hook").is_ok());
        assert!(check_webhook_url("http://localhost:9000/x").is_ok());
        assert!(check_webhook_url("http://example.com/hook").is_err());
        assert!(check_webhook_url("ftp://x").is_err());
    }
}
