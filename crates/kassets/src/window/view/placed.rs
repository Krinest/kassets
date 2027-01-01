//! The settings of the occurrences that are chosen, as they were placed. Those of one alone have the
//! controls of a script, after its variant: what they say is tried on that piece, in its place. It is kept
//! beside its place, in the text of the places given by hand, or by the line to write in the script of the
//! assembly, which is given. Those of several are read, not changed.
//! Their script is opened with these values by `Open as placed`, tried as a hand would.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{
    Button, Icon, Menu, Select, SelectOption, Toast, Tooltip, Type, changed, fade, hoverable, icon,
    look, palette, presence, space, toast,
};
use gpui_kit::{
    AnyElement, App, AppContext, ClipboardItem, Context, Div, ElementId, Entity, EventEmitter,
    FocusHandle, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::changes::{Given, TriedVariant};
use kassets_core::declared::Setting;
use kassets_core::made_of::{MadeWith, ValueFrom};
use kassets_core::solids::grouped;
use kassets_core::typed::shown as as_shown;
use kassets_core::unsaved::number_of;
use kassets_script::RanScript;

use super::ModelView;
use super::by_hand::KeptOn;
use super::changing::{colour_of, ink};
use super::sections::{self, Drawn, Section};
use super::setting::{self, IDLE, LABEL, SIDE, Whose, menu_width};
use crate::output::shown;
use crate::tried::{call_of, name_on};
use crate::window::parts::{Placed, PlacedValue, last_step};
use crate::window::settings::{LINE as CONTROL, ends, said, title, value};
use crate::window::variants::{Named, in_order};

/// The height of the line of a setting.
const LINE: f32 = 24.0;

/// The script of an occurrence is asked for, in its own tab, with the values it was placed with.
pub struct OpenPlaced {
    pub script: PathBuf,
    /// The variant it was given, by the name of its file: it is worn.
    pub variant: Option<SharedString>,
    /// Each setting of the script, with the value to try. None leaves it to what is worn.
    pub values: Vec<(String, Option<Given>)>,
    /// What the occurrence is called.
    pub name: SharedString,
}

impl EventEmitter<OpenPlaced> for ModelView {}

/// The key of the menu of the settings of a piece.
const MENU: &str = "placed-menu";

/// What the ids of the line of the variant have after `placed-`. No setting has a `-` in its name.
const VARIANT: &str = "piece-variant";

/// The variants of each model, by its real path.
type AllVariants = HashMap<PathBuf, Vec<Named>>;

/// What is said with a line to write that has no name.
const UNNAMED: &str = "Put the name that the script gives the model before it";

/// What the settings of a piece are drawn with.
pub struct OfPiece {
    /// Around the controls.
    focus: FocusHandle,
    menu: Entity<Menu>,
    /// Of the lists of words, by the names of their settings.
    lists: HashMap<String, FocusHandle>,
    /// That of the variants.
    variant: FocusHandle,
    /// Those of all the models of the folder, by their names: a piece is of another one than the model that is
    /// shown.
    all: AllVariants,
    /// How many settings are tried, and the line to write: said while they go away.
    count: usize,
    line: Option<ToWrite>,
    /// What the scripts call the models on the lines of their `:make`, by the number of the text that ran and
    /// the line: the text is read once.
    names: RefCell<HashMap<(String, u32), Option<String>>>,
}

/// What the script of an assembly needs for what is tried on a piece to stay.
struct ToWrite {
    /// `lamp:make({ high = 4 })`.
    call: SharedString,
    /// Where `:make` is called for it: the name of the script, and the line.
    place: Option<(SharedString, u32)>,
    /// `call` begins with what the script calls the model.
    is_named: bool,
    /// It is of what is tried now, and not of the value before.
    is_now: bool,
}

impl OfPiece {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        let view = cx.weak_entity();
        let menu = cx.new(|cx| {
            Menu::new(MENU, "More for the settings", cx).entry(
                "placed-as-placed",
                "As placed",
                Some(Icon::Lucide("rotate-ccw")),
                move |_, cx| {
                    // The view may be closed.
                    let _ = view.update(cx, |view, cx| {
                        let placed = view.panel.said().placed;
                        if let Some((key, _)) = placed.and_then(|placed| placed.piece.clone()) {
                            view.as_placed(&key, cx);
                        }
                    });
                },
            )
        });
        Self {
            focus: cx.focus_handle(),
            menu,
            lists: HashMap::new(),
            variant: cx.focus_handle().tab_stop(true),
            all: AllVariants::default(),
            count: 0,
            line: None,
            names: RefCell::default(),
        }
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }
}

impl ModelView {
    /// These are the variants of the models of the folder now.
    pub fn knows_variants(&mut self, mut all: AllVariants, cx: &mut Context<Self>) {
        for of_model in all.values_mut() {
            of_model.sort_by_cached_key(|it| (in_order(&it.name), it.file.clone()));
        }
        self.deciding.piece.all = all;
        cx.notify();
    }

    /// `Settings`, for the occurrences that are chosen. None when there is nothing to choose: neither a
    /// setting nor a variant.
    pub(super) fn placed_section(
        &mut self,
        placed: &Placed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let piece = placed.piece.as_ref();
        let piece = piece.and_then(|(key, now)| Some((key, now, self.given_to(key)?)));
        match piece {
            Some((key, now, given)) => self.piece_section(placed, (key, now, &given), window, cx),
            None if placed.settings.is_empty() => None,
            None => Some(self.read_only_section(placed, window, cx)),
        }
    }

