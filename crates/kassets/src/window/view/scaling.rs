//! The row of the bar where the size of a folder, or of several models at once, is typed: for whom, what
//! their files say, how many times that or which length, and what it gives. The window says for whom it
//! may be, and writes what is asked for once Enter or the button says so; the view tries it meanwhile on
//! the model that is shown.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use gpui_design_system::color::mix;
use gpui_design_system::motion::HOVER;
use gpui_design_system::{
    Button, Icon, Segmented, Select, SelectOption, Type, fade, follow_theme, icon, palette,
    text_input,
};
use gpui_kit::base::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, Keystroke, MouseButton,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    TestSupportExt, Window, actions, div, px,
};
use kassets_core::FindingKind;
use kassets_core::model::Bounds;
use kassets_core::scripts::is_script;
use kassets_core::sizes::{self, factor_of_side, in_metres, makes_sense};

use super::sizing::{SIDES, as_large, sides};
use super::{Model, ModelView, moment};
use crate::output::length;
use crate::window::bar::HEIGHT;
use crate::window::pose::{Act, Pose};
use crate::window::said::floating;
use crate::window::sizes::times;

actions!(size_row, [WhomBefore, WhomAfter]);

/// Around the row: the arrows change for whom it is, also from its field.
const CONTEXT: &str = "SizeRow";
const IN_ITS_FIELD: &str = "SizeRow > Input";

const WHOM: f32 = 170.0;
const TYPED: f32 = 62.0;

/// The factors that have a button: the mistakes of a unit.
const FACTORS: [(&str, &str); 5] = [
    ("0.01", "×0.01"),
    ("0.1", "×0.1"),
    ("1", "×1"),
    ("10", "×10"),
    ("100", "×100"),
];

const NOT_A_SIZE: &str = "Type how many times, such as 100, or a length, such as 77 cm.";
const NOT_A_FACTOR: &str = "A factor goes from 0.000001 to 1000000.";
const OF_A_FOLDER: &str = "A folder has no length: type how many times.";
const FLAT: &str = "This side has no length in one of the files.";
const TOO_FAR: &str = "Kassets cannot give this size to all of them.";
const NOBODY: &str = "There is no model to correct here.";

/// What is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    /// So many times what each file says.
    Times(f64),
    /// This side of each model, by its rank in [`SIDES`], is so many metres long.
    Side(usize, f64),
}

impl By {
    /// The factor of a model, from the three sides that its file says. None when it makes no sense.
    pub fn factor(self, said: [f64; 3]) -> Option<f64> {
        match self {
            Self::Times(factor) => makes_sense(said, factor).then_some(factor),
            Self::Side(side, metres) => factor_of_side(said, side, metres),
        }
    }

    /// `×100` or `77 cm high`
    pub fn said(self) -> String {
        match self {
            Self::Times(factor) => times(factor),
            Self::Side(side, metres) => format!("{} {}", length(metres), SIDES[side].2),
        }
    }
}

/// Whom the size may be for: a folder, or models that have a line each.
#[derive(Clone)]
pub struct Whom {
    pub name: SharedString,
    pub is_folder: bool,
    /// The models that take the size, by their files from the opened folder.
    pub files: Arc<HashSet<SharedString>>,
    /// Those of the folder that have a size of their own, or by a folder inside, and keep it.
    pub apart: usize,
    /// They say their own size.
    pub scripts: usize,
    /// Those of `files` whose size is not known yet.
    pub unknown: usize,
    /// The shortest and the longest of what the files say: of each of the three sides, then of the
    /// longest side of each model. None when no size is known.
    pub said: Option<[[f64; 2]; 4]>,
    /// The factor that they have now. None when they differ.
    pub now: Option<f64>,
}

/// What the row asks of who writes.
pub enum OnSizes {
    /// The row is wanted for the model that is shown, whose size is strange.
    Open,
    /// Keep it, for the one of this rank among those that were given.
    Give(usize, By),
    /// All goes back to what it was.
    GiveUp,
}

