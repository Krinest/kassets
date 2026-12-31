//! What a picture is made of, besides the model.

use kassets_core::glam::{Mat4, Vec3};
use kassets_core::pixels::Filter;

use crate::{Beside, Camera};

/// Describes a picture. The same request on the same model gives the same picture, in the window
/// and on the command line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub camera: Camera,
    pub light: Light,
    /// How much of the light of the inside there is in place of the one of the studio, from 0 to 1:
    /// from every side, and stopped by nothing. It is for what is under a roof.
    pub inside: f32,
    pub background: Background,
    pub textures: Filter,
    /// The shadow of the model on the ground, which is at its lowest point unless `ground` says.
    pub shadow: bool,
    /// The height of the ground, in the space of the model as it is drawn. None for its lowest point:
    /// a window keeps a ground lower than that while the model moves, which one picture never does.
    pub ground: Option<f32>,
    /// Lines on the ground every 10 cm, stronger every metre.
    pub grid: bool,
    /// Something of a known size, with its own shadow. The model is drawn as without it.
    pub beside: Option<Beside>,
    pub growth: Growth,
    /// Only for a model [in its pieces](crate::Prepared::with_pieces).
    pub breaking: Breaking,
    /// How far to the right the picture is slid, in shares of its height. The camera does not move:
    /// the same is seen from the same place.
    pub aside: f32,
    pub width: u32,
    pub height: u32,
}

impl Request {
    /// A picture with the usual light, background and shadow.
    pub fn new(camera: Camera, width: u32, height: u32) -> Self {
        Self {
            camera,
            light: Light::default(),
            inside: 0.0,
            background: Background::Studio,
            textures: Filter::Smooth,
            shadow: true,
            ground: None,
            grid: false,
            beside: None,
            growth: Growth::default(),
            breaking: Breaking::default(),
            aside: 0.0,
            width,
            height,
        }
    }

    /// What is seen at a point of the picture, in its pixels from its upper left corner: where the eye is
    /// and the way it looks there, in the space of the model. That way goes 1 metre further from the eye, as
    /// the camera measures it.
    pub fn ray(&self, at: [f32; 2]) -> (Vec3, Vec3) {
        let camera = self.growth.camera(&self.camera);
        let [right, up, back] = camera.axes();
        let high = (camera.field_of_view.to_radians() / 2.0).tan();
        let across = at[0] / self.width as f32 * 2.0 - 1.0;
        // The other way than the picture, which is slid.
        let across = across * self.aspect() - self.aside * 2.0;
        let above = 1.0 - at[1] / self.height as f32 * 2.0;
        (camera.eye(), (right * across + up * above) * high - back)
    }

    pub(crate) fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
}

/// How the pieces of a model are drawn. At first they are the model, with its cracks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Breaking {
    /// How far they are from each other, from 0 to 1: at 1, the middle of each is twice as far from the
    /// foot of the model. What is not broken goes away too, so that nothing goes through anything.
    pub apart: f32,
    /// How much of the colour of each piece there is in place of its material, from 0 to 1. What is not
    /// broken is then grey.
    pub colours: f32,
    /// How much of the cracks is left out, from 0 to 1: in a window they come and go.
    pub faint: f32,
}

/// A model that is drawn in another size than its own, on its way from one to the other. The camera, and
/// what is beside the model, are those of the picture: neither of them grows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Growth {
    /// So many times its own size.
    pub by: f32,
    /// The point of the model that does not move, and where it is in the picture.
    pub from: Vec3,
    pub to: Vec3,
    /// How far from its place what is beside the model is.
    pub apart: Vec3,
}

impl Default for Growth {
    fn default() -> Self {
        Self {
            by: 1.0,
            from: Vec3::ZERO,
            to: Vec3::ZERO,
            apart: Vec3::ZERO,
        }
    }
}

impl Growth {
    /// The camera that sees the model in its own size as the one of the picture sees it grown. All that
    /// is of the model, its light and its ground included, is then drawn as it always is.
    pub(crate) fn camera(&self, camera: &Camera) -> Camera {
        // To the last bit when nothing grows.
        if *self == Self::default() {
            return *camera;
        }
        Camera {
            target: self.from + (camera.target - self.to) / self.by,
            distance: camera.distance / self.by,
            ..*camera
        }
    }

    /// From what is beside the model to where that camera has to see it.
    pub(crate) fn beside(&self) -> Mat4 {
        if *self == Self::default() {
            return Mat4::IDENTITY;
        }
        Mat4::from_translation(self.from)
            * Mat4::from_scale(Vec3::splat(1.0 / self.by))
            * Mat4::from_translation(self.apart - self.to)
    }
}

/// Where the main light comes from, in degrees. It does not follow the camera, and the rest of the
/// studio turns with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// As the yaw of a [`Camera`]: 0 in front of the model.
    pub yaw: f32,
    /// Above the ground, from 0 to 90.
    pub pitch: f32,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            yaw: -42.0,
            pitch: 50.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    /// A grey, the same whatever the theme of the window.
    Studio,
    /// Nothing: only the model, and its shadow, are in the picture.
    Transparent,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FIELD_OF_VIEW;

    #[test]
    fn a_ray_goes_through_what_is_drawn_there() {
        let camera = Camera {
            target: Vec3::new(0.3, 0.5, -0.2),
            yaw: 30.0,
            pitch: 20.0,
            distance: 3.0,
            field_of_view: FIELD_OF_VIEW,
        };
        let mut request = Request::new(camera, 640, 480);
        request.aside = 0.1;
        let point = Vec3::new(0.1, 0.8, 0.4);
        let slid = Mat4::from_translation(Vec3::X * (request.aside * 2.0 / request.aspect()));
        let seen = slid * camera.view_projection(request.aspect(), 0.1);
        let seen = seen.project_point3(point);
        let at = [(seen.x + 1.0) * 320.0, (1.0 - seen.y) * 240.0];
        let (from, towards) = request.ray(at);
        let far = -camera.axes()[2].dot(point - from);
        assert!((from + towards * far).distance(point) < 1e-4);
    }
}
