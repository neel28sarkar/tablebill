//! `tablebill-server` — run TableBill without the desktop window and use it
//! from any browser. Handy on Linux, on a spare PC at the counter, or on a
//! small always-on box (e.g. a Raspberry Pi) that waiters' phones connect to.
//!
//! Usage:
//!   tablebill-server [--port 8765] [--data-dir PATH] [--lan] [--open]

use std::path::PathBuf;

use tablebill_server::{start, ServerConfig, DEFAULT_PORT};

fn usage() -> ! {
    eprintln!(
        "TableBill {}\n\nUsage: tablebill-server [options]\n\n  --port N         Port to use (default {DEFAULT_PORT})\n  --data-dir PATH  Where TableBill keeps its data\n  --lan            Let phones/tablets on this Wi-Fi connect (waiter mode)\n  --open           Open TableBill in the default browser\n  -h, --help       Show this help",
        tablebill_core::VERSION
    );
    std::process::exit(0)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let mut cfg = ServerConfig::default();
    if let Ok(d) = std::env::var("TABLEBILL_DATA_DIR") {
        cfg.data_dir = PathBuf::from(d);
        cfg.data_dir_fixed = true;
    }
    let mut open_browser = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--port" => {
                cfg.port = args
                    .next()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--data-dir" => {
                cfg.data_dir = PathBuf::from(args.next().unwrap_or_else(|| usage()));
                cfg.data_dir_fixed = true;
            }
            "--lan" => cfg.force_lan = true,
            "--open" => open_browser = true,
            _ => usage(),
        }
    }

    let running = match start(cfg).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("TableBill could not start: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "\n  TableBill is running.\n  Open {} in your browser.\n  Press Ctrl+C to stop.\n",
        running.url()
    );
    if open_browser {
        let _ = open::that_detached(running.url());
    }
    let _ = tokio::signal::ctrl_c().await;
    running.shutdown();
    println!("TableBill stopped.");
}
