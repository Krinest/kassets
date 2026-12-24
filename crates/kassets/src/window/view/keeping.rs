//! What is tried is kept when it is asked for, at the foot of the panel: over the variant it was
//! tried on, or under a name that is asked there. The view asks; the window writes.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{AskedName, Button, Type, fade, palette};
use gpui_kit::{
    AnyElement, App, Context, Div, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::variants::{LONGEST_NAME, folded, name_of};

use super::ModelView;
use super::history::FOOT;
use crate::output::shown;
use crate::window::parts::Unkept;
use crate::window::said::floating;
use crate::window::variants::NOT_KEPT;

/// What is seen of the model has to be written in the project.
pub struct Keep {
    /// The name of a new variant, or of one it takes the place of. None for the one it was tried
    /// on.
    pub name: Option<SharedString>,
    /// It is kept to be exported, which comes next.
    pub then_export: bool,
}

impl EventEmitter<Keep> for ModelView {}

/// What was kept last has to be taken back.
pub struct TakeBack;

impl EventEmitter<TakeBack> for ModelView {}

/// The name that is asked.
#[derive(Default)]
pub struct Keeping {
    is_asked: bool,
    /// What is kept under it is to be exported.
    then_export: bool,
    /// The one that could not be used: it is not to be typed again.
    proposed: SharedString,
    /// The pointer is on what says that something is not kept: the changed parts are listed.
    is_listed: bool,
    /// What that says. It stays while it goes away.
    said: Arc<Unkept>,
}

impl ModelView {
    /// `Keep`, or `As new`: writes over what the model wears, or asks for a name. Of no effect when
    /// nothing is to be kept.
    pub fn ask_to_keep(&mut self, is_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        // In the text, it is the script that is to be saved, and here it is only read.
        if self.scripting.has_keys(window, cx) {
            return;
        }
        self.keeping.then_export = false;
        self.keep_or_name(is_new, window, cx);
    }

    /// `Keep`, by who wants the file of what is tried: it is exported once it is kept.
    pub fn keep_to_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keeping.then_export = true;
        self.keep_or_name(false, window, cx);
    }

    fn keep_or_name(&mut self, is_new: bool, window: &mut Window, cx: &mut Context<Self>) {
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
            let then_export = self.keeping.then_export;
            cx.emit(Keep {
                name: None,
                then_export,
            });
        } else {
            if !self.panel.is_open() {
                self.turn_panel(true, window, cx);
            }
            if self.is_script_side() {
                self.turn_side(false, false, window, cx);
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

    /// Beside the arrow that gives all back: that something is not kept, and of how many parts.
    pub(super) fn unkept_said(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_unkept = self.trials.history().is_unkept;
        if is_unkept {
            self.keeping.said = self.trials.unkept();
        } else {
            self.keeping.is_listed = false;
        }
        let there = fade("unkept-there", is_unkept, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let unkept = &self.keeping.said;
        // What waits for a part that is not there is changed on none.
        let count = match unkept.count {
            0 => None,
            1 => Some("1 part".to_owned()),
            many => Some(format!("{many} parts")),
        };
        let said = match &count {
            Some(count) => format!("{NOT_KEPT}, {count} changed: {}", listed(unkept).join(", ")),
            None => NOT_KEPT.to_owned(),
        };
        let line = || div().whitespace_nowrap().overflow_hidden().text_ellipsis();
        let label = div()
            .id("part-unkept")
            .role(Role::Status)
            .aria_label(SharedString::from(said))
            .on_hover(cx.listener(|view, is_there, _, cx| {
                view.keeping.is_listed = *is_there;
                cx.notify();
            }))
            .flex_1()
            .min_w_0()
            .ml(px(4.0))
            .flex()
            .flex_col()
            .ui_text()
            .line_height(px(14.0))
            .opacity(there)
            .child(line().text_size(px(12.0)).child(NOT_KEPT))
            .children(count.map(|count| {
                line()
                    .text_size(px(11.0))
                    .text_color(palette(cx).mute)
                    .child(count)
            }))
            .test_support();
        Some(label.into_any_element())
    }

    /// The changed parts, over the foot, as long as the pointer is on what counts them.
    pub(super) fn unkept_list(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_there = self.keeping.is_listed && self.keeping.said.count > 0;
        let shown = fade("unkept-list-there", is_there, HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        let names = listed(&self.keeping.said).into_iter().map(|name| {
            div()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(name)
        });
        let list = floating(cx)
            .id("part-unkept-list")
            .absolute()
            .left(px(9.0))
            .right(px(9.0))
            .bottom(px(FOOT + 4.0))
            .flex_col()
            .gap(px(3.0))
            .px(px(10.0))
            .py(px(8.0))
            .opacity(shown)
            .children(names)
            .test_support();
        Some(list.into_any_element())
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
                let _ = named.update(cx, |view, cx| {
                    let then_export = view.keeping.then_export;
                    cx.emit(Keep {
                        name: Some(name),
                        then_export,
                    });
                });
                Ok(())
            },
        )
        .proposed(self.keeping.proposed.clone())
        .child(foot.into_any_element())
    }
}

/// The names of the changed parts, and how many more there are.
fn listed(unkept: &Unkept) -> Vec<SharedString> {
    let mut names = unkept.names.clone();
    let more = unkept.count.saturating_sub(names.len());
    if more > 0 {
        names.push(format!("and {more} more").into());
    }
    names
}
