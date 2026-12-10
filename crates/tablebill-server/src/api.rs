//! HTTP API used by TableBill's own screens (`/api/...`) plus the router
//! that ties everything together. The public extension API lives in `ext.rs`.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::stream::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tablebill_core::billing::Discount;
use tablebill_core::model::*;
use tablebill_core::settings::{PrinterTarget, Settings};
use tablebill_core::store::{BillOptions, Store};
use tablebill_core::{events, mail, money, receipt, upi, Error};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

use crate::auth::{Open, User};
use crate::printing::{self, PrintOutcome};
use crate::{assets, ext, net, Shared};

// ---------------------------------------------------------------- errors

pub struct ApiError(pub Error);

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Error::Conflict(_) => StatusCode::CONFLICT,
            Error::Forbidden => StatusCode::FORBIDDEN,
            Error::Unauthorized => StatusCode::UNAUTHORIZED,
            Error::RateLimited(_) => StatusCode::TOO_MANY_REQUESTS,
            Error::Printer(_) | Error::Mail(_) => StatusCode::BAD_GATEWAY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let message = match &self.0 {
            // Don't leak internals; log them instead.
            Error::Db(e) => {
                tracing::error!("database: {e}");
                let m = e.to_string();
                if m.contains("cannot be") || m.contains("can never") {
                    m
                } else {
                    "Something went wrong saving data".into()
                }
            }
            Error::Io(e) => {
                tracing::error!("io: {e}");
                format!("File problem: {e}")
            }
            other => other.to_string(),
        };
        (
            status,
            Json(json!({ "error": self.0.kind(), "message": message })),
        )
            .into_response()
    }
}

pub type R<T> = Result<Json<T>, ApiError>;

/// Run blocking store work off the async threads.
pub async fn run<T: Send + 'static>(
    f: impl FnOnce() -> tablebill_core::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError(Error::Other(e.to_string())))?
        .map_err(ApiError)
}

fn ok() -> Json<Value> {
    Json(json!({ "ok": true }))
}

// ---------------------------------------------------------------- router

