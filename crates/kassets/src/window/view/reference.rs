//! A picture beside the model, or over it. It is a trial until it is kept, and what is changed of one that
//! is kept is a trial too. It waits with its model while others are shown.
//!
//! [`Placed::area`] says where it goes, as for `ka render --with-reference`, and [`Laid`] makes what is
//! seen of it, away from the window: only that is sent to the card, never the whole picture.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::{Icon, Type, fade, icon, palette};
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, ClipboardEntry, Context, Corners, DragMoveEvent,
    EventEmitter, ExternalPaths, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    Keystroke, Modifiers, MouseButton, MouseMoveEvent, ParentElement, Pixels, Point, RenderImage,
    Role, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    black, canvas, div, point, px, size, white,
};
use kassets_core::pictures::Photo;
use kassets_core::references::{Area, Placed, Reference, Stood, Taken, Way};
use kassets_render::{Camera, Cut, Laid};

use super::{ModelView, moment, pixels};
use crate::window::controls::notches;
use crate::window::pictures::reduced;
use crate::window::pose::CLOSER;
use crate::window::said::floating;

/// The key that is held to move the picture. With Shift, it lists those that are kept.
const KEY: &str = "r";
/// What an arrow moves the picture by, alone then with Shift, in shares of the height of the view.
const STEP: f32 = 0.01;
const FAR: f32 = 0.05;
/// What `+` makes the picture larger by.
const LARGER: f32 = 1.05;
/// How far the hand takes a picture, to the right then down, and the sizes it gives it: it is never lost.
const FARTHEST: [f32; 2] = [1.5, 1.0];
const LEAST: f32 = 0.1;
const MOST: f32 = 8.0;
/// The longest side of the picture that is seen while something moves.
const WHOLE: f64 = 1024.0;

/// What is asked of who has the files. The first text is the file of the model.
#[derive(Clone)]
pub enum OnReference {
    /// The desktop is asked for a picture.
    Choose(SharedString),
    /// This one comes from another window.
    Take(SharedString, Source),
    /// One that is kept is looked at again: its picture is wanted.
    Show(SharedString, Arc<Reference>),
    /// What was not kept is given up.
    Left(SharedString, Laying),
    Write(Writing),
}

impl EventEmitter<OnReference> for ModelView {}

#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    /// The bytes of a picture that was copied.
    Copied(Vec<u8>),
}

/// Something has to be written among the references of the project.
#[derive(Clone)]
pub enum Writing {
    Keep {
        /// Of the model.
        file: SharedString,
        name: SharedString,
        picture: Arc<Taken>,
        stood: Stood,
        placed: Placed,
    },
    /// What was changed since it was kept.
    Save {
        file: SharedString,
        over: Arc<Reference>,
        stood: Stood,
        placed: Placed,
    },
    Rename(Arc<Reference>, SharedString),
    Delete(Arc<Reference>),
}

/// A picture on a model.
#[derive(Clone)]
pub struct Laying {
    pub picture: Arc<Taken>,
    /// Of its file, or the one it is kept under.
    pub name: SharedString,
    pub placed: Placed,
    /// Where the model is looked at from. None for a trial, which takes the camera with its name.
    pub stood: Option<Stood>,
    /// As it was kept.
    pub kept: Option<Arc<Reference>>,
}

impl Laying {
    /// One that has just come.
    pub fn new(picture: Arc<Taken>, name: SharedString) -> Self {
        Self {
            picture,
            name,
            placed: Placed::default(),
            stood: None,
            kept: None,
        }
    }

    /// One that is chosen again.
    pub fn of(reference: Arc<Reference>, picture: Arc<Taken>) -> Self {
        Self {
            picture,
            name: reference.name.clone().into(),
            placed: reference.placed,
            stood: Some(reference.stood),
            kept: Some(reference),
        }
    }

    /// Whether it is not on the disk as it is here.
    pub fn is_unkept(&self) -> bool {
        self.kept.as_ref().is_none_or(|kept| !self.is_as(kept))
    }

    fn is_as(&self, kept: &Reference) -> bool {
        self.placed == kept.placed && self.stood == Some(kept.stood)
    }

    /// Whether the hand did something to one that is not kept.
    pub(super) fn is_moved(&self) -> bool {
        let usual = Placed {
            way: self.placed.way,
            ..Placed::default()
        };
        self.placed != usual
    }
}

