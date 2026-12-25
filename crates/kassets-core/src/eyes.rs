//! The eyes of someone who looks at a model, and the numbers of a camera that are accepted: the
//! same in a view of the project, on the command line and for whoever draws.

/// Farther than this, in metres, a number is a mistake.
const FARTHEST: f32 = 1e6;

/// The yaw of the view at three quarters, in degrees: the side the eyes are on when nothing is said.
pub const THREE_QUARTERS: f32 = 35.0;

/// The sides of a model and their yaw, by the names that a view and the command line take.
const SIDES: [(&str, f32); 5] = [
    ("three-quarters", THREE_QUARTERS),
    ("front", 0.0),
    ("right", 90.0),
    ("back", 180.0),
    ("left", -90.0),
];

/// This near a side, in degrees, it is still that side.
const NEAR_A_SIDE: f32 = 5.0;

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

/// The name of the side that the eyes are on at this yaw, any number of turns around. None when they
/// are near none.
pub fn side(yaw: f32) -> Option<&'static str> {
    let is_near = |side: f32| {
        let apart = (yaw - side).rem_euclid(360.0);
        apart.min(360.0 - apart) <= NEAR_A_SIDE
    };
    let mut sides = SIDES.into_iter();
    sides.find(|(_, side)| is_near(*side)).map(|(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_is_named_from_near_it_and_after_any_turn() {
        for (yaw, name) in [
            (0.0, Some("front")),
            (THREE_QUARTERS, Some("three-quarters")),
            (90.0, Some("right")),
            (180.0, Some("back")),
            (-90.0, Some("left")),
            // Near one, on both sides of the turn.
            (175.0, Some("back")),
            (-175.0, Some("back")),
            (-5.0, Some("front")),
            (355.0, Some("front")),
            (265.0, Some("left")),
            // More than a turn.
            (360.0, Some("front")),
            (-540.0, Some("back")),
            (755.0, Some("three-quarters")),
            // Near none.
            (174.0, None),
            (-174.0, None),
            (354.0, None),
            (-35.0, None),
            (60.0, None),
        ] {
            assert_eq!(side(yaw), name, "{yaw}");
        }
    }
}
