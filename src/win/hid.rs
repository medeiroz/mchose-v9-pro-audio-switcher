//! Listens to the headset's USB receiver. The only thing ever written to it is
//! the battery query: when it connects and when the PC wakes up, to learn the
//! current state, and when the user looks at the app, to refresh the level.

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
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::Threading::{WaitForMultipleObjects, INFINITE};
use windows::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};

use super::events::Event;
use crate::i18n;
use crate::signal::{self, Headset, Reading};

#[derive(Debug, PartialEq, Eq)]
pub enum HidEvent {
    Connected,
    Disconnected,
    Report(Reading),
}

/// Whether a device interface path is the receiver channel that reports the
/// headset state.
pub fn matches_receiver(path: &str) -> bool {
    path.to_ascii_lowercase()
        .contains("vid_291d&pid_385d&mi_00&col05")
}

/// After a read error with the receiver still plugged in no arrival follows,
/// so the reader looks once more after this long.
const RETRY_MS: u32 = 2000;

/// How long an answer to the battery query may take; it usually takes 25 ms.
const ANSWER_MS: u32 = 500;
/// Queries left unanswered before the headset is taken as off.
const QUERIES: u32 = 3;

#[derive(Debug, PartialEq, Eq)]
enum Silence {
    AskAgain,
    AssumeOff,
}

/// Learning the state after a connection or a sleep. Reports arrive only on
/// changes, so the receiver is asked; with the headset off it does not answer.
struct Probe {
    /// Queries sent while waiting for an answer; zero when not waiting.
    sent: u32,
}

impl Probe {
    fn asking() -> Probe {
        Probe { sent: 1 }
    }

    /// How long to wait for the next report.
    fn timeout(&self) -> u32 {
        if self.sent == 0 {
            INFINITE
        } else {
            ANSWER_MS
        }
    }

    /// That time ran out.
    fn silence(&mut self) -> Silence {
        if self.sent < QUERIES {
            self.sent += 1;
            Silence::AskAgain
        } else {
            self.settle();
            Silence::AssumeOff
        }
    }

    /// Nothing to wait for any more.
    fn settle(&mut self) {
        self.sent = 0;
    }
}