/// The pictures of the models, and how the one of the model that is shown is seen.
pub struct Placing {
    /// By the file of their model.
    laid: HashMap<SharedString, Laying>,
    /// The models whose picture something was done to since the window looked at it.
    changed: HashSet<SharedString>,
    seen: Option<Seen>,
    /// The camera to go to once the picture has its place, and the file of its model.
    goes_to: Option<(SharedString, Stood)>,
    /// The width that the panel takes, in shares of the height of the view.
    room: Motion,
    /// The key, and what had the keyboard when it was pressed.
    by_key: Option<Option<FocusHandle>>,
    /// The button does the same until it is pressed again.
    by_button: bool,
    /// Where the hand that moves the picture was last.
    dragged: Option<Point<Pixels>>,
    /// A file is over the view.
    is_dropping: bool,
    /// The images that nobody shows any more.
    pub(super) gone: Vec<Arc<RenderImage>>,
}

impl Default for Placing {
    fn default() -> Self {
        Self {
            laid: HashMap::new(),
            changed: HashSet::new(),
            seen: None,
            goes_to: None,
            room: Motion::settled(0.0),
            by_key: None,
            by_button: false,
            dragged: None,
            is_dropping: false,
            gone: Vec::new(),
        }
    }
}

/// The picture that is drawn, also while it leaves.
struct Seen {
    picture: Arc<Taken>,
    from: Stand,
    to: Stand,
    /// From `from`, 0, to `to`, 1.
    way: Motion,
    there: Motion,
    /// All of it, reduced: what is drawn while something moves.
    whole: Option<Arc<RenderImage>>,
    /// What is seen of it, pixel for pixel, once nothing moves.
    exact: Option<(Want, Option<Exact>)>,
    is_making: bool,
}

/// What an exact image is made for.
#[derive(Clone, Copy, PartialEq)]
struct Want {
    area: Area,
    view: (u32, u32),
}

struct Exact {
    at: [u32; 2],
    image: Arc<RenderImage>,
}

/// How a picture is drawn, on its way from a place to another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    /// From over the view, 0, to beside it, 1.
    beside: f32,
    opacity: f32,
    moved: [f32; 2],
    scale: f32,
}

/// Where the hand takes a picture on an axis. One that a file puts farther stays there until it moves.
fn within(axis: usize, now: f32, to: f32) -> f32 {
    let most = FARTHEST[axis].max(now.abs());
    to.clamp(-most, most)
}

/// To the last bit at both ends.
fn between(from: f32, to: f32, share: f32) -> f32 {
    from * (1.0 - share) + to * share
}

impl Stand {
    fn of(placed: &Placed) -> Self {
        Self {
            beside: f32::from(u8::from(placed.way == Way::Beside)),
            opacity: placed.opacity,
            moved: placed.moved,
            scale: placed.scale,
        }
    }

    fn toward(&self, to: &Self, share: f32) -> Self {
        let on = |axis: usize| between(self.moved[axis], to.moved[axis], share);
        Self {
            beside: between(self.beside, to.beside, share),
            opacity: between(self.opacity, to.opacity, share),
            moved: [on(0), on(1)],
            scale: between(self.scale, to.scale, share),
        }
    }

    /// In a view of this size, whose model has the first `half` of the width when the picture is beside
    /// it.
    fn area(&self, view: [f64; 2], half: f64, ratio: f64) -> Area {
        let placed = |way| Placed {
            way,
            opacity: self.opacity,
            moved: self.moved,
            scale: self.scale,
        };
        let over = placed(Way::Over).area(view, 0.0, ratio);
        let beside = placed(Way::Beside).area([half, view[1]], half, ratio);
        let share = f64::from(self.beside);
        let mixed = |over: [f64; 2], beside: [f64; 2]| {
            [0, 1].map(|axis| over[axis] * (1.0 - share) + beside[axis] * share)
        };
        Area {
            middle: mixed(over.middle, beside.middle),
            size: mixed(over.size, beside.size),
        }
    }

    /// Beside, nothing is under it.
    fn shown(&self) -> f32 {
        between(self.opacity, 1.0, self.beside)
    }
}

impl Seen {
    fn new(picture: Arc<Taken>, stand: Stand) -> Self {
        Self {
            picture,
            from: stand,
            to: stand,
            way: Motion::settled(1.0),
            there: Motion::settled(0.0),
            whole: None,
            exact: None,
            is_making: false,
        }
    }

    fn stand(&self, now: Instant) -> Stand {
        self.from.toward(&self.to, self.way.value(now))
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.way.is_running(now) || self.there.is_running(now)
    }

    fn ratio(&self) -> f64 {
        let photo = self.picture.photo();
        f64::from(photo.width) / f64::from(photo.height)
    }

