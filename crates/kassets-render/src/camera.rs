//! Where a picture is seen from. Lengths are in metres and angles in degrees.

use kassets_core::eyes::{Sight, THREE_QUARTERS};
use kassets_core::glam::{Mat4, Vec3, Vec4, camera::rh};
use kassets_core::model::Bounds;

/// The vertical field of view of the named views: that of a long lens, which bends an object little.
pub const FIELD_OF_VIEW: f32 = 32.0;
/// The room left around a model that is framed: 1 when it touches the edges.
const AIR: f32 = 1.2;

/// A camera that looks at a point, from around it. Being held by angles, it has an upright picture
/// from everywhere, right above included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    /// Around the vertical axis: 0 in front of the model, 90 on the side of its +X.
    pub yaw: f32,
    /// Above the target when positive, from -90 to 90.
    pub pitch: f32,
    /// From the target.
    pub distance: f32,
    /// From the bottom of the picture to its top.
    pub field_of_view: f32,
}

/// As a project keeps it: the same picture comes back.
impl From<Camera> for Sight {
    fn from(camera: Camera) -> Self {
        Self {
            target: camera.target.to_array(),
            yaw: camera.yaw,
            pitch: camera.pitch,
            distance: camera.distance,
            field_of_view: camera.field_of_view,
        }
    }
}

impl From<Sight> for Camera {
    fn from(sight: Sight) -> Self {
        Self {
            target: Vec3::from_array(sight.target),
            yaw: sight.yaw,
            pitch: sight.pitch,
            distance: sight.distance,
            field_of_view: sight.field_of_view,
        }
    }
}

/// A side of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    ThreeQuarters,
    Front,
    /// The side of +X.
    Right,
    Back,
    Left,
    Top,
}

impl View {
    pub const ALL: [Self; 6] = [
        Self::ThreeQuarters,
        Self::Front,
        Self::Right,
        Self::Back,
        Self::Left,
        Self::Top,
    ];

    /// Where it is around the model: [`Camera::yaw`].
    pub fn yaw(self) -> f32 {
        self.angles().0
    }

    /// The yaw and the pitch of the view.
    pub(crate) fn angles(self) -> (f32, f32) {
        match self {
            Self::ThreeQuarters => (THREE_QUARTERS, 18.0),
            Self::Front => (0.0, 6.0),
            Self::Right => (90.0, 6.0),
            Self::Back => (180.0, 6.0),
            Self::Left => (-90.0, 6.0),
            Self::Top => (0.0, 90.0),
        }
    }
}

impl Camera {
    /// The whole model seen from a side. `aspect` is the width of the picture over its height.
    pub fn named(view: View, bounds: &Bounds, aspect: f32) -> Self {
        let (yaw, pitch) = view.angles();
        Self::framing(bounds, yaw, pitch, aspect)
    }

    /// The whole model seen from any side.
    pub fn framing(bounds: &Bounds, yaw: f32, pitch: f32, aspect: f32) -> Self {
        // A model without width, or that is a point, is seen from outside of it too.
        let least = (bounds.size().length() / 2.0 * AIR).max(1e-3);
        let mut camera = Self {
            target: center(bounds),
            yaw,
            pitch,
            distance: least,
            field_of_view: FIELD_OF_VIEW,
        };
        let [right, up, back] = camera.axes();
        let high = (FIELD_OF_VIEW.to_radians() / 2.0).tan();
        let wide = high * aspect;
        for corner in 0..8 {
            let far = |axis: usize| {
                let side = if corner >> axis & 1 == 0 { -0.5 } else { 0.5 };
                bounds.size()[axis] * side
            };
            let corner = Vec3::new(far(0), far(1), far(2));
            let across = (corner.dot(right).abs() / wide).max(corner.dot(up).abs() / high);
            camera.distance = camera.distance.max(corner.dot(back) + across * AIR);
        }
        camera
    }

    /// What someone sees whose eyes are at this height above the ground and at this distance from
    /// the middle of the model, measured on the ground. They look at that middle.
    pub fn at_eye_level(
        bounds: &Bounds,
        yaw: f32,
        height: f32,
        distance: f32,
        field_of_view: f32,
    ) -> Self {
        Self::at_eye_level_over(bounds.min.y, bounds, yaw, height, distance, field_of_view)
    }

    /// The same over a ground that is lower than the model.
    pub fn at_eye_level_over(
        ground: f32,
        bounds: &Bounds,
        yaw: f32,
        height: f32,
        distance: f32,
        field_of_view: f32,
    ) -> Self {
        let target = center(bounds);
        let above = ground + height - target.y;
        Self {
            target,
            yaw,
            pitch: above.atan2(distance).to_degrees(),
            distance: above.hypot(distance),
            field_of_view,
        }
    }

    /// Where the camera is.
    pub fn eye(&self) -> Vec3 {
        self.target + self.axes()[2] * self.distance
    }

    /// The right and the top of the picture, and the way from the target to the camera.
    pub fn axes(&self) -> [Vec3; 3] {
        axes(self.yaw, self.pitch)
    }

    /// How far the near plane can be from the camera without cutting what is in a ball. A plane cuts
    /// by the depth along the view, which is less than the distance to a ball beside its middle.
    pub(crate) fn near(&self, center: Vec3, radius: f32) -> f32 {
        let depth = (self.eye() - center).dot(self.axes()[2]);
        (depth - radius * 1.01).max(radius * 1e-3)
    }

