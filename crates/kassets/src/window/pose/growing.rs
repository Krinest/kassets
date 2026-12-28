//! A model that the project corrects goes to its size, and the camera waits for it: a camera that
//! followed would show the same before and after. It only goes with a model that leaves the picture, or
//! that is about to be lost in it, and comes to its place once the model has its size.
//!
//! The model grows around the middle of its ground: that is what stays under the camera.

use std::time::Instant;

use gpui_design_system::motion::{COVER, Motion};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::{Beside, Camera, Growth};

use super::{ABOVE_GROUND, Moment, Pose, ROOM, keep_above, middle, radius};

/// A camera that is so many times farther than the one that frames a model sees it too small.
const LOST: f32 = 5.0;
/// The logarithm of a change that takes twice as long: a little more than three times.
const LARGE: f32 = 1.2;

#[derive(Clone, Debug)]
pub(super) struct Growing {
    /// The logarithm of the size it has over the one it goes to.
    size: Motion,
    /// The camera that waits. None once it goes somewhere by itself.
    camera: Option<Camera>,
    /// The whole model was in the picture.
    was_whole: bool,
    /// The most that the camera may be from it, for a distance of 1 that frames it.
    most: f32,
}

/// The middle of its ground.
fn foot(bounds: &Bounds) -> Vec3 {
    middle(bounds).with_y(bounds.min.y)
}

impl Pose {
    /// The project gives the model these bounds, so many times those it had. It goes there from the
    /// size that is seen now.
    pub fn resize(&mut self, bounds: Bounds, by: f32, at: Moment) {
        let size = (self.size(at.now) / by).ln();
        let mut camera = self.camera(at.now);
        let (now, both) = self.boxes(at.now);
        let far = |camera: &Camera, bounds: &Bounds| {
            camera.distance / self.framing(bounds, camera).distance
        };
        let was_whole = match &self.growing {
            Some(growing) => growing.was_whole,
            None => self.holds(&camera, &both),
        };
        let most = far(&camera, &now).max(LOST);
        // The one to go back to from the eye level.
        let free_was_whole = self.holds(&self.free.camera, &both);
        let free_most = far(&self.free.camera, &now).max(LOST);

        let moved = foot(&bounds) - foot(&self.bounds);
        self.bounds = bounds;
        // Another size: what was tried in the one before is gone.
        self.ground = bounds.min.y;
        self.was_whole = None;
        for held in [
            &mut camera,
            &mut self.from,
            &mut self.goal,
            &mut self.free.camera,
        ] {
            held.target += moved;
        }
        let over = match size.abs() > LARGE {
            true => COVER * 2,
            false => COVER,
        };
        if self.is_at_eye_level {
            let free = &self.free.camera;
            let is_lost = free_was_whole && !self.holds(free, &self.both())
                || free.distance > self.framing(&bounds, free).distance * free_most;
            if self.free.named.is_some() || is_lost {
                self.frame();
            }
            // The eyes stay where they are, and look at the new middle.
            let goal = self.wanted();
            self.go(goal, over, at);
            self.is_travel = true;
        } else {
            self.goal = camera;
            self.way = Motion::settled(1.0);
        }
        let mut grows = Motion::settled(size);
        grows.animate(0.0, over, at.now, at.is_calm);
        self.growing = Some(Growing {
            size: grows,
            camera: (!self.is_at_eye_level).then_some(camera),
            was_whole,
            most,
        });
        self.end_growth(at);
    }

    /// The same, for a model that was not in the picture meanwhile: it is seen as it was.
    pub fn rescale(&mut self, bounds: Bounds, by: f32) {
        self.growing = None;
        self.was_whole = None;
        self.bounds = bounds;
        self.ground = bounds.min.y;
        if self.free.named.is_some() {
            self.frame();
        } else {
            self.free.camera.target *= by;
            self.free.camera.distance *= by;
            self.free.back.1 *= by;
        }
        self.goal = self.wanted();
        self.jump();
    }

