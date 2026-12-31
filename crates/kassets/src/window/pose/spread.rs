//! The pieces of a model, away from each other: they take more room than it does.

use gpui_design_system::motion::COVER;
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::{Moment, Pose};

/// What the pieces take, and the camera that stepped back for them.
#[derive(Clone, Debug, Default)]
pub(super) struct Spread {
    pub(super) bounds: Option<Bounds>,
    stepped: Option<Camera>,
}

impl Pose {
    /// The pieces of the model take this box, and those of what is alone the second one. None for a model
    /// that is whole. The camera steps back when they would leave the picture, from the same side, and
    /// comes near again with them unless a hand moved it since.
    pub fn spread(&mut self, whole: Option<Bounds>, alone: Option<Bounds>, at: Moment) {
        let was_whole = self.is_whole();
        self.spread.bounds = whole;
        if let (Some(seen), Some(bounds)) = (&mut self.alone, alone) {
            seen.bounds = bounds;
        }
        let stepped = self.spread.stepped.take();
        // The numbers of the eye level say where the eyes are, whatever is seen from there.
        if self.is_at_eye_level {
            return;
        }
        let had_stepped = stepped.is_some_and(|camera| camera == self.free.camera);
        if !had_stepped && (!was_whole || self.is_whole()) {
            return;
        }
        self.frame();
        self.travel(COVER, at);
        self.place_again(COVER, at);
        self.spread.stepped = whole.map(|_| self.free.camera);
    }

    /// The model is whole: nothing moves. The same one may have its pieces again soon, and the camera that
    /// stepped back for them is still where it was.
    pub fn gather(&mut self, is_same: bool) {
        self.spread.bounds = None;
        self.spread.stepped.take_if(|_| !is_same);
    }
}
