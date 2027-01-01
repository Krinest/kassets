//! The button of the bar that lists the references of a model, and the line over the bar that says how a
//! picture is placed and whether that is kept. The view asks; the window writes: see [`OnReference`].

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::popover::Toggle;
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Align, AskedName, Button, CutText, Icon, KeyList, ListRow, Listing, Menu, Placement, Popover,
    Rename, Segmented, Slider, Type, fade, icon, look, palette,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::references::{LONGEST_NAME, Placed, Reference, Stood, Way, folded, name_of};

use super::reference::{OnReference, Writing};
use super::{ModelView, moment};
use crate::output::shown;
use crate::window::bar::HEIGHT;
use crate::window::variants::in_order;

/// Another reference of the model has the name that is typed.
pub const SAME: &str = "Another reference of this model has this name.";

/// The width of the list and the most of its height.
const WIDTH: f32 = 310.0;
const MOST: f32 = 320.0;
/// The longest name in the line.
const LONGEST: f32 = 200.0;
/// The width of the control of the opacity.
const SLIDER: f32 = 150.0;
/// The last line of the list, which is no reference.
const CHOOSE: &str = "choose";

const WAYS: [(Way, (&str, &str)); 2] = [
    (Way::Beside, ("beside", "Beside")),
    (Way::Over, ("over", "Over")),
];

pub struct Referring {
    /// Those of the project, with the file of their model, in the order of the list.
    all: Vec<(SharedString, Arc<Reference>)>,
    /// The name is asked.
    pub(super) is_asked: bool,
    /// The name that could not be used: it is not to be typed again.
    proposed: SharedString,
    /// The line, which holds a field and a control.
    line: FocusHandle,
    /// What the line says, still drawn while it goes away.
    said: Option<Said>,
    popover: Entity<Popover>,
    is_open: bool,
    /// What had the keyboard when a key opened the list.
    before: Option<FocusHandle>,
    list: FocusHandle,
    scroll: ScrollHandle,
    rows: Listing<Line>,
    /// The row the keys are on, by its file. None for the last one.
    at: Option<String>,
    /// The file whose name is being typed.
    naming: Option<String>,
    menus: HashMap<String, Entity<Menu>>,
}

/// A row of the list.
#[derive(Clone)]
struct Line {
    /// None for the one that chooses a picture.
    file: Option<String>,
    name: SharedString,
    line: SharedString,
}

/// What the line over the bar says of a picture.
#[derive(Clone)]
struct Said {
    name: SharedString,
    placed: Placed,
    is_kept: bool,
    is_unkept: bool,
    /// Whether something would come back by itself.
    is_changed: bool,
}

impl Referring {
    pub fn new(window: &mut Window, cx: &mut Context<ModelView>) -> Self {
        let (button, rows) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                "references-list",
                move |is_open, toggle, _, cx| {
                    // The view draws it: it is there.
                    let drawn = button.update(cx, |view, _| {
                        view.reference_button(is_open, toggle).into_any_element()
                    });
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |_, cx| {
                    let drawn = rows.update(cx, ModelView::reference_list);
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .align(Align::End)
            .label("References")
        });
        cx.observe_in(&popover, window, |view, _, window, cx| {
            view.reference_list_turned(window, cx);
        })
        .detach();
        Self {
            all: Vec::new(),
            is_asked: false,
            proposed: SharedString::default(),
            line: cx.focus_handle(),
            said: None,
            popover,
            is_open: false,
            before: None,
            list: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            rows: Listing::default(),
            at: None,
            naming: None,
            menus: HashMap::new(),
        }
    }

    /// Whether the keyboard writes in the line: on its slider, the other keys are those of the view.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        // The context of every field of GPUI Kit.
        let is_field = || window.context_stack().iter().any(|it| it.contains("Input"));
        self.line.contains_focused(window, cx) && is_field()
    }

    /// Those of the model of a file.
    fn of<'a>(&'a self, file: &'a str) -> impl Iterator<Item = &'a Arc<Reference>> {
        let all = self.all.iter().filter(move |(model, _)| **model == *file);
        all.map(|(_, reference)| reference)
    }

    fn get(&self, file: &str) -> Option<&Arc<Reference>> {
        let mut all = self.all.iter().map(|(_, reference)| reference);
        all.find(|reference| reference.file == file)
    }

    /// Why a reference of this model cannot have this name, but for the one of the file `but`.
    fn refused(&self, model: &str, name: &str, but: Option<&str>) -> Option<SharedString> {
        if name_of(name).is_none() {
            let most = format!("A name is one line of {LONGEST_NAME} characters at most.");
            return Some(most.into());
        }
        let mut others = self.of(model).filter(|it| Some(&*it.file) != but);
        let is_taken = others.any(|it| folded(&it.name) == folded(name));
        is_taken.then(|| SAME.into())
    }

    /// Another folder is opened.
    pub(super) fn leave(&mut self) {
        self.all.clear();
        self.is_asked = false;
        self.proposed = SharedString::default();
        self.said = None;
        self.naming = None;
        self.menus.clear();
    }
}

