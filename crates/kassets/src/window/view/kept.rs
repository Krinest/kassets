//! What was tried is still there when the model is not the same any more: the changes of a part that
//! is gone wait for it, and are said. And what a picture of the model is made from.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use gpui_design_system::fade;
use gpui_design_system::motion::HOVER;
use gpui_kit::{
    AnyElement, Context, DispatchPhase, Entity, IntoElement, MouseButton, MouseUpEvent,
    ParentElement, SharedString, Styled, Window, div,
};
use kassets_core::changes::{Changes, Choices, Looks, Target};
use kassets_core::scripts::is_script;

use super::ModelView;
use crate::output::shown;
use crate::window::card::Ready;
use crate::window::said::{self, MOST_LINES, Notice};

/// What it takes to draw a model away from the window.
pub struct Sitter {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// None when it is not the one that is shown: it has to be read.
    pub seen: Option<Seen>,
}

/// The model that is shown, as it is seen.
pub struct Seen {
    pub ready: Ready,
    pub looks: Arc<Looks>,
    /// What its script was run with.
    pub choices: Choices,
}

/// What is said of the changes that wait, still drawn while it goes away.
#[derive(Default)]
pub struct Waits {
    notice: Option<Arc<Notice>>,
    is_unfolded: bool,
    /// Of a script, by its file: the changed parts that it does not give any more.
    lost: Option<(SharedString, BTreeSet<Target>)>,
}

impl ModelView {
    /// Says which of the changed parts of a script are gone. A part that its settings take away
    /// waits in silence, and so do those that nothing is known of yet.
    pub fn say_lost(&mut self, file: SharedString, lost: BTreeSet<Target>, cx: &mut Context<Self>) {
        self.waits.lost = Some((file, lost));
        cx.notify();
    }

    fn is_lost(&self, part: &Target) -> bool {
        let Some(shown) = &self.shown else {
            return false;
        };
        let lost = self.waits.lost.as_ref();
        let lost = lost.filter(|(file, _)| *file == shown.file);
        !is_script(Path::new(&*shown.file)) || lost.is_some_and(|(_, lost)| lost.contains(part))
    }

    /// None without a device to draw with.
    pub fn sitter(&self, file: &SharedString) -> Option<Sitter> {
        let shared = (self.current)().filter(|shared| !shared.is_lost())?;
        let shown = self.shown.as_ref().filter(|shown| shown.file == *file);
        let looks = self.trials.looks().cloned();
        Some(Sitter {
            device: shared.device().clone(),
            queue: shared.queue().clone(),
            seen: shown.zip(looks).map(|(shown, looks)| Seen {
                ready: shown.ready.clone(),
                looks,
                choices: shown.settings.with.kept.clone(),
            }),
        })
    }

    /// The file that is in the picture, and which reading of it.
    pub fn in_picture(&self) -> Option<(SharedString, u64)> {
        let shown = self.shown.as_ref()?;
        Some((shown.file.clone(), shown.id()))
    }

    /// The changes whose part is not in the model any more, in the corner of the picture.
    pub(super) fn waits(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let changes = self.trials.seen();
        let waiting = self.trials.waiting().iter();
        let waiting: Vec<Target> = waiting.filter(|it| self.is_lost(it)).cloned().collect();
        let is_there = !waiting.is_empty();
        if let Some(changes) = changes.filter(|_| is_there) {
            self.waits.notice = Some(Arc::new(notice(&waiting, changes)));
        }
        let there = fade("waits-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            self.waits.notice = None;
            self.waits.is_unfolded = false;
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

/// A layer that is carried is let go wherever the pointer is: heard from the whole window.
pub fn end_gestures(view: Entity<ModelView>, window: &mut Window) {
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
            return;
        }
        view.update(cx, |view, cx| view.let_go_of_layer(window, cx));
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
