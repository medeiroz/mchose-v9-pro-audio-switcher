//! The window process: edits the settings and shows what the tray publishes.
//! It exits when the window closes, which frees all of its memory.

use std::cell::RefCell;

use anyhow::Result;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, Weak};

use crate::i18n::{self, Texts};
use crate::icon;
use crate::model::{Device, Flow, Settings, Status};
use crate::store::{Store, SETTINGS, STATUS};
use crate::switching::AudioSystem;
use crate::tray::WINDOW_TITLE;
use crate::view::{choice_at, options, status_text};
use crate::win::audio::{self, CoreAudio};
use crate::win::autostart;
use crate::win::events::{self, Event};
use crate::win::{placement, title_icon};

slint::include_modules!();

thread_local! {
    /// The devices behind the two lists on screen: speakers, microphones.
    static SHOWN: RefCell<[Vec<Device>; 2]> = RefCell::default();
}

pub fn run() -> Result<()> {
    let Some(_claim) = events::claim(events::WINDOW_MUTEX) else {
        return Ok(());
    };
    // Before the window library, so both agree on the COM apartment.
    CoreAudio::new()?;
    let ui = MainWindow::new()?;
    set_labels(&ui, i18n::current());
    refresh(&ui);
    connect(&ui)?;

    let status_changed = Event::named(events::STATUS_CHANGED)?;
    let weak = ui.as_weak();
    std::thread::spawn(move || loop {
        status_changed.wait();
        refresh_later(&weak);
    });
    let weak = ui.as_weak();
    let _devices = audio::watch(move || refresh_later(&weak))?;
    // Task Manager and Settings change it behind the window's back. Only the box
    // is updated: other programs write there too, and the lists must stay put.
    let weak = ui.as_weak();
    let watching = autostart::watch(move || {
        // Fails only while the window is closing.
        let _ = weak.upgrade_in_event_loop(|ui| ui.set_autostart(autostart::is_enabled()));
    });
    // Without it the box is still right each time the window opens.
    if let Err(e) = watching {
        Store::new(Store::default_dir()).log(&format!("{e:#}"));
    }

    // The first refresh ran before the window existed; this one finds it.
    refresh_later(&ui.as_weak());
    // Without it the window still opens, only wherever Windows puts it.
    if let Err(e) = placement::remember() {
        Store::new(Store::default_dir()).log(&format!("{e:#}"));
    }
    ui.run()?;
    Ok(())
}

/// The texts of the window that never change.
fn set_labels(ui: &MainWindow, t: &Texts) {
    ui.set_label_headset(t.headset_label.into());
    ui.set_label_auto_switch(t.auto_switch.into());
    ui.set_label_when_off(t.when_off_use.into());
    ui.set_label_speaker(t.speaker_label.into());
    ui.set_label_microphone(t.microphone_label.into());
    ui.set_label_autostart(t.autostart.into());
    ui.set_label_check_updates(t.check_updates.into());
    ui.set_label_auto_update(t.auto_update.into());
    ui.set_label_check_now(t.check_now.into());
    let shown = crate::update::release::version_text(crate::update::release::current());
    ui.set_label_version((t.version_label)(&shown).into());
    ui.set_can_check_updates(crate::update::can_check());
}

/// Asks the UI thread for a refresh, from any thread.
fn refresh_later(weak: &Weak<MainWindow>) {
    // Fails only while the window is closing.
    let _ = weak.upgrade_in_event_loop(|ui| refresh(&ui));
}

