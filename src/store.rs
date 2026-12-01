//! Settings, memory and status as JSON files, plus a size-limited log.

use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::i18n;

pub const SETTINGS: &str = "settings.json";
pub const MEMORY: &str = "memory.json";
pub const STATUS: &str = "status.json";
pub const WINDOW: &str = "window.json";
#[allow(dead_code)] // used once the updater is wired in
pub const UPDATE: &str = "update.json";
const LOG: &str = "app.log";
pub const LOG_LIMIT: u64 = 200 * 1024;

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// `%APPDATA%\mchose-v9-pro-audio-switcher`.
    pub fn default_dir() -> PathBuf {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("mchose-v9-pro-audio-switcher")
    }

    /// The file's content, or the default when it is missing or unreadable.
    pub fn load<T: DeserializeOwned + Default>(&self, file: &str) -> T {
        std::fs::read(self.dir.join(file))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Replaces the file in one step, so the other process never reads half of it.
    pub fn save<T: Serialize>(&self, file: &str, value: &T) -> Result<()> {
        std::fs::create_dir_all(&self.dir).context(i18n::current().creating_data_folder)?;
        let tmp = self.dir.join(format!("{file}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(&tmp, self.dir.join(file))
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
            .with_context(|| (i18n::current().writing)(file))
    }

    /// Appends a timestamped line. The file starts over when it reaches the
    /// limit. Failures are ignored: there is nowhere else to report them.
    pub fn log(&self, line: &str) {
        let path = self.dir.join(LOG);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() >= LOG_LIMIT) {
            let _ = std::fs::remove_file(&path);
        }
        let _ = std::fs::create_dir_all(&self.dir);
        // SAFETY: no arguments; returns the local time by value.
        let t = unsafe { GetLocalTime() };
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                f,
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {line}",
                t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Choice, Device, Flow, Memory, Role, Settings};

    /// A fresh directory, removed when the test ends.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("mchose-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_empty_or_corrupt_files_load_defaults() {
        let tmp = TempDir::new("corrupt");
        let store = Store::new(tmp.0.clone());
        assert_eq!(store.load::<Settings>(SETTINGS), Settings::default());
        for junk in ["", "{", "[1,2]"] {
            std::fs::write(tmp.0.join(SETTINGS), junk).unwrap();
            assert_eq!(store.load::<Settings>(SETTINGS), Settings::default());
            std::fs::write(tmp.0.join(MEMORY), junk).unwrap();
            assert_eq!(store.load::<Memory>(MEMORY), Memory::default());
        }
    }

    #[test]
    fn save_round_trips() {
        let tmp = TempDir::new("roundtrip");
        // The directory is created on the first save.
        let store = Store::new(tmp.0.join("nova"));
        let echo = Device {
            id: "e".into(),
            name: "Echo".into(),
        };
        let settings = Settings {
            auto_switch: false,
            speaker: Choice::Device(echo.clone()),
            ..Settings::default()
        };
        let mut memory = Memory::default();
        memory.set(Flow::Microphone, Role::Communications, echo);
        for _ in 0..2 {
            store.save(SETTINGS, &settings).unwrap();
            store.save(MEMORY, &memory).unwrap();
        }
        assert_eq!(store.load::<Settings>(SETTINGS), settings);
        assert_eq!(store.load::<Memory>(MEMORY), memory);
        assert_eq!(std::fs::read_dir(tmp.0.join("nova")).unwrap().count(), 2);
    }

    #[test]
    fn log_is_bounded() {
        let tmp = TempDir::new("log");
        let store = Store::new(tmp.0.clone());
        for i in 0..5000 {
            store.log(&format!("{i:0100}"));
        }
        let path = tmp.0.join("app.log");
        assert!(std::fs::metadata(&path).unwrap().len() <= LOG_LIMIT + 200);
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.trim_end().ends_with(&format!("{:0100}", 4999)));
    }
}