pub fn router(state: Shared) -> Router {
    let api = Router::new()
        // start-up, sign-in
        .route("/status", get(status))
        .route("/setup", post(setup))
        .route("/recover", post(recover))
        .route("/login/reset-pin", post(reset_pin))
        .route("/login-users", get(login_users))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/me/pin", post(change_pin))
        .route("/events", get(events_stream))
        .route("/kitchen", get(kitchen_board))
        .route("/kitchen/info", get(kitchen_info))
        .route("/kitchen/{id}/status", post(kitchen_status))
        .route("/devices/request", post(device_request))
        .route("/devices/check", get(device_check))
        .route("/devices", get(list_devices))
        .route("/devices/{id}/approve", post(approve_device))
        .route("/devices/{id}/remove", post(remove_device))
        .route("/devices/certificate/replace", post(replace_certificate))
        // settings & people
        .route("/settings", get(get_settings).put(put_settings))
        .route("/users", get(list_users).post(save_user))
        .route("/audit", get(audit))
        .route("/recovery-key", post(recovery_key))
        .route("/upi/parse", post(upi_parse))
        .route("/printers", get(printers))
        .route("/printers/test", post(printer_test))
        .route("/printers/serial", get(serial_printers))
        // tables & menu
        .route("/tables", get(list_tables).post(save_table))
        .route("/tables/bulk", post(bulk_tables))
        .route("/tables/{id}", delete(delete_table))
        .route("/categories", get(list_categories).post(save_category))
        .route("/categories/{id}", delete(delete_category))
        .route("/menu", get(list_menu).post(save_item))
        .route("/menu/{id}", delete(delete_item))
        .route("/menu/import", post(import_menu))
        // service
        .route("/floor", get(floor))
        .route("/takeaway", post(new_takeaway))
        .route("/tables/{id}/order", get(table_order))
        .route("/tables/{id}/items", post(add_item))
        .route("/tables/{id}/custom", post(add_custom))
        .route("/tables/{id}/guests", post(set_guests))
        .route("/lines/{id}", post(update_line))
        .route("/orders/{id}/move", post(move_order))
        .route("/orders/{id}/merge", post(merge_order))
        .route("/online/orders", post(new_online_order))
        .route("/orders/{id}/void", post(void_order))
        .route("/orders/{id}/kot", post(send_kot))
        .route("/orders/{id}/preview", post(preview_bill))
        .route("/orders/{id}/bill-preview", post(bill_preview_receipt))
        .route("/orders/{id}/bill", post(create_bill))
        // bills
        .route("/bills", get(list_bills))
        .route("/bills/{id}", get(get_bill))
        .route("/bills/{id}/receipt", get(bill_receipt))
        .route("/bills/{id}/print", post(print_bill))
        .route("/bills/{id}/pdf", get(bill_pdf))
        .route("/bills/{id}/save-pdf", post(save_bill_pdf))
        .route("/bills/{id}/pay", post(pay_bill))
        .route("/bills/{id}/pay-split", post(pay_split))
        .route("/bills/{id}/cancel", post(cancel_bill))
        .route("/bills/{id}/email", post(email_bill))
        .route("/bills/{id}/share", post(share_bill))
        .route("/bills/{id}/upi", get(bill_upi))
        .route("/bills/{id}/versions", get(bill_versions))
        .route("/bills/{id}/revise", post(revise_bill))
        .route("/bills/{id}/revise-preview", post(revise_preview))
        .route("/bills/{id}/credit-notes", post(create_credit_note))
        .route("/credit-notes", get(list_credit_notes))
        .route("/credit-notes/{id}/receipt", get(credit_note_receipt))
        .route("/credit-notes/{id}/print", post(print_credit_note))
        .route("/credit-notes/{id}/pdf", get(credit_note_pdf))
        // accounting export
        .route("/accounting/preview", get(accounting_preview))
        .route("/accounting/tally/check", post(tally_check))
        .route("/accounting/tally/send", post(tally_send))
        .route("/accounting/tally/save", post(tally_save))
        .route("/accounting/tally/xml", get(tally_xml))
        .route("/accounting/mark", post(accounting_mark))
        // help, onboarding, practice
        .route("/onboarding/{key}", post(onboarding))
        .route("/help/open-guide", post(open_guide))
        .route("/practice/start", post(practice_start))
        .route("/practice/reset", post(practice_reset))
        // reports
        .route("/reports/sales", get(sales_report))
        .route("/reports/sales/print", post(print_report))
        .route("/reports/sales/receipt", get(report_receipt))
        .route("/reports/sales/csv", get(sales_csv))
        .route("/reports/sales/save", post(save_report))
        // day closing
        .route("/day", get(day_summary))
        .route("/day/opening", post(day_opening))
        .route("/day/cash", post(day_cash))
        .route("/day/close", post(day_close))
        .route("/day/reopen", post(day_reopen))
        .route("/day/closings", get(day_closings))
        .route("/day/receipt", get(day_receipt))
        .route("/day/print", post(day_print))
        // table bookings
        .route("/bookings", get(list_bookings).post(save_booking))
        .route("/bookings/{id}/status", post(booking_status))
        .route("/bookings/{id}/seat", post(seat_booking))
        // backups
        .route("/backups", get(list_backups).post(backup_now))
        .route("/backups/restore", post(restore_backup))
        // extensions (owner manages them here)
        .route("/extensions/catalog", get(ext_catalog))
        .route("/extensions/tokens", get(list_tokens).post(create_token))
        .route("/extensions/tokens/{id}", delete(revoke_token))
        .route(
            "/extensions/webhooks",
            get(list_webhooks).post(create_webhook),
        )
        .route("/extensions/webhooks/{id}", delete(delete_webhook))
        // this computer only
        .route("/system/open", post(system_open))
        .route("/system/reveal", post(system_reveal))
        .route("/system/folders", get(list_folders).post(create_folder))
        .route(
            "/system/data-folder",
            get(data_folder_info).post(move_data_folder),
        )
        .route("/system/data-folder/retry", post(data_folder_retry))
        .route(
            "/system/data-folder/standard",
            post(data_folder_use_standard),
        )
        .nest("/v1", ext::router());

    Router::new()
        .nest("/api", api)
        .fallback(assets::serve)
        .layer(tower_http::limit::RequestBodyLimitLayer::new(
            4 * 1024 * 1024,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// Paths a phone may use before the owner approves it.
fn open_to_unapproved(path: &str) -> bool {
    !path.starts_with("/api/")
        || path == "/api/status"
        || path == "/api/devices/request"
        || path == "/api/devices/check"
        // Extensions authenticate with their own long secret keys.
        || path.starts_with("/api/v1/")
}

pub(crate) fn private_or_local(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
        std::net::IpAddr::V6(v6) => v6.is_loopback(),
    }
}

fn deny(status: StatusCode, kind: &str, message: &str) -> Response {
    (status, Json(json!({ "error": kind, "message": message }))).into_response()
}

/// Every request passes through here first:
/// 1. only this computer and devices on the local network — never the internet;
/// 2. only this computer's own names (stops websites using "DNS rebinding");
/// 3. no form posts from other websites;
/// 4. phones must be approved by the owner before they can use anything;
/// 5. strict security headers on every answer.
async fn guard(State(state): State<Shared>, req: Request, next: Next) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0);
    let Some(peer) = peer else {
        return deny(StatusCode::FORBIDDEN, "forbidden", "Unknown connection");
    };
    if !private_or_local(peer.ip()) {
        tracing::warn!("refused a connection from the internet: {}", peer.ip());
        return deny(
            StatusCode::FORBIDDEN,
            "forbidden",
            "TableBill can only be used on the local network",
        );
    }
    // HTTP/1 sends the address in "Host"; HTTP/2 sends it as ":authority".
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .or_else(|| req.uri().authority().map(|a| a.as_str().to_string()))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let host_only = if host.starts_with('[') {
        host.split(']')
            .next()
            .map(|h| format!("{h}]"))
            .unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    let mut allowed = matches!(host_only.as_str(), "localhost" | "127.0.0.1" | "[::1]");
    let local = peer.ip().is_loopback();
    if !allowed && net::lan_wanted(&state) {
        allowed = net::lan_ips().iter().any(|ip| ip.to_string() == host_only);
    }
    if !allowed || (!local && !net::lan_wanted(&state)) {
        return (StatusCode::MISDIRECTED_REQUEST, "Unknown host").into_response();
    }
    // Cross-site requests: a browser always sends Origin on POST/PUT/DELETE.
    if !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD
    ) {
        if let Some(origin) = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|o| o.to_str().ok())
        {
            let o = origin
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .to_ascii_lowercase();
            if o != host {
                return deny(
                    StatusCode::FORBIDDEN,
                    "forbidden",
                    "Request from another website refused",
                );
            }
        }
    }
    let path = req.uri().path().to_string();
    // The phone set-up page (plain address) asks "does this phone trust the
    // certificate yet?" by loading this. It answers with nothing at all.
    if path == "/tls-check" {
        let mut r = StatusCode::NO_CONTENT.into_response();
        r.headers_mut().insert(
            "cross-origin-resource-policy",
            HeaderValue::from_static("cross-origin"),
        );
        r.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return r;
    }
    // Phones and tablets: owner approval first.
    if !local && !open_to_unapproved(&path) {
        let key = req
            .headers()
            .get("x-tablebill-device")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let ok = match state.store() {
            Some(store) => tokio::task::spawn_blocking(move || store.device_by_key(&key))
                .await
                .ok()
                .and_then(|r| r.ok())
                .flatten()
                .map(|d| d.status == "approved")
                .unwrap_or(false),
            None => false,
        };
        if !ok {
            return deny(
                StatusCode::UNAUTHORIZED,
                "device_not_approved",
                "This device must be approved by the owner first",
            );
        }
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'",
        ),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(self), microphone=(), geolocation=()"),
    );
    if path.starts_with("/api/") {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

fn is_local(peer: &SocketAddr) -> bool {
    peer.ip().is_loopback()
}

// ---------------------------------------------------------------- start-up

#[derive(Serialize)]
struct Status {
    app: &'static str,
    version: &'static str,
    api_version: u32,
    setup: bool,
    locked: bool,
    business_name: String,
    local: bool,
    lan_enabled: bool,
    lan_urls: Vec<String>,
    key_location: Option<tablebill_core::keystore::KeyLocation>,
    data_dir: Option<String>,
    /// This computer: the chosen data folder is missing (drive not plugged in).
    data_missing: Option<String>,
    /// The data is being moved to another folder: wait a moment.
    moving: bool,
    /// For phones: "approved" | "pending" | "none". The main computer: "not_needed".
    device: &'static str,
    /// Encrypted addresses (https) for phones; `lan_urls` are the set-up addresses.
    secure_urls: Vec<String>,
    /// This computer only: the Wi-Fi certificate phones must show.
    certificate: Option<crate::tls::CaInfo>,
}

async fn status(
    State(state): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
) -> R<Status> {
    let store = state.store();
    let local = is_local(&peer);
    let device = if local {
        "not_needed"
    } else {
        let key = headers
            .get("x-tablebill-device")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        match &store {
            Some(s) => {
                let s = s.clone();
                match run(move || s.device_by_key(&key)).await?.map(|d| d.status) {
                    Some(st) if st == "approved" => "approved",
                    Some(st) if st == "pending" => "pending",
                    _ => "none",
                }
            }
            None => "none",
        }
    };
    let approved = local || device == "approved";
    let (setup, name, key_location) = match &store {
        Some(s) => {
            let s2 = s.clone();
            let setup = run(move || s2.is_setup()).await?;
            (setup, s.settings().business.name, Some(s.key_location()))
        }
        None => (false, String::new(), None),
    };
    let lan = net::lan_wanted(&state);
    let certificate = match (&store, local && lan) {
        (Some(s), true) => {
            let s = s.clone();
            tokio::task::spawn_blocking(move || crate::tls::existing(&s).map(|a| a.info))
                .await
                .ok()
                .flatten()
        }
        _ => None,
    };
    Ok(Json(Status {
        app: "TableBill",
        version: tablebill_core::VERSION,
        api_version: tablebill_core::EXTENSION_API_VERSION,
        setup,
        locked: store.is_none(),
        business_name: if approved { name } else { String::new() },
        local,
        lan_enabled: lan,
        lan_urls: if lan {
            net::lan_urls(state.port)
        } else {
            Vec::new()
        },
        key_location: if local { key_location } else { None },
        data_dir: if local {
            Some(state.data_dir().to_string_lossy().to_string())
        } else {
            None
        },
        data_missing: if local {
            state
                .data_missing
                .read()
                .unwrap()
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
        } else {
            None
        },
        moving: state.moving_now.load(std::sync::atomic::Ordering::SeqCst),
        device,
        secure_urls: if lan {
            net::secure_urls(state.port)
        } else {
            Vec::new()
        },
        certificate,
    }))
}

#[derive(Deserialize)]
struct SetupReq {
    business_name: String,
    owner_name: String,
    pin: String,
}

async fn setup(
    Open { store }: Open,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(b): Json<SetupReq>,
) -> R<Value> {
    if !is_local(&peer) {
        return Err(ApiError(Error::invalid(
            "Set up TableBill on the main computer first",
        )));
    }
    let s = store.clone();
    let pin = b.pin.clone();
    let result = run(move || s.setup(&b.business_name, &b.owner_name, &b.pin)).await?;
    let s = store.clone();
    let uid = result.user.id;
    let (token, user) = run(move || s.login(uid, &pin, "Main computer")).await?;
    Ok(Json(
        json!({ "token": token, "user": user, "recovery_key": result.recovery_key }),
    ))
}

#[derive(Deserialize)]
struct RecoverReq {
    recovery_key: String,
}

async fn recover(
    State(state): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(b): Json<RecoverReq>,
) -> R<Value> {
    if !is_local(&peer) {
        return Err(ApiError(Error::Forbidden));
    }
    if state.store().is_some() {
        return Err(ApiError(Error::Conflict("TableBill is not locked".into())));
    }
    state.limiter.check(peer.ip())?;
    let dir = state.data_dir();
    match run(move || Store::open_with_recovery_key(&dir, &b.recovery_key)).await {
        Ok(store) => {
            state.limiter.success(peer.ip());
            crate::attach_store(&state, store);
            Ok(ok())
        }
        Err(e) => {
            state.limiter.fail(peer.ip());
            Err(e)
        }
    }
}

async fn login_users(Open { store }: Open) -> R<Vec<Value>> {
    let users = run(move || store.login_users()).await?;
    Ok(Json(
        users
            .into_iter()
            .map(|u| json!({ "id": u.id, "name": u.name }))
            .collect(),
    ))
}

#[derive(Deserialize)]
struct LoginReq {
    user_id: i64,
    pin: String,
    #[serde(default)]
    device: String,
}

async fn login(
    State(state): State<Shared>,
    Open { store }: Open,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(b): Json<LoginReq>,
) -> R<Value> {
    state.limiter.check(peer.ip())?;
    state.limiter.check_user(b.user_id)?;
    let device = if b.device.is_empty() {
        peer.ip().to_string()
    } else {
        format!("{} ({})", b.device, peer.ip())
    };
    let uid = b.user_id;
    match run(move || store.login(b.user_id, &b.pin, &device)).await {
        Ok((token, user)) => {
            state.limiter.success(peer.ip());
            state.limiter.success_user(uid);
            Ok(Json(json!({ "token": token, "user": user })))
        }
        Err(e) => {
            state.limiter.fail(peer.ip());
            state.limiter.fail_user(uid);
            Err(e)
        }
    }
}

async fn logout(u: User, headers: axum::http::HeaderMap) -> R<Value> {
    if let Some(t) = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
    {
        let t = t.to_string();
        let s = u.store.clone();
        run(move || s.logout(&t)).await?;
    }
    Ok(ok())
}

async fn me(u: User) -> R<Value> {
    Ok(Json(
        json!({ "user": { "id": u.actor.user_id, "name": u.actor.name, "role": u.actor.role }, "local": u.local }),
    ))
}

#[derive(Deserialize)]
struct PinReq {
    old_pin: String,
    new_pin: String,
}
async fn change_pin(u: User, Json(b): Json<PinReq>) -> R<Value> {
    run(move || u.store.change_own_pin(&u.actor, &b.old_pin, &b.new_pin)).await?;
    Ok(ok())
}

/// Live updates. Uses Server-Sent Events; the screen reads it with fetch()
/// so the sign-in token stays in a header, never in the address.
async fn events_stream(
    State(state): State<Shared>,
    _u: User,
) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = state.events.subscribe();
    let stream = BroadcastStream::new(rx)
        .filter_map(|m| m.ok())
        .map(|m| Ok(SseEvent::default().data(m)));
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

// ---------------------------------------------------------------- settings & people

async fn get_settings(u: User) -> R<Settings> {
    Ok(Json(u.store.settings().redacted()))
}

async fn put_settings(u: User, Json(s): Json<Settings>) -> R<Settings> {
    let saved = run(move || u.store.save_settings(&u.actor, s)).await?;
    Ok(Json(saved.redacted()))
}

async fn list_users(u: User) -> R<Vec<User_>> {
    let users = run(move || u.store.users(&u.actor)).await?;
    Ok(Json(users))
}
type User_ = tablebill_core::model::User;

#[derive(Deserialize)]
struct SaveUserReq {
    id: Option<i64>,
    name: String,
    role: Role,
    pin: Option<String>,
    #[serde(default = "yes")]
    active: bool,
}
fn yes() -> bool {
    true
}
async fn save_user(u: User, Json(b): Json<SaveUserReq>) -> R<User_> {
    Ok(Json(
        run(move || {
            u.store
                .save_user(&u.actor, b.id, &b.name, b.role, b.pin.as_deref(), b.active)
        })
        .await?,
    ))
}

#[derive(Deserialize)]
struct LimitQ {
    limit: Option<i64>,
}
async fn audit(u: User, Query(q): Query<LimitQ>) -> R<Vec<AuditEntry>> {
    Ok(Json(
        run(move || u.store.audit_log(&u.actor, q.limit.unwrap_or(500))).await?,
    ))
}

#[derive(Deserialize)]
struct PinOnly {
    pin: String,
}
async fn recovery_key(u: User, Json(b): Json<PinOnly>) -> R<Value> {
    if !u.local {
        return Err(ApiError(Error::invalid(
            "The recovery key can only be shown on the main computer",
        )));
    }
    let key = run(move || u.store.recovery_key(&u.actor, &b.pin)).await?;
    Ok(Json(json!({ "recovery_key": key })))
}

#[derive(Deserialize)]
struct TextReq {
    text: String,
}
async fn upi_parse(_u: User, Json(b): Json<TextReq>) -> R<Value> {
    match upi::parse_upi_link(&b.text) {
        Some((vpa, name)) => Ok(Json(json!({ "vpa": vpa, "payee_name": name }))),
        None => Err(ApiError(Error::invalid("This QR is not a UPI payment QR"))),
    }
}

async fn printers(_u: User) -> R<Vec<String>> {
    Ok(Json(
        run(|| Ok(tablebill_core::print::list_system_printers())).await?,
    ))
}

#[derive(Deserialize)]
struct PrinterTestReq {
    target: PrinterTarget,
}
async fn printer_test(u: User, Json(b): Json<PrinterTestReq>) -> R<PrintOutcome> {
    let s = u.store.settings();
    let r = receipt::Receipt {
        columns: s.printing.columns(),
        paper_width_mm: s.printing.paper_width_mm,
        blocks: vec![
            receipt::Block::Text {
                text: "TableBill".into(),
                align: receipt::Align::Center,
                bold: true,
                big: true,
            },
            receipt::Block::Text {
                text: "Printer test".into(),
                align: receipt::Align::Center,
                bold: false,
                big: false,
            },
            receipt::Block::Rule { ch: '-' },
            receipt::Block::Pre {
                text: "1234567890"
                    .repeat(12)
                    .chars()
                    .take(s.printing.columns())
                    .collect(),
                bold: false,
            },
            receipt::Block::Text {
                text: format!(
                    "{} mm paper, {} characters per line. The line above should just fit.",
                    s.printing.paper_width_mm,
                    s.printing.columns()
                ),
                align: receipt::Align::Left,
                bold: false,
                big: false,
            },
            receipt::Block::Qr {
                data: "https://github.com/neel28sarkar/tablebill".into(),
            },
            receipt::Block::Rule { ch: '-' },
        ],
    };
    Ok(Json(
        printing::print(&s, b.target, r, 1, "TableBill test").await,
    ))
}

// ---------------------------------------------------------------- tables & menu

#[derive(Deserialize)]
struct AllQ {
    all: Option<String>,
}
impl AllQ {
    fn all(&self) -> bool {
        matches!(self.all.as_deref(), Some("1" | "true" | "yes"))
    }
}

async fn list_tables(u: User, Query(q): Query<AllQ>) -> R<Vec<DiningTable>> {
    Ok(Json(run(move || u.store.tables(q.all())).await?))
}
async fn save_table(u: User, Json(t): Json<DiningTable>) -> R<DiningTable> {
    Ok(Json(run(move || u.store.save_table(&u.actor, &t)).await?))
}
#[derive(Deserialize)]
struct BulkTables {
    count: i64,
    seats: i64,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    section: String,
}
async fn bulk_tables(u: User, Json(b): Json<BulkTables>) -> R<Vec<DiningTable>> {
    Ok(Json(
        run(move || {
            u.store
                .add_tables(&u.actor, b.count, b.seats, &b.prefix, &b.section)
        })
        .await?,
    ))
}
async fn delete_table(u: User, Path(id): Path<i64>) -> R<Value> {
    run(move || u.store.delete_table(&u.actor, id)).await?;
    Ok(ok())
}
async fn list_categories(u: User, Query(q): Query<AllQ>) -> R<Vec<Category>> {
    Ok(Json(run(move || u.store.categories(q.all())).await?))
}
async fn save_category(u: User, Json(c): Json<Category>) -> R<Category> {
    Ok(Json(
        run(move || u.store.save_category(&u.actor, &c)).await?,
    ))
}
async fn delete_category(u: User, Path(id): Path<i64>) -> R<Value> {
    run(move || u.store.delete_category(&u.actor, id)).await?;
    Ok(ok())
}
async fn list_menu(u: User, Query(q): Query<AllQ>) -> R<Vec<MenuItem>> {
    Ok(Json(run(move || u.store.menu(q.all())).await?))
}
async fn save_item(u: User, Json(i): Json<MenuItem>) -> R<MenuItem> {
    Ok(Json(run(move || u.store.save_item(&u.actor, &i)).await?))
}
async fn delete_item(u: User, Path(id): Path<i64>) -> R<Value> {
    run(move || u.store.delete_item(&u.actor, id)).await?;
    Ok(ok())
}
#[derive(Deserialize)]
struct CsvReq {
    csv: String,
}
async fn import_menu(u: User, Json(b): Json<CsvReq>) -> R<Value> {
    let n = run(move || u.store.import_menu_csv(&u.actor, &b.csv)).await?;
    Ok(Json(json!({ "imported": n })))
}

// ---------------------------------------------------------------- service

async fn floor(u: User) -> R<Vec<TableStatus>> {
    Ok(Json(run(move || u.store.floor()).await?))
}
async fn new_takeaway(u: User) -> R<Order> {
    Ok(Json(run(move || u.store.new_takeaway(&u.actor)).await?))
}
async fn table_order(u: User, Path(id): Path<i64>) -> R<Option<Order>> {
    Ok(Json(run(move || u.store.open_order_for_table(id)).await?))
}
#[derive(Deserialize)]
struct AddItemReq {
    item_id: i64,
    #[serde(default)]
    portion: String,
    #[serde(default = "one")]
    qty: i64,
    #[serde(default)]
    note: String,
    #[serde(default)]
    addons: Vec<String>,
}
fn one() -> i64 {
    1
}
async fn add_item(u: User, Path(table): Path<i64>, Json(b): Json<AddItemReq>) -> R<Order> {
    Ok(Json(
        run(move || {
            u.store.add_item(
                &u.actor, table, b.item_id, &b.portion, b.qty, &b.note, &b.addons,
            )
        })
        .await?,
    ))
}
#[derive(Deserialize)]
struct MergeReq {
    /// The other table's order, whose items move into this one.
    from_order: i64,
}
async fn merge_order(u: User, Path(id): Path<i64>, Json(b): Json<MergeReq>) -> R<Order> {
    Ok(Json(
        run(move || u.store.merge_orders(&u.actor, b.from_order, id)).await?,
    ))
}
#[derive(Deserialize)]
struct OnlineReq {
    platform: String,
    order_ref: String,
}
async fn new_online_order(u: User, Json(b): Json<OnlineReq>) -> R<Order> {
    Ok(Json(
        run(move || {
            u.store
                .new_online_order(&u.actor, &b.platform, &b.order_ref)
        })
        .await?,
    ))
}
#[derive(Deserialize)]
struct CustomReq {
    name: String,
    price: i64,
    #[serde(default = "one")]
    qty: i64,
}
async fn add_custom(u: User, Path(table): Path<i64>, Json(b): Json<CustomReq>) -> R<Order> {
    Ok(Json(
        run(move || {
            u.store
                .add_custom_item(&u.actor, table, &b.name, b.price, b.qty)
        })
        .await?,
    ))
}
#[derive(Deserialize)]
struct GuestsReq {
    guests: Option<i64>,
}
async fn set_guests(u: User, Path(table): Path<i64>, Json(b): Json<GuestsReq>) -> R<Order> {
    Ok(Json(
        run(move || u.store.set_guests(&u.actor, table, b.guests)).await?,
    ))
}
#[derive(Deserialize)]
struct LineReq {
    qty: Option<i64>,
    note: Option<String>,
    discount: Option<Discount>,
}
async fn update_line(u: User, Path(id): Path<i64>, Json(b): Json<LineReq>) -> R<Order> {
    let order = run(move || {
        let mut order = None;
        if let Some(n) = b.note {
            order = Some(u.store.set_line_note(&u.actor, id, &n)?);
        }
        if let Some(d) = b.discount {
            order = Some(u.store.set_line_discount(&u.actor, id, d)?);
        }
        if let Some(q) = b.qty {
            order = Some(u.store.set_line_qty(&u.actor, id, q)?);
        }
        order.ok_or_else(|| Error::invalid("Nothing to change"))
    })
    .await?;
    Ok(Json(order))
}
#[derive(Deserialize)]
struct MoveReq {
    table_id: i64,
}
async fn move_order(u: User, Path(id): Path<i64>, Json(b): Json<MoveReq>) -> R<Order> {
    Ok(Json(
        run(move || u.store.move_order(&u.actor, id, b.table_id)).await?,
    ))
}
#[derive(Deserialize)]
struct ReasonReq {
    #[serde(default)]
    reason: String,
}
async fn void_order(u: User, Path(id): Path<i64>, Json(b): Json<ReasonReq>) -> R<Value> {
    run(move || u.store.void_order(&u.actor, id, &b.reason)).await?;
    Ok(ok())
}
async fn send_kot(u: User, Path(id): Path<i64>) -> R<Value> {
    let s = u.store.settings();
    let store = u.store.clone();
    let actor = u.actor.clone();
    let r = run(move || store.send_kot(&actor, id)).await?;
    match r {
        None => Ok(Json(json!({ "nothing_new": true }))),
        Some(_) if s.features.kitchen_screen && !s.features.kot_print => {
            Ok(Json(json!({ "ok": true, "kitchen_screen": true })))
        }
        Some(r) => {
            let out =
                printing::print(&s, printing::kitchen_target(&s), r, 1, "TableBill KOT").await;
            Ok(Json(serde_json::to_value(out).unwrap_or_default()))
        }
    }
}
async fn preview_bill(
    u: User,
    Path(id): Path<i64>,
    Json(o): Json<BillOptions>,
) -> R<tablebill_core::billing::Totals> {
    Ok(Json(run(move || u.store.preview_bill(id, &o)).await?))
}
/// The bill as it will print, before it is made (print preview).
async fn bill_preview_receipt(
    u: User,
    Path(id): Path<i64>,
    Json(o): Json<BillOptions>,
) -> R<receipt::Receipt> {
    Ok(Json(
        run(move || u.store.bill_preview_receipt(&u.actor, id, &o)).await?,
    ))
}
#[derive(Deserialize)]
struct CreateBillReq {
    #[serde(flatten)]
    opts: BillOptions,
    #[serde(default = "yes")]
    print: bool,
}
async fn create_bill(u: User, Path(id): Path<i64>, Json(b): Json<CreateBillReq>) -> R<Value> {
    let s = u.store.settings();
    let store = u.store.clone();
    let actor = u.actor.clone();
    let bill = run(move || store.create_bill(&actor, id, &b.opts)).await?;
    let print = if b.print {
        Some(do_print_bill(&u.store, &s, bill.id).await?)
    } else {
        None
    };
    Ok(Json(json!({ "bill": bill, "print": print })))
}

async fn do_print_bill(
    store: &Arc<Store>,
    s: &Settings,
    bill_id: i64,
) -> Result<PrintOutcome, ApiError> {
    let st = store.clone();
    let r = run(move || st.bill_receipt(bill_id, true)).await?;
    let num = store.bill(bill_id).map(|b| b.number).unwrap_or_default();
    Ok(printing::print(
        s,
        s.printing.bill_printer.clone(),
        r,
        s.printing.bill_copies,
        &format!("Bill {num}"),
    )
    .await)
}

// ---------------------------------------------------------------- bills

#[derive(Deserialize)]
struct BillsQ {
    from: Option<String>,
    to: Option<String>,
    status: Option<String>,
    q: Option<String>,
    limit: Option<i64>,
}
async fn list_bills(u: User, Query(q): Query<BillsQ>) -> R<Vec<Bill>> {
    Ok(Json(
        run(move || {
            if let Some(text) = q.q.filter(|t| !t.trim().is_empty()) {
                return u.store.search_bills(&text, q.limit.unwrap_or(100));
            }
            let (from, to) = range(q.from, q.to);
            u.store
                .bills(&from, &to, q.status.as_deref(), q.limit.unwrap_or(500))
        })
        .await?,
    ))
}

/// Default range: today.
pub fn range(from: Option<String>, to: Option<String>) -> (String, String) {
    let today = chrono::Local::now().date_naive();
    let start = today
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_local_timezone(chrono::Local)
        .single();
    let start = start
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, false))
        .unwrap_or_default();
    let end = (today + chrono::Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_local_timezone(chrono::Local)
        .single()
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, false))
        .unwrap_or_default();
    (
        from.filter(|f| !f.is_empty()).unwrap_or(start),
        to.filter(|t| !t.is_empty()).unwrap_or(end),
    )
}

