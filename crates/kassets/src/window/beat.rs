//! How long the interface stops while a model comes, for who asks with `KASSETS_TIMES`: a beat is
//! asked of its thread again and again, and the longest time without one is what a person feels.

use std::time::{Duration, Instant};

use gpui_kit::SharedString;

/// The time between two beats when nothing holds the thread.
pub const PERIOD: Duration = Duration::from_millis(2);

pub struct Beat {
    name: SharedString,
    start: Instant,
    last: Instant,
    longest: Duration,
    /// The model was drawn: the next beat is the last.
    pub is_over: bool,
}

impl Beat {
    pub fn of(name: SharedString) -> Self {
        let now = Instant::now();
        Self {
            name,
            start: now,
            last: now,
            longest: Duration::ZERO,
            is_over: false,
        }
    }

    /// Another model was chosen before this one came. The stops until now count.
    pub fn go_on(&mut self, name: SharedString) {
        self.name = name;
        self.is_over = false;
    }

    /// Leaves out a time that is only spent to measure.
    pub fn leave_out(&mut self, time: Duration) {
        self.last += time;
        self.start += time;
    }

    /// The thread is free now. What there is to say, once it is over.
    pub fn beat(&mut self, now: Instant) -> Option<String> {
        let since = now.saturating_duration_since(self.last);
        self.longest = self.longest.max(since.saturating_sub(PERIOD));
        self.last = now;
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        self.is_over.then(|| {
            let (stop, all) = (ms(self.longest), ms(now - self.start));
            let name = &self.name;
            format!("stopped for {stop:.1} ms at most while {name} came, in {all:.0} ms")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_stop_is_said_once_it_is_over() {
        let mut beat = Beat::of("one".into());
        let start = beat.start;
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(beat.beat(at(2)), None);
        assert_eq!(beat.beat(at(34)), None);
        beat.go_on("two".into());
        assert_eq!(beat.beat(at(40)), None);
        beat.leave_out(Duration::from_millis(100));
        beat.is_over = true;
        let said = beat.beat(at(145)).unwrap();
        assert_eq!(said, "stopped for 30.0 ms at most while two came, in 45 ms");
    }
}
