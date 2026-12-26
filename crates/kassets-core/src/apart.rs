//! Which pieces of a model touch nothing.

use crate::model::Model;

/// What holds the pieces of a model together, whatever the distance.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Apart {}

/// Pieces that hold together, apart from the model.
pub(crate) struct Floating {
    /// The part of the largest of them.
    pub part: usize,
    /// How far they are from the nearest other piece, in metres.
    pub far: f64,
    /// The part of that piece.
    pub nearest: usize,
}

impl Apart {
    /// The least distance under which the model holds in one.
    pub fn farthest(&self) -> Option<f64> {
        None
    }

    /// Why some of it was not looked at.
    pub(crate) fn unseen(&self) -> Option<String> {
        None
    }

    /// What holds apart from the model when pieces nearer than `most` hold together.
    pub(crate) fn floating(&self, _most: f64) -> Vec<Floating> {
        Vec::new()
    }
}

pub(crate) fn measure(_model: &Model) -> Apart {
    Apart {}
}