/// The name of a file as a name that can be read: `shop_window.jpg` is `shop window`.
pub fn proposed_from(file: &str) -> String {
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    let words = name.split(['_', '-', ' ']).filter(|word| !word.is_empty());
    let words = words.collect::<Vec<_>>().join(" ");
    let words: String = words.chars().take(LONGEST_NAME).collect();
    name_of(&words).unwrap_or_else(|| "Reference".to_owned())
}

/// How the picture is placed, in words.
fn place_of(placed: &Placed) -> String {
    match placed.way {
        Way::Beside => "Beside the view".to_owned(),
        Way::Over => format!("Over the view, {:.0} %", placed.opacity * 100.0),
    }
}

impl ModelView {
    /// These are the references of the project now, each with the file of its model.
    pub fn has_references(
        &mut self,
        mut all: Vec<(SharedString, Arc<Reference>)>,
        cx: &mut Context<Self>,
    ) {
        all.sort_by_cached_key(|(_, it)| (in_order(&it.name), it.file.clone()));
        self.placing.follow(&all);
        let is_there = |file: &String| all.iter().any(|(_, it)| it.file == *file);
        let referring = &mut self.referring;
        referring.menus.retain(|file, _| is_there(file));
        referring.at.take_if(|file| !is_there(file));
        // Its field goes with its row.
        referring.naming.take_if(|file| !is_there(file));
        referring.all = all;
        cx.notify();
    }

    /// The name to ask with, the next time: what was typed was not written.
    pub fn propose_reference(&mut self, name: SharedString) {
        self.referring.proposed = name;
    }

    /// A name for the picture that is on a model, which none of its references has.
    pub fn free_reference_name(&self, file: &str) -> Option<SharedString> {
        let laying = self.placing.on(file)?;
        let first = proposed_from(&laying.name);
        let is_free = |name: &String| self.referring.refused(file, name, None).is_none();
        let numbered = (2..).map(|number| format!("{first} {number}"));
        let mut all = [first.clone()].into_iter().chain(numbered.take(100));
        all.find(is_free).map(Into::into)
    }

    /// Opens the list, by the key or from the line.
    pub(super) fn open_references(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.referring.before = window.focused(cx);
        let popover = self.referring.popover.clone();
        popover.update(cx, |popover, cx| popover.open(window, cx));
    }

    fn close_references(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let popover = self.referring.popover.clone();
        popover.update(cx, |popover, cx| popover.close(window, cx));
    }

    /// The list has just opened, or closed.
    fn reference_list_turned(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.referring.popover.read(cx).is_open();
        if mem::replace(&mut self.referring.is_open, is_open) == is_open {
            return;
        }
        if is_open {
            let on = self.laying().and_then(|laying| laying.kept.as_ref());
            let first = self.shown.as_ref();
            let first = first.and_then(|shown| self.referring.of(&shown.file).next());
            self.referring.at = on.or(first).map(|reference| reference.file.clone());
            self.referring.rows = Listing::default().at_rest();
            window.focus(&self.referring.list, cx);
        } else {
            self.referring.naming = None;
            let button = self.referring.popover.read(cx).trigger_focus();
            let before = self.referring.before.take().filter(|it| *it != button);
            if let Some(before) = before.filter(|_| button.is_focused(window)) {
                window.focus(&before, cx);
            }
        }
        cx.notify();
    }

    /// In the bar.
    pub(super) fn references_in_bar(&self) -> AnyElement {
        let popover = self.referring.popover.clone();
        div().flex_none().child(popover).into_any_element()
    }

    fn reference_button(&self, is_open: bool, toggle: Toggle) -> Button {
        let is_on = self.laying().is_some();
        // The popover gives its trigger a focus that the Tab key passes by.
        let focus = toggle.focus().clone().tab_stop(self.shown.is_some());
        Button::choice("reference", "Reference", is_on)
            .icon_only(true)
            .leading(Icon::Lucide("image"))
            .tooltip("Reference (Shift R)")
            .tooltip_hidden(is_open)
            .expanded(is_open)
            .disabled(self.shown.is_none())
            .track_focus(&focus)
            .on_click(move |_, window, cx| toggle.call(window, cx))
    }