async fn get_bill(u: User, Path(id): Path<i64>) -> R<Bill> {
    Ok(Json(run(move || u.store.bill(id)).await?))
}
async fn bill_receipt(u: User, Path(id): Path<i64>) -> R<receipt::Receipt> {
    Ok(Json(run(move || u.store.bill_receipt(id, false)).await?))
}
async fn print_bill(u: User, Path(id): Path<i64>) -> R<PrintOutcome> {
    let s = u.store.settings();
    Ok(Json(do_print_bill(&u.store, &s, id).await?))
}
async fn bill_pdf(u: User, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (name, bytes) = run(move || u.store.bill_pdf(id)).await?;
    Ok(pdf_response(&name, bytes))
}
pub fn pdf_response(name: &str, bytes: Vec<u8>) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, "application/pdf")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .body(Body::from(bytes))
        .unwrap()
}
async fn save_bill_pdf(u: User, Path(id): Path<i64>) -> R<Value> {
    let path = run(move || {
        let (name, bytes) = u.store.bill_pdf(id)?;
        u.store.save_export("Bills", &name, &bytes)
    })
    .await?;
    Ok(Json(json!({ "path": path.to_string_lossy() })))
}
#[derive(Deserialize)]
struct PayReq {
    mode: String,
    reference: Option<String>,
}
async fn pay_bill(u: User, Path(id): Path<i64>, Json(b): Json<PayReq>) -> R<Bill> {
    Ok(Json(
        run(move || {
            u.store
                .mark_paid(&u.actor, id, &b.mode, b.reference.as_deref(), None, None)
        })
        .await?,
    ))
}
#[derive(Deserialize)]
struct PaySplitReq {
    parts: Vec<PaymentPart>,
}
async fn pay_split(u: User, Path(id): Path<i64>, Json(b): Json<PaySplitReq>) -> R<Bill> {
    Ok(Json(
        run(move || u.store.pay_split(&u.actor, id, b.parts)).await?,
    ))
}

