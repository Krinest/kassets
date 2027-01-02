//! One more piece, `Put down`: a model of the folder is chosen in a list, follows the pointer on what looks up,
//! and a click puts it down. The arrows move it too, and Enter puts it down where it is.
//!
//! Only a run of the script makes a piece. It runs once, as soon as the model is chosen, with a text of the
//! places that no draft has: what follows the pointer is then a piece as any other, that is taken without a
//! button, and the click only says where it is. Until then the model that is shown has it, and hides it.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_design_system::motion::PANEL;
use gpui_design_system::popover::Toggle;
use gpui_design_system::{Button, Icon, PointedList, PointedRow, Pointing, fade};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, Div, EventEmitter, IntoElement, Keystroke, ParentElement, Pixels,
    Point, SharedString, Styled, Window, div, px,
};
use kassets_core::FindingKind;
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::by_hand::writing::{Gesture, free_key, from_folder, to_millimetre, written_all};
use kassets_core::by_hand::{Piece, read};
use kassets_core::changes::Choices;
use kassets_core::made_of::ModelKind;

use super::super::ModelView;
use super::Asked;
use super::beside::bounds_of;
use super::hand::COMING;
use crate::window::view::Offer;

/// The widest that the button is in the bar, while it comes.
const WIDTH: f32 = 120.0;

/// The list of the bar, and that of the panel.
const IN_BAR: &str = "put-down";
const IN_PANEL: &str = "put-down-here";

/// What is asked of who has the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutDown {
    /// The list of the models is opened: its pictures are of use.
    List,
    /// The one of this file, from the opened folder, is to be read.
    Model(SharedString),
    /// It is not wanted any more.
    End,
}

impl EventEmitter<PutDown> for ModelView {}

/// A model that was read, and that can go in the one that is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Its real path.
    pub path: PathBuf,
    /// How high its lowest point is over its pivot, in metres: under it, that is less than 0.
    pub low: f32,
}

/// The one that is put down, from the list to the click.
pub struct New {
    name: SharedString,
    /// Where the arrows left it, as the text says it.
    pushed: Option<[f64; 3]>,
    /// None while its model is read.
    made: Option<Made>,
}

/// What the script runs with for it to be there.
#[derive(Clone)]
struct Made {
    key: String,
    /// As the text says it, but for its place.
    gesture: Gesture,
    text: Arc<str>,
    /// The script asked for no places until then.
    is_first: bool,
}

/// The models that can be put down, as the list that is open says them.
#[derive(Default)]
pub struct Offered {
    pub offers: Vec<Offer>,
    listed: Option<&'static str>,
}

impl New {
    /// Whether the script has to run with it, or did.
    pub(super) fn is_made(&self) -> bool {
        self.made.is_some()
    }

    pub(super) fn leave_at(&mut self, at: [f64; 3]) {
        self.pushed = Some(at);
    }
}

impl ModelView {
    /// Whether the models that can be put down are asked for.
    pub fn is_putting_listed(&self) -> bool {
        self.by_hand.offered.listed.is_some()
    }

    /// Whether a key is typed in the list of `Put down`, which is for nothing else while it is open: a
    /// short list has no field to take it.
    pub(in crate::window::view) fn is_typed_in_put_list(&self, pressed: &Keystroke) -> bool {
        let held = pressed.modifiers;
        let is_plain = !(held.control || held.alt || held.platform || held.function);
        self.is_putting_listed() && is_plain && pressed.key.chars().count() == 1
    }

    /// The list of `Put down` is not drawn any more, as the mode or the panel goes: it is closed, which its
    /// trigger, not drawn either, cannot say.
    pub(in crate::window::view) fn forget_put_list(&mut self) {
        self.by_hand.offered.listed = None;
    }

    pub fn offer_to_put(&mut self, offers: Vec<Offer>) {
        self.by_hand.offered.offers = offers;
    }

    /// The files that the list offers.
    #[cfg(test)]
    pub fn offered_to_put(&self) -> Vec<SharedString> {
        let offers = self.by_hand.offered.offers.iter();
        offers.map(|offer| offer.who.of.file.clone()).collect()
    }

