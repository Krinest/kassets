//! What was tried is still there when the model is not the same any more: the changes of a part that
//! is gone wait for it, and are said. And what a picture of the model is made from.

use std::sync::Arc;

use gpui_design_system::fade;
use gpui_design_system::motion::HOVER;
use gpui_kit::{
    AnyElement, Context, DispatchPhase, Entity, IntoElement, MouseButton, MouseUpEvent,
    ParentElement, SharedString, Styled, Window, div,
};
use kassets_core::changes::{Changes, Looks, Target};

use super::ModelView;
use crate::output::shown;
use crate::window::card::Ready;
use crate::window::said::{self, MOST_LINES, Notice};

/// What it takes to draw a model away from the window.
pub struct Sitter {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// None when it is not the one that is shown: it has to be read.
    pub seen: Option<(Ready, Arc<Looks>)>,
}

/// What is said of the changes that wait, still drawn while it goes away.
#[derive(Default)]
pub struct Waits {
    notice: Option<Arc<Notice>>,
    is_unfolded: bool,
}

impl ModelView {
    /// None without a device to draw with.
    pub fn sitter(&self, file: &SharedString) -> Option<Sitter> {
        let shared = (self.current)().filter(|shared| !shared.is_lost())?;
        let shown = self.shown.as_ref().filter(|shown| shown.file == *file);
        let looks = self.trials.looks().cloned();
        Some(Sitter {
            device: shared.device().clone(),
            queue: shared.queue().clone(),
            seen: shown.map(|shown| shown.ready.clone()).zip(looks),
        })
    }

    /// The changes whose part is not in the model any more, in the corner of the picture.
    pub(super) fn waits(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.shown.as_ref();
        let changes = shown.and_then(|shown| self.trials.of(&shown.file));
        let waiting = self.trials.waiting();
        let is_there = !waiting.is_empty();
        if let Some(changes) = changes.filter(|_| is_there) {
            self.waits.notice = Some(Arc::new(notice(waiting, changes)));
        }
        let there = fade("waits-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            self.waits = Waits::default();
            return None;
        }
        let notice = self.waits.notice.clone()?;
        let is_open = self.waits.is_unfolded;
        let card = said::notice("waits", &notice, is_open, Self::unfold_waits, cx);
        Some(div().opacity(there).child(card).into_any_element())
    }

    fn unfold_waits(&mut self, is_unfolded: bool, cx: &mut Context<Self>) {
        self.waits.is_unfolded = is_unfolded;
        cx.notify();
    }
}

/// A control that is let go before the next image does not hear it: what was done would wait for the
/// next move of the pointer to be kept. Heard from the whole window, whatever is under the pointer:
/// a layer that is carried is let go there too.
pub fn end_gestures(view: Entity<ModelView>, window: &mut Window) {
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        view.update(cx, |view, cx| view.let_go_of_layer(window, cx));
        let view = view.downgrade();
        // After the control, which says where it was let go when it does hear it.
        cx.defer(move |cx| {
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                if view.trials.is_held() {
                    view.trials.finish();
                    cx.notify();
                }
            });
        });
    });
}

fn notice(waiting: &[Target], changes: &Changes) -> Notice {
    let title = match waiting.len() {
        1 => "1 changed part not in the file any more".to_owned(),
        many => format!("{many} changed parts not in the file any more"),
    };
    let lines = waiting.iter().take(MOST_LINES);
    let paths = lines.map(|target| {
        let settings = settings(target, changes).join(", ");
        SharedString::from(format!("{}: {settings}", place(target)))
    });
    let more = waiting.len().saturating_sub(MOST_LINES);
    let more = (more > 0).then(|| SharedString::from(format!("And {more} more.")));
    let after = "What was tried on them is kept, and comes back with them.";
    Notice {
        title: title.into(),
        paths: paths.collect(),
        sentences: more.into_iter().chain([after.into()]).collect(),
    }
}

/// As the list of the parts names it.
fn place(target: &Target) -> String {
    let named = |key: &str| {
        let name = key.replace("~1", "/").replace("~2", "#");
        match key {
            "" => "No material".to_owned(),
            _ => shown(&name.replace("~0", "~")),
        }
    };
    match target {
        Target::Model => "The whole model".to_owned(),
        Target::Material(material) => named(material),
        Target::Object(object) => named(object),
        Target::MaterialOf { object, material } => {
            format!("{} · {}", named(object), named(material))
        }
    }
}

fn settings(target: &Target, changes: &Changes) -> Vec<&'static str> {
    let is = changes.get(target);
    let all = [
        ("texture", is.texture.is_some()),
        ("pattern", is.pattern.is_some()),
        ("tint", is.tint.is_some()),
        ("roughness", is.roughness.is_some()),
        ("metal", is.metallic.is_some()),
        ("hidden", is.hidden),
        ("layers", !changes.layers(target).is_empty()),
    ];
    let said = all.into_iter().filter(|(_, is_said)| *is_said);
    said.map(|(word, _)| word).collect()
}
