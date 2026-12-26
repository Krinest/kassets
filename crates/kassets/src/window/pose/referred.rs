//! The camera that a picture of reference was kept with, and the half of the view that the picture
//! takes when it is beside the model.

use std::time::Instant;

use gpui_design_system::motion::{COVER, PANEL};
use kassets_core::glam::Vec3;
use kassets_core::references::Stood;
use kassets_render::Camera;

use super::aside::Place;
use super::{Company, Free, Moment, Pose};

/// A camera is the same as another one when nobody would see which it is.
const SAME_ANGLE: f32 = 0.2;
const SAME_DISTANCE: f32 = 0.004;

impl Pose {
    /// Goes to a camera, to the last bit, away from the eye level. It is then held by the hand.
    pub fn look_by(&mut self, camera: Camera, at: Moment) {
        self.is_at_eye_level = false;
        self.free = Free {
            camera,
            named: None,
            back: (1.0, Vec3::ZERO),
        };
        self.travel(COVER, at);
        self.hold_in_the_middle(at);
    }

    /// Where the model is looked at from, for a reference to be kept with it.
    pub fn stood(&self, now: Instant) -> Stood {
        Stood {
            sight: self.camera(now).into(),
            scale: self.factor,
        }
    }

    /// The same for where it goes.
    pub fn goes_to(&self) -> Stood {
        Stood {
            sight: self.goal.into(),
            scale: self.factor,
        }
    }

    /// Nothing is done to the camera for what covers the view.
    fn hold_in_the_middle(&mut self, at: Moment) {
        (self.aside.home, self.aside.place) = (0.0, Place::Held);
        self.glide(COVER, at);
    }

    /// Whether this is where the model is looked at from, or about to be.
    pub fn is_seen_by(&self, camera: &Camera) -> bool {
        let goal = &self.goal;
        let turn = (goal.yaw - camera.yaw + 180.0).rem_euclid(360.0) - 180.0;
        let angles = [
            turn,
            goal.pitch - camera.pitch,
            goal.field_of_view - camera.field_of_view,
        ];
        let apart = goal.target.distance(camera.target);
        angles.iter().all(|angle| angle.abs() < SAME_ANGLE)
            && apart < camera.distance * SAME_DISTANCE
            && (goal.distance / camera.distance - 1.0).abs() < SAME_DISTANCE
    }

    /// The model has the left half of the view, and a picture the other one. A view that is chosen is
    /// framed again; a camera held by the hand stays, for it may be the one of the picture.
    pub fn sit_by_a_picture(&mut self, at: Moment) {
        // Nobody is there: only the half counts.
        let company = Some(Company {
            size: Vec3::ZERO,
            is_beside: true,
        });
        if self.company == company {
            return;
        }
        self.company = company;
        if self.free.named.is_none() && !self.is_at_eye_level {
            return self.hold_in_the_middle(at);
        }
        if self.free.named.is_some() {
            self.frame();
        }
        self.travel(COVER, at);
        self.place_again(COVER, at);
    }

    /// The middle of what the camera sees is the middle of the view, as in `ka render`: a picture that
    /// is over the model would not be where it was otherwise.
    pub fn stay_in_the_middle(&mut self, at: Moment) {
        if self.aside.home != 0.0 {
            (self.aside.home, self.aside.place) = (0.0, Place::Home);
            self.glide(PANEL, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use kassets_core::model::Bounds;
    use kassets_render::View;

    use super::*;
    use crate::window::pose::Act;

    const KEPT: Camera = Camera {
        target: Vec3::new(0.2, 0.4, 0.3),
        yaw: 150.0,
        pitch: 12.0,
        distance: 2.5,
        field_of_view: 55.0,
    };

    fn chair() -> Bounds {
        Bounds {
            min: Vec3::ZERO,
            max: Vec3::new(0.5, 0.9, 0.5),
        }
    }

    fn framed() -> (Pose, Moment) {
        let mut pose = Pose::default();
        pose.show(chair());
        pose.shape(2.0);
        let at = Moment {
            now: Instant::now(),
            is_calm: false,
        };
        (pose, at)
    }

    #[test]
    fn a_kept_camera_is_gone_to_and_reached_to_the_last_bit() {
        let (mut pose, at) = framed();
        pose.act(Act::EyeLevel, Duration::ZERO, at);
        let first = pose.camera(at.now);
        pose.look_by(KEPT, at);
        // Nothing jumps.
        assert!((pose.camera(at.now).eye() - first.eye()).length() < 1e-3);
        assert!(pose.is_moving(at.now) && pose.is_seen_by(&KEPT));
        let at = Moment {
            now: at.now + COVER,
            ..at
        };
        assert_eq!(pose.camera(at.now), KEPT);
        assert!(!pose.is_at_eye_level() && pose.named().is_none());
        pose.act(Act::Turn(360.0, 0.0), Duration::ZERO, at);
        assert!(pose.is_seen_by(&KEPT));
        pose.act(Act::Turn(5.0, 0.0), Duration::ZERO, at);
        assert!(!pose.is_seen_by(&KEPT));
    }

    #[test]
    fn beside_a_picture_a_view_has_half_of_the_width_and_a_kept_camera_stays() {
        let (mut pose, at) = framed();
        pose.sit_by_a_picture(at);
        // That of `ka render --view` for a picture of half the width.
        let half = Camera::named(View::ThreeQuarters, &chair(), 1.0);
        assert_eq!(pose.camera(at.now + COVER), half);
        // From so near, the model is not whole in its half.
        let near = Camera {
            distance: 0.8,
            ..KEPT
        };
        let (mut pose, at) = framed();
        pose.look_by(near, at);
        pose.sit_by_a_picture(at);
        assert_eq!(pose.camera(at.now + COVER), near);
    }
}