    /// What a piece is made with when none of its settings is tried: what the assembly gave it, over what
    /// the variant that is tried says.
    pub(super) fn given_to(&self, key: &str) -> Option<MadeWith> {
        let tried = &self.shown.as_ref()?.settings.tried;
        if let Some(Ok(again)) = tried.get(key) {
            return Some(again.under.clone());
        }
        let tree = self.parts.tree();
        tree.made_with(tree.piece(key)?)
            .map(|with| MadeWith::clone(with))
    }

    /// The variant that the assembly gave a piece, whatever is tried on it.
    fn variant_given_to(&self, key: &str) -> Option<SharedString> {
        let tried = &self.shown.as_ref()?.settings.tried;
        if let Some(Ok(again)) = tried.get(key) {
            return again.given_variant.clone().map(SharedString::from);
        }
        let tree = self.parts.tree();
        tree.source_of(tree.piece(key)?)?.variant.clone()
    }

    /// What can be tried on a piece in place of `given`, the variant that the assembly gave it: that one
    /// first, then none, then the others by their names. Empty when its model has no variant.
    fn variants_for(
        &self,
        placed: &Placed,
        (tried, given): (&TriedVariant, Option<&SharedString>),
    ) -> Vec<(TriedVariant, SharedString)> {
        let model = placed.model.as_ref().zip(self.folder.as_ref());
        let model = model.map(|(model, folder)| folder.root().join(model));
        let all = model.and_then(|model| self.deciding.piece.all.get(&model));
        let all = all.map(Vec::as_slice).unwrap_or_default();
        let is_as_placed = *tried == TriedVariant::AsPlaced;
        if all.is_empty() && given.is_none() && is_as_placed {
            return Vec::new();
        }
        let find = |file: &str| all.iter().find(|it| it.file == file);
        let as_placed = match given {
            Some(file) => {
                let name = find(file).map_or(file, |it| &it.name);
                format!("As placed: {}", shown(name))
            }
            None => "As placed".to_owned(),
        };
        let mut offered = vec![(TriedVariant::AsPlaced, as_placed.into())];
        if given.is_some() || *tried == TriedVariant::Without {
            offered.push((TriedVariant::Without, "No variant".into()));
        }
        let others = all.iter().filter(|it| Some(&it.file) != given);
        offered.extend(others.map(|it| {
            let variant = TriedVariant::Named(it.file.to_string());
            (variant, shown(&it.name).into())
        }));
        if let TriedVariant::Named(file) = tried
            && find(file).is_none()
        {
            // The run says it: the variants may not be listed yet.
            let is_gone = placed.piece.as_ref().is_some_and(|(key, _)| {
                let shown = self.shown.as_ref();
                let came = shown.and_then(|shown| shown.settings.tried.get(&**key));
                came.is_some_and(|came| came.as_ref().is_ok_and(|again| again.unworn.is_some()))
            });
            let name = match is_gone {
                true => format!("{}, unavailable", shown(file)),
                false => shown(file),
            };
            offered.push((tried.clone(), name.into()));
        }
        offered
    }

    /// Another variant is tried on a piece, in its place. The model follows.
    fn wear_on_piece(&mut self, key: &str, variant: TriedVariant, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        self.stop_motion(cx);
        if !self.has_room_on(key, true, cx) {
            return;
        }
        self.trials.wear_placed(key, variant);
        // The outline of a part would hide what it changes.
        self.changing.is_judged = true;
        cx.notify();
    }

    /// A setting of a piece is not tried any more: what it is then is not known before the model is there.
    fn leave_setting(&mut self, key: &str, name: &str, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        self.stop_motion(cx);
        self.trials.forget_placed(key, name);
        // The outline of a part would hide what it changes.
        self.changing.is_judged = true;
        cx.notify();
    }

    /// Nothing is tried any more on a piece, there or not.
    pub fn as_placed(&mut self, key: &str, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        self.stop_motion(cx);
        self.trials.as_placed(key);
        cx.notify();
    }

