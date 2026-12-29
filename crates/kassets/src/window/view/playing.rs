//! A setting of a script that is played: it goes from its least to its most and back, again, until
//! it is stopped. It is looked at and never kept: only the script that runs for the model that is
//! seen has its value, never what is tried, and so nothing that reads the trials ever sees it.

use std::f64::consts::TAU;
use std::mem;
use std::time::{Duration, Instant};

use gpui_design_system::motion::until_tick;
use gpui_kit::{Context, Task};
use kassets_core::changes::Choices;
use kassets_script::{Given, Setting, SettingKind};

use super::ModelView;

/// From one end to the other. How long a movement takes in a game is said by the game.
pub const WAY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Playing {
    played: Option<Played>,
    /// The ticks, and whether they still come: they stop where nothing is drawn, a window that is
    /// hidden, and come again with the next image.
    ticker: Option<Task<()>>,
    is_ticking: bool,
    /// Drawn since the last tick.
    is_drawn: bool,
    /// Stopped, and the model of where it was is not there yet: the eyes wait for it, as they wait
    /// for a hand.
    is_returning: bool,
    /// What it was made with again is answered: once it is in the picture, the eyes go on.
    is_answered: bool,
}

struct Played {
    setting: Setting,
    min: f64,
    max: f64,
    since: Instant,
    /// What the script of the model that is seen runs with.
    value: Given,
}

impl Played {
    fn at(&self, now: Instant) -> Given {
        let number = along(
            self.min,
            self.max,
            now.saturating_duration_since(self.since),
        );
        self.setting.nearest(&Given::Number(number))
    }
}

/// Its least and its most, when it has both: what has none of them has nothing to go between.
pub fn ends(setting: &Setting) -> Option<(f64, f64)> {
    let (min, max) = match setting.kind {
        SettingKind::Length { min, max }
        | SettingKind::Angle { min, max }
        | SettingKind::Number { min, max } => (min, max),
        SettingKind::Whole { min, max } => min.zip(max)?,
        SettingKind::Switch | SettingKind::Choice(_) => return None,
    };
    (min.is_finite() && max.is_finite() && min < max).then_some((min, max))
}

/// Where it is after so long: at the least first, at the most after one way, back after two, and
/// slow at both ends.
pub fn along(min: f64, max: f64, since: Duration) -> f64 {
    let turns = since.as_secs_f64() / (2.0 * WAY.as_secs_f64());
    let share = (1.0 - (TAU * turns.fract()).cos()) / 2.0;
    min + (max - min) * share
}

impl ModelView {
    /// The setting that is played, by its name.
    pub fn played(&self) -> Option<&str> {
        let played = self.playing.played.as_ref()?;
        Some(&played.setting.name)
    }

    /// A hand is on a setting, or one is played: each model that comes is only looked at, and the
    /// light, the zones and the small pictures wait for the end.
    pub fn is_setting_moved(&self) -> bool {
        self.trials.is_choosing() || self.playing.played.is_some() || self.playing.is_returning
    }

    /// Nothing more is made for a setting that was played. What was answered may still be on its way
    /// to the picture.
    pub fn returned(&mut self) {
        self.playing.is_answered = self.playing.is_returning;
    }

    /// The value that a setting is played at, for its control.
    pub(super) fn played_value(&self, name: &str) -> Option<&Given> {
        let played = self.playing.played.as_ref()?;
        (played.setting.name == name).then_some(&played.value)
    }

    /// What is tried, with what is played over it.
    pub(super) fn played_over(&self, mut kept: Choices) -> Choices {
        let (Some(played), Some(shown)) = (&self.playing.played, &self.shown) else {
            return kept;
        };
        let order = shown
            .settings
            .chosen
            .iter()
            .map(|it| it.setting.name.as_str());
        let order: Vec<&str> = order.collect();
        kept.put(&played.setting.name, Some(played.value.clone()), &order);
        kept
    }

    /// The button, or the key, of its line: it plays, or it stops. Another one that played stops.
    pub(super) fn play(&mut self, setting: &Setting, cx: &mut Context<Self>) {
        if self.played() == Some(setting.name.as_str()) {
            return self.stop_playing(cx);
        }
        let Some((min, max)) = ends(setting) else {
            return;
        };
        self.stop_motion(cx);
        let played = Played {
            setting: setting.clone(),
            min,
            max,
            since: cx.background_executor().now(),
            value: Given::Number(min),
        };
        let value = played.at(played.since);
        self.playing.played = Some(Played { value, ..played });
        self.playing.is_returning = false;
        self.playing.is_answered = false;
        self.playing.is_drawn = true;
        self.tick(cx);
        cx.notify();
    }

    /// The setting is where it was, and so is the model once it is made again.
    pub fn stop_playing(&mut self, cx: &mut Context<Self>) {
        if self.playing.played.take().is_some() {
            self.playing.is_returning = true;
            self.playing.is_answered = false;
            self.playing.ticker = None;
            self.playing.is_ticking = false;
            cx.notify();
        }
    }

    /// At each image: the ticks go on, or come again.
    pub(super) fn settle_playing(&mut self, cx: &mut Context<Self>) {
        self.playing.is_drawn = true;
        if self.playing.is_answered && self.coming.is_none() {
            self.playing.is_returning = false;
            self.playing.is_answered = false;
        }
        if self.playing.played.is_some() && !self.playing.is_ticking {
            self.tick(cx);
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.playing.is_ticking = true;
        self.playing.ticker = Some(cx.spawn(async move |view, cx| {
            loop {
                let executor = cx.background_executor().clone();
                executor.timer(until_tick(executor.now(), 1)).await;
                let goes_on = view.update(cx, Self::step);
                // The view may be closed.
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// The value of now, if the window is drawn. Whether the ticks go on.
    fn step(&mut self, cx: &mut Context<Self>) -> bool {
        let is_drawn = mem::take(&mut self.playing.is_drawn);
        let Some(played) = self.playing.played.as_mut().filter(|_| is_drawn) else {
            self.playing.is_ticking = false;
            return false;
        };
        let value = played.at(cx.background_executor().now());
        if value != played.value {
            played.value = value;
            cx.notify();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_from_the_least_to_the_most_and_back() {
        let at = |millis| along(0.5, 3.0, Duration::from_millis(millis));
        assert_eq!(at(0), 0.5);
        assert_eq!(at(2000), 3.0);
        assert_eq!(at(4000), 0.5);
        assert_eq!(at(6000), 3.0);
        // Slow at the ends, quick in the middle.
        let (end, middle) = (at(100) - at(0), at(1050) - at(950));
        assert!(end < middle / 10.0, "{end} {middle}");
        assert!((at(1000) - 1.75).abs() < 1e-9);
    }
}
