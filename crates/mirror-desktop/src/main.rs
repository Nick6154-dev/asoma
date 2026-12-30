//! Asoma window for Windows.
//!
//! The process starts the Wi-Fi server on one thread and a window on another.
//! Closing the window frees its memory and leaves the server in the tray.

#![windows_subsystem = "windows"]

mod commands;
mod service;
mod window;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use mirror_config::Config;
use mirror_log::CappedFile;
use tauri::RunEvent;
use tracing::warn;

use crate::service::Service;

const LOG_FILE: &str = "asoma.log";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "cannot start");
            mirror_platform::show_error("Asoma", &error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let settings = mirror_config::default_path();
    let stored = settings.as_deref().map(Config::load).transpose()?.flatten();
    let config = stored.unwrap_or_default();
    start_logging(&config);

    if tauri::webview_version().is_err() {
        return Err(
            "Falta Microsoft Edge WebView2. Usa el instalador de Asoma, que lo incluye.\n\n\
             Microsoft Edge WebView2 is missing. Use the Asoma installer, which includes it."
                .into(),
        );
    }

    let (service, offers) = Service::start(settings.as_deref(), config.web.page)?;
    // Tauri would otherwise create one thread per processor.
    tauri::async_runtime::set(service.runtime());

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            window::open(app);
        }))
        .manage(service)
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::qr,
            commands::renew_code,
            commands::take_offer,
            commands::answer,
            commands::refuse,
            commands::fit_window,
            commands::set_fullscreen,
            commands::note,
            commands::open_log,
        ])
        .setup(|app| {
            window::add_tray(app)?;
            window::open(app.handle());
            tauri::async_runtime::spawn(window::deliver(app.handle().clone(), offers));
            Ok(())
        })
        .build(tauri::generate_context!())?
        .run(|_, event| {
            // Without a code, the reason is that the last window was closed.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
    Ok(())
}

/// The log, next to the settings.
fn log_path() -> Option<PathBuf> {
    mirror_config::default_path().map(|settings| settings.with_file_name(LOG_FILE))
}

/// There is no console, so the log always goes to a file of limited size.
fn start_logging(config: &Config) {
    let file = log_path().map(|path| CappedFile::open(&path));
    let (file, error) = match file.transpose() {
        Ok(file) => (file, None),
        Err(error) => (None, Some(error)),
    };
    // Logging is an aid: the program still works without it.
    if mirror_log::init(config.log.level, file).is_ok()
        && let Some(error) = error
    {
        warn!(%error, "cannot open the log file");
    }
}
