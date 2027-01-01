//! What the mode `Place` has over the picture: the ring of the piece that is chosen, or of several, with the
//! handle that turns them, why nothing moves, where the hand is, and which places stay when another tool wrote them.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, Icon, fade, space, toast};
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Context, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, Pixels, Point, Role, SharedString, StatefulInteractiveElement,
    Styled, Task, TestSupportExt, Window, black, div, point, px, quad, size, white,
};
use kassets_core::Model;
use kassets_core::by_hand::standing::Placer;
use kassets_core::glam::{Mat3, Vec2, Vec3};

use super::super::ModelView;
use super::beside::bounds_of;
use super::chosen::Chosen;
use super::{name_of, stood};
use crate::window::bar::{Droppable, Offered, Room};
use crate::window::said::floating;
use crate::window::sizes::{Framing, Seen};

/// How long a sentence stays once nothing is held.
const TOLD: Duration = Duration::from_secs(5);
/// Its width, and how far under the pointer it is.
const WIDTH: f32 = 340.0;
const UNDER: f32 = 18.0;
/// The most that it takes of the height, for it to stay in the picture.
const TALL: f32 = 60.0;

/// The ring is this much larger than its piece, as a share of it, and from so many metres to so many.
const WIDER: f32 = 0.2;
const LEAST: f32 = 0.02;
const MOST: f32 = 0.12;
/// Its sides, and how far over the foot of its piece it is, in metres.
const SIDES: usize = 48;
const OVER: f32 = 0.01;
// In pixels of the interface.
const LINE: f32 = 2.0;
const HALO: f32 = 4.0;
const GRIP: f32 = 12.0;
/// How far from the middle of the handle the pointer is on it.
const REACH: f32 = 10.0;

/// What the ring goes around.
struct Around {
    chosen: Arc<Chosen>,
    wide: f32,
    /// From the pivot of the piece that leads to the middle of the ring, when that piece is turned so.
    to: Vec3,
    turn: f64,
}

/// The ring of a piece, or of several, and its handle.
#[derive(Default)]
pub struct Grip {
    of: Option<Arc<Around>>,
    /// What it goes around is chosen in the mode. It is still seen while it goes away.
    is_there: bool,
    shown: f32,
    /// Its middle in the model, and its handle in the window, as they were last laid.
    middle: Option<Vec3>,
    at: Option<Point<Pixels>>,
}

impl Grip {
    pub fn is_at(&self, at: Point<Pixels>) -> bool {
        let handle = self.at.filter(|_| self.is_there);
        handle.is_some_and(|handle| {
            let away = at - handle;
            f32::from(away.x).hypot(f32::from(away.y)) <= REACH
        })
    }

    pub fn middle(&self) -> Option<Vec3> {
        self.middle
    }
}

/// Placed in the window, ready to be painted.
pub struct Ring {
    lines: Vec<[Vec2; 2]>,
    handle: Option<Vec2>,
    shown: f32,
}

impl Ring {
    pub fn paint(self, picture: Bounds<Pixels>, window: &mut Window) {
        let in_window = |at: Vec2| picture.origin + point(px(at.x), px(at.y));
        window.with_content_mask(Some(ContentMask { bounds: picture }), |window| {
            // Not colours of the theme: the background of the picture never changes.
            let strokes = [
                (HALO, black().opacity(0.35 * self.shown)),
                (LINE, white().opacity(self.shown)),
            ];
            for (width, colour) in strokes {
                let mut path = PathBuilder::stroke(px(width));
                for [from, to] in &self.lines {
                    path.move_to(in_window(*from));
                    path.line_to(in_window(*to));
                }
                // A line without a length is not one.
                if let Some(path) = path.build().ok().filter(|_| !self.lines.is_empty()) {
                    window.paint_path(path, colour);
                }
            }
            if let Some(handle) = self.handle {
                window.paint_quad(quad(
                    Bounds::centered_at(in_window(handle), size(px(GRIP), px(GRIP))),
                    px(GRIP / 2.0),
                    white().opacity(self.shown),
                    px(1.5),
                    black().opacity(0.9 * self.shown),
                    BorderStyle::default(),
                ));
            }
        });
    }
}

