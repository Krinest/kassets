//! A long list whose chosen row the keys move, where only the rows in sight are built. It does what
//! `KeyList` of the kit does, and gives way to it once that one can be given the keyboard, as a
//! folder that opens does, and takes the height it is left.

use std::ops::Range;
use std::time::{Duration, Instant};

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{fade, palette};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, Modifiers,
    ParentElement, Role, ScrollHandle, StatefulInteractiveElement, Styled, TestSupportExt,
    UniformListScrollHandle, Window, div, point, px, uniform_list,
};

use super::choice::How;

/// The height of every row.
pub const ROW: f32 = 46.0;

pub struct LongList {
    id: &'static str,
    /// Its name, for who does not see it.
    label: &'static str,
    pub focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// The way of the chosen row into sight.
    glide: Option<Glide>,
}

struct Glide {
    motion: Motion,
    from: f32,
    to: f32,
    /// Where it last put the list: anywhere else, the user scrolled.
    at: f32,
}

/// What the keys ask for.
pub enum Asked {
    /// The keys go to a row, those on the way being chosen too with Shift.
    Choose(usize, How),
    /// The chosen one is opened.
    Open,
}

type OnAsk = Box<dyn Fn(Asked, &mut Window, &mut App)>;

impl LongList {
    pub fn new(id: &'static str, label: &'static str, cx: &App) -> Self {
        Self {
            id,
            label,
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            glide: None,
        }
    }

    fn handle(&self) -> ScrollHandle {
        self.scroll.0.borrow().base_handle.clone()
    }

    /// How far it is scrolled down, in pixels.
    pub fn scrolled(&self) -> f32 {
        -f32::from(self.handle().offset().y)
    }

    fn scroll_to(&self, to: f32) {
        self.handle().set_offset(point(px(0.0), px(-to)));
    }

    /// As the last layout measured it.
    fn height(&self) -> f32 {
        self.handle().bounds().size.height.into()
    }

    /// How many rows Page Up and Page Down go over.
    fn page(&self) -> usize {
        ((self.height() / ROW) as usize).max(1)
    }

    /// The row a key asks for, pressed while the keyboard is elsewhere.
    pub fn asked(&self, key: &str, chosen: Option<usize>, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        asked(key, chosen, count, self.page())
    }

    /// The first row in sight.
    pub fn first(&self) -> usize {
        (self.scrolled() / ROW) as usize
    }

    /// That many rows came before those in sight, which stay where they are.
    pub fn came_before(&mut self, rows: usize) {
        let by = rows as f32 * ROW;
        self.scroll_to(self.scrolled() + by);
        if let Some(glide) = &mut self.glide {
            glide.from += by;
            glide.to += by;
            glide.at += by;
        }
    }

    pub fn back_to_the_top(&mut self) {
        self.glide = None;
        self.scroll_to(0.0);
    }

    /// Brings a row into sight, by the shortest way.
    pub fn bring(&mut self, row: usize, now: Instant, reduce_motion: bool) {
        let (from, height) = (self.scrolled(), self.height());
        let top = row as f32 * ROW;
        let to = from.max(top + ROW - height).min(top);
        if height <= 0.0 || (to - from).abs() < 0.5 {
            self.glide = None;
            return;
        }
        let mut motion = Motion::settled(0.0);
        motion.play(0.0, 1.0, Duration::ZERO, PANEL, now, reduce_motion);
        self.glide = Some(Glide {
            motion,
            from,
            to,
            at: from,
        });
    }

    /// One more step of the way.
    fn glide(&mut self, window: &mut Window, cx: &App) {
        let scrolled = self.scrolled();
        let Some(glide) = &mut self.glide else { return };
        // The list may round where it is put.
        if (scrolled - glide.at).abs() > 1.0 {
            self.glide = None;
            return;
        }
        let now = cx.background_executor().now();
        glide.at = glide.from + (glide.to - glide.from) * glide.motion.value(now);
        let (at, goes_on) = (glide.at, glide.motion.is_running(now));
        self.scroll_to(at);
        if goes_on {
            window.request_animation_frame();
        } else {
            self.glide = None;
        }
    }

    /// The list, in the room it is given. `rows` builds those of a range, each [`ROW`] high.
    pub fn element(
        &mut self,
        count: usize,
        chosen: Option<usize>,
        rows: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
        on_ask: OnAsk,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.glide(window, cx);
        let ink = palette(cx).text;
        let faint = palette(cx).faint;
        // Where the keys go, said only to who uses them.
        let keys = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let ring = fade((self.id, 0usize), keys, HOVER, window, cx);
        let with_ring = move |range: Range<usize>, window: &mut Window, cx: &mut App| {
            let first = range.start;
            let rows = rows(range, window, cx).into_iter().enumerate();
            let framed = rows.map(|(at, row)| {
                let marked = ring > 0.0 && chosen == Some(first + at);
                div()
                    .relative()
                    .w_full()
                    .h(px(ROW))
                    .child(row)
                    .when(marked, |framed| {
                        framed.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(radius::LIST_ROW)
                                .border_2()
                                .border_color(ink.opacity(ring)),
                        )
                    })
            });
            framed.collect::<Vec<_>>()
        };

        let (height, whole) = (self.height(), count as f32 * ROW);
        let page = self.page();
        let bar = (height > 0.0 && whole > height).then(|| {
            let length = (height * height / whole).max(24.0).min(height);
            let share = (self.scrolled() / (whole - height)).clamp(0.0, 1.0);
            div()
                .absolute()
                .right(px(2.0))
                .top(px((height - length) * share))
                .w(px(4.0))
                .h(px(length))
                .rounded_full()
                .bg(faint.opacity(0.5))
        });
        let on_key = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let held = event.keystroke.modifiers;
            if count == 0 || held.modified() && held != Modifiers::shift() {
                return;
            }
            if event.keystroke.key == "enter" && !held.shift && chosen.is_some() {
                cx.stop_propagation();
                return on_ask(Asked::Open, window, cx);
            }
            let Some(to) = asked(&event.keystroke.key, chosen, count, page) else {
                return;
            };
            cx.stop_propagation();
            on_ask(Asked::Choose(to, How::held(held)), window, cx);
        };
        div()
            .id(self.id)
            .role(Role::List)
            .aria_label(self.label)
            .relative()
            .size_full()
            .on_key_down(on_key)
            .child(
                div().size_full().px(px(8.0)).child(
                    uniform_list("rows", count, with_ring)
                        .track_scroll(&self.scroll)
                        .size_full(),
                ),
            )
            .children(bar)
            .test_support()
            .track_focus(&self.focus)
            .into_any_element()
    }
}

/// The row a key asks for.
fn asked(key: &str, chosen: Option<usize>, count: usize, page: usize) -> Option<usize> {
    let last = count - 1;
    let by =
        |back: usize, on: usize| chosen.map_or(0, |at| (at.saturating_sub(back) + on).min(last));
    Some(match key {
        "up" => by(1, 0),
        "down" => by(0, 1),
        "pageup" => by(page, 0),
        "pagedown" => by(0, page),
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}
