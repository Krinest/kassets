//! What a person asks for, before it is a [`Request`](crate::Request): where to look from, and
//! the numbers that are accepted. The command line and the window say it the same way.

use kassets_core::model::Bounds;

use crate::{Camera, Light, View};

/// The side of a picture when none is asked for.
pub const SIDE: u32 = 1024;
/// The longest side of a picture: one of 8192 x 8192 already takes gigabytes to draw.
pub const LONGEST_SIDE: u32 = 8192;
/// Farther than this, in metres, a number is a mistake.
const FARTHEST: f32 = 1e6;

/// The eyes of someone who looks at the model, in metres and degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeLevel {
    /// Above the ground.
    pub height: f32,
    /// From the middle of the model, on the ground.
    pub distance: f32,
    pub field_of_view: f32,
}

impl Default for EyeLevel {
    fn default() -> Self {
        Self {
            height: 1.6,
            distance: 3.0,
            field_of_view: 60.0,
        }
    }
}

/// Where a model is looked at from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viewpoint {
    /// The whole model, from a side.
    Side(View),
    /// From the eyes of someone, turned as for [`View::ThreeQuarters`].
    EyeLevel(EyeLevel),
    Exact(Camera),
}

impl Viewpoint {
    /// The camera for this model. `aspect` is the width of the picture over its height.
    pub fn camera(&self, bounds: &Bounds, aspect: f32) -> Camera {
        match *self {
            Self::Side(view) => Camera::named(view, bounds, aspect),
            Self::EyeLevel(eyes) => Camera::at_eye_level(
                bounds,
                View::ThreeQuarters.angles().0,
                eyes.height,
                eyes.distance,
                eyes.field_of_view,
            ),
            Self::Exact(camera) => camera,
        }
    }

    /// Why a number cannot be used.
    pub fn check(&self) -> Result<(), &'static str> {
        match *self {
            Self::Side(_) => Ok(()),
            Self::EyeLevel(eyes) => {
                near(eyes.height, "the height of the eyes is a length in metres")?;
                distance(eyes.distance)?;
                field_of_view(eyes.field_of_view)
            }
            Self::Exact(camera) => {
                for value in camera.target.to_array() {
                    near(value, "the target is a place in metres")?;
                }
                if !camera.yaw.is_finite() {
                    return Err("the yaw is a number of degrees");
                }
                if !(-90.0..=90.0).contains(&camera.pitch) {
                    return Err("the pitch goes from -90 to 90 degrees");
                }
                distance(camera.distance)?;
                field_of_view(camera.field_of_view)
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

/// A length or a place that is not absurd, and is a number.
fn near(value: f32, message: &'static str) -> Result<(), &'static str> {
    if value.abs() <= FARTHEST {
        Ok(())
    } else {
        Err(message)
    }
}

fn distance(value: f32) -> Result<(), &'static str> {
    if value > 0.0 && value <= FARTHEST {
        Ok(())
    } else {
        Err("the distance is a length above 0, in metres")
    }
}

fn field_of_view(value: f32) -> Result<(), &'static str> {
    if (1.0..=179.0).contains(&value) {
        Ok(())
    } else {
        Err("the field of view goes from 1 to 179 degrees")
    }
}
