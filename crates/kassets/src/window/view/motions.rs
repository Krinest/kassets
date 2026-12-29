//! The movements that a script declares, in the window: nothing of them yet.

use kassets_render::Noting;

use super::ModelView;

impl ModelView {
    /// What became of a movement of the model that is shown.
    pub fn noting(&self, motion: &str) -> Option<Noting> {
        self.shown.as_ref()?.read.as_ref()?.noting(motion)
    }

    /// The movement that is played, or still on one of its moments, by its name.
    pub fn moved_by(&self) -> Option<&str> {
        None
    }
}
