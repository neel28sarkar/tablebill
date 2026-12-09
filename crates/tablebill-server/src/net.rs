//! Waiter devices: when switched on, TableBill also listens on this
//! computer's local-network address(es) so phones and tablets on the same
//! Wi-Fi can open it.
//!
//! * Only private network addresses are used, never a public one.
//! * Every connection from a phone is encrypted (HTTPS, TLS 1.2/1.3) with
//!   this restaurant's own certificate — no internet needed (see `tls.rs`).
//! * The same address answers a plain (unencrypted) visit with nothing but a
//!   set-up page that installs the certificate; the app and its data are
//!   only ever served encrypted.
//! * Each phone must then be approved by the owner, and each person still
//!   signs in with their PIN.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

use crate::{api, tls, Shared};

#[derive(Default)]
pub struct LanListeners {
    pub tasks: Vec<(SocketAddr, JoinHandle<()>)>,
}

fn is_private(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() && !v4.is_loopback(),
        IpAddr::V6(_) => false,
    }
}

/// Private IPv4 addresses of this computer.
pub fn lan_ips() -> Vec<IpAddr> {
    let mut ips: Vec<IpAddr> = local_ip_address::list_afinet_netifas()
        .map(|l| l.into_iter().map(|(_, ip)| ip).filter(is_private).collect())
        .unwrap_or_default();
    ips.sort();
    ips.dedup();
    ips
}

/// Addresses waiters scan, e.g. http://192.168.1.20:8765 — this opens the
/// set-up page, which forwards to the encrypted address by itself once the
/// phone trusts the certificate.
pub fn lan_urls(port: u16) -> Vec<String> {
    lan_ips()
        .into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
        .collect()
}

/// The encrypted addresses, e.g. https://192.168.1.20:8765
pub fn secure_urls(port: u16) -> Vec<String> {
    lan_ips()
        .into_iter()
        .map(|ip| format!("https://{ip}:{port}"))
        .collect()
}

pub(crate) fn lan_wanted(state: &Shared) -> bool {
    state.config.force_lan
        || state
            .store()
            .map(|s| s.settings().devices.lan_enabled)
            .unwrap_or(false)
}

/// Start or stop the network listeners to match the setting.
pub(crate) async fn reconcile(state: &Shared) {
    let want = lan_wanted(state);
    let have = !state.lan.lock().unwrap().tasks.is_empty();
    if want == have {
        return;
    }
    if !want {
        stop_all(state);
        return;
    }
    let Some(store) = state.store() else { return };
    // Wait until the restaurant is set up, so the certificate carries its name.
    if !store.is_setup().unwrap_or(false) || store.settings().business.name.trim().is_empty() {
        return;
    }
    let ips = lan_ips();
    if ips.is_empty() {
        return;
    }
    let ca = match tokio::task::spawn_blocking(move || tls::authority(&store)).await {
        Ok(Ok(ca)) => Arc::new(ca),
        Ok(Err(e)) => {
            tracing::error!("waiter phones stay off: encryption certificate: {e}");
            return;
        }
        Err(_) => return,
    };
    let config = match tls::server_config(&ca, &ips) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("waiter phones stay off: {e}");
            return;
        }
    };
    let acceptor = TlsAcceptor::from(config);
    let mut started = Vec::new();
    for ip in ips {
        match TcpListener::bind((ip, state.port)).await {
            Ok(listener) => {
                let addr = SocketAddr::new(ip, state.port);
                let task =
                    tokio::spawn(serve(listener, state.clone(), acceptor.clone(), ca.clone()));
                tracing::info!("waiter phones: https://{addr} (encrypted)");
                started.push((addr, task));
            }
            Err(e) => tracing::warn!("could not listen on {ip}: {e}"),
        }
    }
    state.lan.lock().unwrap().tasks = started;
}

pub(crate) fn stop_all(state: &Shared) {
    for (addr, t) in state.lan.lock().unwrap().tasks.drain(..) {
        t.abort();
        tracing::info!("stopped listening on {addr}");
    }
}

/// Most phones a restaurant could have, with room to spare; stops floods.
const MAX_CONNECTIONS: usize = 256;

async fn serve(
    listener: TcpListener,
    state: Shared,
    acceptor: TlsAcceptor,
    ca: Arc<tls::Authority>,
) {
    let app = api::router(state.clone());
    let setup = setup_router(state.clone(), ca);
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(x) => x,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        // Internet addresses are dropped before a single byte is read.
        if !api::private_or_local(peer.ip()) {
            tracing::warn!("refused a connection from the internet: {}", peer.ip());
            continue;
        }
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let (app, setup, acceptor) = (app.clone(), setup.clone(), acceptor.clone());
        tokio::spawn(async move {
            let _permit = permit;
            let _ = tcp.set_nodelay(true);
            // An encrypted connection starts with byte 0x16 (TLS handshake).
            // Anything else is a plain visit: give it only the set-up page.
            let mut first = [0u8; 1];
            let encrypted =
                match tokio::time::timeout(Duration::from_secs(10), tcp.peek(&mut first)).await {
                    Ok(Ok(1)) => first[0] == 0x16,
                    _ => return,
                };
            if encrypted {
                let Ok(Ok(tls)) =
                    tokio::time::timeout(Duration::from_secs(10), acceptor.accept(tcp)).await
                else {
                    return;
                };
                http(TokioIo::new(tls), app, peer).await;
            } else {
                http(TokioIo::new(tcp), setup, peer).await;
            }
        });
    }
}

