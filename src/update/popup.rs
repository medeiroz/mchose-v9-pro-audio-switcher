//! The window that offers an update, shown by the short-lived `--update`
//! process. The tray process never loads Slint.

use std::cell::Cell;

use anyhow::Result;
use slint::ComponentHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::i18n;
use crate::store::Store;
use crate::update::release::{Release, Version};
use crate::win::placement;
use crate::window::UpdateWindow;

/// Shows the offer and returns when the window closes. "Update now" runs
/// `install` on a worker thread with a progress bar; when it succeeds the
/// installer ends this process, when it fails the error is shown and logged.
/// A release without a SHA-256 cannot be verified, so it only offers the page
/// where it can be downloaded by hand.
pub fn show(
    release: &Release,
    current: Version,
    install: impl FnOnce(&mut dyn FnMut(u64, u64)) -> Result<()> + Send + 'static,
) -> Result<()> {
    let texts = i18n::current();
    let ui = UpdateWindow::new()?;
    let message = (texts.update_available)(&release.version.to_string(), &current.to_string());
    ui.set_message(message.into());
    if release.sha256.is_none() {
        ui.set_note(texts.update_no_checksum.into());
        ui.set_label_open(texts.update_open_page.into());
    } else {
        ui.set_label_now(texts.update_now.into());
        ui.set_label_later(texts.update_later.into());
    }

    let weak = ui.as_weak();
    ui.on_later(move || {
        if let Some(ui) = weak.upgrade() {
            // Closing the only window ends `run` below.
            let _ = ui.hide();
        }
    });

    let weak = ui.as_weak();
    ui.on_open_page(move || {
        open_release_page();
        if let Some(ui) = weak.upgrade() {
            let _ = ui.hide();
        }
    });

    // The callback may fire again, but `install` runs at most once.
    let install = Cell::new(Some(install));
    let weak = ui.as_weak();
    ui.on_now(move || {
        let (Some(ui), Some(install)) = (weak.upgrade(), install.take()) else {
            return;
        };
        ui.set_busy(true);
        ui.set_note("".into());
        ui.set_phase(texts.update_downloading.into());
        ui.set_progress(0.0);
        let weak = weak.clone();
        std::thread::spawn(move || {
            let shown_weak = weak.clone();
            let mut shown = None;
            let mut progress = move |done: u64, total: u64| {
                if total == 0 {
                    return;
                }
                // Only when the bar moves, so the event loop is not flooded.
                let permille = done.min(total) * 1000 / total;
                if shown == Some(permille) {
                    return;
                }
                shown = Some(permille);
                let finished = done >= total;
                // Fails only while the window is closing.
                let _ = shown_weak.upgrade_in_event_loop(move |ui| {
                    ui.set_progress(permille as f32 / 1000.0);
                    if finished {
                        ui.set_phase(texts.update_installing.into());
                    }
                });
            };
            // On success the installer closes this process; nothing to do.
            if let Err(e) = install(&mut progress) {
                let error = format!("{e:#}");
                Store::new(Store::default_dir()).log(&format!("{}: {error}", texts.update_failed));
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_busy(false);
                    ui.set_phase("".into());
                    ui.set_progress(-1.0);
                    ui.set_note(error.into());
                    // `install` is spent; only "Later" is left.
                    ui.set_label_now("".into());
                });
            }
        });
    });

    center();
    ui.run()?;
    Ok(())
}

/// Shows a plain answer with one "Close" button and returns when the window
/// closes.
pub fn show_message(message: &str) -> Result<()> {
    let ui = UpdateWindow::new()?;
    ui.set_message(message.into());
    ui.set_label_later(i18n::current().update_close.into());
    let weak = ui.as_weak();
    ui.on_later(move || {
        if let Some(ui) = weak.upgrade() {
            let _ = ui.hide();
        }
    });
    center();
    ui.run()?;
    Ok(())
}

/// Makes the window open in the middle of the screen, not wherever Windows
/// puts a new one (the top left corner). Without it the window still opens.
fn center() {
    if let Err(e) = placement::center_on_first_show() {
        Store::new(Store::default_dir()).log(&format!("{e:#}"));
    }
}

/// Opens the latest release in the default browser.
fn open_release_page() {
    // SAFETY: constant null-terminated strings and no owner window.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("https://github.com/medeiroz/mchose-v9-pro-audio-switcher/releases/latest"),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values above 32 mean success.
    let code = result.0 as isize;
    if code <= 32 {
        let texts = i18n::current();
        Store::new(Store::default_dir()).log(&format!("{} (error {code})", texts.update_open_page));
    }
}
