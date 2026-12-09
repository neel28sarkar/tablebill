//! Practice mode: a separate, sample restaurant for training staff.
//!
//! Each device chooses for itself — a waiter practising on a phone never
//! affects the real counter. Practice bills print "PRACTICE - NOT A BILL",
//! have no UPI QR, and never appear in real reports, exports or extensions.

use std::sync::Arc;

use tablebill_core::store::OpenOutcome;
use tablebill_core::{Error, Store};

use crate::{api::ApiError, AppState};

fn dir(state: &AppState) -> std::path::PathBuf {
    state.config.data_dir.join("practice")
}

/// Open the practice data (making it on first use) and return its store.
pub fn open(state: &AppState) -> Result<Arc<Store>, ApiError> {
    if let Some(s) = state.practice.read().unwrap().clone() {
        return Ok(s);
    }
    let real = state.store().ok_or(ApiError(Error::Forbidden))?;
    let d = dir(state);
    let store = match Store::open(&d)? {
        OpenOutcome::Ready(s) => *s,
        OpenOutcome::NeedsRecoveryKey => {
            // Practice data has nothing worth keeping: start it again.
            let _ = std::fs::remove_dir_all(&d);
            match Store::open(&d)? {
                OpenOutcome::Ready(s) => *s,
                OpenOutcome::NeedsRecoveryKey => {
                    return Err(ApiError(Error::Other(
                        "Practice data could not be made".into(),
                    )))
                }
            }
        }
    };
    store.seed_practice(&real.settings())?;
    let store = Arc::new(store);
    store.add_listener(Arc::new(crate::Broadcaster(state.events.clone())));
    *state.practice.write().unwrap() = Some(store.clone());
    Ok(store)
}

/// Throw the practice data away and start fresh next time.
pub fn reset(state: &AppState) {
    let old = state.practice.write().unwrap().take();
    drop(old);
    let _ = std::fs::remove_dir_all(dir(state));
}
