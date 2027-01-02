//! The model beside what covers the right of the picture, the panel of its parts.
//!
//! The picture slides and the camera stays: it still turns around the model, a view is still the
//! one of `ka render`, and what is kept of a pose is what the user made of it. Only a model that is
//! too wide for the place that is left is seen from a little further, and that is not kept either.

use std::time::{Duration, Instant};

use gpui_design_system::motion::{COVER, Motion, PANEL};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::{Moment, OPENS_WITH, Pose, ROOM, keep_above};

// The lengths below, as all those of this file, are in shares of the height of the picture.
/// Between a model that glides and the edges of the place that is left.
const AIR: f32 = 0.03;
/// What may be under the panel. Less than that of the box of a model is nothing of the model.
const CUT: f32 = 0.012;
/// The least width that is worth a move.
const LEAST: f32 = 0.3;

/// Where the model is in the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    /// Where the camera puts it.
    Home,
    /// Where the hand left it.
    Held,
    /// Out of what would cut it, as near as it can be to where it was.
    Clear,
    /// In the middle of what is left, as a view is in the middle of the picture.
    Framed,
    /// Where the camera puts it, until something covers the picture: then framed. A view that comes back
    /// from the disk, whose model and panel come after it.
    Framing,
}

#[derive(Clone, Debug)]
pub(super) struct Aside {
    /// The width of what covers the right of the picture. None is 0.
    taken: f32,
    /// The shape of the picture when that was said.
    aspect: f32,
    pub(super) place: Place,
    /// How far to the right the picture is when nothing covers it.
    pub(super) home: f32,
    /// How far it is when a hand gives the model other shapes, while it is out of what would cut it:
    /// it goes further from there only, and does not come back for a narrower shape.
    kept: Option<f32>,
    across: Motion,
    /// The distance of the camera is multiplied by it.
    back: Motion,
}

impl Default for Aside {
    fn default() -> Self {
        Self {
            taken: 0.0,
            aspect: 1.0,
            place: Place::Home,
            home: 0.0,
            kept: None,
            across: Motion::settled(0.0),
            back: Motion::settled(1.0),
        }
    }
}

impl Aside {
    pub fn is_moving(&self, now: Instant) -> bool {
        self.across.is_running(now) || self.back.is_running(now)
    }

    pub fn back(&self, now: Instant) -> f32 {
        self.back.value(now)
    }

    /// The hand has the camera: the picture stays where it is now, whatever covers it.
    pub fn hold(&mut self, now: Instant) {
        self.home = self.across.value(now);
        self.across = Motion::settled(self.home);
        self.back = Motion::settled(1.0);
        self.place = Place::Held;
    }

    /// The model has another shape: it stays where it is, if it is out of what would cut it.
    pub(super) fn keep(&mut self) {
        if self.place == Place::Clear {
            self.kept = Some(self.across.target());
        }
    }

    /// Goes where it has to be from where another one is.
    pub fn come_from(&mut self, other: &Self, at: Moment) {
        for (motion, from) in [
            (&mut self.across, &other.across),
            (&mut self.back, &other.back),
        ] {
            let to = motion.target();
            *motion = Motion::settled(from.value(at.now));
            motion.animate(to, COVER, at.now, at.is_calm);
        }
    }

    /// Whether the model is only there for what covers the picture.
    fn is_moved(&self) -> bool {
        matches!(self.place, Place::Clear | Place::Framed)
    }
}

impl Pose {
    /// How far to the right the picture is, in shares of its height.
    pub fn across(&self, now: Instant) -> f32 {
        self.aside.across.value(now)
    }

    /// The camera of the picture and how far to the right the picture is. [`Self::camera`] is the
    /// one of the user, which is kept.
    pub fn seen(&self, now: Instant) -> (Camera, f32) {
        let mut camera = self.camera(now);
        let back = self.aside.back(now);
        if back != 1.0 {
            let lowest = self.lowest().min(camera.eye().y);
            camera.distance *= back;
            keep_above(lowest, &mut camera);
        }
        (camera, self.across(now))
    }

