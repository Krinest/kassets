//! What is tried is kept when it is asked for, at the foot of the panel: over the variant it was
//! tried on, or under a name that is asked there. The view asks; the window writes.
//!
//! When something else has changed that variant meanwhile, a line over the picture asks which of the two
//! stays, and nothing is kept over it.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{AskedName, Button, Icon, Menu, Type, fade, palette, space, with_menu};
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EventEmitter,
    InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement,
    Styled, TestSupportExt, Window, div, px,
};
use kassets_core::variants::{LONGEST_NAME, folded, name_of};

use super::history::FOOT;
use super::{ModelView, sections};
use crate::output::shown;
use crate::window::parts::Unkept;
use crate::window::said::floating;
use crate::window::variants::{NOT_KEPT, Of};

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

/// What is tried is to be thrown away, on every model.
pub struct ThrowAll;

impl EventEmitter<ThrowAll> for ModelView {}

/// The name that is asked.
#[derive(Default)]
pub struct Keeping {
    is_asked: bool,
    /// What is kept under it is to be exported.
    then_export: bool,
    /// The one that could not be used: it is not to be typed again.
    proposed: SharedString,
    /// The pointer is on what says that something is not kept: what is changed is listed.
    is_listed: bool,
    /// What that says. It stays while it goes away.
    said: Arc<Unkept>,
    /// The name and the file of the variant that something else has changed, still said while that goes
    /// away.
    moved: (SharedString, SharedString),
    /// What the words that say it offer. Made once they are there.
    menu: Option<Entity<Menu>>,
}

impl Keeping {
    pub fn is_asked(&self) -> bool {
        self.is_asked
    }

    pub fn give_up(&mut self) {
        self.is_asked = false;
    }
}

