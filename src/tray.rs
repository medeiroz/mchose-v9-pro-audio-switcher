//! The tray process: listens to the receiver, switches devices and sleeps in a
//! single wait the rest of the time. It never loads the window library.

use std::process::{Child, Command};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DispatchMessageW, FindWindowW, GetWindowThreadProcessId,
    MsgWaitForMultipleObjectsEx, PeekMessageW, SetForegroundWindow, ShowWindow, TranslateMessage,
    MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SW_RESTORE, WM_QUIT,
};

use crate::i18n;
use crate::icon;
use crate::model::{Light, Memory, Settings, Status};
use crate::signal::{Debouncer, Headset};
use crate::store::{Store, MEMORY, SETTINGS, STATUS};
use crate::switching;
use crate::update;
use crate::update::launcher::Launcher;
use crate::update::release::{self, version_line};
use crate::view::status_text;
use crate::win::audio::CoreAudio;
use crate::win::autostart;
use crate::win::events::{self, Event};
use crate::win::hid::{self, HidEvent};
use crate::win::power;

/// Time for Windows and the receiver to settle after a state change.
const SETTLE: Duration = Duration::from_millis(500);

pub fn run(open_window: bool) -> Result<()> {
    // Created before the claim, so a second launch always has someone to wake.
    let open_requested = Event::named(events::OPEN_WINDOW)?;
    let Some(_claim) = events::claim(events::TRAY_MUTEX) else {
        if open_window {
            open_requested.set();
        }
        return Ok(());
    };
    let settings_changed = Event::named(events::SETTINGS_CHANGED)?;
    let status_changed = Event::named(events::STATUS_CHANGED)?;

    let store = Store::new(Store::default_dir());
    let mut settings: Settings = store.load(SETTINGS);
    apply_first_run(&store, &mut settings);

    let mut tray = Tray::new(store, status_changed, settings.auto_switch)?;
    tray.publish();
    tray.store.log(i18n::current().started);

    let wake = Arc::new(Event::new()?);
    let (sender, receiver) = mpsc::channel();
    let resumed = Arc::new(Event::new()?);
    if let Err(e) = power::watch_resume(resumed.clone()) {
        tray.store.log(&format!("{e:#}"));
    }
    hid::spawn_reader(sender, wake.clone(), tray.query_battery.clone(), resumed)?;

    if open_window {
        tray.open_window();
    }

    // Without its timer the tray still switches; it only never checks for updates.
    let mut launcher = match Launcher::new() {
        Ok(launcher) => Some(launcher),
        Err(e) => {
            tray.store
                .log(&format!("{}: {e:#}", i18n::current().starting_update));
            None
        }
    };
    if let Some(launcher) = &mut launcher {
        launcher.set_enabled(updates_on(&settings));
    }

    let mut debouncer = Debouncer::new(SETTLE);
    // Index 0, 1, 2 below; the launcher's timer and child come after them.
    let fixed = [wake.raw(), settings_changed.raw(), open_requested.raw()];
    loop {
        let mut handles = fixed.to_vec();
        if let Some(launcher) = &launcher {
            handles.extend(launcher.handles());
        }
        let timeout = debouncer
            .wait(Instant::now())
            .map_or(INFINITE, |d| d.as_millis() as u32 + 1);
        // SAFETY: the handles stay open for as long as the loop runs; the
        // child's handle lives in `launcher` until `on_wake` drops it.
        let woke = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if woke == WAIT_FAILED {
            let error = windows::core::Error::from_thread();
            // Only the child's handle can have gone bad; without it the same
            // wait would fail again at once, so stop instead of spinning.
            if launcher.as_mut().is_some_and(Launcher::forget_child) {
                continue;
            }
            tray.store
                .log(&format!("{}: {error}", i18n::current().fatal_error));
            break;
        }
        if !pump_messages() {
            break;
        }
        // `WAIT_OBJECT_0 + i` is handle `i`; `WAIT_OBJECT_0 + len` is window
        // input, and timeouts or other results land past the end.
        let index = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index == 1 {
            let settings: Settings = tray.store.load(SETTINGS);
            tray.auto_switch.set_checked(settings.auto_switch);
            if let Some(launcher) = &mut launcher {
                launcher.set_enabled(updates_on(&settings));
            }
        } else if index == 2 {
            tray.open_window();
        } else if (fixed.len()..handles.len()).contains(&index) {
            if let Some(launcher) = &mut launcher {
                launcher.on_wake(handles[index]);
            }
        }

        while let Ok(event) = receiver.try_recv() {
            match event {
                HidEvent::Connected => tray.receiver_changed(true),
                HidEvent::Disconnected => {
                    debouncer.reset();
                    tray.receiver_changed(false);
                }
                HidEvent::Report(reading) => {
                    debouncer.observe(reading.headset, Instant::now());
                    if tray.status.update_battery(reading) {
                        tray.publish();
                    }
                }
            }
        }
        if let Some(state) = debouncer.take_due(Instant::now()) {
            tray.switch(state);
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => tray.open_window(),
                // The pointer reached the icon: freshen the level in the tooltip.
                TrayIconEvent::Enter { .. } => tray.query_battery.set(),
                _ => {}
            }
        }
        let mut quit = false;
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *tray.open.id() {
                tray.open_window();
            } else if event.id == *tray.auto_switch.id() {
                tray.save_auto_switch();
            } else if event.id == *tray.quit.id() {
                quit = true;
            }
        }
        if quit {
            break;
        }
    }
    tray.close_window();
    // Dropping `launcher` leaves a running `--update` alone: it may be installing.
    Ok(())
}