/// How far from the vertical of its pivot a part reaches, with all that it holds, and how far under it.
fn reach(model: &Model, part: usize) -> Option<(f32, f32)> {
    let pivot = model.parts.get(part)?.world.w_axis.truncate();
    let mut is_in = vec![false; model.parts.len()];
    let (mut wide, mut low) = (0.0_f32, f32::INFINITY);
    for (at, it) in model.parts.iter().enumerate() {
        // Each part comes after the one that holds it.
        is_in[at] = at == part || it.parent.is_some_and(|holder| is_in[holder]);
        let Some(mesh) = it.mesh.filter(|_| is_in[at]) else {
            continue;
        };
        for surface in &model.meshes[mesh].surfaces {
            for corner in &surface.positions {
                let away = it.world.transform_point3(*corner) - pivot;
                wide = wide.max(Vec2::new(away.x, away.z).length());
                low = low.min(away.y);
            }
        }
    }
    (low.is_finite() && wide > 0.0).then_some((wide, low))
}

impl Around {
    /// `placer` is of this model.
    fn new(chosen: Arc<Chosen>, model: &Model, placer: &Placer) -> Option<Self> {
        let (part, key) = chosen.pieces.first()?;
        let (wide, to, turn) = if chosen.pieces.len() == 1 {
            let (wide, low) = reach(model, *part)?;
            (wide, Vec3::Y * low, 0.0)
        } else {
            let puts = placer.put(&chosen.there).ok()?;
            let parts: Vec<usize> = chosen.pieces.iter().map(|(part, _)| *part).collect();
            let bounds = bounds_of(model, &puts, &parts)?;
            let pivot = |part: usize| {
                let moved = puts.moved.iter().find(|put| put.part == part);
                let world = moved.map_or(model.parts.get(part)?.world, |put| put.world);
                Some(world.w_axis.truncate())
            };
            // What they turn around, as `Load::turned` has it, on the foot of them all.
            let pivots = parts.iter().map(|part| pivot(*part));
            let pivots: Vec<Vec3> = pivots.collect::<Option<_>>()?;
            let middle = pivots.iter().sum::<Vec3>() / pivots.len() as f32;
            let middle = middle.with_y(bounds.min.y);
            let (_, turn) = stood(placer, &chosen.there, key)?;
            // As far as the farthest corner of the box around them.
            let far = (middle - bounds.min).max(bounds.max - middle);
            let wide = Vec2::new(far.x, far.z).length();
            (wide, middle - pivots[0], turn)
        };
        Some(Self {
            wide: wide + (wide * WIDER).clamp(LEAST, MOST),
            chosen,
            to,
            turn,
        })
    }

    /// Whether it is still around these. One piece has the same ring wherever it is, and several do as long as
    /// they move together.
    fn is_of(&self, chosen: &Arc<Chosen>, is_moved: bool) -> bool {
        let is_same = self.chosen.read == chosen.read && self.chosen.pieces == chosen.pieces;
        Arc::ptr_eq(&self.chosen, chosen) || (is_same && (is_moved || chosen.pieces.len() == 1))
    }
}

/// Why nothing moves, or what has to be known.
#[derive(Default)]
pub struct Told {
    words: SharedString,
    /// Where the pointer was. None for a key: it is then over the picture.
    at: Option<Point<Pixels>>,
    is_there: bool,
    _timer: Option<Task<()>>,
}

impl Told {
    pub fn hush(&mut self) {
        self.is_there = false;
        self._timer = None;
    }

    /// It is there until something else is said, or nothing.
    pub fn stay(&mut self) {
        self._timer = None;
    }
}

