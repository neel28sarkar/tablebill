//! TableBill desktop app.
//!
//! Starts the TableBill server inside the app (on this computer only) and
//! shows it in a native window that uses the system's own web view:
//! WebView2 on Windows, WebKit on macOS and Linux. The installer is small
//! and it runs well on older computers.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tablebill_server::{start, ServerConfig};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Opens the system print dialog for the page (used for "print dialog" printing).
#[tauri::command]
fn print_page(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let running = match tauri::async_runtime::block_on(start(ServerConfig::default())) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("TableBill could not start: {e}");
            std::process::exit(1);
        }
    };
    let url: tauri::Url = running.url().parse().expect("valid local url");

    tauri::Builder::default()
        // Only one TableBill at a time: a second launch focuses the open window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![print_page])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.clone()))
                .title("TableBill")
                .inner_size(1280.0, 800.0)
                .min_inner_size(900.0, 600.0)
                .center()
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting TableBill")
        .run(move |_app, event| {
            if let tauri::RunEvent::Exit = event {
                running.shutdown();
            }
        });
}
