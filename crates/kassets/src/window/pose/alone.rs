//! What is seen alone: `Centre` and the views frame it, and the camera goes back to where it was.

use gpui_design_system::motion::{COVER, Motion};
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::aside::Place;
use super::spread::Stepped;
use super::{Free, Moment, Pose};

/// Where the camera was before, which is the one that is kept.
#[derive(Clone, Debug)]
pub(super) struct Alone {
    /// The box of what is seen.
    pub(super) bounds: Bounds,
    pub(super) free: Free,
    pub(super) is_at_eye_level: bool,
    /// Whether that one had stepped back for the pieces.
    stepped: Option<Stepped>,
    place: (Place, f32),
}

impl Pose {
    /// Comes near enough for what is in these bounds, from the same side, out of the eye level.
    /// Without them, nothing moves. The camera of before is kept until [`Self::leave_alone`].
    pub fn look_alone(&mut self, bounds: Option<Bounds>, at: Moment) {
        self.free_camera(at);
        self.leave_cover(at);
        let bounds = bounds.unwrap_or(self.bounds);
        match &mut self.alone {
            Some(alone) => alone.bounds = bounds,
            None => {
                self.alone = Some(Alone {
                    bounds,
                    free: self.free,
                    is_at_eye_level: self.is_at_eye_level,
                    stepped: self.spread.stepped.take(),
                    place: (self.aside.place, self.aside.home),
                });
            }
        }
        let Camera { yaw, pitch, .. } = self.camera(at.now);
        self.is_at_eye_level = false;
        self.free.named = None;
        (self.free.camera.yaw, self.free.camera.pitch) = (yaw, pitch);
        self.frame();
        self.travel(COVER, at);
        self.place_framed(COVER, at);
    }

    /// What is alone has another box, for the model was read again: nothing moves.
    pub fn alone_in(&mut self, bounds: Option<Bounds>) {
        let whole = self.bounds;
        if let Some(alone) = &mut self.alone {
            alone.bounds = bounds.unwrap_or(whole);
        }
    }

    /// The camera goes back to where it was before.
    pub fn leave_alone(&mut self, at: Moment) {
        let Some(alone) = self.alone.take() else {
            return;
        };
        self.free_camera(at);
        self.leave_cover(at);
        self.back_from(alone);
        self.travel(COVER, at);
        self.glide(COVER, at);
    }

    /// The same at once, for another model or another tab.
    pub fn forget_alone(&mut self) {
        let Some(alone) = self.alone.take() else {
            return;
        };
        self.back_from(alone);
        self.goal = self.wanted();
        self.way = Motion::settled(1.0);
        self.jump();
    }

    fn back_from(&mut self, alone: Alone) {
        self.free = alone.free;
        self.is_at_eye_level = alone.is_at_eye_level;
        self.spread.stepped = alone.stepped;
        (self.aside.place, self.aside.home) = alone.place;
        // The model may have another shape since.
        if self.free.named.is_some() {
            self.frame();
        }
    }

    /// The box that is framed: what is alone, or the whole model, in its pieces when they are apart.
    pub(super) fn framed_bounds(&self) -> Bounds {
        let alone = self.alone.as_ref().map(|alone| alone.bounds);
        alone.or(self.spread.bounds).unwrap_or(self.bounds)
    }

    /// The camera and the eye level that are kept, whatever is seen alone or in its pieces.
    pub(super) fn kept_free(&self) -> (&Free, bool) {
        let (free, stepped, is_at_eye_level) = match &self.alone {
            Some(alone) => (&alone.free, &alone.stepped, alone.is_at_eye_level),
            None => (&self.free, &self.spread.stepped, self.is_at_eye_level),
        };
        let before = stepped.as_ref().and_then(|stepped| stepped.before(free));
        (before.unwrap_or(free), is_at_eye_level)
    }
}
