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
    /// The shadow of the model on the ground, which is at its lowest point.
    pub shadow: bool,
    /// Lines on the ground every 10 cm, stronger every metre.
    pub grid: bool,
    /// Something of a known size, with its own shadow. The model is drawn as without it.
    pub beside: Option<Beside>,
    pub growth: Growth,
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
            grid: false,
            beside: None,
            growth: Growth::default(),
            aside: 0.0,
            width,
            height,
        }
    }

    pub(crate) fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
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
