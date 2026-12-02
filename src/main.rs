//! Switches the Windows speaker and microphone when the MCHOSE V9 PRO headset
//! turns on or off.
//!
//! No argument: tray icon and window. `--tray`: tray icon only (used at logon).
//! `--window`: the window process, started by the tray. `--update`: looks for a
//! newer release, started by the tray once a day.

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
mod update;
mod view;
mod win;
mod window;

fn main() {
    // The exit code: only `--update` returns one other than 0.
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        // `--update --now`: the window's "Check now" button.
        Some("--update") if args.next().as_deref() == Some("--now") => update::run_now(),
        Some("--update") => update::run(),
        Some("--window") => window::run().map(|()| 0),
        Some("--tray") => tray::run(false).map(|()| 0),
        _ => tray::run(true).map(|()| 0),
    };
    match result {
        Ok(0) => {}
        Ok(code) => std::process::exit(code),
        Err(e) => {
            store::Store::new(store::Store::default_dir())
                .log(&format!("{}: {e:#}", i18n::current().fatal_error));
            std::process::exit(1);
        }
    }
}
