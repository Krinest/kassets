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

/// Where a picture is seen from, to the last bit: around the point that is looked at. The eyes are told
/// by their angles and not by their place, which does not say what is up right above that point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// The point looked at, in metres.
    pub target: [f32; 3],
    /// Around the vertical axis, in degrees: 0 in front of the model, 90 on the side of its +X.
    pub yaw: f32,
    /// Above the target when positive, from -90 to 90.
    pub pitch: f32,
    /// From the target to the eyes.
    pub distance: f32,
    /// From the bottom of the picture to its top.
    pub field_of_view: f32,
}

impl Sight {
    /// Why a number cannot be used.
    pub fn check(&self) -> Result<(), &'static str> {
        for value in self.target {
            near(value, "the target is a place in metres")?;
        }
        yaw(self.yaw)?;
        if !(-90.0..=90.0).contains(&self.pitch) {
            return Err("the pitch goes from -90 to 90 degrees");
        }
        distance(self.distance)?;
        field_of_view(self.field_of_view)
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
