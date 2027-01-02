//! The movements that a script declares, under `Animations` in the panel of the whole model: each is
//! played from its start to its end in its time, played again and again, stopped, or gone along by
//! hand, on the places that were noted and without the script. A hand on the setting of a movement
//! shows its moments the same way, between its ends. All of it is looked at and never kept: only the
//! scene on the card moves, and nothing that reads the trials sees it. See `docs/movements.md`.

use std::collections::HashMap;
use std::mem;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use gpui_design_system::motion::{PANEL, until_tick};
use gpui_design_system::{Button, Icon, NumberChange, ProgressRing, Slider, fade, palette, space};
use gpui_kit::{
    AnyElement, Context, Div, ElementId, EventEmitter, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    TestSupportExt, Window, div, px,
};
use kassets_core::Finding;
use kassets_core::changes::Choices;
use kassets_core::motions::{Motion, Noted};
use kassets_render::{Noting, Wanted};
use kassets_script::Given;

use super::ModelView;
use super::sections::{self, Drawn, Section};
use crate::tries;
use crate::window::card::Posed;
use crate::window::said;
use crate::window::settings::{LINE, title};

/// At both ends of a line, as for the settings.
const SIDE: f32 = 14.0;

/// The movements of the model that is shown are to be noted now: one was asked to be played.
pub struct NoteMotions;

impl EventEmitter<NoteMotions> for ModelView {}

/// Another setting has the keyboard or the pointer: its movement goes before the others.
pub struct WantMotions;

impl EventEmitter<WantMotions> for ModelView {}

#[derive(Default)]
pub struct Motions {
    /// The one that was played last, or whose line was chosen: it has its slider. By its name.
    chosen: Option<String>,
    /// Where it is, when the model is not at rest.
    goes: Option<Goes>,
    /// It is played from its start again after each end.
    is_again: bool,
    /// The ticks while one is played, and whether they still come: they stop where nothing is
    /// drawn, and come again with the next image.
    ticker: Option<Task<()>>,
    is_ticking: bool,
    /// Drawn since the last tick.
    is_drawn: bool,
    /// The last moment that a hand on a setting showed, and of which model: it stays until the
    /// model of the value that was let go is there.
    by_hand: Option<(u64, Arc<Noted>, f32)>,
    /// What became of each movement at the last look: a change is drawn.
    seen: Vec<u8>,
    /// What `ka validate` says of each once it is noted, by its name, with the noting it is of. It is found away
    /// from the window, as it may walk the project, once for each noting.
    judged: HashMap<String, (Arc<Noted>, Arc<[Finding]>)>,
    judging: HashMap<String, (Arc<Noted>, Task<()>)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goes {
    /// Played since then, or from when it is noted.
    Played(Option<Instant>),
    /// Still, so many seconds from its start.
    At(f32),
}

/// Whether a value of its setting is between the ends of a movement.
fn is_within(motion: &Motion, value: f64) -> bool {
    motion.from.min(motion.to) <= value && value <= motion.from.max(motion.to)
}

/// A length in seconds, as the panel writes it.
fn written(seconds: f64) -> String {
    format!("{seconds:.1} s")
}

impl ModelView {
    /// The movements that the script of the model declares, in its order.
    fn motions(&self) -> &[Motion] {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        read.map_or(&[], |read| read.script.motions.as_slice())
    }

    /// What became of a movement of the model that is shown.
    pub fn noting(&self, motion: &str) -> Option<Noting> {
        self.shown.as_ref()?.read.as_ref()?.noting(motion)
    }

    fn noted(&self, motion: &str) -> Option<Arc<Noted>> {
        match self.noting(motion)? {
            Noting::Noted(noted) => Some(noted),
            _ => None,
        }
    }

    /// The movement that is played, or still on one of its moments, by its name: the model is not at
    /// rest.
    pub fn moved_by(&self) -> Option<&str> {
        self.motions.goes.and(self.motions.chosen.as_deref())
    }

    /// The movement whose moment the model stays on, and how many seconds from its start. None while one
    /// plays, and at rest.
    pub(super) fn resting_moment(&self) -> Option<(&str, f32)> {
        match self.motions.goes? {
            Goes::At(seconds) => Some((self.motions.chosen.as_deref()?, seconds)),
            Goes::Played(_) => None,
        }
    }

