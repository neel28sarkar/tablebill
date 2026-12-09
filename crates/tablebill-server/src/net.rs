//! Waiter devices: when switched on, TableBill also listens on this
//! computer's local-network address(es) so phones and tablets on the same
//! Wi-Fi can open it. Only private network addresses are used, never a
//! public one, and the app still asks every device for a PIN.

use std::net::{IpAddr, SocketAddr};

use tokio::task::JoinHandle;

use crate::{api, Shared};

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

/// Addresses waiters can type or scan, e.g. http://192.168.1.20:8765
pub fn lan_urls(port: u16) -> Vec<String> {
    lan_ips()
        .into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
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
        for (addr, t) in state.lan.lock().unwrap().tasks.drain(..) {
            t.abort();
            tracing::info!("stopped listening on {addr}");
        }
        return;
    }
    let mut started = Vec::new();
    for ip in lan_ips() {
        match tokio::net::TcpListener::bind((ip, state.port)).await {
            Ok(listener) => {
                let app = api::router(state.clone());
                let addr = SocketAddr::new(ip, state.port);
                let task = tokio::spawn(async move {
                    let svc = app.into_make_service_with_connect_info::<SocketAddr>();
                    let _ = axum::serve(listener, svc).await;
                });
                tracing::info!("waiter devices can open http://{addr}");
                started.push((addr, task));
            }
            Err(e) => tracing::warn!("could not listen on {ip}: {e}"),
        }
    }
    state.lan.lock().unwrap().tasks = started;
}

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