    /// Whether the picture shows a place beside what covers it, this share of its half height from its
    /// edges at least.
    #[cfg(test)]
    pub fn shows(&self, place: Vec3, margin: f32, now: Instant) -> bool {
        let (camera, across) = self.seen(now);
        let [right, up, back] = camera.axes();
        let away = place - camera.eye();
        let half = -away.dot(back) * (camera.field_of_view.to_radians() / 2.0).tan();
        // In halves of the height of the picture, from its middle.
        let (x, y) = (away.dot(right) / half + 2.0 * across, away.dot(up) / half);
        let aspect = self.aspect;
        let end = aspect - 2.0 * self.aside.taken;
        half > 0.0 && y.abs() <= 1.0 - margin && x >= margin - aspect && x <= end - margin
    }

    /// Says how much of the right of the picture is covered. A model that this would cut glides
    /// beside it, and comes back once nothing is there.
    pub fn leave_room(&mut self, taken: f32, at: Moment) {
        let comes = (taken > 0.0) != (self.aside.taken > 0.0);
        let is_sized = (taken, self.aspect) != (self.aside.taken, self.aside.aspect);
        if comes || is_sized {
            self.aside.kept = None;
        } else if self.is_held() {
            return;
        }
        let mut over = if comes { PANEL } else { Duration::ZERO };
        if self.cover(taken, comes || is_sized && self.aside.place == Place::Home) {
            over = PANEL;
        }
        self.glide(over, at);
    }

    /// The same, when what covers it slides to another width: the model glides with it.
    pub fn slide_room(&mut self, taken: f32, at: Moment) {
        self.aside.kept = None;
        self.cover(taken, true);
        self.glide(PANEL, at);
    }

    /// The model comes with what covers the picture: it is beside it at once.
    pub fn come_beside(&mut self, taken: f32) {
        self.cover(taken, true);
        self.jump();
    }

    /// Another part is chosen: a model that the hand put under the panel comes out of it.
    pub fn look_again(&mut self, at: Moment) {
        if self.cover(self.aside.taken, true) {
            self.glide(PANEL, at);
        }
    }

    /// Its shape is another one: it glides out of what cuts it now.
    pub(super) fn clear(&mut self, at: Moment) {
        self.cover(self.aside.taken, true);
        self.glide(PANEL, at);
    }

    /// Its view goes in the middle of what is left, as when it was asked for, once what covers the
    /// picture is known. Not the view that a model opens with by itself, which nothing kept tells from the
    /// same one asked by its name: that one is as the camera puts it, as when it was first seen.
    pub(super) fn frame_when_covered(&mut self) {
        if self.free.named.is_some_and(|view| view != OPENS_WITH) {
            self.aside.place = Place::Framing;
        }
    }

    /// Is beside the same thing as another pose, at once.
    pub fn share_room(&mut self, other: &Self) {
        self.has_grown();
        self.share_company(other);
        let taken = other.aside.taken;
        self.cover(taken, (taken > 0.0) != (self.aside.taken > 0.0));
        self.jump();
    }

    /// Another model is there: it is at once where it has to be.
    pub(super) fn place_anew(&mut self) {
        (self.aside.home, self.aside.place) = (0.0, Place::Home);
        self.cover(self.aside.taken, true);
        self.jump();
    }

    /// What is seen was framed again: the model is out of what would cut it, from the middle.
    pub(super) fn place_again(&mut self, over: Duration, at: Moment) {
        self.aside.home = 0.0;
        if self.aside.place != Place::Framed {
            self.aside.place = Place::Home;
            self.cover(self.aside.taken, true);
        }
        self.glide(over, at);
    }

    /// The whole model goes in the middle of what is left.
    pub(super) fn place_framed(&mut self, over: Duration, at: Moment) {
        self.aside.home = 0.0;
        self.aside.place = match self.left() {
            Some(_) => Place::Framed,
            None => Place::Home,
        };
        self.glide(over, at);
    }

    /// Goes where the model has to be, if it does not go there already.
    pub(super) fn glide(&mut self, over: Duration, at: Moment) {
        if self.is_waiting() {
            // With the camera, once the model has its size.
            return;
        }
        let (across, back) = self.aim();
        for (motion, to) in [
            (&mut self.aside.across, across),
            (&mut self.aside.back, back),
        ] {
            if motion.target() != to {
                motion.animate(to, over, at.now, at.is_calm);
            }
        }
    }

