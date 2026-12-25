//! How two models share a picture: where the other one stands, how both are framed, and what each has
//! of the picture. The command line and the window say it the same way.

use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;

use crate::camera::center;

/// The other model. The middles of the two are at the same place of one ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Company {
    pub size: Vec3,
    /// Each model has its half of the picture. They have all of it otherwise, one over the other.
    pub is_beside: bool,
}

impl Company {
    /// Its box, where the model of these bounds is.
    pub fn bounds(&self, host: &Bounds) -> Bounds {
        let middle = center(host);
        let half = self.size / 2.0;
        Bounds {
            min: Vec3::new(middle.x - half.x, host.min.y, middle.z - half.z),
            max: Vec3::new(
                middle.x + half.x,
                host.min.y + self.size.y,
                middle.z + half.z,
            ),
        }
    }

    /// The box of both.
    pub fn both(&self, host: &Bounds) -> Bounds {
        host.and(self.bounds(host))
    }

    /// The shape of what each model has of a picture of this one.
    pub fn part_of(&self, aspect: f32) -> f32 {
        match self.is_beside {
            true => aspect / 2.0,
            false => aspect,
        }
    }
}

/// How a picture is shared by the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Where the line is, as a share of the width.
    pub line: f32,
    /// How far each one is from the middle, in shares of the height.
    pub host: f32,
    pub guest: f32,
    pub there: f32,
    pub apart: f32,
}

impl Cut {
    /// Of a picture of this shape, of which the two have `left`, in shares of its height. `line` is the
    /// one of the curtain, as a share of what they have. `apart` goes from one over the other, 0, to
    /// one beside the other, 1, and `there` to 1 as the guest comes, from the right.
    pub fn new(aspect: f32, left: f32, line: f32, apart: f32, there: f32) -> Self {
        let between = |from: f32, to: f32, share: f32| from + (to - from) * share;
        let line = left * between(line, 0.5, apart);
        Self {
            line: between(aspect, line, there) / aspect,
            host: -left / 4.0 * apart * there,
            guest: left / 4.0 * apart,
            there,
            apart,
        }
    }
}
