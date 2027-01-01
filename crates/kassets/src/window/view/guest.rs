//! Another model beside the one that is worked on: a guest. It is looked at by the same camera, and
//! nothing that is done here changes it. It stays while other models are shown, until it is sent
//! away.
//!
//! Which model it is, and what it wears, is said by the window, which has the files: see [`Ask`].

use std::mem;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use gpui_design_system::color::mix;
use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::popover::Toggle;
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Align, Button, Curtain, CurtainChange, CutText, Icon, PointedList, PointedRow, Pointing,
    ProgressRing, Segmented, Type, fade, icon, look, palette,
};
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Div, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, Pixels, RenderImage, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, TestSupportExt, Window, black, div, px, white,
};
use kassets_core::changes::{Changes, Looks};
use kassets_render::{Company, Cut, Error};

use super::texturing::Trouble;
use super::{LATE, ModelView, moment};
use crate::output::shown;
use crate::window::bar::HEIGHT;
use crate::window::card::{As, Part};
use crate::window::exporting::ago;
use crate::window::said::{Model, sentence};
use crate::window::variants::{NOT_KEPT, Of, as_was};
use crate::window::zoned::{self, Wanted, Wish};

/// The key that compares, and stops.
const KEY: &str = "x";
/// The longest name of the guest in the bar.
const LONGEST: f32 = 220.0;

/// What is asked of who has the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The key: what it does depends on what is chosen in the library.
    Key,
    /// The list of the models to compare with is opened: its pictures are of use.
    List,
    With(Who),
    /// Nothing is compared any more.
    End,
}

impl EventEmitter<Ask> for ModelView {}

/// A model that may be a guest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub of: Of,
    /// Without what is tried on it.
    pub is_as_kept: bool,
    /// The model as it is seen, which is not read again.
    pub is_now: bool,
}

/// One of the list.
#[derive(Clone)]
pub struct Offer {
    pub who: Who,
    pub name: SharedString,
    pub line: Option<SharedString>,
    pub picture: Option<Arc<RenderImage>>,
}

/// The one that is compared.
#[derive(Clone)]
pub struct Guest {
    pub of: Of,
    /// Of its model.
    pub name: SharedString,
    /// What it wears: its variant, or that it is as written.
    pub wears: SharedString,
    pub changes: Arc<Changes>,
    /// None until it is read.
    read: Option<(Model, Arc<Looks>)>,
    /// When it was the model that is worked on, of which it holds what was seen: it follows nothing.
    since: Option<SystemTime>,
}

impl Guest {
    pub fn new(who: &Who, name: SharedString, wears: SharedString, changes: Changes) -> Self {
        Self {
            of: who.of.clone(),
            name,
            wears,
            changes: Arc::new(changes),
            read: None,
            since: None,
        }
    }

    fn id(&self) -> Option<u64> {
        self.read.as_ref().map(|(model, _)| model.id())
    }

    #[cfg(test)]
    pub fn model(&self) -> Option<&Model> {
        self.read.as_ref().map(|(model, _)| model)
    }

    fn size(&self) -> Option<Company> {
        let (model, _) = self.read.as_ref()?;
        let bounds = (*model.ready).as_ref().bounds?;
        Some(Company {
            size: bounds.size(),
            is_beside: false,
        })
    }

    /// Beside a model of this file.
    fn called(&self, beside: Option<&str>) -> SharedString {
        let Some(since) = self.since else {
            return named(&self.of, &self.name, &self.wears, beside);
        };
        let when = match ago(since, SystemTime::now()).as_str() {
            "now" => "just now".to_owned(),
            before => before.to_owned(),
        };
        let wears = format!("As it was {when}");
        match beside == Some(self.of.file.as_ref()) {
            true => wears.into(),
            false => format!("{} · {wears}", self.name).into(),
        }
    }
}

/// How the two are seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Beside,
    /// One over the other, cut by a line.
    Curtain,
}

const WAYS: [(Way, (&str, &str)); 2] = [
    (Way::Beside, ("beside", "Beside")),
    (Way::Curtain, ("curtain", "Curtain")),
];

