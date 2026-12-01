//! Named events and mutexes: single instance and messages between processes.

use anyhow::{Context, Result};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE,
};

use crate::i18n;

/// Held by the one tray process.
pub const TRAY_MUTEX: &str = r"Local\MchoseAudioSwitcher.Tray";
/// Held by the one window process.
pub const WINDOW_MUTEX: &str = r"Local\MchoseAudioSwitcher.Window";
/// Held by the one `--update` process.
pub const UPDATE_MUTEX: &str = r"Local\MchoseAudioSwitcher.Update";
/// Window to tray: settings.json changed.
pub const SETTINGS_CHANGED: &str = r"Local\MchoseAudioSwitcher.SettingsChanged";
/// Tray to window: status.json or the settings changed.
pub const STATUS_CHANGED: &str = r"Local\MchoseAudioSwitcher.StatusChanged";
/// A second launch to the tray: show the window.
pub const OPEN_WINDOW: &str = r"Local\MchoseAudioSwitcher.OpenWindow";

/// An event; unless made by `manual`, each `set` releases one wait.
pub struct Event(HANDLE);

// SAFETY: event handles may be used from any thread.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    /// An event private to this process.
    pub fn new() -> Result<Event> {
        Self::create(PCWSTR::null(), false)
    }

    /// A private event that stays set until reused, as overlapped I/O wants.
    pub fn manual() -> Result<Event> {
        Self::create(PCWSTR::null(), true)
    }

    /// Creates the named event, or opens it when another process already did.
    pub fn named(name: &str) -> Result<Event> {
        let name = HSTRING::from(name);
        Self::create(PCWSTR(name.as_ptr()), false)
    }

    fn create(name: PCWSTR, manual: bool) -> Result<Event> {
        // SAFETY: `name` is null or a NUL-terminated string alive for the call.
        let handle = unsafe { CreateEventW(None, manual, false, name) };
        handle.map(Event).context(i18n::current().creating_event)
    }

    pub fn set(&self) {
        // SAFETY: the handle is open while `self` lives.
        let _ = unsafe { SetEvent(self.0) };
    }

    /// Blocks until the event is set.
    pub fn wait(&self) {
        self.wait_ms(INFINITE);
    }

    /// Waits at most `ms`; true when the event was set.
    pub fn wait_ms(&self, ms: u32) -> bool {
        // SAFETY: the handle is open while `self` lives.
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Ownership of a single-instance name, released on drop.
pub struct Claim(HANDLE);

impl Drop for Claim {
    fn drop(&mut self) {
        // SAFETY: closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// `None` when another instance holds the name.
pub fn claim(name: &str) -> Option<Claim> {
    let name = HSTRING::from(name);
    // SAFETY: the name outlives the call; GetLastError is read right after it.
    unsafe {
        let handle = CreateMutexW(None, false, &name).ok()?;
        let existed = GetLastError() == ERROR_ALREADY_EXISTS;
        let claim = Claim(handle);
        (!existed).then_some(claim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(name: &str) -> String {
        format!(r"Local\MchoseTest.{}.{name}", std::process::id())
    }

    #[test]
    fn a_claim_is_exclusive_until_dropped() {
        let name = unique("claim");
        let first = claim(&name);
        assert!(first.is_some());
        assert!(claim(&name).is_none());
        drop(first);
        assert!(claim(&name).is_some());
    }

    #[test]
    fn a_named_event_wakes_the_other_handle_once() {
        let name = unique("event");
        let (a, b) = (Event::named(&name).unwrap(), Event::named(&name).unwrap());
        a.set();
        assert!(b.wait_ms(1000));
        assert!(!b.wait_ms(0), "auto-reset");
    }
}
