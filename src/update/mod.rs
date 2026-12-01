//! The short-lived `--update` process: once a day it asks GitHub for the
//! latest release and, when it is newer, installs it silently or offers it in
//! a popup.

pub mod install;
pub mod launcher;
pub mod popup;
pub mod release;
pub mod schedule;

use anyhow::Result;

use crate::i18n;
use crate::model::Settings;
use crate::store::{self, Store};
use crate::update::release::{parse_release, Release, Version, RELEASE_API};
use crate::update::schedule::{unix_now, State};
use crate::win::{events, http};

/// Exit code that asks the tray to try again later today.
pub const EXIT_RETRY: i32 = 2;

/// The largest release document we read; a real one is a few KiB.
const MAX_RELEASE_JSON: usize = 1024 * 1024;

/// Whether to ask GitHub now: only a release build (it knows its version),
/// with "Check for updates" on, on a day the schedule says is due.
pub fn should_check(settings: &Settings, state: &State, current: Option<Version>, now: u64) -> bool {
    current.is_some() && settings.check_updates && state.due(now)
}

/// The release, only when its version is greater than `current`.
pub fn newer(release: Option<Release>, current: Version) -> Option<Release> {
    release.filter(|r| r.version > current)
}

/// Counts the failure; asks for a retry only while attempts remain today.
fn exit_code_after_failure(state: &mut State, now: u64) -> i32 {
    if state.failed(now) {
        EXIT_RETRY
    } else {
        0
    }
}

/// The version to compare against, and whether the daily schedule is skipped.
/// Debug builds read `MCHOSE_UPDATE_CURRENT` (e.g. `0.0.1`) so the popup can be
/// seen without a new release; release builds never do.
fn current_version() -> (Option<Version>, bool) {
    #[cfg(debug_assertions)]
    if let Some(version) = std::env::var("MCHOSE_UPDATE_CURRENT")
        .ok()
        .and_then(|text| Version::parse(&text))
    {
        return (Some(version), true);
    }
    (release::current(), false)
}

/// Runs the `--update` process and returns its exit code: `EXIT_RETRY` after
/// a failure that may be retried today, 0 otherwise.
pub fn run() -> Result<i32> {
    let Some(_claim) = events::claim(events::UPDATE_MUTEX) else {
        return Ok(0);
    };
    let store = Store::new(Store::default_dir());
    install::clean_leftovers(&std::env::temp_dir());

    let settings: Settings = store.load(store::SETTINGS);
    let mut state: State = store.load(store::UPDATE);
    let now = unix_now();
    let (current, forced) = current_version();
    // Forced runs ignore the calendar and leave update.json alone, so they
    // never delay the check of the installed program.
    let always_due = State::default();
    let schedule = if forced { &always_due } else { &state };
    if !should_check(&settings, schedule, current, now) {
        return Ok(0);
    }
    let Some(current) = current else {
        return Ok(0);
    };

    let texts = i18n::current();
    store.log(texts.updates_checking);
    match check(&store, &settings, &mut state, forced, current, now) {
        Ok(()) => Ok(0),
        Err(e) => {
            store.log(&format!("{}: {e:#}", texts.update_failed));
            let code = exit_code_after_failure(&mut state, now);
            if !forced {
                save(&store, &state);
            }
            Ok(code)
        }
    }
}

/// Asks GitHub and acts on the answer. A successful check is recorded (saved
/// unless `forced`), except that a silent install records it only once the
/// installer started, so a failed download or verification does not use up
/// the day.
fn check(
    store: &Store,
    settings: &Settings,
    state: &mut State,
    forced: bool,
    current: Version,
    now: u64,
) -> Result<()> {
    let texts = i18n::current();
    let body = http::get(RELEASE_API, MAX_RELEASE_JSON)?;
    let Some(release) = newer(parse_release(&body)?, current) else {
        record_check(store, state, !forced, now);
        return Ok(());
    };
    store.log(&(texts.update_found)(&release.version.to_string()));

    // Without a checksum nothing is installed unattended: the popup then
    // offers only the release page. A forced debug run only ever shows it.
    if !forced && settings.check_updates && settings.auto_update && release.sha256.is_some() {
        store.log(&(texts.fetching)(&release.url));
        install::install(&release, &mut |_, _| {})?;
        store.log(texts.update_installed_silently);
        record_check(store, state, !forced, now);
        return Ok(());
    }

    record_check(store, state, !forced, now);
    let owned = release.clone();
    popup::show(&release, current, move |progress| install::install(&owned, progress))
}

fn record_check(store: &Store, state: &mut State, persist: bool, now: u64) {
    state.checked(now);
    if persist {
        save(store, state);
    }
}

/// Saves update.json; a failure is only logged, as the check itself went on.
fn save(store: &Store, state: &State) {
    if let Err(e) = store.save(store::UPDATE, state) {
        store.log(&format!("{e:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Settings;
    use crate::update::release::{Release, Version};
    use crate::update::schedule::{State, DAY, MAX_FAILURES};

    /// Midnight of an arbitrary day, so "same day" arithmetic is exact.
    const T: u64 = 20_000 * DAY;

    fn release(version: Version) -> Release {
        Release {
            version,
            url: "https://example.invalid/setup.exe".to_string(),
            size: 1,
            sha256: None,
        }
    }

    #[test]
    fn should_check_needs_a_release_build_the_option_and_a_due_day() {
        let on = Settings::default();
        let off = Settings {
            check_updates: false,
            ..Settings::default()
        };
        let current = Some(Version(0, 1, 2));
        let fresh = State::default();
        let mut checked = State::default();
        checked.checked(T);

        assert!(should_check(&on, &fresh, current, T));
        assert!(!should_check(&on, &fresh, None, T), "local build");
        assert!(!should_check(&off, &fresh, current, T), "option off");
        assert!(!should_check(&on, &checked, current, T + DAY - 1), "checked today");
        assert!(should_check(&on, &checked, current, T + DAY));
    }

    #[test]
    fn only_a_greater_version_is_newer() {
        let current = Version(0, 1, 9);
        assert_eq!(newer(None, current), None);
        assert_eq!(newer(Some(release(Version(0, 1, 9))), current), None);
        assert_eq!(newer(Some(release(Version(0, 1, 8))), current), None);
        assert_eq!(newer(Some(release(Version(0, 0, 99))), current), None);
        assert_eq!(
            newer(Some(release(Version(0, 1, 10))), current),
            Some(release(Version(0, 1, 10)))
        );
        assert_eq!(
            newer(Some(release(Version(1, 0, 0))), current),
            Some(release(Version(1, 0, 0)))
        );
    }

    #[test]
    fn a_failure_asks_for_a_retry_only_while_attempts_remain() {
        let mut state = State::default();
        for attempt in 1..MAX_FAILURES {
            assert_eq!(exit_code_after_failure(&mut state, T + attempt as u64), EXIT_RETRY);
        }
        assert_eq!(exit_code_after_failure(&mut state, T + 100), 0);
        assert_eq!(state.failures, MAX_FAILURES);
        // A new day starts a new tally.
        assert_eq!(exit_code_after_failure(&mut state, T + DAY), EXIT_RETRY);
        assert_eq!(state.failures, 1);
    }
}
