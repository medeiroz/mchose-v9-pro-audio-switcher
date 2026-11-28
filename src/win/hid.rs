//! Listens to the headset's USB receiver. The only thing ever written to it is
//! the battery query, once per connection, to learn the current state.

use std::ffi::c_void;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use anyhow::{bail, Result};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_Register_Notification,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_NOTIFY_ACTION,
    CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
};
use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetHidGuid;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};

use super::events::Event;
use crate::signal::{self, Headset};

#[derive(Debug, PartialEq, Eq)]
pub enum HidEvent {
    Connected,
    Disconnected,
    Report(Headset),
}

/// Whether a device interface path is the receiver channel that reports the
/// headset state.
pub fn matches_receiver(path: &str) -> bool {
    path.to_ascii_lowercase().contains("vid_291d&pid_385d&mi_00&col05")
}

/// After a read error with the receiver still plugged in no arrival follows,
/// so the reader looks once more after this long.
const RETRY_MS: u32 = 2000;

/// Starts the reader thread. Every message on `tx` is followed by `wake.set()`.
/// The thread sleeps in `ReadFile` or waiting for a device to arrive.
pub fn spawn_reader(tx: Sender<HidEvent>, wake: Arc<Event>) -> Result<()> {
    // Registered before the first search, so no arrival is missed.
    let arrival = watch_arrivals()?;
    std::thread::Builder::new().name("receiver".into()).stack_size(64 * 1024).spawn(move || {
        let send = |event| {
            let sent = tx.send(event).is_ok();
            wake.set();
            sent
        };
        loop {
            let Some(handle) = open_receiver() else {
                arrival.wait();
                continue;
            };
            if !send(HidEvent::Connected) {
                return;
            }
            // Reports arrive only on changes, so ask for the current state. The
            // answer is queued on the handle and read below. Without it the
            // state is simply learned at the next change.
            // SAFETY: a synchronous write from a static buffer.
            let _ = unsafe { WriteFile(handle, Some(&signal::BATTERY_QUERY), None, None) };
            let mut report = [0u8; 64];
            loop {
                let mut read = 0u32;
                // SAFETY: a synchronous read into a buffer that outlives it.
                let result = unsafe { ReadFile(handle, Some(&mut report), Some(&mut read), None) };
                if result.is_err() {
                    break;
                }
                if let Some(state) = signal::parse(&report[..read as usize]) {
                    if !send(HidEvent::Report(state)) {
                        return;
                    }
                }
            }
            // SAFETY: opened above, closed once.
            let _ = unsafe { CloseHandle(handle) };
            if !send(HidEvent::Disconnected) {
                return;
            }
            arrival.wait_ms(RETRY_MS);
        }
    })?;
    Ok(())
}

/// An event set whenever a HID interface arrives. The registration lasts for
/// the whole process.
fn watch_arrivals() -> Result<&'static Event> {
    unsafe extern "system" fn on_notify(
        _: HCMNOTIFICATION,
        context: *const c_void,
        action: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        if action == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL {
            // SAFETY: the context is the leaked event registered below.
            unsafe { &*(context as *const Event) }.set();
        }
        0 // ERROR_SUCCESS
    }

    let event: &'static Event = Box::leak(Box::new(Event::new()?));
    let mut filter = CM_NOTIFY_FILTER {
        cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        ..Default::default()
    };
    // The union member matching `FilterType`.
    filter.u.DeviceInterface.ClassGuid = unsafe { HidD_GetHidGuid() };
    let mut registration = HCMNOTIFICATION::default();
    // SAFETY: the filter is read during the call; the context is 'static.
    let result = unsafe {
        CM_Register_Notification(
            &filter,
            Some(event as *const Event as *const c_void),
            Some(on_notify),
            &mut registration,
        )
    };
    if result != CR_SUCCESS {
        bail!("não foi possível acompanhar a conexão do receptor (erro {})", result.0);
    }
    Ok(event)
}

/// The interface paths of the HID devices present right now.
fn hid_paths() -> Vec<String> {
    // SAFETY: the size is queried first and the buffer has that size.
    unsafe {
        let guid = HidD_GetHidGuid();
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let mut len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, PCWSTR::null(), flags) != CR_SUCCESS
        {
            return Vec::new();
        }
        let mut list = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&guid, PCWSTR::null(), &mut list, flags) != CR_SUCCESS {
            return Vec::new();
        }
        list.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

fn open_receiver() -> Option<HANDLE> {
    let path = HSTRING::from(hid_paths().into_iter().find(|p| matches_receiver(p))?);
    let open = |access: u32| {
        // SAFETY: the path outlives the call.
        unsafe {
            CreateFileW(
                &path,
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .ok()
    };
    // Without write access it can still listen, just not ask.
    open(GENERIC_READ.0 | GENERIC_WRITE.0).or_else(|| open(GENERIC_READ.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the receiver plugged in:
    /// `cargo test reader_learns_the_state -- --ignored`.
    #[test]
    #[ignore = "needs the receiver"]
    fn reader_learns_the_state_without_waiting_for_a_change() {
        let wait = std::time::Duration::from_secs(2);
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_reader(tx, Arc::new(Event::new().unwrap())).unwrap();
        assert_eq!(rx.recv_timeout(wait), Ok(HidEvent::Connected));
        let first = rx.recv_timeout(wait);
        assert!(matches!(first, Ok(HidEvent::Report(_))), "{first:?}");
        println!("{first:?}");
    }

    #[test]
    fn receiver_path_matches_only_col05() {
        assert!(matches_receiver(r"\\?\HID#VID_291D&PID_385D&MI_00&COL05#a&1#{4d1e55b2}"));
        assert!(matches_receiver(r"\\?\hid#vid_291d&pid_385d&mi_00&col05#a&1#{4d1e55b2}"));
        assert!(!matches_receiver(r"\\?\HID#VID_291D&PID_385D&MI_00&COL06#a&1#{4d1e55b2}"));
    }
}
