//! What the window can ask the program to do.

use std::path::PathBuf;
use std::process::Command;

use mirror_platform::AppleKind;
use mirror_web::Refusal;
use qrcode::{Color, EcLevel, QrCode};
use serde::Serialize;
use tauri::{State, WebviewWindow};
use tracing::{info, warn};

use crate::service::{self, Service};
use crate::window;

const MAX_NOTE_CHARS: usize = 300;

type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Serialize)]
pub struct Status {
    code: String,
    /// `None` without a network.
    link: Option<Link>,
    /// Public page that avoids the certificate warning, or an empty text.
    page: String,
    /// Devices connected by cable.
    cable: Vec<CableDevice>,
}

#[derive(Debug, Serialize)]
struct Link {
    address: String,
    qr: Qr,
}

/// Outline of the dark squares, as an SVG path.
#[derive(Debug, Serialize)]
pub struct Qr {
    size: usize,
    path: String,
}

#[derive(Debug, Serialize)]
struct CableDevice {
    name: &'static str,
    driver: Option<String>,
}

#[tauri::command]
pub fn status(service: State<'_, Service>) -> Status {
    let code = service.access.code();
    let link = service::address(service.port).ok().and_then(|address| {
        let qr = qr(&format!("https://{address}/#{code}"))?;
        Some(Link { address, qr })
    });
    let cable = mirror_platform::apple_devices().unwrap_or_else(|error| {
        warn!(%error, "cannot list the USB devices");
        Vec::new()
    });
    Status {
        code,
        link,
        page: service.page.clone(),
        cable: cable
            .into_iter()
            .map(|device| CableDevice {
                name: match device.kind {
                    AppleKind::IPad => "iPad",
                    AppleKind::IPhone => "iPhone",
                },
                driver: device.driver,
            })
            .collect(),
    }
}

#[tauri::command]
pub fn renew_code(service: State<'_, Service>) -> Result<()> {
    service.access.renew().map_err(|error| error.to_string())
}

/// Returns the WebRTC offer that is waiting, if there is one.
#[tauri::command]
pub fn take_offer(service: State<'_, Service>) -> Option<String> {
    service.take()
}

#[tauri::command]
pub fn answer(service: State<'_, Service>, sdp: String) {
    service.reply(Ok(sdp));
}

#[tauri::command]
pub fn refuse(service: State<'_, Service>) {
    service.reply(Err(Refusal));
}

/// Gives the window the shape of `picture`, or its first size without one.
#[tauri::command]
pub fn fit_window(window: WebviewWindow, picture: Option<(f64, f64)>) -> Result<()> {
    window::fit(&window, picture).map_err(|error| {
        warn!(%error, "cannot fit the window");
        error.to_string()
    })
}

#[tauri::command]
pub fn set_fullscreen(window: WebviewWindow, enabled: bool) -> Result<()> {
    window
        .set_fullscreen(enabled)
        .map_err(|error| error.to_string())
}

/// Writes what happens to a shared screen to the log.
#[tauri::command]
pub fn note(text: String, warning: bool) {
    // Part of the text may come from the device.
    let text: String = text
        .chars()
        .filter(|char| !char.is_control())
        .take(MAX_NOTE_CHARS)
        .collect();
    if warning {
        warn!(target: "sharing", "{text}");
    } else {
        info!(target: "sharing", "{text}");
    }
}

#[tauri::command]
pub fn open_log() -> Result<()> {
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    let (Some(windows), Some(log)) = (windows, crate::log_path()) else {
        return Err("the log has no place".into());
    };
    // The full path, so another program with the same name is never used.
    Command::new(windows.join("notepad.exe"))
        .arg(log)
        .spawn()
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Draws a QR code. `None` if the text is too long.
#[tauri::command]
pub fn qr(text: &str) -> Option<Qr> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
    let size = code.width();
    let mut path = String::new();
    for (index, color) in code.into_colors().into_iter().enumerate() {
        if color == Color::Dark {
            path.push_str(&format!("M{} {}h1v1h-1z", index % size, index / size));
        }
    }
    Some(Qr { size, path })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_qr_code_has_its_corner_marks() {
        let qr = qr("https://192.168.0.7:47800/#ABC234").unwrap();
        // A mark is a 7 × 7 square ring with a filled centre.
        assert!(qr.path.starts_with("M0 0h1v1h-1zM1 0h1v1h-1z"));
        assert!(!qr.path.contains("M1 1h"));
        assert!(qr.path.contains("M3 3h"));
        assert!(qr.size >= 21);
    }
}
