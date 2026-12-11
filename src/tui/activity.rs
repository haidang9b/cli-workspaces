//! "Is this tab waiting for me?" — one heuristic, kept in one place so it can be tuned.
//!
//! A tab you aren't looking at is *busy* while its program keeps printing,
//! and *waiting* once it has gone quiet after printing something you haven't
//! seen, or after it rang the bell. AI CLIs animate a spinner while they work,
//! so silence after new output is a good sign they want input.

use std::time::{Duration, Instant};

/// How long a program must be quiet before its tab counts as waiting.
pub const QUIET_AFTER: Duration = Duration::from_millis(1_500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// Nothing new since you last looked.
    Seen,
    /// Printing right now.
    Busy,
    /// Went quiet (or rang the bell) after output you haven't seen.
    Waiting,
}

#[derive(Debug, Default, Clone)]
pub struct Tracker {
    last_output: Option<Instant>,
    last_seen: Option<Instant>,
    bells_seen: u64,
}

impl Tracker {
    pub fn output(&mut self, now: Instant) {
        self.last_output = Some(now);
    }

    /// The tab is on screen: everything so far counts as seen.
    pub fn seen(&mut self, now: Instant, bells: u64) {
        self.last_seen = Some(now);
        self.bells_seen = bells;
    }

    pub fn state(&self, now: Instant, bells: u64) -> Activity {
        if bells > self.bells_seen {
            return Activity::Waiting;
        }
        match (self.last_output, self.last_seen) {
            (Some(output), seen) if seen.is_none_or(|seen| output > seen) => {
                if now.saturating_duration_since(output) < QUIET_AFTER {
                    Activity::Busy
                } else {
                    Activity::Waiting
                }
            }
            _ => Activity::Seen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_then_waiting_then_seen() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        assert_eq!(tracker.state(t0, 0), Activity::Seen);

        tracker.seen(t0, 0);
        tracker.output(t0 + Duration::from_millis(10));
        assert_eq!(
            tracker.state(t0 + Duration::from_millis(500), 0),
            Activity::Busy
        );
        assert_eq!(
            tracker.state(t0 + Duration::from_secs(2), 0),
            Activity::Waiting
        );

        tracker.seen(t0 + Duration::from_secs(3), 0);
        assert_eq!(
            tracker.state(t0 + Duration::from_secs(4), 0),
            Activity::Seen
        );
    }

    #[test]
    fn a_bell_means_waiting_until_seen() {
        let t0 = Instant::now();
        let mut tracker = Tracker::default();
        tracker.seen(t0, 0);
        assert_eq!(tracker.state(t0, 1), Activity::Waiting);
        tracker.seen(t0, 1);
        assert_eq!(tracker.state(t0, 1), Activity::Seen);
    }
}