    /// The files that the list offers, each with whether its picture is there.
    #[cfg(test)]
    pub fn offered_pictures(&self) -> Vec<(SharedString, bool)> {
        let offers = self.by_hand.offered.offers.iter();
        let offers = offers.map(|offer| (offer.who.of.file.clone(), offer.picture.is_some()));
        offers.collect()
    }

    /// Whether one more piece can be in the model that is shown, or why not.
    pub(super) fn can_add(&self) -> Result<(), String> {
        let script = self.script_name();
        if self.is_stale() {
            return Err(self.why_stale());
        }
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let read = read.ok_or(COMING)?;
        if read.script.kind == Some(ModelKind::Asset) {
            return Err(format!(
                "{script} says it is an asset, which places nothing"
            ));
        }
        if read.script.by_hand.is_some() {
            return Ok(());
        }
        // The script asks for no places yet: it only has them with one line more.
        let own = self.own_places().ok_or(COMING)?;
        if self.draft_of(&own.script).is_some() {
            return Err(format!(
                "{script} has a text that is not saved, and needs one line more: save it first"
            ));
        }
        match own.line {
            Some(_) => Ok(()),
            None => Err(self.why_unsure()),
        }
    }

    /// The real folder that the models of the places are named from.
    pub(super) fn places_from(&self) -> Option<PathBuf> {
        let script = &self.shown.as_ref()?.read.as_ref()?.script;
        match &script.by_hand {
            Some(asked) => Some(asked.from.clone()),
            None => Some(self.own_places()?.script.parent()?.to_owned()),
        }
    }

    /// A model of the list is chosen: it is there once it is [read](Self::new_is_read), and its script has run.
    fn choose_new(&mut self, name: SharedString, file: SharedString, cx: &mut Context<Self>) {
        self.give_piece_back(cx);
        // A key that waited for other pieces would be for this one.
        self.by_hand.waiting.clear();
        if !self.by_hand.is_on {
            self.turn_place(cx);
        }
        if let Err(why) = self.can_add() {
            return self.say_by_hand(why, None, cx);
        }
        self.by_hand.new = Some(New {
            name,
            pushed: None,
            made: None,
        });
        self.say_new_comes(None, cx);
        cx.emit(PutDown::Model(file));
    }

    /// Says that the one that was chosen is on its way, for as long as it is.
    fn say_new_comes(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let Some(new) = &self.by_hand.new else { return };
        let mut what = format!("{} is being made. Escape gives it up.", new.name);
        if self.places_nothing() {
            let script = self.script_name();
            what.push_str(&format!(
                " {script} places nothing yet: what is put down makes it an assembly"
            ));
        }
        self.say_by_hand(what, at, cx);
        self.by_hand.told.stay();
    }

    fn places_nothing(&mut self) -> bool {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let count = read.map_or(0, |read| read.model.parts.len());
        let placer = self.placer();
        placer.is_some_and(|placer| (0..count).all(|part| placer.before(part).is_none()))
    }

    /// The model that was chosen was read, or cannot be put down. The script runs with it.
    pub fn new_is_read(&mut self, found: Result<Found, SharedString>, cx: &mut Context<Self>) {
        if !(self.by_hand.new.as_ref()).is_some_and(|new| new.made.is_none()) {
            return;
        }
        let made = found.and_then(|found| self.text_with(&found).map_err(SharedString::from));
        let made = match made {
            Ok(made) => made,
            Err(why) => return self.refuse_new(why, cx),
        };
        if let Some(new) = &mut self.by_hand.new {
            self.by_hand.asks = Some(made.text.clone());
            new.made = Some(made);
            // Whoever runs the scripts looks at what they are to run with.
            cx.notify();
        }
    }