    /// From the space of the model to the picture, for a depth that is 1 at the near plane and 0 at
    /// the infinite.
    pub(crate) fn view_projection(&self, aspect: f32, near: f32) -> Mat4 {
        let [right, up, back] = self.axes();
        let eye = self.eye();
        let row = |axis: Vec3| axis.extend(-axis.dot(eye));
        let view = Mat4::from_cols(row(right), row(up), row(back), Vec4::W).transpose();
        let field_of_view = self.field_of_view.to_radians();
        rh::proj::directx::perspective_infinite_reverse(field_of_view, aspect, near) * view
    }
}

/// Right, up and back for something held by two angles in degrees.
pub(crate) fn axes(yaw: f32, pitch: f32) -> [Vec3; 3] {
    let (sin_yaw, cos_yaw) = yaw.to_radians().sin_cos();
    let (sin_pitch, cos_pitch) = pitch.to_radians().sin_cos();
    let right = Vec3::new(cos_yaw, 0.0, -sin_yaw);
    let back = Vec3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch);
    [right, back.cross(right), back]
}

pub(crate) fn center(bounds: &Bounds) -> Vec3 {
    bounds.min + bounds.size() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(size: Vec3) -> Bounds {
        let min = Vec3::new(3.0, 0.0, -2.0);
        Bounds {
            min,
            max: min + size,
        }
    }

    /// Where a point falls in the picture, from -1 to 1.
    fn seen(camera: &Camera, aspect: f32, bounds: &Bounds, point: Vec3) -> Vec3 {
        let radius = bounds.size().length() / 2.0;
        camera
            .view_projection(aspect, camera.near(center(bounds), radius))
            .project_point3(point)
    }

    #[test]
    fn a_named_view_holds_the_whole_model_whatever_its_size() {
        for size in [
            Vec3::new(0.05, 0.1, 0.02),
            Vec3::new(40.0, 6.0, 12.0),
            Vec3::new(0.3, 2.0, 0.0),
        ] {
            let bounds = bounds(size);
            for (view, aspect) in View::ALL.into_iter().flat_map(|v| [(v, 0.5), (v, 1.6)]) {
                let camera = Camera::named(view, &bounds, aspect);
                let mut widest: f32 = 0.0;
                for corner in 0..8 {
                    let pick = |axis: usize| [bounds.min, bounds.max][corner >> axis & 1][axis];
                    let corner = Vec3::new(pick(0), pick(1), pick(2));
                    let at = seen(&camera, aspect, &bounds, corner);
                    assert!((0.0..=1.0).contains(&at.z), "{view:?} {size}: {at}");
                    widest = widest.max(at.x.abs()).max(at.y.abs());
                }
                assert!((0.6..1.0).contains(&widest), "{view:?} {size}: {widest}");
            }
        }
    }

    #[test]
    fn a_model_beside_the_middle_of_the_view_is_not_cut() {
        let row = bounds(Vec3::new(10.0, 0.4, 8.0));
        for view in View::ALL {
            let camera = Camera::named(view, &row, 1.6);
            for end in [row.min, row.max - Vec3::splat(0.4)] {
                let left = Bounds {
                    min: end,
                    max: end + Vec3::splat(0.4),
                };
                for corner in [left.min, center(&left), left.max] {
                    let at = seen(&camera, 1.6, &left, corner);
                    assert!((0.0..=1.0).contains(&at.z), "{view:?} {end}: {at}");
                }
            }
        }
    }

    #[test]
    fn each_view_is_on_its_side_and_upright() {
        let bounds = bounds(Vec3::ONE);
        let sides = [
            (View::Front, Vec3::Z, Vec3::X),
            (View::Right, Vec3::X, Vec3::NEG_Z),
            (View::Back, Vec3::NEG_Z, Vec3::NEG_X),
            (View::Left, Vec3::NEG_X, Vec3::Z),
            (View::Top, Vec3::Y, Vec3::X),
        ];
        for (view, side, right) in sides {
            let camera = Camera::named(view, &bounds, 1.0);
            let toward = (camera.eye() - camera.target).normalize();
            assert!(toward.dot(side) > 0.99, "{view:?}: {toward}");
            assert!(camera.axes()[0].dot(right) > 0.99, "{view:?}");
        }
        let top = Camera::named(View::Top, &bounds, 1.0);
        // The front is at the bottom of a picture taken from above.
        assert!(seen(&top, 1.0, &bounds, center(&bounds) + Vec3::Z * 0.3).y < -0.1);
    }

    #[test]
    fn eyes_are_at_their_height_above_the_ground() {
        let mut bounds = bounds(Vec3::new(1.0, 0.4, 1.0));
        bounds.min.y -= 5.0;
        bounds.max.y -= 5.0;
        let camera = Camera::at_eye_level(&bounds, 90.0, 1.6, 3.0, 60.0);
        let eye = camera.eye();
        assert!((eye.y - (bounds.min.y + 1.6)).abs() < 1e-4);
        assert!((eye.x - (center(&bounds).x + 3.0)).abs() < 1e-4);
        assert!((eye.z - center(&bounds).z).abs() < 1e-4);
    }
}
