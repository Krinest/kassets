//! The script that runs for the model that is looked at: it is said once it takes some time, over the
//! model that is there, and can be stopped. When it gives no model, the last one stays, and why is
//! said over it.

use std::time::{Duration, Instant};

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, ProgressRing, Type, enter, fade, palette};
use gpui_kit::{
    AnyElement, Context, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Task, TestSupportExt, Window, div, px,
};
use kassets_render::Untrusted;

use super::ModelView;
use crate::window::said::{self, Wrong};

/// A script that is quicker is not said to run: nothing blinks.
pub const RUN_LATE: Duration = Duration::from_millis(500);

/// How often the time it takes is written again.
const TICK: Duration = Duration::from_millis(250);

/// The user stops the script that runs.
pub struct StopRun {
    /// The keyboard is not in the text: it may be on the button, which goes away.
    pub gives_keys: bool,
}

impl EventEmitter<StopRun> for ModelView {}

/// The user says that the scripts of this project may run.
pub struct RunScripts(pub Untrusted);

impl EventEmitter<RunScripts> for ModelView {}

/// It is still read while its words go away.
#[derive(Default)]
pub struct Running {
    file: SharedString,
    since: Option<Instant>,
    seconds: u64,
    is_late: bool,
    /// None once it ended.
    timer: Option<Task<()>>,
}

/// Why the script of a file gives no model any more. It is only said over the last one.
#[derive(Default)]
pub struct Stale {
    of: Option<(SharedString, Wrong)>,
    is_right: bool,
    is_folded: bool,
}

impl Stale {
    fn over(&self, file: &SharedString) -> Option<&Wrong> {
        let (of, wrong) = self.of.as_ref()?;
        (!self.is_right && of == file).then_some(wrong)
    }
}

impl ModelView {
    /// A script begins to run for the model that is waited for, or that is there. One that takes the
    /// place of another run of its own goes on being said.
    pub fn run_begins(&mut self, file: SharedString, cx: &mut Context<Self>) {
        let is_late = self.is_run_said() && self.running.file == file;
        let timer = cx.spawn(async move |view, cx| {
            let mut wait = RUN_LATE;
            loop {
                cx.background_executor().timer(wait).await;
                wait = TICK;
                let told = view.update(cx, |view, cx| {
                    view.running.is_late = true;
                    cx.notify();
                });
                // The view may be closed.
                if told.is_err() {
                    return;
                }
            }
        });
        self.running = Running {
            file,
            since: Some(cx.background_executor().now()),
            seconds: 0,
            is_late,
            timer: Some(timer),
        };
    }

    /// Nothing runs any more, for the model that is looked at.
    pub fn run_ends(&mut self, cx: &mut Context<Self>) {
        if self.running.timer.take().is_some() {
            cx.notify();
        }
    }

    /// A script runs for the model that is looked at.
    pub(super) fn is_running(&self) -> bool {
        self.running.timer.is_some()
    }

    pub(super) fn is_run_said(&self) -> bool {
        self.running.timer.is_some() && self.running.is_late
    }

    /// Says over the model of a file that its script does not give it any more. Nothing with none.
    pub fn say_wrong(&mut self, wrong: Option<(SharedString, Wrong)>, cx: &mut Context<Self>) {
        self.stale.is_right = wrong.is_none();
        if wrong.is_some() {
            self.stale.of = wrong;
            self.stale.is_folded = false;
            // The model of a value that is refused never comes: the last good one is seen.
            self.forget_held_moment();
        }
        cx.notify();
    }

    /// Whether the script of the model that is shown gives none any more: this is the last one.
    pub(super) fn is_stale(&self) -> bool {
        let shown = self.shown.as_ref();
        shown.is_some_and(|model| self.stale.over(&model.file).is_some())
    }

    /// What is said of it.
    pub fn wrong(&self) -> Option<&Wrong> {
        self.stale.over(&self.shown.as_ref()?.file)
    }

    pub(super) fn wrong_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Not under the hand of who types, as the message beside the text.
        let is_there = self.is_stale() && self.scripting.is_wrong_told();
        let there = fade("wrong-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let (_, wrong) = self.stale.of.as_ref()?;
        // The text beside has the reason at its foot: it is not said twice.
        let is_beside = self.has_panel() && self.is_script_side();
        let card = match is_beside {
            true => said::last_model(cx).into_any_element(),
            false => {
                let is_open = !self.stale.is_folded;
                said::wrong(wrong, (is_open, self.is_behind), Self::unfold_wrong, cx)
                    .into_any_element()
            }
        };
        let card = enter(("wrong-way", u64::from(is_beside)), 0, card);
        Some(div().opacity(there).child(card).into_any_element())
    }

    fn unfold_wrong(&mut self, is_unfolded: bool, cx: &mut Context<Self>) {
        self.stale.is_folded = !is_unfolded;
        cx.notify();
    }

    /// At the bottom of the picture, as what is waited for is.
    pub(super) fn running_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_said = self.is_run_said();
        let there = fade("running-said", is_said, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        if let Some(since) = self.running.since.filter(|_| is_said) {
            let now = cx.background_executor().now();
            self.running.seconds = now.saturating_duration_since(since).as_secs();
        }
        let what = SharedString::from(format!("Running {}", self.running.file));
        let stop = Button::secondary("stop-script", "Stop")
            .disabled(!is_said)
            .on_click(cx.listener(|view, _, window, cx| {
                let gives_keys = !view.scripting.has_keys(window, cx);
                cx.emit(StopRun { gives_keys });
            }));
        let card = said::floating(cx)
            .id("running")
            .items_center()
            .max_w_full()
            .min_h(px(36.0))
            .pl(px(11.0))
            .pr(px(4.0))
            .py(px(2.0))
            // What is done on it is not done on the picture.
            .occlude()
            // Who types goes on after it.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(ProgressRing::unknown("running-ring").label(what.clone()))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(what),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(24.0))
                    .text_right()
                    .mono(11.5)
                    .text_color(palette(cx).mute)
                    .child(format!("{} s", self.running.seconds)),
            )
            .child(div().flex_none().child(stop))
            .test_support();
        let place = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(10.0 + 6.0 * there))
            .px(px(16.0))
            .flex()
            .justify_center()
            .opacity(there)
            .child(card);
        Some(place.into_any_element())
    }
}