    /// The places with one more piece, in the middle of the model and on its ground: neither its size nor its
    /// ground is another one for that.
    fn text_with(&self, found: &Found) -> Result<Made, String> {
        let file = self.places_file().ok_or(COMING)?;
        let text = self.text_of(&file).ok_or(COMING)?;
        let from = self.places_from().ok_or(COMING)?;
        let shown = self.shown.as_ref().ok_or(COMING)?;
        let model = &shown.read.as_ref().ok_or(COMING)?.model;
        let bounds = (*shown.ready).as_ref().bounds.ok_or(COMING)?;
        let root = model.parts.first().ok_or(COMING)?;

        let is_taken = |key: &str| {
            let name = key.rsplit('/').next().unwrap_or(key);
            model.part_at(key).is_some() || text.contains(name)
        };
        let key = free_key(&model.part_path(0), &found.path, is_taken);
        let key = key.ok_or("no name is free for one more piece")?;
        let place = (bounds.min + bounds.max) / 2.0;
        let place = place.with_y(bounds.min.y - found.low);
        let at = root.world.inverse().transform_point3(place);
        let gesture = Gesture::Adds {
            model: from_folder(&from, &found.path),
            at: to_millimetre(at.as_dvec3().to_array()),
            turn: None,
            settings: Choices::default(),
            variant: None,
        };
        let text = written_all(text, &[(key.clone(), gesture.clone())])?;
        Ok(Made {
            key,
            gesture,
            text: text.into(),
            is_first: self.places_text().is_none(),
        })
    }

    /// Before each image: the piece is under the pointer as soon as its script has run, and again after each
    /// other run: what was around it may not be there any more.
    pub(super) fn settle_new(&mut self, cx: &mut Context<Self>) {
        let made = self.by_hand.new.as_ref().and_then(|new| new.made.clone());
        let Some(made) = made else { return };
        if self.is_stale() {
            let why = self.wrong().map(|wrong| wrong.what.clone());
            let why = why.unwrap_or_else(|| self.why_stale().into());
            let name = self.new_name();
            return self.refuse_new(format!("{name} is not put down: {why}").into(), cx);
        }
        let read = self.shown.as_ref().map(|shown| shown.read_id());
        let held = &mut self.by_hand.held;
        held.take_if(|held| held.is_new && Some(held.read) != read);
        if held.is_some() {
            return;
        }
        let ran = |file: PathBuf| {
            let with = &self.shown.as_ref()?.settings.with;
            with.typed.get(&file).cloned()
        };
        if self.places_file().and_then(ran) != Some(made.text.clone()) {
            return;
        }
        let (Some(placer), Some(trees)) = (self.placer(), self.trees()) else {
            return;
        };
        let taken = self.pieces_with(&made).and_then(|before| {
            let taken = self.taken_new((&trees, &placer), &made.key, before);
            taken.ok_or_else(|| self.why_not_there(&made.key, &placer))
        });
        let shown = self.shown.as_ref();
        if taken.is_err() && shown.is_some_and(|shown| shown.waits_for_facts()) {
            // Why it is not there is among what is judged of the model, which comes after its picture.
            return;
        }
        match taken {
            Ok(mut held) => {
                let at = self.by_hand.pointer;
                let pushed = self.by_hand.new.as_ref().and_then(|new| new.pushed);
                match pushed.filter(|_| at.is_none()) {
                    // The script ran again since.
                    Some(pushed) => {
                        held.put(pushed);
                        self.by_hand.held = Some(held);
                    }
                    None => {
                        self.by_hand.held = Some(held);
                        let at = at.filter(|at| self.hand.picture.contains(at));
                        self.lead_piece(at.unwrap_or_else(|| self.zone_middle()), false);
                    }
                }
                let name = self.new_name();
                let what = format!(
                    "{name}: click where it goes, or the arrows and Enter. Escape gives it up"
                );
                self.say_by_hand(what, None, cx);
            }
            Err(why) => self.refuse_new(why.into(), cx),
        }
    }

    /// The pieces of the text that is there now, and the new one.
    fn pieces_with(&self, made: &Made) -> Result<Arc<[Piece]>, String> {
        let file = self.places_file().ok_or(COMING)?;
        let text = self.text_of(&file).ok_or(COMING)?;
        let text = written_all(text, &[(made.key.clone(), made.gesture.clone())])?;
        Ok(read(&text)?.pieces.into())
    }

    /// Why a run did not make the piece that it was asked for.
    fn why_not_there(&self, key: &str, placer: &Placer) -> String {
        let name = self.new_name();
        let findings = self.shown.iter().flat_map(|shown| &shown.facts.findings);
        let mut left_out = findings.filter(|it| it.kind == FindingKind::NotPlaced);
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let is_asked = read.is_some_and(|read| read.script.by_hand.is_some());
        let part = placer.at(key, &[]).map(|(part, _)| part).zip(read);
        let seen = part.map(|(part, read)| bounds_of(&read.model, &Puts::default(), &[part]));
        let why = match (seen, left_out.next_back()) {
            (Some(None), _) => "there is nothing to see in it".to_owned(),
            (None, Some(why)) => why.what.clone(),
            (None, None) if !is_asked => self.why_unsure(),
            _ => {
                let script = self.script_name();
                format!("{script} or its places changed meanwhile: choose it again")
            }
        };
        format!("{name} is not put down: {why}")
    }