/// Starts the reader thread. Every message on `tx` is followed by `wake.set()`.
/// The thread sleeps waiting for a report or for a device to arrive. Setting
/// `query` makes it ask the receiver for the battery again; setting `resumed`
/// makes it learn the state anew, as the PC may have slept through a change.
pub fn spawn_reader(
    tx: Sender<HidEvent>,
    wake: Arc<Event>,
    query: Arc<Event>,
    resumed: Arc<Event>,
) -> Result<()> {
    // Registered before the first search, so no arrival is missed.
    let arrival = watch_arrivals()?;
    let (read_done, write_done) = (Event::manual()?, Event::manual()?);
    std::thread::Builder::new()
        .name("receiver".into())
        .stack_size(64 * 1024)
        .spawn(move || {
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
                if !listen(handle, &read_done, &write_done, [&query, &resumed], &send) {
                    return;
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

/// Reports the state until the receiver stops answering reads; false once
/// nobody is listening.
fn listen(
    handle: HANDLE,
    read_done: &Event,
    write_done: &Event,
    [query, resumed]: [&Event; 2],
    send: &impl Fn(HidEvent) -> bool,
) -> bool {
    let mut probe = start_probe(handle, write_done);
    let mut report = [0u8; 64];
    loop {
        let mut transfer = OVERLAPPED {
            hEvent: read_done.raw(),
            ..Default::default()
        };
        // SAFETY: the buffer and `transfer` stay put until the read has ended:
        // every way out of the wait below either saw it end or cancels it.
        let started = unsafe { ReadFile(handle, Some(&mut report), None, Some(&mut transfer)) };
        if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            return true;
        }
        let waits = [read_done.raw(), query.raw(), resumed.raw()];
        loop {
            // SAFETY: both events outlive the wait.
            let woke = unsafe { WaitForMultipleObjects(&waits, false, probe.timeout()) };
            if woke == WAIT_OBJECT_0 {
                break;
            } else if woke.0 == WAIT_OBJECT_0.0 + 1 {
                // The level is wanted now. With the headset off nothing comes back.
                ask(handle, write_done);
            } else if woke.0 == WAIT_OBJECT_0.0 + 2 {
                probe = start_probe(handle, write_done);
            } else if woke == WAIT_TIMEOUT {
                match probe.silence() {
                    Silence::AskAgain => {
                        if !ask(handle, write_done) {
                            probe.settle();
                        }
                    }
                    Silence::AssumeOff => {
                        let off = Reading {
                            headset: Headset::Off,
                            battery: None,
                        };
                        if !send(HidEvent::Report(off)) {
                            cancel(handle, &transfer);
                            return false;
                        }
                    }
                }
            } else {
                cancel(handle, &transfer);
                return true;
            }
        }
        let mut read = 0u32;
        // SAFETY: the read started above has ended.
        if unsafe { GetOverlappedResult(handle, &transfer, &mut read, false) }.is_err() {
            return true;
        }
        if let Some(reading) = signal::parse(&report[..read as usize]) {
            probe.settle();
            if !send(HidEvent::Report(reading)) {
                return false;
            }
        }
    }
}
/// Asks for the state and starts waiting for the answer.
fn start_probe(handle: HANDLE, write_done: &Event) -> Probe {
    let mut probe = Probe::asking();
    // A query that cannot be sent says nothing about the headset.
    if !ask(handle, write_done) {
        probe.settle();
    }
    probe
}

/// Sends the battery query; false when it could not be written.
fn ask(handle: HANDLE, done: &Event) -> bool {
    let mut transfer = OVERLAPPED {
        hEvent: done.raw(),
        ..Default::default()
    };
    // SAFETY: `transfer` outlives the write, which ends or is cancelled here.
    unsafe {
        let started = WriteFile(
            handle,
            Some(&signal::BATTERY_QUERY),
            None,
            Some(&mut transfer),
        );
        if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            return false;
        }
        let mut written = 0;
        let sent = GetOverlappedResultEx(handle, &transfer, &mut written, ANSWER_MS, false).is_ok();
        if !sent {
            cancel(handle, &transfer);
        }
        sent
    }
}

/// Cancels a transfer and waits until Windows has let go of its buffers.
fn cancel(handle: HANDLE, transfer: &OVERLAPPED) {
    let mut moved = 0;
    // SAFETY: `transfer` belongs to a transfer on this handle.
    unsafe {
        let _ = CancelIoEx(handle, Some(transfer));
        let _ = GetOverlappedResult(handle, transfer, &mut moved, true);
    }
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
        bail!((i18n::current().watching_receiver)(result.0));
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
        list.split(|&c| c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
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
                FILE_FLAG_OVERLAPPED,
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
        let event = || Arc::new(Event::new().unwrap());
        let (query, resumed) = (event(), event());
        spawn_reader(tx, event(), query.clone(), resumed.clone()).unwrap();
        assert_eq!(rx.recv_timeout(wait), Ok(HidEvent::Connected));
        let first = rx.recv_timeout(wait);
        assert!(matches!(first, Ok(HidEvent::Report(_))), "{first:?}");
        println!("{first:?}");
        // With the headset on, asking again brings the level once more.
        if matches!(
            first,
            Ok(HidEvent::Report(Reading {
                headset: Headset::On,
                ..
            }))
        ) {
            query.set();
            let again = rx.recv_timeout(wait);
            assert!(matches!(again, Ok(HidEvent::Report(_))), "{again:?}");
            println!("{again:?}");
        }
        // Back from sleep the state is learned anew, whatever it is: a reply
        // while on, three silent queries while off.
        resumed.set();
        let after = rx.recv_timeout(wait);
        assert!(matches!(after, Ok(HidEvent::Report(_))), "{after:?}");
        println!("{after:?}");
    }

    #[test]
    fn a_receiver_silent_to_three_queries_means_off() {
        let mut probe = Probe::asking();
        assert_eq!(probe.timeout(), 500);
        assert_eq!(probe.silence(), Silence::AskAgain);
        assert_eq!(probe.silence(), Silence::AskAgain);
        assert_eq!(probe.silence(), Silence::AssumeOff);
        assert_eq!(probe.timeout(), INFINITE, "nothing left to wait for");
        // an answer, or a query that could not be sent, ends the waiting
        let mut probe = Probe::asking();
        probe.settle();
        assert_eq!(probe.timeout(), INFINITE);
    }

    #[test]
    fn receiver_path_matches_only_col05() {
        assert!(matches_receiver(
            r"\\?\HID#VID_291D&PID_385D&MI_00&COL05#a&1#{4d1e55b2}"
        ));
        assert!(matches_receiver(
            r"\\?\hid#vid_291d&pid_385d&mi_00&col05#a&1#{4d1e55b2}"
        ));
        assert!(!matches_receiver(
            r"\\?\HID#VID_291D&PID_385D&MI_00&COL06#a&1#{4d1e55b2}"
        ));
    }
}