    /// Those of one piece: its variant, a control for each setting, then what keeps what is tried beside its
    /// place, and the line that the script of the assembly needs.
    fn piece_section(
        &mut self,
        placed: &Placed,
        (key, now, given): (&SharedString, &MadeWith, &MadeWith),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let tried = self.trials.placed_on(key);
        let variant = self.variant_given_to(key);
        let variants = self.variants_for(placed, (&tried.variant, variant.as_ref()));
        let section = match given.settings.is_empty() {
            true if variants.is_empty() => return None,
            true => Section::PlacedVariant,
            false => Section::Placed,
        };
        let is_open = self.sections.is_open(section, false);
        if !is_open && self.deciding.piece.has_keys(window, cx) {
            self.panel.focus(window, cx);
        }
        let count = tried.len();
        if count > 0 {
            self.deciding.piece.count = count;
        }
        let there = fade("placed-changed-there", count > 0, HOVER, window, cx);
        let kept = self.kept_on(key);
        let words = SharedString::from(match (count, &kept) {
            (0, None) => note_of(placed),
            (0, Some(kept)) => {
                format!(
                    "{} kept in {}, over what {} gives.",
                    kept.with.len() + kept.lost.len(),
                    kept.places,
                    placed.by
                )
            }
            _ => format!("Only here: {} does not follow.", placed.by),
        });
        let read = changed(&ElementId::from("placed-note-read"), &words, window, cx);
        let mut body = div()
            .track_focus(&self.deciding.piece.focus)
            .flex()
            .flex_col()
            .pb(px(8.0))
            .child(note(words, cx).opacity(read).test_support());
        if !variants.is_empty() {
            let of = (&tried.variant, variant.is_some(), kept.as_ref());
            body = body.child(self.variant_row((key, placed), of, variants, window, cx));
        }
        let mut group = None;
        for (at, (setting, made)) in given.settings.iter().zip(&given.values).enumerate() {
            let its = setting.group.as_ref();
            if its != group {
                group = its;
                let name = shown(its.map_or("", |it| it));
                body = body.child(setting::group(name.into(), cx));
            }
            let list = self.deciding.piece.lists.entry(setting.name.clone());
            let list = list.or_insert_with(|| cx.focus_handle().tab_stop(true));
            let list = list.clone();
            // Its mark, and what gives it back, are of the value that it has when it is not tried.
            let as_placed = Setting {
                written: made.value.clone(),
                ..setting.clone()
            };
            // What is read may be another thing with what is tried.
            let is_read = now.values.get(at).unwrap_or(made).is_read;
            let its_text = kept.as_ref();
            let its_text = its_text.filter(|kept| kept.with.settings.get(&setting.name).is_some());
            let row = self.piece_row(
                (key, placed),
                (
                    &as_placed,
                    made.from,
                    is_read,
                    its_text.map(|kept| &*kept.places),
                ),
                (tried.settings.get(&setting.name), &list),
                window,
                cx,
            );
            body = body.child(row);
        }
        // After the others: the text keeps them until a hand takes them out.
        if let Some(kept) = &kept {
            for (name, value) in &kept.lost {
                let (of, its) = ((key, placed, kept.places.as_str()), (name.as_str(), value));
                let row = self.lost_row(of, its, window, cx);
                body = body.child(row);
            }
        }
        let line = self.to_write(key);
        let is_there = line.is_some();
        self.deciding.piece.line = line.or(self.deciding.piece.line.take());
        let line = self.line_to_write(key, window, cx);
        let body = body.child(presence("placed-write-there", is_there, line));
        let menu = (there > 0.0).then(|| {
            let menu = div().flex_none().opacity(there);
            menu.child(self.deciding.piece.menu.clone())
                .into_any_element()
        });
        let changed = SharedString::from(format!(
            "{} changed",
            grouped(self.deciding.piece.count as u64)
        ));
        let of = match section {
            Section::PlacedVariant => format!("Variant of {}", placed.source),
            _ => format!("Settings of {}", placed.source),
        };
        let what = match count {
            0 => of,
            _ => format!("{of}, {changed}"),
        };
        Some(Drawn {
            section,
            note: Some((changed, there)),
            label: Some(what.into()),
            dot: there,
            beside: menu,
            focus: self.sections.title(section, cx),
            body: body.into_any_element(),
        })
    }