    fn images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        let exact = self.exact.and_then(|(_, exact)| exact);
        self.whole.into_iter().chain(exact.map(|exact| exact.image))
    }
}

/// All of a photograph, as large as it is seen while it moves. For the background.
fn whole_of(photo: &Photo) -> Option<RenderImage> {
    let sides = [photo.width, photo.height].map(f64::from);
    let by = (WHOLE / sides[0].max(sides[1])).min(1.0);
    let size = sides.map(|side| (side * by).round().max(1.0));
    let area = Area {
        middle: size.map(|side| side / 2.0),
        size,
    };
    let view = (size[0] as u32, size[1] as u32);
    reduced(&Laid::of(photo, &area, view)?.picture, 1)
}

impl Placing {
    /// Another folder is opened.
    pub fn leave(&mut self) {
        let Self { seen, gone, .. } = mem::take(self);
        self.gone = gone;
        self.gone.extend(seen.into_iter().flat_map(Seen::images));
    }

    /// The files of the models whose picture is not kept as it is.
    pub fn unkept(&self) -> impl Iterator<Item = &SharedString> {
        let unkept = self.laid.iter().filter(|(_, laying)| laying.is_unkept());
        unkept.map(|(file, _)| file)
    }

    /// The picture on the model of a file.
    pub fn on(&self, file: &str) -> Option<&Laying> {
        self.laid.get(file)
    }

    /// The files of the models whose picture something was done to since the last time.
    pub fn take_changed(&mut self) -> HashSet<SharedString> {
        mem::take(&mut self.changed)
    }

    /// The picture leaves its model. It is given back to be laid again.
    pub fn take_off(&mut self, file: &str) -> Option<Laying> {
        let (file, laying) = self.laid.remove_entry(file)?;
        self.changed.insert(file);
        Some(laying)
    }

    /// The references of the project are these now. One that is as it was kept follows its file; what is
    /// changed of another one stays, and so does the picture of one that is gone.
    pub(super) fn follow(&mut self, all: &[(SharedString, Arc<Reference>)]) {
        for (file, laying) in &mut self.laid {
            let Some(kept) = laying.kept.clone() else {
                continue;
            };
            let now = all.iter().find(|(_, it)| it.file == kept.file);
            let now = now.map(|(_, now)| now.clone());
            if now.as_ref() == Some(&kept) {
                continue;
            }
            self.changed.insert(file.clone());
            if let Some(now) = &now {
                laying.name = now.name.clone().into();
                if laying.is_as(&kept) {
                    (laying.placed, laying.stood) = (now.placed, Some(now.stood));
                }
            }
            laying.kept = now;
        }
    }

    /// What is drawn of the picture: where, in pixels of the screen, its image, and its opacity.
    #[cfg(test)]
    pub fn exact(&self) -> Option<([u32; 2], &RenderImage, f32)> {
        let seen = self.seen.as_ref()?;
        let exact = seen.exact.as_ref()?.1.as_ref()?;
        Some((exact.at, &exact.image, seen.to.shown()))
    }
}

impl ModelView {
    /// The picture on the model that is shown. A comparison takes its place, and gives it back.
    pub fn laying(&self) -> Option<&Laying> {
        if self.guesting.is_there() {
            return None;
        }
        self.placing.on(&self.shown.as_ref()?.file)
    }

    fn is_laid(&self, way: Way) -> bool {
        let laying = self.laying();
        laying.is_some_and(|laying| laying.placed.way == way)
    }

    pub(super) fn is_beside_a_picture(&self) -> bool {
        self.is_laid(Way::Beside)
    }

    pub(super) fn is_under_a_picture(&self) -> bool {
        self.is_laid(Way::Over)
    }

    /// Puts a picture on the model of a file, in place of the one that is there. The view goes to its
    /// camera, if it has one.
    pub fn lay(&mut self, file: SharedString, laying: Laying, cx: &mut Context<Self>) {
        if self.shown.as_ref().is_some_and(|shown| shown.file == file) {
            self.end_comparing(cx);
        }
        self.referring.is_asked = false;
        if let Some(stood) = laying.stood {
            self.look_from(file.clone(), stood, cx);
        }
        // What takes the place of a trial does not throw it away in silence.
        let before = self.placing.on(&file).filter(|before| before.is_unkept());
        if let Some(before) = before.cloned() {
            cx.emit(OnReference::Left(file.clone(), before));
        }
        self.lay_again(file, laying, cx);
    }

    /// The same with one that was there before: nothing else moves.
    pub fn lay_again(&mut self, file: SharedString, laying: Laying, cx: &mut Context<Self>) {
        self.placing.changed.insert(file.clone());
        self.placing.laid.insert(file, laying);
        cx.notify();
    }

