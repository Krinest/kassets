//! Another model that is seen by the same camera, in its own size: only how both are framed is
//! decided here.

use gpui_design_system::motion::COVER;
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;

use super::{Moment, Pose, middle};

/// The other model. The middles of the two are at the same place of one ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Company {
    pub size: Vec3,
    /// Each model has its half of the picture. They have all of it otherwise, one over the other.
    pub is_beside: bool,
}

impl Company {
    /// Its box, where the model of these bounds is.
    pub fn bounds(&self, host: &Bounds) -> Bounds {
        let middle = middle(host);
        let half = self.size / 2.0;
        Bounds {
            min: Vec3::new(middle.x - half.x, host.min.y, middle.z - half.z),
            max: Vec3::new(
                middle.x + half.x,
                host.min.y + self.size.y,
                middle.z + half.z,
            ),
        }
    }
}

impl Pose {
    /// Says who is there with the model, if anybody. A view that is chosen is framed again for both.
    /// A camera held by the hand steps back only from what it does not show any more.
    pub fn keep_company(&mut self, company: Option<Company>, at: Moment) {
        if self.company == company {
            return;
        }
        let was_whole = self.is_whole();
        self.company = company;
        if self.free.named.is_some() || !self.is_at_eye_level && was_whole && !self.is_whole() {
            self.frame();
        }
        self.travel(COVER, at);
        self.place_again(COVER, at);
    }

    /// Is with the same model as another pose, at once.
    pub(super) fn share_company(&mut self, other: &Self) {
        if self.company != other.company {
            self.company = other.company;
            if self.free.named.is_some() {
                self.frame();
                self.goal = self.wanted();
            }
        }
    }

    pub(super) fn is_beside(&self) -> bool {
        self.company.is_some_and(|company| company.is_beside)
    }

    /// The box of both models, or of the one that is there.
    pub(super) fn both(&self) -> Bounds {
        match &self.company {
            Some(company) => self.bounds.and(company.bounds(&self.bounds)),
            None => self.bounds,
        }
    }

    /// The shape of what each model has of a picture of this one.
    pub(super) fn part_of(&self, aspect: f32) -> f32 {
        match self.is_beside() {
            true => aspect / 2.0,
            false => aspect,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use kassets_render::{Camera, View};

    use super::*;
    use crate::window::pose::Act;

    fn chair() -> Bounds {
        Bounds {
            min: Vec3::new(3.0, 1.0, 3.0),
            max: Vec3::new(3.5, 1.9, 3.5),
        }
    }

    fn at() -> Moment {
        Moment {
            now: Instant::now(),
            is_calm: false,
        }
    }

    fn framed() -> Pose {
        let mut pose = Pose::default();
        pose.show(chair());
        pose.shape(2.0);
        pose
    }

    const TABLE: Company = Company {
        size: Vec3::new(2.0, 1.5, 1.0),
        is_beside: false,
    };

    #[test]
    fn a_view_frames_both_and_comes_back() {
        let (mut pose, now) = (framed(), at());
        let alone = pose.camera(now.now);
        for is_beside in [true, false] {
            let company = Company { is_beside, ..TABLE };
            pose.keep_company(Some(company), now);
            let both = Bounds {
                min: Vec3::new(2.25, 1.0, 2.75),
                max: Vec3::new(4.25, 2.5, 3.75),
            };
            let aspect = if is_beside { 1.0 } else { 2.0 };
            let wanted = Camera::named(View::ThreeQuarters, &both, aspect);
            assert_eq!(pose.camera(now.now + COVER), wanted);
        }
        // Nothing jumps: it goes there.
        let mut pose = framed();
        pose.keep_company(Some(TABLE), now);
        assert_eq!(pose.camera(now.now), alone);
        assert!(pose.is_moving(now.now));
        let later = Moment {
            now: now.now + COVER,
            ..now
        };
        pose.keep_company(None, later);
        assert_eq!(pose.camera(later.now + COVER), alone);
    }

    #[test]
    fn a_camera_of_the_hand_stays_when_it_shows_both() {
        let (mut pose, now) = (framed(), at());
        pose.act(Act::Turn(20.0, 0.0), Duration::ZERO, now);
        pose.act(Act::Look(View::Front), Duration::ZERO, now);
        pose.act(Act::Turn(20.0, 0.0), Duration::ZERO, now);
        let held = pose.camera(now.now);
        let small = Company {
            size: Vec3::splat(0.2),
            is_beside: false,
        };
        pose.keep_company(Some(small), now);
        assert_eq!(pose.camera(now.now + COVER), held);
        pose.keep_company(Some(TABLE), now);
        let back = pose.camera(now.now + COVER);
        assert!(back.distance > held.distance);
        assert_eq!(back.yaw, held.yaw);
    }

    #[test]
    fn beside_the_panel_each_has_half_of_what_is_left() {
        let (mut pose, now) = (framed(), at());
        let company = Company {
            is_beside: true,
            ..TABLE
        };
        pose.keep_company(Some(company), now);
        pose.come_beside(0.5);
        let (camera, across) = pose.seen(now.now + COVER);
        // In the middle of what is left.
        assert!((across + 0.25).abs() < 1e-6, "{across}");
        let wanted = Camera::named(View::ThreeQuarters, &pose.both(), 0.75);
        assert!((camera.distance / wanted.distance - 1.0).abs() < 1e-4);
    }
}