    /// Whether a movement is played now, and not still: its light is that of a hand.
    pub(super) fn is_motion_played(&self) -> bool {
        matches!(self.motions.goes, Some(Goes::Played(Some(_))))
    }

    /// The moment that the scene shows for this image, by a movement or by a hand on its setting.
    /// None at rest.
    pub(super) fn moment_now(&mut self) -> Option<(Arc<Noted>, f32)> {
        if let Some(goes) = self.motions.goes {
            if self.breaking.is_seen(self.now) {
                // Pieces that are apart come together first, on the model at rest.
                return None;
            }
            let noted = self.noted(self.motions.chosen.as_deref()?)?;
            let seconds = match goes {
                Goes::Played(since) => self.played_for(since?, noted.seconds()),
                Goes::At(seconds) => seconds,
            };
            return Some((noted, seconds));
        }
        let id = self.shown.as_ref()?.id();
        if let Some((noted, seconds)) = self.under_hand() {
            self.motions.by_hand = Some((id, noted.clone(), seconds));
            return Some((noted, seconds));
        }
        // Let go: the moment stays while the model of the value is on its way.
        let is_coming =
            (self.shown.as_ref()).is_some_and(|shown| shown.settings.with != self.with());
        let held = (self.motions.by_hand.take()).filter(|(of, ..)| *of == id && is_coming)?;
        let moment = (held.1.clone(), held.2);
        self.motions.by_hand = Some(held);
        Some(moment)
    }

    /// Whether the moment that is shown is that of a hand, which may have let it go: the model of its value
    /// is on its way then, and the exact light of this one would be for nothing.
    pub(super) fn is_moment_held(&self) -> bool {
        self.motions.goes.is_none() && self.motions.by_hand.is_some()
    }

    /// The moment that a hand let go stays no longer: the model of its value is not coming.
    pub(super) fn forget_held_moment(&mut self) {
        self.motions.by_hand = None;
    }

    /// The scene on the card shows the moment of this image, before anything reads where its parts
    /// are. Once per image changes nothing.
    pub(super) fn pose_card(&mut self) {
        // A movement was noted with the pieces where the script puts them: it comes over a hand.
        let posed = match self.moment_now() {
            Some((noted, seconds)) => Some(Posed::Moment(noted, seconds)),
            None => {
                let seen = self.seen_met();
                seen.or_else(|| self.placed_now()).map(Posed::ByHand)
            }
        };
        let (Some(model), Some(card)) = (&self.shown, &mut self.card) else {
            return;
        };
        let id = model.id();
        if !card.has(id) {
            return;
        }
        let script = Path::new(&*model.file).file_name();
        let script = script.map(|name| name.to_string_lossy().into_owned());
        card.pose(id, posed, &script.unwrap_or_default());
    }

    /// How far a movement played since then is, evenly, as in an export.
    fn played_for(&self, since: Instant, length: f32) -> f32 {
        let gone = self.now.saturating_duration_since(since).as_secs_f32();
        match self.motions.is_again && length > 0.0 {
            true => gone % length,
            false => gone.min(length),
        }
    }

    /// The setting that a hand is on, or that is played over its range.
    fn setting_under_hand(&self) -> Option<&str> {
        self.played().or_else(|| self.trials.chosen_setting())
    }

    /// The first movement along a setting whose ends hold its value, and that value.
    fn motion_along(&self, setting: &str) -> Option<(&Motion, f64)> {
        let value = self.number_of(setting)?;
        let mut motions = self.motions().iter();
        let motion = motions.find(|it| it.setting == setting && is_within(it, value))?;
        Some((motion, value))
    }

    /// The movements to note before the others: that of the setting that is held, or the one that is
    /// played, then those of the settings that have the keyboard and the pointer.
    pub fn wanted_motions(&self) -> Wanted {
        let of = |setting: &str| Some(self.motion_along(setting)?.0.name.clone());
        if let Some(held) = self.setting_under_hand().and_then(of) {
            return Wanted {
                first: vec![held],
                is_held: true,
            };
        }
        let is_played = matches!(self.motions.goes, Some(Goes::Played(_)));
        let played = self.motions.chosen.clone().filter(|_| is_played);
        let near = [&self.deciding.keyed, &self.deciding.pointed];
        let near = near.into_iter().flatten().filter_map(|name| of(name));
        Wanted {
            first: played.into_iter().chain(near).collect(),
            is_held: false,
        }
    }

