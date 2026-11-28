//! What the tray and the window show, independent of any UI library.

use crate::model::{is_headset, resolve, Choice, Device, Status};
use crate::signal::Headset;

const PREVIOUS: &str = "O que estava antes";

/// The devices that can be chosen: everything but the headset itself.
fn choosable(active: &[Device]) -> Vec<Device> {
    active.iter().filter(|d| !is_headset(d)).cloned().collect()
}

/// The dropdown entries and the selected one. A chosen device that is not
/// available stays listed, at the end.
pub fn options(choice: &Choice, active: &[Device]) -> (Vec<String>, usize) {
    let devices = choosable(active);
    let mut items = vec![PREVIOUS.to_string()];
    items.extend(devices.iter().map(|d| d.name.clone()));
    let selected = match choice {
        Choice::Previous => 0,
        Choice::Device(wanted) => match resolve(wanted, &devices) {
            Some(found) => 1 + devices.iter().position(|d| d.id == found.id).unwrap_or(0),
            None => {
                items.push(format!("{} (indisponível)", wanted.name));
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

pub fn status_text(s: &Status) -> String {
    let text = match (s.receiver, s.headset) {
        (false, _) => "receptor não encontrado",
        (true, None) => "aguardando sinal",
        (true, Some(Headset::On)) => match s.battery {
            Some(level) => return format!("ligado · bateria {level}%"),
            None => "ligado",
        },
        (true, Some(Headset::Off)) => "desligado",
    };
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> Device {
        Device { id: id.into(), name: name.into() }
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
        let (items, sel) = options(&Choice::Previous, &active);
        assert_eq!(items, ["O que estava antes", "Echo", "Monitor"]);
        assert_eq!(sel, 0);
        assert_eq!(options(&Choice::Device(monitor()), &active).1, 2);
        assert_eq!(choice_at(1, &Choice::Previous, &active), Choice::Device(echo()));
        assert_eq!(choice_at(0, &Choice::Device(echo()), &active), Choice::Previous);
    }

    #[test]
    fn missing_choice_stays_listed_and_preserved() {
        let chosen = Choice::Device(echo());
        let active = [hs(), monitor()];
        let (items, sel) = options(&chosen, &active);
        assert_eq!(items, ["O que estava antes", "Monitor", "Echo (indisponível)"]);
        assert_eq!(sel, 2);
        assert_eq!(choice_at(2, &chosen, &active), chosen);
    }

    #[test]
    fn status_texts() {
        let s = |headset, receiver| Status { headset, receiver, ..Default::default() };
        // the level shows only while the headset is on
        let with = |headset| Status { battery: Some(80), ..s(Some(headset), true) };
        assert_eq!(status_text(&with(Headset::On)), "ligado · bateria 80%");
        assert_eq!(status_text(&with(Headset::Off)), "desligado");
        assert_eq!(status_text(&s(Some(Headset::On), true)), "ligado");
        assert_eq!(status_text(&s(Some(Headset::Off), true)), "desligado");
        assert_eq!(status_text(&s(None, true)), "aguardando sinal");
        assert_eq!(status_text(&s(None, false)), "receptor não encontrado");
    }
}