/// Whether the tray starts `--update`: the option is on and this is a release
/// build, which knows its version.
fn updates_on(settings: &Settings) -> bool {
    settings.check_updates && update::release::current().is_some()
}

/// "Start with Windows" is on by default; applied once.
fn apply_first_run(store: &Store, settings: &mut Settings) {
    if settings.autostart_applied {
        return;
    }
    if !autostart::is_registered() {
        if let Err(e) = autostart::set_enabled(true) {
            store.log(&format!("{e:#}"));
        }
    }
    settings.autostart_applied = true;
    if let Err(e) = store.save(SETTINGS, settings) {
        store.log(&format!("{e:#}"));
    }
}

/// Delivers the pending window messages; false after `WM_QUIT`.
fn pump_messages() -> bool {
    let mut message = MSG::default();
    // SAFETY: the standard message loop on this thread's own queue.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            if message.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    true
}

struct Tray {
    store: Store,
    status: Status,
    status_changed: Event,
    icon: TrayIcon,
    open: MenuItem,
    auto_switch: CheckMenuItem,
    quit: MenuItem,
    window: Option<Child>,
    /// Set to have the receiver asked for the battery level.
    query_battery: Arc<Event>,
}

/// The icon's menu: Open, Automatic switching, then the installed version
/// greyed out between two lines (it is there to be read), and Quit. Returns
/// the items the loop reacts to.
fn build_menu(
    texts: &i18n::Texts,
    version: String,
    auto_switch: bool,
) -> Result<(Menu, MenuItem, CheckMenuItem, MenuItem)> {
    let open = MenuItem::new(texts.open, true, None);
    let auto_switch = CheckMenuItem::new(texts.auto_switch, true, auto_switch, None);
    let quit = MenuItem::new(texts.quit, true, None);
    let menu = Menu::new();
    menu.append(&open)?;
    menu.append(&auto_switch)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::new(version, false, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&quit)?;
    Ok((menu, open, auto_switch, quit))
}

impl Tray {
    fn new(store: Store, status_changed: Event, auto_switch: bool) -> Result<Tray> {
        let texts = i18n::current();
        let version = version_line(texts, release::current());
        let (menu, open, auto_switch, quit) = build_menu(texts, version, auto_switch)?;
        let status = Status::default();
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(image(status.light())?)
            .with_tooltip(tooltip(&status))
            .build()
            .context(texts.creating_tray_icon)?;
        Ok(Tray {
            store,
            status,
            status_changed,
            icon,
            open,
            auto_switch,
            quit,
            window: None,
            query_battery: Arc::new(Event::new()?),
        })
    }

    /// Shows the status on the icon and hands it to the window.
    fn publish(&self) {
        if let Ok(image) = image(self.status.light()) {
            let _ = self.icon.set_icon(Some(image));
        }
        let _ = self.icon.set_tooltip(Some(tooltip(&self.status)));
        if let Err(e) = self.store.save(STATUS, &self.status) {
            self.store.log(&format!("{e:#}"));
        }
        self.status_changed.set();
    }

    fn receiver_changed(&mut self, connected: bool) {
        self.status = Status {
            receiver: connected,
            ..Default::default()
        };
        let texts = i18n::current();
        let status = status_text(&self.status, texts);
        self.store.log(&format!("{}: {status}", texts.receiver));
        self.publish();
    }

    fn switch(&mut self, state: Headset) {
        // Read on every change: the window may have edited the settings.
        let settings: Settings = self.store.load(SETTINGS);
        let mut memory: Memory = self.store.load(MEMORY);
        let before = memory.clone();
        self.status.headset = Some(state);
        self.status.error = None;
        let texts = i18n::current();
        self.store
            .log(&format!("headset {}", status_text(&self.status, texts)));
        match CoreAudio::new() {
            Ok(mut audio) => {
                let report = switching::apply(state, &settings, &mut memory, &mut audio, texts);
                for line in report.changes.iter().chain(&report.errors) {
                    self.store.log(line);
                }
                self.status.error = report.errors.into_iter().next();
            }
            Err(e) => {
                self.store.log(&format!("{e:#}"));
                self.status.error = Some(format!("{e:#}"));
            }
        }
        if memory != before {
            if let Err(e) = self.store.save(MEMORY, &memory) {
                self.store.log(&format!("{e:#}"));
            }
        }
        self.publish();
    }

    /// The menu item toggled itself; store what it shows now.
    fn save_auto_switch(&self) {
        let mut settings: Settings = self.store.load(SETTINGS);
        settings.auto_switch = self.auto_switch.is_checked();
        if let Err(e) = self.store.save(SETTINGS, &settings) {
            self.store.log(&format!("{e:#}"));
        }
        self.status_changed.set();
    }