impl EventEmitter<OnSizes> for ModelView {}

pub struct Scaling {
    is_open: bool,
    /// Those of the last time, while the row folds away.
    whom: Vec<Whom>,
    at: usize,
    input: Entity<InputState>,
    /// What the field held when it was last looked at: the rest was typed since.
    text: String,
    /// What it holds was typed or chosen: it stays when it is for others.
    is_typed: bool,
    /// The one that a length is for.
    side: usize,
    refused: Option<&'static str>,
    /// Around all of the row.
    focus: FocusHandle,
    /// What had the keyboard before.
    before: Option<FocusHandle>,
    /// What is said of a strange size, also while it goes away.
    strange: SharedString,
    _typed: Subscription,
}

/// What is tried on the models, before it is written.
pub(super) struct Tried {
    files: Arc<HashSet<SharedString>>,
    by: By,
}

impl Tried {
    /// The bounds that a model has with it, and its factor. Those that were read when it is not for this
    /// one.
    pub(super) fn on(tried: Option<&Self>, bounds: Bounds, model: &Model) -> (Bounds, f64) {
        let read = model.factor();
        let factor = tried
            .filter(|tried| tried.files.contains(&model.file))
            .and_then(|tried| tried.by.factor(sides(&bounds).map(|side| side / read)))
            .filter(|factor| *factor != read);
        match factor {
            Some(factor) => (as_large(&bounds, (factor / read) as f32), factor),
            None => (bounds, read),
        }
    }
}

/// The arrows in the field, said after the keys of the field itself: they would come first.
pub fn keys() -> [KeyBinding; 2] {
    [
        KeyBinding::new("up", WhomBefore, Some(IN_ITS_FIELD)),
        KeyBinding::new("down", WhomAfter, Some(IN_ITS_FIELD)),
    ]
}

/// What the text of the field asks for. None inside when there is none.
fn read(text: &str, side: usize, whom: &Whom) -> Result<Option<By>, &'static str> {
    // As the other fields of the window read it.
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    let number = text.trim_start_matches(['×', 'x', 'X']).trim_start();
    let Ok(factor) = number.parse::<f64>() else {
        let metres = in_metres(&text, None).filter(|metres| metres.is_finite() && *metres > 0.0);
        let metres = metres.ok_or(NOT_A_SIZE)?;
        if whom.is_folder {
            return Err(OF_A_FOLDER);
        }
        if let Some(said) = whom.said {
            let [shortest, longest] = said[side];
            if shortest == 0.0 {
                return Err(FLAT);
            }
            let is_right = |said: f64| sizes::factor(metres / said).is_ok();
            if !(is_right(shortest) && is_right(longest)) {
                return Err(TOO_FAR);
            }
        }
        return Ok(Some(By::Side(side, metres)));
    };
    let factor = sizes::factor(factor).map_err(|_| NOT_A_FACTOR)?;
    // As `ka size`: that of a folder is for whatever comes there too.
    if let Some([.., longest]) = whom.said.filter(|_| !whom.is_folder)
        && !longest.iter().all(|one| makes_sense([*one; 3], factor))
    {
        return Err(TOO_FAR);
    }
    Ok(Some(By::Times(factor)))
}

/// `12 cm`, or `12 cm – 1.4 m`
fn between([shortest, longest]: [f64; 2], said: impl Fn(f64) -> String) -> String {
    let (shortest, longest) = (said(shortest), said(longest));
    match shortest == longest {
        true => shortest,
        false => format!("{shortest} – {longest}"),
    }
}

impl Whom {
    /// How many models a size is given to. One whose size is not known is given no length.
    fn count(&self, by: Option<By>) -> usize {
        match by {
            Some(By::Side(..)) => self.files.len() - self.unknown,
            _ => self.files.len(),
        }
    }

