//! What the tray and the window show, independent of any UI library.

use crate::i18n::Texts;
use crate::model::{is_headset, resolve, Choice, Device, Status};
use crate::signal::Headset;

/// The devices that can be chosen: everything but the headset itself.
fn choosable(active: &[Device]) -> Vec<Device> {
    active.iter().filter(|d| !is_headset(d)).cloned().collect()
}

/// The dropdown entries and the selected one. A chosen device that is not
/// available stays listed, at the end.
pub fn options(choice: &Choice, active: &[Device], t: &Texts) -> (Vec<String>, usize) {
    let devices = choosable(active);
    let mut items = vec![t.previous.to_string()];
    items.extend(devices.iter().map(|d| d.name.clone()));
    let selected = match choice {
        Choice::Previous => 0,
        Choice::Device(wanted) => match resolve(wanted, &devices) {
            Some(found) => 1 + devices.iter().position(|d| d.id == found.id).unwrap_or(0),
            None => {
                items.push((t.unavailable)(&wanted.name));
                items.len() - 1
            }
        },
    };
    (items, selected)
}

/// The choice behind a dropdown entry; the unavailable entry keeps `current`.
pub fn choice_at(index: usize, current: &Choice, active: &[Device]) -> Choice {
    if index == 0 {
        return Choice::Previous;
    }
    match choosable(active).get(index - 1) {
        Some(device) => Choice::Device(device.clone()),
        None => current.clone(),
    }
}

pub fn status_text(s: &Status, t: &Texts) -> String {
    let text = match (s.receiver, s.headset) {
        (false, _) => t.receiver_missing,
        (true, None) => t.waiting,
        (true, Some(Headset::On)) => match s.battery {
            Some(level) => return (t.on_battery)(level),
            None => t.on,
        },
        (true, Some(Headset::Off)) => t.off,
    };
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{EN, PT};

    fn device(id: &str, name: &str) -> Device {
        Device {
            id: id.into(),
            name: name.into(),
        }
    }
    fn hs() -> Device {
        device("hs", "Headset (MCHOSE V9 PRO)")
    }
    fn echo() -> Device {
        device("e", "Echo")
    }
    fn monitor() -> Device {
        device("m", "Monitor")
    }

    #[test]
    fn lists_previous_then_other_devices() {
        let active = [hs(), echo(), monitor()];
        let (items, sel) = options(&Choice::Previous, &active, &PT);
        assert_eq!(items, ["O que estava antes", "Echo", "Monitor"]);
        assert_eq!(sel, 0);
        assert_eq!(options(&Choice::Device(monitor()), &active, &PT).1, 2);
        assert_eq!(
            choice_at(1, &Choice::Previous, &active),
            Choice::Device(echo())
        );
        assert_eq!(
            choice_at(0, &Choice::Device(echo()), &active),
            Choice::Previous
        );
    }

    #[test]
    fn missing_choice_stays_listed_and_preserved() {
        let chosen = Choice::Device(echo());
        let active = [hs(), monitor()];
        let (items, sel) = options(&chosen, &active, &PT);
        assert_eq!(
            items,
            ["O que estava antes", "Monitor", "Echo (indisponível)"]
        );
        assert_eq!(sel, 2);
        assert_eq!(choice_at(2, &chosen, &active), chosen);
    }

    #[test]
    fn status_texts() {
        let s = |headset, receiver| Status {
            headset,
            receiver,
            ..Default::default()
        };
        // the level shows only while the headset is on
        let with = |headset| Status {
            battery: Some(80),
            ..s(Some(headset), true)
        };
        assert_eq!(status_text(&with(Headset::On), &PT), "ligado · bateria 80%");
        assert_eq!(status_text(&with(Headset::Off), &PT), "desligado");
        assert_eq!(status_text(&s(Some(Headset::On), true), &PT), "ligado");
        assert_eq!(status_text(&s(Some(Headset::Off), true), &PT), "desligado");
        assert_eq!(status_text(&s(None, true), &PT), "aguardando sinal");
        assert_eq!(status_text(&s(None, false), &PT), "receptor não encontrado");
    }

    #[test]
    fn speaks_the_given_language() {
        let active = [hs(), echo()];
        assert_eq!(
            options(&Choice::Previous, &active, &EN).0,
            ["What was in use before", "Echo"]
        );
        assert_eq!(
            options(&Choice::Device(monitor()), &active, &EN).0[2],
            "Monitor (unavailable)"
        );
        let on = Status {
            receiver: true,
            headset: Some(Headset::On),
            battery: Some(80),
            error: None,
        };
        assert_eq!(status_text(&on, &EN), "on · battery 80%");
        assert_eq!(status_text(&Status::default(), &EN), "receiver not found");
    }
}