    fn reference_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        let file = file.unwrap_or_default();
        let on = self
            .laying()
            .and_then(|it| Some((it.kept.clone()?, it.clone())));
        let kept = self.referring.of(&file).map(|reference| {
            let on = on.as_ref().filter(|(kept, _)| kept.file == reference.file);
            let line = match on {
                // As it is seen, and not as it is kept.
                Some((_, laying)) if laying.is_unkept() => {
                    format!("{}, not saved", place_of(&laying.placed))
                }
                _ => place_of(&reference.placed),
            };
            Line {
                file: Some(reference.file.clone()),
                name: shown(&reference.name).into(),
                line: line.into(),
            }
        });
        let choose = Line {
            file: None,
            name: "Choose a picture…".into(),
            line: "Or drop one here, or paste it: Ctrl V".into(),
        };
        let lines: Vec<Line> = kept.chain([choose]).collect();
        let files: Vec<Option<String>> = lines.iter().map(|line| line.file.clone()).collect();
        let at = files.iter().position(|file| *file == self.referring.at);
        let lines = lines.into_iter().map(|line| {
            let key = line.file.clone().unwrap_or_else(|| CHOOSE.to_owned());
            (key, line)
        });
        let now = moment(cx).now;
        self.referring.rows.sync(lines, now, cx.reduce_motion());
        let rows = self.referring.rows.rows();
        let rows: Vec<(String, Line, Placement)> = rows
            .map(|row| (row.key.to_owned(), row.value.clone(), row.placement))
            .collect();

