//! "Start with Windows": a value under the current user's `Run` key.

use std::path::Path;
use std::sync::mpsc;

use anyhow::{Context, Result};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WAIT_OBJECT_0};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW, RegNotifyChangeKeyValue,
    RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
    REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{WaitForMultipleObjects, INFINITE};

use super::events::Event;
use crate::i18n;

const VALUE: PCWSTR = w!("MchoseAudioSwitcher");

/// Where the entry lives; the tests point it at scratch keys.
#[derive(Clone, Copy)]
struct Keys {
    run: PCWSTR,
    /// Where Task Manager and Settings record that an entry is switched off.
    approved: PCWSTR,
}

// SAFETY: the pointers lead to strings that are never changed or freed.
unsafe impl Send for Keys {}

const WINDOWS: Keys = Keys {
    run: w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
    approved: w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
};

/// The command Windows runs at logon.
pub fn command(exe: &Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

/// The entry exists, even if the user switched it off in Windows.
pub fn is_registered() -> bool {
    WINDOWS.is_registered()
}

/// Windows will run the app at the next logon.
pub fn is_enabled() -> bool {
    WINDOWS.is_enabled()
}

/// Turning it on also undoes a switch-off made in Windows.
pub fn set_enabled(on: bool) -> Result<()> {
    WINDOWS.set_enabled(on)
}

/// Calls `on_change` when an entry appears, goes or is switched off, whoever
/// did it. The watch lasts for the whole process.
pub fn watch(on_change: impl Fn() + Send + 'static) -> Result<()> {
    WINDOWS.watch(on_change)
}

impl Keys {
    fn watch(self, on_change: impl Fn() + Send + 'static) -> Result<()> {
        // Windows drops a notification when the thread that asked for it ends,
        // so the thread that asks is the one that waits.
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new()
            .name("autostart".into())
            .spawn(move || {
                // `self` whole: its paths alone may not cross threads.
                let keys = self;
                let watched =
                    Watched::new(keys.run).and_then(|run| Ok([run, Watched::new(keys.approved)?]));
                let watched = match watched {
                    Ok(watched) => watched,
                    Err(e) => return drop(ready.send(Err(e))),
                };
                let _ = ready.send(Ok(()));
                let changed = watched.each_ref().map(|one| one.changed.raw());
                loop {
                    // SAFETY: the events live as long as `watched`.
                    let woke = unsafe { WaitForMultipleObjects(&changed, false, INFINITE) };
                    let index = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                    let Some(one) = watched.get(index) else {
                        return;
                    };
                    // Asked again before looking, so no change slips in between.
                    let again = one.ask();
                    on_change();
                    if again.is_err() {
                        return;
                    }
                }
            })?;
        started.recv()?.context(i18n::current().watching_autostart)
    }

    fn is_registered(&self) -> bool {
        // SAFETY: only asks whether the value exists; no output buffers.
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                self.run,
                VALUE,
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        };
        result == ERROR_SUCCESS
    }

    fn is_enabled(&self) -> bool {
        self.is_registered() && !self.is_switched_off()
    }

    /// Task Manager and Settings leave the entry in place and mark it in a
    /// second key: an odd first byte means off. No mark means on.
    fn is_switched_off(&self) -> bool {
        let mut data = [0u8; 12];
        let mut size = data.len() as u32;
        // SAFETY: `data` is `size` bytes long and outlives the call.
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                self.approved,
                VALUE,
                RRF_RT_REG_BINARY,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        result == ERROR_SUCCESS && data[0] & 1 == 1
    }

    fn set_enabled(&self, on: bool) -> Result<()> {
        if on {
            let exe = std::env::current_exe().context(i18n::current().program_path)?;
            let data = HSTRING::from(command(&exe));
            let bytes = (data.len() as u32 + 1) * 2; // UTF-16 including the NUL
                                                     // SAFETY: `data` outlives the call and is `bytes` long.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    self.run,
                    VALUE,
                    REG_SZ.0,
                    Some(data.as_ptr().cast()),
                    bytes,
                )
            }
            .ok()
            .and_then(|()| delete(self.approved))
            .context(i18n::current().enabling_autostart)
        } else {
            delete(self.run).context(i18n::current().disabling_autostart)
        }
    }
}

/// A key whose changes set an event.
struct Watched {
    key: HKEY,
    changed: Event,
}