impl ModelView {
    pub(super) fn say_by_hand(
        &mut self,
        words: impl Into<SharedString>,
        at: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let timer = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(TOLD).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.by_hand.told.hush();
                cx.notify();
            });
        });
        self.by_hand.told = Told {
            words: words.into(),
            at,
            is_there: true,
            _timer: Some(timer),
        };
        cx.notify();
    }

    /// Says these one after the other, when there is something to say.
    pub(super) fn say_these(
        &mut self,
        words: [Option<String>; 2],
        at: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let words: Vec<String> = words.into_iter().flatten().collect();
        if !words.is_empty() {
            self.say_by_hand(words.join(". "), at, cx);
        }
    }

    /// What is said where the hand is, or was.
    #[cfg(test)]
    pub fn told_by_hand(&self) -> Option<&str> {
        let told = &self.by_hand.told;
        told.is_there.then_some(&*told.words)
    }

    /// Finds, before each image, what the ring goes around.
    pub(super) fn settle_grip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = match self.is_placing() && !self.is_stale() {
            true => self.chosen_to_place(),
            false => None,
        };
        let is_moved = self.is_piece_held() || self.by_hand.glide.is_some();
        let ringed = chosen.and_then(|chosen| {
            let known = self.by_hand.grip.of.clone();
            let known = known.filter(|known| known.is_of(&chosen, is_moved));
            known.or_else(|| {
                let placer = self.placer()?;
                let read = self.shown.as_ref()?.read.as_ref()?;
                Some(Arc::new(Around::new(chosen, &read.model, &placer)?))
            })
        });
        // `place-ring` is that of the title of the section, and one name is one fade: the two would undo each
        // other at each image.
        let shown = fade("place-around", ringed.is_some(), HOVER, window, cx);
        let grip = &mut self.by_hand.grip;
        grip.is_there = ringed.is_some();
        grip.of = ringed.or(grip.of.take()).filter(|_| shown > 0.0);
        grip.shown = shown;
        if grip.of.is_none() {
            (grip.middle, grip.at) = (None, None);
        }
    }

    /// Lays the ring over a picture that is there in the window.
    pub(in crate::window::view) fn lay_ring(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Option<Ring> {
        let around = self.by_hand.grip.of.clone()?;
        let (part, key) = around.chosen.pieces.first()?;
        let part = *part;
        // It is where the moment of this image puts its piece.
        self.pose_card();
        let shown = self
            .shown
            .as_ref()
            .filter(|shown| shown.read_id() == around.chosen.read)?;
        let model = shown.read.as_ref()?.model.clone();
        let moved = self.card.as_ref()?.moved(shown.id(), part);
        let world = moved.unwrap_or(model.parts.get(part)?.world);

        let placer = self.placer()?;
        let pieces = self.pieces_at(self.now)?;
        let (_, turn) = stood(&placer, &pieces, key)?;
        let is_mirrored = placer.way_back(part)?.determinant() < 0.0;
        let side = if is_mirrored { -1.0 } else { 1.0 };
        // The middle of several goes around with the one that leads.
        let since = ((turn - around.turn) * side).to_radians();
        let to = Mat3::from_rotation_y(since as f32) * around.to;
        let middle = world.w_axis.truncate() + to + Vec3::Y * OVER;
        let turn = turn * side;

        let framing = Framing::new(self.pose.seen(self.now), bounds.size, self.taken(window));
        let seen = Seen::new(&framing);
        let growth = self.growth(self.now);
        let grown = |place: Vec3| growth.to + (place - growth.from) * growth.by;
        let at =
            |angle: f32| grown(middle + Vec3::new(angle.sin(), 0.0, angle.cos()) * around.wide);
        let side = std::f32::consts::TAU / SIDES as f32;
        let lines = (0..SIDES).filter_map(|rank| {
            let from = rank as f32 * side;
            seen.line(at(from), at(from + side))
        });
        let lines = lines.collect();
        let handle = seen.at(at((turn as f32).to_radians()));
        let grip = &mut self.by_hand.grip;
        grip.middle = Some(middle);
        grip.at = handle.map(|at| bounds.origin + point(px(at.x), px(at.y)));
        Some(Ring {
            lines,
            handle,
            shown: grip.shown,
        })
    }

    /// Where the handle of the ring is in the window.
    #[cfg(test)]
    pub fn ring_handle(&self) -> Option<Point<Pixels>> {
        let grip = &self.by_hand.grip;
        grip.at.filter(|_| grip.is_there)
    }

    /// Why nothing moves, where the hand is, or to be put among what is said over the picture: whether it is.
    pub(in crate::window::view) fn told_over(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(bool, AnyElement)> {
        let told = &self.by_hand.told;
        let there = fade("place-told-there", told.is_there, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let words = told.words.clone();
        let picture = self.hand.picture;
        let free = f32::from(picture.size.width) - self.taken(window);
        let from = told.at.map(|at| at - picture.origin);
        let card = floating(cx)
            .id("place-told")
            .role(Role::Status)
            .aria_label(words.clone())
            .max_w(px(WIDTH))
            .px(px(12.0))
            .py(px(7.0))
            .child(div().min_w_0().child(words))
            .test_support();
        let Some(at) = from else {
            let card = div().max_w_full().opacity(there).child(card);
            return Some((true, card.into_any_element()));
        };
        let highest = f32::from(picture.size.height) - TALL;
        let top = (f32::from(at.y) + UNDER).min(highest);
        let edge = f32::from(space::MD);
        let left = f32::from(at.x) - WIDTH / 2.0;
        let left = left.min(free - WIDTH - edge).max(edge);
        let place = div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(WIDTH))
            .flex()
            .justify_center()
            .opacity(there)
            .child(card);
        Some((false, place.into_any_element()))
    }

    /// The places were changed on the disk by something else, and those of the hand are not saved: which of
    /// the two stay is asked over the picture, unless it is over their text.
    pub(in crate::window::view) fn disputed_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let file = self.places_file();
        let draft = file.as_ref().and_then(|file| self.draft_of(file));
        let is_disputed = draft.is_some_and(|draft| draft.is_disputed());
        let is_beside = self.has_panel() && self.is_script_side();
        let is_disputed = is_disputed && !self.is_join_awaited();
        let is_asked = is_disputed && !is_beside;
        let there = fade("places-moved-there", is_asked, HOVER, window, cx);
        let file = file.filter(|_| there > 0.0)?;
        if is_disputed {
            let why = self.why_disputed(&file);
            let why = why.map(|why| format!(": {why}")).unwrap_or_default();
            // It is still read while it goes away.
            self.by_hand.disputed = format!("{} changed on the disk{why}", name_of(&file)).into();
        }
        let title = self.by_hand.disputed.clone();
        let taken = file.clone();
        let stops = ["places-take", "places-mine"].map(|id| self.by_hand.button(id, cx));
        let take = Button::secondary("places-take", "Take it")
            .track_focus(&stops[0])
            .tooltip("What was placed here comes back with Ctrl Z")
            .disabled(!is_asked)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.answer_places(&taken, false, cx);
                // The button goes away: the keys are for the picture again.
                window.focus(&view.focus, cx);
            }));
        let mine = Button::secondary("places-mine", "Keep mine")
            .track_focus(&stops[1])
            .disabled(!is_asked)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.answer_places(&file, true, cx);
                window.focus(&view.focus, cx);
            }));
        let card = floating(cx)
            .id("places-moved")
            .role(Role::Status)
            .aria_label(title.clone())
            .items_center()
            .flex_wrap()
            .max_w_full()
            .py(px(8.0))
            .pl(px(13.0))
            .pr(px(9.0))
            // What is done on it is not done on the picture.
            .occlude()
            .child(toast::uncovered("places-uncovered"))
            .child(div().min_w_0().mr(space::SM).child(title))
            .child(take)
            .child(mine)
            .test_support();
        Some(div().opacity(there).child(card).into_any_element())
    }

    /// `Place`, in the bar, for a model whose pieces can be placed. In the mode, what puts one more down is
    /// beside it.
    pub(in crate::window::view) fn place_button(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Droppable> {
        let put = self.put_button(window, cx);
        let stop = self.by_hand.button("place-mode", cx);
        let view = cx.weak_entity();
        self.can_place().then(|| {
            let button = Button::choice("place-mode", "Place", self.by_hand.is_on)
                .icon_only(self.folded().has_no_name())
                .leading(Icon::Lucide("move"))
                .tooltip("Move the pieces by hand (G)")
                .track_focus(&stop)
                .on_click(cx.listener(|view, _, _, cx| view.turn_place(cx)));
            let both = div().flex_none().flex().items_center().gap(px(2.0));
            let offered = Offered {
                id: "place-mode",
                word: "Place",
                key: "G".into(),
                is_on: Some(self.by_hand.is_on),
                why_not: None,
                act: Rc::new(move |_: &mut Window, cx: &mut App| {
                    // The view may be closed.
                    let _ = view.update(cx, |view, cx| view.turn_place(cx));
                }),
            };
            Droppable {
                offered,
                button: both.child(button).children(put).into_any_element(),
                room: Room::Least,
            }
        })
    }
}