    /// The same model is looked at as it was before, whatever size it is on its way to: the camera and
    /// what is beside it go back while it does.
    pub fn come_back(&mut self, before: &Self, at: Moment) {
        let mut back = before.clone();
        back.shape(self.aspect);
        back.share_room(self);
        back.bounds = self.bounds;
        back.ground = self.ground;
        back.come_from(self, at);
        let growing = self.growing.take();
        back.growing = growing.map(|growing| Growing {
            camera: None,
            ..growing
        });
        *self = back;
    }

    /// Once the model has its size, the camera comes to its place. To call at each image.
    pub fn end_growth(&mut self, at: Moment) {
        let growing = self.growing.as_ref();
        if growing.is_none_or(|growing| growing.size.is_running(at.now)) {
            return;
        }
        self.free_camera(at);
        self.growing = None;
        if self.is_at_eye_level {
            self.clear(at);
        }
    }

    /// The camera waits no more, whatever size the model has: a hand takes it.
    pub(super) fn free_camera(&mut self, at: Moment) {
        let Some(from) = self.growing.as_ref().and_then(|growing| growing.camera) else {
            return;
        };
        let camera = self.camera(at.now);
        self.stop_waiting();
        self.goal = camera;
        self.way = Motion::settled(1.0);
        // One that the hand held stays where it was, unless it had to go with the model.
        if self.free.named.is_none() && camera == from {
            self.travel(COVER, at);
            return self.clear(at);
        }
        self.frame();
        self.travel(COVER, at);
        self.place_again(COVER, at);
    }

    pub(super) fn stop_waiting(&mut self) {
        if let Some(growing) = &mut self.growing {
            growing.camera = None;
        }
    }

    pub(super) fn is_waiting(&self) -> bool {
        (self.growing.as_ref()).is_some_and(|growing| growing.camera.is_some())
    }

    /// It is shown again after another one: nothing goes on.
    pub(super) fn has_grown(&mut self) {
        if self.growing.take().is_some() {
            if self.free.named.is_some() || !self.holds(&self.free.camera, &self.both()) {
                self.frame();
            }
            self.goal = self.wanted();
        }
    }

    /// Whether the model is on its way to its size.
    pub fn is_growing(&self) -> bool {
        self.growing.is_some()
    }

    /// The size that is seen, for one of 1 to go to.
    fn size(&self, now: Instant) -> f32 {
        (self.growing.as_ref()).map_or(1.0, |growing| growing.size.value(now).exp())
    }

    /// The box of the model as it is seen now.
    pub fn bounds_now(&self, now: Instant) -> Bounds {
        let size = self.size(now);
        if size == 1.0 {
            return self.bounds;
        }
        let foot = foot(&self.bounds);
        Bounds {
            min: foot + (self.bounds.min - foot) * size,
            max: foot + (self.bounds.max - foot) * size,
        }
    }

    /// The same, then with the model it is compared with.
    fn boxes(&self, now: Instant) -> (Bounds, Bounds) {
        let own = self.bounds_now(now);
        let both = self.company.map_or(own, |company| company.both(&own));
        (own, both)
    }

    /// What is beside the model, which goes away from it as it grows.
    pub(super) fn stands_beside(&self, now: Instant) -> Beside {
        let mut beside = self.on_ground(Beside::of(&self.bounds));
        beside.place.x += self.bounds.size().x / 2.0 * (1.0 - self.size(now));
        beside
    }

    /// What it takes to draw it as it is seen now. The one that is drawn has these bounds, and would be
    /// so many times larger as the project says.
    pub fn growth(&self, drawn: &Bounds, by: f32, now: Instant) -> Growth {
        let by = self.size(now) * by;
        if by == 1.0 {
            return Growth::default();
        }
        Growth {
            by,
            from: foot(drawn),
            to: foot(&self.bounds),
            apart: Vec3::ZERO,
        }
    }

    /// What frames this box from the side of a camera.
    fn framing(&self, bounds: &Bounds, camera: &Camera) -> Camera {
        let aspect = self.part_of(self.aspect);
        Camera::framing(bounds, camera.yaw, camera.pitch, aspect)
    }