async fn http<I>(io: I, app: Router, peer: SocketAddr)
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let svc = TowerToHyperService::new(app.layer(axum::Extension(ConnectInfo(peer))));
    let mut b = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
    b.http1()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(15));
    b.http2()
        .timer(TokioTimer::new())
        .max_concurrent_streams(64);
    let _ = b.serve_connection_with_upgrades(io, svc).await;
}

// ------------------------------------------------------------ set-up page

#[derive(Clone)]
struct Setup {
    state: Shared,
    ca: Arc<tls::Authority>,
}

fn setup_router(state: Shared, ca: Arc<tls::Authority>) -> Router {
    Router::new()
        .route("/", get(setup_page))
        .route("/setup.js", get(setup_js))
        .route("/TableBill-certificate.crt", get(cert_android))
        .route("/TableBill.mobileconfig", get(cert_apple))
        .fallback(to_secure)
        .with_state(Setup { state, ca })
}

/// The plain page only answers to this computer's own Wi-Fi address.
fn host_ok(s: &Setup, headers: &HeaderMap) -> Option<String> {
    // The plain page is HTTP/1 only, which always sends "Host".
    let host = headers
        .get(header::HOST)?
        .to_str()
        .ok()?
        .to_ascii_lowercase();
    let only = host.split(':').next()?.to_string();
    lan_ips()
        .iter()
        .any(|ip| ip.to_string() == only)
        .then_some(only)
        .filter(|_| lan_wanted(&s.state))
}

fn plain(body: impl Into<axum::body::Body>, ctype: &'static str) -> Response {
    let mut r = Response::new(body.into());
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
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
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; img-src data:; connect-src https:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    );
    r
}

async fn setup_page(State(s): State<Setup>, headers: HeaderMap) -> Response {
    let Some(host) = host_ok(&s, &headers) else {
        return (StatusCode::MISDIRECTED_REQUEST, "Unknown host").into_response();
    };
    let secure = format!("https://{host}:{}", s.state.port);
    let name = tls::xml_escape(&s.ca.info.name);
    let short = &s.ca.info.short;
    let html = SETUP_HTML
        .replace("{SECURE}", &secure)
        .replace("{NAME}", &name)
        .replace("{SHORT}", short);
    plain(html, "text/html; charset=utf-8")
}

async fn setup_js() -> Response {
    plain(SETUP_JS, "text/javascript; charset=utf-8")
}

async fn cert_android(State(s): State<Setup>, headers: HeaderMap) -> Response {
    if host_ok(&s, &headers).is_none() {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    let mut r = plain(s.ca.der.clone(), "application/x-x509-ca-cert");
    r.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"TableBill-certificate.crt\""),
    );
    r
}

async fn cert_apple(State(s): State<Setup>, headers: HeaderMap) -> Response {
    if host_ok(&s, &headers).is_none() {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    plain(tls::mobileconfig(&s.ca), "application/x-apple-aspen-config")
}

/// Anything else on the plain address goes to the encrypted one.
async fn to_secure(State(s): State<Setup>, headers: HeaderMap, uri: Uri) -> Response {
    let Some(host) = host_ok(&s, &headers) else {
        return (StatusCode::MISDIRECTED_REQUEST, "Unknown host").into_response();
    };
    if uri.path().starts_with("/api/") {
        // Never answer data questions unencrypted.
        return (
            StatusCode::UPGRADE_REQUIRED,
            "Use the encrypted (https) address",
        )
            .into_response();
    }
    let target = format!("https://{host}:{}{}", s.state.port, uri.path());
    let mut r = StatusCode::MOVED_PERMANENTLY.into_response();
    if let Ok(v) = HeaderValue::from_str(&target) {
        r.headers_mut().insert(header::LOCATION, v);
    }
    r
}

const SETUP_JS: &str = r#"(function () {
  var secure = document.body.getAttribute('data-secure');
  // If this phone already trusts the certificate, go straight to TableBill.
  function tryOpen(auto) {
    fetch(secure + '/tls-check', { mode: 'no-cors', cache: 'no-store' })
      .then(function () { location.replace(secure + '/'); })
      .catch(function () { if (!auto) document.getElementById('notyet').hidden = false; });
  }
  tryOpen(true);
  document.getElementById('open').addEventListener('click', function (e) { e.preventDefault(); tryOpen(false); });
  var ios = /iPhone|iPad|iPod|Macintosh/.test(navigator.userAgent) && 'ontouchend' in document;
  var android = /Android/.test(navigator.userAgent);
  if (ios) document.getElementById('apple').open = true;
  else if (android) document.getElementById('droid').open = true;
})();
"#;

