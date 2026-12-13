//! RE.LIC application library.
//!
//! The binary is a thin entry point so the scan pipeline, DTO mapping, and
//! persistence boundary can be exercised by integration tests.

pub mod app_state;
pub mod commands;
pub mod detectors;
pub mod discovery;
pub mod domain;
pub mod error;
pub mod export;
pub mod intelligence;
pub mod persistence;
pub mod services;

use std::io::Write;
use std::path::PathBuf;

use tauri::webview::NewWindowResponse;
use tauri::{Manager, WebviewWindowBuilder};

use crate::app_state::AppState;
use crate::discovery::ScanLimits;
use crate::persistence::sqlite::SqliteStore;
use crate::services::archaeology::ArchaeologyService;

const STARTUP_LOG: &str = "relic-startup.log";

/// Only the app data folder is used: there is no temp-folder fallback, so a
/// failure to resolve it means no log line is written.
fn startup_log_path<R: tauri::Runtime>(app: &tauri::App<R>) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|directory| directory.join(STARTUP_LOG))
}

/// Records a path-free startup failure and shows a native dialog. The renderer
/// does not exist yet at this point, so this is the only way to tell the user
/// why the application did not open.
fn startup_failure<R: tauri::Runtime>(
    app: &tauri::App<R>,
    code: &'static str,
    message: &'static str,
) -> Box<dyn std::error::Error> {
    if let Some(path) = startup_log_path(app) {
        if let Some(directory) = path.parent() {
            let _ = std::fs::create_dir_all(directory);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                file,
                "{} startup failure: {code}",
                chrono::Utc::now().to_rfc3339()
            );
        }
    }
    #[cfg(windows)]
    {
        let _ = rfd::MessageDialog::new()
            .set_title("RE.LIC could not start")
            .set_description(message)
            .set_level(rfd::MessageLevel::Error)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
    // The dialog is Windows-only; other targets only write the log line.
    #[cfg(not(windows))]
    let _ = message;
    Box::new(std::io::Error::other(code))
}

/// Only the bundled app origin may navigate the main webview. In production
/// Tauri serves the app from `tauri://localhost` (macOS/Linux) or
/// `http://tauri.localhost` (Windows); the Vite origin is additionally allowed
/// in development builds. Scheme, host, and port must all match: a loopback
/// server on another port is a different local origin and is not the app.
fn is_app_url(url: &tauri::Url) -> bool {
    let origin = (url.scheme(), url.host_str(), url.port());
    if matches!(
        origin,
        ("tauri", Some("localhost"), None) | ("http", Some("tauri.localhost"), None)
    ) {
        return true;
    }
    cfg!(dev)
        && matches!(
            origin,
            ("http", Some("localhost" | "127.0.0.1"), Some(5173))
        )
}

pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir().map_err(|_| {
                startup_failure(
                    app,
                    "app-data-dir",
                    "The local application data folder is unavailable. RE.LIC did not change your files.",
                )
            })?;
            std::fs::create_dir_all(&app_data_dir).map_err(|_| {
                startup_failure(
                    app,
                    "app-data-create",
                    "The local application data folder could not be created. RE.LIC did not change your files.",
                )
            })?;
            let store = SqliteStore::open(&app_data_dir.join("relic.sqlite")).map_err(|_| {
                startup_failure(
                    app,
                    "vault-open",
                    "The local vault could not be opened. It may be corrupt or created by a newer RE.LIC version. Your scanned folders were not changed.",
                )
            })?;
            app.manage(AppState::new(ArchaeologyService::new(
                store,
                ScanLimits::default(),
            )));

            // The window is created here rather than by the configuration so
            // its navigation and new-window policy is applied before the first
            // page loads.
            let window_config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or_else(|| {
                    startup_failure(
                        app,
                        "window-config",
                        "The main window is not configured. Reinstall RE.LIC.",
                    )
                })?;
            let window = WebviewWindowBuilder::from_config(app.handle(), &window_config)
                .map_err(|_| {
                    startup_failure(
                        app,
                        "window-config-read",
                        "The main window configuration could not be read. Reinstall RE.LIC.",
                    )
                })?
                .on_navigation(is_app_url)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()
                .map_err(|_| {
                    startup_failure(
                        app,
                        "window-build",
                        "The main window could not be created. Restart RE.LIC; if it persists, reinstall the application.",
                    )
                })?;

            // Tauri reports a dropped folder to Rust here. The absolute path is
            // staged in AppState and exchanged for an opaque token, so the
            // renderer can start a scan without ever seeing the path.
            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
                {
                    handle.state::<AppState>().stage_drop(paths);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::select_source_directory,
            commands::scan_source,
            commands::cancel_scan,
            commands::get_artifact,
            commands::list_artifacts,
            commands::delete_artifact,
            commands::load_demo_artifact,
            commands::export_artifact_markdown,
            commands::get_preferences,
            commands::save_preferences,
            commands::take_dropped_source,
            commands::compare_artifact,
            commands::read_evidence_preview,
        ])
        .run(tauri::generate_context!());

    if result.is_err() {
        eprintln!("RE.LIC failed to start.");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::is_app_url;

    #[test]
    fn navigation_is_limited_to_bundled_origins() {
        assert!(is_app_url(
            &tauri::Url::parse("tauri://localhost/index.html").unwrap()
        ));
        assert!(is_app_url(
            &tauri::Url::parse("http://tauri.localhost/index.html").unwrap()
        ));
        assert!(!is_app_url(
            &tauri::Url::parse("https://example.com/").unwrap()
        ));
        assert!(!is_app_url(
            &tauri::Url::parse("file:///C:/Windows/System32/calc.exe").unwrap()
        ));
        assert!(!is_app_url(
            &tauri::Url::parse("javascript:alert(1)").unwrap()
        ));
    }

    #[test]
    fn navigation_rejects_lookalike_local_origins() {
        // Another loopback port is a different origin and could be served by
        // any local process, so it must not inherit the app's command access.
        assert!(!is_app_url(
            &tauri::Url::parse("http://tauri.localhost:8080/").unwrap()
        ));
        assert!(!is_app_url(
            &tauri::Url::parse("tauri://evil.example/index.html").unwrap()
        ));
        assert!(!is_app_url(
            &tauri::Url::parse("tauri://localhost:8080/index.html").unwrap()
        ));
        assert!(!is_app_url(
            &tauri::Url::parse("https://tauri.localhost/").unwrap()
        ));
        assert_eq!(
            is_app_url(&tauri::Url::parse("http://localhost:5173/").unwrap()),
            cfg!(dev)
        );
    }
}