    /// Whether it is a folder or models that have a line each, and who is left out.
    fn about(&self) -> String {
        let count = self.files.len();
        let first = match (self.is_folder, count) {
            (true, 1) => "1 model, and those added later".to_owned(),
            (true, many) => format!("{many} models, and those added later"),
            (false, 1) => "1 model, with a line of its own".to_owned(),
            (false, many) => format!("{many} models, a line for each"),
        };
        let apart = match self.apart {
            0 => None,
            1 => Some("1 keeps its own size".to_owned()),
            many => Some(format!("{many} keep their own size")),
        };
        let scripts = match self.scripts {
            0 => None,
            1 => Some("1 script says its own size".to_owned()),
            many => Some(format!("{many} scripts say their own size")),
        };
        let unknown = match self.unknown {
            0 => None,
            1 => Some("1 size not known yet".to_owned()),
            many => Some(format!("{many} sizes not known yet")),
        };
        let all = [Some(first), apart, scripts, unknown].into_iter().flatten();
        all.collect::<Vec<_>>().join(" · ")
    }

    /// What the files say, of the side that is asked for: the longest of each model for a factor.
    fn said(&self, side: Option<usize>) -> Option<[f64; 2]> {
        Some(self.said?[side.unwrap_or(3)])
    }
}

impl Scaling {
    pub fn new(window: &mut Window, cx: &mut Context<ModelView>) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            follow_theme(&mut input, cx);
            input
        });
        let typed = cx.subscribe_in(
            &input,
            window,
            |view: &mut ModelView, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => view.size_row_typed(cx),
                InputEvent::PressEnter { .. } => view.give_sizes(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        Self {
            is_open: false,
            whom: Vec::new(),
            at: 0,
            input,
            text: String::new(),
            is_typed: false,
            side: 2,
            refused: None,
            focus: cx.focus_handle(),
            before: None,
            strange: SharedString::default(),
            _typed: typed,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether the keys are for its field.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        self.is_open = false;
        self.whom.clear();
        self.before = None;
    }

    /// What is asked for now, or why it cannot be.
    fn asked(&self) -> Result<Option<By>, &'static str> {
        let whom = self.whom.get(self.at).ok_or(NOBODY)?;
        read(&self.text, self.side, whom)
    }
}

impl ModelView {
    /// Opens the row for these, on the one of this rank. `proposed` is tried at once, and is only
    /// written when it is asked for.
    pub fn open_sizes(
        &mut self,
        whom: Vec<Whom>,
        at: usize,
        proposed: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scaling.whom = whom;
        self.scaling.at = at;
        self.scaling.is_open = true;
        self.scaling.side = 2;
        self.scaling.before = window.focused(cx);
        // What stands beside the model is what tells the change.
        if self.shown.is_some() && !self.pose.has_sizes() {
            self.act(Act::Sizes, cx);
        }
        self.fill_size_row(proposed, window, cx);
        self.scaling.is_typed = proposed.is_some();
        self.take_size_keys(window, cx);
    }

    /// More is known of them.
    pub fn whom_are(&mut self, whom: Vec<Whom>, cx: &mut Context<Self>) {
        if self.scaling.is_open && whom.len() == self.scaling.whom.len() {
            self.scaling.whom = whom;
            self.try_sizes(cx);
        }
    }

    /// The field holds this factor, or the one that they have now.
    fn fill_size_row(
        &mut self,
        proposed: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.scaling.whom.get(self.scaling.at);
        let now = now.and_then(|whom| whom.now).filter(|now| *now != 1.0);
        let text = proposed.or(now).map(|factor| factor.to_string());
        self.write_in_size_row(text.unwrap_or_default(), window, cx);
        self.scaling.is_typed = false;
    }

    fn write_in_size_row(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.scaling.text.clone_from(&text);
        self.scaling.is_typed = true;
        self.scaling.refused = None;
        self.scaling
            .input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.try_sizes(cx);
    }