    /// The moment of the value under a hand, when the movement along its setting is noted. None when
    /// the script is to follow the hand.
    fn under_hand(&self) -> Option<(Arc<Noted>, f32)> {
        let (motion, value) = self.motion_along(self.setting_under_hand()?)?;
        let noted = self.noted(&motion.name)?;
        let share = (value - motion.from) / (motion.to - motion.from);
        Some((noted.clone(), share as f32 * noted.seconds()))
    }

    /// The value of a setting that is a number, as it is seen.
    fn number_of(&self, name: &str) -> Option<f64> {
        let said = match self.played_value(name) {
            Some(value) => Some(value.clone()),
            None => self.trials.choices().get(name).cloned(),
        };
        let written = || {
            let chosen = &self.shown.as_ref()?.settings.chosen;
            let chosen = chosen.iter().find(|it| it.setting.name == name)?;
            Some(chosen.value.clone())
        };
        match said.or_else(written)? {
            Given::Number(number) => Some(number),
            _ => None,
        }
    }

    /// What is tried, but for a setting under a hand whose moment is shown: it is as the model has
    /// it, and the script runs once the hand is off.
    pub(super) fn posed_over(&self, mut kept: Choices) -> Choices {
        let (Some(shown), Some(name)) = (&self.shown, self.setting_under_hand()) else {
            return kept;
        };
        if self.under_hand().is_none() {
            return kept;
        }
        let order = shown.settings.chosen.iter();
        let order: Vec<&str> = order.map(|it| it.setting.name.as_str()).collect();
        kept.put(name, shown.settings.with.kept.get(name).cloned(), &order);
        kept
    }

    /// The value that the setting of the movement that moves goes by, for its control.
    pub(super) fn moved_value(&self, setting: &str) -> Option<Given> {
        let name = self.moved_by()?;
        let motion = self.motions().iter().find(|motion| motion.name == name)?;
        if motion.setting != setting {
            return None;
        }
        let noted = self.noted(name)?;
        let seconds = match self.motions.goes? {
            Goes::Played(since) => self.played_for(since?, noted.seconds()),
            Goes::At(seconds) => seconds,
        };
        let share = f64::from(seconds / noted.seconds().max(f32::EPSILON));
        Some(Given::Number(motion.value_at(share)))
    }

    /// Its button, its key, or the one that plays it again and again: it plays from its start, or
    /// it stops. As long as it is not noted, it waits, and it is noted at once.
    fn play_motion(&mut self, name: &str, is_again: bool, cx: &mut Context<Self>) {
        let is_it = self.moved_by() == Some(name);
        let is_played = matches!(self.motions.goes, Some(Goes::Played(_)));
        let is_same = !is_again || (is_played && self.motions.is_again);
        if is_it && is_same {
            return self.stop_motion(cx);
        }
        self.stop_playing(cx);
        self.let_go_of_pieces(cx);
        self.motions.chosen = Some(name.to_owned());
        self.motions.is_again = is_again;
        let now = cx.background_executor().now();
        // Pieces that are apart come together first.
        let since = self.noted(name).map(|_| now);
        let since = since.filter(|now| !self.breaking.is_seen(*now));
        self.motions.goes = Some(Goes::Played(since));
        if self.noting(name) == Some(Noting::Waits) {
            cx.emit(NoteMotions);
        }
        self.motions.is_drawn = true;
        // Its slider and its loop come under its line, which may be at the foot of the panel.
        // self.sections.bring_line(&format!("motion-{name}-time"));
        self.tick_motion(cx);
        cx.notify();
    }

    /// The model is at rest again, without its script.
    pub fn stop_motion(&mut self, cx: &mut Context<Self>) {
        if self.motions.goes.take().is_some() {
            self.motions.ticker = None;
            self.motions.is_ticking = false;
            cx.notify();
        }
    }

    /// Another model is shown: nothing of its movements is chosen.
    pub(super) fn leave_motions(&mut self, cx: &mut Context<Self>) {
        self.stop_motion(cx);
        self.motions.chosen = None;
        self.motions.is_again = false;
        self.motions.by_hand = None;
        self.motions.judged.clear();
        self.motions.judging.clear();
    }

