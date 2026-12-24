//! What a person asks for, before it is a [`Request`](crate::Request): where to look from, and
//! the numbers that are accepted. The command line and the window say it the same way.

use kassets_core::eyes::{self, EyeLevel};
use kassets_core::model::Bounds;

use crate::{Camera, Light, View};

/// The side of a picture when none is asked for.
pub const SIDE: u32 = 1024;
/// The longest side of a picture: one of 8192 x 8192 already takes gigabytes to draw.
pub const LONGEST_SIDE: u32 = 8192;

/// Where a model is looked at from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viewpoint {
    /// The whole model, from a side.
    Side(View),
    /// From the eyes of someone, and the yaw they are at: [`Camera::yaw`].
    EyeLevel(EyeLevel, f32),
    Exact(Camera),
}

impl Viewpoint {
    /// The camera for this model. `aspect` is the width of the picture over its height.
    pub fn camera(&self, bounds: &Bounds, aspect: f32) -> Camera {
        match *self {
            Self::Side(view) => Camera::named(view, bounds, aspect),
            Self::EyeLevel(eyes, yaw) => {
                Camera::at_eye_level(bounds, yaw, eyes.height, eyes.distance, eyes.field_of_view)
            }
            Self::Exact(camera) => camera,
        }
    }

    /// Why a number cannot be used.
    pub fn check(&self) -> Result<(), &'static str> {
        match *self {
            Self::Side(_) => Ok(()),
            Self::EyeLevel(eyes, yaw) => {
                eyes::height(eyes.height)?;
                eyes::distance(eyes.distance)?;
                eyes::field_of_view(eyes.field_of_view)?;
                eyes::yaw(yaw)
            }
            Self::Exact(camera) => {
                for value in camera.target.to_array() {
                    eyes::near(value, "the target is a place in metres")?;
                }
                eyes::yaw(camera.yaw)?;
                if !(-90.0..=90.0).contains(&camera.pitch) {
                    return Err("the pitch goes from -90 to 90 degrees");
                }
                eyes::distance(camera.distance)?;
                eyes::field_of_view(camera.field_of_view)
            }
        }
    }
}

impl Light {
    /// Why a number cannot be used.
    pub fn check(&self) -> Result<(), &'static str> {
        if !self.yaw.is_finite() {
            return Err("the yaw of the light is a number of degrees");
        }
        if !(0.0..=90.0).contains(&self.pitch) {
            return Err("the pitch of the light goes from 0 to 90 degrees");
        }
        Ok(())
    }
}