    fn new_name(&self) -> SharedString {
        let new = self.by_hand.new.as_ref();
        new.map(|new| new.name.clone()).unwrap_or_default()
    }

    /// The same as [`Self::give_up_new`], for a hand that takes back what it did last: it says which one, where it was
    /// said how to put it down.
    pub(in crate::window::view) fn take_new_back(&mut self, cx: &mut Context<Self>) -> bool {
        let name = self.new_name();
        let is_back = self.give_up_new(cx);
        if is_back {
            self.say_by_hand(format!("{name} is taken back"), None, cx);
        }
        is_back
    }

    fn refuse_new(&mut self, why: SharedString, cx: &mut Context<Self>) {
        self.give_up_new(cx);
        self.say_by_hand(why, None, cx);
    }

    /// The piece that was to be put down is not wanted any more. Whether there was one.
    pub(super) fn give_up_new(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(new) = self.by_hand.new.take() else {
            return false;
        };
        if new.is_made() {
            // The script runs again without it, but with the other places that are not saved.
            let file = self.places_file();
            let draft = file.and_then(|file| Some(self.draft_of(&file)?.text.clone()));
            self.by_hand.asks = draft;
        }
        self.by_hand.held.take_if(|held| held.is_new);
        self.by_hand.waiting.retain(|(keys, _)| keys.is_some());
        self.by_hand.told.hush();
        cx.emit(PutDown::End);
        cx.notify();
        true
    }

    /// A click, while there is one: it is put down there, where it lines up with nothing when that `is_free`, or is
    /// said to be on its way. Enter is no click, and puts it down where it is. Whether there is one.
    pub(super) fn press_new(
        &mut self,
        click: Option<(Point<Pixels>, bool)>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.by_hand.new.is_none() {
            return false;
        }
        if self.by_hand.held.is_some() {
            // The script may have run since the last image, or have failed.
            self.settle_new(cx);
        }
        let at = click.map(|(at, _)| at);
        if !self.waits_for_new(Asked::Press(click), false, at, cx) {
            self.put_new(click, cx);
        }
        true
    }

    /// While one more is being made, or what was asked of it before still waits, what is asked now waits too: it is
    /// done in its order once the piece follows the pointer. A key that is held goes on, and is not kept again.
    /// Whether it waits.
    pub(super) fn waits_for_new(
        &mut self,
        asked: Asked,
        is_held: bool,
        at: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_before = self.by_hand.waiting.iter().any(|(keys, _)| keys.is_none());
        if self.is_new_held() && !is_before {
            return false;
        }
        if !is_held {
            self.by_hand.waiting.push((None, asked));
            self.say_new_comes(at, cx);
        }
        true
    }

    /// What waited for one more that was being made, now that it follows the pointer. A click puts it down where the
    /// pointer was then, when the picture is still there: its box was not known before. Otherwise it follows the
    /// pointer.
    pub(super) fn do_for_new(&mut self, asked: Asked, cx: &mut Context<Self>) {
        match asked {
            Asked::Key(pressed) => self.move_new(&pressed, cx),
            Asked::Press(Some((at, _))) if !self.is_under(at) => {}
            Asked::Press(click) => self.put_new(click, cx),
        }
    }

    /// Whether the picture is still under a place of the window.
    fn is_under(&self, at: Point<Pixels>) -> bool {
        self.hand.picture.contains(&at) && self.line_under(at).is_some()
    }

    fn put_new(&mut self, click: Option<(Point<Pixels>, bool)>, cx: &mut Context<Self>) {
        // The pointer may not have moved since the piece came, nor since the camera did.
        if let Some((at, is_free)) = click {
            self.lead_piece(at, is_free);
        }
        self.put_down(cx);
    }