pub struct Guesting {
    /// Whether there is a model to compare with.
    pub can_be: bool,
    /// The models it can be compared with, as the list that is open says them.
    pub offers: Vec<Offer>,
    /// The list that is open.
    listed: Option<&'static str>,
    /// The one that is in the picture.
    guest: Option<Guest>,
    /// The one that takes its place once the card has it.
    next: Option<Guest>,
    /// That one was chosen, and is said to be coming.
    is_late: bool,
    /// Until it is.
    timer: Option<Task<()>>,
    /// Its zones are put on it.
    putting: Option<zoned::Way>,
    /// It is on its way out.
    is_over: bool,
    /// What went wrong with the file of the guest, whose last model is still seen.
    trouble: Option<SharedString>,
    /// The list is to be opened, by the key.
    is_called: bool,
    /// They stay from one comparison to the next.
    way: Way,
    share: f32,
    /// How much of the comparison is there.
    there: Motion,
    /// From one over the other, 0, to one beside the other, 1.
    apart: Motion,
    /// Where the line of the curtain is.
    line: Motion,
    /// The width that the panel takes, in shares of the height of the picture.
    room: Motion,
}

impl Default for Guesting {
    fn default() -> Self {
        Self {
            can_be: false,
            offers: Vec::new(),
            listed: None,
            guest: None,
            next: None,
            is_late: false,
            timer: None,
            putting: None,
            is_over: false,
            trouble: None,
            is_called: false,
            way: Way::default(),
            share: 0.5,
            there: Motion::settled(0.0),
            apart: Motion::settled(1.0),
            line: Motion::settled(0.5),
            room: Motion::settled(0.0),
        }
    }
}

impl Guesting {
    /// The one that is compared, there or on its way.
    pub fn who(&self) -> Option<&Guest> {
        let there = self.guest.as_ref().filter(|_| !self.is_over);
        self.next.as_ref().or(there)
    }

    pub fn is_on(&self) -> bool {
        self.who().is_some()
    }

    /// Whether a guest has the view, or is about to, or is still leaving it.
    pub(super) fn is_there(&self) -> bool {
        self.guest.is_some() || self.is_on()
    }

    /// Whether the models it can be compared with are asked for.
    pub fn is_listed(&self) -> bool {
        self.listed.is_some()
    }

    /// The model that the card has to have.
    pub(super) fn wanted(&self) -> Option<u64> {
        let next = self.next.as_ref().and_then(Guest::id);
        next.or_else(|| self.guest.as_ref()?.id())
    }

    /// Nothing is left of it, at once. How it is seen stays.
    pub(super) fn leave(&mut self) {
        *self = Self {
            way: self.way,
            share: self.share,
            apart: Motion::settled(self.apart.target()),
            line: Motion::settled(self.share),
            ..Self::default()
        };
    }

    pub(super) fn is_moving(&self, now: Instant) -> bool {
        let mut all = [&self.there, &self.apart, &self.line, &self.room].into_iter();
        self.guest.is_some() && all.any(|motion| motion.is_running(now))
    }

    /// Whether the line is where the hand put it, and may be taken.
    fn is_held_out(&self, now: Instant) -> bool {
        let is_still = !self.there.is_running(now) && !self.apart.is_running(now);
        self.way == Way::Curtain && !self.is_over && self.guest.is_some() && is_still
    }

    /// Whether the guest in the picture is the model as it was, which follows no file.
    pub(super) fn is_frozen(&self) -> bool {
        let guest = self.guest.as_ref();
        guest.is_some_and(|guest| guest.since.is_some())
    }

    #[cfg(test)]
    pub fn guest(&self) -> Option<&Guest> {
        self.guest.as_ref()
    }

    #[cfg(test)]
    pub fn trouble(&self) -> Option<&SharedString> {
        self.trouble.as_ref()
    }
}

