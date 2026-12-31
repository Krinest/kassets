//! The pieces of a model, away from each other: they take more room than it does.

use gpui_design_system::motion::{COVER, Motion};
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::{Free, Moment, Pose};

/// What the pieces take, and the camera that stepped back for them.
#[derive(Clone, Debug, Default)]
pub(super) struct Spread {
    pub(super) bounds: Option<Bounds>,
    pub(super) stepped: Option<Stepped>,
}

/// A camera that stepped back for the pieces.
#[derive(Clone, Debug)]
pub(super) struct Stepped {
    before: Free,
    to: Camera,
}

impl Stepped {
    /// Where the camera was before, unless a hand moved it since. One that a view holds is framed again
    /// with the picture: it is the same as long as its view is.
    pub(super) fn before(&self, now: &Free) -> Option<&Free> {
        let is_same_view = now.named.is_some() && now.named == self.before.named;
        (is_same_view || now.camera == self.to).then_some(&self.before)
    }
}

impl Pose {
    /// The pieces of the model take this box, and those of what is alone the second one. None for a model
    /// that is whole. The camera steps back when they would leave the picture, from the same side, and
    /// goes back to where it was with them unless a hand moved it since.
    pub fn spread(&mut self, whole: Option<Bounds>, alone: Option<Bounds>, at: Moment) {
        let was_whole = self.is_whole();
        self.spread.bounds = whole;
        if let (Some(seen), Some(bounds)) = (&mut self.alone, alone) {
            seen.bounds = bounds;
        }
        // The numbers of the eye level say where the eyes are, whatever is seen from there. The camera that
        // comes after them is put back with the pieces.
        if self.is_at_eye_level && whole.is_some() {
            return;
        }
        let is_back = self.step_forth();
        if self.is_at_eye_level || (!is_back && (!was_whole || self.is_whole())) {
            return;
        }
        if whole.is_some() && !self.is_whole() {
            let before = self.free;
            self.frame();
            let to = self.free.camera;
            self.spread.stepped = Some(Stepped { before, to });
        }
        self.travel(COVER, at);
        self.place_again(COVER, at);
    }

    /// The model is whole. The same one may have its pieces again soon: nothing moves, and the camera that
    /// stepped back for them is still where it was. For another model, or another tab, it is at once where
    /// it was before.
    pub fn gather(&mut self, is_same: bool) {
        self.spread.bounds = None;
        if !is_same && self.step_forth() {
            self.goal = self.wanted();
            self.way = Motion::settled(1.0);
            self.jump();
        }
    }