    /// The variant of a piece: the list of those of its model, and at its end what gives it back, or the
    /// way to the line that gave it.
    fn variant_row(
        &self,
        (key, placed): (&SharedString, &Placed),
        (tried, is_given, kept): (&TriedVariant, bool, Option<&KeptOn>),
        offered: Vec<(TriedVariant, SharedString)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = |part: &str| ElementId::Name(format!("placed-{VARIANT}{part}").into());
        let is_tried = *tried != TriedVariant::AsPlaced;
        let dotted = fade(id("-dot-there"), is_tried, HOVER, window, cx);
        // The one that the assembly gives by now, when it is that one that was tried.
        let at = offered.iter().position(|(it, _)| it == tried);
        let at = at.unwrap_or_default();
        // The line of the script did not give one that is kept beside the place.
        let kept = kept.filter(|kept| kept.with.variant != TriedVariant::AsPlaced);
        let from = match is_given && kept.is_none() {
            true => ValueFrom::Given,
            false => ValueFrom::Script,
        };
        let mut label = format!("Variant, {}", offered[at].1);
        if is_tried {
            label.push_str(", tried");
        } else if let Some(kept) = kept {
            label.push_str(&format!(", kept in {}", kept.places));
        } else if is_given {
            label.push_str(&format!(", given by {}", placed.by));
        }
        let options = offered.iter().enumerate();
        let options =
            options.map(|(at, (_, name))| SelectOption::new(at.to_string(), name.clone()));
        let options: Vec<SelectOption> = options.collect();
        let (view, of) = (cx.weak_entity(), key.clone());
        let list = Select::new(
            SharedString::from(format!("placed-{VARIANT}-value")),
            options,
            at,
        )
        .compact()
        .width(menu_width())
        .track_focus(&self.deciding.piece.variant)
        .on_choose(move |at, _, cx| {
            let Some((variant, _)) = offered.get(at) else {
                return;
            };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.wear_on_piece(&of, variant.clone(), cx));
        });
        let words = SharedString::from("Variant");
        let back = {
            let key = key.clone();
            move |view: &mut Self, cx: &mut Context<Self>| {
                view.wear_on_piece(&key, TriedVariant::AsPlaced, cx);
            }
        };
        let slot = self.piece_slot(
            (VARIANT, &words),
            placed,
            (from, is_tried, None),
            back.clone(),
            window,
            cx,
        );
        piece_line(
            VARIANT,
            label.into(),
            (
                words.clone(),
                words,
                ink(is_tried || is_given || kept.is_some(), cx),
            ),
            (dotted, 1.0),
            (list.into_any_element(), slot),
            cx,
        )
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
            let pressed = &event.keystroke;
            if pressed.key == "delete" && !pressed.modifiers.modified() {
                back(view, cx);
                cx.stop_propagation();
            }
        }))
        .test_support()
    }

    /// A setting of a piece: its control, and at its end what gives it back, or where its value comes
    /// from.
    fn piece_row(
        &self,
        (key, placed): (&SharedString, &Placed),
        (setting, from, is_read, kept): (&Setting, ValueFrom, bool, Option<&str>),
        (tried, list): (Option<&Given>, &FocusHandle),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = setting.name.clone();
        let id = |part: &str| ElementId::Name(format!("placed-{name}{part}").into());
        let is_tried = tried.is_some();
        let read = fade(id("-read"), is_read, PANEL, window, cx);
        let dotted = fade(id("-dot-there"), is_tried, HOVER, window, cx);
        let words = title(&name);
        let whose = Whose::Piece(key.clone());
        let mut label = format!("{words}, {}", said(setting, &value(setting, tried)));
        label.push_str(&match (from, kept) {
            _ if is_tried => ", tried".to_owned(),
            // The value of its script too: the piece is pinned there.
            (_, Some(places)) => format!(", kept in {places}"),
            (ValueFrom::Given, None) => format!(", given by {}", placed.by),
            (ValueFrom::Variant, None) => format!(", from {}", variant_of(placed)),
            (ValueFrom::Script, None) => ", as written".to_owned(),
        });
        let mut of_control = words.clone();
        if !is_read {
            label.push_str(", changes nothing for now");
            of_control = format!("{words}, changes nothing for now").into();
        }
        let control = self.setting_control(&whose, setting, (of_control, tried), list, cx);
        let tip = setting::tip(setting, &words, is_read);
        let is_kept = kept.is_some();
        let back = {
            let (key, name) = (key.clone(), name.clone());
            // What is tried goes first, then what is kept.
            move |view: &mut Self, cx: &mut Context<Self>| match is_tried || !is_kept {
                true => view.leave_setting(&key, &name, cx),
                false => view.give_back_kept(&key, &name, cx),
            }
        };
        // The line of the script did not give one that is kept beside the place.
        let line = kept.map_or(from, |_| ValueFrom::Script);
        let slot = self.piece_slot(
            (&name, &words),
            placed,
            (line, is_tried, kept),
            back.clone(),
            window,
            cx,
        );
        // What its own script says is what nobody asked for here.
        let color = ink(is_tried || is_kept || from != ValueFrom::Script, cx);
        let line = piece_line(
            &name,
            label.into(),
            (words, tip, color),
            (dotted, IDLE + (1.0 - IDLE) * read),
            (control, slot),
            cx,
        )
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            let pressed = &event.keystroke;
            // In a field it takes a letter away.
            let is_typed = view.deciding.is_typed(window, cx);
            if pressed.key == "delete" && !pressed.modifiers.modified() && !is_typed {
                back(view, cx);
                cx.stop_propagation();
            }
        }))
        .test_support();
        let kept = kept.filter(|_| !is_tried);
        div().child(line).child(presence(
            SharedString::from(format!("placed-{name}-kept-there")),
            kept.is_some(),
            kept_note(id("-kept"), kept, cx),
        ))
    }

    /// A setting that the text of the places keeps for a piece and that its model does not have any more: its name, its
    /// value as the text says it, and the arrow that takes it out of the text.
    fn lost_row(
        &self,
        (key, placed, places): (&SharedString, &Placed, &str),
        (name, value): (&str, &Given),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let words = title(name);
        let gone = format!("not in {} any more", placed.source);
        let value = value.written();
        let label = SharedString::from(format!("{words}, {value}, {gone}"));
        let tip = SharedString::from(format!("{words}\nNot in {} any more.", placed.source));
        let back = {
            let (key, name) = (key.clone(), name.to_owned());
            move |view: &mut Self, cx: &mut Context<Self>| view.give_back_kept(&key, &name, cx)
        };
        let slot = self.piece_slot(
            (name, &words),
            placed,
            (ValueFrom::Script, false, Some(places)),
            back.clone(),
            window,
            cx,
        );
        let what = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(div().flex_none().mono(11.5).child(value))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(11.5))
                    .text_color(colors.faint)
                    .child(gone),
            );
        piece_line(
            name,
            label,
            (words, tip, ink(true, cx)),
            (0.0, 1.0),
            (what.into_any_element(), slot),
            cx,
        )
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
            let pressed = &event.keystroke;
            if pressed.key == "delete" && !pressed.modifiers.modified() {
                back(view, cx);
                cx.stop_propagation();
            }
        }))
        .test_support()
    }

    /// At the end of the line: the arrow that gives a value back, the way to the line that gave it, or
    /// the sign of a variant. Each comes and goes in the same place. `name` is in the ids of the line, and
    /// `gives_back` is what the arrow does: what is tried first, then what the text of the places keeps.
    fn piece_slot(
        &self,
        (name, words): (&str, &SharedString),
        placed: &Placed,
        (from, is_tried, kept): (ValueFrom, bool, Option<&str>),
        gives_back: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = |part: &str| SharedString::from(format!("placed-{name}{part}"));
        let is_from = |it: ValueFrom| !is_tried && from == it;
        let can_go = self.lines_button(cx).is_some();
        let mut slot = div().relative().flex_none().size(look().sizes.icon_button);
        let can_back = is_tried || kept.is_some();
        let back = fade(id("-back-there"), can_back, PANEL, window, cx);
        if back > 0.0 {
            let what = match (is_tried, kept) {
                (true, Some(places)) => format!("{words} as kept in {places} (Delete)"),
                (false, Some(_)) => "As the script says (Delete)".to_owned(),
                (_, None) => format!("{words} as placed (Delete)"),
            };
            let button = Button::icon(id("-back"), Icon::Lucide("rotate-ccw"), what)
                .disabled(!can_back)
                .on_click(cx.listener(move |view, _, _, cx| gives_back(view, cx)));
            slot = slot.child(div().absolute().inset_0().opacity(back).child(button));
        }
        let is_given = is_from(ValueFrom::Given) && can_go;
        let given = fade(id("-from-there"), is_given, PANEL, window, cx);
        if given > 0.0 {
            let what = format!("Given by {}: its line", placed.by);
            let button = Button::icon(id("-from"), Icon::Lucide("code"), what)
                .disabled(!is_given)
                .on_click(cx.listener(|view, _, window, cx| view.goes_to_its_line(window, cx)));
            slot = slot.child(div().absolute().inset_0().opacity(given).child(button));
        }
        let is_variant = is_from(ValueFrom::Variant);
        let variant = fade(id("-variant-there"), is_variant, PANEL, window, cx);
        if variant > 0.0 {
            let what = SharedString::from(format!("From {}", variant_of(placed)));
            let tip = what.clone();
            let sign = icon(Icon::Lucide("bookmark"))
                .size(px(13.0))
                .text_color(palette(cx).faint);
            let sign = div()
                .id(id("-variant"))
                .role(Role::Image)
                .aria_label(what)
                .tooltip(move |_, cx| Tooltip::view(tip.clone(), cx))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(variant)
                .child(sign);
            slot = slot.child(sign);
        }
        slot
    }

    /// The script side, at the line that placed what is chosen, as `<>` does.
    fn goes_to_its_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_side(true, false, window, cx);
        self.goes_to_part();
    }

    /// The line to write for what is tried on a piece. None when nothing is, or when its script does not
    /// take it.
    fn to_write(&self, key: &str) -> Option<ToWrite> {
        let tried = self.trials.placed_on(key);
        let shown_now = self.shown.as_ref()?;
        let settings = &shown_now.settings;
        let is_now = settings.with.placed.get(key) == Some(&tried);
        // Under a hand and while the script runs, that of the value before stays there.
        let is_on_its_way = self.is_setting_moved() || self.is_running();
        if tried.is_empty() || !(is_now || is_on_its_way) {
            return None;
        }
        let again = settings.tried.get(key)?.as_ref().ok()?;
        // Of a variant that is not there alone, the line would be that of the assembly.
        if again.unworn.is_some() && tried.settings.is_empty() {
            return None;
        }
        let source = shown_now.facts.parts.get(again.part)?.source?;
        let source = shown_now.facts.sources.as_ref()?.get(source)?;
        let at = again.at.and_then(|at| {
            let script = shown_now.lines.scripts().get(at.script as usize)?;
            Some((script, at.line))
        });
        let place = at.map(|(script, line)| {
            let name = script.path.file_name().unwrap_or_default();
            (shown(&name.to_string_lossy()).into(), line)
        });
        let name = at.and_then(|(script, line)| self.name_at(script, line));
        Some(ToWrite {
            call: call_of(name.as_deref(), source).into(),
            place,
            is_named: name.is_some(),
            is_now,
        })
    }

    /// What a script calls the model on one of its lines, in the text that ran. None when it cannot be told.
    fn name_at(&self, script: &RanScript, line: u32) -> Option<String> {
        let mut names = self.deciding.piece.names.borrow_mut();
        let name = names
            .entry((script.number.clone(), line))
            .or_insert_with(|| {
                // The script side reads the texts only once it is shown.
                let text = match self.text_of(&script.path) {
                    Some(text) => text.to_string(),
                    None => fs::read_to_string(&script.path).ok()?,
                };
                let text = as_shown(&text);
                // Another text has other lines.
                if number_of(&text) != script.number {
                    return None;
                }
                let at = usize::try_from(line).ok()?.checked_sub(1)?;
                name_on(text.lines().nth(at)?).map(str::to_owned)
            });
        name.clone()
    }

    /// The pieces that something is tried on in what is seen, each with the line to write for it. None as
    /// long as the model that is shown is not made with all of it.
    pub fn lines_to_write(&self) -> Option<Vec<SharedString>> {
        let placed = self.trials.placed();
        let is_now = self.shown.as_ref()?.settings.with.placed == placed;
        let lines = placed.keys().filter_map(|key| self.to_write(key));
        is_now.then(|| lines.map(|line| line.call).collect())
    }

    /// The name of the script that places all the pieces that something is tried on in what is seen: only
    /// it can keep that. None when it is not known, or when there are several.
    pub fn script_of_pieces(&self) -> Option<SharedString> {
        let placed = self.trials.placed();
        let mut scripts = placed.keys().map(|key| Some(self.to_write(key)?.place?.0));
        let first = scripts.next()??;
        let is_first = |script: Option<SharedString>| script.as_ref() == Some(&first);
        scripts.all(is_first).then(|| first.clone())
    }

    /// What keeps what is tried on a piece, and the line to write, or the last one while it goes away.
    fn line_to_write(
        &self,
        key: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(line) = &self.deciding.piece.line else {
            return div();
        };
        let colors = palette(cx);
        let keep = self.can_keep_on(key).then(|| {
            let places = self.places_file().and_then(|file| {
                let name = file.file_name()?.to_string_lossy().into_owned();
                Some(format!(", in {}", shown(&name)))
            });
            let places = places.unwrap_or_default();
            let of = key.clone();
            let keep = Button::secondary("placed-keep", "Keep beside its place")
                .tooltip(format!(
                    "With the places given by hand{places}. The script is not touched"
                ))
                .disabled(!line.is_now)
                .on_click(cx.listener(move |view, _, _, cx| view.keep_on_piece(&of, cx)));
            div().flex().pb(px(4.0)).child(keep)
        });
        let of = key.clone();
        let copy = Button::icon("placed-copy", Icon::Lucide("clipboard"), "Copy the line")
            .disabled(!line.is_now)
            .on_click(cx.listener(move |view, _, _, cx| view.copy_line(&of, cx)));
        let call = div()
            .id("placed-write")
            .role(Role::Label)
            .aria_label(line.call.clone())
            .flex_1()
            .min_w_0()
            .mono(11.5)
            .text_color(colors.text)
            // Cut in its middle, it would read as a setting that does not exist.
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(line.call.clone())
            .test_support();
        let can_go = self.lines_button(cx).is_some();
        let place = line.place.as_ref().map(|(script, line)| {
            let place = SharedString::from(format!("{script}:{line}"));
            let small = |it: Div| it.text_size(px(11.5)).line_height(px(16.0));
            if !can_go {
                let place = small(div()).text_color(colors.faint).child(place);
                return place.into_any_element();
            }
            let link = div()
                .id("placed-write-line")
                .role(Role::Button)
                .aria_label(SharedString::from(format!("{place}: its line")))
                .rounded(px(5.0))
                .cursor_pointer()
                .underline()
                .text_color(colors.faint)
                .on_click(cx.listener(|view, _, window, cx| view.goes_to_its_line(window, cx)))
                .child(place);
            let link = sections::keyed(link, "placed-write-line", window, cx);
            let link = hoverable(link, move |link, hover| {
                link.bg(colors.hover.opacity(hover))
            });
            small(div()).flex().child(link).into_any_element()
        });
        let unnamed = (!line.is_named).then(|| {
            div()
                .id("placed-write-unnamed")
                .role(Role::Label)
                .aria_label(UNNAMED)
                .text_size(px(11.5))
                .line_height(px(16.0))
                .text_color(colors.faint)
                .child(UNNAMED)
                .test_support()
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(SIDE))
            .pt(px(8.0))
            .children(keep)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .pl(px(8.0))
                    .rounded(px(7.0))
                    .border_1()
                    .border_color(colors.field_line)
                    .bg(colors.field)
                    .child(call)
                    .child(copy),
            )
            .children(unnamed)
            .children(place)
    }

    /// Copies the line to write for a piece, and says where it goes.
    fn copy_line(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        let Some(line) = self.to_write(key).filter(|line| line.is_now) else {
            return;
        };
        let Some(model) = &self.shown else { return };
        let again = model.settings.tried.get(&**key);
        let at = again.and_then(|came| came.as_ref().ok()?.at);
        // Its copies come from the same line.
        let count = at.map_or(0, |at| model.parts.placed_by(at, &model.lines));
        let name = last_step(key);
        let detail = match &line.place {
            Some((script, line)) if count > 1 => {
                format!(
                    "{script}:{line} places {} of them: give {name} its own.",
                    grouped(count as u64)
                )
            }
            Some((script, line)) => format!("It goes in {script}, line {line}."),
            None => format!("It goes where the script places {name}."),
        };
        let detail = match line.is_named {
            true => detail,
            false => format!("{UNNAMED}. {detail}"),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(line.call.to_string()));
        let copied = Toast::success("The line is copied").detail(detail);
        toast(copied.keyed("copied"), cx);
    }

    /// Those of several: each setting of their script with its value, and where it comes from.
    fn read_only_section(
        &mut self,
        placed: &Placed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Drawn {
        // The line that gave them is gone to, as `<>` does.
        let can_go = self.lines_button(cx).is_some();
        let words = SharedString::from(note_of(placed));
        let note = note(words, cx).test_support();
        let mut body = div().flex().flex_col().pb(px(8.0)).child(note);
        let mut group = None;
        for (setting, value) in placed.settings.iter().zip(&placed.values) {
            let its = setting.group.as_ref();
            if its != group {
                group = its;
                let name = shown(its.map_or("", |it| it));
                body = body.child(setting::group(name.into(), cx));
            }
            body = body.child(self.placed_line(setting, value, placed, can_go, window, cx));
        }
        let what = SharedString::from(format!("Settings of {}, read only", placed.source));
        Drawn {
            section: Section::Placed,
            note: Some(("read only".into(), 1.0)),
            label: Some(what),
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Placed, cx),
            body: body.into_any_element(),
        }
    }

    /// A setting, its value, and where the value comes from. The keyboard stops on each, as on the lines
    /// of `Made of`.
    fn placed_line(
        &self,
        setting: &Setting,
        value: &PlacedValue,
        placed: &Placed,
        can_go: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let id = |part: &str| SharedString::from(format!("placed-{}{part}", setting.name));
        let name = title(&setting.name);
        let words = words_of(setting, value);
        let swatch = match (&value.low, value.is_alike) {
            (Given::Word(word), true) => setting.colours.get(word).copied(),
            _ => None,
        };
        let swatch = swatch.map(|tint| {
            let square = div().flex_none().size(px(10.0)).rounded(px(3.0));
            square
                .bg(colour_of(tint))
                .border_1()
                .border_color(colors.line)
        });
        let by = &placed.by;
        let from = match value.from {
            Some(ValueFrom::Given) => format!("given by {by}"),
            Some(ValueFrom::Variant) => format!("from {}", variant_of(placed)),
            Some(ValueFrom::Script) => "as written".to_owned(),
            None => "not all alike".to_owned(),
        };
        let mut label = format!("{name}, {words}, {from}");
        if !value.is_read {
            label.push_str(", changes nothing for now");
        }
        // What was given or comes from a variant is what tells it from its script.
        let ink = match value.from {
            Some(ValueFrom::Given | ValueFrom::Variant) => colors.text,
            _ => colors.mute,
        };
        let beside = match value.from {
            Some(ValueFrom::Given) if can_go => {
                let what = SharedString::from(format!("Given by {by}: its line"));
                let tip = what.clone();
                let link = div()
                    .id(id("-from"))
                    .role(Role::Button)
                    .aria_label(what)
                    .tooltip(move |_, cx| Tooltip::view(tip.clone(), cx))
                    .px(px(4.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .underline()
                    .on_click(cx.listener(|view, _, window, cx| view.goes_to_its_line(window, cx)))
                    .child("assembly");
                let link = sections::keyed(link, &id("-from"), window, cx);
                let link = hoverable(link, move |link, hover| {
                    link.bg(colors.hover.opacity(hover))
                });
                Some(link.into_any_element())
            }
            Some(ValueFrom::Given) => Some(SharedString::from("assembly").into_any_element()),
            Some(ValueFrom::Variant) => Some(variant_of(placed).into_any_element()),
            Some(ValueFrom::Script) => None,
            None => Some(SharedString::from("not all alike").into_any_element()),
        };
        let tip = (!value.is_read).then(|| {
            let why = format!("{name}\nIt changes nothing with the others as they are.");
            SharedString::from(why)
        });
        let line = div()
            .id(id(""))
            .role(Role::Label)
            .aria_label(SharedString::from(label))
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_h(px(LINE))
            .px(px(SIDE))
            .text_size(px(12.0))
            .opacity(if value.is_read { 1.0 } else { IDLE })
            .child(
                div()
                    .flex_none()
                    .w(px(LABEL))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(colors.mute)
                    .child(name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(ink)
                    .children(swatch)
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .mono(11.5)
                            .child(words),
                    ),
            )
            .children(beside.map(|beside| {
                let place = div().flex_none().max_w(px(96.0)).overflow_hidden();
                let place = place.whitespace_nowrap().text_ellipsis();
                place
                    .text_size(px(11.5))
                    .text_color(colors.faint)
                    .child(beside)
            }));
        let line = sections::keyed(line, &id(""), window, cx);
        match tip {
            Some(tip) => line.tooltip(move |_, cx| Tooltip::view(tip.clone(), cx)),
            None => line,
        }
        .test_support()
    }

    /// Opens the script of the occurrence that is chosen, and tries on it the values it was placed with.
    pub(super) fn open_placed(&mut self, cx: &mut Context<Self>) {
        let (parts, folder) = (&self.parts, &self.folder);
        let (Some(source), Some(with), Some(folder)) = (parts.source(), parts.made_with(), folder)
        else {
            return;
        };
        if source.line.is_some() || source.is_file {
            return;
        }
        let has_variant = source.variant.is_some();
        let values = with.settings.iter().zip(&with.values);
        let values = values.map(|(setting, made)| {
            let value = match made.from {
                ValueFrom::Script => None,
                // Its script says the same, and nothing is under it.
                ValueFrom::Given if !has_variant && setting.is_as_written(&made.value) => None,
                ValueFrom::Given | ValueFrom::Variant => Some(made.value.clone()),
            };
            (setting.name.clone(), value)
        });
        let asked = OpenPlaced {
            script: folder.root().join(&source.script),
            variant: source.variant.clone(),
            values: values.collect(),
            name: self.panel.said().name,
        };
        cx.emit(asked);
    }

    /// The values of an occurrence are tried on the model that is shown, in one step.
    pub fn try_placed(&mut self, values: Vec<(String, Option<Given>)>, cx: &mut Context<Self>) {
        if let Some(settings) = self.shown.as_ref().map(|shown| shown.settings.clone()) {
            self.trials.choose_all(&settings.chosen, values.into_iter());
            cx.notify();
        }
    }
}

/// The line of what can be tried on a piece: the dot of what is tried, its name with what it says under the
/// pointer, its control, and what is at its end. `shade` is how much of the name and of the control is seen.
fn piece_line(
    name: &str,
    label: SharedString,
    (words, tip, color): (SharedString, SharedString, Hsla),
    (dotted, shade): (f32, f32),
    (control, slot): (AnyElement, Div),
    cx: &App,
) -> Stateful<Div> {
    let id = |part: &str| ElementId::Name(format!("placed-{name}{part}").into());
    div()
        .id(id(""))
        .role(Role::Label)
        .aria_label(label)
        .relative()
        .flex()
        .items_center()
        .gap(space::SM)
        .h(px(CONTROL))
        .px(px(SIDE))
        .children((dotted > 0.0).then(|| {
            let place = div()
                .absolute()
                .left(px(5.0))
                .top(px((CONTROL - 5.0) / 2.0));
            place.child(setting::dot(id("-dot"), dotted, cx))
        }))
        .child(
            div()
                .id(id("-name"))
                .flex_none()
                .w(px(LABEL))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.5))
                .text_color(color)
                .opacity(shade)
                .tooltip(move |_, cx| Tooltip::view(tip.clone(), cx))
                .child(words),
        )
        .child(div().flex_1().min_w_0().opacity(shade).child(control))
        .child(slot)
}