    /// The keyboard goes to the field, with what it holds selected.
    fn take_size_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let end = self.scaling.text.len();
        self.scaling.input.update(cx, |input, cx| {
            input.set_selected_range(0..end, cx);
            input.focus(window, cx);
        });
    }

    fn size_row_typed(&mut self, cx: &mut Context<Self>) {
        let text = self.scaling.input.read(cx).value().to_string();
        // The field also says what it was given.
        if text != self.scaling.text {
            self.scaling.text = text;
            self.scaling.is_typed = true;
            self.scaling.refused = None;
            self.try_sizes(cx);
        }
    }

    /// What is typed is seen on the model that is shown, and on the next ones as they come. When it
    /// makes no sense, they have the size they had.
    fn try_sizes(&mut self, cx: &mut Context<Self>) {
        let asked = self.scaling.asked();
        if asked == Err(OF_A_FOLDER) {
            // Nothing that is typed after it would make it one.
            self.scaling.refused = Some(OF_A_FOLDER);
        }
        let by = asked.ok().flatten().filter(|_| self.scaling.is_open);
        let whom = self.scaling.whom.get(self.scaling.at);
        self.sizing.tried = by.zip(whom).map(|(by, whom)| Tried {
            files: whom.files.clone(),
            by,
        });
        self.follow_tried(cx);
        cx.notify();
    }

    /// Goes to the next one that the size may be for, or to the one before.
    fn go_to_whom(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = at.filter(|at| *at < self.scaling.whom.len()) else {
            return;
        };
        self.scaling.at = at;
        self.scaling.refused = None;
        match self.scaling.is_typed {
            true => self.try_sizes(cx),
            false => self.fill_size_row(None, window, cx),
        }
        self.take_size_keys(window, cx);
    }

    /// Enter or the button: the one thing that keeps what is tried.
    fn give_sizes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let by = self.scaling.asked();
        let count = |by| self.scaling.whom[self.scaling.at].count(Some(by));
        let by = match by {
            Ok(Some(by)) if count(by) > 0 => by,
            Ok(Some(_)) => return self.refuse_sizes(NOBODY, cx),
            Ok(None) => return self.refuse_sizes(NOT_A_SIZE, cx),
            Err(why) => return self.refuse_sizes(why, cx),
        };
        let at = self.scaling.at;
        let read = self.shown.as_ref().map(Model::factor);
        self.sizing.keep_tried(self.pose.factor != read);
        self.fold_sizes(window, cx);
        cx.emit(OnSizes::Give(at, by));
    }

    fn refuse_sizes(&mut self, why: &'static str, cx: &mut Context<Self>) {
        self.scaling.refused = Some(why);
        cx.notify();
    }

    fn give_sizes_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fold_sizes(window, cx);
        cx.emit(OnSizes::GiveUp);
    }

    /// The row folds away, and gives the keyboard back when it has it.
    fn fold_sizes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scaling.is_open = false;
        let before = self.scaling.before.take();
        if self.scaling.focus.contains_focused(window, cx) {
            window.focus(&before.unwrap_or_else(|| self.focus.clone()), cx);
        }
        cx.notify();
    }

    /// Something else is done: what was tried goes, and the view stays where it is.
    pub fn shut_sizes(&mut self, cx: &mut Context<Self>) {
        if !self.scaling.is_open {
            return;
        }
        self.scaling.is_open = false;
        self.scaling.before = None;
        self.try_sizes(cx);
    }

    /// Nothing is tried any more. The model that is looked at is seen as it was `before`; when another
    /// one was, it is on its way.
    pub fn look_back(&mut self, before: &Pose, is_coming: bool, cx: &mut Context<Self>) {
        self.sizing.tried = None;
        if is_coming {
            // What is on its way was asked for since.
            self.coming = None;
            self.after = None;
            self.is_new = false;
            self.next = Some((self.tab, before.clone()));
            return cx.notify();
        }
        self.follow_tried(cx);
        if self.next.is_none() && self.pose.file == before.file && self.pose.factor == before.factor
        {
            self.pose.come_back(before, moment(cx));
        }
        cx.notify();
    }

    /// Whether it was a key of the row. Enter keeps what is tried from the picture and from the list,
    /// where the models are walked through.
    pub fn sizes_key(
        &mut self,
        pressed: &Keystroke,
        is_in_list: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.scaling.is_open || pressed.modifiers.modified() || self.is_typed(window, cx) {
            return false;
        }
        match pressed.key.as_str() {
            "escape" => self.give_sizes_up(window, cx),
            "enter" if is_in_list || self.focus.is_focused(window) => self.give_sizes(window, cx),
            _ => return false,
        }
        true
    }

    /// The row, over the bar.
    pub(super) fn size_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(whom) = self.scaling.whom.get(self.scaling.at).cloned() else {
            return div().h(px(HEIGHT)).into_any_element();
        };
        let colors = palette(cx);
        let asked = self.scaling.asked();
        let by = asked.ok().flatten();
        let side = match by {
            Some(By::Side(side, _)) => Some(side),
            _ => None,
        };
        // One that is not a length yet may become one.
        let said = whom.said(side);
        let file = match said {
            Some(said) => between(said, length),
            None => "not known yet".to_owned(),
        };
        let gives = said.zip(by).map(|(said, by)| match by {
            By::Times(factor) => between(said.map(|said| said * factor), length),
            By::Side(_, metres) => between([metres / said[1], metres / said[0]], times),
        });
        let words = |id: &'static str, words: String| {
            div()
                .id(id)
                .role(Role::Label)
                .aria_label(words.clone())
                .flex_none()
                .mono(12.0)
                .whitespace_nowrap()
                .child(words)
                .test_support()
        };
        let sum = div()
            .max_w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(7.0))
            .child("File")
            .child(words("size-row-file", file))
            .child(if side.is_some() { "→" } else { "×" })
            .child(self.size_row_field(window, cx))
            .children(gives.is_some().then_some("=").filter(|_| side.is_none()))
            .children(gives.map(|gives| {
                let given = words("size-row-gives", gives);
                div().flex_none().text_color(colors.text).child(given)
            }));
        let about = whom.about();
        let about = div()
            .id("size-row-about")
            .role(Role::Status)
            .aria_label(format!("{}: {about}", whom.name))
            .flex_1()
            .min_w(px(150.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .child(about)
            .test_support();
        let refused = self.scaling.refused.map(|why| {
            div()
                .id("size-row-refused")
                .role(Role::Alert)
                .aria_label(why)
                .w_full()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(colors.fail)
                .child(why)
                .test_support()
        });
        let count = whom.count(by);
        let is_same = matches!(by, Some(By::Times(factor)) if whom.now == Some(factor));
        let correct = match count {
            0 | 1 => "Correct".to_owned(),
            many => format!("Correct {many}"),
        };
        let correct = Button::primary("size-correct", correct)
            .tooltip("Write it in the project (Enter)")
            .disabled(!self.scaling.is_open || by.is_none() || count == 0 || is_same)
            .on_click(cx.listener(|view, _, window, cx| view.give_sizes(window, cx)));
        let end = Button::icon("size-give-up", Icon::Close, "Give up (Escape)")
            .on_click(cx.listener(|view, _, window, cx| view.give_sizes_up(window, cx)));
        div()
            .id("size-row")
            .role(Role::Group)
            .aria_label("Size")
            .key_context(CONTEXT)
            .track_focus(&self.scaling.focus)
            .on_action(cx.listener(|view, _: &WhomBefore, window, cx| {
                view.go_to_whom(view.scaling.at.checked_sub(1), window, cx);
            }))
            .on_action(cx.listener(|view, _: &WhomAfter, window, cx| {
                view.go_to_whom(Some(view.scaling.at + 1), window, cx);
            }))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if view.scaling.is_open && event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.give_sizes_up(window, cx);
                }
            }))
            // A press beside its field leaves the keyboard where it was.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .w_full()
            .min_h(px(HEIGHT))
            // It takes as many lines as it needs.
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.0))
            .gap_y(px(6.0))
            .px(px(10.0))
            .py(px(7.0))
            .border_b_1()
            .border_color(colors.line)
            .ui_text()
            .text_size(px(12.5))
            .text_color(colors.mute)
            .child(self.size_row_whom(cx))
            .child(sum)
            .child(self.size_row_buttons(by, cx))
            .child(about)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(correct)
                    .child(end),
            )
            .children(refused)
            .test_support()
            .into_any_element()
    }

    /// For whom.
    fn size_row_whom(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let names = self.scaling.whom.iter().enumerate();
        let names = names.map(|(at, whom)| SelectOption::new(at.to_string(), whom.name.clone()));
        let view = cx.weak_entity();
        let select = Select::new("size-whom", names, self.scaling.at)
            .compact()
            .width(px(WHOM))
            .on_choose(move |at, window, cx| {
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| view.go_to_whom(Some(at), window, cx));
            });
        div().flex_none().child(select)
    }

    fn size_row_field(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let input = &self.scaling.input;
        let is_refused = self.scaling.refused.is_some();
        let wrong = fade("size-row-wrong", is_refused, HOVER, window, cx);
        let has_keys = input.focus_handle(cx).is_focused(window);
        let lit = fade("size-row-lit", has_keys, HOVER, window, cx);
        let line = mix(colors.field_line, colors.focus_line, lit);
        let text = div().id("size-row-text").w(px(TYPED));
        let text = text_input(text, input, "How many times, or a length", window, cx)
            .child(Input::new(input))
            .test_support();
        div()
            .flex_none()
            .h(px(28.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .rounded(px(7.0))
            .border_1()
            .bg(colors.field)
            .border_color(mix(line, colors.fail, wrong))
            .mono(12.0)
            .text_color(colors.text)
            .child(text)
    }

    /// The usual factors, or the side that a length is for.
    fn size_row_buttons(&self, by: Option<By>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let buttons = match by {
            Some(By::Side(side, _)) => {
                let sides = SIDES.map(|(id, name, _)| (id, name));
                let sides = Segmented::new("size-side", "Side", sides, side);
                sides
                    .on_choose(move |at, _, cx| {
                        // It is what is drawn: it is there.
                        let _ = view.update(cx, |view, cx| {
                            view.scaling.side = at;
                            view.scaling.refused = None;
                            view.try_sizes(cx);
                        });
                    })
                    .into_any_element()
            }
            _ => {
                let factor = match by {
                    Some(By::Times(factor)) => Some(factor),
                    _ => None,
                };
                let is_it = |text: &str| text.parse::<f64>().ok() == factor;
                let at = FACTORS.iter().position(|(text, _)| is_it(text));
                let factors = Segmented::optional("size-times", "Times", FACTORS, at);
                factors
                    .on_choose(move |at, window, cx| {
                        // It is what is drawn: it is there.
                        let _ = view.update(cx, |view, cx| {
                            view.write_in_size_row(FACTORS[at].0.to_owned(), window, cx);
                        });
                    })
                    .into_any_element()
            }
        };
        div().flex_none().child(buttons)
    }

    /// The longest side of the model that is shown, when no model is so large or so small.
    fn strange_size(&self) -> Option<String> {
        use FindingKind::{TooBig, TooSmall};
        let shown = self.shown.as_ref()?;
        let mut findings = shown.facts.findings.iter();
        let is_strange = findings.any(|finding| matches!(finding.kind, TooSmall | TooBig));
        // Another size is tried, or is being written.
        let is_other = self.scaling.is_open || self.pose.factor != Some(shown.factor());
        if !is_strange || is_other || is_script(Path::new(&*shown.file)) {
            return None;
        }
        let size = shown.facts.size_m?;
        let sides = [size.width, size.depth, size.height];
        let longest = sides.iter().position(|side| *side == size.longest())?;
        let read = match sides[longest] < 1e-3 {
            true => "Under 1 mm".to_owned(),
            false => length(sides[longest]),
        };
        Some(format!("{read} {}", SIDES[longest].2))
    }

    /// Says over the picture that its unit may be wrong, and leads to where it is corrected.
    pub(super) fn strange_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let strange = self.strange_size();
        let is_there = strange.is_some();
        if let Some(strange) = strange {
            self.scaling.strange = strange.into();
        }
        let there = fade("size-strange-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        let colors = palette(cx);
        let words = self.scaling.strange.clone();
        let sign = icon(Icon::Warning).flex_none().size(px(14.0));
        let correct = Button::secondary("size-strange-correct", "Correct…")
            .tooltip("Its unit may be wrong (Shift S)")
            .disabled(!is_there)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OnSizes::Open)));
        let card = floating(cx)
            .id("size-strange")
            .role(Role::Status)
            .aria_label(words.clone())
            .items_center()
            .py(px(5.0))
            .pl(px(12.0))
            .pr(px(6.0))
            // What is done on it is not done on the picture.
            .occlude()
            .child(sign.text_color(colors.wait))
            .child(words)
            .child(correct)
            .test_support();
        let card = div().flex().opacity(there).child(card);
        Some(card.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whom(is_folder: bool) -> Whom {
        Whom {
            name: "seats/".into(),
            is_folder,
            files: Arc::new(["chair.glb".into(), "stool.glb".into()].into()),
            apart: 0,
            scripts: 0,
            unknown: 0,
            said: Some([[0.4, 0.5], [0.0, 0.4], [0.6, 0.9], [0.6, 0.9]]),
            now: Some(1.0),
        }
    }

    #[test]
    fn a_factor_or_a_length_is_read() {
        let (folder, models) = (whom(true), whom(false));
        for (text, expected) in [
            ("", Ok(None)),
            ("100", Ok(Some(By::Times(100.0)))),
            (" ×0,01 ", Ok(Some(By::Times(0.01)))),
            ("x 2.54", Ok(Some(By::Times(2.54)))),
            ("0", Err(NOT_A_FACTOR)),
            ("-3", Err(NOT_A_FACTOR)),
            ("inf", Err(NOT_A_FACTOR)),
            ("a lot", Err(NOT_A_SIZE)),
            ("0 cm", Err(NOT_A_SIZE)),
        ] {
            assert_eq!(read(text, 2, &folder), expected, "{text}");
            assert_eq!(read(text, 2, &models), expected, "{text}");
        }
        assert_eq!(read("90 cm", 2, &folder), Err(OF_A_FOLDER));
        assert_eq!(read("90 cm", 2, &models), Ok(Some(By::Side(2, 0.9))));
        assert_eq!(read("90 cm", 1, &models), Err(FLAT));
        assert_eq!(read("900000000 m", 2, &models), Err(TOO_FAR));
    }

    #[test]
    fn who_is_left_out_is_said() {
        let mut whom = whom(true);
        assert_eq!(whom.about(), "2 models, and those added later");
        (whom.apart, whom.scripts, whom.unknown) = (3, 1, 1);
        assert_eq!(
            whom.about(),
            "2 models, and those added later · 3 keep their own size · 1 script says its own size · \
             1 size not known yet"
        );
        // No length without the size of the file.
        assert_eq!(whom.count(Some(By::Side(2, 0.9))), 1);
        assert_eq!(whom.count(Some(By::Times(100.0))), 2);
    }
}
