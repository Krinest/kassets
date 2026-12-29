//! Notes the places of the parts along a movement. Not yet.

use std::fmt;
use std::time::Duration;

use kassets_core::motions::{Motion, Noted};

use crate::{Asked, Made, ScriptError, Stop};

pub const TOLERANCE: f32 = 0.001;
pub const MOST_MOMENTS: usize = 1000;
pub const LONGEST: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub enum Unnoted {
    Run { with: String, error: ScriptError },
    Refused(String),
    Stopped,
}

impl fmt::Display for Unnoted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

pub fn note(
    _: &Motion,
    _: &Made,
    _: &Asked,
    _: &Stop,
    _: impl FnMut(&Asked) -> Result<Made, ScriptError>,
) -> Result<Noted, Unnoted> {
    Err(Unnoted::Refused("nothing is noted yet".to_owned()))
}
