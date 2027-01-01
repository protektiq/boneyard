//! How long a player has been at a board. Callers pass in the time.

/// A stopwatch that only counts while it is running. Times are in
/// milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    banked: f64,
    since: Option<f64>,
}

impl Clock {
    /// A paused clock that has already counted this long.
    pub fn resumed(millis: f64) -> Clock {
        Clock {
            banked: millis,
            since: None,
        }
    }

    /// Starts or pauses the clock. Saying again what it is already doing
    /// changes nothing.
    pub fn set_running(&mut self, running: bool, now: f64) {
        match (self.since, running) {
            (None, true) => self.since = Some(now),
            (Some(_), false) => {
                self.banked = self.elapsed(now);
                self.since = None;
            }
            _ => {}
        }
    }

    /// The time counted so far. A clock set back in the meantime counts as
    /// no time at all.
    pub fn elapsed(&self, now: f64) -> f64 {
        self.banked + self.since.map_or(0.0, |since| (now - since).max(0.0))
    }
}

/// Minutes and seconds, such as `1:07`.
pub fn text(millis: f64) -> String {
    let seconds = (millis / 1000.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_running_time_counts() {
        let mut clock = Clock::default();
        assert_eq!(clock.elapsed(5_000.0), 0.0);
        clock.set_running(true, 10_000.0);
        clock.set_running(true, 12_000.0);
        assert_eq!(clock.elapsed(13_000.0), 3_000.0);
        clock.set_running(false, 14_000.0);
        clock.set_running(false, 50_000.0);
        assert_eq!(clock.elapsed(60_000.0), 4_000.0);
        clock.set_running(true, 60_000.0);
        assert_eq!(clock.elapsed(61_000.0), 5_000.0);
        assert_eq!(clock.elapsed(0.0), 4_000.0);
    }

    #[test]
    fn times_read_as_minutes_and_seconds() {
        assert_eq!(text(0.0), "0:00");
        assert_eq!(text(67_900.0), "1:07");
        assert_eq!(text(3_600_000.0), "60:00");
    }
}