    /// Where the camera that waits is now.
    pub(super) fn waiting(&self, now: Instant) -> Option<Camera> {
        let growing = self.growing.as_ref()?;
        let from = growing.camera?;
        let (own, both) = self.boxes(now);
        let farthest = self.framing(&own, &from).distance * growing.most;
        let is_right = |camera: &Camera| {
            // A rounding is not a step.
            camera.distance <= farthest * 1.001 && (!growing.was_whole || self.holds(camera, &both))
        };
        if is_right(&from) {
            return Some(from);
        }
        let around = match self.has_sizes && self.company.is_none() {
            true => own.and(self.stands_beside(now).bounds()),
            false => both,
        };
        let mut to = self.framing(&around, &from);
        if self.has_sizes {
            to.distance *= ROOM;
        }
        let lowest = (own.min.y + radius(&own) * ABOVE_GROUND).min(from.eye().y);
        let at = |share: f32| {
            // Straight there: the model stays as far from the middle of the picture as it gets smaller.
            let mut camera = Camera {
                target: from.target.lerp(to.target, share),
                distance: from.distance + (to.distance - from.distance) * share,
                ..from
            };
            keep_above(lowest, &mut camera);
            camera
        };
        // The least of the way that shows it.
        let (mut least, mut most) = (0.0, 1.0);
        for _ in 0..16 {
            let middle = (least + most) / 2.0;
            match is_right(&at(middle)) {
                true => most = middle,
                false => least = middle,
            }
        }
        Some(at(most))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use kassets_render::{EyeLevel, View};

    use super::*;
    use crate::window::pose::Act;

    fn stool() -> Bounds {
        Bounds {
            min: Vec3::new(-0.2, 0.0, -0.25),
            max: Vec3::new(0.2, 0.6, 0.25),
        }
    }

    fn larger(bounds: &Bounds, by: f32) -> Bounds {
        Bounds {
            min: bounds.min * by,
            max: bounds.max * by,
        }
    }

    fn framed(bounds: Bounds) -> (Pose, Moment) {
        let mut pose = Pose::default();
        pose.show(bounds);
        pose.shape(1.6);
        let at = Moment {
            now: Instant::now(),
            is_calm: false,
        };
        (pose, at)
    }

    /// Every image until nothing moves, with the end of the growth where the window looks for it.
    fn each(pose: &mut Pose, from: Moment, mut look: impl FnMut(&Pose, Instant)) -> Moment {
        let mut at = from;
        for _ in 0..200 {
            pose.end_growth(at);
            look(pose, at.now);
            if !pose.is_moving(at.now) {
                return at;
            }
            at.now += Duration::from_millis(8);
        }
        panic!("it goes on");
    }

    #[test]
    fn the_camera_waits_then_comes() {
        // A little smaller, then a little larger: both stay in the picture.
        for by in [0.8, 1.1] {
            let (mut pose, at) = framed(stool());
            let before = pose.camera(at.now);
            pose.resize(larger(&stool(), by), by, at);
            assert_eq!(pose.camera(at.now), before);
            let high = |pose: &Pose, now| pose.bounds_now(now).size().y;
            assert!((high(&pose, at.now) - 0.6).abs() < 1e-5);
            let half = at.now + COVER / 2;
            assert_eq!(pose.camera(half), before);
            let between = (high(&pose, half) - 0.6) / (0.6 * by - 0.6);
            assert!((0.5..1.0).contains(&between), "{between}");

            let end = each(&mut pose, at, |_, _| {});
            let there = Camera::named(View::ThreeQuarters, &larger(&stool(), by), 1.6);
            assert_eq!(pose.camera(end.now), there);
            assert!(end.now - at.now >= COVER * 2);
            assert_eq!(pose.bounds_now(end.now), larger(&stool(), by));
        }
    }

    #[test]
    fn a_model_is_never_out_of_the_picture_nor_lost_in_it() {
        for has_sizes in [false, true] {
            for by in [0.01, 0.1, 0.5, 2.0, 100.0] {
                let far = Vec3::new(3.0, 0.5, -2.0);
                let bounds = Bounds {
                    min: stool().min + far,
                    max: stool().max + far,
                };
                let (mut pose, at) = framed(bounds);
                if has_sizes {
                    pose.act(Act::Sizes, Duration::ZERO, at);
                }
                pose.resize(larger(&bounds, by), by, at);
                let mut last: Option<Camera> = None;
                each(&mut pose, at, |pose, now| {
                    let (camera, own) = (pose.camera(now), pose.bounds_now(now));
                    assert!(pose.holds(&camera, &own), "{by}: {camera:?}");
                    if let Some(last) = last {
                        // It does not jump.
                        let step = (camera.distance / last.distance).ln().abs();
                        assert!(step < 0.2, "{by}: {last:?} {camera:?}");
                    }
                    last = Some(camera);
                });
            }
        }
    }

    #[test]
    fn a_hand_takes_the_camera_that_waits() {
        let (mut pose, at) = framed(stool());
        // Turned by hand, it stays where it is.
        pose.act(Act::Turn(30.0, 5.0), Duration::ZERO, at);
        let held = pose.camera(at.now);
        pose.resize(larger(&stool(), 0.8), 0.8, at);
        let end = each(&mut pose, at, |pose, now| {
            assert_eq!(pose.camera(now), held)
        });

        pose.resize(stool(), 1.25, end);
        let half = Moment {
            now: end.now + COVER / 2,
            ..end
        };
        pose.act(Act::Turn(10.0, 0.0), Duration::ZERO, half);
        let turned = pose.camera(half.now);
        assert!((turned.yaw - held.yaw - 10.0).abs() < 1e-3);
        assert!(pose.is_growing());
        each(&mut pose, half, |pose, now| {
            assert_eq!(pose.camera(now), turned)
        });
    }

    #[test]
    fn the_eyes_stay_where_they_are() {
        let (mut pose, at) = framed(stool());
        pose.act(Act::EyeLevel, Duration::ZERO, at);
        let eyes = EyeLevel {
            height: 1.5,
            distance: 2.0,
            field_of_view: 60.0,
        };
        pose.act(Act::Eyes(eyes), Duration::ZERO, at);
        let before = pose.camera(at.now);
        pose.resize(larger(&stool(), 2.0), 2.0, at);
        let start = pose.camera(at.now);
        assert!(start.eye().distance(before.eye()) < 1e-4);
        let end = each(&mut pose, at, |_, _| {});
        let after = pose.camera(end.now);
        assert!(after.eye().distance(before.eye()) < 1e-4);
        assert_eq!(after.target, Vec3::new(0.0, 0.6, 0.0));
        assert_eq!(pose.eyes(), eyes);
        // The camera before it frames the model of now.
        pose.act(Act::EyeLevel, Duration::ZERO, end);
        let there = Camera::named(View::ThreeQuarters, &larger(&stool(), 2.0), 1.6);
        assert_eq!(pose.camera(end.now), there);
    }

    #[test]
    fn without_motion_the_size_is_there_at_once() {
        let (mut pose, at) = framed(stool());
        let at = Moment {
            is_calm: true,
            ..at
        };
        pose.resize(larger(&stool(), 100.0), 100.0, at);
        assert!(!pose.is_moving(at.now) && !pose.is_growing());
        let there = Camera::named(View::ThreeQuarters, &larger(&stool(), 100.0), 1.6);
        assert_eq!(pose.camera(at.now), there);
    }

    #[test]
    fn a_view_that_was_away_shows_the_same() {
        let (mut pose, at) = framed(stool());
        pose.act(Act::Turn(30.0, 5.0), Duration::ZERO, at);
        pose.act(Act::Move(0.1, 0.1), Duration::ZERO, at);
        let before = pose.camera(at.now);
        pose.rescale(larger(&stool(), 100.0), 100.0);
        assert!(!pose.is_moving(at.now));
        let after = pose.camera(at.now);
        assert_eq!(after.distance, before.distance * 100.0);
        assert_eq!(after.target, before.target * 100.0);
        assert_eq!(after.yaw, before.yaw);
    }
}