        let worn = on.map(|(kept, _)| kept.file.clone());
        let (chosen, renamed) = (files.clone(), files);
        let (choosing, renaming) = (cx.weak_entity(), cx.weak_entity());
        let list = KeyList::new("references", "References", &self.referring.scroll, px(MOST))
            .track_focus(&self.referring.list)
            .chosen(at)
            .on_choose(move |to, _, cx| {
                if let Some(file) = chosen.get(to) {
                    // The view draws it: it is there.
                    let _ = choosing.update(cx, |view, cx| {
                        view.point_at_reference(file.clone(), cx);
                    });
                }
            })
            .on_rename(move |at, window, cx| {
                if let Some(Some(file)) = renamed.get(at) {
                    let _ = renaming.update(cx, |view, cx| view.name_reference(file, window, cx));
                }
            });
        let list = rows.into_iter().fold(list, |list, (key, line, placement)| {
            let is_worn = line.file.is_some() && line.file == worn;
            let row = self.reference_row(&key, line, (is_worn, placement.is_gone()), cx);
            list.item(format!("references-row-{key}"), placement, row)
        });
        div()
            .w(px(WIDTH))
            .on_key_down(cx.listener(Self::reference_list_key))
            .child(list)
            .into_any_element()
    }

    fn reference_row(
        &mut self,
        key: &str,
        line: Line,
        (is_worn, is_gone): (bool, bool),
        cx: &mut Context<Self>,
    ) -> ListRow {
        let row = ListRow::new(format!("references-{key}"), line.name)
            .line(line.line)
            .marked(self.referring.at == line.file && !is_gone)
            .selected(is_worn && !is_gone);
        // It answers no more.
        if is_gone {
            return row;
        }
        let (pointed, entered) = (cx.weak_entity(), line.file.clone());
        let file = line.file.clone();
        let row = row
            .on_enter(move |cx| {
                let file = entered.clone();
                // The view draws it: it is there.
                let _ = pointed.update(cx, |view, cx| view.point_at_reference(file, cx));
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                view.choose_reference(file.as_deref(), window, cx);
            }));
        let Some(file) = line.file else {
            return row;
        };
        let menu = match self.referring.menus.get(&file) {
            Some(menu) => menu.clone(),
            None => {
                let menu = Self::reference_menu(&file, cx);
                self.referring.menus.insert(file.clone(), menu.clone());
                menu
            }
        };
        let why = (!is_worn).then(|| SharedString::from("Only the one that is looked at"));
        menu.update(cx, |menu, cx| {
            menu.set_disabled(&"of-reference-camera".into(), why, cx);
        });
        let (asking, keeping, named) = (cx.weak_entity(), cx.weak_entity(), file.clone());
        let is_named = self.referring.naming.as_ref() == Some(&file);
        let rename = Rename::new(
            is_named,
            move |is_typed, window, cx| {
                let _ = asking.update(cx, |view, cx| match is_typed {
                    // The first of the two clicks has closed the list.
                    true if !view.referring.is_open => {}
                    true => view.name_reference(&file, window, cx),
                    false => {
                        view.referring.naming = None;
                        cx.notify();
                    }
                });
            },
            move |name, _, cx| {
                let done = keeping.update(cx, |view, cx| view.rename_reference(&named, &name, cx));
                done.unwrap_or(Ok(()))
            },
        );
        row.more(menu).rename(rename)
    }

    fn reference_menu(file: &str, cx: &mut Context<Self>) -> Entity<Menu> {
        let (renaming, taking, deleting) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let [renamed, deleted] = [(); 2].map(|()| file.to_owned());
        cx.new(|cx| {
            Menu::new(format!("references-{file}-more"), "Reference", cx)
                .entry(
                    "of-reference-rename",
                    "Rename",
                    Some(Icon::Edit),
                    move |window, cx| {
                        // The window may be closed.
                        let _ = renaming
                            .update(cx, |view, cx| view.name_reference(&renamed, window, cx));
                    },
                )
                .entry(
                    "of-reference-camera",
                    "Take this camera",
                    Some(Icon::Lucide("focus")),
                    move |window, cx| {
                        let _ = taking.update(cx, |view, cx| {
                            let stood = view.pose.stood(moment(cx).now);
                            view.stand_at(stood, cx);
                            view.close_references(window, cx);
                        });
                    },
                )
                .danger("of-reference-delete", "Delete", move |_, cx| {
                    let _ = deleting.update(cx, |view, cx| view.delete_reference(&deleted, cx));
                })
        })
    }

    /// What a line of the list does: a reference is looked at again, or a picture is asked for.
    fn choose_reference(
        &mut self,
        file: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_references(window, cx);
        let Some(model) = self.shown.as_ref().map(|shown| shown.file.clone()) else {
            return;
        };
        match file {
            Some(file) => {
                if let Some(reference) = self.referring.get(file).cloned() {
                    cx.emit(OnReference::Show(model, reference));
                }
            }
            None => cx.emit(OnReference::Choose(model)),
        }
    }

    fn point_at_reference(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        // A name that is typed keeps the keys on its row.
        if self.referring.naming.is_none() && self.referring.at != file {
            self.referring.at = file;
            cx.notify();
        }
    }

    fn reference_list_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Those of a menu, or of a name, are not for the list.
        let is_here = self.referring.list.is_focused(window);
        if !is_here || event.keystroke.modifiers.modified() {
            return;
        }
        let at = self.referring.at.clone();
        match (event.keystroke.key.as_str(), at) {
            ("enter", at) => self.choose_reference(at.as_deref(), window, cx),
            ("delete", Some(file)) => self.delete_reference(&file, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The name of a reference becomes a field, in its row.
    fn name_reference(&mut self, file: &str, window: &mut Window, cx: &mut Context<Self>) {
        // What the field gives the keyboard back to.
        window.focus(&self.referring.list, cx);
        self.referring.at = Some(file.to_owned());
        self.referring.naming = Some(file.to_owned());
        cx.notify();
    }

    /// The name that was typed. Why it cannot be this one, if it cannot.
    fn rename_reference(
        &mut self,
        file: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let model = self.shown.as_ref().map(|shown| shown.file.clone());
        let model = model.unwrap_or_default();
        if let Some(why) = self.referring.refused(&model, name, Some(file)) {
            return Err(why);
        }
        if let Some(reference) = self.referring.get(file).cloned() {
            let name = name.to_owned().into();
            cx.emit(OnReference::Write(Writing::Rename(reference, name)));
        }
        Ok(())
    }

    fn delete_reference(&mut self, file: &str, cx: &mut Context<Self>) {
        let Some(reference) = self.referring.get(file).cloned() else {
            return;
        };
        cx.emit(OnReference::Write(Writing::Delete(reference)));
    }

    /// `Keep` asks for a name; `Save` is for one that has it.
    fn keep_reference(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.shown.as_ref().map(|shown| shown.file.clone()) else {
            return;
        };
        let writing = self.reference_to_save(&file);
        match writing {
            Some(writing) => cx.emit(OnReference::Write(writing)),
            None => self.referring.is_asked = true,
        }
        cx.notify();
    }

    /// What saves the changes of the reference that is on a model. None for a trial.
    pub fn reference_to_save(&self, file: &str) -> Option<Writing> {
        let laying = self.placing.on(file)?;
        let over = laying.kept.clone()?;
        Some(Writing::Save {
            file: file.to_owned().into(),
            stood: laying.stood.unwrap_or(over.stood),
            placed: laying.placed,
            over,
        })
    }

    /// What keeps the picture that is on a model under a name, from this camera.
    pub fn reference_to_keep(
        &self,
        file: &str,
        name: SharedString,
        stood: Stood,
    ) -> Option<Writing> {
        let laying = self.placing.on(file)?;
        Some(Writing::Keep {
            file: file.to_owned().into(),
            name,
            picture: laying.picture.clone(),
            stood,
            placed: laying.placed,
        })
    }

    /// The name of a trial, asked over the line.
    fn reference_name(&self, cx: &mut Context<Self>) -> AskedName {
        let proposed = match self.referring.proposed.is_empty() {
            true => self
                .laying()
                .map(|laying| proposed_from(&laying.name).into())
                .unwrap_or_default(),
            false => self.referring.proposed.clone(),
        };
        let [done, said, named] = [(); 3].map(|()| cx.weak_entity());
        AskedName::new(
            "reference-name",
            self.referring.is_asked,
            move |_, cx| {
                // The view may be closed.
                let _ = done.update(cx, |view, cx| {
                    view.referring.is_asked = false;
                    cx.notify();
                });
            },
            move |name, cx: &App| {
                let why = said.upgrade().and_then(|view| {
                    let view = view.read(cx);
                    let model = view.shown.as_ref()?;
                    view.referring.refused(&model.file, name, None)
                });
                ("Keep".into(), why)
            },
            move |name, _, cx| {
                // The same.
                let _ = named.update(cx, |view, cx| {
                    let file = view.shown.as_ref().map(|shown| shown.file.clone());
                    let stood = view.pose.stood(moment(cx).now);
                    let writing = file.and_then(|file| view.reference_to_keep(&file, name, stood));
                    if let Some(writing) = writing {
                        view.referring.proposed = SharedString::default();
                        cx.emit(OnReference::Write(writing));
                    }
                });
                Ok(())
            },
        )
        .proposed(proposed)
    }

    /// The line over the bar: how the picture is placed, which one it is, and what is not kept of it.
    pub(super) fn reference_line(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = self.laying().map(|laying| Said {
            name: shown(&laying.name).into(),
            placed: laying.placed,
            is_kept: laying.kept.is_some(),
            is_unkept: laying.is_unkept(),
            is_changed: match laying.kept {
                Some(_) => laying.is_unkept(),
                None => laying.is_moved(),
            },
        });
        // A name is asked for a trial that is there.
        self.referring.is_asked &= now.as_ref().is_some_and(|now| !now.is_kept);
        if now.is_some() {
            self.referring.said = now;
        }
        let Some(said) = self.referring.said.clone() else {
            return div().h(px(HEIGHT)).into_any_element();
        };
        let colors = palette(cx);
        let is_over = said.placed.way == Way::Over;
        let over = fade("reference-over-there", is_over, HOVER, window, cx);
        let is_elsewhere = self.is_elsewhere();
        let elsewhere = fade("reference-elsewhere", is_elsewhere, HOVER, window, cx);
        let unkept = fade("reference-unkept", said.is_unkept, HOVER, window, cx);

        let view = cx.weak_entity();
        let way = WAYS.iter().position(|(way, _)| *way == said.placed.way);
        let ways = Segmented::new(
            "reference-way",
            "Where the picture is",
            WAYS.map(|(_, words)| words),
            way.unwrap_or_default(),
        )
        .on_choose(move |at, _, cx| {
            // It is what is drawn: it is there.
            let _ = view.update(cx, |view, cx| view.lay_by(WAYS[at].0, cx));
        });
        let over = (over > 0.0).then(|| self.over_controls(&said, over, cx));
        let camera = (elsewhere > 0.0).then(|| {
            let button = Button::secondary("reference-camera", "Its camera")
                .tooltip("Look from where it was kept")
                .disabled(!is_elsewhere)
                .on_click(cx.listener(|view, _, _, cx| {
                    let stood = view.laying().and_then(|laying| laying.stood);
                    let file = view.shown.as_ref().map(|shown| shown.file.clone());
                    if let Some((stood, file)) = stood.zip(file) {
                        view.look_from(file, stood, cx);
                    }
                }));
            div().flex_none().opacity(elsewhere).child(button)
        });
        let end = match said.is_unkept || unkept > 0.0 {
            true => self.unkept_reference(&said, unkept, cx),
            false => {
                let away = Button::icon("reference-away", Icon::Close, "Put it away")
                    .on_click(cx.listener(|view, _, _, cx| view.leave_reference(cx)));
                div().flex_none().child(away).into_any_element()
            }
        };
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(10.0))
            .gap_y(px(6.0))
            .child(div().flex_none().child(ways))
            .child(self.reference_pill(&said, window, cx))
            .children(over)
            .children(camera)
            .child(div().flex_1())
            .child(end);
        div()
            .id("reference-line")
            .track_focus(&self.referring.line)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .min_h(px(HEIGHT))
            .flex()
            .items_center()
            .px(px(10.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(colors.line)
            .ui_text()
            .text_size(px(12.5))
            // The field of the name has none of its own.
            .text_color(colors.text)
            .child(div().w_full().child(self.reference_name(cx).child(row)))
            .into_any_element()
    }

    /// The picture and its name: it opens the list.
    fn reference_pill(
        &self,
        said: &Said,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_open = self.referring.is_open;
        let lit = fade("reference-lit", is_open, HOVER, window, cx);
        let (colors, sizes) = (palette(cx), look().sizes);
        div()
            .id("reference-pill")
            .role(Role::Button)
            .aria_label(format!("Reference: {}", said.name))
            .aria_expanded(is_open)
            .max_w(px(LONGEST))
            .h(sizes.pill)
            .px(sizes.pill_padding)
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(radius::PILL)
            .border_1()
            .border_color(mix(colors.field_line, colors.focus_line, lit))
            .bg(colors.field)
            .text_size(px(11.5))
            .cursor_pointer()
            .child(
                div()
                    .min_w_0()
                    .child(CutText::new("reference-pill-name", said.name.clone())),
            )
            .child(icon(Icon::Chevron).size(px(10.0)).text_color(colors.mute))
            .on_click(cx.listener(|view, _, window, cx| view.open_references(window, cx)))
            .test_support()
            .into_any_element()
    }

    /// What is only of use to a picture that is over the model.
    fn over_controls(&self, said: &Said, there: f32, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let hundredths = f64::from((said.placed.opacity * 100.0).round());
        let opacity = Slider::new("reference-opacity", "Opacity", hundredths, 0.0..=100.0)
            .written(
                |value| format!("{value:.0} %"),
                |text| text.trim().trim_end_matches('%').trim().parse().ok(),
            )
            .on_change(move |change, _, cx| {
                let opacity = (change.value() / 100.0) as f32;
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| view.see_through(opacity, cx));
            });
        let what = "Move it, or make it larger (hold R)";
        let hold = Button::icon("reference-move", Icon::Lucide("move"), what)
            .chosen(self.holds_reference())
            .on_click(cx.listener(|view, _, window, cx| view.turn_hold(window, cx)));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .opacity(there)
            .child(div().text_color(palette(cx).mute).child("Opacity"))
            .child(div().w(px(SLIDER)).child(opacity))
            .child(hold)
            .into_any_element()
    }

    /// That what is seen is not on the disk, and what to do about it.
    fn unkept_reference(&self, said: &Said, there: f32, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        let (words, does, back) = match said.is_kept {
            true => ("Not saved", "Save", "As kept"),
            false => ("Not kept", "Keep", "As it came"),
        };
        let dot = div().size(px(6.0)).rounded_full().bg(colors.text);
        let status = div()
            .id("reference-unsaved")
            .role(Role::Status)
            .aria_label(words)
            .flex()
            .items_center()
            .gap(px(7.0))
            .whitespace_nowrap()
            .child(dot)
            .child(words)
            .test_support();
        let back = said.is_changed.then(|| {
            Button::icon("reference-as-kept", Icon::Lucide("rotate-ccw"), back)
                .on_click(cx.listener(|view, _, _, cx| view.lay_as_kept(cx)))
        });
        // One that is kept goes back to what it was, and is then put away.
        let leave = (!said.is_kept).then(|| {
            Button::secondary("reference-leave", "Leave")
                .on_click(cx.listener(|view, _, _, cx| view.leave_reference(cx)))
        });
        let keep = Button::primary("reference-keep", does)
            .disabled(!said.is_unkept)
            .on_click(cx.listener(|view, _, _, cx| view.keep_reference(cx)));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .opacity(there)
            .child(status)
            .children(back)
            .children(leave)
            .child(keep)
            .into_any_element()
    }
}