    /// Goes to the camera of a reference, if its model is shown.
    pub fn look_from(&mut self, file: SharedString, stood: Stood, cx: &mut Context<Self>) {
        self.placing.goes_to = Some((file, stood));
        cx.notify();
    }

    /// The picture of this model is kept in this reference: what is not as there is a change of it.
    pub fn was_laid_as(&mut self, file: &str, kept: Arc<Reference>, cx: &mut Context<Self>) {
        let Some(laying) = self.placing.laid.get_mut(file) else {
            return;
        };
        let is_other = laying.kept.as_ref().is_some_and(|it| it.file != kept.file);
        if is_other {
            return;
        }
        laying.name = kept.name.clone().into();
        laying.stood.get_or_insert(kept.stood);
        laying.kept = Some(kept);
        self.placing.changed.insert(file.to_owned().into());
        cx.notify();
    }

    /// Changes how the picture is placed. When the hand leads, it is there at once.
    fn place(&mut self, is_led: bool, change: impl FnOnce(&mut Placed), cx: &mut Context<Self>) {
        if self.laying().is_none() {
            return;
        }
        let Some(shown) = &self.shown else { return };
        let Some(laying) = self.placing.laid.get_mut(&shown.file) else {
            return;
        };
        change(&mut laying.placed);
        self.placing.changed.insert(shown.file.clone());
        if let Some(seen) = self.placing.seen.as_mut().filter(|_| is_led) {
            let stand = Stand::of(&laying.placed);
            (seen.from, seen.to, seen.way) = (stand, stand, Motion::settled(1.0));
        }
        cx.notify();
    }

    pub(super) fn lay_by(&mut self, way: Way, cx: &mut Context<Self>) {
        self.place(false, |placed| placed.way = way, cx);
    }

    /// The control of the opacity moves by itself: the picture follows it.
    pub(super) fn see_through(&mut self, opacity: f32, cx: &mut Context<Self>) {
        self.place(true, |placed| placed.opacity = opacity, cx);
    }

    /// Moves the picture, to the right then down, in shares of the height of the view.
    fn move_reference(&mut self, by: [f32; 2], is_led: bool, cx: &mut Context<Self>) {
        let change = |placed: &mut Placed| {
            placed.moved = [0, 1].map(|axis| {
                let now = placed.moved[axis];
                within(axis, now, now + by[axis])
            });
        };
        self.place(is_led, change, cx);
    }

    /// Makes the picture larger. What is at `toward`, from the middle of the view, stays there.
    fn enlarge_reference(
        &mut self,
        by: f32,
        toward: Option<[f32; 2]>,
        is_led: bool,
        cx: &mut Context<Self>,
    ) {
        let change = |placed: &mut Placed| {
            let (least, most) = (LEAST.min(placed.scale), MOST.max(placed.scale));
            let scale = (placed.scale * by).clamp(least, most);
            let by = scale / placed.scale;
            placed.scale = scale;
            if let Some(toward) = toward {
                placed.moved = [0, 1].map(|axis| {
                    let (now, from) = (placed.moved[axis], toward[axis]);
                    within(axis, now, from + (now - from) * by)
                });
            }
        };
        self.place(is_led, change, cx);
    }

    /// As it was kept, or as it came.
    pub(super) fn lay_as_kept(&mut self, cx: &mut Context<Self>) {
        let kept = self.laying().and_then(|laying| laying.kept.clone());
        let to = kept.as_ref().map(|kept| kept.placed);
        let change = |placed: &mut Placed| {
            *placed = to.unwrap_or(Placed {
                way: placed.way,
                ..Placed::default()
            });
        };
        self.place(false, change, cx);
        if let Some(kept) = kept {
            self.stand_at(kept.stood, cx);
        }
    }

    /// The reference has this camera from now on, once it is saved.
    pub(super) fn stand_at(&mut self, stood: Stood, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else { return };
        if let Some(laying) = self.placing.laid.get_mut(&shown.file)
            && laying.kept.is_some()
        {
            laying.stood = Some(stood);
            self.placing.changed.insert(shown.file.clone());
            cx.notify();
        }
    }

    /// Takes the picture off the model. A trial that is given up may come back.
    pub(super) fn leave_reference(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.shown.as_ref().map(|shown| shown.file.clone()) else {
            return;
        };
        if let Some(laying) = self.placing.take_off(&file)
            && laying.kept.is_none()
        {
            cx.emit(OnReference::Left(file, laying));
        }
        cx.notify();
    }

