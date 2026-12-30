//! Finds iPhones and iPads connected by cable.

use std::io;
use std::ptr;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_DRP_SERVICE, CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT,
    CM_Get_DevNode_Registry_PropertyW, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};

const FILTER: u32 = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
const APPLE: &str = r"USB\VID_05AC&PID_";
const MAX_SERVICE_CHARS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppleKind {
    IPad,
    IPhone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppleDevice {
    pub kind: AppleKind,
    /// Windows service that controls the device, or `None` without a driver.
    pub driver: Option<String>,
}

/// Lists the iPhones and iPads that are connected now.
pub fn apple_devices() -> io::Result<Vec<AppleDevice>> {
    Ok(split_list(&present_usb_devices()?)
        .filter_map(|id| {
            Some(AppleDevice {
                kind: kind(&String::from_utf16_lossy(id))?,
                driver: driver(id),
            })
        })
        .collect())
}

/// Recognises the device itself and skips its interfaces (`&MI_00`).
fn kind(id: &str) -> Option<AppleKind> {
    let id = id.to_ascii_uppercase();
    let (product, _serial) = id.strip_prefix(APPLE)?.split_once('\\')?;
    match product {
        "12AB" => Some(AppleKind::IPad),
        "12A8" => Some(AppleKind::IPhone),
        _ => None,
    }
}

/// Windows returns zero-terminated strings one after another.
fn split_list(list: &[u16]) -> impl Iterator<Item = &[u16]> {
    list.split(|&unit| unit == 0).filter(|id| !id.is_empty())
}

fn present_usb_devices() -> io::Result<Vec<u16>> {
    let filter = wide("USB");
    let mut length = 0;
    // SAFETY: `filter` ends in zero and `length` is writable.
    let status = unsafe { CM_Get_Device_ID_List_SizeW(&mut length, filter.as_ptr(), FILTER) };
    check(status)?;
    let mut list = vec![0; length as usize];
    // SAFETY: `list` has room for the `length` units announced to Windows.
    let status =
        unsafe { CM_Get_Device_ID_ListW(filter.as_ptr(), list.as_mut_ptr(), length, FILTER) };
    check(status)?;
    Ok(list)
}

fn driver(id: &[u16]) -> Option<String> {
    let id: Vec<u16> = id.iter().copied().chain([0]).collect();
    let mut device = 0;
    // SAFETY: `id` ends in zero and `device` is writable.
    let status = unsafe { CM_Locate_DevNodeW(&mut device, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    check(status).ok()?;

    let mut service = [0u16; MAX_SERVICE_CHARS];
    let mut bytes = u32::try_from(size_of_val(&service)).ok()?;
    // SAFETY: `service` has room for `bytes` bytes, and the type is optional.
    let status = unsafe {
        CM_Get_DevNode_Registry_PropertyW(
            device,
            CM_DRP_SERVICE,
            ptr::null_mut(),
            service.as_mut_ptr().cast(),
            &mut bytes,
            0,
        )
    };
    check(status).ok()?;
    let service = split_list(&service).next()?;
    Some(String::from_utf16_lossy(service))
}

fn check(status: u32) -> io::Result<()> {
    if status == CR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "device manager error {status:#x}"
        )))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn recognises_devices_but_not_their_interfaces() {
        assert_eq!(kind(r"USB\VID_05AC&PID_12AB\00008"), Some(AppleKind::IPad));
        assert_eq!(kind(r"usb\vid_05ac&pid_12a8\1"), Some(AppleKind::IPhone));
        assert_eq!(kind(r"USB\VID_05AC&PID_12AB&MI_00\6&1"), None);
        // An Apple keyboard, and another brand.
        assert_eq!(kind(r"USB\VID_05AC&PID_024F\1"), None);
        assert_eq!(kind(r"USB\VID_046D&PID_12AB\1"), None);
    }

    #[test]
    fn reads_the_devices_of_this_computer() {
        // Virtual machines may have no USB device at all, which is not an error.
        apple_devices().unwrap();
        for id in split_list(&present_usb_devices().unwrap()) {
            assert!(String::from_utf16_lossy(id).starts_with(r"USB\"));
            driver(id);
        }
    }
}
