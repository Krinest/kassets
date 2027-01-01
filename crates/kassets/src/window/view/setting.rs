//! The settings of a script, the first section of the whole model: a control for each. What they say
//! is tried, as the changes of a part are, and the model follows the hand.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{
    Button, Icon, Menu, NumberChange, NumberField, Segmented, Select, SelectOption, Slider, Switch,
    Toast, Tooltip, enter, fade, look, palette, space, toast,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, ElementId, Entity, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, div, px,
};
use kassets_core::changes::{Choices, MOST_PLACED, TriedVariant};
use kassets_core::solids::{Detail, grouped};
use kassets_render::With;
use kassets_script::{Given, Setting};

use super::changing::{self, ink};
use super::motions::WantMotions;
use super::panel;
use super::placed::OfPiece;
use super::playing;
use super::script::WriteSettings;
use super::sections::{self, Drawn as Sectioned, Section};
use super::{Model, ModelView};
use crate::output::shown;
use crate::window::parts::{Unkept, last_step};
use crate::window::said::{self, MOST_LINES, NOTICE};
use crate::window::settings::{Control, LINE, Line, Number, Settings, control, title, value};

/// The width of a name, and of the field of a number.
pub(super) const LABEL: f32 = 76.0;
const FIELD: f32 = 118.0;
/// At both ends of a line.
pub(super) const SIDE: f32 = 14.0;
/// How far out of sight the lines are drawn, for the next stops of the keyboard to be there.
const AROUND: f32 = 3.0 * LINE;
/// What is left of a setting that changes nothing for now.
pub(super) const IDLE: f32 = 0.42;
/// So many lines of what the script does not take are seen at once.
const UNFOLDED: usize = 3;
/// Past so many words, a choice is searched.
const SEARCHED: usize = 8;

/// The key of the menu, and of the entry that writes them in the script.
const MENU: &str = "settings-menu";
const WRITE: &str = "settings-write";

/// Why they are not written there.
const OF_A_VARIANT: &str = "Those of a variant stay in it";

/// Whose settings the controls change.
#[derive(Clone)]
pub(super) enum Whose {
    /// The model that is shown.
    Model,
    /// One piece of it, by its key.
    Piece(SharedString),
}

impl Whose {
    /// The key of the control of a setting.
    fn control(&self, name: &str) -> SharedString {
        match self {
            Self::Model => format!("setting-{name}").into(),
            Self::Piece(_) => format!("placed-{name}-value").into(),
        }
    }
}

pub struct Deciding {
    /// Those of the piece that is chosen.
    pub(super) piece: OfPiece,
    /// Of their title.
    title: FocusHandle,
    /// Around the controls.
    focus: FocusHandle,
    menu: Entity<Menu>,
    /// How the model is made to be looked at. It is of no trial.
    detail: Detail,
    /// Of the lines that are drawn: around each, and of its menu.
    lines: HashMap<usize, (FocusHandle, FocusHandle)>,
    /// The settings whose lines have the keyboard and the pointer, by their names: their movements are
    /// noted before the others.
    pub(super) keyed: Option<SharedString>,
    pub(super) pointed: Option<SharedString>,
    /// The menu of the line of a setting that has both its limits, by its name: one that plays
    /// and one that stops, as an entry has one word.
    plays: HashMap<String, [Entity<Menu>; 2]>,
    /// How many are changed, said while it goes away.
    changed: usize,
    /// The notice of what the script does not take, unfolded or folded by hand.
    is_unmet_open: Option<bool>,
    /// The script was just made to say what was tried.
    held: Option<Held>,
}

/// The settings as they are drawn.
#[derive(Clone)]
struct Drawn {
    settings: Arc<Settings>,
    choices: Choices,
    unkept: Arc<Unkept>,
}

/// What was drawn before the script said it: the model that is there still has the values of before.
struct Held {
    drawn: Drawn,
    /// That model.
    of: u64,
    /// What was tried from then on. Anything else is of the hand, and is drawn.
    after: Choices,
}