    pub(super) fn jump(&mut self) {
        let (across, back) = self.aim();
        self.aside.across = Motion::settled(across);
        self.aside.back = Motion::settled(back);
    }

    /// Keeps what covers the picture and, when `decides`, whether the model has to leave it. Once
    /// it has to, that holds as long as something is there: at the limit, nothing shakes. Whether
    /// it has to from now on.
    fn cover(&mut self, taken: f32, decides: bool) -> bool {
        (self.aside.taken, self.aside.aspect) = (taken, self.aspect);
        if self.aside.place == Place::Framing && self.left().is_some() {
            self.aside.place = Place::Framed;
        }
        if taken <= 0.0 && self.aside.is_moved() {
            self.aside.place = Place::Home;
        }
        let is_cut = decides && !self.aside.is_moved() && self.is_cut();
        if is_cut {
            (self.aside.place, self.aside.kept) = (Place::Clear, None);
        }
        is_cut
    }

    /// The two sides of what is left of the picture, from its middle. None when nothing covers it,
    /// or nearly all is.
    pub(super) fn left(&self) -> Option<[f32; 2]> {
        let Aside { taken, aspect, .. } = self.aside;
        let is_of_use = taken > 0.0 && aspect - taken >= LEAST;
        is_of_use.then_some([-aspect / 2.0, aspect / 2.0 - taken])
    }

    /// Whether what covers the picture cuts a model that is whole without it. One that the picture
    /// cuts already is looked at from close: it stays.
    fn is_cut(&self) -> bool {
        let Some(([start, end], [first, last])) = self.left().zip(self.sides(&self.wanted()))
        else {
            return false;
        };
        let home = self.aside.home;
        let whole = end + self.aside.taken;
        last + home > end + CUT && last + home <= whole + CUT && first + home >= start - CUT
    }

    /// Whether all of the model is in the picture, the panel left aside.
    pub(super) fn is_whole(&self) -> bool {
        self.holds(&self.wanted(), &self.both())
    }

    /// The same for a camera, and for the box of all that has to be seen.
    pub(super) fn holds(&self, camera: &Camera, both: &Bounds) -> bool {
        let [right, up, back] = camera.axes();
        let eye = camera.eye();
        let seen = (camera.field_of_view.to_radians() / 2.0).tan();
        let aspect = self.part_of(self.aspect);
        let across = if self.is_beside() {
            0.0
        } else {
            self.aside.home
        };
        (0..8).all(|corner| {
            let pick = |axis: usize| [both.min, both.max][corner >> axis & 1][axis];
            let away = Vec3::new(pick(0), pick(1), pick(2)) - eye;
            let half = -away.dot(back) * seen;
            half > 0.0
                && away.dot(up).abs() <= half
                && (away.dot(right) + 2.0 * across * half).abs() <= half * aspect
        })
    }

    /// The two sides of the box of what is there, from the middle of the picture of a camera. None
    /// when the camera is in it.
    fn sides(&self, camera: &Camera) -> Option<[f32; 2]> {
        let around = self.around();
        let [right, _, back] = camera.axes();
        let eye = camera.eye();
        // The height of what is seen at one metre.
        let seen = 2.0 * (camera.field_of_view.to_radians() / 2.0).tan();
        let (mut first, mut last) = (f32::INFINITY, f32::NEG_INFINITY);
        for corner in 0..8 {
            let pick = |axis: usize| [around.min, around.max][corner >> axis & 1][axis];
            let away = Vec3::new(pick(0), pick(1), pick(2)) - eye;
            let depth = -away.dot(back);
            if depth <= camera.distance * 1e-3 {
                return None;
            }
            let across = away.dot(right) / (depth * seen);
            (first, last) = (first.min(across), last.max(across));
        }
        if self.has_sizes {
            // Their lines are around it.
            let more = (last - first) * (ROOM - 1.0) / 2.0;
            (first, last) = (first - more, last + more);
        }
        Some([first, last])
    }

    /// The same for two models beside each other: what is between them is in the middle of what is
    /// left, wherever the hand puts them.
    fn aim_beside(&self) -> (f32, f32) {
        let Some([start, end]) = self.left() else {
            return (0.0, 1.0);
        };
        let is_held = self.is_at_eye_level || self.aside.place == Place::Held;
        let distance = |aspect| self.framed_in(aspect).0.distance;
        let back = match is_held {
            true => 1.0,
            false => distance(end - start) / distance(self.aside.aspect),
        };
        ((start + end) / 2.0, back)
    }