    /// Brings the window forward, starting its process when there is none.
    fn open_window(&mut self) {
        self.query_battery.set();
        if let Some(child) = &mut self.window {
            if matches!(child.try_wait(), Ok(None)) {
                show_window_of(child.id());
                return;
            }
        }
        let started =
            std::env::current_exe().and_then(|exe| Command::new(exe).arg("--window").spawn());
        match started {
            Ok(child) => {
                // SAFETY: only grants the new process the right to come forward.
                let _ = unsafe { AllowSetForegroundWindow(child.id()) };
                self.window = Some(child);
            }
            Err(e) => self
                .store
                .log(&format!("{}: {e}", i18n::current().opening_window)),
        }
    }

    fn close_window(&mut self) {
        if let Some(mut child) = self.window.take() {
            // Settings are saved as they change, so nothing is lost.
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The window title, shared with `ui/app.slint`.
pub const WINDOW_TITLE: PCWSTR = w!("MCHOSE V9 PRO");

fn show_window_of(process: u32) {
    // SAFETY: plain window calls; a handle that vanished makes them fail.
    unsafe {
        let Ok(window) = FindWindowW(PCWSTR::null(), WINDOW_TITLE) else {
            return;
        };
        let mut owner = 0;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == process {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
    }
}

fn image(light: Light) -> Result<Icon> {
    let size = icon::TRAY_SIZE;
    Ok(Icon::from_rgba(icon::rgba(size, light), size, size)?)
}

fn tooltip(status: &Status) -> String {
    format!("MCHOSE V9 PRO: {}", status_text(status, i18n::current()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, PostMessageW, SetCursorPos, WM_MOUSEMOVE, WM_TIMER,
    };

    #[test]
    fn the_menu_shows_a_greyed_out_version_above_quit() {
        use tray_icon::menu::MenuItemKind;
        let (menu, ..) = build_menu(&i18n::EN, "Version 0.1.4".into(), true).unwrap();
        let items = menu.items();
        assert_eq!(items.len(), 6, "open, switching, line, version, line, quit");
        let text = |item: &MenuItemKind| match item {
            MenuItemKind::MenuItem(item) => Some((item.text(), item.is_enabled())),
            _ => None,
        };
        assert_eq!(text(&items[0]), Some(("Open".to_string(), true)));
        assert!(matches!(items[1], MenuItemKind::Check(_)));
        assert!(matches!(items[2], MenuItemKind::Predefined(_)), "a line");
        assert_eq!(text(&items[3]), Some(("Version 0.1.4".to_string(), false)));
        assert!(matches!(items[4], MenuItemKind::Predefined(_)), "a line");
        assert_eq!(text(&items[5]), Some(("Quit".to_string(), true)));
    }

    /// Delivers messages for a while, counting the timer ticks of `window`.
    fn pump_counting(window: HWND, time: Duration) -> u32 {
        let (start, mut ticks, mut message) = (Instant::now(), 0, MSG::default());
        while start.elapsed() < time {
            // SAFETY: the standard message loop on this thread's own queue.
            unsafe {
                MsgWaitForMultipleObjectsEx(None, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    ticks += u32::from(message.message == WM_TIMER && message.hwnd == window);
                    DispatchMessageW(&message);
                }
            }
        }
        ticks
    }

    /// The idle tray must not wake up, also after being hovered. Moves the mouse
    /// pointer over a temporary icon for a moment:
    /// `cargo test no_timer_is_left -- --ignored`.
    #[test]
    #[ignore = "moves the mouse pointer"]
    fn no_timer_is_left_after_the_pointer_leaves_the_icon() {
        /// The message `tray-icon` receives from the taskbar.
        const CALLBACK: u32 = 6002;
        let ms = Duration::from_millis;
        let grey = image(Light::Unknown).unwrap();
        let icon = TrayIconBuilder::new().with_icon(grey).build().unwrap();
        let window = HWND(icon.window_handle() as _);
        pump_counting(window, ms(1500)); // the taskbar settles the new icon
        let rect = icon.rect().expect("icon position");
        let x = rect.position.x as i32 + rect.size.width as i32 / 2;
        let y = rect.position.y as i32 + rect.size.height as i32 / 2;
        let mut home = POINT::default();
        // SAFETY: plain cursor and message calls; the pointer is put back.
        unsafe {
            GetCursorPos(&mut home).unwrap();
            for step in [0, 1] {
                SetCursorPos(x + step, y).unwrap();
                let moved = LPARAM(WM_MOUSEMOVE as isize);
                PostMessageW(Some(window), CALLBACK, WPARAM(0), moved).unwrap();
                pump_counting(window, ms(5));
            }
            pump_counting(window, ms(150)); // the pointer rests on the icon
            SetCursorPos(home.x, home.y).unwrap();
        }
        pump_counting(window, ms(200));
        assert_eq!(
            pump_counting(window, ms(500)),
            0,
            "ticks after the pointer left"
        );
    }
}
