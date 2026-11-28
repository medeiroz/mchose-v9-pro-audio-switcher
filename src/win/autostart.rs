//! "Start with Windows": a value under the current user's `Run` key.

use std::path::Path;

use anyhow::{Context, Result};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

use crate::i18n;

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: PCWSTR = w!("MchoseAudioSwitcher");

/// The command Windows runs at logon.
pub fn command(exe: &Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

pub fn is_enabled() -> bool {
    // SAFETY: only asks whether the value exists; no output buffers.
    let result =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, VALUE, RRF_RT_REG_SZ, None, None, None) };
    result == ERROR_SUCCESS
}

pub fn set_enabled(on: bool) -> Result<()> {
    if on {
        let exe = std::env::current_exe().context(i18n::current().program_path)?;
        let data = HSTRING::from(command(&exe));
        let bytes = (data.len() as u32 + 1) * 2; // UTF-16 including the NUL
        // SAFETY: `data` outlives the call and is `bytes` long.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                bytes,
            )
        }
        .ok()
        .context(i18n::current().enabling_autostart)
    } else {
        // SAFETY: constant, NUL-terminated names.
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, VALUE) };
        if result == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        result.ok().context(i18n::current().disabling_autostart)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_the_path_and_starts_hidden() {
        assert_eq!(command(Path::new(r"C:\A B\x.exe")), r#""C:\A B\x.exe" --tray"#);
    }
}