    /// Its slider: it stays on the moment where the hand leaves it.
    fn go_along(&mut self, name: &str, seconds: f32, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        self.let_go_of_pieces(cx);
        self.motions.chosen = Some(name.to_owned());
        self.motions.goes = Some(Goes::At(seconds));
        self.motions.ticker = None;
        self.motions.is_ticking = false;
        cx.notify();
    }

    /// A click on its line: its slider is under it.
    fn choose_motion(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.motions.chosen.as_deref() == Some(name) {
            return;
        }
        self.stop_motion(cx);
        self.motions.chosen = Some(name.to_owned());
        cx.notify();
    }

    /// Whether what became of the movements changed since the last look: their lines are drawn
    /// again, and one that waited may be played.
    pub(super) fn has_noted(&mut self) -> bool {
        let kind = |noting: Option<Noting>| match noting {
            None => 0,
            Some(Noting::Waits) => 1,
            Some(Noting::Coming) => 2,
            Some(Noting::Noted(_)) => 3,
            Some(Noting::Refused(_)) => 4,
        };
        let names = self.motions().iter().map(|motion| motion.name.clone());
        let names: Vec<String> = names.collect();
        let now: Vec<u8> = names.iter().map(|name| kind(self.noting(name))).collect();
        now != mem::replace(&mut self.motions.seen, now.clone())
    }

    /// At each image: the ticks go on, or come again.
    pub(super) fn settle_motions(&mut self, cx: &mut Context<Self>) {
        self.motions.is_drawn = true;
        if matches!(self.motions.goes, Some(Goes::Played(_))) && !self.motions.is_ticking {
            self.tick_motion(cx);
        }
        self.judge_motions(cx);
    }

    /// What is said of a movement of the model that is shown, once it is noted, in the words of `ka validate`.
    pub(super) fn said_of_motion(&self, name: &str) -> &[Finding] {
        let Some(noted) = self.noted(name) else {
            return &[];
        };
        match self.motions.judged.get(name) {
            Some((of, said)) if Arc::ptr_eq(of, &noted) => &said[..],
            _ => &[],
        }
    }

    /// The same of all of them, for `things to know`.
    pub(super) fn said_of_motions(&self) -> Vec<Finding> {
        let said = self.motions().iter();
        let said = said.flat_map(|motion| self.said_of_motion(&motion.name));
        said.cloned().collect()
    }

    /// Whether what is said of a movement, once it is noted, is known.
    #[cfg(test)]
    pub fn is_motion_judged(&self, name: &str) -> bool {
        let (noted, judged) = (self.noted(name), self.motions.judged.get(name));
        noted
            .zip(judged)
            .is_some_and(|(noted, (of, _))| Arc::ptr_eq(&noted, of))
    }

    /// Judges each movement that is noted and is not judged yet, with what the noting gave: nothing runs again.
    fn judge_motions(&mut self, cx: &mut Context<Self>) {
        let read = self.shown.as_ref().and_then(|shown| shown.read.clone());
        let (Some(read), Some(folder)) = (read, self.folder.clone()) else {
            return;
        };
        for motion in &read.script.motions {
            let Some(Noting::Noted(noted)) = read.noting(&motion.name) else {
                continue;
            };
            let judged = self.motions.judged.get(&motion.name);
            let judging = self.motions.judging.get(&motion.name);
            let is_of = |of: &Arc<Noted>| Arc::ptr_eq(of, &noted);
            if judged.is_some_and(|(of, _)| is_of(of)) || judging.is_some_and(|(of, _)| is_of(of)) {
                continue;
            }
            let (model, made_of) = (read.model.clone(), read.script.made_of.clone());
            let (asked, of, folder) = (motion.clone(), noted.clone(), folder.clone());
            let found = cx
                .background_executor()
                .spawn(async move { tries::of_noted(&asked, (&*model, &*made_of), &folder, &of) });
            let (name, of) = (motion.name.clone(), noted.clone());
            let task = cx.spawn(async move |view, cx| {
                let said: Arc<[Finding]> = found.await.into();
                // The view may be closed.
                let _ = view.update(cx, |view, cx| {
                    let judging = view.motions.judging.get(&name);
                    if !judging.is_some_and(|(it, _)| Arc::ptr_eq(it, &of)) {
                        return;
                    }
                    view.motions.judging.remove(&name);
                    view.motions.judged.insert(name, (of, said));
                    // `things to know` counts it too.
                    view.know(true, cx);
                    cx.notify();
                });
            });
            self.motions
                .judging
                .insert(motion.name.clone(), (noted, task));
        }
    }

