//! The eye level under a name: the button that says which view is worn and lists the others, and what
//! keeps the numbers of its row. The view asks; the window writes.
//!
//! What is worn is not remembered: it is the view whose numbers, and whose side, are those of the eyes.
//! So a file that something else changes or takes away only leaves numbers without a name.

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::popover::Toggle;
use gpui_design_system::{
    Align, AskedName, Button, Icon, KeyList, ListRow, Listing, Menu, Placement, Popover, Rename,
    SplitButton, changing, enter, fade, icon, palette,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, Keystroke, ParentElement, ScrollHandle, SharedString, Styled,
    Window, div, px,
};
use kassets_core::eyes::side;
use kassets_core::variants::folded;
use kassets_core::views::{LONGEST_NAME, View as Kept, name_of, taken};
use kassets_render::EyeLevel;

use super::ModelView;
use crate::output::shown;
use crate::window::controls::EYE_CONTROL;
use crate::window::pose::Act;
use crate::window::variants::in_order;

/// The width of the list, which has room for `three-quarters` after the numbers, and the most of its
/// height.
const WIDTH: f32 = 310.0;
const MOST: f32 = 320.0;

/// Another view of the project has the name that is typed.
pub const SAME: &str = "Another view has this name.";

/// Something has to be written among the views of the project.
#[derive(Clone)]
pub enum OnView {
    Keep {
        name: SharedString,
        eyes: EyeLevel,
        direction: f32,
        /// It is in the light of the inside.
        is_inside: bool,
        /// The one that these numbers are given to, as `Replace` says. None for a new one.
        over: Option<Arc<Kept>>,
    },
    Rename(Arc<Kept>, SharedString),
    Delete(Arc<Kept>),
}

impl EventEmitter<OnView> for ModelView {}

pub struct Eyeing {
    /// Those of the project, in the order of the list. None until they are read.
    views: Option<Vec<Arc<Kept>>>,
    /// The file of the one that was worn last: its name is proposed, and two views may have the same
    /// numbers.
    last: Option<String>,
    is_asked: bool,
    /// The name that could not be used: it is not to be typed again.
    proposed: SharedString,
    /// A name was given: the button that asked for it goes away.
    is_named: bool,
    keep: FocusHandle,
    popover: Entity<Popover>,
    is_open: bool,
    /// What had the keyboard when a key opened the list.
    before: Option<FocusHandle>,
    list: FocusHandle,
    scroll: ScrollHandle,
    rows: Listing<Line>,
    /// The row the keys are on, by its file. None for the usual numbers.
    at: Option<String>,
    /// The file whose name is being typed.
    naming: Option<String>,
    menus: HashMap<String, Entity<Menu>>,
}

/// A row of the list.
#[derive(Clone)]
struct Line {
    /// None for the usual numbers.
    file: Option<String>,
    name: SharedString,
    eyes: EyeLevel,
    /// None for the usual numbers: they are looked at from the side that is seen.
    direction: Option<f32>,
}

