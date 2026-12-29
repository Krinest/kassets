//! The look of a part: copied to be put on others, by the keys or by the menu of the part, or kept
//! under a name among the textures. The view knows whose look it is; the window goes to the disk and
//! to the clipboard of the desktop.

use std::sync::Arc;

use gpui_design_system::{AskedName, Icon, Menu};
use gpui_kit::{
    App, AppContext, Context, Div, Entity, EventEmitter, IntoElement, Keystroke, Modifiers,
    ParentElement, Pixels, Point, SharedString, Window,
};
use kassets_core::changes::{Appearance, Looks, Target};
use kassets_core::looks::{KeptLook, LONGEST_NAME, folded, name_of};
use kassets_render::{PieceKey, With};

use super::ModelView;
use crate::output::shown;
use crate::window::choice::How;
use crate::window::trials::Change;

/// Something about a look that is not for the view alone.
pub enum AboutLook {
    /// It goes to the clipboard.
    Copy(Seen),
    /// The one of the clipboard is put there.
    Put(Onto),
    /// It is kept under this name.
    Keep(Seen, SharedString),
    /// By their files.
    Rename(String, SharedString),
    Delete(String),
}

impl EventEmitter<AboutLook> for ModelView {}

/// The look of a part, as it is seen now.
#[derive(Clone)]
pub struct Seen {
    /// The file of the model, from the opened folder.
    pub file: SharedString,
    /// What its script was run with.
    pub with: With,
    pub looks: Arc<Looks>,
    pub piece: PieceKey,
    /// Of the part.
    pub name: SharedString,
}

/// The parts that take a look.
#[derive(Clone)]
pub struct Onto {
    file: SharedString,
    targets: Vec<Target>,
}

/// What the name that is asked is for.
#[derive(Clone, PartialEq)]
enum Naming {
    /// The look of what is chosen.
    New,
    /// The one of this file has another one.
    Of(String),
}

#[derive(Default)]
pub struct Looking {
    /// Those of the project, by name.
    kept: Arc<Vec<KeptLook>>,
    naming: Option<Naming>,
    /// The name that could not be used: it is not to be typed again.
    proposed: SharedString,
    /// Of the part, or of the kept look, that was pointed at last.
    pub menu: Option<Entity<Menu>>,
}

impl Looking {
    pub fn kept(&self) -> &[KeptLook] {
        &self.kept
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        *self = Self::default();
    }

    pub fn give_up(&mut self) {
        self.naming = None;
    }

    pub fn of_file(&self, file: &str) -> Option<&KeptLook> {
        self.kept.iter().find(|look| look.file == file)
    }

    /// Neither the case nor the accents tell two names apart.
    pub fn named(&self, name: &str) -> Option<&KeptLook> {
        let name = folded(name);
        self.kept.iter().find(|look| folded(&look.name) == name)
    }
}

impl ModelView {
    pub fn looking(&self) -> &Looking {
        &self.looking
    }

    /// These are the looks of the project now.
    pub fn looks_are(&mut self, kept: Vec<KeptLook>, cx: &mut Context<Self>) {
        self.looking.kept = Arc::new(kept);
        if let Some(Naming::Of(file)) = &self.looking.naming
            && self.looking.of_file(file).is_none()
        {
            self.looking.naming = None;
        }
        self.looks_changed(cx);
    }

    /// The name to ask with, the next time: what was typed was not written.
    pub fn propose_look(&mut self, name: SharedString) {
        self.looking.proposed = name;
    }

    /// The look of a part of the list. Of several pieces that differ, it is the one of the first.
    fn seen(&mut self, part: usize, cx: &mut Context<Self>) -> Option<Seen> {
        // What is only pointed at is not there.
        self.let_go(cx);
        self.trials.finish();
        let shown = self.shown.as_ref()?;
        let tree = self.parts.tree();
        Some(Seen {
            file: shown.file.clone(),
            with: shown.settings.with.clone(),
            looks: self.trials.looks()?.clone(),
            piece: tree.pieces(part).next()?,
            name: tree.get(part)?.read_shortly(),
        })
    }

    fn copy_look(&mut self, part: usize, cx: &mut Context<Self>) {
        if let Some(seen) = self.seen(part, cx) {
            cx.emit(AboutLook::Copy(seen));
        }
        cx.notify();
    }

    fn put_look(&mut self, cx: &mut Context<Self>) {
        let targets = self.parts.look_targets();
        if let Some(shown) = self.shown.as_ref().filter(|_| !targets.is_empty()) {
            let file = shown.file.clone();
            cx.emit(AboutLook::Put(Onto { file, targets }));
        }
    }

