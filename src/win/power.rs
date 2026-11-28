//! Learns when the PC comes back from sleep.

use std::ffi::c_void;
use std::sync::Arc;

use anyhow::{bail, Result};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    PowerRegisterSuspendResumeNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS,
};
use windows::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC};

use super::events::Event;

/// Sets `resumed` every time the PC wakes up. Lasts for the whole process.
pub fn watch_resume(resumed: Arc<Event>) -> Result<()> {
    let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(on_power_event),
        // Never released: the notification can arrive at any time.
        Context: Arc::into_raw(resumed) as *mut c_void,
    }));
    let mut registration = std::ptr::null_mut();
    // SAFETY: with DEVICE_NOTIFY_CALLBACK the recipient is the parameters,
    // which are never released.
    let result = unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            HANDLE(parameters as *mut _ as *mut c_void),
            &mut registration,
        )
    };
    if result != ERROR_SUCCESS {
        bail!("não foi possível acompanhar a suspensão do PC (erro {})", result.0);
    }
    Ok(())
}

/// Called by Windows on a thread of its own. `context` is an `Event`.
unsafe extern "system" fn on_power_event(
    context: *const c_void,
    kind: u32,
    _: *const c_void,
) -> u32 {
    // Sent on every wake-up, with or without someone at the PC.
    if kind == PBT_APMRESUMEAUTOMATIC {
        // SAFETY: the caller passes the context registered above.
        unsafe { &*(context as *const Event) }.set();
    }
    0 // ERROR_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::PBT_APMSUSPEND;

    #[test]
    fn only_resuming_sets_the_event() {
        let event = Event::new().unwrap();
        let context = &event as *const Event as *const c_void;
        // SAFETY: `context` points to an event alive for both calls.
        unsafe { on_power_event(context, PBT_APMSUSPEND, std::ptr::null()) };
        assert!(!event.wait_ms(0));
        unsafe { on_power_event(context, PBT_APMRESUMEAUTOMATIC, std::ptr::null()) };
        assert!(event.wait_ms(0));
    }

    #[test]
    fn windows_accepts_the_registration() {
        watch_resume(Arc::new(Event::new().unwrap())).unwrap();
    }
}