// ---------------- day closing ----------------

#[derive(Deserialize)]
struct DayQ {
    day: Option<String>,
}
fn day_or_today(store: &Store, day: Option<String>) -> String {
    day.filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| store.business_day())
}
async fn day_summary(u: User, Query(q): Query<DayQ>) -> R<Value> {
    let today = u.store.business_day();
    let day = day_or_today(&u.store, q.day);
    let sum = run(move || u.store.day_summary(&day)).await?;
    Ok(Json(json!({ "today": today, "summary": sum })))
}
#[derive(Deserialize)]
struct AmountReq {
    amount: i64,
}
async fn day_opening(u: User, Json(b): Json<AmountReq>) -> R<DaySummary> {
    Ok(Json(
        run(move || u.store.set_opening_cash(&u.actor, b.amount)).await?,
    ))
}
#[derive(Deserialize)]
struct CashReq {
    kind: String,
    amount: i64,
    #[serde(default)]
    reason: String,
}
async fn day_cash(u: User, Json(b): Json<CashReq>) -> R<DaySummary> {
    Ok(Json(
        run(move || u.store.cash_move(&u.actor, &b.kind, b.amount, &b.reason)).await?,
    ))
}
#[derive(Deserialize)]
struct CloseDayReq {
    day: String,
    counted_cash: Option<i64>,
    #[serde(default)]
    note: String,
}
async fn day_close(u: User, Json(b): Json<CloseDayReq>) -> R<DaySummary> {
    Ok(Json(
        run(move || u.store.close_day(&u.actor, &b.day, b.counted_cash, &b.note)).await?,
    ))
}
#[derive(Deserialize)]
struct ReopenDayReq {
    day: String,
    #[serde(default)]
    reason: String,
}
async fn day_reopen(u: User, Json(b): Json<ReopenDayReq>) -> R<DaySummary> {
    Ok(Json(
        run(move || u.store.reopen_day(&u.actor, &b.day, &b.reason)).await?,
    ))
}
async fn day_closings(u: User) -> R<Value> {
    let rows = run(move || u.store.day_closings(60)).await?;
    Ok(Json(json!(rows
        .into_iter()
        .map(|(day, c)| json!({ "day": day, "closed": c }))
        .collect::<Vec<_>>())))
}
async fn day_receipt(u: User, Query(q): Query<DayQ>) -> R<receipt::Receipt> {
    let day = day_or_today(&u.store, q.day);
    Ok(Json(run(move || u.store.day_receipt(&day)).await?))
}
async fn day_print(u: User, Query(q): Query<DayQ>) -> R<PrintOutcome> {
    let s = u.store.settings();
    let day = day_or_today(&u.store, q.day);
    let st = u.store.clone();
    let r = run(move || st.day_receipt(&day)).await?;
    Ok(Json(
        printing::print(
            &s,
            s.printing.bill_printer.clone(),
            r,
            1,
            "TableBill day closing",
        )
        .await,
    ))
}

// ---------------- table bookings ----------------