    /// Puts a look where it was asked for, in one step, unless another model is there by now.
    pub fn dress(&mut self, onto: &Onto, look: &Appearance, cx: &mut Context<Self>) {
        if self.shown.as_ref().is_some_and(|it| it.file == onto.file) {
            self.let_go(cx);
            self.changing.is_judged = true;
            self.trials.dress(&onto.targets, look);
            cx.notify();
        }
    }

    /// The same as a control does it, on all that is chosen.
    pub(super) fn tell_look(&mut self, change: Change, cx: &mut Context<Self>) {
        self.changing.is_judged = true;
        let parts = &self.parts;
        self.trials.change(change, None, || parts.look_targets());
        cx.notify();
    }

    /// Whether the key was one of the looks. None of them is typed in a field.
    pub(super) fn look_key(
        &mut self,
        pressed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(on) = self.parts.on() else {
            return false;
        };
        let is_menu = match pressed.key.as_str() {
            "menu" => !pressed.modifiers.modified(),
            "f10" => pressed.modifiers == Modifiers::shift(),
            _ => false,
        };
        if is_menu && self.panel.is_moved_in(window) {
            let at = self.parts.rows().iter().position(|part| *part == on);
            if let Some(at) = at {
                let under = self.panel.under(at);
                self.open_part_menu(on, under, window, cx);
            }
            return at.is_some();
        }
        if pressed.modifiers != Modifiers::control() {
            return false;
        }
        match pressed.key.as_str() {
            "c" => self.copy_look(on, cx),
            "v" => self.put_look(cx),
            _ => return false,
        }
        true
    }