    fn put_down(&mut self, cx: &mut Context<Self>) {
        let made = self.by_hand.new.take().and_then(|new| new.made);
        let (Some(made), Some(held)) = (made, self.by_hand.held.take()) else {
            return;
        };
        self.by_hand.told.hush();
        // The keys that waited for it are for the piece that it is now. Another click would put it down twice.
        let waiting = &mut self.by_hand.waiting;
        waiting.retain(|(keys, asked)| keys.is_some() || matches!(asked, Asked::Key(_)));
        for (keys, _) in waiting.iter_mut().filter(|(keys, _)| keys.is_none()) {
            *keys = Some(vec![made.key.clone()]);
        }
        let mut gesture = made.gesture;
        if let Gesture::Adds { at, .. } = &mut gesture {
            *at = to_millimetre(held.now.0);
        }
        self.by_hand.there = Some(held.pieces);
        if made.is_first {
            self.say_others_there(cx);
        }
        self.write_gestures(&[(made.key.clone(), gesture)], None, false, cx);
        self.choose_piece(&made.key, cx);
        cx.notify();
    }

    /// `Put down`, beside `Place`, while the mode is on.
    pub(super) fn put_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let shown = fade("put-down-there", self.is_placing(), PANEL, window, cx);
        if shown <= 0.0 {
            return None;
        }
        let list = self.put_list(IN_BAR, self.folded().has_only_icons(), cx);
        let button = div().flex_none().opacity(shown).child(list);
        // Whole once it is there: the list that it opens is out of it.
        Some(button.when(shown < 1.0, |button| {
            button.max_w(px(WIDTH * shown)).overflow_hidden()
        }))
    }

    /// The same, in the panel.
    pub(super) fn put_here(&self, cx: &mut Context<Self>) -> PointedList {
        self.put_list(IN_PANEL, false, cx)
    }

    fn put_list(&self, id: &'static str, is_small: bool, cx: &mut Context<Self>) -> PointedList {
        let offered = &self.by_hand.offered;
        let rows = offered.offers.iter().map(|offer| {
            let row = PointedRow::new(offer.who.of.file.clone(), offer.name.clone());
            let row = row.picture(offer.picture.clone());
            match &offer.line {
                Some(line) => row.line(line.clone()),
                None => row,
            }
        });
        let models = offered.offers.iter();
        let models = models.map(|offer| (offer.name.clone(), offer.who.of.file.clone()));
        let models: Vec<_> = models.collect();
        let is_listed = offered.listed == Some(id);
        let is_new = self.by_hand.new.is_some();
        let (view, opened, closed) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let trigger =
            move |open: bool, toggle: Toggle, window: &mut Window, cx: &mut App| -> AnyElement {
                if is_listed && !open {
                    window.defer(cx, move |_, cx| {
                        // The window may be closed.
                        let _ = closed.update(cx, |view, _| {
                            let listed = &mut view.by_hand.offered.listed;
                            listed.take_if(|listed| *listed == id);
                        });
                    });
                }
                // The list gives its trigger a focus that the Tab key passes by.
                let focus = toggle.focus().clone().tab_stop(true);
                let button =
                    Button::choice(SharedString::from(format!("{id}-open")), "Put down", is_new)
                        .icon_only(is_small)
                        .leading(Icon::Plus)
                        .tooltip("Put down one more model")
                        .tooltip_hidden(open)
                        .expanded(open)
                        .track_focus(&focus)
                        .on_click(move |_, window, cx| {
                            // It is what is drawn: it is there.
                            let _ = opened.update(cx, |view, cx| {
                                view.by_hand.offered.listed = Some(id);
                                cx.emit(PutDown::List);
                            });
                            toggle.call(window, cx);
                        });
                button.into_any_element()
            };
        PointedList::new(id, "Put down", rows, trigger)
            .search("Put down")
            .on_change(move |pointing, window, cx| {
                if let Pointing::Chosen(at) = pointing
                    && let Some((name, file)) = models.get(at).cloned()
                {
                    // The list may outlive the window.
                    let _ = view.update(cx, |view, cx| view.choose_new(name, file, cx));
                    // Enter and Escape are for the piece from now on, and not for the button.
                    let view = view.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = view.update(cx, |view, cx| window.focus(&view.focus, cx));
                    });
                }
            })
    }
}