impl Deciding {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        let view = cx.weak_entity();
        let writes = view.clone();
        let menu = cx.new(|cx| {
            let menu = Menu::new(MENU, "More for the settings", cx).entry(
                "settings-as-written",
                "As written",
                Some(Icon::Lucide("rotate-ccw")),
                move |_, cx| {
                    // The view may be closed.
                    let _ = view.update(cx, |view, cx| {
                        view.all_as_written(cx);
                        cx.notify();
                    });
                },
            );
            menu.entry(
                WRITE,
                "Write them in the script",
                Some(Icon::Edit),
                move |_, cx| {
                    // The view may be closed.
                    let _ = writes.update(cx, |_, cx| cx.emit(WriteSettings));
                },
            )
        });
        Self {
            piece: OfPiece::new(cx),
            title: cx.focus_handle().tab_stop(true),
            focus: cx.focus_handle(),
            menu,
            detail: Detail::Fine,
            lines: HashMap::new(),
            keyed: None,
            pointed: None,
            plays: HashMap::new(),
            changed: 0,
            is_unmet_open: None,
            held: None,
        }
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx) || self.piece.has_keys(window, cx)
    }

    /// Whether the keyboard writes in one of them.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        // The context of every field of GPUI Kit.
        let is_field = || window.context_stack().iter().any(|it| it.contains("Input"));
        self.has_keys(window, cx) && is_field()
    }

    /// Another model is there.
    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// Another model is asked for: the detail is never kept.
    pub fn leave(&mut self) {
        self.is_unmet_open = None;
        self.detail = Detail::Fine;
    }
}

impl ModelView {
    /// What the script of the model that is shown has to be run with for what is seen of it: with
    /// what is tried or pointed at and what is played, or as it is written while the model is
    /// compared with that.
    pub fn with(&self) -> With {
        let (kept, placed) = match self.comparing.is_on() {
            true => (Choices::default(), BTreeMap::new()),
            false => {
                let kept = self.posed_over(self.played_over(self.trials.choices()));
                (kept, self.trials.placed())
            }
        };
        With {
            kept,
            placed,
            detail: self.deciding.detail,
            typed: self.typed_to_run(),
        }
    }

    /// All of those of the script, in one step. What it does not have is not among them, and stays.
    fn all_as_written(&mut self, cx: &mut Context<Self>) {
        self.stop_playing(cx);
        self.stop_motion(cx);
        if let Some(settings) = self.shown.as_ref().map(|shown| shown.settings.clone()) {
            self.trials.all_as_written(&settings.chosen);
        }
    }

    /// Until the model that `say` asks for is there, and as long as the panel turns to the script, the
    /// settings are drawn as they are now.
    pub(super) fn hold_settings(&mut self, say: impl FnOnce(&mut Self)) {
        let drawn = self.drawn_settings();
        say(self);
        let of = self.shown.as_ref().map(Model::id);
        self.deciding.held = drawn.zip(of).map(|(drawn, of)| Held {
            drawn,
            of,
            after: self.trials.choices(),
        });
    }

    fn drawn_settings(&mut self) -> Option<Drawn> {
        let is_leaving = self.is_script_side();
        let shown = self.shown.as_ref()?;
        let held = &mut self.deciding.held;
        if !is_leaving && held.as_ref().is_some_and(|held| held.of != shown.id()) {
            *held = None;
        }
        let choices = self.trials.choices();
        Some(match held {
            Some(held) if held.after == choices => held.drawn.clone(),
            _ => Drawn {
                settings: shown.settings.clone(),
                choices,
                unkept: self.trials.unkept(),
            },
        })
    }

