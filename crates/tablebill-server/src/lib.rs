//! # TableBill server
//!
//! A small local web server that serves the TableBill app and its API.
//! * The desktop app starts it inside the app and shows it in a native window.
//! * `tablebill-server` runs it on its own; open the address in any browser.
//! * With "waiter devices" switched on, phones and tablets on the same Wi-Fi
//!   can open it too (they still need a PIN).
//!
//! Nothing here talks to the internet unless the owner sets up email or
//! adds an extension.

mod api;
mod assets;
mod auth;
mod ext;
mod net;
mod practice;
mod printing;
mod tls;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use tablebill_core::events::{Event, EventListener};
use tablebill_core::store::OpenOutcome;
use tablebill_core::Store;
use tokio::sync::broadcast;

pub use net::lan_urls;

pub const DEFAULT_PORT: u16 = 8765;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub data_dir: PathBuf,
    /// The data folder was given on the command line (--data-dir or
    /// TABLEBILL_DATA_DIR): it can't be changed from Settings.
    pub data_dir_fixed: bool,
    /// Preferred port; the next free one is used if it is taken.
    pub port: u16,
    /// Also listen on the local network straight away (otherwise follows the setting).
    pub force_lan: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            data_dir: Store::default_data_dir(),
            data_dir_fixed: false,
            port: DEFAULT_PORT,
            force_lan: false,
        }
    }
}

pub(crate) struct AppState {
    /// None while the data is locked and waiting for the recovery key.
    pub store: RwLock<Option<Arc<Store>>>,
    pub config: ServerConfig,
    pub port: u16,
    pub events: broadcast::Sender<String>,
    pub limiter: auth::RateLimiter,
    pub lan: Mutex<net::LanListeners>,
    /// Practice (training) data, opened when someone starts practice mode.
    pub practice: RwLock<Option<Arc<Store>>>,
    /// The live data folder (can change while running: Settings → Data folder).
    pub data_dir: RwLock<PathBuf>,
    /// The chosen data folder is missing (e.g. an external drive not plugged in).
    pub data_missing: RwLock<Option<PathBuf>>,
    /// One folder move at a time.
    pub moving: tokio::sync::Mutex<()>,
    /// A move is running: screens show "please wait".
    pub moving_now: std::sync::atomic::AtomicBool,
}

pub(crate) type Shared = Arc<AppState>;

impl AppState {
    pub fn store(&self) -> Option<Arc<Store>> {
        self.store.read().unwrap().clone()
    }
    pub fn data_dir(&self) -> PathBuf {
        self.data_dir.read().unwrap().clone()
    }
}

/// Forwards core events to every open screen (live updates).
pub(crate) struct Broadcaster(pub(crate) broadcast::Sender<String>);
impl EventListener for Broadcaster {
    fn on_event(&self, e: &Event) {
        // Screens only need to know *what* changed; they re-fetch what they show.
        let msg =
            serde_json::json!({ "event": e.event, "at": e.at, "data": slim(&e.event, &e.data) });
        let _ = self.0.send(msg.to_string());
    }
}

fn slim(event: &str, data: &serde_json::Value) -> serde_json::Value {
    match event {
        "order.updated" => {
            let order = data.get("order");
            serde_json::json!({
                "order_id": order.and_then(|o| o.get("id")).or(data.get("order_id")),
                "table_id": order.and_then(|o| o.get("table_id")).or(data.get("table_id")),
            })
        }
        e if e.starts_with("kot.") => serde_json::json!({
            "kot_id": data.get("kot_id"),
            "order_id": data.get("order_id"),
            "place": data.get("place").or(data.get("table")),
            "kot_no": data.get("kot_no"),
        }),
        "device.requested" => {
            let d = data.get("device");
            serde_json::json!({
                "id": d.and_then(|d| d.get("id")),
                "name": d.and_then(|d| d.get("name")),
                "code": d.and_then(|d| d.get("code")),
            })
        }
        e if e.starts_with("bill.") => {
            serde_json::json!({ "bill_id": data.get("bill").and_then(|b| b.get("id")) })
        }
        _ => serde_json::json!({}),
    }
}

pub(crate) fn attach_store(state: &Shared, store: Store) -> Arc<Store> {
    let store = Arc::new(store);
    store.add_listener(Arc::new(Broadcaster(state.events.clone())));
    let _ = store.daily_backup_if_due();
    *state.store.write().unwrap() = Some(store.clone());
    store
}

/// A running server. Dropping it does not stop the server; call `shutdown`.
pub struct Running {
    pub addr: SocketAddr,
    shutdown: tokio::sync::watch::Sender<bool>,
}
impl Running {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }
    pub fn shutdown(&self) {
        let _ = self.shutdown.send(true);
    }
}

/// Start the server on the current Tokio runtime. Returns once it is listening.
pub async fn start(config: ServerConfig) -> std::io::Result<Running> {
    tablebill_core::location::finish_clean_up();
    // A chosen folder that has gone missing (drive unplugged, folder moved):
    // wait for it rather than quietly starting with empty data.
    let missing = !config.data_dir_fixed
        && tablebill_core::location::chosen_dir().is_some()
        && !tablebill_core::location::has_data(&config.data_dir);
    if !missing {
        std::fs::create_dir_all(&config.data_dir)?;
    }
    let listener = bind_local(config.port).await?;
    let addr = listener.local_addr()?;
    let (events, _) = broadcast::channel(256);
    let state: Shared = Arc::new(AppState {
        store: RwLock::new(None),
        config: config.clone(),
        port: addr.port(),
        events,
        limiter: auth::RateLimiter::default(),
        lan: Mutex::new(net::LanListeners::default()),
        practice: RwLock::new(None),
        data_dir: RwLock::new(config.data_dir.clone()),
        data_missing: RwLock::new(missing.then(|| config.data_dir.clone())),
        moving: tokio::sync::Mutex::new(()),
        moving_now: std::sync::atomic::AtomicBool::new(false),
    });
    if missing {
        tracing::warn!(
            "data folder {} is missing: waiting",
            config.data_dir.display()
        );
    } else {
        match Store::open(&config.data_dir) {
            Ok(OpenOutcome::Ready(s)) => {
                attach_store(&state, *s);
            }
            Ok(OpenOutcome::NeedsRecoveryKey) => {
                tracing::warn!("data is locked: waiting for the recovery key");
            }
            Err(e) => return Err(std::io::Error::other(format!("could not open data: {e}"))),
        }
    }
    // The daily backup at the time set in Settings (checked every minute).
    {
        let state = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                tick.tick().await;
                if let Some(s) = state.store() {
                    let _ = tokio::task::spawn_blocking(move || s.daily_backup_if_due()).await;
                }
            }
        });
    }

    let app = api::router(state.clone());
    let (tx, rx) = tokio::sync::watch::channel(false);
    let mut rx_main = rx.clone();
    tokio::spawn(async move {
        let svc = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, svc)
            .with_graceful_shutdown(async move {
                let _ = rx_main.changed().await;
            })
            .await;
    });
    net::watch_lan(state.clone(), rx);
    tracing::info!("TableBill is running at http://127.0.0.1:{}", addr.port());
    Ok(Running { addr, shutdown: tx })
}

async fn bind_local(preferred: u16) -> std::io::Result<tokio::net::TcpListener> {
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    for port in preferred..preferred.saturating_add(10) {
        if let Ok(l) = tokio::net::TcpListener::bind((ip, port)).await {
            return Ok(l);
        }
    }
    tokio::net::TcpListener::bind((ip, 0)).await
}