    /// How far to the right the picture has to be, and by how much the distance is multiplied.
    fn aim(&self) -> (f32, f32) {
        if self.is_beside() {
            return self.aim_beside();
        }
        let home = (self.aside.home, 1.0);
        let Some([start, end]) = self.left().filter(|_| self.aside.is_moved()) else {
            return home;
        };
        if self.aside.place == Place::Framed {
            let distance = |aspect| self.framed_in(aspect).0.distance;
            // At eye level, the numbers hold the distance. Near a part, the camera is where it sees it, in
            // the width that is left: farther, it could be behind a wall.
            let back = match self.is_at_eye_level || self.near.is_some() {
                true => 1.0,
                false => distance(end - start) / distance(self.aside.aspect),
            };
            return ((start + end) / 2.0, back);
        }
        let (start, end) = (start + AIR, end - AIR);
        let camera = self.wanted();
        let Some([mut first, mut last]) = self.sides(&camera) else {
            return home;
        };
        if last - first <= end - start {
            let from = self.aside.kept.unwrap_or(self.aside.home);
            let across = from.min(end - last).max(start - first);
            return (across, 1.0);
        }
        let mut back = 1.0;
        if !self.is_at_eye_level {
            // What is near gets smaller faster than what is far: it is not found at once.
            for _ in 0..8 {
                back *= (last - first) / (end - start);
                let mut further = camera;
                further.distance *= back;
                keep_above(self.lowest(), &mut further);
                let Some(sides) = self.sides(&further) else {
                    return home;
                };
                [first, last] = sides;
            }
        }
        ((start + end - first - last) / 2.0, back)
    }
}

#[cfg(test)]
mod tests {
    use gpui_design_system::motion::HOVER;
    use kassets_render::View;

    use super::*;
    use crate::window::pose::Act;

    /// Of the height of the picture, and what a panel takes of it.
    const PANEL_WIDTH: f32 = 0.45;

    fn at() -> Moment {
        Moment {
            now: Instant::now(),
            is_calm: false,
        }
    }

    fn after(at: Moment, time: Duration) -> Moment {
        Moment {
            now: at.now + time,
            ..at
        }
    }

    fn sofa() -> Bounds {
        Bounds {
            min: Vec3::ZERO,
            max: Vec3::new(1.2, 0.9, 0.8),
        }
    }

    fn pose(aspect: f32, at: Moment) -> Pose {
        let mut pose = Pose::default();
        pose.show(sofa());
        pose.shape(aspect);
        pose.leave_room(0.0, at);
        pose
    }

    #[test]
    fn at_the_limit_nothing_shakes() {
        let at = at();
        let mut pose = pose(2.4, at);
        pose.leave_room(PANEL_WIDTH, at);
        assert_eq!(pose.across(at.now), 0.0);
        // Narrower and narrower, until it would be cut.
        let mut aspect = 2.4;
        while pose.aside.place == Place::Home {
            aspect -= 0.01;
            assert!(aspect > 1.0, "it is never cut");
            pose.shape(aspect);
            pose.leave_room(PANEL_WIDTH, at);
        }
        let at = after(at, PANEL);
        // Around that width, it goes with the edge of the panel and no further.
        let mut last = pose.across(at.now);
        assert!((-0.1..0.0).contains(&last), "{last}");
        for step in 0..200 {
            let aspect = aspect + (step as f32 * 0.7).sin() * 0.01;
            pose.shape(aspect);
            pose.leave_room(PANEL_WIDTH, at);
            assert_eq!(pose.aside.place, Place::Clear);
            assert!(!pose.is_moving(at.now));
            let across = pose.across(at.now);
            assert!((across - last).abs() <= 0.011, "{last} then {across}");
            last = across;
        }
    }