    /// Puts the camera back where it was before it stepped back for the pieces. Whether it did, and no hand
    /// moved it since.
    fn step_forth(&mut self) -> bool {
        let stepped = self.spread.stepped.take();
        let Some(before) = stepped.and_then(|it| it.before(&self.free).copied()) else {
            return false;
        };
        self.free = before;
        if self.free.named.is_some() {
            // The picture, or the model, may have another shape since.
            let pieces = self.spread.bounds.take();
            self.frame();
            self.spread.bounds = pieces;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use kassets_core::glam::Vec3;
    use kassets_render::{Company, View};

    use super::*;
    use crate::window::pose::Act;

    fn wall() -> Bounds {
        Bounds {
            min: Vec3::new(-1.0, 0.0, -0.1),
            max: Vec3::new(1.0, 1.5, 0.1),
        }
    }

    /// The box of its pieces, away from each other.
    fn apart() -> Bounds {
        Bounds {
            min: Vec3::new(-4.0, 0.0, -0.4),
            max: Vec3::new(4.0, 6.0, 0.4),
        }
    }

    /// Nothing is animated.
    fn at() -> Moment {
        Moment {
            now: Instant::now(),
            is_calm: true,
        }
    }

    fn turns(pose: &mut Pose, at: Moment) {
        pose.act(Act::Turn(20.0, 5.0), Duration::ZERO, at);
    }

    /// The wall, held by the hand: a little farther than what frames it.
    fn held(at: Moment) -> Pose {
        let mut pose = Pose::default();
        pose.show(wall());
        pose.shape(1.6);
        turns(&mut pose, at);
        let farther = Act::Closer {
            steps: -3.0,
            toward: [0.0; 2],
        };
        pose.act(farther, Duration::ZERO, at);
        pose
    }

    #[test]
    fn the_camera_of_before_comes_back_with_the_pieces() {
        let at = at();
        let mut pose = held(at);
        let before = pose.camera(at.now);
        pose.spread(Some(apart()), None, at);
        assert!(pose.camera(at.now).distance > before.distance);
        // The slider, then the look.
        for back in [Some(wall()), None] {
            pose.spread(Some(apart()), None, at);
            pose.spread(back, None, at);
            assert_eq!(pose.camera(at.now), before);
        }

        // One that a hand moved since stays.
        pose.spread(Some(apart()), None, at);
        turns(&mut pose, at);
        let moved = pose.camera(at.now);
        pose.spread(None, None, at);
        assert_eq!(pose.camera(at.now), moved);
    }

    #[test]
    fn a_tab_that_is_left_with_its_pieces_apart_is_found_as_before() {
        let at = at();
        let mut pose = held(at);
        let before = pose.camera(at.now);
        pose.spread(Some(apart()), None, at);
        // What is kept of it for the next start is not what stepped back.
        let kept = pose.look(&pose.file.clone()).aim.expect("a hand holds it");
        assert_eq!(kept.distance, before.distance);
        // The same model, for a moment: nothing moves.
        let far = pose.camera(at.now);
        pose.gather(true);
        assert_eq!(pose.camera(at.now), far);
        pose.gather(false);
        assert_eq!(pose.camera(at.now), before);

        // A view is framed for the picture of now.
        let mut pose = Pose::default();
        pose.show(wall());
        pose.shape(1.6);
        pose.spread(Some(apart()), None, at);
        pose.shape(1.2);
        pose.gather(false);
        let wanted = Camera::named(View::ThreeQuarters, &wall(), 1.2);
        assert_eq!(pose.camera(at.now), wanted);
    }

    #[test]
    fn the_camera_of_before_comes_back_out_of_alone() {
        let at = at();
        let mut pose = held(at);
        let before = pose.camera(at.now);
        let part = Bounds {
            min: Vec3::ZERO,
            max: Vec3::splat(0.2),
        };
        // The look is let go of while a part is alone, or after it.
        for is_after in [false, true] {
            pose.spread(Some(apart()), None, at);
            pose.look_alone(Some(part), at);
            if !is_after {
                pose.spread(None, Some(part), at);
            }
            pose.leave_alone(at);
            pose.spread(None, None, at);
            assert_eq!(pose.camera(at.now), before, "{is_after}");
        }
        // The same for a tab that is left.
        pose.spread(Some(apart()), None, at);
        pose.look_alone(Some(part), at);
        pose.forget_alone();
        pose.gather(false);
        assert_eq!(pose.camera(at.now), before);
    }

    #[test]
    fn a_camera_at_eye_level_finds_the_one_of_before() {
        let at = at();
        let mut pose = held(at);
        let before = pose.camera(at.now);
        pose.spread(Some(apart()), None, at);
        pose.act(Act::EyeLevel, COVER, at);
        let eyes = pose.camera(at.now);
        pose.spread(None, None, at);
        assert_eq!(pose.camera(at.now), eyes);
        pose.act(Act::EyeLevel, COVER, at);
        assert_eq!(pose.camera(at.now), before);
    }

    #[test]
    fn the_camera_steps_back_beside_another_model_too() {
        let at = at();
        for is_beside in [true, false] {
            let mut pose = Pose::default();
            pose.show(wall());
            pose.shape(1.6);
            let company = Company {
                size: Vec3::splat(1.0),
                is_beside,
            };
            pose.keep_company(Some(company), at);
            let before = pose.camera(at.now);
            pose.spread(Some(apart()), None, at);
            assert!(
                pose.camera(at.now).distance > before.distance,
                "{is_beside}"
            );
            assert!(pose.is_whole(), "{is_beside}");
            pose.spread(None, None, at);
            assert_eq!(pose.camera(at.now), before, "{is_beside}");
        }
    }
}