async fn list_bookings(u: User, Query(q): Query<DayQ>) -> R<Vec<Reservation>> {
    let day = q
        .day
        .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
    Ok(Json(run(move || u.store.reservations(&day)).await?))
}
async fn save_booking(u: User, Json(r): Json<Reservation>) -> R<Reservation> {
    Ok(Json(
        run(move || u.store.save_reservation(&u.actor, &r)).await?,
    ))
}
#[derive(Deserialize)]
struct BookingStatusReq {
    status: String,
}
async fn booking_status(
    u: User,
    Path(id): Path<i64>,
    Json(b): Json<BookingStatusReq>,
) -> R<Reservation> {
    Ok(Json(
        run(move || u.store.set_reservation_status(&u.actor, id, &b.status)).await?,
    ))
}
#[derive(Deserialize)]
struct SeatReq {
    table_id: Option<i64>,
}
async fn seat_booking(u: User, Path(id): Path<i64>, Json(b): Json<SeatReq>) -> R<Order> {
    Ok(Json(
        run(move || u.store.seat_reservation(&u.actor, id, b.table_id)).await?,
    ))
}

async fn cancel_bill(u: User, Path(id): Path<i64>, Json(b): Json<ReasonReq>) -> R<Bill> {
    Ok(Json(
        run(move || u.store.cancel_bill(&u.actor, id, &b.reason)).await?,
    ))
}
#[derive(Deserialize)]
struct EmailReq {
    to: String,
}
async fn email_bill(u: User, Path(id): Path<i64>, Json(b): Json<EmailReq>) -> R<Value> {
    run(move || {
        let s = u.store.settings();
        let bill = u.store.bill(id)?;
        let (name, bytes) = u.store.bill_pdf(id)?;
        let body = format!(
            "Dear guest,\n\nThank you for dining at {}. Your bill {} for ₹{} is attached.\n\n{}\n",
            s.business.name,
            bill.number,
            money::format(bill.total),
            s.business.footer
        );
        mail::send(
            &s.email,
            mail::OutgoingMail {
                to: &b.to,
                subject: &format!("Your bill {} from {}", bill.number, s.business.name),
                body: &body,
                attachment_name: &name,
                attachment: bytes,
            },
        )
    })
    .await?;
    Ok(ok())
}