/// Where a value that is kept comes from, under its line: in the place of the script that gave it.
fn kept_note(id: ElementId, places: Option<&str>, cx: &App) -> AnyElement {
    let words = places.map(|places| SharedString::from(format!("kept in {places}")));
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(words.clone().unwrap_or_default())
        .pl(px(SIDE + LABEL) + space::SM)
        .pb(px(2.0))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .text_color(palette(cx).faint)
        .children(words)
        .test_support()
        .into_any_element()
}

/// What sums them up, over their lines.
fn note(words: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id("placed-note")
        .role(Role::Label)
        .aria_label(words.clone())
        .px(px(SIDE))
        .pt(px(4.0))
        .pb(px(2.0))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .text_color(palette(cx).mute)
        .child(words)
}

/// The value, both ends of the numbers that are not alike, or that they are not.
fn words_of(setting: &Setting, value: &PlacedValue) -> SharedString {
    match (&value.low, &value.high) {
        _ if value.is_alike => said(setting, &value.low),
        (Given::Number(low), Given::Number(high)) => ends(setting, *low, *high),
        _ => "Mixed".into(),
    }
}

fn variant_of(placed: &Placed) -> SharedString {
    placed.variant.clone().unwrap_or("its variant".into())
}

/// What sums them up: where the values come from, or that several differ.
fn note_of(placed: &Placed) -> String {
    let values = &placed.values;
    if values.is_empty() {
        return match &placed.variant {
            Some(variant) => format!("From {variant}."),
            None => format!("As {} says.", placed.source),
        };
    }
    if placed.count > 1 && values.iter().any(|value| !value.is_alike) {
        return format!(
            "Of {}. Where they differ, both ends are shown.",
            grouped(placed.count as u64)
        );
    }
    let count = |from| values.iter().filter(|it| it.from == Some(from)).count();
    let (given, variant) = (count(ValueFrom::Given), count(ValueFrom::Variant));
    let mut bits = Vec::new();
    if given > 0 {
        bits.push(format!("{given} given by {}", placed.by));
    }
    if variant > 0 {
        bits.push(format!("{variant} from {}", variant_of(placed)));
    }
    if count(ValueFrom::Script) > 0 {
        bits.push(match bits.is_empty() {
            true => format!("all as {} writes them", placed.source),
            false => "the others as written".to_owned(),
        });
    }
    if bits.is_empty() {
        bits.push("not all from the same place".to_owned());
    }
    let all = bits.join(", ");
    let mut letters = all.chars();
    let first = letters.next().map(|it| it.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), letters.as_str())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kassets_core::declared::SettingKind;

    use super::*;

    fn length(name: &str) -> Setting {
        Setting {
            name: name.to_owned(),
            kind: SettingKind::Length { min: 0.2, max: 2.0 },
            written: Given::Number(0.4),
            group: None,
            note: None,
            colours: Default::default(),
        }
    }

    fn value(low: f64, high: f64, from: Option<ValueFrom>) -> PlacedValue {
        PlacedValue {
            low: Given::Number(low),
            high: Given::Number(high),
            is_alike: low == high,
            is_read: true,
            from,
        }
    }

    fn placed(values: Vec<PlacedValue>, count: usize) -> Placed {
        Placed {
            settings: Arc::from([length("width"), length("length")]),
            values,
            source: "tray.kasset".into(),
            by: "room.kasset".into(),
            variant: Some("narrow".into()),
            count,
            piece: None,
            model: None,
        }
    }

    #[test]
    fn a_note_sums_up_where_the_values_come_from() {
        let given = Some(ValueFrom::Given);
        let all = placed(
            vec![
                value(1.2, 1.2, given),
                value(0.6, 0.6, Some(ValueFrom::Variant)),
            ],
            1,
        );
        assert_eq!(note_of(&all), "1 given by room.kasset, 1 from narrow.");
        let written = Some(ValueFrom::Script);
        let all = placed(vec![value(0.4, 0.4, written), value(0.4, 0.4, written)], 1);
        assert_eq!(note_of(&all), "All as tray.kasset writes them.");
        let all = placed(vec![value(1.2, 1.5, given), value(0.4, 0.4, written)], 2);
        assert_eq!(
            note_of(&all),
            "Of 2. Where they differ, both ends are shown."
        );
        assert_eq!(
            words_of(&length("width"), &all.values[0]).as_ref(),
            "1.20–1.50 m"
        );
    }
}
