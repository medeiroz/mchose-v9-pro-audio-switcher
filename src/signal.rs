//! Headset state as reported by the USB receiver.
//!
//! The meaning of the bytes was inferred by watching the receiver while the
//! headset was turned off and on.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Headset {
    On,
    Off,
}

/// What one report says. The battery level is a percentage, known only while
/// the headset is on and only from some reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub headset: Headset,
    pub battery: Option<u8>,
}

/// The vendor app's battery query. The receiver answers right away with a
/// `55 65 <level> <status>` report, so it also tells the current state.
pub const BATTERY_QUERY: [u8; 64] = {
    let mut report = [0; 64];
    report[0] = 0x55;
    report[1] = 0x65;
    report[2] = 0x01;
    report
};

/// Battery status byte of a headset that is off.
const ASLEEP: u8 = 0x1A;

/// What an input report says, or `None` for unrelated reports.
pub fn parse(report: &[u8]) -> Option<Reading> {
    let (headset, battery) = match *report {
        [0x55, 0x65, 0, ..] | [0x55, 0x65, _, ASLEEP, ..] => (Headset::Off, None),
        [0x55, 0x65, level, ..] => (Headset::On, (level <= 100).then_some(level)),
        [0x55, 0x11, 1, ..] => (Headset::On, None),
        _ => return None,
    };
    Some(Reading { headset, battery })
}

/// Holds a state change back for `delay`, so Windows and the receiver settle
/// and only the final state of a quick off/on is applied.
pub struct Debouncer {
    delay: Duration,
    applied: Option<Headset>,
    pending: Option<(Headset, Instant)>,
}

impl Debouncer {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            applied: None,
            pending: None,
        }
    }

    pub fn observe(&mut self, h: Headset, now: Instant) {
        if self.pending.is_some_and(|(p, _)| p == h) {
            return;
        }
        self.pending = (self.applied != Some(h)).then(|| (h, now + self.delay));
    }

    /// The state to apply now, if its delay is over.
    pub fn take_due(&mut self, now: Instant) -> Option<Headset> {
        let (h, deadline) = self.pending?;
        if now < deadline {
            return None;
        }
        self.pending = None;
        self.applied = Some(h);
        Some(h)
    }

    /// How long until something becomes due; `None` when nothing is pending.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.pending
            .map(|(_, deadline)| deadline.saturating_duration_since(now))
    }

    /// Forgets everything: the next report counts as a change.
    pub fn reset(&mut self) {
        self.applied = None;
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_map_to_states_and_battery() {
        let on = |battery| {
            Some(Reading {
                headset: Headset::On,
                battery,
            })
        };
        let off = Some(Reading {
            headset: Headset::Off,
            battery: None,
        });
        assert_eq!(parse(&[0x55, 0x65, 0x00, 0x1A]), off);
        assert_eq!(parse(&[0x55, 0x65, 0x64, 0x02]), on(Some(100)));
        assert_eq!(parse(&[0x55, 0x65, 0x2A, 0x03]), on(Some(42)));
        assert_eq!(
            parse(&[0x55, 0x65, 0xFF, 0x02]),
            on(None),
            "not a percentage"
        );
        assert_eq!(parse(&[0x55, 0x11, 0x01, 0x00]), on(None));
        // status 0x1A is "asleep", whatever level comes with it
        assert_eq!(parse(&[0x55, 0x65, 0x50, 0x1A]), off);
        for other in [
            &[0x55, 0x11, 0x00][..],
            &[0x54, 0x65, 0x00],
            &[0x55, 0x65],
            &[],
        ] {
            assert_eq!(parse(other), None);
        }
    }
    #[test]
    fn debouncer_applies_only_the_final_state_once() {
        let (ms, t) = (Duration::from_millis, Instant::now());
        let mut d = Debouncer::new(ms(500));
        assert_eq!(d.wait(t), None);
        d.observe(Headset::Off, t);
        assert_eq!(d.take_due(t + ms(499)), None);
        d.observe(Headset::On, t + ms(100));
        assert_eq!(d.take_due(t + ms(600)), Some(Headset::On));
        d.observe(Headset::On, t + ms(700)); // repeated: nothing pending
        assert_eq!(d.wait(t + ms(700)), None);
        // going back to the applied state before the deadline cancels the switch
        d.observe(Headset::Off, t + ms(800));
        d.observe(Headset::On, t + ms(900));
        assert_eq!(d.take_due(t + ms(2000)), None);
        d.reset(); // receiver reconnected: the next report counts again
        d.observe(Headset::On, t + ms(2100));
        assert_eq!(d.take_due(t + ms(2600)), Some(Headset::On));
    }
}
