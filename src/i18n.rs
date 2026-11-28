//! The texts the program shows, in the language Windows is displayed in:
//! Portuguese for any Portuguese, English for everything else.

use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// Every text in one language. A language missing one does not compile.
pub struct Texts {
    pub previous: &'static str,
    pub unavailable: fn(&str) -> String,
    pub receiver_missing: &'static str,
    pub waiting: &'static str,
    pub on: &'static str,
    pub on_battery: fn(u8) -> String,
    pub off: &'static str,
    pub speaker: &'static str,
    pub microphone: &'static str,
    pub console: &'static str,
    pub multimedia: &'static str,
    pub communications: &'static str,
    pub headset_not_found: &'static str,
    pub no_other_device: &'static str,
}

pub static EN: Texts = Texts {
    previous: "What was in use before",
    unavailable: |name| format!("{name} (unavailable)"),
    receiver_missing: "receiver not found",
    waiting: "waiting for a signal",
    on: "on",
    on_battery: |level| format!("on · battery {level}%"),
    off: "off",
    speaker: "speaker",
    microphone: "microphone",
    console: "console",
    multimedia: "multimedia",
    communications: "communications",
    headset_not_found: "headset not found",
    no_other_device: "no other active device",
};

pub static PT: Texts = Texts {
    previous: "O que estava antes",
    unavailable: |name| format!("{name} (indisponível)"),
    receiver_missing: "receptor não encontrado",
    waiting: "aguardando sinal",
    on: "ligado",
    on_battery: |level| format!("ligado · bateria {level}%"),
    off: "desligado",
    speaker: "alto-falante",
    microphone: "microfone",
    console: "console",
    multimedia: "multimídia",
    communications: "comunicação",
    headset_not_found: "headset não encontrado",
    no_other_device: "nenhum outro dispositivo ativo",
};

/// The primary language part of a Windows language identifier.
const PRIMARY: u16 = 0x3FF;
/// `LANG_PORTUGUESE`.
const PORTUGUESE: u16 = 0x16;

/// The texts for a Windows language identifier, such as `0x0416` (pt-BR).
pub fn for_language(id: u16) -> &'static Texts {
    if id & PRIMARY == PORTUGUESE {
        &PT
    } else {
        &EN
    }
}

/// The texts for the user's Windows display language.
pub fn current() -> &'static Texts {
    // SAFETY: no arguments; returns the identifier by value.
    for_language(unsafe { GetUserDefaultUILanguage() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portuguese_windows_gets_portuguese_and_the_rest_english() {
        for id in [0x0416, 0x0816] {
            assert!(std::ptr::eq(for_language(id), &PT), "{id:#06x}");
        }
        for id in [0x0409, 0x0809, 0x0C0A, 0x0407, 0x0000] {
            assert!(std::ptr::eq(for_language(id), &EN), "{id:#06x}");
        }
    }
}
