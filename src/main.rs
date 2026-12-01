//! Switches the Windows speaker and microphone when the MCHOSE V9 PRO headset
//! turns on or off.
//!
//! No argument: tray icon and window. `--tray`: tray icon only (used at logon).
//! `--window`: the window process, started by the tray.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod i18n;
#[cfg(test)]
mod ico;
mod icon;
mod model;
mod signal;
mod store;
mod switching;
mod tray;
#[allow(dead_code)] // removed once the updater is wired in
mod update;
mod view;
mod win;
mod window;

fn main() {
    let result = match std::env::args().nth(1).as_deref() {
        Some("--window") => window::run(),
        Some("--tray") => tray::run(false),
        _ => tray::run(true),
    };
    if let Err(e) = result {
        store::Store::new(store::Store::default_dir())
            .log(&format!("{}: {e:#}", i18n::current().fatal_error));
        std::process::exit(1);
    }
}
