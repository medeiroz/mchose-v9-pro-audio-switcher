//! Which device to select when the headset turns on or off.

use crate::i18n::Texts;
use crate::model::{is_headset, resolve, Choice, Device, Flow, Memory, Role, Settings};
use crate::signal::Headset;

/// The Windows audio devices, as far as the switching rules need them.
pub trait AudioSystem {
    fn active(&self, flow: Flow) -> anyhow::Result<Vec<Device>>;
    fn default_device(&self, flow: Flow, role: Role) -> anyhow::Result<Option<Device>>;
    fn set_default(&mut self, flow: Flow, role: Role, id: &str) -> anyhow::Result<()>;
}

/// What [`apply`] did, as text for the log and the window.
#[derive(Default)]
pub struct Report {
    pub changes: Vec<String>,
    pub errors: Vec<String>,
}

/// Switches speaker and microphone for the new headset state. Each flow and
/// role is handled on its own, so one failure leaves the others working.
pub fn apply(
    headset: Headset,
    settings: &Settings,
    memory: &mut Memory,
    audio: &mut dyn AudioSystem,
    t: &Texts,
) -> Report {
    let mut report = Report::default();
    if !settings.auto_switch {
        return report;
    }
    for flow in Flow::ALL {
        let active = match audio.active(flow) {
            Ok(a) => a,
            Err(e) => {
                report.errors.push(format!("{}: {e}", flow.label(t)));
                continue;
            }
        };
        let headset_device = active.iter().find(|d| is_headset(d));
        if headset == Headset::On && headset_device.is_none() {
            report
                .errors
                .push(format!("{}: {}", flow.label(t), t.headset_not_found));
            continue;
        }
        for role in Role::ALL {
            let place = format!("{} ({})", flow.label(t), role.label(t));
            let current = match audio.default_device(flow, role) {
                Ok(c) => c,
                Err(e) => {
                    report.errors.push(format!("{place}: {e}"));
                    continue;
                }
            };
            let target = match headset {
                Headset::On => {
                    if let Some(c) = current.as_ref().filter(|c| !is_headset(c)) {
                        memory.set(flow, role, c.clone());
                    }
                    headset_device.filter(|h| current.as_ref().map(|c| &c.id) != Some(&h.id))
                }
                Headset::Off => {
                    // A default the user pointed elsewhere is left alone.
                    if !current.as_ref().is_some_and(is_headset) {
                        continue;
                    }
                    let target = fallback(settings.choice(flow), memory.get(flow, role), &active);
                    if target.is_none() {
                        report
                            .errors
                            .push(format!("{place}: {}", t.no_other_device));
                    }
                    target
                }
            };
            let Some(target) = target else { continue };
            match audio.set_default(flow, role, &target.id) {
                Ok(()) => report.changes.push(format!("{place} -> {}", target.name)),
                Err(e) => report.errors.push(format!("{place}: {e}")),
            }
        }
    }
    report
}

