//! What is tried is kept when it is asked for, at the foot of the panel: over the variant it was
//! tried on, or under a name that is asked there. The view asks; the window writes.

use std::collections::HashSet;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{AskedName, Button, fade};
use gpui_kit::{
    App, Context, Div, EventEmitter, IntoElement, ParentElement, SharedString, Styled, Window, div,
    px,
};
use kassets_core::variants::{LONGEST_NAME, folded, name_of};

use super::ModelView;
use crate::output::shown;

/// What is seen of the model has to be written in the project.
pub struct Keep {
    /// The name of a new variant, or of one it takes the place of. None for the one it was tried
    /// on.
    pub name: Option<SharedString>,
}

impl EventEmitter<Keep> for ModelView {}

/// What was kept last has to be taken back.
pub struct TakeBack;

impl EventEmitter<TakeBack> for ModelView {}

/// The name that is asked.
#[derive(Default)]
pub struct Keeping {
    is_asked: bool,
    /// The one that could not be used: it is not to be typed again.
    proposed: SharedString,
}

impl ModelView {
    /// `Keep`, or `As new`: writes over what the model wears, or asks for a name. Of no effect when
    /// nothing is to be kept.
    pub fn ask_to_keep(&mut self, is_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.trials.finish();
        let Some(worn) = self.trials.worn() else {
            return;
        };
        let is_unkept = self.trials.is_unkept(&worn);
        let is_on_one = worn.variant.is_some();
        // Another name for what is kept already is a copy of it, to go on from.
        if self.shown.is_none() || !(is_unkept || is_new && is_on_one) {
            return;
        }
        if is_on_one && !is_new {
            cx.emit(Keep { name: None });
        } else {
            if !self.panel.is_open() {
                self.turn_panel(true, window, cx);
            }
            self.keeping.is_asked = true;
        }
        cx.notify();
    }

    /// The name to ask with, the next time: what was typed was not written.
    pub fn propose(&mut self, name: SharedString) {
        self.keeping.proposed = name;
    }

    /// What is written keeps no name for the next one.
    pub fn was_kept(&mut self) {
        self.keeping.proposed = SharedString::default();
    }

    /// At the right of the foot, once there is something to keep.
    pub(super) fn keep_buttons(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let worn = self.trials.worn();
        let variant = worn.and_then(|worn| self.trials.variants.get(&worn).cloned());
        let is_unkept = self.trials.history().is_unkept;
        let there = fade("keep-there", is_unkept, HOVER, window, cx);
        let new = fade(
            "as-new-there",
            is_unkept && variant.is_some(),
            HOVER,
            window,
            cx,
        );
        let what = match &variant {
            Some(variant) => format!("Keep in {} (Ctrl S)", shown(&variant.name)),
            None => "Keep under a name (Ctrl S)".to_owned(),
        };
        let as_new = (new > 0.0).then(|| {
            let button = Button::secondary("part-as-new", "As new")
                .tooltip("Keep under another name (Ctrl Shift S)")
                .disabled(!is_unkept)
                .on_click(cx.listener(|view, _, window, cx| view.ask_to_keep(true, window, cx)));
            div().opacity(new).child(button)
        });
        let keep = (there > 0.0).then(|| {
            let button = Button::primary("part-keep", "Keep")
                .tooltip(what)
                .disabled(!is_unkept)
                .on_click(cx.listener(|view, _, window, cx| view.ask_to_keep(false, window, cx)));
            div().opacity(there).child(button)
        });
        div()
            .ml_auto()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(as_new)
            .children(keep)
    }

    /// The foot, and the field that takes its place while a name is asked.
    pub(super) fn asked_name(&self, foot: Div, cx: &mut Context<Self>) -> AskedName {
        let worn = self.trials.worn();
        let taken = worn
            .iter()
            .flat_map(|worn| self.trials.variants.list(&worn.file));
        let taken: HashSet<String> = taken.map(|variant| folded(&variant.name)).collect();
        let (done, named) = (cx.weak_entity(), cx.weak_entity());
        AskedName::new(
            "part-name",
            self.keeping.is_asked,
            move |_, cx| {
                // The view may be closed.
                let _ = done.update(cx, |view, cx| {
                    view.keeping.is_asked = false;
                    cx.notify();
                });
            },
            move |name, _: &App| {
                let word = match taken.contains(&folded(name)) {
                    true => "Replace",
                    false => "Keep",
                };
                let why = name_of(name).is_none().then(|| {
                    let most = format!("A name is one line of {LONGEST_NAME} characters at most.");
                    most.into()
                });
                (word.into(), why)
            },
            move |name, _, cx| {
                // The same.
                let _ = named.update(cx, |_, cx| cx.emit(Keep { name: Some(name) }));
                Ok(())
            },
        )
        .proposed(self.keeping.proposed.clone())
        .child(foot.into_any_element())
    }
}
