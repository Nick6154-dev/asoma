//! Messages for errors that happen before there is a window.

use std::ptr;

use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

/// Shows an error and waits until the user closes it.
pub fn show_error(title: &str, message: &str) {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (title, message) = (wide(title), wide(message));
    // SAFETY: both texts end in zero and outlive the call. No owner window is
    // needed.
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}
