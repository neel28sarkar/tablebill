//! Public extension API, version 1: `/api/v1/...`
//!
//! Extensions (payment gateways, WhatsApp senders, accounting exports…)
//! call these with `Authorization: Bearer tbk_…`. The owner creates the
//! token in Settings → Extensions and chooses exactly what it may do.
//! See docs/EXTENDING.md.

use axum::extract::{Path, Query};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use tablebill_core::model::*;

use crate::api::{pdf_response, range, run, ApiError, R};
use crate::auth::Extension;
use crate::Shared;

pub fn router() -> Router<Shared> {
    Router::new()
        .route("/info", get(info))
        .route("/menu", get(menu))
        .route("/tables", get(tables))
        .route("/orders", get(orders))
        .route("/bills", get(bills))
        .route("/bills/{id}", get(bill))
        .route("/bills/{id}/pdf", get(bill_pdf))
        .route("/bills/by-number/{number}", get(bill_by_number))
        .route("/bills/{id}/payments", post(record_payment))
        .route("/credit-notes", get(credit_notes))
        .route("/reports/sales", get(sales))
        .route("/online-orders", post(online_order))
}

/// A connector (Swiggy / Zomato integration partner, a script…) sends an
/// online order. See docs/ONLINE-ORDERS.md.
async fn online_order(
    e: Extension,
    Json(input): Json<tablebill_core::store::online::OnlineOrderInput>,
) -> R<tablebill_core::store::online::OnlineOrderResult> {
    e.require("orders:write")?;
    let actor = e.actor();
    Ok(Json(
        run(move || e.store.import_online_order(&actor, &input)).await?,
    ))
}

async fn info(e: Extension) -> R<Value> {
    let s = e.store.settings();
    Ok(Json(json!({
        "app": "TableBill",
        "version": tablebill_core::VERSION,
        "api_version": tablebill_core::EXTENSION_API_VERSION,
        "extension": e.token.name,
        "scopes": e.token.scopes,
        "business": {
            "name": s.business.name,
            "gstin": s.business.gstin,
            "currency": "INR",
        },
    })))
}

async fn menu(e: Extension) -> R<Value> {
    e.require("menu:read")?;
    let (cats, items) = run(move || Ok((e.store.categories(false)?, e.store.menu(false)?))).await?;
    Ok(Json(json!({ "categories": cats, "items": items })))
}

async fn tables(e: Extension) -> R<Vec<TableStatus>> {
    e.require("menu:read")?;
    Ok(Json(run(move || e.store.floor()).await?))
}

async fn orders(e: Extension) -> R<Vec<Order>> {
    e.require("orders:read")?;
    Ok(Json(run(move || e.store.open_orders()).await?))
}

#[derive(Deserialize)]
struct BillsQ {
    from: Option<String>,
    to: Option<String>,
    status: Option<String>,
}
async fn bills(e: Extension, Query(q): Query<BillsQ>) -> R<Vec<Bill>> {
    e.require("bills:read")?;
    let (from, to) = range(q.from, q.to);
    Ok(Json(
        run(move || e.store.bills(&from, &to, q.status.as_deref(), 5_000)).await?,
    ))
}
async fn bill(e: Extension, Path(id): Path<i64>) -> R<Bill> {
    e.require("bills:read")?;
    Ok(Json(run(move || e.store.bill(id)).await?))
}
async fn bill_by_number(e: Extension, Path(number): Path<String>) -> R<Bill> {
    e.require("bills:read")?;
    Ok(Json(run(move || e.store.bill_by_number(&number)).await?))
}
async fn bill_pdf(e: Extension, Path(id): Path<i64>) -> Result<Response, ApiError> {
    e.require("bills:read")?;
    let (name, bytes) = run(move || e.store.bill_pdf(id)).await?;
    Ok(pdf_response(&name, bytes))
}

#[derive(Deserialize)]
struct PaymentReq {
    /// cash | upi | card | other
    mode: String,
    /// Gateway payment id / UPI UTR.
    reference: Option<String>,
    /// Must equal the bill total, in paise.
    amount: i64,
}
/// A payment gateway confirms a payment. The amount must match the bill exactly.
async fn record_payment(e: Extension, Path(id): Path<i64>, Json(b): Json<PaymentReq>) -> R<Bill> {
    e.require("payments:write")?;
    let actor = e.actor();
    let provider = e.token.name.clone();
    Ok(Json(
        run(move || {
            e.store.mark_paid(
                &actor,
                id,
                &b.mode,
                b.reference.as_deref(),
                Some(&provider),
                Some(b.amount),
            )
        })
        .await?,
    ))
}

#[derive(Deserialize)]
struct RangeQ {
    from: Option<String>,
    to: Option<String>,
}
async fn sales(e: Extension, Query(q): Query<RangeQ>) -> R<SalesReport> {
    e.require("reports:read")?;
    let (from, to) = range(q.from, q.to);
    Ok(Json(run(move || e.store.sales_report(&from, &to)).await?))
}

async fn credit_notes(e: Extension, Query(q): Query<RangeQ>) -> R<Vec<CreditNote>> {
    e.require("bills:read")?;
    let (from, to) = range(q.from, q.to);
    Ok(Json(run(move || e.store.credit_notes(&from, &to)).await?))
}