    #[test]
    fn it_is_beside_the_panel_whatever_the_width() {
        for (view, aspect) in View::ALL
            .into_iter()
            .flat_map(|v| [(v, 0.9), (v, 1.2), (v, 1.7)])
        {
            for has_sizes in [false, true] {
                let at = at();
                let mut pose = pose(aspect, at);
                pose.act(Act::Look(view), Duration::ZERO, at);
                if has_sizes {
                    pose.act(Act::Sizes, Duration::ZERO, at);
                }
                let before = pose.seen(at.now);
                pose.leave_room(PANEL_WIDTH, at);
                let at = after(at, PANEL);
                let (camera, across) = pose.seen(at.now);
                assert_eq!((camera.yaw, camera.pitch), (before.0.yaw, before.0.pitch));
                assert!(camera.distance >= before.0.distance);
                let [first, last] = pose.sides(&camera).unwrap().map(|side| side + across);
                let edge = aspect / 2.0 - PANEL_WIDTH;
                assert!(first > -aspect / 2.0, "{view:?} {aspect}: {first}");
                assert!(last <= edge + CUT, "{view:?} {aspect}: {last}, not {edge}");

                pose.leave_room(0.0, at);
                assert!(pose.is_moving(at.now) || pose.seen(at.now) == before);
                let at = after(at, PANEL);
                assert!(!pose.is_moving(at.now));
                assert_eq!(pose.seen(at.now), before);
            }
        }
    }

    #[test]
    fn the_hand_stops_the_glide_where_it_is() {
        let toward = [0.0, 0.0];
        let acts = [
            Act::Turn(5.0, 0.0),
            Act::Move(0.1, 0.0),
            Act::Closer { steps: 1.0, toward },
        ];
        for (act, over) in acts
            .into_iter()
            .flat_map(|a| [(a, Duration::ZERO), (a, HOVER)])
        {
            let at = at();
            let mut pose = pose(1.2, at);
            pose.leave_room(PANEL_WIDTH, at);
            let at = after(at, PANEL / 4);
            let (camera, across) = pose.seen(at.now);
            assert!(across < 0.0 && camera.distance > pose.camera(at.now).distance);
            pose.act(act, over, at);
            assert_eq!(pose.across(at.now), across);
            if !over.is_zero() {
                // Without a jump.
                let start = pose.seen(at.now).0;
                assert!((start.distance / camera.distance - 1.0).abs() < 1e-5);
            }
            let at = after(at, PANEL);
            // The next image, and the end of the panel, leave it there.
            let held = pose.seen(at.now);
            for taken in [PANEL_WIDTH, 0.0] {
                pose.leave_room(taken, at);
                assert!(!pose.is_moving(at.now));
                assert_eq!(pose.seen(at.now), held, "{act:?}");
            }
            assert_eq!(pose.camera(at.now), held.0);
        }
    }

    #[test]
    fn a_panel_that_gets_wider_pushes_the_model_and_gives_it_back() {
        let at = at();
        // The script leaves less than the model takes in the middle.
        let wide = 0.9;
        let mut pose = pose(1.9, at);
        pose.leave_room(PANEL_WIDTH, at);
        let at = after(at, PANEL);
        let (beside, camera) = (pose.seen(at.now), pose.camera(at.now));
        pose.slide_room(wide, at);
        // Without a jump, and at the pace of the panel.
        assert!(pose.is_moving(at.now));
        assert!((pose.across(at.now) - beside.1).abs() < 1e-5);
        let end = after(at, PANEL);
        assert!(!pose.is_moving(end.now));
        assert_ne!(pose.seen(end.now), beside);
        assert_eq!(pose.camera(end.now), camera);
        // A window that changes its size does not slide.
        pose.leave_room(wide - 0.05, end);
        assert!(!pose.is_moving(end.now));

        pose.slide_room(PANEL_WIDTH, end);
        let back = after(end, PANEL);
        assert_eq!(pose.seen(back.now), beside);
        assert_eq!(pose.camera(back.now), camera);
    }