#[derive(Deserialize)]
struct ShareReq {
    /// "whatsapp" (more channels can be added by extensions).
    channel: String,
    #[serde(default)]
    phone: String,
}
/// If a messaging extension is installed it sends the bill; otherwise we
/// prepare a WhatsApp chat with the bill summary for the cashier to send.
async fn share_bill(u: User, Path(id): Path<i64>, Json(b): Json<ShareReq>) -> R<Value> {
    let phone: String = b.phone.chars().filter(|c| c.is_ascii_digit()).collect();
    let phone = if phone.len() == 10 {
        format!("91{phone}")
    } else {
        phone
    };
    let store = u.store.clone();
    let channel = b.channel.to_lowercase();
    let out = run(move || {
        let s = store.settings();
        let bill = store.bill(id)?;
        if store.has_subscriber("bill.share_requested") {
            store.emit(
                "bill.share_requested",
                json!({ "channel": channel, "phone": phone, "bill": bill, "pdf_path": format!("/api/v1/bills/{id}/pdf") }),
            );
            return Ok(json!({ "handled_by_extension": true }));
        }
        if channel != "whatsapp" {
            return Err(Error::invalid("No extension is installed for this channel"));
        }
        let mut msg = format!(
            "*{}*\nBill {} · Table {}\n{}\n",
            s.business.name,
            bill.number,
            bill.table_name,
            receipt::display_time(&bill.created_at)
        );
        for l in &bill.lines {
            let name = if l.portion.is_empty() { l.name.clone() } else { format!("{} ({})", l.name, l.portion) };
            msg.push_str(&format!("{} x {} = ₹{}\n", l.qty, name, money::format(l.amount)));
        }
        if bill.item_discount + bill.discount != 0 {
            msg.push_str(&format!("Discount: -₹{}\n", money::format(bill.item_discount + bill.discount)));
        }
        if bill.service_charge != 0 {
            msg.push_str(&format!("Service charge: ₹{}\n", money::format(bill.service_charge)));
        }
        if bill.cgst + bill.sgst != 0 {
            msg.push_str(&format!("GST: ₹{}\n", money::format(bill.cgst + bill.sgst)));
        }
        msg.push_str(&format!("*Total: ₹{}*\n", money::format(bill.total)));
        if bill.status == BillStatus::Unpaid && upi::is_valid_vpa(&s.upi.vpa) {
            msg.push_str(&format!("Pay by UPI to {} (note: Bill {})\n", s.upi.vpa, bill.number));
        }
        if !s.business.footer.is_empty() {
            msg.push_str(&format!("\n{}", s.business.footer));
        }
        let enc: String = percent_encode(&msg);
        let url = if phone.is_empty() { format!("https://wa.me/?text={enc}") } else { format!("https://wa.me/{phone}?text={enc}") };
        Ok(json!({ "whatsapp_url": url, "message": msg }))
    })
    .await?;
    Ok(Json(out))
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn bill_upi(u: User, Path(id): Path<i64>) -> R<Value> {
    let out = run(move || {
        let s = u.store.settings();
        let bill = u.store.bill(id)?;
        if !upi::is_valid_vpa(&s.upi.vpa) {
            return Err(Error::invalid("Add your UPI ID in Settings → Payments"));
        }
        let payee = if s.upi.payee_name.is_empty() {
            s.business.name.clone()
        } else {
            s.upi.payee_name.clone()
        };
        let link = upi::payment_link(
            &s.upi.vpa,
            &payee,
            bill.total,
            &bill.number,
            &s.upi.mcc,
            s.upi.merchant,
        );
        let svg = upi::qr_svg(&link)?;
        Ok(json!({ "link": link, "svg": svg, "vpa": s.upi.vpa, "amount": bill.total }))
    })
    .await?;
    Ok(Json(out))
}

// ---------------------------------------------------------------- reports

#[derive(Deserialize)]
struct RangeQ {
    from: Option<String>,
    to: Option<String>,
}
async fn sales_report(u: User, Query(q): Query<RangeQ>) -> R<SalesReport> {
    let (from, to) = range(q.from, q.to);
    Ok(Json(run(move || u.store.sales_report(&from, &to)).await?))
}
async fn report_receipt(u: User, Query(q): Query<RangeQ>) -> R<receipt::Receipt> {
    let (from, to) = range(q.from, q.to);
    let s = u.store.settings();
    let st = u.store.clone();
    let rep = run(move || st.sales_report(&from, &to)).await?;
    Ok(Json(receipt::report(&s, &rep, "SALES REPORT")))
}
async fn print_report(u: User, Query(q): Query<RangeQ>) -> R<PrintOutcome> {
    let (from, to) = range(q.from, q.to);
    let s = u.store.settings();
    let st = u.store.clone();
    let rep = run(move || st.sales_report(&from, &to)).await?;
    let r = receipt::report(&s, &rep, "SALES REPORT");
    Ok(Json(
        printing::print(
            &s,
            s.printing.bill_printer.clone(),
            r,
            1,
            "TableBill report",
        )
        .await,
    ))
}
async fn sales_csv(u: User, Query(q): Query<RangeQ>) -> Result<Response, ApiError> {
    let (from, to) = range(q.from, q.to);
    let name = report_name(&from, &to);
    let csv = run(move || u.store.bills_csv(&from, &to)).await?;
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .body(Body::from(format!("\u{feff}{csv}")))
        .unwrap())
}
/// Last day covered by a range whose end is exclusive (midnight after the last day).
fn last_day(to: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(to)
        .map(|d| {
            (d - chrono::Duration::seconds(1))
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_else(|_| to.chars().take(10).collect())
}

fn report_name(from: &str, to: &str) -> String {
    format!(
        "{}_Sales_{}_to_{}.csv",
        chrono::Local::now().format("%Y-%m-%d"),
        &from[..from.len().min(10)],
        last_day(to)
    )
}
async fn save_report(u: User, Query(q): Query<RangeQ>) -> R<Value> {
    let (from, to) = range(q.from, q.to);
    let name = report_name(&from, &to);
    let path = run(move || {
        let csv = u.store.bills_csv(&from, &to)?;
        u.store
            .save_export("Reports", &name, format!("\u{feff}{csv}").as_bytes())
    })
    .await?;
    Ok(Json(json!({ "path": path.to_string_lossy() })))
}

// ---------------------------------------------------------------- backups

async fn list_backups(u: User) -> R<Value> {
    if !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    let s = u.store.clone();
    let list = run(move || s.backups()).await?;
    let dir = u
        .store
        .backup_dir()
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(Json(json!({ "folder": dir, "backups": list })))
}
async fn backup_now(u: User) -> R<Value> {
    if !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    let p = run(move || u.store.backup_now()).await?;
    Ok(Json(json!({ "path": p.to_string_lossy() })))
}
#[derive(Deserialize)]
struct RestoreReq {
    name: String,
}
async fn restore_backup(u: User, Json(b): Json<RestoreReq>) -> R<Value> {
    if !u.local {
        return Err(ApiError(Error::invalid(
            "Restore can only be done on the main computer",
        )));
    }
    run(move || u.store.restore_backup(&u.actor, &b.name)).await?;
    Ok(ok())
}

// ---------------------------------------------------------------- extensions

async fn ext_catalog(_u: User) -> R<Value> {
    Ok(Json(json!({
        "scopes": SCOPES.iter().map(|(k, v)| json!({ "id": k, "label": v })).collect::<Vec<_>>(),
        "events": events::EVENT_NAMES.iter().map(|(k, v)| json!({ "id": k, "label": v })).collect::<Vec<_>>(),
        "api_version": tablebill_core::EXTENSION_API_VERSION,
    })))
}
async fn list_tokens(u: User) -> R<Vec<ApiToken>> {
    Ok(Json(run(move || u.store.api_tokens(&u.actor)).await?))
}
#[derive(Deserialize)]
struct TokenReq {
    name: String,
    scopes: Vec<String>,
}
async fn create_token(u: User, Json(b): Json<TokenReq>) -> R<Value> {
    let (t, raw) = run(move || u.store.create_api_token(&u.actor, &b.name, &b.scopes)).await?;
    Ok(Json(json!({ "token": t, "secret": raw })))
}
async fn revoke_token(u: User, Path(id): Path<i64>) -> R<Value> {
    run(move || u.store.revoke_api_token(&u.actor, id)).await?;
    Ok(ok())
}
async fn list_webhooks(u: User) -> R<Vec<Webhook>> {
    Ok(Json(run(move || u.store.webhooks(&u.actor)).await?))
}
#[derive(Deserialize)]
struct WebhookReq {
    name: String,
    url: String,
    events: Vec<String>,
}
async fn create_webhook(u: User, Json(b): Json<WebhookReq>) -> R<Value> {
    let (w, secret) =
        run(move || u.store.create_webhook(&u.actor, &b.name, &b.url, &b.events)).await?;
    Ok(Json(json!({ "webhook": w, "secret": secret })))
}
async fn delete_webhook(u: User, Path(id): Path<i64>) -> R<Value> {
    run(move || u.store.delete_webhook(&u.actor, id)).await?;
    Ok(ok())
}

// ---------------------------------------------------------------- this computer

#[derive(Deserialize)]
struct UrlReq {
    url: String,
}
/// Open WhatsApp / email links in the computer's default app (the desktop
/// window cannot open them itself). Only from this computer, only safe links.
async fn system_open(u: User, Json(b): Json<UrlReq>) -> R<Value> {
    if !u.local {
        return Err(ApiError(Error::Forbidden));
    }
    let allowed = [
        "https://wa.me/",
        "https://api.whatsapp.com/",
        "mailto:",
        "https://github.com/neel28sarkar/tablebill",
        "https://neel28sarkar.github.io/tablebill",
    ];
    if !allowed.iter().any(|p| b.url.starts_with(p)) || b.url.contains(['\n', '\r', '"']) {
        return Err(ApiError(Error::invalid("This link cannot be opened")));
    }
    run(move || open::that_detached(&b.url).map_err(|e| Error::Other(e.to_string()))).await?;
    Ok(ok())
}

#[derive(Deserialize)]
struct RevealReq {
    /// "exports" | "backups" | "bills" | "reports"
    folder: String,
}
async fn system_reveal(u: User, Json(b): Json<RevealReq>) -> R<Value> {
    if !u.local {
        return Err(ApiError(Error::Forbidden));
    }
    let dir = match b.folder.as_str() {
        "backups" => u.store.backup_dir()?,
        "bills" => u.store.export_dir()?.join("Bills"),
        "reports" => u.store.export_dir()?.join("Reports"),
        _ => u.store.export_dir()?,
    };
    std::fs::create_dir_all(&dir).map_err(|e| ApiError(Error::Io(e)))?;
    run(move || open::that_detached(&dir).map_err(|e| Error::Other(e.to_string()))).await?;
    Ok(ok())
}

// ---------------------------------------------------------------- revisions & credit notes

async fn bill_versions(u: User, Path(id): Path<i64>) -> R<Value> {
    let out = run(move || {
        let versions = u.store.bill_versions(id)?;
        let latest = versions
            .last()
            .cloned()
            .ok_or_else(|| Error::not_found("Bill not found"))?;
        let blocker = u.store.revise_blocker(&u.actor, &latest);
        let credit_notes = u.store.credit_notes_for_bill(id)?;
        Ok(json!({ "versions": versions, "credit_notes": credit_notes, "revise_blocker": blocker }))
    })
    .await?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct ReviseReq {
    #[serde(flatten)]
    input: tablebill_core::store::ReviseInput,
    #[serde(default = "yes")]
    print: bool,
}
async fn revise_bill(u: User, Path(id): Path<i64>, Json(b): Json<ReviseReq>) -> R<Value> {
    let s = u.store.settings();
    let store = u.store.clone();
    let actor = u.actor.clone();
    let bill = run(move || store.revise_bill(&actor, id, &b.input)).await?;
    let print = if b.print {
        Some(do_print_bill(&u.store, &s, bill.id).await?)
    } else {
        None
    };
    Ok(Json(json!({ "bill": bill, "print": print })))
}

async fn revise_preview(
    u: User,
    Path(id): Path<i64>,
    Json(b): Json<tablebill_core::store::ReviseInput>,
) -> R<tablebill_core::billing::Totals> {
    Ok(Json(run(move || u.store.revise_preview(id, &b)).await?))
}

#[derive(Deserialize)]
struct CreditNoteReq {
    amount: i64,
    reason: String,
    refund_mode: String,
    #[serde(default = "yes")]
    print: bool,
}
async fn create_credit_note(
    u: User,
    Path(id): Path<i64>,
    Json(b): Json<CreditNoteReq>,
) -> R<Value> {
    let s = u.store.settings();
    let store = u.store.clone();
    let actor = u.actor.clone();
    let cn = run(move || store.create_credit_note(&actor, id, b.amount, &b.reason, &b.refund_mode))
        .await?;
    let print = if b.print {
        let st = u.store.clone();
        let cid = cn.id;
        let r = run(move || st.credit_note_receipt(cid)).await?;
        Some(
            printing::print(
                &s,
                s.printing.bill_printer.clone(),
                r,
                1,
                &format!("Credit note {}", cn.number),
            )
            .await,
        )
    } else {
        None
    };
    Ok(Json(json!({ "credit_note": cn, "print": print })))
}
async fn list_credit_notes(u: User, Query(q): Query<RangeQ>) -> R<Vec<CreditNote>> {
    let (from, to) = range(q.from, q.to);
    Ok(Json(run(move || u.store.credit_notes(&from, &to)).await?))
}
async fn credit_note_receipt(u: User, Path(id): Path<i64>) -> R<receipt::Receipt> {
    Ok(Json(run(move || u.store.credit_note_receipt(id)).await?))
}
async fn print_credit_note(u: User, Path(id): Path<i64>) -> R<PrintOutcome> {
    let s = u.store.settings();
    let r = run(move || u.store.credit_note_receipt(id)).await?;
    Ok(Json(
        printing::print(&s, s.printing.bill_printer.clone(), r, 1, "Credit note").await,
    ))
}
async fn credit_note_pdf(u: User, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (name, bytes) = run(move || u.store.credit_note_pdf(id)).await?;
    Ok(pdf_response(&name, bytes))
}

// ---------------------------------------------------------------- accounting export

#[derive(Deserialize, Clone)]
struct ExportQ {
    from: Option<String>,
    to: Option<String>,
    #[serde(default)]
    include_exported: Option<String>,
}
impl ExportQ {
    fn all(&self) -> bool {
        matches!(self.include_exported.as_deref(), Some("1" | "true"))
    }
}

fn owner_real(u: &User) -> Result<(), ApiError> {
    if !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    if u.practice() {
        return Err(ApiError(Error::invalid(
            "Accounting export is switched off in practice mode",
        )));
    }
    Ok(())
}

fn build_export(
    store: &Store,
    q: &ExportQ,
) -> tablebill_core::Result<tablebill_core::tally::Export> {
    let (from, to) = range(q.from.clone(), q.to.clone());
    let (bills, cns) = store.export_candidates(&from, &to, q.all())?;
    let s = store.settings();
    tablebill_core::tally::build(&s.tally, &s.business.name, &bills, &cns)
}

async fn accounting_preview(u: User, Query(q): Query<ExportQ>) -> R<Value> {
    owner_real(&u)?;
    let out = run(move || {
        let x = build_export(&u.store, &q)?;
        Ok(json!({
            "vouchers": x.vouchers, "bills": x.bill_ids.len(), "credit_notes": x.credit_note_ids.len(),
            "ledgers": x.ledgers, "skipped": x.skipped,
        }))
    })
    .await?;
    Ok(Json(out))
}

async fn tally_check(u: User) -> R<Value> {
    owner_real(&u)?;
    let out = run(move || {
        let s = u.store.settings();
        let found = tablebill_core::tally::fetch_ledgers(&s.tally.host, &s.tally.company)?;
        let l = &s.tally.ledgers;
        let wanted = [
            &l.sales,
            &l.cgst,
            &l.sgst,
            &l.service_charge,
            &l.discount,
            &l.round_off,
            &l.cash,
            &l.upi,
            &l.card,
            &l.other,
            &l.unpaid,
        ];
        let missing: Vec<&String> = wanted
            .into_iter()
            .filter(|n| !n.trim().is_empty() && !found.iter().any(|f| f.eq_ignore_ascii_case(n)))
            .collect();
        Ok(json!({ "connected": true, "ledgers_in_tally": found.len(), "missing": missing }))
    })
    .await?;
    Ok(Json(out))
}

async fn tally_send(u: User, Json(q): Json<ExportQ>) -> R<Value> {
    owner_real(&u)?;
    let out = run(move || {
        let x = build_export(&u.store, &q)?;
        if x.vouchers == 0 {
            if !x.bill_ids.is_empty() {
                u.store.mark_exported(&u.actor, &x.bill_ids, &x.credit_note_ids, "Tally")?;
            }
            return Ok(json!({ "sent": 0, "skipped": x.skipped }));
        }
        let host = u.store.settings().tally.host;
        let r = tablebill_core::tally::push(&host, &x.xml)?;
        if r.errors == 0 {
            u.store.mark_exported(&u.actor, &x.bill_ids, &x.credit_note_ids, "Tally")?;
        }
        Ok(json!({ "sent": x.vouchers, "result": r, "skipped": x.skipped, "marked": r.errors == 0 }))
    })
    .await?;
    Ok(Json(out))
}

fn tally_file_name(q: &ExportQ) -> String {
    let (from, to) = range(q.from.clone(), q.to.clone());
    format!(
        "{}_Tally-Vouchers_{}_to_{}.xml",
        chrono::Local::now().format("%Y-%m-%d"),
        &from[..from.len().min(10)],
        last_day(&to)
    )
}

async fn tally_save(u: User, Json(q): Json<ExportQ>) -> R<Value> {
    owner_real(&u)?;
    let name = tally_file_name(&q);
    let out = run(move || {
        let x = build_export(&u.store, &q)?;
        let path = u.store.save_export("Accounting", &name, x.xml.as_bytes())?;
        u.store
            .mark_exported(&u.actor, &x.bill_ids, &x.credit_note_ids, "Tally XML file")?;
        Ok(json!({ "path": path.to_string_lossy(), "vouchers": x.vouchers, "skipped": x.skipped }))
    })
    .await?;
    Ok(Json(out))
}

async fn tally_xml(u: User, Query(q): Query<ExportQ>) -> Result<Response, ApiError> {
    owner_real(&u)?;
    let name = tally_file_name(&q);
    let x = run(move || build_export(&u.store, &q)).await?;
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/xml; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .header(
            "x-bill-ids",
            x.bill_ids
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(","),
        )
        .header(
            "x-credit-note-ids",
            x.credit_note_ids
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(","),
        )
        .body(Body::from(x.xml))
        .unwrap())
}

#[derive(Deserialize)]
struct MarkReq {
    bill_ids: Vec<i64>,
    credit_note_ids: Vec<i64>,
    #[serde(default)]
    target: String,
}
async fn accounting_mark(u: User, Json(b): Json<MarkReq>) -> R<Value> {
    owner_real(&u)?;
    let target = if b.target.is_empty() {
        "accounting".to_string()
    } else {
        b.target
    };
    run(move || {
        u.store
            .mark_exported(&u.actor, &b.bill_ids, &b.credit_note_ids, &target)
    })
    .await?;
    Ok(ok())
}

// ---------------------------------------------------------------- help, onboarding, practice

async fn onboarding(u: User, Path(key): Path<String>) -> R<Value> {
    if !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    run(move || u.store.mark_onboarding(&key)).await?;
    Ok(ok())
}

#[derive(Deserialize)]
struct GuideReq {
    /// "user-guide" | "cheat-sheet" | "waiter-card"
    name: String,
}
/// Open a bundled guide PDF in the computer's PDF viewer.
async fn open_guide(u: User, Json(b): Json<GuideReq>) -> R<Value> {
    if !u.local {
        return Err(ApiError(Error::Forbidden));
    }
    let file = match b.name.as_str() {
        "cheat-sheet" => "TableBill-Counter-Cheat-Sheet.pdf",
        "waiter-card" => "TableBill-Waiter-Card.pdf",
        _ => "TableBill-User-Guide.pdf",
    };
    let bytes = assets::get(&format!("manual/{file}"))
        .ok_or_else(|| ApiError(Error::not_found("Guide not found")))?;
    let path = run(move || u.store.save_export("Guides", file, &bytes)).await?;
    run(move || open::that_detached(&path).map_err(|e| Error::Other(e.to_string()))).await?;
    Ok(ok())
}

async fn practice_start(State(state): State<Shared>, u: User) -> R<Value> {
    if u.practice() {
        return Err(ApiError(Error::Conflict("Already in practice mode".into())));
    }
    let st = state.clone();
    let p = tokio::task::spawn_blocking(move || crate::practice::open(&st))
        .await
        .map_err(|e| ApiError(Error::Other(e.to_string())))??;
    let device = format!("Practice ({})", u.actor.name);
    let token = run(move || p.practice_session(&device)).await?;
    Ok(Json(json!({ "token": format!("prac_{token}") })))
}

async fn practice_reset(State(state): State<Shared>, u: User) -> R<Value> {
    if !u.practice() {
        return Err(ApiError(Error::Forbidden));
    }
    tokio::task::spawn_blocking(move || crate::practice::reset(&state))
        .await
        .map_err(|e| ApiError(Error::Other(e.to_string())))?;
    Ok(ok())
}

// ---------------------------------------------------------------- approved devices

#[derive(Deserialize)]
struct DeviceReq {
    name: String,
}
async fn device_request(
    State(state): State<Shared>,
    Open { store }: Open,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
    Json(b): Json<DeviceReq>,
) -> R<Value> {
    if is_local(&peer) {
        return Err(ApiError(Error::invalid(
            "The main computer doesn't need approval",
        )));
    }
    state.limiter.check(peer.ip())?;
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let ip = peer.ip().to_string();
    let (d, key) = run(move || store.request_device(&b.name, &ua, &ip)).await?;
    Ok(Json(json!({ "code": d.code, "key": key })))
}
async fn device_check(Open { store }: Open, headers: axum::http::HeaderMap) -> R<Value> {
    let key = headers
        .get("x-tablebill-device")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let st = run(move || store.device_by_key(&key))
        .await?
        .map(|d| d.status)
        .unwrap_or_else(|| "none".into());
    Ok(Json(json!({ "status": st })))
}
async fn list_devices(u: User) -> R<Vec<tablebill_core::model::Device>> {
    Ok(Json(run(move || u.store.devices(&u.actor)).await?))
}
async fn approve_device(u: User, Path(id): Path<i64>) -> R<Value> {
    if !u.local {
        return Err(ApiError(Error::invalid(
            "Approve new devices on the main computer",
        )));
    }
    run(move || u.store.decide_device(&u.actor, id, true)).await?;
    Ok(ok())
}
async fn remove_device(u: User, Path(id): Path<i64>) -> R<Value> {
    run(move || u.store.decide_device(&u.actor, id, false)).await?;
    Ok(ok())
}

/// Make a new Wi-Fi certificate (if the old one may have been copied).
/// Every phone must install the new one.
async fn replace_certificate(State(state): State<Shared>, u: User) -> R<Value> {
    if !u.local || u.practice() {
        return Err(ApiError(Error::invalid(
            "Replace the certificate on the main computer, outside practice mode",
        )));
    }
    let info = run(move || {
        crate::tls::replace(&u.store, &u.actor)
            .map(|a| a.info)
            .map_err(|e| Error::invalid(&e))
    })
    .await?;
    let _ = state
        .events
        .send(json!({ "event": "certificate.replaced", "data": {} }).to_string());
    Ok(Json(json!({ "certificate": info })))
}

// ---------------------------------------------------------------- kitchen screen

async fn kitchen_board(u: User) -> R<Vec<tablebill_core::model::KitchenTicket>> {
    Ok(Json(run(move || u.store.kitchen_board()).await?))
}
/// What the kitchen screen needs (a kitchen sign-in can't read settings).
async fn kitchen_info(u: User) -> R<Value> {
    let s = u.store.settings();
    Ok(Json(
        json!({ "business_name": s.business.name, "appearance": s.appearance }),
    ))
}
#[derive(Deserialize)]
struct KotStatusReq {
    status: String,
}
async fn kitchen_status(
    u: User,
    Path(id): Path<i64>,
    Json(b): Json<KotStatusReq>,
) -> R<tablebill_core::model::KitchenTicket> {
    Ok(Json(
        run(move || u.store.set_kot_status(&u.actor, id, &b.status)).await?,
    ))
}

// ---------------------------------------------------------------- forgot PIN

#[derive(Deserialize)]
struct ResetPinReq {
    user_id: i64,
    recovery_key: String,
    new_pin: String,
}
/// Owner forgot their PIN: set a new one with the recovery key.
/// Only on the main computer, and rate-limited like PIN attempts.
async fn reset_pin(
    State(state): State<Shared>,
    Open { store }: Open,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(b): Json<ResetPinReq>,
) -> R<Value> {
    if !is_local(&peer) {
        return Err(ApiError(Error::invalid(
            "Reset a forgotten PIN on the main computer",
        )));
    }
    state.limiter.check(peer.ip())?;
    match run(move || store.reset_owner_pin(b.user_id, &b.recovery_key, &b.new_pin)).await {
        Ok(()) => {
            state.limiter.success(peer.ip());
            state.limiter.success_user(b.user_id);
            Ok(ok())
        }
        Err(e) => {
            state.limiter.fail(peer.ip());
            Err(e)
        }
    }
}

/// Bluetooth (paired) and USB-serial printers on this computer.
async fn serial_printers(_u: User) -> R<Vec<tablebill_core::print::SerialPrinter>> {
    Ok(Json(
        run(|| Ok(tablebill_core::print::list_serial_ports())).await?,
    ))
}

// ---------------------------------------------------------------- folder picker

#[derive(Serialize)]
struct Place {
    label: String,
    path: String,
}
#[derive(Serialize)]
struct FolderList {
    /// Folder being shown ("" = the list of places).
    path: String,
    parent: Option<String>,
    folders: Vec<Place>,
    places: Vec<Place>,
}
#[derive(Deserialize)]
struct FolderQ {
    #[serde(default)]
    path: String,
}

fn places() -> Vec<Place> {
    let mut out = Vec::new();
    let mut add = |label: &str, p: Option<std::path::PathBuf>| {
        if let Some(p) = p.filter(|p| p.is_dir()) {
            let path = p.to_string_lossy().to_string();
            if !out.iter().any(|x: &Place| x.path == path) {
                out.push(Place {
                    label: label.to_string(),
                    path,
                });
            }
        }
    };
    add("Documents", dirs::document_dir());
    add("Desktop", dirs::desktop_dir());
    add("Downloads", dirs::download_dir());
    add("Home", dirs::home_dir());
    if let Some(home) = dirs::home_dir() {
        // Cloud folders: OneDrive, Google Drive, Dropbox, iCloud.
        let mut cloud: Vec<std::path::PathBuf> = Vec::new();
        for base in [home.join("Library/CloudStorage"), home.clone()] {
            if let Ok(rd) = std::fs::read_dir(&base) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    let l = n.to_ascii_lowercase();
                    if (l.starts_with("onedrive")
                        || l.starts_with("googledrive")
                        || l.starts_with("google drive")
                        || l == "dropbox")
                        && e.path().is_dir()
                    {
                        cloud.push(e.path());
                    }
                }
            }
        }
        cloud.sort();
        for c in cloud {
            let n = c
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            add(
                &n.replace("GoogleDrive-", "Google Drive - ")
                    .replace("OneDrive-", "OneDrive - "),
                Some(c),
            );
        }
        add(
            "iCloud Drive",
            Some(home.join("Library/Mobile Documents/com~apple~CloudDocs")),
        );
    }
    // Pen drives and other disks.
    #[cfg(windows)]
    for letter in b'C'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        add(
            &format!("Drive {}:", letter as char),
            Some(std::path::PathBuf::from(root)),
        );
    }
    #[cfg(target_os = "macos")]
    if let Ok(rd) = std::fs::read_dir("/Volumes") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n != "Macintosh HD" {
                add(&n, Some(e.path()));
            }
        }
    }
    #[cfg(target_os = "linux")]
    for base in ["/media", "/run/media", "/mnt"] {
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                let p = e.path();
                // /media/<user>/<disk>
                if let Ok(inner) = std::fs::read_dir(&p) {
                    for d in inner.flatten().filter(|d| d.path().is_dir()) {
                        add(&d.file_name().to_string_lossy(), Some(d.path()));
                    }
                }
            }
        }
    }
    out
}