/// The device to use with the headset off: the chosen one, else the previous
/// one, else any other active device.
fn fallback<'a>(
    choice: &Choice,
    previous: Option<&Device>,
    active: &'a [Device],
) -> Option<&'a Device> {
    let usable = |wanted: &Device| resolve(wanted, active).filter(|d| !is_headset(d));
    let chosen = match choice {
        Choice::Device(d) => usable(d),
        Choice::Previous => None,
    };
    chosen
        .or_else(|| previous.and_then(usable))
        .or_else(|| active.iter().find(|d| !is_headset(d)))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::i18n::{EN, PT};
    use crate::model::{Choice, Device, Flow, Memory, Role, Settings};
    use crate::signal::Headset;

    fn dev(id: &str) -> Device {
        let name = match id {
            "hs" => "Headset (MCHOSE V9 PRO)",
            "mic-hs" => "Mic (MCHOSE V9 PRO)",
            other => other,
        };
        Device {
            id: id.into(),
            name: name.into(),
        }
    }

    struct FakeAudio {
        active: HashMap<Flow, Vec<Device>>,
        defaults: HashMap<(Flow, Role), String>,
        fail: Option<(Flow, Role)>,
    }

    impl FakeAudio {
        /// Speakers: console and multimedia on the monitor, communications on
        /// the Echo. Microphone: the webcam.
        fn new() -> Self {
            let mut f = FakeAudio {
                active: HashMap::from([
                    (Flow::Speaker, vec![dev("hs"), dev("echo"), dev("monitor")]),
                    (Flow::Microphone, vec![dev("mic-hs"), dev("cam")]),
                ]),
                defaults: HashMap::new(),
                fail: None,
            };
            f.point(Flow::Speaker, ["monitor", "monitor", "echo"]);
            f.point(Flow::Microphone, ["cam", "cam", "cam"]);
            f
        }

        fn point(&mut self, flow: Flow, ids: [&str; 3]) {
            for (role, id) in Role::ALL.into_iter().zip(ids) {
                self.defaults.insert((flow, role), id.into());
            }
        }

        fn ids(&self, flow: Flow) -> [&str; 3] {
            Role::ALL.map(|r| self.defaults[&(flow, r)].as_str())
        }

        fn remove(&mut self, flow: Flow, id: &str) {
            self.active.get_mut(&flow).unwrap().retain(|d| d.id != id);
        }
    }

    impl AudioSystem for FakeAudio {
        fn active(&self, flow: Flow) -> anyhow::Result<Vec<Device>> {
            Ok(self.active[&flow].clone())
        }
        fn default_device(&self, flow: Flow, role: Role) -> anyhow::Result<Option<Device>> {
            Ok(self.defaults.get(&(flow, role)).map(|id| dev(id)))
        }
        fn set_default(&mut self, flow: Flow, role: Role, id: &str) -> anyhow::Result<()> {
            if self.fail == Some((flow, role)) {
                anyhow::bail!("recusado");
            }
            self.defaults.insert((flow, role), id.into());
            Ok(())
        }
    }

    fn remembered(memory: &Memory, flow: Flow) -> [Option<&str>; 3] {
        Role::ALL.map(|r| memory.get(flow, r).map(|d| d.id.as_str()))
    }

    fn headset_everywhere(audio: &mut FakeAudio) {
        audio.point(Flow::Speaker, ["hs"; 3]);
        audio.point(Flow::Microphone, ["mic-hs"; 3]);
    }

    fn speaker_choice(id: &str) -> Settings {
        Settings {
            speaker: Choice::Device(dev(id)),
            ..Settings::default()
        }
    }

    #[test]
    fn on_remembers_each_role_then_selects_headset() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        let report = apply(Headset::On, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["hs"; 3]);
        assert_eq!(a.ids(Flow::Microphone), ["mic-hs"; 3]);
        assert_eq!(
            remembered(&m, Flow::Speaker),
            [Some("monitor"), Some("monitor"), Some("echo")]
        );
        assert_eq!(remembered(&m, Flow::Microphone), [Some("cam"); 3]);
        assert!(report.errors.is_empty());
        assert!(!report.changes.is_empty());
    }

    #[test]
    fn on_does_not_remember_the_headset() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        m.set(Flow::Speaker, Role::Console, dev("echo"));
        headset_everywhere(&mut a);
        apply(Headset::On, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(m.get(Flow::Speaker, Role::Console), Some(&dev("echo")));
    }

    #[test]
    fn off_restores_previous_per_role() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        apply(Headset::On, &Settings::default(), &mut m, &mut a, &PT);
        apply(Headset::Off, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["monitor", "monitor", "echo"]);
        assert_eq!(a.ids(Flow::Microphone), ["cam"; 3]);
    }

    #[test]
    fn off_uses_chosen_device() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        m.set(Flow::Speaker, Role::Console, dev("monitor"));
        headset_everywhere(&mut a);
        apply(Headset::Off, &speaker_choice("echo"), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["echo"; 3]);
    }

    #[test]
    fn off_keeps_manual_choice() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        a.point(Flow::Speaker, ["monitor"; 3]);
        let report = apply(Headset::Off, &speaker_choice("echo"), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["monitor"; 3]);
        assert!(report.changes.is_empty());
    }

    #[test]
    fn off_falls_back_when_chosen_is_gone() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        for role in Role::ALL {
            m.set(Flow::Speaker, role, dev("monitor"));
        }
        headset_everywhere(&mut a);
        a.remove(Flow::Speaker, "echo");
        apply(Headset::Off, &speaker_choice("echo"), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["monitor"; 3]);
    }

    #[test]
    fn off_without_memory_picks_other_active() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        headset_everywhere(&mut a);
        apply(Headset::Off, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["echo"; 3]);
        assert_eq!(a.ids(Flow::Microphone), ["cam"; 3]);
    }

    #[test]
    fn off_with_only_headset_reports_error() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        headset_everywhere(&mut a);
        a.remove(Flow::Speaker, "echo");
        a.remove(Flow::Speaker, "monitor");
        let report = apply(Headset::Off, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["hs"; 3]);
        assert!(!report.errors.is_empty());
    }

    #[test]
    fn disabled_changes_nothing() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        let off = Settings {
            auto_switch: false,
            ..Settings::default()
        };
        apply(Headset::On, &off, &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["monitor", "monitor", "echo"]);
        assert_eq!(m, Memory::default());
        headset_everywhere(&mut a);
        apply(Headset::Off, &off, &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["hs"; 3]);
        assert_eq!(m, Memory::default());
    }

    #[test]
    fn one_failure_does_not_stop_the_rest() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        a.fail = Some((Flow::Speaker, Role::Console));
        let report = apply(Headset::On, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["monitor", "hs", "hs"]);
        assert_eq!(a.ids(Flow::Microphone), ["mic-hs"; 3]);
        assert_eq!(report.errors.len(), 1);
    }

    #[test]
    fn report_follows_the_language() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        a.remove(Flow::Microphone, "mic-hs");
        let report = apply(Headset::On, &Settings::default(), &mut m, &mut a, &EN);
        assert_eq!(report.errors, ["microphone: headset not found"]);
        assert_eq!(
            report.changes[0],
            "speaker (console) -> Headset (MCHOSE V9 PRO)"
        );
    }

    #[test]
    fn missing_headset_mic_still_switches_speaker() {
        let (mut a, mut m) = (FakeAudio::new(), Memory::default());
        a.remove(Flow::Microphone, "mic-hs");
        let report = apply(Headset::On, &Settings::default(), &mut m, &mut a, &PT);
        assert_eq!(a.ids(Flow::Speaker), ["hs"; 3]);
        assert_eq!(a.ids(Flow::Microphone), ["cam"; 3]);
        assert_eq!(report.errors.len(), 1);
    }
}
