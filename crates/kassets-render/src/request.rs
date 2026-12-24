//! What a picture is made of, besides the model.

use crate::{Beside, Camera};

/// Describes a picture. The same request on the same model gives the same picture, in the window
/// and on the command line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub camera: Camera,
    pub light: Light,
    pub background: Background,
    pub textures: Filter,
    /// The shadow of the model on the ground, which is at its lowest point.
    pub shadow: bool,
    /// Lines on the ground every 10 cm, stronger every metre.
    pub grid: bool,
    /// Something of a known size, with its own shadow. The model is drawn as without it.
    pub beside: Option<Beside>,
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
            background: Background::Studio,
            textures: Filter::Smooth,
            shadow: true,
            grid: false,
            beside: None,
            aside: 0.0,
            width,
            height,
        }
    }

    pub(crate) fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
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

/// How a texture is seen from close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Smooth,
    /// The pixels of the texture have sharp edges. From afar both are the same: a pixel of the
    /// picture then covers many of the texture.
    Sharp,
}