    /// Whether the camera of the reference is not the one that is looked with.
    pub(super) fn is_elsewhere(&self) -> bool {
        let stood = self.laying().and_then(|laying| laying.stood);
        stood.is_some_and(|stood| !self.pose.is_seen_by(&self.camera_of(&stood)))
    }

    /// The camera of a reference, for the size that the model has in the view.
    fn camera_of(&self, stood: &Stood) -> Camera {
        // Also while another size is tried.
        stood.at(self.pose.factor.unwrap_or(1.0)).into()
    }

    /// Whether the mouse and the keys are for the picture.
    pub(super) fn holds_reference(&self) -> bool {
        let is_held = self.placing.by_key.is_some() || self.placing.by_button;
        is_held && self.is_under_a_picture()
    }

    pub(super) fn is_dragging_reference(&self) -> bool {
        self.placing.dragged.is_some()
    }

    /// The button does what the key does, without holding it.
    pub(super) fn turn_hold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.placing.by_button = !self.holds_reference();
        self.placing.by_key = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The key is not held any more, or nobody would hear that it is let go.
    pub(super) fn let_go_of_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.placing.by_key.take() else {
            return;
        };
        self.placing.dragged = None;
        if let Some(before) = before.filter(|_| self.focus.is_focused(window)) {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    pub(super) fn reference_key_up(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key == KEY {
            self.let_go_of_reference(window, cx);
        }
    }

    /// Whether the key was one of the picture.
    pub(super) fn reference_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        if held.control || held.alt || held.platform {
            return false;
        }
        if key == KEY && held.shift {
            self.open_references(window, cx);
            return true;
        }
        if key == KEY {
            // It repeats as long as it is held: only the press counts.
            if !event.is_held && self.is_under_a_picture() && self.placing.by_key.is_none() {
                // The arrows are for the picture, wherever the keyboard is.
                self.placing.by_key = Some(window.focused(cx));
                window.focus(&self.focus, cx);
                cx.notify();
            }
            return true;
        }
        if !self.holds_reference() {
            return false;
        }
        let step = if held.shift { FAR } else { STEP };
        match key {
            "left" => self.move_reference([-step, 0.0], false, cx),
            "right" => self.move_reference([step, 0.0], false, cx),
            "up" => self.move_reference([0.0, -step], false, cx),
            "down" => self.move_reference([0.0, step], false, cx),
            "+" | "=" | "add" => self.enlarge_reference(LARGER, None, false, cx),
            "-" | "subtract" => self.enlarge_reference(1.0 / LARGER, None, false, cx),
            "escape" => {
                self.placing.by_button = false;
                self.let_go_of_reference(window, cx);
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    /// Whether the press was for the picture.
    pub(super) fn press_reference(&mut self, button: MouseButton, at: Point<Pixels>) -> bool {
        let is_for_it = button == MouseButton::Left && self.holds_reference();
        if is_for_it {
            self.placing.dragged = Some(at);
        }
        is_for_it
    }

    /// Whether the move was.
    pub(super) fn drag_reference(
        &mut self,
        event: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(last) = self.placing.dragged else {
            return false;
        };
        if event.pressed_button != Some(MouseButton::Left) || !self.holds_reference() {
            self.placing.dragged = None;
            return true;
        }
        self.placing.dragged = Some(event.position);
        let height = f32::from(self.hand.picture.size.height).max(1.0);
        let by = event.position - last;
        self.move_reference([by.x, by.y].map(|by| f32::from(by) / height), true, cx);
        true
    }

    /// Whether the release was.
    pub(super) fn drop_reference(&mut self) -> bool {
        self.placing.dragged.take().is_some()
    }

    /// Whether the wheel was.
    pub(super) fn scroll_reference(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        if !self.holds_reference() {
            return false;
        }
        let from_middle = event.position - self.hand.picture.center();
        let height = f32::from(self.hand.picture.size.height).max(1.0);
        let toward = [from_middle.x, from_middle.y].map(|from| f32::from(from) / height);
        let (steps, is_smooth) = notches(event.delta);
        self.enlarge_reference(CLOSER.powf(-steps), Some(toward), is_smooth, cx);
        true
    }

    /// Puts a picture that was copied, or its file. Not the look of a part, which has the same keys and is
    /// a text.
    pub(super) fn paste_reference(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) -> bool {
        if pressed.key != "v" || pressed.modifiers != Modifiers::control() {
            return false;
        }
        let copied = cx.read_from_clipboard();
        let mut copied = copied.into_iter().flat_map(|item| item.into_entries());
        let source = copied.find_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(Source::Copied(image.bytes)),
            ClipboardEntry::ExternalPaths(paths) => {
                paths.paths().first().cloned().map(Source::File)
            }
            ClipboardEntry::String(_) => None,
        });
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        match file.zip(source) {
            Some((file, source)) => {
                cx.emit(OnReference::Take(file, source));
                true
            }
            None => false,
        }
    }

    /// A file is carried over the window.
    pub(super) fn carry_reference(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        cx: &mut Context<Self>,
    ) {
        let is_over = self.shown.is_some() && event.bounds.contains(&event.event.position);
        if mem::replace(&mut self.placing.is_dropping, is_over) != is_over {
            cx.notify();
        }
    }

    /// A file is let go over the picture. Of several, the first one.
    pub(super) fn receive_reference(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        self.placing.is_dropping = false;
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        if let Some((file, path)) = file.zip(paths.paths().first()) {
            cx.emit(OnReference::Take(file, Source::File(path.clone())));
        }
        cx.notify();
    }

    /// Finds what is drawn from now on, before each image.
    pub(super) fn settle_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = moment(cx);
        let wanted = self.laying();
        let wanted = wanted.map(|it| (it.picture.clone(), Stand::of(&it.placed)));
        let placing = &mut self.placing;
        match wanted {
            Some((picture, stand)) => {
                let is_same = |seen: &Seen| Arc::ptr_eq(&seen.picture, &picture);
                if !placing.seen.as_ref().is_some_and(is_same) {
                    let before = placing.seen.take();
                    let mut seen = Seen::new(picture, stand);
                    if let Some(before) = before {
                        // The half of the view that it had is not given back in between.
                        seen.there = before.there;
                        placing.gone.extend(before.images());
                    }
                    placing.seen = Some(seen);
                    self.make_whole(cx);
                }
                let Some(seen) = &mut self.placing.seen else {
                    return;
                };
                if seen.there.target() != 1.0 {
                    seen.there.animate(1.0, PANEL, at.now, at.is_calm);
                }
                if seen.to != stand {
                    (seen.from, seen.to) = (seen.stand(at.now), stand);
                    seen.way = Motion::settled(0.0);
                    seen.way.animate(1.0, PANEL, at.now, at.is_calm);
                }
            }
            None => {
                if let Some(seen) = &mut placing.seen
                    && seen.there.target() != 0.0
                {
                    seen.there.animate(0.0, PANEL, at.now, at.is_calm);
                }
                let is_over = |seen: &mut Seen| !seen.there.is_running(at.now);
                if let Some(seen) = placing.seen.take_if(is_over) {
                    placing.gone.extend(seen.images());
                }
            }
        }
        for image in mem::take(&mut self.placing.gone) {
            // It is a texture of the window, which nobody shows any more.
            let _ = window.drop_image(image);
        }
        let is_moving = self
            .placing
            .seen
            .as_ref()
            .is_some_and(|it| it.is_moving(at.now));
        if is_moving || self.placing.room.is_running(at.now) {
            window.request_animation_frame();
        }
        if !cx.has_active_drag() {
            self.placing.is_dropping = false;
        }
        if !self.is_under_a_picture() {
            self.placing.by_button = false;
            self.placing.dragged = None;
        }
        // Once the keyboard has moved, the release may not be heard.
        if !self.is_under_a_picture() || !self.focus.is_focused(window) {
            self.placing.by_key = None;
        }
    }

