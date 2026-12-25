//! What a person asks for, before it is a [`Request`](crate::Request): where to look from, and
//! the numbers that are accepted. The command line and the window say it the same way.

use kassets_core::eyes::{self, EyeLevel, Sight};
use kassets_core::model::Bounds;

use crate::{Camera, Company, Light, View};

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

    /// The same when another model is there: a side is framed for the two. The eyes of someone look at
    /// the first one, wherever they are.
    pub fn camera_with(&self, bounds: &Bounds, company: &Company, aspect: f32) -> Camera {
        match *self {
            Self::Side(view) => Camera::named(view, &company.both(bounds), company.part_of(aspect)),
            Self::EyeLevel(..) | Self::Exact(_) => self.camera(bounds, aspect),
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
            Self::Exact(camera) => Sight::from(camera).check(),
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
