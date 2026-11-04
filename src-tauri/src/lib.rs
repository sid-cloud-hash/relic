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
pub mod persistence;
pub mod services;

use tauri::Manager;

use crate::app_state::AppState;
use crate::discovery::ScanLimits;
use crate::persistence::sqlite::SqliteStore;
use crate::services::archaeology::ArchaeologyService;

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
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::select_source_directory,
            commands::scan_source,
            commands::cancel_scan,
            commands::get_artifact,
            commands::list_artifacts,
            commands::load_demo_artifact,
        ])
        .run(tauri::generate_context!());

    if result.is_err() {
        eprintln!("RE.LIC failed to start.");
        std::process::exit(1);
    }
}