    /// What a control says. The model follows.
    pub(super) fn choose_setting(
        &mut self,
        whose: &Whose,
        (name, to): (&str, Given),
        is_done: bool,
        cx: &mut Context<Self>,
    ) {
        // The control may be of the model before.
        let Some(settings) = self.shown.as_ref().map(|shown| shown.settings.clone()) else {
            return;
        };
        // A hand takes it where it is.
        self.stop_playing(cx);
        self.stop_motion(cx);
        match whose {
            Whose::Model => self.trials.choose(&settings.chosen, name, to, is_done),
            Whose::Piece(key) => {
                // It may be gone since the control was drawn.
                let Some(given) = self.given_to(key) else {
                    return;
                };
                if !self.has_room_on(key, is_done, cx) {
                    return;
                }
                // Until the model is made with the variant that is tried, and it may never be, the value may
                // be that of the variant of before: a hand that gives it changes something.
                let made = settings.with.placed.get(&**key);
                let made = made.map(|it| it.variant.clone()).unwrap_or_default();
                let is_known = made == self.trials.placed_on(key).variant;
                let given = (key, &given, is_known);
                self.trials.choose_placed(given, name, to, is_done);
            }
        }
        // The outline of a part would hide what it changes.
        self.changing.is_judged = true;
        cx.notify();
    }

    /// Whether something can be tried on a piece. When it cannot, it is said once the hand is done.
    pub(super) fn has_room_on(&self, key: &str, is_done: bool, cx: &mut Context<Self>) -> bool {
        let has_room = self.trials.has_room_for(key);
        if !has_room && is_done {
            let full = Toast::notice(format!("Nothing is tried on {}", last_step(key)));
            let why = format!(
                "{} pieces are tried already. Let one go first.",
                grouped(MOST_PLACED as u64)
            );
            toast(full.detail(why).keyed("pieces-full"), cx);
        }
        has_room
    }

