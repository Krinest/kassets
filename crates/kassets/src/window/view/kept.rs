//! What a picture of the model is made from, away from the window, and the gestures that end wherever the
//! pointer is.

use std::collections::BTreeMap;

use gpui_kit::{DispatchPhase, Entity, MouseButton, MouseUpEvent, SharedString, Window};
use kassets_core::changes::{Changes, Choices, PieceTried};
use kassets_render::Shadows;

use super::ModelView;
use crate::window::card::Ready;
use crate::window::zoned::Wanted;

/// What it takes to draw a model away from the window.
pub struct Sitter {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub shadows: Shadows,
    /// None when it is not the one that is shown: it has to be read.
    pub seen: Option<Seen>,
}

/// The model that is shown, as it is seen.
pub struct Seen {
    pub ready: Ready,
    /// What its script was run with.
    choices: Choices,
    placed: BTreeMap<String, PieceTried>,
    /// It was made with the places that a hand gave as they are now.
    is_as_placed: bool,
    /// The zones it has.
    zones: Wanted,
}

impl Seen {
    /// Whether it only has to be dressed to be seen with these changes.
    pub fn is_for(&self, changes: &Changes) -> bool {
        let zones = Wanted::of(Some(changes));
        self.is_as_placed
            && self.choices == *changes.choices()
            && self.placed == *changes.placed()
            && (zones.is_empty() || zones == self.zones)
    }
}

impl ModelView {
    /// None without a device to draw with.
    pub fn sitter(&self, file: &SharedString) -> Option<Sitter> {
        let shared =
            (self.current)().filter(|it| !it.is_lost() && it.without_vulkan().is_none())?;
        let shown = self.shown.as_ref().filter(|shown| shown.file == *file);
        Some(Sitter {
            device: shared.device().clone(),
            queue: shared.queue().clone(),
            shadows: shared.shadows(),
            seen: shown.map(|shown| Seen {
                ready: shown.ready.clone(),
                choices: shown.settings.with.kept.clone(),
                placed: shown.settings.with.placed.clone(),
                is_as_placed: self.is_made_as_placed(),
                zones: shown.wanted(),
            }),
        })
    }

    /// The file that is in the picture, and which reading of it.
    pub fn in_picture(&self) -> Option<(SharedString, u64)> {
        let shown = self.shown.as_ref()?;
        Some((shown.file.clone(), shown.read_id()))
    }
}

/// A layer that is carried is let go wherever the pointer is: heard from the whole window.
pub fn end_gestures(view: Entity<ModelView>, window: &mut Window) {
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        view.update(cx, |view, cx| view.let_go_of_layer(window, cx));
    });
}