impl ModelView {
    /// `Keep`, or `As new`: writes over what the model wears, or asks for a name. Of no effect when
    /// nothing is to be kept.
    pub fn ask_to_keep(&mut self, is_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        // So does the page of the limits, which has a foot of its own.
        if self.limiting.is_open() {
            if !is_new {
                self.save_limits(cx);
            }
            return;
        }
        // On its side, it is the script that is to be saved, as the foot says.
        if self.has_panel() && self.is_script_side() {
            if !is_new {
                self.save_script(cx);
            }
            return;
        }
        // Those of the pieces first: the foot of the panel says them alone.
        if !is_new && self.save_places(cx) {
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
        // What is tried on single pieces is for the script of the assembly to say.
        let is_unkept = self.trials.has_to_keep(&worn);
        let is_on_one = worn.variant.is_some();
        // Another name for what is kept already is a copy of it, to go on from.
        if self.shown.is_none() || !(is_unkept || is_new && is_on_one) {
            return;
        }
        let has_moved = self.trials.has_moved(&worn);
        if is_on_one && !is_new && !has_moved {
            let then_export = self.keeping.then_export;
            cx.emit(Keep {
                name: None,
                then_export,
            });
        } else {
            // The panel was shut on the side of the script.
            if self.is_script_side() {
                self.turn_side(false, false, window, cx);
            }
            // It is there as long as this is asked.
            self.keeping.is_asked = true;
        }
        cx.notify();
    }

    /// The variant that is worn was changed on the disk by something else, and something is tried on it:
    /// a line in the corner of the picture, which waits. Nothing else stops meanwhile.
    pub(super) fn moved_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let asked = self.trials.asked();
        let is_asked = asked.is_some();
        if let Some(variant) = asked {
            self.keeping.moved = (shown(&variant.name).into(), shown(&variant.path()).into());
        }
        let there = fade("variant-moved-there", is_asked, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let (name, file) = self.keeping.moved.clone();
        let title = SharedString::from(format!("{name} changed on the disk"));
        let line = || div().whitespace_nowrap().overflow_hidden().text_ellipsis();
        let words = div()
            .min_w_0()
            .mr(space::SM)
            .child(line().line_height(px(18.0)).child(title.clone()))
            .child(line().mono(11.0).text_color(palette(cx).mute).child(file));
        let take = Button::secondary("variant-take", "Take it")
            .tooltip("What is tried here comes back with Ctrl Z")
            .disabled(!is_asked)
            .on_click(cx.listener(|view, _, window, cx| view.take_theirs(window, cx)));
        let mine = Button::secondary("variant-mine", "Keep mine as new")
            .tooltip("Under another name (Ctrl Shift S)")
            .disabled(!is_asked)
            .on_click(cx.listener(|view, _, window, cx| {
                view.keeping.then_export = false;
                view.keep_or_name(true, window, cx);
            }));
        let card = floating(cx)
            .id("variant-moved")
            .role(Role::Status)
            .aria_label(title)
            .items_center()
            .flex_wrap()
            .max_w_full()
            .py(px(8.0))
            .pl(px(13.0))
            .pr(px(9.0))
            // What is done on it is not done on the picture.
            .occlude()
            .child(words)
            .child(take)
            .child(mine)
            .test_support();
        Some(div().opacity(there).child(card).into_any_element())
    }

    fn take_theirs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keeping.give_up();
        self.trials.take_the_disk();
        // The button goes away: the keys are for the picture again.
        window.focus(&self.focus, cx);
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
        let is_unkept = self.trials.history().has_to_keep;
        // Nothing is kept over what something else wrote.
        let can_keep = is_unkept && self.trials.asked().is_none();
        let there = fade("keep-there", can_keep, HOVER, window, cx);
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
            let stop = sections::stop_of("part-as-new", window, cx).tab_stop(is_unkept);
            let button = Button::secondary("part-as-new", "As new")
                .tooltip("Keep under another name (Ctrl Shift S)")
                .disabled(!is_unkept)
                .track_focus(&stop)
                .on_click(cx.listener(|view, _, window, cx| view.ask_to_keep(true, window, cx)));
            div().opacity(new).child(button)
        });
        let keep = (there > 0.0).then(|| {
            let stop = sections::stop_of("part-keep", window, cx).tab_stop(can_keep);
            let button = Button::primary("part-keep", "Keep")
                .tooltip(what)
                .disabled(!can_keep)
                .track_focus(&stop)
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

    /// Beside the arrow that gives all back: that something is not kept, and how much.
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
        let menu = self.keeping.menu.get_or_insert_with(|| {
            let view = cx.weak_entity();
            let throw = move |_: &mut Window, cx: &mut App| {
                // The window may be closed.
                let _ = view.update(cx, |_, cx| cx.emit(ThrowAll));
            };
            let (what, glyph) = ("Throw away all that is tried", Some(Icon::Trash));
            cx.new(|cx| {
                let menu = Menu::new("part-unkept-more", NOT_KEPT, cx).context();
                menu.entry("part-throw-all", what, glyph, throw)
            })
        });
        let menu = menu.clone();
        let unkept = &self.keeping.said;
        // What waits for a part that is not there is changed on none.
        let count = unkept.counted();
        let said = match &count {
            Some(count) => format!(
                "{NOT_KEPT}, {count} changed: {}",
                unkept.listed().join(", ")
            ),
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
            .cursor_pointer()
            .test_support();
        let (label, lit) = with_menu(label, &menu, window, cx);
        let label = label
            .rounded(px(4.0))
            .bg(palette(cx).hover.opacity(lit))
            .on_click(move |event: &ClickEvent, window, cx| {
                let at = Some(event.position());
                menu.update(cx, |menu, cx| menu.open_at(at, window, cx));
            });
        Some(label.into_any_element())
    }

    /// What is changed, over the foot, as long as the pointer is on what counts them.
    pub(super) fn unkept_list(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let is_there = self.keeping.is_listed && self.keeping.said.counted().is_some();
        let shown = fade("unkept-list-there", is_there, HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        let names = self.keeping.said.listed().into_iter().map(|name| {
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
        // Those that something else has changed are not written over: it is asked first.
        let taken = taken.filter_map(|variant| {
            let has_moved = self
                .trials
                .has_moved(&Of::on(&worn.as_ref()?.file, variant));
            Some((folded(&variant.name), has_moved))
        });
        let taken: HashMap<String, bool> = taken.collect();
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
                let there = taken.get(&folded(name));
                let word = match there {
                    Some(_) => "Replace",
                    None => "Keep",
                };
                if there == Some(&true) {
                    let why = "It changed on the disk. Give this another name.";
                    return (word.into(), Some(why.into()));
                }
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
