//! Sends receipts to the chosen printer, or hands them back to the screen
//! for the print dialog when that is the chosen method (or printing failed).

use serde::Serialize;
use tablebill_core::receipt::Receipt;
use tablebill_core::settings::{PrinterKind, PrinterTarget, Settings};
use tablebill_core::{escpos, print};

#[derive(Debug, Serialize)]
pub struct PrintOutcome {
    /// Sent straight to a printer.
    pub printed: bool,
    /// The screen should open the print dialog with this receipt.
    pub dialog: Option<Receipt>,
    /// What went wrong, in plain words (the receipt is still returned for the dialog).
    pub error: Option<String>,
}

pub fn kitchen_target(s: &Settings) -> PrinterTarget {
    if s.printing.kitchen_same_as_bill {
        s.printing.bill_printer.clone()
    } else {
        s.printing.kitchen_printer.clone()
    }
}

pub async fn print(
    s: &Settings,
    target: PrinterTarget,
    receipt: Receipt,
    copies: u32,
    job: &str,
) -> PrintOutcome {
    if target.kind == PrinterKind::Dialog {
        return PrintOutcome {
            printed: false,
            dialog: Some(receipt),
            error: None,
        };
    }
    let mut bytes = Vec::new();
    for _ in 0..copies.clamp(1, 5) {
        bytes.extend(escpos::encode(&receipt, &s.printing));
    }
    let job = job.to_string();
    let t = target.clone();
    let res = tokio::task::spawn_blocking(move || print::send(&t, &bytes, &job)).await;
    match res {
        Ok(Ok(())) => PrintOutcome {
            printed: true,
            dialog: None,
            error: None,
        },
        Ok(Err(e)) => PrintOutcome {
            printed: false,
            dialog: Some(receipt),
            error: Some(e.to_string()),
        },
        Err(e) => PrintOutcome {
            printed: false,
            dialog: Some(receipt),
            error: Some(e.to_string()),
        },
    }
}