/// Folders on this computer, for choosing where backups and files go.
/// Main computer and owner only.
async fn list_folders(u: User, Query(q): Query<FolderQ>) -> R<FolderList> {
    if !u.local || !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    let path = q.path.trim().to_string();
    let out = run(move || {
        let places = places();
        if path.is_empty() {
            return Ok(FolderList {
                path,
                parent: None,
                folders: Vec::new(),
                places,
            });
        }
        let dir = std::path::PathBuf::from(&path);
        if !dir.is_absolute() || !dir.is_dir() {
            return Err(Error::invalid("That folder doesn't exist"));
        }
        let mut folders: Vec<Place> = std::fs::read_dir(&dir)
            .map_err(|e| Error::invalid(format!("Can't open that folder: {e}")))?
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                (!n.starts_with('.') && !n.starts_with('$')).then(|| Place {
                    label: n,
                    path: e.path().to_string_lossy().to_string(),
                })
            })
            .collect();
        folders.sort_by_key(|p| p.label.to_lowercase());
        folders.truncate(500);
        let parent = dir.parent().map(|p| p.to_string_lossy().to_string());
        Ok(FolderList {
            path,
            parent,
            folders,
            places,
        })
    })
    .await?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct NewFolderReq {
    path: String,
    name: String,
}
async fn create_folder(u: User, Json(b): Json<NewFolderReq>) -> R<Value> {
    if !u.local || !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    let name = b.name.trim().to_string();
    if name.is_empty()
        || name.len() > 80
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.starts_with('.')
    {
        return Err(ApiError(Error::invalid(
            "Use a simple folder name, without / \\ : * ? \" < > |",
        )));
    }
    let dir = std::path::PathBuf::from(b.path.trim()).join(&name);
    let p = dir.clone();
    run(move || {
        std::fs::create_dir_all(&p)
            .map_err(|e| Error::invalid(format!("Couldn't make the folder: {e}")))
    })
    .await?;
    Ok(Json(json!({ "path": dir.to_string_lossy() })))
}