const SETUP_HTML: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Set up this phone - TableBill</title>
<style>
 body{font:16px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;margin:0;background:#f4f5f7;color:#1c1d21}
 main{max-width:560px;margin:0 auto;padding:20px}
 h1{font-size:22px;margin:8px 0 4px} p{margin:8px 0}
 .card{background:#fff;border-radius:14px;padding:16px;margin:14px 0;box-shadow:0 1px 3px rgba(0,0,0,.08)}
 details{background:#fff;border-radius:14px;margin:10px 0;box-shadow:0 1px 3px rgba(0,0,0,.08)}
 summary{padding:14px 16px;font-weight:600;cursor:pointer}
 details ol{margin:0;padding:0 16px 16px 36px}
 li{margin:6px 0}
 .btn{display:inline-block;background:#2563eb;color:#fff;text-decoration:none;padding:12px 18px;border-radius:10px;font-weight:600;margin:6px 0}
 .btn.alt{background:#e8eefc;color:#1d4ed8}
 .tag{font-family:ui-monospace,Menlo,Consolas,monospace;background:#eef0f3;padding:2px 6px;border-radius:6px}
 .warn{background:#fff7e6;border-left:4px solid #f59e0b}
 .muted{color:#5f6470;font-size:14px}
 @media (prefers-color-scheme:dark){body{background:#151619;color:#e9eaee}.card,details{background:#1f2024}.tag{background:#2b2d33}.btn.alt{background:#23304d;color:#9db8ff}.warn{background:#2e2615}.muted{color:#a1a5b0}}
</style></head>
<body data-secure="{SECURE}"><main>
<h1>Set up this phone for TableBill</h1>
<p>TableBill keeps everything on this restaurant's Wi-Fi encrypted. This phone needs the restaurant's certificate once. It takes about a minute and needs no internet.</p>

<div class="card">
 <p><b>Certificate name:</b><br><span class="tag">{NAME}</span></p>
 <p><b>Check code:</b> <span class="tag">{SHORT}</span><br><span class="muted">It must match the code on the counter screen (Settings &rarr; Waiter phones).</span></p>
</div>

<details id="apple"><summary>iPhone / iPad</summary><ol>
 <li><a class="btn" href="/TableBill.mobileconfig">Download certificate</a><br>Tap <b>Allow</b>, then <b>Close</b>.</li>
 <li>Open <b>Settings</b> &rarr; tap <b>Profile Downloaded</b> (near the top) &rarr; <b>Install</b> &rarr; enter the phone passcode &rarr; <b>Install</b> &rarr; <b>Done</b>.</li>
 <li>Open <b>Settings &rarr; General &rarr; About &rarr; Certificate Trust Settings</b> and switch on the TableBill certificate.</li>
 <li>Come back here and tap <b>Open TableBill</b>.</li>
</ol></details>

<details id="droid"><summary>Android</summary><ol>
 <li><a class="btn" href="/TableBill-certificate.crt">Download certificate</a></li>
 <li>Open <b>Settings</b> and search for <b>CA certificate</b> (usually <b>Security &rarr; More security settings &rarr; Encryption &amp; credentials &rarr; Install a certificate &rarr; CA certificate</b>).</li>
 <li>Tap <b>Install anyway</b>, unlock the phone, and pick <b>TableBill-certificate</b> from Downloads.</li>
 <li>Come back here and tap <b>Open TableBill</b>. Use <b>Chrome</b>.</li>
</ol></details>

<p><a class="btn" id="open" href="{SECURE}/">Open TableBill</a></p>
<p class="card warn" id="notyet" hidden>This phone doesn't trust the certificate yet. Finish the steps above, then try again.</p>
<p class="muted">The certificate only works for addresses on this Wi-Fi. It cannot be used for any website on the internet.</p>
</main><script src="/setup.js"></script></body></html>
"#;

/// Re-check the LAN setting at start, whenever settings change, and every
/// 30 s (the Wi-Fi address can change after a router restart).
pub(crate) fn watch_lan(state: Shared, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let mut rx = state.events.subscribe();
    tokio::spawn(async move {
        reconcile(&state).await;
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
        loop {
            tokio::select! {
                msg = rx.recv() => {
                    if let Ok(m) = msg {
                        if m.contains("\"settings.updated\"") {
                            reconcile(&state).await;
                        } else if m.contains("\"certificate.replaced\"") {
                            stop_all(&state);
                            reconcile(&state).await;
                        }
                    }
                }
                _ = tick.tick() => {
                    // Restart listeners if the set of addresses changed.
                    let current: Vec<IpAddr> = state.lan.lock().unwrap().tasks.iter().map(|(a, _)| a.ip()).collect();
                    if lan_wanted(&state) && current != lan_ips() {
                        for (_, t) in state.lan.lock().unwrap().tasks.drain(..) { t.abort(); }
                    }
                    reconcile(&state).await;
                }
                _ = shutdown.changed() => {
                    for (_, t) in state.lan.lock().unwrap().tasks.drain(..) { t.abort(); }
                    break;
                }
            }
        }
    });
}
