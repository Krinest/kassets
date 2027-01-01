//! What was done to make a zone: short, and right on another mesh of the same shape.

use std::sync::Arc;

use glam::Vec3;

use crate::model::FARTHEST;

/// The steps of one zone.
pub const MOST_STEPS: usize = 1_000;
/// The places of all its steps together.
pub const MOST_PLACES: usize = 20_000;

/// One thing that was done. The places are in the coordinates of the object at rest, and the lengths
/// in its unit.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The region that grows from the place of a click, up to a reach: see
    /// [`Region::weights`](super::Region::weights). None is the first reach of the mesh.
    Region { at: Vec3, reach: Option<f32> },
    /// A stroke of the brush, which is added.
    Paint { places: Vec<Vec3>, radius: f32 },
    /// The same, which is taken away.
    Erase { places: Vec<Vec3>, radius: f32 },
}

impl Step {
    /// The places it goes through.
    pub fn places(&self) -> &[Vec3] {
        match self {
            Self::Region { at, .. } => std::slice::from_ref(at),
            Self::Paint { places, .. } | Self::Erase { places, .. } => places,
        }
    }
}

/// All that was done, in its order. A copy costs nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Steps(Arc<[Step]>);

/// No number that is not one is held.
impl Eq for Steps {}

impl Steps {
    /// Else, what is wrong in them.
    pub fn new(steps: Vec<Step>) -> Result<Self, &'static str> {
        if steps.is_empty() {
            return Err("a zone has no step, so it is kept and changes nothing");
        }
        let places = steps.iter().map(|step| step.places().len());
        if steps.len() > MOST_STEPS || places.sum::<usize>() > MOST_PLACES {
            return Err(
                "a zone has more than 1,000 steps or 20,000 places, so it is kept and changes \
                 nothing",
            );
        }
        let is_near = |at: &Vec3| at.is_finite() && at.abs().max_element() <= FARTHEST;
        for step in &steps {
            if step.places().is_empty() || !step.places().iter().all(is_near) {
                return Err("a place of a zone is no place, so it is kept and changes nothing");
            }
            let is_right = match step {
                Step::Region { reach, .. } => {
                    reach.is_none_or(|reach| (0.0..=1.0).contains(&reach))
                }
                Step::Paint { radius, .. } | Step::Erase { radius, .. } => {
                    *radius > 0.0 && *radius <= FARTHEST
                }
            };
            if !is_right {
                return Err(
                    "a `reach` is not from 0 to 1, or a `radius` is no length, so the \
                            zone is kept and changes nothing",
                );
            }
        }
        Ok(Self(steps.into()))
    }

    pub fn list(&self) -> &[Step] {
        &self.0
    }
}
