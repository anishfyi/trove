#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tauri v2 native desktop host for Trove HQ Studio.
//!
//! - Starts an embedded `trove-server` on `127.0.0.1:7370` in a background Tokio thread
//!   (or attaches cleanly if a local daemon is already healthy on that port).
//! - Registers a native system tray menu (`Open Trove HQ`, `Quick Capture`,
//!   `Run Dream Cycle`, `Quit`).
//! - Registers the global hotkey `CmdOrCtrl+Shift+M` to focus/reveal Quick Capture.
//! - Exposes Tauri IPC commands: `get_server_url`, `get_health`, and `trigger_dream`.

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use trove_desktop::{probe_health, AppPaths, DesktopConfig, DEFAULT_BIND_HOST, DEFAULT_PORT};
use trove_memory::{DreamReport, MemoryStore};
use trove_server::ServerConfig;

/// Shared desktop runtime metadata injected into Tauri IPC command handlers.
struct DesktopHostState {
    server_url: String,
    db_path: PathBuf,
    default_namespace: String,
}

/// JSON payload returned by the `get_health` IPC command.
#[derive(Debug, Serialize)]
struct DesktopHealthResponse {
    server_url: String,
    http_healthy: bool,
    status_code: Option<u16>,
    database_path: String,
    vault_status: String,
    memories: i64,
    documents: i64,
    edges: i64,
    namespaces: i64,
}

#[tauri::command]
fn get_server_url(state: State<'_, DesktopHostState>) -> String {
    state.server_url.clone()
}

#[tauri::command]
fn get_health(state: State<'_, DesktopHostState>) -> Result<DesktopHealthResponse, String> {
    let store = MemoryStore::open(&state.db_path)
        .map_err(|err| format!("failed to open memory vault: {err}"))?;
    let vault = store
        .health()
        .map_err(|err| format!("failed to inspect vault health: {err}"))?;

    let probe = probe_health(DEFAULT_BIND_HOST, DEFAULT_PORT, Duration::from_millis(350)).ok();

    Ok(DesktopHealthResponse {
        server_url: state.server_url.clone(),
        http_healthy: probe.as_ref().is_some_and(|p| p.healthy),
        status_code: probe.map(|p| p.status_code),
        database_path: state.db_path.to_string_lossy().into_owned(),
        vault_status: vault.status.to_string(),
        memories: vault.counts.memories,
        documents: vault.counts.documents,
        edges: vault.counts.edges,
        namespaces: vault.counts.namespaces,
    })
}

#[tauri::command]
fn trigger_dream(
    namespace: Option<String>,
    state: State<'_, DesktopHostState>,
) -> Result<DreamReport, String> {
    let ns = namespace
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| state.default_namespace.clone());
    let mut store = MemoryStore::open(&state.db_path)
        .map_err(|err| format!("failed to open memory vault: {err}"))?;
    store
        .dream(&ns)
        .map_err(|err| format!("dream cycle failed for namespace '{ns}': {err}"))
}

fn reveal_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn trigger_quick_capture(app: &AppHandle) {
    reveal_main_window(app);
    let _ = app.emit("trove://quick-capture", ());
}

fn spawn_embedded_server(db_path: PathBuf, bind: String) {
    std::thread::Builder::new()
        .name("trove-embedded-server".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    eprintln!("trove-tauri-desktop: failed to start tokio runtime: {err}");
                    return;
                }
            };

            rt.block_on(async move {
                // Skip starting a duplicate server if a local Trove daemon is already healthy.
                if let Some((host, port_str)) = bind.rsplit_once(':') {
                    if let Ok(port) = port_str.parse::<u16>() {
                        if probe_health(host, port, Duration::from_millis(300))
                            .is_ok_and(|p| p.healthy)
                        {
                            eprintln!(
                                "trove-tauri-desktop: attaching to existing daemon on {bind}"
                            );
                            return;
                        }
                    }
                }

                let store = match MemoryStore::open(&db_path) {
                    Ok(store) => store,
                    Err(err) => {
                        eprintln!(
                            "trove-tauri-desktop: failed to open vault at {}: {err}",
                            db_path.display()
                        );
                        return;
                    }
                };

                let config = ServerConfig {
                    bind: bind.clone(),
                    ..ServerConfig::default()
                };

                if let Err(err) = trove_server::serve(store, config).await {
                    eprintln!("trove-tauri-desktop: embedded server on {bind} exited: {err}");
                }
            });
        })
        .expect("failed to spawn embedded trove-server thread");
}

fn main() {
    let paths = AppPaths::resolve().expect("failed to resolve platform data directory");
    paths
        .ensure_dirs()
        .expect("failed to initialize Trove data directory");

    let config = DesktopConfig::load(&paths.config_path).unwrap_or_default();
    let db_path = config.effective_db_path(&paths);
    let bind = format!("{DEFAULT_BIND_HOST}:{DEFAULT_PORT}");
    let server_url = format!("http://{bind}");

    spawn_embedded_server(db_path.clone(), bind);

    let host_state = DesktopHostState {
        server_url,
        db_path: db_path.clone(),
        default_namespace: "default".to_string(),
    };

    tauri::Builder::default()
        .manage(host_state)
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        trigger_quick_capture(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            // Register global shortcut CmdOrCtrl+Shift+M for Quick Capture.
            if let Err(err) = app.global_shortcut().register("CmdOrCtrl+Shift+M") {
                eprintln!(
                    "trove-tauri-desktop: could not register global shortcut CmdOrCtrl+Shift+M: {err}"
                );
            }

            // Build native system tray menu.
            let open_item =
                MenuItem::with_id(app, "open_hq", "Open Trove HQ", true, None::<&str>)?;
            let capture_item = MenuItem::with_id(
                app,
                "quick_capture",
                "Quick Capture (CmdOrCtrl+Shift+M)",
                true,
                None::<&str>,
            )?;
            let dream_item =
                MenuItem::with_id(app, "run_dream", "Run Dream Cycle", true, None::<&str>)?;
            let separator = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let tray_menu = Menu::with_items(
                app,
                &[&open_item, &capture_item, &dream_item, &separator, &quit_item],
            )?;

            let dream_db_path = db_path.clone();
            let mut tray_builder = TrayIconBuilder::with_id("trove-tray")
                .menu(&tray_menu)
                .tooltip("Trove HQ — Local Memory Graph (:7370)")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open_hq" => reveal_main_window(app),
                    "quick_capture" => trigger_quick_capture(app),
                    "run_dream" => {
                        let path = dream_db_path.clone();
                        let handle = app.clone();
                        std::thread::spawn(move || {
                            if let Ok(mut store) = MemoryStore::open(&path) {
                                if let Ok(report) = store.dream("default") {
                                    let _ = handle.emit("trove://dream-completed", &report);
                                }
                            }
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        reveal_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            tray_builder.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_server_url,
            get_health,
            trigger_dream
        ])
        .run(tauri::generate_context!())
        .expect("error while running Trove Tauri desktop application");
}