impl ModelView {
    /// Another one is compared from now on. It is there once it is [read](Self::guest_read), and the
    /// one before stays until then.
    pub fn expect_guest(&mut self, guest: Guest, cx: &mut Context<Self>) {
        self.guesting.trouble = None;
        self.guesting.next = Some(guest);
        self.guesting.putting = None;
        self.guesting.is_late = false;
        self.guesting.timer = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(LATE).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.guesting.is_late = true;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The model that is shown is compared with itself as it is now: what is seen of it is held, and
    /// sent again to the card, not read.
    pub fn freeze_guest(&mut self, cx: &mut Context<Self>) {
        let (Some(model), Some(of)) = (self.shown.clone(), self.trials.worn()) else {
            return;
        };
        let changes = self.trials.of(&of).cloned().unwrap_or_default();
        let guest = Guest {
            of,
            name: model.name.clone(),
            wears: SharedString::default(),
            changes: Arc::new(changes.clone()),
            read: None,
            since: Some(SystemTime::now()),
        };
        self.expect_guest(guest, cx);
        self.guest_read(model, Arc::new(changes), cx);
    }

    /// The guest was read, maybe once more. `changes` is what it wears now.
    pub fn guest_read(&mut self, model: Model, changes: Arc<Changes>, cx: &mut Context<Self>) {
        self.guesting.trouble = None;
        self.guesting.putting = None;
        let Some(guest) = self.guesting.who() else {
            return;
        };
        let there = guest.read.as_ref().map(|(there, _)| there.read_id());
        if there == Some(model.read_id()) && guest.changes == changes {
            return cx.notify();
        }
        let zones = Wanted::of(Some(&changes));
        if zones.is_empty() || model.read.is_none() {
            return self.guest_has_zones(model, changes, cx);
        }
        let is_wanted = Wish::default();
        let still = is_wanted.clone();
        let put = cx.background_spawn(async move {
            zoned::put(&model, zones, &Mutex::default(), &|| still.is_there())
        });
        let task = cx.spawn(async move |view, cx| {
            let model = put.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.guesting.putting = None;
                if let Some(model) = model {
                    view.guest_has_zones(model, changes, cx);
                }
            });
        });
        self.guesting.putting = Some(zoned::Way::new(is_wanted, task));
    }

    fn guest_has_zones(&mut self, model: Model, changes: Arc<Changes>, cx: &mut Context<Self>) {
        let Some(mut guest) = self.guesting.who().cloned() else {
            return;
        };
        let is_same = guest.id() == Some(model.id()) && guest.changes == changes;
        if !is_same {
            let looks = Arc::new(model.opened.places().looks(&changes));
            guest.changes = changes;
            guest.read = Some((model, looks));
            self.guesting.next = Some(guest);
            self.guest_is_there(cx);
            self.advance(cx);
        }
        cx.notify();
    }

    /// The guest cannot be read. Whether it is still seen, as it was.
    pub fn guest_refused(&mut self, why: SharedString, cx: &mut Context<Self>) -> bool {
        let next = self.guesting.next.as_ref();
        if self.guesting.is_over || self.guesting.guest.is_none() || next.is_some() {
            return false;
        }
        self.guesting.trouble = Some(why);
        cx.notify();
        true
    }

    /// Nothing is compared any more: the guest leaves.
    pub fn end_comparing(&mut self, cx: &mut Context<Self>) {
        if !self.guesting.is_on() {
            return;
        }
        let at = moment(cx);
        self.guesting.next = None;
        self.guesting.putting = None;
        self.guesting.trouble = None;
        self.guesting.is_over = true;
        (self.guesting.there).animate(0.0, PANEL, at.now, at.is_calm);
        cx.emit(Ask::End);
        cx.notify();
    }

    /// The list of what may be compared is opened.
    pub fn call_guests(&mut self, cx: &mut Context<Self>) {
        self.guesting.is_called = self.guesting.can_be;
        cx.notify();
    }

    /// This list is about to be there.
    fn list(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.guesting.listed = Some(id);
        cx.emit(Ask::List);
    }

    fn look_by(&mut self, way: Way, cx: &mut Context<Self>) {
        let at = moment(cx);
        self.guesting.way = way;
        let to = if way == Way::Beside { 1.0 } else { 0.0 };
        (self.guesting.apart).animate(to, PANEL, at.now, at.is_calm);
        cx.notify();
    }

    fn move_line(&mut self, change: CurtainChange, by_keys: bool, cx: &mut Context<Self>) {
        let (at, share) = (moment(cx), change.share());
        self.guesting.share = share;
        // As the kit moves its own.
        let is_led = matches!(change, CurtainChange::Changing(_)) && !by_keys;
        if is_led {
            self.guesting.line = Motion::settled(share);
        } else if self.guesting.line.target() != share {
            (self.guesting.line).animate(share, PANEL, at.now, at.is_calm);
        }
        cx.notify();
    }

    /// Whether the key was one of the comparison.
    pub(super) fn guest_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            KEY => cx.emit(Ask::Key),
            "escape" if self.guesting.is_on() => self.end_comparing(cx),
            _ => return false,
        }
        true
    }

    /// Sends the guest, once nothing else has to be.
    pub(super) fn send_guest(&mut self, cx: &mut Context<Self>) {
        let light = self.pose.light(moment(cx).now);
        let next = self.guesting.next.as_ref().filter(|it| it.read.is_some());
        let guest = next.or(self.guesting.guest.as_ref());
        let read = guest.and_then(|guest| guest.read.as_ref());
        if let Some((model, _)) = read
            && let Some(card) = &mut self.card
            && !card.has_guest(model.id())
        {
            let ready = (model.ready.clone(), As::Guest);
            card.send(ready, light, None, Vec::new(), cx);
        }
    }

    /// The one that was on its way is in the picture, if the card has it.
    pub(super) fn guest_is_there(&mut self, cx: &mut Context<Self>) {
        let id = self.guesting.next.as_ref().and_then(Guest::id);
        let has = |id| self.card.as_ref().is_some_and(|card| card.has_guest(id));
        if !id.is_some_and(has) {
            return;
        }
        let (at, guesting) = (moment(cx), &mut self.guesting);
        guesting.guest = guesting.next.take();
        guesting.is_late = false;
        guesting.timer = None;
        guesting.is_over = false;
        if guesting.there.target() != 1.0 {
            guesting.there.animate(1.0, PANEL, at.now, at.is_calm);
        }
        cx.notify();
    }

    /// Whether this was the guest, which the card could not take.
    pub(super) fn guest_not_sent(
        &mut self,
        id: u64,
        error: &Error,
        cx: &mut Context<Self>,
    ) -> bool {
        let next = self.guesting.next.iter();
        let mut all = next.chain(&self.guesting.guest);
        let Some(guest) = all.find(|guest| guest.id() == Some(id)).cloned() else {
            return false;
        };
        let light = self.pose.light(moment(cx).now);
        if let Some(card) = &mut self.card
            && matches!(error, Error::Memory(_))
            && let Some((model, _)) = &guest.read
        {
            let before = card.make_room_beside(self.shown.as_ref().map(Model::id));
            if !before.is_empty() {
                let ready = (model.ready.clone(), As::Guest);
                card.send(ready, light, None, before, cx);
                return true;
            }
        }
        cx.emit(Trouble {
            title: format!("{} is not compared", guest.name).into(),
            why: sentence(&shown(&error.to_string())).into(),
        });
        self.end_comparing(cx);
        true
    }

    /// Frees the guest once it is out of the picture.
    pub(super) fn settle_guest(&mut self, cx: &mut Context<Self>) {
        let now = moment(cx).now;
        let is_gone = self.guesting.is_over && !self.guesting.there.is_running(now);
        if is_gone && self.guesting.guest.take().is_some() && self.guesting.next.is_none() {
            if let Some(card) = &mut self.card {
                card.forget_guest(cx);
            }
            self.guesting.is_over = false;
        }
    }

    /// Says to the pose whom the model is with, and how much the panel leaves to the two.
    pub(super) fn seat_guest(&mut self, taken: f32, cx: &App) {
        let at = moment(cx);
        let guest = self.guesting.guest.as_ref();
        let guest = guest.filter(|_| !self.guesting.is_over && self.shown.is_some());
        let company = guest.and_then(Guest::size).map(|company| Company {
            is_beside: self.guesting.way == Way::Beside,
            ..company
        });
        match company.is_none() && self.is_beside_a_picture() {
            true => self.pose.sit_by_a_picture(at),
            false => self.pose.keep_company(company, at),
        }
        if guest.is_none() {
            self.guesting.room = Motion::settled(taken);
        } else if self.guesting.room.target() != taken {
            (self.guesting.room).animate(taken, PANEL, at.now, at.is_calm);
        }
    }

    /// How the picture is shared in this image. None when the model has all of it. What it is shared
    /// with may be a picture of reference.
    pub fn cut(&self) -> Option<Cut> {
        let (now, guesting) = (self.now, &self.guesting);
        let Some(guest) = &guesting.guest else {
            return self.reference_cut();
        };
        let id = guest.id()?;
        self.card.as_ref().filter(|card| card.has_guest(id))?;
        self.shown.as_ref()?;
        let there = guesting.there.value(now);
        if there <= 0.0 {
            return None;
        }
        let (apart, line) = (guesting.apart.value(now), guesting.line.value(now));
        let aspect = self.pose.aspect();
        let left = (aspect - guesting.room.value(now)).max(0.0);
        Some(Cut::new(aspect, left, line, apart, there))
    }

    /// What the guest has of the picture, which is slid by this much.
    pub(super) fn guest_part(&self, cut: Option<Cut>, across: f32) -> Option<Part> {
        let cut = cut?;
        Some(Part {
            id: self.guesting.guest.as_ref()?.id()?,
            from: cut.line,
            aside: across + cut.guest,
        })
    }

    pub(super) fn dress_guest(&mut self) {
        let guest = self.guesting.guest.as_ref();
        if let Some((_, looks)) = guest.and_then(|guest| guest.read.as_ref())
            && let Some(card) = &mut self.card
        {
            card.dress_guest(self.folder.as_ref(), looks);
        }
    }

    /// The box of the guest, where the model is.
    pub(super) fn guest_bounds(&self) -> Option<kassets_core::model::Bounds> {
        let company = self.guesting.guest.as_ref()?.size()?;
        Some(company.bounds(&self.pose.standing()))
    }

    /// The name of the model that is shown, beside that of the guest.
    fn host_called(&self, guest: &Guest) -> Option<SharedString> {
        let model = self.shown.as_ref()?;
        let worn = self.trials.worn()?;
        let is_unkept = self.trials.is_unkept(&worn);
        let variant = self.trials.variants.get(&worn);
        let wears = match (variant, is_unkept) {
            (Some(variant), true) => format!("{}, changed", shown(&variant.name)),
            (Some(variant), false) => shown(&variant.name),
            (None, true) => NOT_KEPT.to_owned(),
            (None, false) => as_was(&model.file).to_owned(),
        };
        let beside = Some(guest.of.file.as_ref());
        Some(named(&worn, &model.name, &wears.into(), beside))
    }

    /// The line and the names, over the picture.
    pub(super) fn guest_over(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = moment(cx).now;
        let is_held_out = self.guesting.is_held_out(now);
        let grip = fade("curtain-grip", is_held_out, HOVER, window, cx);
        self.now = now;
        let cut = self.cut()?;
        let guest = self.guesting.guest.as_ref()?;
        let host = self.host_called(guest)?;
        let name = guest.called(self.shown.as_ref().map(|shown| shown.file.as_ref()));
        let picture = self.hand.picture.size;
        let width = f32::from(picture.width);
        let room = self.guesting.room.value(now) * f32::from(picture.height);
        let colors = palette(cx);
        let tag = |id: &'static str, text: &SharedString| {
            div()
                .id(id)
                .min_w_0()
                .px(px(9.0))
                .py(px(3.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(colors.line)
                .bg(colors.card)
                .ui_text()
                .text_size(px(12.5))
                .text_color(colors.text)
                .child(CutText::new((id, 1_usize), text.clone()))
                .test_support()
        };
        let corner = || {
            let half = (width - room).max(0.0) / 2.0;
            let corner = div().absolute().bottom_0().w(px(half)).p(px(12.0));
            corner.flex().opacity(cut.there * (1.0 - grip))
        };
        // Not a colour of the theme: the background of the picture never changes.
        let line = div()
            .id("guest-line")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(width * cut.line - 1.5))
            .w(px(3.0))
            .flex()
            .justify_center()
            .bg(black().opacity(0.5))
            .child(div().h_full().w(px(1.0)).bg(white()))
            .test_support();
        let curtain = (is_held_out || grip > 0.0).then(|| {
            let view = cx.weak_entity();
            let curtain = Curtain::new("curtain", "Line between the two", self.guesting.share)
                .names(host.clone(), name.clone())
                .on_move(move |change, window, cx| {
                    let by_keys = window.last_input_was_keyboard();
                    // It is what is drawn: it is there.
                    let _ = view.update(cx, |view, cx| view.move_line(change, by_keys, cx));
                });
            div().size_full().opacity(grip).child(curtain)
        });
        let left = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right(px(room))
            .child(line)
            .child(corner().left_0().child(tag("host-name", &host)))
            .child(
                corner()
                    .right_0()
                    .justify_end()
                    .child(tag("guest-name", &name)),
            )
            .children(curtain);
        Some(left.into_any_element())
    }

    /// The button of the bar: what opens the list, and stops the comparison.
    pub(super) fn compare_button(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let is_on = self.guesting.is_on();
        let can_be = self.shown.is_some() && (is_on || self.guesting.can_be);
        let is_called = mem::take(&mut self.guesting.is_called) && can_be && !is_on;
        let view = cx.weak_entity();
        let list = self.guest_list("compare-with", cx, move |open, toggle, window, cx| {
            if is_called && !open {
                let (toggle, view) = (toggle.clone(), view.clone());
                window.defer(cx, move |window, cx| {
                    // The window may be closed.
                    let _ = view.update(cx, |view, cx| view.list("compare-with", cx));
                    toggle.call(window, cx);
                });
            }
            // The list gives its trigger a focus that the Tab key passes by.
            let focus = toggle.focus().clone().tab_stop(can_be);
            Button::choice("compare", "Compare", is_on)
                .icon_only(true)
                .leading(Icon::Lucide("columns-2"))
                .tooltip("Compare (X)")
                .tooltip_hidden(open)
                .expanded(open)
                .disabled(!can_be)
                .track_focus(&focus)
                .on_click(move |_, window, cx| {
                    let _ = view.update(cx, |view, cx| match is_on {
                        true => view.end_comparing(cx),
                        false => view.list("compare-with", cx),
                    });
                    if !is_on {
                        toggle.call(window, cx);
                    }
                })
                .into_any_element()
        });
        let list = list.align(Align::End);
        div().flex_none().child(list).into_any_element()
    }

    fn guest_list(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
        trigger: impl FnOnce(bool, Toggle, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> PointedList {
        let offers = &self.guesting.offers;
        let rows = offers.iter().map(|offer| {
            let Who {
                of,
                is_as_kept,
                is_now,
            } = &offer.who;
            let variant = of.variant.as_deref().unwrap_or_default();
            let kept = match (*is_as_kept, *is_now) {
                (_, true) => "now",
                (true, _) => "kept",
                _ => "",
            };
            let key = format!("{}#{variant}#{kept}", of.file);
            let row = PointedRow::new(key, offer.name.clone()).picture(offer.picture.clone());
            match &offer.line {
                Some(line) => row.line(line.clone()),
                None => row,
            }
        });
        let who: Vec<Who> = offers.iter().map(|offer| offer.who.clone()).collect();
        let (view, closed) = (cx.weak_entity(), cx.weak_entity());
        let is_listed = self.guesting.listed == Some(id);
        let trigger = move |open: bool, toggle: Toggle, window: &mut Window, cx: &mut App| {
            if is_listed && !open {
                window.defer(cx, move |_, cx| {
                    // The window may be closed.
                    let _ = closed.update(cx, |view, _| {
                        view.guesting.listed.take_if(|listed| *listed == id);
                    });
                });
            }
            trigger(open, toggle, window, cx)
        };
        PointedList::new(id, "Compare with", rows, trigger)
            .search("Compare with")
            .on_change(move |pointing, _, cx| {
                if let Pointing::Chosen(at) = pointing
                    && let Some(who) = who.get(at)
                {
                    // The list may outlive the window.
                    let _ = view.update(cx, |_, cx| cx.emit(Ask::With(who.clone())));
                }
            })
    }

    /// The line over the bar: how the two are seen, who the guest is, and how to send it away.
    pub(super) fn guest_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.guesting.guest.is_none() && !self.guesting.is_on() {
            return div().h(px(HEIGHT));
        }
        let colors = palette(cx);
        let way = WAYS.iter().position(|(way, _)| *way == self.guesting.way);
        let view = cx.weak_entity();
        let ways = Segmented::new(
            "compare-way",
            "How the two are seen",
            WAYS.map(|(_, words)| words),
            way.unwrap_or_default(),
        )
        .on_choose(move |at, _, cx| {
            // It is what is drawn: it is there.
            let _ = view.update(cx, |view, cx| view.look_by(WAYS[at].0, cx));
        });
        let is_on = self.guesting.is_on();
        let who = self.guesting.who().or(self.guesting.guest.as_ref());
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        let name = who.map(|guest| guest.called(file.as_deref()));
        let name = name.unwrap_or_default();
        let is_coming = is_on && self.guesting.next.is_some();
        let coming = fade("guest-coming", is_coming, HOVER, window, cx);
        let is_late = is_coming && self.guesting.is_late;
        let late = fade("guest-late", is_late, HOVER, window, cx);
        let ring = (late > 0.0).then(|| {
            let ring = ProgressRing::unknown("guest-ring").label(format!("Opening {name}"));
            div().flex_none().opacity(late).child(ring)
        });
        let view = cx.weak_entity();
        let list = self.guest_list("guest-list", cx, move |open, toggle, window, cx| {
            let has_keys = toggle.focus().is_focused(window) && window.last_input_was_keyboard();
            let lit = fade("guest-lit", open || has_keys, HOVER, window, cx);
            let (colors, sizes) = (palette(cx), look().sizes);
            let line = mix(colors.field_line, colors.focus_line, lit);
            // The list gives its trigger a focus that the Tab key passes by.
            let focus = toggle.focus().clone().tab_stop(true);
            div()
                .id("guest-pill")
                .role(Role::Button)
                .aria_label(format!("Compared with {name}"))
                .aria_expanded(open)
                .max_w(px(LONGEST))
                .h(sizes.pill)
                .px(sizes.pill_padding)
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded(radius::PILL)
                .border_1()
                .border_color(line)
                .bg(colors.field)
                .ui_text()
                .text_size(px(11.5))
                .text_color(colors.text)
                .cursor_pointer()
                .child(
                    div()
                        .min_w_0()
                        .opacity(1.0 - 0.5 * coming)
                        .child(CutText::new("guest-pill-name", name)),
                )
                .child(icon(Icon::Chevron).size(px(10.0)).text_color(colors.mute))
                .on_click(move |_, window, cx| {
                    let _ = view.update(cx, |view, cx| view.list("guest-list", cx));
                    toggle.call(window, cx);
                })
                // After `test_support`, which tells a test only of a focus given from there on.
                .test_support()
                .track_focus(&focus)
                .into_any_element()
        });
        let trouble = self.guesting.trouble.clone().map(|trouble| {
            div()
                .id("guest-trouble")
                .min_w_0()
                .text_color(colors.wait)
                .child(CutText::new("guest-trouble-said", trouble))
                .test_support()
        });
        let end = Button::icon("compare-end", Icon::Close, "Stop comparing (X)")
            .on_click(cx.listener(|view, _, _, cx| view.end_comparing(cx)));
        div()
            .h(px(HEIGHT))
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(10.0))
            .border_b_1()
            .border_color(colors.line)
            .ui_text()
            .text_size(px(12.5))
            .text_color(colors.mute)
            .child(div().flex_none().child(ways))
            .child(div().flex_none().child("with"))
            .child(div().min_w_0().child(list))
            .children(ring)
            .children(trouble)
            .child(div().flex_1())
            .child(end)
    }

    /// Whether a point of the window is on the side of the guest.
    pub(super) fn is_on_guest(&self, x: Pixels, bounds: Bounds<Pixels>) -> bool {
        let share = (x - bounds.left()) / bounds.size.width.max(px(1.0));
        self.cut().is_some_and(|cut| share >= cut.line)
    }
}

/// Two of the same model are told apart by what they wear, and others by their names first.
fn named(of: &Of, name: &SharedString, wears: &SharedString, beside: Option<&str>) -> SharedString {
    match (beside == Some(of.file.as_ref()), &of.variant) {
        (true, _) => wears.clone(),
        (false, Some(_)) => format!("{name} · {wears}").into(),
        (false, None) => name.clone(),
    }
}