    /// What a variant or a trial says of the settings and that the script does not take as it is, in
    /// the corner of the picture. It stays there until a hand forgets it: the script may take it again.
    /// So does a variant that is tried on a piece and that is not worn.
    pub(super) fn unmet(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let settings = &self.shown.as_ref()?.settings;
        // The piece it is about, the setting, or none for its variant, and why.
        type Left<'a> = (Option<&'a str>, Option<&'a str>, &'a str);
        let own = settings.unmet.iter();
        let own = own.map(|it| -> Left<'_> { (None, Some(&it.name), &it.what) });
        let pieces = settings.tried.iter().flat_map(|(key, came)| {
            came.iter().flat_map(move |again| {
                let unmet = again.unmet.iter();
                let unmet =
                    unmet.map(move |it| -> Left<'_> { (Some(key), Some(&it.name), &it.what) });
                let unworn = again.unworn.iter();
                unmet.chain(unworn.map(move |what| -> Left<'_> { (Some(key), None, what) }))
            })
        });
        let all: Vec<Left<'_>> = own.chain(pieces).collect();
        let variants = all.iter().filter(|(_, name, _)| name.is_none()).count();
        let title = match (all.len() - variants, variants) {
            (0, 0) => return None,
            (1, 0) => "1 setting the script does not take".to_owned(),
            (many, 0) => format!("{} settings the script does not take", grouped(many as u64)),
            (0, 1) => "1 variant that is tried is not worn".to_owned(),
            (0, many) => format!(
                "{} variants that are tried are not worn",
                grouped(many as u64)
            ),
            (settings, variants) => {
                format!("{} things are not as they are tried", settings + variants)
            }
        };
        let colors = palette(cx);
        let line = || {
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.mute)
        };
        let lines = all.iter().take(MOST_LINES).map(|&(key, name, what)| {
            let id = [key, name].into_iter().flatten().collect::<Vec<_>>();
            let id = SharedString::from(format!("unmet-forget-{}", id.join("-")));
            let (key, name) = (key.map(str::to_owned), name.map(str::to_owned));
            let what = shown(what);
            let what = match &key {
                Some(key) => format!("{}: {what}", last_step(key)),
                None => what,
            };
            let forget = Button::quiet(id, "Forget it")
                .tooltip("The others stay. Ctrl Z brings it back")
                .on_click(cx.listener(move |view, _, _, cx| {
                    match (&key, &name) {
                        (Some(key), Some(name)) => view.trials.forget_placed(key, name),
                        (Some(key), None) => {
                            view.trials.wear_placed(key, TriedVariant::AsPlaced);
                        }
                        (None, Some(name)) => view.trials.forget_setting(name),
                        (None, None) => {}
                    }
                    cx.notify();
                }));
            let what = said::sentence(&what);
            let what = div().flex_1().min_w_0().child(what);
            line().child(what).child(forget)
        });
        let lines: Vec<Div> = lines.collect();
        let more = all.len().saturating_sub(MOST_LINES);
        let more = (more > 0).then(|| line().child(format!("And {} more.", grouped(more as u64))));
        let body = div()
            .id("unmet-lines")
            .flex()
            .flex_col()
            .gap(space::XS)
            .pr(space::SM)
            .max_h(px(240.0))
            .overflow_y_scroll()
            .children(lines)
            .children(more);
        let is_short = all.len() <= UNFOLDED;
        let is_open = self.deciding.is_unmet_open.unwrap_or(is_short);
        let title = title.into();
        let card = said::unfolding(
            "unmet",
            NOTICE,
            title,
            body,
            is_open,
            Self::unfold_unmet,
            cx,
        );
        Some(enter("unmet-there", 0, card).into_any_element())
    }

    fn unfold_unmet(&mut self, is_unfolded: bool, cx: &mut Context<Self>) {
        self.deciding.is_unmet_open = Some(is_unfolded);
        cx.notify();
    }

    /// How the model is looked at, which an export starts from.
    pub fn detail(&self) -> Detail {
        self.deciding.detail
    }

    pub(super) fn choose_detail(&mut self, detail: Detail, cx: &mut Context<Self>) {
        self.deciding.detail = detail;
        cx.notify();
    }

    /// The first section of the whole model. None for a model that has none.
    pub(super) fn settings_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Sectioned> {
        let drawn = self.drawn_settings()?;
        if drawn.settings.chosen.is_empty() {
            return None;
        }
        let is_open = self.sections.is_open(Section::Settings, true);
        if !is_open && self.deciding.has_keys(window, cx) {
            self.panel.focus(window, cx);
        }
        let choices = &drawn.choices;
        // What the script does not have is said over the picture, and has no line here.
        let names = drawn.settings.chosen.iter().map(|it| &it.setting.name);
        let count = names.filter(|name| choices.get(name).is_some()).count();
        if count > 0 {
            self.deciding.changed = count;
        }
        let is_variant = self.trials.worn().is_some_and(|it| it.variant.is_some());
        let why = is_variant.then(|| OF_A_VARIANT.into());
        self.deciding.menu.update(cx, |menu, cx| {
            menu.set_disabled(&WRITE.into(), why, cx);
        });
        let there = fade("settings-changed-there", count > 0, HOVER, window, cx);
        let is_unkept = !drawn.unkept.settings.is_empty();
        let dot = fade("settings-dot-there", is_unkept, HOVER, window, cx);
        let changed =
            SharedString::from(format!("{} changed", grouped(self.deciding.changed as u64)));
        let label = (count > 0).then(|| SharedString::from(format!("Settings, {changed}")));
        let beside = (there > 0.0).then(|| {
            let menu = div().flex_none().opacity(there);
            menu.child(self.deciding.menu.clone()).into_any_element()
        });
        let body = self.setting_lines(&drawn, window, cx);
        Some(Sectioned {
            section: Section::Settings,
            note: Some((changed, there)),
            label,
            dot,
            beside,
            focus: self.deciding.title.clone(),
            body,
        })
    }

    /// Only the lines in sight are there, and the one that has the keyboard or is under a hand.
    fn setting_lines(
        &mut self,
        drawn: &Drawn,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let settings = &drawn.settings;
        // Before they are laid out, as many as a window shows.
        let (top, bottom) = self
            .sections
            .seen(Section::Settings)
            .unwrap_or((0.0, 2000.0));
        let seen = settings.between(top - AROUND, bottom + AROUND);
        let mut lines = seen.to_vec();
        let has_keys = |rank: &&usize| {
            let line = &self.deciding.lines[*rank];
            line.0.contains_focused(window, cx)
        };
        let held = self.deciding.lines.keys().find(has_keys).copied();
        // They are those of the last image: the model may have other settings since.
        let keyed = held.and_then(|rank| settings.chosen.get(rank));
        let keyed = keyed.map(|it| SharedString::from(it.setting.name.clone()));
        if keyed != self.deciding.keyed {
            // A slider does not say where it is to what scrolls it: the line of one that the Tab key went to from
            // another is brought in sight, and what is after it is then drawn for the next stop. Not one that a
            // dialog gives the keyboard back to: nothing moves under the hand.
            let went = keyed.is_some() && self.deciding.keyed.is_some();
            let top = held.and_then(|rank| settings.top_of(rank));
            if let Some(top) = top.filter(|_| went && window.last_input_was_keyboard()) {
                self.sections
                    .bring(Section::Settings, (top, top + LINE), cx);
            }
            self.deciding.keyed = keyed;
            cx.emit(WantMotions);
        }
        let away = held.filter(|rank| !lines.iter().any(|(_, it)| *it == Line::Setting(*rank)));
        if let Some((top, rank)) = away.and_then(|rank| Some((settings.top_of(rank)?, rank))) {
            let at = lines.partition_point(|(other, _)| *other < top);
            lines.insert(at, (top, Line::Setting(rank)));
        }
        let mut before = std::mem::take(&mut self.deciding.lines);
        let mut rows = Vec::new();
        for (top, line) in lines {
            let row = match line {
                Line::Group(name) => group(name, cx),
                Line::Setting(rank) => {
                    let handles = before
                        .remove(&rank)
                        .unwrap_or_else(|| (cx.focus_handle(), cx.focus_handle().tab_stop(true)));
                    let chosen = &settings.chosen[rank];
                    let is_read = chosen.is_read;
                    let plays = playing::ends(&chosen.setting)
                        .map(|_| self.play_menus(&chosen.setting.name, cx));
                    let row = self.setting_row(
                        (&chosen.setting, is_read),
                        (&drawn.choices, &drawn.unkept),
                        (&handles.1, plays),
                        window,
                        cx,
                    );
                    // The kit brings its control into sight, but under the titles held over it.
                    let has_keys = handles.0.contains_focused(window, cx);
                    let row = div()
                        .track_focus(&handles.0)
                        .child(row)
                        .children(sections::stop(has_keys));
                    self.deciding.lines.insert(rank, handles);
                    row
                }
            };
            rows.push(row.absolute().top(px(top)).left_0().right_0());
        }
        let all = div()
            .id("setting-lines")
            .relative()
            .flex_none()
            .h(px(settings.height))
            .children(rows);
        div()
            .id("setting-lines-around")
            .track_focus(&self.deciding.focus)
            .text_color(palette(cx).text)
            .child(all)
            .into_any_element()
    }

    fn setting_row(
        &self,
        (setting, is_read): (&Setting, bool),
        (choices, unkept): (&Choices, &Unkept),
        (menu, plays): (&FocusHandle, Option<[Entity<Menu>; 2]>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = SharedString::from(setting.name.clone());
        let id = |part: &str| ElementId::Name(format!("setting-{name}{part}").into());
        let said = choices.get(&name);
        let is_changed = said.is_some();
        let is_unkept = unkept.settings.contains(&name);
        let read = fade(id("-read"), is_read, PANEL, window, cx);
        let dotted = fade(id("-dot-there"), is_unkept, HOVER, window, cx);
        let words = title(&name);
        let label = match is_read {
            true => words.clone(),
            false => format!("{words}, changes nothing for now").into(),
        };
        let tip = tip(setting, &words, is_read);
        // What is played is seen on its control, and is no trial: a movement too.
        let moved = self.moved_value(&name).map(|value| on_step(setting, value));
        let seen = self.played_value(&name).or(moved.as_ref()).or(said);
        let control = self.setting_control(&Whose::Model, setting, (label, seen), menu, cx);
        let written = setting.written.clone();
        let by_key = name.clone();
        let played = setting.clone();
        let is_played = self.played() == Some(name.as_str());
        // What opens it is the line, so that the keyboard may be in its slider or its field.
        let menu_of = plays
            .as_ref()
            .map(|menus| menus[usize::from(is_played)].clone());
        let by_pointer = menu_of.clone();
        let by_hover = name.clone();
        let row = div()
            .id(id("-line"))
            .on_hover(cx.listener(move |view, is_there: &bool, _, cx| {
                view.point_at_setting(&by_hover, *is_there, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    if let Some(menu) = &by_pointer {
                        cx.stop_propagation();
                        let at = Some(event.position);
                        menu.update(cx, |menu, cx| menu.open_at(at, window, cx));
                    }
                },
            )
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                let pressed = &event.keystroke;
                if let Some(menu) = menu_of.as_ref().filter(|_| opens_menu(pressed)) {
                    menu.update(cx, |menu, cx| menu.open_at(None, window, cx));
                    cx.stop_propagation();
                    return;
                }
                // In a field it takes a letter away, or is one.
                if pressed.modifiers.modified() || view.deciding.is_typed(window, cx) {
                    return;
                }
                match pressed.key.as_str() {
                    "delete" => {
                        let to = (&*by_key, written.clone());
                        view.choose_setting(&Whose::Model, to, true, cx);
                    }
                    "space" if playing::ends(&played).is_some() => view.play(&played, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .relative()
            .flex()
            .items_center()
            .gap(space::SM)
            .h(px(LINE))
            .px(px(SIDE))
            .children((dotted > 0.0).then(|| {
                let dot = dot(id("-dot"), dotted, cx);
                div()
                    .absolute()
                    .left(px(5.0))
                    .top(px((LINE - 5.0) / 2.0))
                    .child(dot)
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
                    .text_color(ink(is_changed, cx))
                    .opacity(IDLE + (1.0 - IDLE) * read)
                    .tooltip(move |_, cx| Tooltip::view(tip.clone(), cx))
                    .child(words.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .opacity(IDLE + (1.0 - IDLE) * read)
                    .child(control),
            )
            .children(self.play_slot(setting, &words, window, cx))
            .child(self.as_written_slot(setting, &words, is_changed, window, cx))
            // Where the keys of the menu hang it: under the line.
            .children(plays.map(|[play, stop]| {
                let both = div().child(play).child(stop);
                div().absolute().left_0().bottom_0().child(both)
            }))
            .test_support();
        div().child(row)
    }

    /// The pointer comes on the line of a setting, or leaves it, maybe once it is on the next one.
    fn point_at_setting(&mut self, name: &SharedString, is_there: bool, cx: &mut Context<Self>) {
        let was_there = self.deciding.pointed.as_ref() == Some(name);
        if is_there != was_there {
            self.deciding.pointed = is_there.then(|| name.clone());
            cx.emit(WantMotions);
        }
    }

    /// The control of a setting: its mark is at the value that it has without what is said here.
    pub(super) fn setting_control(
        &self,
        whose: &Whose,
        setting: &Setting,
        (label, said): (SharedString, Option<&Given>),
        menu: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = setting.name.clone();
        let id = whose.control(&name);
        let now = value(setting, said);
        // What is played gives it another value at each image. It is never one of a piece.
        let is_driven = matches!(whose, Whose::Model)
            && (self.played() == Some(name.as_str()) || self.moved_value(&name).is_some());
        let (view, whose) = (cx.weak_entity(), whose.clone());
        let tell = move |to: Given, is_done: bool, cx: &mut App| {
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.choose_setting(&whose, (name.as_str(), to), is_done, cx);
            });
        };
        let by_number = {
            let tell = tell.clone();
            move |change: NumberChange, _: &mut Window, cx: &mut App| {
                let is_done = matches!(change, NumberChange::Done(_));
                tell(Given::Number(change.value()), is_done, cx);
            }
        };
        let number = |given: &Given| match given {
            Given::Number(number) => *number,
            _ => 0.0,
        };
        let chosen = |all: &[String]| {
            let is_it = |word: &String| now == Given::Word(word.clone());
            all.iter().position(is_it)
        };
        match control(setting) {
            Control::Slider(how) => slider(id, label, number(&now), how)
                .mark(number(&setting.written))
                .driven(is_driven)
                .on_change(by_number)
                .into_any_element(),
            Control::Field(how) => {
                let mut field = NumberField::new(id, label, number(&now))
                    .step(how.step)
                    .decimals(how.decimals)
                    .on_change(by_number);
                if let Some(min) = how.min {
                    field = field.min(min);
                }
                if let Some(max) = how.max {
                    field = field.max(max);
                }
                if let Some(unit) = how.unit.beside() {
                    field = field.unit(unit);
                }
                div().w(px(FIELD)).child(field).into_any_element()
            }
            Control::Switch => {
                let is_on = now == Given::Switch(true);
                // The row has its name already.
                Switch::new(id, is_on, label)
                    .unlabelled()
                    .tab_stop()
                    .on_click(move |_, _, cx| tell(Given::Switch(!is_on), true, cx))
                    .into_any_element()
            }
            Control::Words(all) => {
                let options = all.iter().map(|word| (word.clone(), title(word)));
                let at = chosen(&all);
                Segmented::optional(id, label, options, at)
                    .on_choose(move |at, _, cx| tell(Given::Word(all[at].clone()), true, cx))
                    .into_any_element()
            }
            Control::Menu(all) => {
                let options = all.iter().enumerate();
                let options = options.map(|(at, word)| {
                    let option = SelectOption::new(at.to_string(), title(word));
                    match setting.colours.get(word) {
                        Some(&colour) => option.swatch(changing::colour_of(colour)),
                        None => option,
                    }
                });
                let at = chosen(&all).unwrap_or_default();
                let mut menu = Select::new(id, options, at)
                    .compact()
                    .width(menu_width())
                    .track_focus(menu);
                if all.len() > SEARCHED {
                    menu = menu.searchable(format!("Search {label}"));
                }
                menu.on_choose(move |at, _, cx| tell(Given::Word(all[at].clone()), true, cx))
                    .into_any_element()
            }
        }
    }

    /// Beside the control of a number that has both its limits: the square that stops it while it
    /// plays, and its place, kept, when it does not. The lines of the others do not move.
    fn play_slot(
        &self,
        setting: &Setting,
        words: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        playing::ends(setting)?;
        let is_played = self.played() == Some(setting.name.as_str());
        let there = fade(
            ElementId::Name(format!("setting-{}-play-there", setting.name).into()),
            is_played,
            PANEL,
            window,
            cx,
        );
        let button = (there > 0.0).then(|| {
            let id = SharedString::from(format!("setting-{}-play", setting.name));
            let what = format!("Stop {words} (Space)");
            // One that is fading out does not play it again.
            let button = Button::icon(id, Icon::Stopped, what)
                .disabled(!is_played)
                .on_click(cx.listener(|view, _, _, cx| view.stop_playing(cx)));
            div().opacity(there).child(button)
        });
        Some(
            div()
                .flex_none()
                .size(look().sizes.icon_button)
                // Its icon has room around it already: what is saved goes to the slider.
                .mx(-space::SM)
                .children(button),
        )
    }

    /// The menu of the line of a setting: it plays over its range, or stops while it plays.
    fn play_menus(&mut self, name: &str, cx: &mut Context<Self>) -> [Entity<Menu>; 2] {
        if let Some(menus) = self.deciding.plays.get(name) {
            return menus.clone();
        }
        let menu = |is_played: bool, cx: &mut Context<Self>| {
            let (view, name) = (cx.weak_entity(), name.to_owned());
            let (key, what, glyph) = match is_played {
                true => ("stop", "Stop", Icon::Stopped),
                false => ("over", "Play over its range", Icon::Play),
            };
            cx.new(|cx| {
                Menu::new(format!("setting-{name}-play-{key}-menu"), "Play", cx)
                    .context()
                    .entry(
                        format!("setting-{name}-play-{key}"),
                        what,
                        Some(glyph),
                        move |_, cx| {
                            // The view may be closed.
                            let _ = view.update(cx, |view, cx| view.play_named(&name, cx));
                        },
                    )
                    .detail("Space")
            })
        };
        let menus = [menu(false, cx), menu(true, cx)];
        self.deciding.plays.insert(name.to_owned(), menus.clone());
        menus
    }

    /// What the menu says, of the setting as the script says it now.
    fn play_named(&mut self, name: &str, cx: &mut Context<Self>) {
        let chosen = self.shown.as_ref().map(|shown| &shown.settings.chosen);
        let found = chosen.and_then(|all| all.iter().find(|it| it.setting.name == name));
        if let Some(setting) = found.map(|it| it.setting.clone()) {
            self.play(&setting, cx);
        }
    }

    /// The arrow at the end of a line, as that of a change of a part. Its place is kept without it.
    fn as_written_slot(
        &self,
        setting: &Setting,
        words: &SharedString,
        is_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id =
            |part: &str| ElementId::Name(format!("setting-{}-back{part}", setting.name).into());
        let there = fade(id("-there"), is_changed, PANEL, window, cx);
        let button = (there > 0.0).then(|| {
            let (name, written) = (setting.name.clone(), setting.written.clone());
            let what = format!("{words} as written (Delete)");
            let button = Button::icon(id(""), Icon::Lucide("rotate-ccw"), what)
                .disabled(!is_changed)
                .on_click(cx.listener(move |view, _, _, cx| {
                    let to = (name.as_str(), written.clone());
                    view.choose_setting(&Whose::Model, to, true, cx);
                }));
            div().opacity(there).child(button)
        });
        div()
            .flex_none()
            .size(look().sizes.icon_button)
            .children(button)
    }
}

/// All that the line leaves between the name and the arrow that puts it back: a menu that is given no
/// width has its own arrow right after its word.
pub(super) fn menu_width() -> Pixels {
    const EDGE: f32 = 1.0;
    let line = px(panel::WIDTH - EDGE - 2.0 * SIDE);
    line - px(LABEL) - look().sizes.icon_button - space::SM * 2.0
}

/// A value as a hand gives it on the slider of its setting: on one of its steps.
fn on_step(setting: &Setting, value: Given) -> Given {
    match (control(setting), value) {
        (Control::Slider(how), Given::Number(number)) => {
            let from = how.min.unwrap_or(0.0);
            let stepped = from + ((number - from) / how.step).round() * how.step;
            // Without what the sum leaves after the last digit of a step.
            let stepped = format!("{stepped:.*}", how.decimals).parse();
            Given::Number(stepped.unwrap_or(number))
        }
        (_, value) => value,
    }
}

fn slider(id: SharedString, label: SharedString, value: f64, how: Number) -> Slider {
    let range = how.min.unwrap_or(0.0)..=how.max.unwrap_or(0.0);
    Slider::new(id, label, value, range).step(how.step).written(
        move |value| how.written(value),
        move |typed| how.read(typed),
    )
}

/// What the name does not say: all of it, the words of the script, and why it is grey.
pub(super) fn tip(setting: &Setting, words: &SharedString, is_read: bool) -> SharedString {
    let note = setting.note.as_deref().map(shown);
    let idle = (!is_read).then(|| "It changes nothing with the others as they are.".to_owned());
    let all = [Some(words.to_string()), note, idle];
    all.into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
        .into()
}

/// The Menu key, or Shift F10: the keys that open the menu of what holds the keyboard.
fn opens_menu(pressed: &Keystroke) -> bool {
    match pressed.key.as_str() {
        "menu" => !pressed.modifiers.modified(),
        "f10" => pressed.modifiers == Modifiers::shift(),
        _ => false,
    }
}

pub(super) fn group(name: SharedString, cx: &App) -> Div {
    div()
        .px(px(14.0))
        .pt(px(7.0))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette(cx).faint)
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(name)
}

/// What is not kept, as the tab says it.
pub(super) fn dot(id: ElementId, there: f32, cx: &App) -> AnyElement {
    div()
        .id(id)
        .role(Role::Image)
        .aria_label("Changed, not kept")
        .flex_none()
        .size(px(5.0))
        .rounded_full()
        .bg(palette(cx).text)
        .opacity(there)
        .test_support()
        .into_any_element()
}
