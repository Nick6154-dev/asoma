//! The window and the tray icon.

use mirror_web::Offer;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    App, AppHandle, Emitter, LogicalSize, Manager, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tokio::sync::mpsc;
use tracing::error;

use crate::service::Service;

const LABEL: &str = "main";
const OPEN: &str = "open";
const QUIT: &str = "quit";
const FIRST_SIZE: (f64, f64) = (1040.0, 660.0);
/// Narrow enough for a phone held upright.
const MIN_SIZE: (f64, f64) = (240.0, 240.0);
/// Part of the free screen that the picture may take.
const MAX_SCREEN_SHARE: f64 = 0.9;

/// Brings the window to the front, creating it if it was closed.
pub fn open(app: &AppHandle) {
    let result = match app.get_webview_window(LABEL) {
        Some(window) => window
            .unminimize()
            .and_then(|()| window.show())
            .and_then(|()| window.set_focus()),
        None => WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
            .title("Asoma")
            .inner_size(FIRST_SIZE.0, FIRST_SIZE.1)
            .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
            .build()
            .map(drop),
    };
    if let Err(error) = result {
        error!(%error, "cannot open the window");
    }
}

/// Gives the window the shape of `picture`, or its first size without one.
///
/// A window that fills the screen is left alone: the user chose that size.
pub fn fit(window: &WebviewWindow, picture: Option<(f64, f64)>) -> tauri::Result<()> {
    if window.is_maximized()? || window.is_fullscreen()? {
        return Ok(());
    }
    let Some(picture) = picture else {
        window.set_size(LogicalSize::new(FIRST_SIZE.0, FIRST_SIZE.1))?;
        return window.center();
    };
    let monitor = window.current_monitor()?.or(window.primary_monitor()?);
    let Some(monitor) = monitor else {
        return Ok(());
    };
    let (screen, outer, inner) = (
        monitor.work_area().size,
        window.outer_size()?,
        window.inner_size()?,
    );
    let free = (
        f64::from(screen.width) * MAX_SCREEN_SHARE
            - f64::from(outer.width.saturating_sub(inner.width)),
        f64::from(screen.height) * MAX_SCREEN_SHARE
            - f64::from(outer.height.saturating_sub(inner.height)),
    );
    if let Some((width, height)) = largest(picture, free) {
        window.set_size(PhysicalSize::new(width, height))?;
        window.center()?;
    }
    Ok(())
}

/// Largest size with the shape of `picture` that fits in `free`. Small pictures
/// are enlarged too: the first frames often have less detail.
/// `None` if either one is empty.
fn largest(picture: (f64, f64), free: (f64, f64)) -> Option<(f64, f64)> {
    let scale = (free.0 / picture.0).min(free.1 / picture.1);
    (scale.is_finite() && scale > 0.0)
        .then(|| ((picture.0 * scale).round(), (picture.1 * scale).round()))
}

pub fn add_tray(app: &App) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, OPEN, "Abrir / Open", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, QUIT, "Salir / Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Asoma")
        .menu(&Menu::with_items(app, &[&open_item, &quit_item])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            OPEN => open(app),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(drop)
}

/// Passes each offer to the window, opening it if needed.
pub async fn deliver(app: AppHandle, mut offers: mpsc::Receiver<Offer>) {
    while let Some(offer) = offers.recv().await {
        app.state::<Service>().keep(offer);
        open(&app);
        // A window that is still loading asks for the offer by itself.
        if let Err(error) = app.emit("offer", ()) {
            error!(%error, "cannot notify the window");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_keeps_the_shape_of_the_device() {
        let screen = (1728.0, 900.0);
        // An iPhone upright and on its side, and its first, smaller frames.
        assert_eq!(largest((1206.0, 2622.0), screen), Some((414.0, 900.0)));
        assert_eq!(largest((2622.0, 1206.0), screen), Some((1728.0, 795.0)));
        assert_eq!(largest((301.5, 655.5), screen), Some((414.0, 900.0)));
        assert_eq!(largest((0.0, 0.0), screen), None);
        assert_eq!(largest((640.0, 480.0), (-5.0, 10.0)), None);
    }
}