    /// Reduces the whole picture, away from the window.
    fn make_whole(&self, cx: &mut Context<Self>) {
        let Some(seen) = &self.placing.seen else {
            return;
        };
        let (picture, from) = (seen.picture.clone(), seen.picture.clone());
        let made = cx.background_spawn(async move { whole_of(from.photo()).map(Arc::new) });
        cx.spawn(async move |view, cx| {
            let made = made.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                let seen = view.placing.seen.as_mut();
                match seen.filter(|seen| Arc::ptr_eq(&seen.picture, &picture)) {
                    Some(seen) => seen.whole = made,
                    None => view.placing.gone.extend(made),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Makes what is seen of the picture, pixel for pixel, away from the window. One at a time.
    fn make_exact(&mut self, want: Want, cx: &mut Context<Self>) {
        let Some(seen) = &mut self.placing.seen else {
            return;
        };
        if mem::replace(&mut seen.is_making, true) {
            return;
        }
        let (picture, from) = (seen.picture.clone(), seen.picture.clone());
        let made = cx.background_spawn(async move {
            let laid = Laid::of(from.photo(), &want.area, want.view)?;
            let image = Arc::new(reduced(&laid.picture, 1)?);
            Some(Exact { at: laid.at, image })
        });
        cx.spawn(async move |view, cx| {
            let made = made.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                let seen = view.placing.seen.as_mut();
                match seen.filter(|seen| Arc::ptr_eq(&seen.picture, &picture)) {
                    Some(seen) => {
                        seen.is_making = false;
                        let before = seen.exact.replace((want, made));
                        let before = before.and_then(|(_, exact)| exact);
                        view.placing.gone.extend(before.map(|exact| exact.image));
                    }
                    None => view.placing.gone.extend(made.map(|exact| exact.image)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// What the model leaves to the panel: nothing under a picture, where it is in the middle as in
    /// `ka render`.
    pub(super) fn leave_to_reference(&mut self, taken: f32, cx: &App) -> f32 {
        let at = moment(cx);
        let is_under = self.is_under_a_picture();
        if is_under || self.placing.seen.is_none() {
            self.placing.room = Motion::settled(taken);
        } else if self.placing.room.target() != taken {
            (self.placing.room).animate(taken, PANEL, at.now, at.is_calm);
        }
        if is_under {
            self.pose.stay_in_the_middle(at);
            return 0.0;
        }
        taken
    }

    /// Goes to the camera of the reference that was chosen, once the picture has its half of the view.
    pub(super) fn go_to_reference(&mut self, cx: &App) {
        let at = moment(cx);
        let shown = self.shown.as_ref().map(|shown| &shown.file);
        if let Some((file, stood)) = self.placing.goes_to.take()
            && shown == Some(&file)
        {
            self.pose.look_by(self.camera_of(&stood), at);
        }
    }

    /// The model that was framed last is about to have another size, for which the camera waits. One
    /// that is where the picture was taken from goes with the model: the picture lies on it all the same.
    pub(super) fn stay_in_the_reference(&mut self) {
        // The model may be on its way to the picture: it is known by its file.
        let file = &self.pose.file;
        let goes = self.placing.goes_to.as_ref();
        if self.guesting.is_there() || goes.is_some_and(|(to, _)| to == file) {
            return;
        }
        let Some(laying) = self.placing.on(file) else {
            return;
        };
        let is_by_hand = !self.pose.is_at_eye_level() && self.pose.named().is_none();
        let is_there = match laying.stood {
            Some(stood) => self.pose.is_seen_by(&self.camera_of(&stood)),
            // One that is not kept yet has the camera that it was laid with.
            None => laying.placed.way == Way::Over && is_by_hand,
        };
        if is_there {
            // What does not say the size it was for is said by the view.
            let said = laying.stood.filter(|stood| stood.scale.is_some());
            let stood = said.unwrap_or_else(|| self.pose.goes_to());
            self.placing.goes_to = Some((file.clone(), stood));
        }
    }

    /// How the view is shared with a picture that is beside the model. None when the model has all of it.
    pub(super) fn reference_cut(&self) -> Option<Cut> {
        let seen = self.placing.seen.as_ref()?;
        self.shown.as_ref()?;
        let share = seen.there.value(self.now) * seen.stand(self.now).beside;
        if share <= 0.0 {
            return None;
        }
        let aspect = self.pose.aspect();
        let left = (aspect - self.placing.room.value(self.now)).max(0.0);
        Some(Cut::new(aspect, left, 0.5, 1.0, share))
    }

    /// Where the picture goes in a view that is there, in pixels of the screen, and the size of that
    /// view.
    fn reference_area(&self, bounds: Bounds<Pixels>, window: &Window) -> Option<Want> {
        let seen = self.placing.seen.as_ref()?;
        let view = pixels(bounds, window);
        if view.0 == 0 || view.1 == 0 {
            return None;
        }
        let [width, height] = [view.0, view.1].map(f64::from);
        let room = f64::from(self.placing.room.value(self.now)) * height;
        let half = (width - room).max(0.0) / 2.0;
        let stand = seen.stand(self.now);
        let area = stand.area([width, height], half, seen.ratio());
        Some(Want { area, view })
    }

    /// Draws what the command line draws of the picture once nothing moves, else the reduced one.
    fn paint_reference(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(want) = self.reference_area(bounds, window) else {
            return;
        };
        let Some(seen) = &self.placing.seen else {
            return;
        };
        let is_moving = seen.is_moving(self.now) || self.placing.room.is_running(self.now);
        let is_still = !is_moving && self.placing.dragged.is_none();
        let origin = window.pixel_snap_point(bounds.origin);
        let scale = f64::from(window.scale_factor());
        let place = |at: [f64; 2], sides: [f64; 2]| {
            let [left, top, width, height] =
                [at[0], at[1], sides[0], sides[1]].map(|side| px((side / scale) as f32));
            Bounds::new(origin + point(left, top), size(width, height))
        };
        let exact = seen.exact.as_ref().filter(|(is_for, _)| *is_for == want);
        let drawn = match exact {
            Some((_, exact)) => exact.as_ref().map(|exact| {
                let sides = exact.image.size(0);
                let sides = [sides.width.0, sides.height.0].map(f64::from);
                (place(exact.at.map(f64::from), sides), exact.image.clone())
            }),
            None => seen.whole.clone().map(|whole| {
                let Area { middle, size } = want.area;
                let at = [0, 1].map(|axis| middle[axis] - size[axis] / 2.0);
                (place(at, size), whole)
            }),
        };
        if exact.is_none() && is_still {
            self.make_exact(want, cx);
        }
        if let Some((place, image)) = drawn {
            // Refused by the card, it is tried again at the next image.
            let _ = window.paint_image(place, place, Corners::default(), image, 0, false);
        }
    }

    /// Over the model: the half that is not its own, the picture, and what is said while it is moved.
    pub(super) fn reference_over(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_held = self.holds_reference();
        let held = fade("reference-held", is_held, HOVER, window, cx);
        self.now = moment(cx).now;
        let seen = self.placing.seen.as_ref()?;
        let shown = seen.there.value(self.now) * seen.stand(self.now).shown();
        let width = f32::from(self.hand.picture.size.width);
        let colors = palette(cx);
        let half = self.reference_cut().map(|cut| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .left(px(width * cut.line))
                .bg(colors.bg)
                .border_l_1()
                .border_color(colors.line2)
        });
        let view = cx.entity();
        let picture = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                view.update(cx, |view, cx| view.paint_reference(bounds, window, cx));
            },
        );
        let frame = self.reference_area(self.hand.picture, window);
        let frame = frame.filter(|_| held > 0.0).map(|Want { area, .. }| {
            let scale = f64::from(window.scale_factor());
            let side = |side: f64| px((side / scale) as f32);
            let [left, top] = [0, 1].map(|axis| area.middle[axis] - area.size[axis] / 2.0);
            // Not colours of the theme: one of the two is seen on any picture.
            div()
                .absolute()
                .left(side(left))
                .top(side(top))
                .w(side(area.size[0]))
                .h(side(area.size[1]))
                .border_1()
                .border_color(black().opacity(0.6))
                .opacity(held)
                .child(div().size_full().border_1().border_color(white()))
        });
        let hint = (held > 0.0).then(|| {
            let hint = floating(cx)
                .id("reference-hint")
                .role(Role::Status)
                .px(px(11.0))
                .py(px(4.0))
                .child("Drag to move the picture, wheel to make it larger")
                .test_support();
            div()
                .absolute()
                .bottom(px(16.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .opacity(held)
                .child(hint)
        });
        let over = div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(half)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(shown)
                    .child(picture.size_full()),
            )
            .children(frame)
            .children(hint);
        Some(over.into_any_element())
    }

    /// Where a file that is carried goes, over all the view.
    pub(super) fn drop_place(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_there = self.placing.is_dropping;
        let there = fade("reference-dropping", is_there, HOVER, window, cx);
        let name = self.shown.as_ref().map(|shown| shown.name.clone());
        let name = name.filter(|_| there > 0.0)?;
        let colors = palette(cx);
        let said = SharedString::from(format!("A reference for {name}"));
        let words = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(
                icon(Icon::Lucide("image"))
                    .size(px(22.0))
                    .text_color(colors.text),
            )
            .child(div().text_size(px(15.0)).child(said.clone()))
            .child(div().text_color(colors.mute).child("PNG, JPEG or WebP"));
        let place = div()
            .id("reference-drop")
            .role(Role::Status)
            .aria_label(said)
            .absolute()
            .inset(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .border_2()
            .border_dashed()
            .border_color(colors.text)
            .bg(colors.bg.opacity(0.74))
            .ui_text()
            .text_size(px(12.5))
            .text_color(colors.text)
            .opacity(there)
            .child(words)
            .test_support();
        Some(place.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_never_whole_on_the_card() {
        let photo = Photo {
            kind: "png",
            width: 5000,
            height: 40,
            rgba: vec![200; 5000 * 40 * 4],
        };
        let whole = whole_of(&photo).unwrap().size(0);
        assert_eq!((whole.width.0, whole.height.0), (1024, 8));
    }
}
