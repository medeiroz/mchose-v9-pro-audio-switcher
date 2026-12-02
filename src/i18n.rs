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
    // Tray menu and window.
    pub open: &'static str,
    pub quit: &'static str,
    pub auto_switch: &'static str,
    pub headset_label: &'static str,
    pub when_off_use: &'static str,
    pub speaker_label: &'static str,
    pub microphone_label: &'static str,
    pub autostart: &'static str,
    pub check_updates: &'static str,
    pub auto_update: &'static str,
    // The "check now" button and the version shown next to it.
    pub check_now: &'static str,
    pub version_label: fn(&str) -> String,
    // Update popup: the new version, then the one installed.
    pub update_available: fn(&str, &str) -> String,
    // Answers to a manual check that found no update to offer.
    pub update_up_to_date: fn(&str) -> String,
    pub update_close: &'static str,
    pub update_check_failed: &'static str,
    pub update_in_progress: &'static str,
    pub update_now: &'static str,
    pub update_later: &'static str,
    pub update_downloading: &'static str,
    pub update_installing: &'static str,
    pub update_open_page: &'static str,
    pub update_no_checksum: &'static str,
    // Log and errors.
    pub started: &'static str,
    pub receiver: &'static str,
    pub fatal_error: &'static str,
    pub opening_window: &'static str,
    pub creating_tray_icon: &'static str,
    pub creating_data_folder: &'static str,
    pub writing: fn(&str) -> String,
    pub opening_audio: &'static str,
    pub program_path: &'static str,
    pub enabling_autostart: &'static str,
    pub disabling_autostart: &'static str,
    pub watching_autostart: &'static str,
    pub creating_event: &'static str,
    pub watching_receiver: fn(u32) -> String,
    pub watching_sleep: fn(u32) -> String,
    pub watching_window: &'static str,
    pub reading: fn(&str) -> String,
    pub computing_hash: &'static str,
    pub fetching: fn(&str) -> String,
    pub response_too_large: &'static str,
    pub response_incomplete: &'static str,
    pub installer_size_unacceptable: &'static str,
    pub installer_size_mismatch: &'static str,
    pub installer_hash_missing: &'static str,
    pub installer_hash_mismatch: &'static str,
    pub starting_installer: fn(&str) -> String,
    pub updates_checking: &'static str,
    pub update_found: fn(&str) -> String,
    pub update_failed: &'static str,
    pub update_installed_silently: &'static str,
    pub starting_update: &'static str,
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
    open: "Open",
    quit: "Quit",
    auto_switch: "Automatic switching",
    headset_label: "Headset:",
    when_off_use: "With the headset off, use:",
    speaker_label: "Speaker",
    microphone_label: "Microphone",
    autostart: "Start with Windows",
    check_updates: "Check for updates",
    auto_update: "Update automatically",
    check_now: "Check now",
    version_label: |version| format!("Version {version}"),
    update_up_to_date: |version| format!("You already have the latest version ({version})."),
    update_close: "Close",
    update_check_failed: "Could not check for updates:",
    update_in_progress: "An update check is already running.",
    update_available: |new, current| {
        format!("Version {new} is available. You are using version {current}.")
    },
    update_now: "Update now",
    update_later: "Later",
    update_downloading: "Downloading…",
    update_installing: "Installing…",
    update_open_page: "Open the download page",
    update_no_checksum: "This release has no checksum to verify the installer, so it cannot be installed automatically. Download it from the release page.",
    started: "started",
    receiver: "receiver",
    fatal_error: "fatal error",
    opening_window: "opening the window",
    creating_tray_icon: "creating the tray icon",
    creating_data_folder: "creating the data folder",
    writing: |file| format!("writing {file}"),
    opening_audio: "opening Windows audio",
    program_path: "program path",
    enabling_autostart: "enabling start with Windows",
    disabling_autostart: "disabling start with Windows",
    watching_autostart: "watching start with Windows",
    creating_event: "creating an event",
    watching_receiver: |code| format!("could not watch the receiver connection (error {code})"),
    watching_sleep: |code| format!("could not watch the PC going to sleep (error {code})"),
    watching_window: "watching the window position",
    reading: |file| format!("reading {file}"),
    computing_hash: "computing the SHA-256",
    fetching: |url| format!("downloading {url}"),
    response_too_large: "the response is too large",
    response_incomplete: "the response ended early",
    installer_size_unacceptable: "the release reports an installer size that is not acceptable",
    installer_size_mismatch: "the downloaded file has a different size than the release",
    installer_hash_missing: "the release has no SHA-256 to check the file against",
    installer_hash_mismatch: "the downloaded file does not match the release SHA-256",
    starting_installer: |file| format!("starting {file}"),
    updates_checking: "checking for updates",
    update_found: |version| format!("version {version} found"),
    update_failed: "the update failed",
    update_installed_silently: "starting the update installer in the background",
    starting_update: "starting the update check",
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
    open: "Abrir",
    quit: "Sair",
    auto_switch: "Troca automática",
    headset_label: "Headset:",
    when_off_use: "Com o headset desligado, usar:",
    speaker_label: "Alto-falante",
    microphone_label: "Microfone",
    autostart: "Iniciar com o Windows",
    check_updates: "Verificar atualizações",
    auto_update: "Atualizar automaticamente",
    check_now: "Verificar agora",
    version_label: |version| format!("Versão {version}"),
    update_up_to_date: |version| format!("Você já tem a versão mais recente ({version})."),
    update_close: "Fechar",
    update_check_failed: "Não foi possível verificar as atualizações:",
    update_in_progress: "Já existe uma verificação em andamento.",
    update_available: |new, current| {
        format!("A versão {new} está disponível. Você está usando a versão {current}.")
    },
    update_now: "Atualizar agora",
    update_later: "Depois",
    update_downloading: "Baixando…",
    update_installing: "Instalando…",
    update_open_page: "Abrir a página de download",
    update_no_checksum: "Esta versão não traz o hash para conferir o instalador, então não pode ser instalada automaticamente. Baixe pela página da versão.",
    started: "iniciado",
    receiver: "receptor",
    fatal_error: "erro fatal",
    opening_window: "abrindo a janela",
    creating_tray_icon: "criando o ícone na bandeja",
    creating_data_folder: "criando a pasta de dados",
    writing: |file| format!("gravando {file}"),
    opening_audio: "abrindo o áudio do Windows",
    program_path: "caminho do programa",
    enabling_autostart: "registrando o início com o Windows",
    disabling_autostart: "removendo o início com o Windows",
    watching_autostart: "acompanhando o início com o Windows",
    creating_event: "criando um evento",
    watching_receiver: |code| {
        format!("não foi possível acompanhar a conexão do receptor (erro {code})")
    },
    watching_sleep: |code| format!("não foi possível acompanhar a suspensão do PC (erro {code})"),
    watching_window: "acompanhando a posição da janela",
    reading: |file| format!("lendo {file}"),
    computing_hash: "calculando o SHA-256",
    fetching: |url| format!("baixando {url}"),
    response_too_large: "a resposta é grande demais",
    response_incomplete: "a resposta terminou antes do fim",
    installer_size_unacceptable: "a versão informa um tamanho de instalador inaceitável",
    installer_size_mismatch: "o arquivo baixado tem tamanho diferente do da versão",
    installer_hash_missing: "a versão não traz SHA-256 para conferir o arquivo",
    installer_hash_mismatch: "o arquivo baixado não confere com o SHA-256 da versão",
    starting_installer: |file| format!("iniciando {file}"),
    updates_checking: "procurando atualizações",
    update_found: |version| format!("versão {version} encontrada"),
    update_failed: "a atualização falhou",
    update_installed_silently: "iniciando o instalador da atualização em segundo plano",
    starting_update: "iniciando a verificação de atualizações",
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

    #[test]
    fn update_texts_are_filled_in_both_languages() {
        for t in [&EN, &PT] {
            let fixed = [
                t.check_updates,
                t.auto_update,
                t.update_now,
                t.update_later,
                t.update_downloading,
                t.update_installing,
                t.update_open_page,
                t.update_no_checksum,
                t.updates_checking,
                t.update_failed,
                t.update_installed_silently,
                t.starting_update,
                t.check_now,
                t.update_close,
                t.update_check_failed,
                t.update_in_progress,
            ];
            for text in fixed {
                assert!(!text.trim().is_empty());
            }
            let up_to_date = (t.update_up_to_date)("0.1.2");
            assert!(up_to_date.contains("0.1.2"), "{up_to_date}");
            let version = (t.version_label)("0.1.2");
            assert!(version.contains("0.1.2"), "{version}");
            let available = (t.update_available)("0.1.5", "0.1.2");
            assert!(available.contains("0.1.5") && available.contains("0.1.2"), "{available}");
            let found = (t.update_found)("0.1.5");
            assert!(found.contains("0.1.5"), "{found}");
        }
    }
}
