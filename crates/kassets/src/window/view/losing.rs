//! A device that is lost is replaced by the window, and the picture comes back by itself. One that is
//! lost again and again may be lost by what is drawn: the picture is then no longer tried, until a
//! hand asks for it. All the rest goes on, as in a window that was refused Vulkan.

use std::time::{Duration, Instant};

use gpui_design_system::motion::PANEL;
use gpui_design_system::{Button, EmptyState, Icon, fade, palette};
use gpui_kit::{Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::ModelView;
use crate::output::shown;

/// So many losses within this time, and no more is tried.
const MOST: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);

/// A device that drew for so long was a good one: those lost before it are not counted any more.
const LIVED: Duration = Duration::from_secs(10);

/// The devices that were lost.
#[derive(Default)]
pub struct Losing {
    /// The last ones.
    times: Vec<Instant>,
    /// When the device that is there first drew.
    drew: Option<Instant>,
    is_given_up: bool,
    /// Who draws the window, when it is not with Vulkan.
    without_vulkan: Option<SharedString>,
}

impl Losing {
    /// Whether the models are not drawn.
    pub fn is_given_up(&self) -> bool {
        self.is_given_up || self.without_vulkan.is_some()
    }

    pub fn draws(&mut self, now: Instant) {
        self.drew.get_or_insert(now);
    }

    fn loses(&mut self, now: Instant) {
        let lived = self.drew.take();
        if lived.is_some_and(|since| now.saturating_duration_since(since) >= LIVED) {
            self.times.clear();
        }
        let is_recent = |time: &Instant| now.saturating_duration_since(*time) < WITHIN;
        self.times.retain(is_recent);
        self.times.push(now);
        self.is_given_up = self.times.len() >= MOST;
    }
}

impl ModelView {
    /// The device is lost, with all that was on it.
    pub(super) fn loses(&mut self, now: Instant, cx: &mut Context<Self>) {
        self.card = None;
        self.losing.loses(now);
        if self.losing.is_given_up {
            // It may be while the window draws, which takes no notice then.
            let view = cx.entity();
            cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
        }
    }

    /// The device that is there was asked who draws, when it is not with Vulkan.
    pub(super) fn is_drawn_by(&mut self, without_vulkan: Option<String>, cx: &mut Context<Self>) {
        let without_vulkan = without_vulkan.map(SharedString::from);
        if self.losing.without_vulkan == without_vulkan {
            return;
        }
        self.losing.without_vulkan = without_vulkan;
        if self.losing.is_given_up()
            && let Some(card) = self.card.take()
        {
            card.leave(cx);
        }
        // It may be while the window draws, which takes no notice then.
        let view = cx.entity();
        cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
    }

    fn try_card_again(&mut self, cx: &mut Context<Self>) {
        self.losing = Losing::default();
        // It was for the picture that was not there.
        self.click = None;
        cx.notify();
    }

    /// What is in the place of the picture once it is not tried any more.
    pub(super) fn lost_page(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let place = div().absolute().inset_0().bg(palette(cx).bg);
        if let Some(who) = &self.losing.without_vulkan {
            // What is wrong with a model is said in its turn.
            let is_seen = self.shown.is_some() && self.page.is_none();
            return is_seen.then(|| place.child(no_vulkan(who)));
        }
        let shown = fade(
            "card-lost-there",
            self.losing.is_given_up,
            PANEL,
            window,
            cx,
        );
        if shown <= 0.0 {
            return None;
        }
        let title = "The graphics card stops again and again";
        let again = Button::secondary("card-again", "Try again");
        let again = again.on_click(cx.listener(|view, _, _, cx| view.try_card_again(cx)));
        let what = "The model is not drawn any more. What is tried is kept, and the rest goes on.";
        let advice = "Close what else uses the graphics card, then try again.";
        let said = EmptyState::new("card-lost", Icon::Warning, title)
            .line(SharedString::from(what))
            .line(SharedString::from(advice))
            .action(again);
        Some(place.opacity(shown).child(said))
    }
}

/// There is nothing to try again: another start of the window is.
fn no_vulkan(who: &str) -> EmptyState {
    let title = "Kassets needs Vulkan to draw a model";
    let what = format!(
        "This window was given OpenGL instead, drawn by {}.",
        shown(who)
    );
    let advice = "Install the Vulkan driver of the graphics card, or start Kassets on a desktop that \
                  draws with the card. The list, the checks and the exports work without it.";
    EmptyState::new("no-vulkan", Icon::Warning, title)
        .line(what)
        .line(advice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_losses_in_a_minute_without_ten_seconds_of_life_are_too_many() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        // When each device first drew, and when it was lost.
        let is_given_up = |devices: &[(u64, u64)]| {
            let mut losing = Losing::default();
            for (drew, lost) in devices {
                losing.draws(at(*drew));
                losing.loses(at(*lost));
            }
            losing.is_given_up()
        };
        assert!(!is_given_up(&[(0, 1), (2, 3)]));
        assert!(is_given_up(&[(0, 1), (2, 3), (4, 5)]));
        assert!(is_given_up(&[(0, 100), (101, 102), (103, 112)]));
        // The third one lived.
        assert!(!is_given_up(&[(0, 1), (2, 3), (4, 14)]));
        // They are too far apart, each one long to come back.
        assert!(!is_given_up(&[(0, 1), (30, 32), (59, 62)]));
        // One that never drew has not lived.
        let mut losing = Losing::default();
        for time in [0, 15, 30] {
            losing.loses(at(time));
        }
        assert!(losing.is_given_up());
    }
}