impl Eyeing {
    pub fn new(window: &mut Window, cx: &mut Context<ModelView>) -> Self {
        let (button, rows) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                "eye-views",
                move |is_open, toggle, window, cx| {
                    // The view draws it: it is there.
                    let drawn =
                        button.update(cx, |view, cx| view.eye_button(is_open, toggle, window, cx));
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |_, cx| {
                    let drawn = rows.update(cx, ModelView::eye_list);
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .align(Align::Start)
            .label("Views")
        });
        cx.observe_in(&popover, window, |view, _, window, cx| {
            view.eye_list_turned(window, cx);
        })
        .detach();
        Self {
            views: None,
            last: None,
            is_asked: false,
            proposed: SharedString::default(),
            is_named: false,
            keep: cx.focus_handle(),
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

    fn all(&self) -> &[Arc<Kept>] {
        self.views.as_deref().unwrap_or_default()
    }

    fn get(&self, file: Option<&str>) -> Option<&Arc<Kept>> {
        self.all().iter().find(|view| Some(&*view.file) == file)
    }

    /// Why a view cannot have this name, whatever the others are called.
    fn refused(name: &str) -> Option<SharedString> {
        if name_of(name).is_none() {
            let most = format!("A name is one line of {LONGEST_NAME} characters at most.");
            return Some(most.into());
        }
        taken(name).map(|_| "Kassets has a view of this name: take another one.".into())
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        self.views = None;
        self.last = None;
        self.is_asked = false;
        self.proposed = SharedString::default();
        self.naming = None;
        self.menus.clear();
    }
}

/// `1.20 m · 1.40 m · 50°`
fn numbers(eyes: &EyeLevel) -> String {
    let EyeLevel {
        height,
        distance,
        field_of_view,
    } = eyes;
    format!("{height:.2} m · {distance:.2} m · {field_of_view:.0}°")
}

/// The numbers of a row of the list, then its side: `1.20 m · 1.40 m · 50° · back`
fn numbers_and_side(line: &Line) -> String {
    let numbers = numbers(&line.eyes);
    let Some(yaw) = line.direction else {
        return numbers;
    };
    let side = side(yaw).map_or_else(|| format!("{yaw:.0}°"), str::to_owned);
    format!("{numbers} · {side}")
}

/// The name of a view as the button has room for it.
fn short(name: &str, letters: usize) -> String {
    if name.chars().count() <= letters {
        return name.to_owned();
    }
    let start: String = name.chars().take(letters - 1).collect();
    format!("{}…", start.trim_end())
}

impl ModelView {
    /// These are the views of the project now.
    pub fn has_views(&mut self, mut views: Vec<Arc<Kept>>, cx: &mut Context<Self>) {
        views.sort_by_cached_key(|view| (in_order(&view.name), view.file.clone()));
        let eyeing = &mut self.eyeing;
        let is_there = |file: &String| views.iter().any(|view| view.file == *file);
        eyeing.menus.retain(|file, _| is_there(file));
        eyeing.at.take_if(|file| !is_there(file));
        // Its field goes with its row.
        eyeing.naming.take_if(|file| !is_there(file));
        eyeing.views = Some(views);
        cx.notify();
    }

    pub fn views(&self) -> &[Arc<Kept>] {
        self.eyeing.all()
    }

    /// The one that was kept is the one that is worn, among those of the same numbers.
    pub fn view_was_kept(&mut self, view: &Kept) {
        self.eyeing.last = Some(view.file.clone());
        self.eyeing.proposed = SharedString::default();
    }

    /// The name to ask with, the next time: what was typed was not written.
    pub fn propose_view(&mut self, name: SharedString) {
        self.eyeing.proposed = name;
    }

    fn worn_view(&self) -> Option<&Arc<Kept>> {
        let is_worn =
            |view: &&Arc<Kept>| (self.pose).looks_from(&view.eyes, view.direction, view.is_inside);
        let last = self.eyeing.get(self.eyeing.last.as_deref());
        let mut all = self.eyeing.all().iter();
        last.filter(is_worn).or_else(|| all.find(is_worn))
    }

    /// Looks from a view, or with the usual numbers from the side that is seen.
    fn wear_view(&mut self, file: Option<&str>, cx: &mut Context<Self>) {
        let act = match file {
            Some(_) => match self.eyeing.get(file) {
                Some(view) => Act::From(view.eyes, view.direction, view.is_inside),
                None => return,
            },
            None => {
                if !self.pose.is_at_eye_level() {
                    self.act(Act::EyeLevel, cx);
                }
                Act::From(EyeLevel::default(), self.pose.side(), self.pose.is_inside())
            }
        };
        self.eyeing.last = file.map(str::to_owned);
        self.act(act, cx);
    }

    /// Whether it was the key that lists the views.
    pub(super) fn eyes_key(
        &mut self,
        pressed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let held = pressed.modifiers;
        let is_shift = held.shift && !(held.control || held.alt || held.platform);
        if pressed.key != "e" || !is_shift {
            return false;
        }
        if !self.eyeing.all().is_empty() {
            self.eyeing.before = window.focused(cx);
            let popover = self.eyeing.popover.clone();
            popover.update(cx, |popover, cx| popover.open(window, cx));
        }
        true
    }

    fn close_eye_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let popover = self.eyeing.popover.clone();
        popover.update(cx, |popover, cx| popover.close(window, cx));
    }

    /// The list has just opened, or closed.
    fn eye_list_turned(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.eyeing.popover.read(cx).is_open();
        if mem::replace(&mut self.eyeing.is_open, is_open) == is_open {
            return;
        }
        if is_open {
            self.eyeing.at = self.worn_view().map(|view| view.file.clone());
            self.eyeing.rows = Listing::default().at_rest();
            window.focus(&self.eyeing.list, cx);
        } else {
            self.eyeing.naming = None;
            let arrow = self.eyeing.popover.read(cx).trigger_focus();
            let before = self.eyeing.before.take().filter(|it| *it != arrow);
            // The arrow is not there any more once the last view is deleted.
            let is_gone = self.eyeing.all().is_empty();
            let back = before.or_else(|| is_gone.then(|| self.focus.clone()));
            if let Some(back) = back.filter(|_| arrow.is_focused(window)) {
                window.focus(&back, cx);
            }
        }
        cx.notify();
    }

    /// In the bar: the eye level, under the name of the view that is worn, then an arrow that lists
    /// the views once there are some.
    pub(super) fn eyes_in_bar(&self) -> AnyElement {
        let popover = self.eyeing.popover.clone();
        div().flex_none().child(popover).into_any_element()
    }

    fn eye_button(
        &mut self,
        is_open: bool,
        toggle: Toggle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_model = self.shown.is_some();
        let has_views = has_model && !self.eyeing.all().is_empty();
        if is_open && !has_views {
            let toggle = toggle.clone();
            window.defer(cx, move |window, cx| toggle.call(window, cx));
        }
        let is_on = has_model && self.pose.is_at_eye_level();
        let folded = self.folded();
        let is_small = folded.has_no_name();
        let (name, tooltip) = match self.worn_view().filter(|_| has_model) {
            Some(view) => {
                let name = shown(&view.name);
                let tooltip = format!("{name}: {} (E)", numbers(&view.eyes));
                (short(&name, folded.letters()), tooltip)
            }
            None => (EYE_CONTROL.name.to_owned(), EYE_CONTROL.tooltip()),
        };
        let view = cx.weak_entity();
        let button = changing("eye-name", name, move |name| {
            let button = Button::choice("eye-level", name, is_on)
                .tooltip(tooltip)
                .disabled(!has_model)
                .on_click(move |_, _, cx| {
                    // The view draws it: it is there.
                    let _ = view.update(cx, |view, cx| view.act(Act::EyeLevel, cx));
                });
            let button = match is_small {
                true => button.icon_only(true).leading(Icon::Lucide("eye")),
                false => button,
            };
            match has_views {
                true => SplitButton::new(button, "Kept views (Shift E)", is_open, toggle)
                    .into_any_element(),
                false => button.into_any_element(),
            }
        });
        match has_views {
            true => enter("eye-views-there", 0, button).into_any_element(),
            false => button.into_any_element(),
        }
    }

    fn eye_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let usual = Line {
            file: None,
            name: EYE_CONTROL.name.into(),
            eyes: EyeLevel::default(),
            direction: None,
        };
        let kept = self.eyeing.all().iter().map(|view| Line {
            file: Some(view.file.clone()),
            name: shown(&view.name).into(),
            eyes: view.eyes,
            direction: Some(view.direction),
        });
        let lines: Vec<Line> = [usual].into_iter().chain(kept).collect();
        let files: Vec<Option<String>> = lines.iter().map(|line| line.file.clone()).collect();
        let at = files.iter().position(|file| *file == self.eyeing.at);
        let lines = lines.into_iter().map(|line| {
            let key = line.file.clone().unwrap_or_else(|| "usual".to_owned());
            (key, line)
        });
        let now = cx.background_executor().now();
        self.eyeing.rows.sync(lines, now, cx.reduce_motion());
        let rows = self.eyeing.rows.rows();
        let rows: Vec<(String, Line, Placement)> = rows
            .map(|row| (row.key.to_owned(), row.value.clone(), row.placement))
            .collect();

        let (chosen, renamed) = (files.clone(), files);
        let (choosing, renaming) = (cx.weak_entity(), cx.weak_entity());
        let list = KeyList::new("eyes", "Views", &self.eyeing.scroll, px(MOST))
            .track_focus(&self.eyeing.list)
            .chosen(at)
            .on_choose(move |to, _, cx| {
                if let Some(file) = chosen.get(to) {
                    // The view draws it: it is there.
                    let _ = choosing.update(cx, |view, cx| view.point_at_view(file.clone(), cx));
                }
            })
            .on_rename(move |at, window, cx| {
                if let Some(Some(file)) = renamed.get(at) {
                    let _ = renaming.update(cx, |view, cx| view.name_view(file, window, cx));
                }
            });
        let list = rows.into_iter().fold(list, |list, (key, line, placement)| {
            let row = self.eye_row(&key, line, placement.is_gone(), cx);
            list.item(format!("eyes-row-{key}"), placement, row)
        });
        div()
            .w(px(WIDTH))
            .on_key_down(cx.listener(Self::eye_list_key))
            .child(list)
            .into_any_element()
    }

