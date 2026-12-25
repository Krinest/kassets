//! Going near a part of the model, to look at it.

use gpui_design_system::motion::COVER;
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::{Moment, Pose, keep_above, middle, radius};

/// How much farther than what frames the part alone: what is around it tells which one it is.
const AWAY: f32 = 1.8;
/// Of the distance that frames the whole model: a part that is smaller is not seen from closer.
const NEAREST: f32 = 0.12;
/// How far the camera looks from the middle of the part, toward that of the model.
const TOWARD: f32 = 0.18;
/// From a little above, in degrees: a part that lies flat has a side to see.
const PITCH: f32 = 25.0;
/// Of the size of the model: a part nearer than that to its middle is on no side of it.
const CENTRAL: f32 = 0.16;

impl Pose {
    /// Goes near what is in these bounds, on its side of the model, out of the eye level. `Centre`
    /// shows the whole model again from there.
    pub fn come_near(&mut self, part: &Bounds, at: Moment) {
        let whole = self.both();
        let (size, from) = (radius(&whole), middle(part) - middle(&whole));
        let yaw = match from.x.hypot(from.z) > size * CENTRAL {
            // Rather from the front, where it is the same.
            true => from.x.atan2(from.z + size * 0.6).to_degrees(),
            false => self.camera(at.now).yaw,
        };
        let aspect = self.part_of(self.aspect);
        let framed = |bounds: &Bounds| Camera::framing(bounds, yaw, PITCH, aspect);
        let (near, far) = (framed(part), framed(&whole));
        let least = far.distance * NEAREST;
        let mut camera = Camera {
            target: near.target.lerp(far.target, TOWARD),
            distance: (near.distance * AWAY).clamp(least, far.distance),
            ..near
        };
        keep_above(self.lowest(), &mut camera);
        self.is_at_eye_level = false;
        self.free.named = None;
        self.free.camera = camera;
        self.free.back = (1.0, Vec3::ZERO);
        self.travel(COVER, at);
        self.place_framed(COVER, at);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::window::pose::Act;

    fn bounds(min: [f32; 3], size: f32) -> Bounds {
        let min = Vec3::from_array(min);
        Bounds {
            min,
            max: min + Vec3::splat(size),
        }
    }

    #[test]
    fn the_camera_goes_near_a_part_and_centre_goes_back() {
        let at = Moment {
            now: Instant::now(),
            is_calm: true,
        };
        let model = bounds([-1.0, 0.0, -1.0], 2.0);
        let mut pose = Pose::default();
        pose.show(model);
        pose.shape(1.6);
        pose.act(Act::EyeLevel, COVER, at);
        // On the right, and at the back.
        let part = bounds([0.8, 1.0, -0.9], 0.1);
        pose.come_near(&part, at);
        assert!(!pose.is_at_eye_level() && pose.named().is_none());
        let near = pose.camera(at.now);
        assert!(near.yaw > 45.0 && near.target.distance(middle(&part)) < 0.3);
        pose.act(Act::Centre, COVER, at);
        let whole = pose.camera(at.now);
        assert_eq!((whole.yaw, whole.target), (near.yaw, middle(&model)));
        assert!(near.distance < whole.distance / 2.0);

        // The whole model is framed, and nothing closer than it.
        pose.come_near(&model, at);
        assert!((pose.camera(at.now).distance / whole.distance - 1.0).abs() < 0.2);
    }
}