// ---------------------------------------------------------------- data folder

#[derive(Serialize)]
struct DataFolderInfo {
    /// Where the live data is now.
    current: String,
    /// The standard place for this system.
    standard: String,
    /// The owner chose a folder (not the standard one).
    chosen: bool,
    /// Started with --data-dir: change the launcher instead.
    fixed: bool,
}

async fn data_folder_info(State(state): State<Shared>, u: User) -> R<DataFolderInfo> {
    if !u.local || !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    let current = state.data_dir();
    let standard = tablebill_core::location::standard_dir();
    Ok(Json(DataFolderInfo {
        chosen: !tablebill_core::location::same_dir(&current, &standard),
        current: current.to_string_lossy().to_string(),
        standard: standard.to_string_lossy().to_string(),
        fixed: state.config.data_dir_fixed,
    }))
}

#[derive(Deserialize)]
struct MoveFolderReq {
    /// The new folder; empty = the standard place.
    #[serde(default)]
    folder: String,
}

/// Move the live data to another folder: back up, copy, check the copy,
/// switch to it, then remove the old copy. Screens wait for a moment.
async fn move_data_folder(
    State(state): State<Shared>,
    u: User,
    Json(b): Json<MoveFolderReq>,
) -> R<DataFolderInfo> {
    if !u.local || !u.actor.is_owner() {
        return Err(ApiError(Error::Forbidden));
    }
    if state.config.data_dir_fixed {
        return Err(ApiError(Error::invalid(
            "This TableBill was started with a data folder on its command line. Change it there",
        )));
    }
    if u.practice() {
        return Err(ApiError(Error::invalid("Leave practice mode first")));
    }
    let actor = u.actor.clone();
    drop(u);
    let new_dir = if b.folder.trim().is_empty() {
        tablebill_core::location::standard_dir()
    } else {
        std::path::PathBuf::from(b.folder.trim())
    };
    let _guard = state.moving.lock().await;
    use std::sync::atomic::Ordering;
    // Stop new work on the old copy, so nothing written now can be lost.
    let old = state.store.write().unwrap().take();
    let Some(old) = old else {
        return Err(ApiError(Error::Conflict("TableBill is locked".into())));
    };
    state.moving_now.store(true, Ordering::SeqCst);
    *state.practice.write().unwrap() = None;
    // Let requests already running finish (up to 5 seconds).
    for _ in 0..50 {
        if Arc::strong_count(&old) <= 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let old2 = old.clone();
    let dir2 = new_dir.clone();
    let copied = run(move || old2.copy_to(&dir2)).await;
    let new_store = match copied {
        Ok(s) => s,
        Err(e) => {
            *state.store.write().unwrap() = Some(old);
            state.moving_now.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    if let Err(e) = tablebill_core::location::set_chosen(Some(&new_dir)) {
        // Can't remember the new place: stay where we were.
        drop(new_store);
        for f in tablebill_core::location::data_files(&new_dir) {
            let _ = std::fs::remove_file(f);
        }
        tablebill_core::keystore::forget(&new_dir);
        *state.store.write().unwrap() = Some(old);
        state.moving_now.store(false, Ordering::SeqCst);
        return Err(ApiError(e));
    }
    let old_dir = old.data_dir().to_path_buf();
    let detail = format!("{} → {}", old_dir.display(), new_dir.display());
    *state.data_dir.write().unwrap() = new_dir.clone();
    let store = crate::attach_store(&state, new_store);
    state.moving_now.store(false, Ordering::SeqCst);
    let _ = run(move || store.log_event(&actor, "system.data_folder", detail)).await;
    drop(old);
    let _ = run(move || {
        tablebill_core::location::remove_old_copy(&old_dir);
        tablebill_core::keystore::forget(&old_dir);
        Ok(())
    })
    .await;
    let current = state.data_dir();
    let standard = tablebill_core::location::standard_dir();
    Ok(Json(DataFolderInfo {
        chosen: !tablebill_core::location::same_dir(&current, &standard),
        current: current.to_string_lossy().to_string(),
        standard: standard.to_string_lossy().to_string(),
        fixed: false,
    }))
}

/// The chosen data folder was missing at start: try again (drive plugged in).
async fn data_folder_retry(
    State(state): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> R<Value> {
    if !is_local(&peer) {
        return Err(ApiError(Error::Forbidden));
    }
    let Some(dir) = state.data_missing.read().unwrap().clone() else {
        return Ok(ok());
    };
    if !tablebill_core::location::has_data(&dir) {
        return Err(ApiError(Error::invalid(format!(
            "Still can't find TableBill's data in {}. Plug in the drive or check the folder",
            dir.display()
        ))));
    }
    open_data_dir(&state, dir).await
}

/// The chosen data folder is gone for good: use the standard place instead.
/// The data there is opened if any; otherwise TableBill starts fresh (set up
/// again, then restore a backup).
async fn data_folder_use_standard(
    State(state): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> R<Value> {
    if !is_local(&peer) {
        return Err(ApiError(Error::Forbidden));
    }
    if state.data_missing.read().unwrap().is_none() {
        return Err(ApiError(Error::Conflict(
            "Use Settings → Backup & security → Data folder to move the data".into(),
        )));
    }
    run(|| tablebill_core::location::set_chosen(None)).await?;
    let dir = tablebill_core::location::standard_dir();
    std::fs::create_dir_all(&dir).map_err(|e| ApiError(Error::Other(e.to_string())))?;
    open_data_dir(&state, dir).await
}

async fn open_data_dir(state: &Shared, dir: std::path::PathBuf) -> R<Value> {
    let d = dir.clone();
    let outcome = run(move || Store::open(&d)).await?;
    *state.data_dir.write().unwrap() = dir;
    *state.data_missing.write().unwrap() = None;
    if let tablebill_core::store::OpenOutcome::Ready(s) = outcome {
        crate::attach_store(state, *s);
    }
    Ok(ok())
}