/// Loads everything again and puts it on screen.
fn refresh(ui: &MainWindow) {
    let store = Store::new(Store::default_dir());
    let settings: Settings = store.load(SETTINGS);
    let status: Status = store.load(STATUS);
    let texts = i18n::current();
    ui.set_status(status_text(&status, texts).into());
    let light = status.light();
    let [red, green, blue] = icon::color(light);
    ui.set_status_color(slint::Color::from_rgb_u8(red, green, blue));
    title_icon::set(WINDOW_TITLE, light);
    ui.set_auto_switch(settings.auto_switch);
    ui.set_autostart(autostart::is_enabled());
    ui.set_check_updates(settings.check_updates);
    ui.set_auto_update(settings.auto_update);

    let mut error = status.error.unwrap_or_default();
    let audio = CoreAudio::new();
    for (i, flow) in Flow::ALL.into_iter().enumerate() {
        let listed = audio.as_ref().map_err(|e| format!("{e:#}")).and_then(|a| {
            a.active(flow)
                .map_err(|e| format!("{}: {e:#}", flow.label(texts)))
        });
        let active = listed.unwrap_or_else(|e| {
            error = e;
            Vec::new()
        });
        let (items, selected) = options(settings.choice(flow), &active, texts);
        let items: Vec<SharedString> = items.into_iter().map(Into::into).collect();
        let model = ModelRc::new(VecModel::from(items));
        match flow {
            Flow::Speaker => {
                ui.set_speaker_items(model);
                ui.set_speaker_index(selected as i32);
            }
            Flow::Microphone => {
                ui.set_microphone_items(model);
                ui.set_microphone_index(selected as i32);
            }
        }
        SHOWN.with_borrow_mut(|shown| shown[i] = active);
    }
    ui.set_error(error.into());
}

/// Saves one change and tells the tray.
fn edit(ui: &MainWindow, settings_changed: &Event, change: impl FnOnce(&mut Settings)) {
    let store = Store::new(Store::default_dir());
    let mut settings: Settings = store.load(SETTINGS);
    change(&mut settings);
    let saved = store.save(SETTINGS, &settings);
    settings_changed.set();
    refresh(ui);
    if let Err(e) = saved {
        store.log(&format!("{e:#}"));
        ui.set_error(format!("{e:#}").into());
    }
}

fn connect(ui: &MainWindow) -> Result<()> {
    let changed = std::rc::Rc::new(Event::named(events::SETTINGS_CHANGED)?);

    let (weak, event) = (ui.as_weak(), changed.clone());
    ui.on_auto_switch_toggled(move |on| {
        if let Some(ui) = weak.upgrade() {
            edit(&ui, &event, |s| s.auto_switch = on);
        }
    });

    let (weak, event) = (ui.as_weak(), changed.clone());
    ui.on_check_updates_toggled(move |on| {
        if let Some(ui) = weak.upgrade() {
            edit(&ui, &event, |s| s.check_updates = on);
        }
    });

    let (weak, event) = (ui.as_weak(), changed.clone());
    ui.on_auto_update_toggled(move |on| {
        if let Some(ui) = weak.upgrade() {
            edit(&ui, &event, |s| s.auto_update = on);
        }
    });

    // The button starts `--update --now`, which answers in its own window; the
    // button stays off until that process ends.
    let weak = ui.as_weak();
    ui.on_check_now(move || {
        let Some(ui) = weak.upgrade() else { return };
        let started = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).args(["--update", "--now"]).spawn());
        match started {
            Ok(mut child) => {
                ui.set_checking(true);
                let weak = weak.clone();
                std::thread::spawn(move || {
                    let _ = child.wait();
                    // Fails only while the window is closing.
                    let _ = weak.upgrade_in_event_loop(|ui| ui.set_checking(false));
                });
            }
            Err(e) => {
                let error = format!("{}: {e}", i18n::current().starting_update);
                Store::new(Store::default_dir()).log(&error);
                ui.set_error(error.into());
            }
        }
    });

    for flow in Flow::ALL {
        let (weak, event) = (ui.as_weak(), changed.clone());
        let picked = move |index: i32| {
            let Some(ui) = weak.upgrade() else { return };
            let active = SHOWN.with_borrow(|shown| shown[flow as usize].clone());
            edit(&ui, &event, |s| {
                let slot = match flow {
                    Flow::Speaker => &mut s.speaker,
                    Flow::Microphone => &mut s.microphone,
                };
                *slot = choice_at(index.max(0) as usize, slot, &active);
            });
        };
        match flow {
            Flow::Speaker => ui.on_speaker_picked(picked),
            Flow::Microphone => ui.on_microphone_picked(picked),
        }
    }

    let weak = ui.as_weak();
    ui.on_autostart_toggled(move |on| {
        let Some(ui) = weak.upgrade() else { return };
        let result = autostart::set_enabled(on);
        ui.set_autostart(autostart::is_enabled());
        if let Err(e) = result {
            Store::new(Store::default_dir()).log(&format!("{e:#}"));
            ui.set_error(format!("{e:#}").into());
        }
    });
    Ok(())
}