    #[test]
    fn a_narrower_shape_stays_where_the_panel_pushed_the_model() {
        let at = at();
        let mut pose = pose(1.7, at);
        let mut aspect = 1.7;
        while pose.aside.place == Place::Home {
            aspect -= 0.01;
            pose.shape(aspect);
            pose.leave_room(PANEL_WIDTH, at);
        }
        let at = after(at, PANEL);
        let pushed = pose.seen(at.now);
        assert!(pushed.1 < 0.0);
        let narrow = Bounds {
            max: Vec3::new(0.8, 0.9, 0.8),
            ..sofa()
        };
        let goes = |pose: &mut Pose, bounds| {
            pose.hold(bounds);
            pose.leave_room(PANEL_WIDTH, at);
            assert_eq!(pose.seen(at.now), pushed, "under the hand");
            pose.step_back(at);
            for time in [Duration::ZERO, PANEL / 2, PANEL * 2] {
                let at = after(at, time);
                pose.leave_room(PANEL_WIDTH, at);
                assert_eq!(pose.across(at.now), pushed.1, "{time:?} after");
            }
        };
        goes(&mut pose, narrow);
        // As wide as before, it is where it was.
        goes(&mut pose, sofa());
        goes(&mut pose, narrow);
        // Without the panel, it comes back.
        pose.leave_room(0.0, at);
        assert_eq!(pose.across(after(at, PANEL).now), 0.0);
    }

    #[test]
    fn a_model_that_is_looked_at_from_close_stays() {
        let at = at();
        let mut pose = pose(1.7, at);
        let toward = [0.0, 0.0];
        pose.act(Act::Closer { steps: 6.0, toward }, Duration::ZERO, at);
        let before = pose.seen(at.now);
        pose.leave_room(PANEL_WIDTH, at);
        pose.look_again(at);
        assert!(!pose.is_moving(at.now));
        assert_eq!(pose.seen(at.now), before);
    }

    #[test]
    fn at_eye_level_the_numbers_hold_the_distance() {
        let at = at();
        let mut pose = pose(1.2, at);
        pose.act(Act::EyeLevel, Duration::ZERO, at);
        let before = pose.seen(at.now);
        pose.leave_room(PANEL_WIDTH, at);
        let at = after(at, PANEL);
        let (camera, across) = pose.seen(at.now);
        assert_eq!(camera, before.0);
        assert!(across < 0.0, "{across}");
        // Turned by the hand, it is still beside the panel, and comes back.
        pose.act(Act::Turn(30.0, 0.0), Duration::ZERO, at);
        pose.leave_room(0.0, at);
        assert_eq!(pose.across(after(at, PANEL).now), 0.0);
    }

    #[test]
    fn a_tab_opened_again_from_the_top_is_in_the_middle() {
        let at = at();
        let mut asked = pose(1.6, at);
        asked.leave_room(PANEL_WIDTH, at);
        asked.act(Act::Look(View::Top), Duration::ZERO, at);
        let (camera, across) = asked.seen(at.now);
        assert!(across < 0.0, "{across}");
        let look = asked.look(&asked.file);
        // At the next start, the panel comes with the model. In a tab that is shown again after another one,
        // it is there first, while the model is not.
        for is_there in [false, true] {
            let mut again = Pose::of(&look, asked.file.clone());
            again.shape(1.6);
            match is_there {
                true => again.share_room(&asked),
                false => again.share_room(&pose(1.6, at)),
            }
            again.reshape(sofa());
            match is_there {
                true => again.leave_room(PANEL_WIDTH, at),
                false => again.come_beside(PANEL_WIDTH),
            }
            let (seen, beside) = again.seen(after(at, PANEL).now);
            assert!(
                (beside - across).abs() < 1e-5,
                "{is_there}: {beside}, not {across}"
            );
            assert!((seen.distance - camera.distance).abs() < 1e-4, "{is_there}");
        }
    }

    #[test]
    fn a_tab_opened_again_in_the_view_it_opens_with_is_where_the_camera_puts_it() {
        let at = at();
        let mut usual = pose(1.6, at);
        usual.leave_room(PANEL_WIDTH, at);
        assert_eq!(usual.named(), Some(OPENS_WITH));
        let again = Pose::of(&usual.look(&usual.file), usual.file.clone());
        assert_eq!(again.aside.place, Place::Home);
    }

    #[test]
    fn another_model_is_beside_the_panel_at_once() {
        let at = at();
        let mut one = pose(1.2, at);
        one.leave_room(PANEL_WIDTH, at);
        one.show(sofa());
        assert!(!one.is_moving(at.now));
        let there = one.seen(at.now);
        assert!(there.1 < 0.0);
        // So is the one of another tab.
        let mut other = pose(1.2, at);
        other.share_room(&one);
        assert!(!other.is_moving(at.now));
        assert_eq!(other.seen(at.now), there);
    }
}