    /// The menu of a part of the list, which is chosen if it was not.
    pub(super) fn open_part_menu(
        &mut self,
        part: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.parts.chosen().contains(&part) {
            self.choose_part(part, How::Alone, cx);
        }
        let (copied, put) = (cx.weak_entity(), cx.weak_entity());
        let [chosen, named, removed] = [(); 3].map(|()| cx.weak_entity());
        let is_zone = self.chosen_zone().is_some();
        let can_choose = self.zone_button(cx).is_some();
        let occurrence = self.parts.said().and_then(|said| said.occurrence);
        let can_place = occurrence.as_ref().is_some_and(|it| it.can_be_placed);
        let [opened, placed] = [(); 2].map(|()| cx.weak_entity());
        let menu = cx.new(|cx| {
            let menu = Menu::new("part-more", "Part", cx)
                .context()
                .entry(
                    "part-look-copy",
                    "Copy the look",
                    Some(Icon::Copy),
                    move |_, cx| {
                        // The view may be closed.
                        let _ = copied.update(cx, |view, cx| view.copy_look(part, cx));
                    },
                )
                .detail("Ctrl C")
                .entry(
                    "part-look-put",
                    "Put the look",
                    Some(Icon::Lucide("clipboard")),
                    move |_, cx| {
                        // The same.
                        let _ = put.update(cx, |view, cx| view.put_look(cx));
                    },
                )
                .detail("Ctrl V");
            // As the buttons under the name of an occurrence.
            let menu = match occurrence.is_some() {
                true => {
                    let open = move |window: &mut Window, cx: &mut App| {
                        let view = opened.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = view.update(cx, |view, cx| view.open_source(window, cx));
                        });
                    };
                    menu.entry("part-open", "Open", Some(Icon::Lucide("box")), open)
                }
                false => menu,
            };
            let menu = match can_place {
                true => {
                    let open = move |_: &mut Window, cx: &mut App| {
                        let _ = placed.update(cx, |view, cx| view.open_placed(cx));
                    };
                    let glyph = Some(Icon::Lucide("component"));
                    menu.entry("part-open-placed", "Open as placed", glyph, open)
                }
                false => menu,
            };
            let menu = match can_choose {
                true => {
                    let what = if is_zone {
                        "Correct the zone"
                    } else {
                        "A zone of it"
                    };
                    let glyph = Some(Icon::Lucide("lasso"));
                    let choose = move |window: &mut Window, cx: &mut App| {
                        let view = chosen.clone();
                        // The menu gives the keyboard back first.
                        window.defer(cx, move |window, cx| {
                            let _ = view.update(cx, |view, cx| view.choose_zone(window, cx));
                        });
                    };
                    menu.entry("part-zone", what, glyph, choose).detail("Z")
                }
                false => menu,
            };
            if !is_zone {
                return menu;
            }
            let rename = move |window: &mut Window, cx: &mut App| {
                let view = named.clone();
                window.defer(cx, move |window, cx| {
                    let _ = view.update(cx, |view, cx| view.name_zone(window, cx));
                });
            };
            menu.entry("part-rename", "Rename", Some(Icon::Edit), rename)
                .detail("F2")
                .danger("part-remove", "Remove", move |_, cx| {
                    let _ = removed.update(cx, |view, cx| view.remove_zone(cx));
                })
        });
        self.open_look_menu(menu, at, window, cx);
    }

    /// The menu of a look of the page of the textures.
    pub(super) fn open_kept_menu(
        &mut self,
        file: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (named, deleted) = (cx.weak_entity(), cx.weak_entity());
        let renamed = file.clone();
        let menu = cx.new(|cx| {
            Menu::new("look-more", "Look", cx)
                .context()
                .entry(
                    "look-rename",
                    "Rename",
                    Some(Icon::Edit),
                    move |window, cx| {
                        let (named, file) = (named.clone(), renamed.clone());
                        // The menu gives the keyboard back first.
                        window.defer(cx, move |_, cx| {
                            // The view may be closed.
                            let _ = named.update(cx, |view, cx| view.name_look(Some(file), cx));
                        });
                    },
                )
                .danger("look-delete", "Delete", move |_, cx| {
                    // The same.
                    let _ = deleted.update(cx, |view, cx| view.delete_look(file.clone(), cx));
                })
        });
        self.open_look_menu(menu, at, window, cx);
    }

    fn open_look_menu(
        &mut self,
        menu: Entity<Menu>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu.update(cx, |menu, cx| menu.open_at(Some(at), window, cx));
        self.looking.menu = Some(menu);
        cx.notify();
    }

    pub(super) fn delete_look(&mut self, file: String, cx: &mut Context<Self>) {
        self.let_go(cx);
        cx.emit(AboutLook::Delete(file));
    }

    /// Asks for the name of a kept look, by its file, or of the one that is to be kept.
    pub(super) fn name_look(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        self.looking.naming = Some(file.map_or(Naming::New, Naming::Of));
        cx.notify();
    }

    /// The top of the page of the textures, and the field that takes its place while a name is
    /// asked: a tile is too narrow for one, and for what is wrong with it.
    pub(super) fn asked_look(&self, head: Div, cx: &mut Context<Self>) -> AskedName {
        let naming = self.looking.naming.clone();
        let of = match &naming {
            Some(Naming::Of(file)) => Some(file.clone()),
            _ => None,
        };
        let proposed: SharedString = match &of {
            Some(file) => {
                let name = self.looking.of_file(file).map(|look| look.name.clone());
                name.unwrap_or_default().into()
            }
            None => self.looking.proposed.clone(),
        };
        let kept = self.looking.kept.clone();
        let (done, named) = (cx.weak_entity(), cx.weak_entity());
        AskedName::new(
            "look-name",
            naming.is_some(),
            move |_, cx| {
                // The view may be closed.
                let _ = done.update(cx, |view, cx| {
                    view.looking.naming = None;
                    cx.notify();
                });
            },
            move |name, _: &App| {
                let same = folded(name);
                let mut others = kept.iter().filter(|look| Some(&look.file) != of.as_ref());
                let other = others.find(|look| folded(&look.name) == same);
                let word = match (&of, other) {
                    (Some(_), _) => "Rename",
                    (None, Some(_)) => "Replace",
                    (None, None) => "Keep",
                };
                let why = match other {
                    _ if name_of(name).is_none() => Some(format!(
                        "A name is one line of {LONGEST_NAME} characters at most."
                    )),
                    Some(other) if of.is_some() => {
                        Some(format!("A look is called {} already.", shown(&other.name)))
                    }
                    _ => None,
                };
                (word.into(), why.map(Into::into))
            },
            move |name, _, cx| {
                // The same.
                let _ = named.update(cx, |view, cx| view.look_named(name, cx));
                Ok(())
            },
        )
        .proposed(proposed)
        .child(head.into_any_element())
    }

    fn look_named(&mut self, name: SharedString, cx: &mut Context<Self>) {
        match self.looking.naming.clone() {
            Some(Naming::Of(file)) => cx.emit(AboutLook::Rename(file, name)),
            Some(Naming::New) => {
                self.looking.proposed = SharedString::default();
                let seen = self.parts.on().and_then(|on| self.seen(on, cx));
                if let Some(seen) = seen {
                    cx.emit(AboutLook::Keep(seen, name));
                }
            }
            None => {}
        }
    }
}
