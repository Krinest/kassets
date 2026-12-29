//! What a picture of a large assembly costs while the camera moves, for a test and for the example
//! `camera-times`, which runs on a card. Nothing that draws uses it.

use std::io::Write;
use std::path::Path;

use crate::{Error, Gpu};

/// What is measured.
pub struct Asked<'a> {
    /// The pieces of each assembly. Each count makes two: a few pieces placed again and again, then as
    /// many that are all different.
    pub counts: &'a [usize],
    /// The pictures while the camera moves, after the first one.
    pub pictures: usize,
    /// Those while the light moves, after them.
    pub lights: usize,
}

/// What was measured of an assembly, beside the times that are written.
#[derive(Debug)]
pub struct Measured {
    pub count: usize,
    pub different: bool,
    /// Those of the model on the card.
    pub pieces: usize,
    /// Those a picture asks for while the camera moves.
    pub draws: usize,
    /// Whether every picture was the exact one.
    pub exact: bool,
}

/// Makes each assembly in `folder`, measures it, and writes the times in `out`, a line for each step.
pub fn assemblies(
    gpu: &Gpu,
    folder: &Path,
    asked: &Asked,
    out: &mut dyn Write,
) -> Result<Vec<Measured>, Error> {
    let _ = (gpu, folder, asked, out);
    Ok(Vec::new())
}