    fn eye_row(&mut self, key: &str, line: Line, is_gone: bool, cx: &mut Context<Self>) -> ListRow {
        let worn = self.worn_view().map(|view| view.file.clone());
        let is_worn = match &line.file {
            Some(file) => worn.as_ref() == Some(file),
            None => {
                let usual = EyeLevel::default();
                worn.is_none() && self.pose.is_at_eye_level() && self.pose.eyes() == usual
            }
        };
        let numbers = numbers_and_side(&line);
        let row = ListRow::new(format!("eyes-{key}"), line.name)
            .line(numbers)
            .marked(self.eyeing.at == line.file && !is_gone)
            .selected(is_worn && !is_gone);
        let row = match is_worn {
            true => row.leading(
                icon(Icon::Check)
                    .size(px(14.0))
                    .text_color(palette(cx).text),
            ),
            false => row,
        };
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
                let _ = pointed.update(cx, |view, cx| view.point_at_view(file, cx));
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                view.wear_view(file.as_deref(), cx);
                view.close_eye_list(window, cx);
            }));
        let Some(file) = line.file else {
            return row;
        };
        let menu = match self.eyeing.menus.get(&file) {
            Some(menu) => menu.clone(),
            None => {
                let menu = Self::eye_menu(&file, cx);
                self.eyeing.menus.insert(file.clone(), menu.clone());
                menu
            }
        };
        let (asking, keeping, named) = (cx.weak_entity(), cx.weak_entity(), file.clone());
        let is_named = self.eyeing.naming.as_ref() == Some(&file);
        let rename = Rename::new(
            is_named,
            move |is_typed, window, cx| {
                let _ = asking.update(cx, |view, cx| match is_typed {
                    // The first of the two clicks has closed the list.
                    true if !view.eyeing.is_open => {}
                    true => view.name_view(&file, window, cx),
                    false => {
                        view.eyeing.naming = None;
                        cx.notify();
                    }
                });
            },
            move |name, _, cx| {
                let done = keeping.update(cx, |view, cx| view.rename_view(&named, &name, cx));
                done.unwrap_or(Ok(()))
            },
        );
        row.more(menu).rename(rename)
    }

    fn eye_menu(file: &str, cx: &mut Context<Self>) -> Entity<Menu> {
        let (renaming, deleting) = (cx.weak_entity(), cx.weak_entity());
        let [renamed, deleted] = [(); 2].map(|()| file.to_owned());
        cx.new(|cx| {
            Menu::new(format!("eyes-{file}-more"), "View", cx)
                .entry(
                    "of-view-rename",
                    "Rename",
                    Some(Icon::Edit),
                    move |window, cx| {
                        // The window may be closed.
                        let _ =
                            renaming.update(cx, |view, cx| view.name_view(&renamed, window, cx));
                    },
                )
                .danger("of-view-delete", "Delete", move |_, cx| {
                    let _ = deleting.update(cx, |view, cx| view.delete_view(&deleted, cx));
                })
        })
    }

    fn point_at_view(&mut self, file: Option<String>, cx: &mut Context<Self>) {
        // A name that is typed keeps the keys on its row.
        if self.eyeing.naming.is_none() && self.eyeing.at != file {
            self.eyeing.at = file;
            cx.notify();
        }
    }

    fn eye_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Those of a menu, or of a name, are not for the list.
        let is_here = self.eyeing.list.is_focused(window);
        if !is_here || event.keystroke.modifiers.modified() {
            return;
        }
        let at = self.eyeing.at.clone();
        match (event.keystroke.key.as_str(), at) {
            ("enter", at) => {
                self.wear_view(at.as_deref(), cx);
                self.close_eye_list(window, cx);
            }
            ("delete", Some(file)) => self.delete_view(&file, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The name of a view becomes a field, in its row.
    fn name_view(&mut self, file: &str, window: &mut Window, cx: &mut Context<Self>) {
        // What the field gives the keyboard back to.
        window.focus(&self.eyeing.list, cx);
        self.eyeing.at = Some(file.to_owned());
        self.eyeing.naming = Some(file.to_owned());
        cx.notify();
    }

    /// The name that was typed. Why it cannot be this one, if it cannot.
    fn rename_view(
        &mut self,
        file: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        if let Some(why) = Eyeing::refused(name) {
            return Err(why);
        }
        let mut others = self.eyeing.all().iter().filter(|view| view.file != file);
        if others.any(|view| folded(&view.name) == folded(name)) {
            return Err(SAME.into());
        }
        if let Some(view) = self.eyeing.get(Some(file)) {
            cx.emit(OnView::Rename(view.clone(), name.to_owned().into()));
        }
        Ok(())
    }

    fn delete_view(&mut self, file: &str, cx: &mut Context<Self>) {
        let Some(view) = self.eyeing.get(Some(file)).cloned() else {
            return;
        };
        // The keys go to the next one, or to the one before the last.
        let all = self.eyeing.all();
        let at = all.iter().position(|it| it.file == view.file).unwrap_or(0);
        let next = all.get(at + 1).or_else(|| all.get(at.checked_sub(1)?));
        self.eyeing.at = next.map(|view| view.file.clone());
        cx.emit(OnView::Delete(view));
        cx.notify();
    }

    /// At the end of the numbers, once they are not those of a view.
    pub(super) fn eye_keep(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let worn = self.worn_view().map(|view| view.file.clone());
        let is_looked = self.shown.is_some() && self.pose.is_at_eye_level();
        let is_there = is_looked && self.eyeing.views.is_some() && worn.is_none();
        if worn.is_some() {
            self.eyeing.last = worn;
        }
        // The name was for the numbers that are not there any more.
        self.eyeing.is_asked &= is_looked;
        let shown = fade("eye-keep-there", is_there, HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        let button = Button::secondary("eye-keep", "Keep")
            .tooltip("Keep this eye level under a name")
            .track_focus(&self.eyeing.keep.clone().tab_stop(is_there))
            .disabled(!is_there)
            .on_click(cx.listener(|view, _, _, cx| {
                view.eyeing.is_asked = true;
                cx.notify();
            }));
        let button = div()
            .flex_none()
            .opacity(shown)
            // The keyboard stays where it was, and the name gives it back there.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(button);
        Some(button.into_any_element())
    }

    /// The field of the name, over the numbers it is for.
    pub(super) fn eye_name(&self, cx: &mut Context<Self>) -> AskedName {
        let names: Vec<String> = (self.eyeing.all().iter())
            .map(|view| folded(&view.name))
            .collect();
        let last = self.eyeing.get(self.eyeing.last.as_deref());
        let proposed = match self.eyeing.proposed.is_empty() {
            true => last
                .map(|view| view.name.clone().into())
                .unwrap_or_default(),
            false => self.eyeing.proposed.clone(),
        };
        let (done, named) = (cx.weak_entity(), cx.weak_entity());
        AskedName::new(
            "eye-name",
            self.eyeing.is_asked,
            move |window, cx| {
                // The view may be closed.
                let _ = done.update(cx, |view, cx| {
                    view.eyeing.is_asked = false;
                    let is_named = mem::take(&mut view.eyeing.is_named);
                    if is_named && view.eyeing.keep.is_focused(window) {
                        window.focus(&view.focus, cx);
                    }
                    cx.notify();
                });
            },
            move |name, _: &App| {
                let same = names.iter().filter(|it| **it == folded(name)).count();
                let word = if same > 0 { "Replace" } else { "Keep" };
                let several = || (same > 1).then(|| "Several views have this name.".into());
                (word.into(), Eyeing::refused(name).or_else(several))
            },
            move |name, _, cx| {
                // The same.
                let _ = named.update(cx, |view, cx| {
                    view.eyeing.is_named = true;
                    let mut all = view.eyeing.all().iter();
                    let over = all.find(|it| folded(&it.name) == folded(&name)).cloned();
                    let (eyes, direction) = (view.pose.eyes(), view.pose.side());
                    let is_inside = view.pose.is_inside();
                    cx.emit(OnView::Keep {
                        name,
                        eyes,
                        direction,
                        is_inside,
                        over,
                    });
                });
                Ok(())
            },
        )
        .proposed(proposed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_is_cut_between_letters() {
        assert_eq!(short("Across the table", 18), "Across the table");
        assert_eq!(short("Écrit à la fenêtre d'été", 18), "Écrit à la fenêtr…");
        assert_eq!(short("From the last bed there", 18), "From the last bed…");
    }
}
