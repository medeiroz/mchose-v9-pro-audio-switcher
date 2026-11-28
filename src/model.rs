//! Types shared by the tray process and the window process.

use serde::{Deserialize, Serialize};

use crate::i18n::Texts;
use crate::signal::{Headset, Reading};

/// Part of the Windows name of the headset's speaker and microphone.
pub const HEADSET_NAME: &str = "MCHOSE V9 PRO";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Flow {
    Speaker,
    Microphone,
}

impl Flow {
    pub const ALL: [Flow; 2] = [Flow::Speaker, Flow::Microphone];

    pub fn label(self, t: &Texts) -> &'static str {
        match self {
            Flow::Speaker => t.speaker,
            Flow::Microphone => t.microphone,
        }
    }
}

/// The three independent "default device" slots Windows keeps per flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Console,
    Multimedia,
    Communications,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Console, Role::Multimedia, Role::Communications];

    pub fn label(self, t: &Texts) -> &'static str {
        match self {
            Role::Console => t.console,
            Role::Multimedia => t.multimedia,
            Role::Communications => t.communications,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

pub fn is_headset(d: &Device) -> bool {
    d.name.contains(HEADSET_NAME)
}

/// Finds a stored device among the active ones: by id, then by name (Windows
/// can give a reinstalled device a new id).
pub fn resolve<'a>(wanted: &Device, active: &'a [Device]) -> Option<&'a Device> {
    active
        .iter()
        .find(|d| d.id == wanted.id)
        .or_else(|| active.iter().find(|d| d.name == wanted.name))
}

/// What to use while the headset is off.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choice {
    /// Whatever was in use before the headset was selected.
    #[default]
    Previous,
    Device(Device),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub auto_switch: bool,
    pub speaker: Choice,
    pub microphone: Choice,
    /// "Start with Windows" was already turned on once, on the first run.
    pub autostart_applied: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_switch: true,
            speaker: Choice::Previous,
            microphone: Choice::Previous,
            autostart_applied: false,
        }
    }
}

impl Settings {
    pub fn choice(&self, flow: Flow) -> &Choice {
        match flow {
            Flow::Speaker => &self.speaker,
            Flow::Microphone => &self.microphone,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Remembered {
    flow: Flow,
    role: Role,
    device: Device,
}

/// The devices in use before the headset was selected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    entries: Vec<Remembered>,
}

impl Memory {
    pub fn get(&self, flow: Flow, role: Role) -> Option<&Device> {
        self.entries.iter().find(|e| e.flow == flow && e.role == role).map(|e| &e.device)
    }

    pub fn set(&mut self, flow: Flow, role: Role, device: Device) {
        self.entries.retain(|e| !(e.flow == flow && e.role == role));
        self.entries.push(Remembered { flow, role, device });
    }
}

/// A position on the screen, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Published by the tray process for the window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub headset: Option<Headset>,
    pub receiver: bool,
    pub error: Option<String>,
    /// Percentage, as last reported while the headset was on.
    pub battery: Option<u8>,
}

impl Status {
    /// Takes the level from a reading; true when it changed.
    pub fn update_battery(&mut self, reading: Reading) -> bool {
        let battery = match reading.headset {
            Headset::On => reading.battery.or(self.battery),
            Headset::Off => None,
        };
        std::mem::replace(&mut self.battery, battery) != battery
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_follows_the_readings() {
        let on = |battery| Reading { headset: Headset::On, battery };
        let mut status = Status::default();
        assert!(status.update_battery(on(Some(80))));
        assert!(!status.update_battery(on(Some(80))), "nothing new");
        assert!(!status.update_battery(on(None)), "the level is kept");
        assert_eq!(status.battery, Some(80));
        assert!(status.update_battery(Reading { headset: Headset::Off, battery: None }));
        assert_eq!(status.battery, None);
    }

    #[test]
    fn settings_saved_by_the_previous_version_load_unchanged() {
        let json = r#"{"auto_switch":false,"speaker":"Previous",
            "microphone":{"Device":{"id":"m","name":"Mic"}},"autostart_applied":true}"#;
        let saved: Settings = serde_json::from_str(json).unwrap();
        let mic = Device { id: "m".into(), name: "Mic".into() };
        assert_eq!(
            saved,
            Settings {
                auto_switch: false,
                speaker: Choice::Previous,
                microphone: Choice::Device(mic),
                autostart_applied: true,
            }
        );
    }

    #[test]
    fn resolve_prefers_id_then_name() {
        let d = |id: &str, name: &str| Device { id: id.into(), name: name.into() };
        let active = [d("1", "Alto-falantes"), d("2", "Alto-falantes")];
        assert_eq!(resolve(&d("2", "Alto-falantes"), &active).unwrap().id, "2");
        assert_eq!(resolve(&d("velho", "Alto-falantes"), &active).unwrap().id, "1");
        assert!(resolve(&d("velho", "Outro"), &active).is_none());
    }
}
