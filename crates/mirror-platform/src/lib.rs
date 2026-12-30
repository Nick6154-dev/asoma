//! Windows services behind safe functions.
//!
//! This is the only crate of the workspace that contains `unsafe` code.

#![cfg(windows)]

mod dialog;
mod secret;
mod usb;

pub use dialog::show_error;
pub use secret::{protect, unprotect};
pub use usb::{AppleDevice, AppleKind, apple_devices};
