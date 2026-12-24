//! The eyes of someone who looks at a model, and the numbers of a camera that are accepted: the
//! same in a view of the project, on the command line and for whoever draws.

/// Farther than this, in metres, a number is a mistake.
const FARTHEST: f32 = 1e6;

/// The yaw of the view at three quarters, in degrees: the side the eyes are on when nothing is said.
pub const THREE_QUARTERS: f32 = 35.0;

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

/// The height of the eyes above the ground. Why it cannot be used, as for the numbers below.
pub fn height(value: f32) -> Result<(), &'static str> {
    near(value, "the height of the eyes is a length in metres")
}

/// A length or a place that is not absurd, and is a number. `message` says what it is.
pub fn near(value: f32, message: &'static str) -> Result<(), &'static str> {
    if value.abs() <= FARTHEST {
        Ok(())
    } else {
        Err(message)
    }
}

pub fn distance(value: f32) -> Result<(), &'static str> {
    if value > 0.0 && value <= FARTHEST {
        Ok(())
    } else {
        Err("the distance is a length above 0, in metres")
    }
}

pub fn field_of_view(value: f32) -> Result<(), &'static str> {
    if (1.0..=179.0).contains(&value) {
        Ok(())
    } else {
        Err("the field of view goes from 1 to 179 degrees")
    }
}

pub fn yaw(value: f32) -> Result<(), &'static str> {
    if value.is_finite() {
        Ok(())
    } else {
        Err("the yaw is a number of degrees")
    }
}
