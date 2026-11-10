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

use tauri::webview::NewWindowResponse;
use tauri::{Manager, WebviewWindowBuilder};

use crate::app_state::AppState;
use crate::discovery::ScanLimits;
use crate::persistence::sqlite::SqliteStore;
use crate::services::archaeology::ArchaeologyService;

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
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|_| "The app data directory is unavailable.")?;
            std::fs::create_dir_all(&app_data_dir)
                .map_err(|_| "The app data directory could not be created.")?;
            let store = SqliteStore::open(&app_data_dir.join("relic.sqlite"))
                .map_err(|_| "The local artifact store could not be opened.")?;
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
                .ok_or("The main window is not configured.")?;
            WebviewWindowBuilder::from_config(app.handle(), &window_config)?
                .on_navigation(is_app_url)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()?;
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