impl Watched {
    /// Opens the key, creating it when Windows has not needed it yet.
    fn new(path: PCWSTR) -> Result<Watched> {
        let changed = Event::new()?;
        let mut key = HKEY::default();
        // SAFETY: `path` is NUL-terminated and `key` receives the handle.
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path,
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_NOTIFY,
                None,
                &mut key,
                None,
            )
        }
        .ok()?;
        let watched = Watched { key, changed };
        watched.ask()?;
        Ok(watched)
    }

    /// Asks to be told about the next change to the key's values.
    fn ask(&self) -> windows::core::Result<()> {
        // SAFETY: the key and the event stay open while `self` lives.
        unsafe {
            RegNotifyChangeKeyValue(
                self.key,
                false,
                REG_NOTIFY_CHANGE_LAST_SET,
                Some(self.changed.raw()),
                true,
            )
        }
        .ok()
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        // SAFETY: opened in `new`, closed once.
        let _ = unsafe { RegCloseKey(self.key) };
    }
}

/// Removes our value from `key`; a missing one is fine.
fn delete(key: PCWSTR) -> windows::core::Result<()> {
    // SAFETY: constant, NUL-terminated names.
    let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, VALUE) };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    result.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::System::Registry::{RegDeleteTreeW, REG_BINARY};

    #[test]
    fn command_quotes_the_path_and_starts_hidden() {
        assert_eq!(
            command(Path::new(r"C:\A B\x.exe")),
            r#""C:\A B\x.exe" --tray"#
        );
    }

    /// Keys of its own for one test, removed when it ends.
    struct Scratch {
        root: PCWSTR,
        keys: Keys,
    }

    impl Scratch {
        fn new(name: &str) -> Self {
            // Leaked: `Keys` borrows its paths for the whole program.
            let path = |text: &str| PCWSTR(Box::leak(Box::new(HSTRING::from(text))).as_ptr());
            let root = format!(
                r"Software\mchose-autostart-test-{}-{name}",
                std::process::id()
            );
            Scratch {
                root: path(&root),
                keys: Keys {
                    run: path(&format!(r"{root}\Run")),
                    approved: path(&format!(r"{root}\Approved")),
                },
            }
        }

        /// Writes what Windows stores: a flag byte and eleven more.
        fn flag(&self, first: u8) {
            let mut data = [0u8; 12];
            data[0] = first;
            // SAFETY: `data` outlives the call and its length is passed.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    self.keys.approved,
                    VALUE,
                    REG_BINARY.0,
                    Some(data.as_ptr().cast()),
                    data.len() as u32,
                )
            }
            .ok()
            .unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            // SAFETY: removes only this test's own key.
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, self.root) };
        }
    }

    #[test]
    fn enabling_and_disabling() {
        let scratch = Scratch::new("toggle");
        assert!(!scratch.keys.is_enabled());
        scratch.keys.set_enabled(true).unwrap();
        assert!(scratch.keys.is_enabled());
        scratch.keys.set_enabled(false).unwrap();
        assert!(!scratch.keys.is_enabled());
    }

    #[test]
    fn switched_off_in_windows_reads_as_off() {
        let scratch = Scratch::new("off");
        scratch.keys.set_enabled(true).unwrap();
        for (flag, on) in [(2, true), (3, false), (6, true), (7, false)] {
            scratch.flag(flag);
            assert_eq!(scratch.keys.is_enabled(), on, "flag {flag}");
            // Still registered, so the first run leaves the user's choice alone.
            assert!(scratch.keys.is_registered(), "flag {flag}");
        }
    }

    #[test]
    fn a_watch_hears_every_change_made_by_others() {
        let scratch = Scratch::new("watch");
        scratch.keys.set_enabled(true).unwrap();
        let (heard, changes) = std::sync::mpsc::channel();
        let report = move || {
            let _ = heard.send(());
        };
        scratch.keys.watch(report).unwrap();
        let expect = |what: &str| {
            assert!(
                changes.recv_timeout(Duration::from_secs(2)).is_ok(),
                "{what}"
            );
            while changes.recv_timeout(Duration::from_millis(100)).is_ok() {}
        };
        // Task Manager switching it off and on again, then the entry going away.
        scratch.flag(3);
        expect("switched off");
        scratch.flag(2);
        expect("switched on");
        delete(scratch.keys.run).unwrap();
        expect("removed");
    }

    #[test]
    fn enabling_undoes_a_switch_off_made_in_windows() {
        let scratch = Scratch::new("again");
        scratch.keys.set_enabled(true).unwrap();
        scratch.flag(3);
        scratch.keys.set_enabled(true).unwrap();
        // SAFETY: only asks whether the value exists; no output buffers.
        let flag = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                scratch.keys.approved,
                VALUE,
                RRF_RT_REG_BINARY,
                None,
                None,
                None,
            )
        };
        assert_eq!(flag, ERROR_FILE_NOT_FOUND, "the switch-off is gone");
        assert!(scratch.keys.is_enabled());
    }
}