    fn tick_motion(&mut self, cx: &mut Context<Self>) {
        self.motions.is_ticking = true;
        self.motions.ticker = Some(cx.spawn(async move |view, cx| {
            loop {
                let executor = cx.background_executor().clone();
                executor.timer(until_tick(executor.now(), 1)).await;
                let goes_on = view.update(cx, Self::step_motion);
                // The view may be closed.
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// The image of now, if the window is drawn. Whether the ticks go on: not while it waits to be
    /// noted, which wakes the window.
    fn step_motion(&mut self, cx: &mut Context<Self>) -> bool {
        let is_drawn = mem::take(&mut self.motions.is_drawn);
        let Some(Goes::Played(since)) = self.motions.goes.filter(|_| is_drawn) else {
            self.motions.is_ticking = false;
            return false;
        };
        let name = self.motions.chosen.clone().unwrap_or_default();
        let now = cx.background_executor().now();
        match (self.noting(&name), since) {
            (Some(Noting::Noted(_)), None) => {
                if !self.breaking.is_seen(now) {
                    self.motions.goes = Some(Goes::Played(Some(now)));
                }
            }
            (Some(Noting::Noted(noted)), Some(since)) => {
                let gone = now.saturating_duration_since(since).as_secs_f32();
                if !self.motions.is_again && gone >= noted.seconds() {
                    // It stays on its last moment.
                    self.motions.goes = Some(Goes::At(noted.seconds()));
                }
            }
            (Some(Noting::Waits | Noting::Coming), _) => {
                self.motions.is_ticking = false;
                return false;
            }
            (Some(Noting::Refused(_)) | None, _) => self.motions.goes = None,
        }
        cx.notify();
        true
    }

    /// `Animations`, after the settings, for a script that declares movements.
    pub(super) fn motions_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let motions = self.motions().to_vec();
        if motions.is_empty() {
            return None;
        }
        let rows = motions
            .iter()
            .map(|motion| self.motion_row(motion, window, cx));
        let rows: Vec<AnyElement> = rows.collect();
        let body = div().flex().flex_col().py(px(4.0)).children(rows);
        Some(Drawn {
            section: Section::Animations,
            note: None,
            label: None,
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Animations, cx),
            body: body.into_any_element(),
        })
    }

    /// Its line, with what was wrong under it, and its slider when it is chosen.
    fn motion_row(
        &mut self,
        motion: &Motion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = motion.name.clone();
        let id = |part: &str| ElementId::Name(format!("motion-{name}{part}").into());
        let words = title(&name);
        let noting = self.noting(&name);
        let is_chosen = self.motions.chosen.as_deref() == Some(name.as_str());
        let is_out = self.moved_by() == Some(name.as_str());
        let colors = palette(cx);
        let refused = match &noting {
            Some(Noting::Refused(why)) => Some(why.clone()),
            _ => None,
        };
        let is_waiting = matches!(noting, Some(Noting::Waits | Noting::Coming));
        let button = refused.is_none().then(|| {
            let (glyph, what) = match is_out {
                true => (Icon::Stopped, format!("Stop {words} (Space)")),
                false => (Icon::Play, format!("Play {words} (Space)")),
            };
            let by = name.clone();
            let button = Button::icon(id("-play"), glyph, what)
                .on_click(cx.listener(move |view, _, _, cx| view.play_motion(&by, false, cx)));
            // What is on its way, while it waits to be played.
            match is_out && is_waiting {
                true => button.ring(ProgressRing::unknown(id("-noting"))),
                false => button,
            }
        });
        let length = match &refused {
            Some(_) => "Refused".to_owned(),
            None => written(motion.seconds),
        };
        let ink = match refused.is_some() {
            true => colors.fail,
            false => colors.text,
        };
        let label = SharedString::from(format!("{words}, {length}"));
        let (chosen_by, played_by) = (name.clone(), name.clone());
        let line = div()
            .id(id("-line"))
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .items_center()
            .gap(space::SM)
            .h(px(LINE))
            .px(px(SIDE))
            .on_click(cx.listener(move |view, _, _, cx| view.choose_motion(&chosen_by, cx)))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
                let pressed = &event.keystroke;
                if pressed.key == "space" && !pressed.modifiers.modified() {
                    view.play_motion(&played_by, false, cx);
                    cx.stop_propagation();
                }
            }))
            .children(button)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(12.5))
                    .text_color(ink)
                    .child(words.clone()),
            )
            .child(
                div()
                    .id(id("-length"))
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(if refused.is_some() {
                        colors.fail
                    } else {
                        colors.mute
                    })
                    .child(length)
                    .test_support(),
            );
        // Space on it plays it: it is brought into sight first, as the keyboard goes to it.
        let line = sections::keyed(line, &format!("motion-{name}-line"), window, cx).test_support();
        let why = refused.as_ref().map(|why| {
            div()
                .id(id("-why"))
                .px(px(SIDE))
                .pb(px(6.0))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.fail)
                .child(said::sentence(why))
                .test_support()
        });
        let said = self.said_of_motion(&name).iter().enumerate();
        let said = said.map(|(at, finding)| {
            let words = said::sentence(&finding.what);
            div()
                .id(id(format!("-said-{at}").as_str()))
                .aria_label(words.clone())
                .px(px(SIDE))
                .pb(px(6.0))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.wait)
                .child(words)
                .test_support()
        });
        let said: Vec<_> = said.collect();
        let there = fade(
            id("-time-there"),
            is_chosen && refused.is_none(),
            PANEL,
            window,
            cx,
        );
        let time = (there > 0.0).then(|| {
            let time = self.motion_time(motion, &words, there, cx);
            sections::holds(&format!("motion-{name}-time"), time, window, cx)
        });
        // The line and what comes under it: the slider of its time is out of sight when the line is at the foot, and
        // is not drawn there, so that it is the whole that says where it comes.
        let measure = time
            .is_some()
            .then(|| self.sections.measuring(&format!("motion-{name}-time")))
            .flatten();
        div()
            .relative()
            .flex()
            .flex_col()
            .child(line)
            .children(why)
            .children(said)
            .children(time)
            .children(measure)
            .into_any_element()
    }

    /// The slider over the time of a movement, and the button that plays it again and again.
    fn motion_time(
        &self,
        motion: &Motion,
        words: &SharedString,
        there: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = motion.name.clone();
        let noted = self.noted(&name);
        let length = noted
            .as_ref()
            .map_or(motion.seconds as f32, |noted| noted.seconds());
        let is_it = self.moved_by() == Some(name.as_str());
        let seconds = match self.motions.goes.filter(|_| is_it) {
            Some(Goes::Played(Some(since))) => self.played_for(since, length),
            Some(Goes::At(seconds)) => seconds,
            _ => 0.0,
        };
        let is_again = is_it && self.motions.is_again && self.is_motion_played();
        let view = cx.weak_entity();
        let along = name.clone();
        let slider = Slider::new(
            SharedString::from(format!("motion-{name}-time")),
            format!("Time of {words}"),
            f64::from(seconds),
            0.0..=f64::from(length),
        )
        .step((f64::from(length) / 100.0).max(0.01))
        .written(written, |typed| {
            let typed = typed.trim().trim_end_matches('s').trim();
            typed.parse().ok()
        })
        .disabled(noted.is_none())
        .driven(is_it)
        .on_change(move |change: NumberChange, _, cx| {
            let seconds = change.value() as f32;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.go_along(&along, seconds, cx));
        });
        let again_by = name.clone();
        let again = Button::icon(
            SharedString::from(format!("motion-{name}-again")),
            Icon::Lucide("repeat"),
            format!("Play {words} again and again"),
        )
        .chosen(is_again)
        .on_click(cx.listener(move |view, _, _, cx| view.play_motion(&again_by, true, cx)));
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .h(px(LINE))
            .px(px(SIDE))
            .opacity(there)
            .child(div().flex_1().min_w_0().child(slider))
            .child(again)
    }
}
