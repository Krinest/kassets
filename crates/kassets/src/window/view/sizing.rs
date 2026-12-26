//! The numbers of the picture as fields: the length of a side of the model is typed where it is read.
//! The view reads what is typed; the window writes it in the project, once Enter is pressed and only
//! then.
//!
//! The model takes its size at once: the one that is on the card is drawn larger or smaller until its
//! file is read again. When the project cannot say it, the model goes back to the size it had.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use gpui_design_system::follow_theme;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Window,
};
use kassets_core::model::Bounds;
use kassets_core::scripts::is_script;
use kassets_core::sizes::{factor_of_side, in_metres};
use kassets_render::Growth;

use super::scaling::Tried;
use super::{ModelView, moment};
use crate::output::length;
use crate::window::number_in_place::{Asked, NumberField, NumberInPlace, OnAsked};
use crate::window::sizes::{Number, Numbers, times};

/// The width, the depth and the height: the name of each number, what it is called, and the word that
/// goes with its length.
pub(super) const SIDES: [(&str, &str, &str); 3] = [
    ("size-width", "Width", "wide"),
    ("size-depth", "Depth", "deep"),
    ("size-height", "Height", "high"),
];

const NO_LENGTH: &str = "Type a length above 0: 77 cm, 0.8 m or 770 mm.";
const FLAT: &str = "This side has no length in the file: type another one.";
const TOO_FAR: &str = "Kassets cannot give this size to the model.";
const OF_A_SCRIPT: &str = "A script says its own size, in metres: change it there";

/// The project is to say another size of the model that is shown.
pub struct Resize {
    /// The file of the model, from the opened folder.
    pub file: SharedString,
    /// So many times what its file says. None takes away what the project says of this model alone.
    pub factor: Option<f64>,
    /// What was typed, as it is said once it is done.
    pub said: Option<String>,
}

impl EventEmitter<Resize> for ModelView {}

pub struct Sizing {
    /// The keys go through the three numbers.
    stops: [FocusHandle; 3],
    typed: Option<Typed>,
    /// What had the keyboard before the field.
    before: Option<FocusHandle>,
    /// A size is being written: the model that is read meanwhile may be of before.
    is_sent: bool,
    /// The bounds of the pose were computed, and not read.
    is_guessed: bool,
    /// The size that the row of the bar tries.
    pub(super) tried: Option<Tried>,
}

struct Typed {
    side: usize,
    input: Entity<InputState>,
    /// The number and its unit as they were read.
    first: SharedString,
    unit: &'static str,
    refused: Option<&'static str>,
    _typed: Subscription,
}

/// What a field holds.
enum Said {
    /// What was read is still there.
    Same,
    /// The factor it gives, from what the file says, and the length.
    Length(f64, f64),
    Refused(&'static str),
}

/// The three sides, in the order of their numbers.
pub(super) fn sides(bounds: &Bounds) -> [f64; 3] {
    let size = bounds.size();
    [size.x, size.z, size.y].map(f64::from)
}

/// The box of a model that is so many times larger, around its origin.
pub(super) fn as_large(bounds: &Bounds, by: f32) -> Bounds {
    Bounds {
        min: bounds.min * by,
        max: bounds.max * by,
    }
}

impl Sizing {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            stops: [(); 3].map(|()| cx.focus_handle()),
            typed: None,
            before: None,
            is_sent: false,
            is_guessed: false,
            tried: None,
        }
    }

    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        let typed = self.typed.as_ref();
        typed.is_some_and(|typed| typed.input.focus_handle(cx).is_focused(window))
    }

    /// Another model is there.
    pub fn leave(&mut self) {
        self.typed = None;
        self.is_sent = false;
        self.is_guessed = false;
    }

    pub fn is_sent(&self) -> bool {
        self.is_sent
    }

    /// What was tried is being written: the model that is shown stays as it is when it is one of them.
    pub(super) fn keep_tried(&mut self, is_on_it: bool) {
        self.tried = None;
        self.is_sent |= is_on_it;
    }

    /// Whether the bounds that the pose has were only computed. They are read from now on.
    pub fn was_guessed(&mut self) -> bool {
        std::mem::take(&mut self.is_guessed)
    }

    /// The pose has a model in the size that is tried on it.
    pub(super) fn guesses(&mut self) {
        self.is_guessed = true;
    }
}

impl ModelView {
    /// The three sides of the model that is shown, as its file says them.
    fn said_sides(&self) -> Option<[f64; 3]> {
        let shown = self.shown.as_ref()?;
        let bounds = (*shown.ready).as_ref().bounds?;
        Some(sides(&bounds).map(|side| side / shown.factor()))
    }

    fn typed_size(&self, cx: &App) -> Option<Said> {
        let typed = self.sizing.typed.as_ref()?;
        let text = typed.input.read(cx).value();
        if *text.trim() == *typed.first {
            return Some(Said::Same);
        }
        // As the other fields of the window read it.
        let metres = in_metres(&text.replace(',', "."), Some(typed.unit));
        let Some(metres) = metres.filter(|metres| metres.is_finite() && *metres > 0.0) else {
            return Some(Said::Refused(NO_LENGTH));
        };
        let said = self.said_sides()?;
        if said[typed.side] == 0.0 {
            return Some(Said::Refused(FLAT));
        }
        let factor = factor_of_side(said, typed.side, metres);
        Some(factor.map_or(Said::Refused(TOO_FAR), |factor| {
            Said::Length(factor, metres)
        }))
    }

    /// The numbers as they are drawn over the picture.
    pub(super) fn numbers_in_place(&self, cx: &mut Context<Self>) -> Option<Numbers> {
        let shown = self.shown.as_ref()?;
        let said = self.said_sides()?;
        let of_a_script = is_script(Path::new(&*shown.file));
        // Meanwhile the size is typed there.
        let is_tried = self.scaling.is_open();
        let (corrected, is_own) = match &shown.correction {
            Some(correction) => (correction.factor, correction.is_own()),
            None => (1.0, false),
        };
        let now = self.pose.factor.unwrap_or(corrected);
        let new = match self.typed_size(cx) {
            Some(Said::Length(factor, _)) => Some(factor),
            _ => None,
        };
        let field = self.sizing.typed.as_ref().map(|typed| {
            let text = typed.input.read(cx).value();
            let has_unit = text.chars().any(char::is_alphabetic);
            let factor = new.unwrap_or(corrected);
            let file = length(said[typed.side]);
            let is_said = new.is_some() || factor != 1.0;
            (
                typed.input.clone(),
                (!has_unit).then_some(typed.unit),
                is_said.then(|| SharedString::from(format!("File {file} {}", times(factor)))),
                typed.refused,
            )
        });
        let typed = self.sizing.typed.as_ref().map(|typed| typed.side);
        let stops = self.sizing.stops.clone();
        let view = cx.weak_entity();
        let element = move |number: Number, window: &mut Window, cx: &mut App| {
            let side = number.side;
            let (id, name, _) = SIDES[side];
            let view = view.clone();
            let on_asked: OnAsked = Rc::new(move |asked, window: &mut Window, cx: &mut App| {
                // The view draws it: it is there.
                let _ = view.update(cx, |view, cx| view.side_asked(side, asked, window, cx));
            });
            if let Some((input, unit, said, refused)) = &field
                && typed == Some(side)
            {
                let field = NumberField {
                    id,
                    name: name.into(),
                    input,
                    unit: *unit,
                    said: said.clone(),
                    refused: *refused,
                    clears: is_own.then(|| "Take back what this model has of its own".into()),
                    on_asked,
                };
                return field.element(window, cx);
            }
            let is_corrected = corrected != 1.0;
            let tooltip = match (of_a_script, is_corrected) {
                (true, _) => OF_A_SCRIPT.to_owned(),
                (_, true) => format!("{name}, file {}", length(said[side])),
                (_, false) => name.to_owned(),
            };
            let aside = is_corrected && number.is_first && typed.is_none();
            let label = NumberInPlace {
                id,
                name: name.into(),
                text: number.text.into(),
                aside: aside.then(|| times(corrected).into()),
                tooltip: tooltip.into(),
                focus: &stops[side],
                is_closed: of_a_script || is_tried,
                is_following: new.is_some(),
                on_asked,
            };
            label.element(cx)
        };
        Some(Numbers {
            element: Box::new(element),
            typed,
            follow: new.map_or(1.0, |new| new / now),
        })
    }

    fn side_asked(
        &mut self,
        side: usize,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked {
            Asked::Type => self.type_side(side, window, cx),
            Asked::Next => self.type_side((side + 1) % 3, window, cx),
            Asked::Previous => self.type_side((side + 2) % 3, window, cx),
            Asked::GiveUp => self.end_typing(window, cx),
            Asked::Clear => {
                self.end_typing(window, cx);
                self.ask_size(None, None, cx);
            }
        }
    }

    /// The number of a side becomes a field. What was typed in another one is dropped: only Enter
    /// keeps it.
    fn type_side(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else { return };
        if is_script(Path::new(&*shown.file)) {
            return;
        }
        let read = length(sides(self.pose.bounds())[side]);
        let (first, unit) = match read.split_once(' ') {
            Some((number, "m")) => (number, "m"),
            Some((number, _)) => (number, "cm"),
            None => (&*read, "m"),
        };
        let first = SharedString::from(first.to_owned());
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            follow_theme(&mut input, cx);
            input
        });
        let had = window.focused(cx);
        input.update(cx, |input, cx| {
            input.set_value(first.clone(), window, cx);
            input.set_selected_range(0..first.len(), cx);
            input.focus(window, cx);
        });
        let typed = cx.subscribe_in(
            &input,
            window,
            |view: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    if let Some(typed) = &mut view.sizing.typed {
                        typed.refused = None;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => view.size_typed(window, cx),
                // Another window has the keyboard for a while: what is typed stays.
                InputEvent::Blur if window.is_window_active() => {
                    view.sizing.typed = None;
                    cx.notify();
                }
                InputEvent::Blur | InputEvent::Focus => {}
            },
        );
        if self.sizing.typed.is_none() {
            self.sizing.before = had;
        }
        self.sizing.typed = Some(Typed {
            side,
            input,
            first,
            unit,
            refused: None,
            _typed: typed,
        });
        cx.notify();
    }

    fn end_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sizing.typed = None;
        let before = self.sizing.before.take();
        window.focus(&before.unwrap_or_else(|| self.focus.clone()), cx);
        cx.notify();
    }

    /// Enter: the one thing that keeps what is typed.
    fn size_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (said, side) = match (self.typed_size(cx), &self.sizing.typed) {
            (Some(said), Some(typed)) => (said, typed.side),
            _ => return,
        };
        match said {
            Said::Same => self.end_typing(window, cx),
            Said::Length(factor, metres) => {
                let said = format!("{} {}", length(metres), SIDES[side].2);
                self.end_typing(window, cx);
                self.ask_size(Some(factor), Some(said), cx);
            }
            Said::Refused(why) => {
                if let Some(typed) = &mut self.sizing.typed {
                    typed.refused = Some(why);
                }
                cx.notify();
            }
        }
    }

    fn ask_size(&mut self, factor: Option<f64>, said: Option<String>, cx: &mut Context<Self>) {
        if let Some(shown) = &self.shown {
            let file = shown.file.clone();
            cx.emit(Resize { file, factor, said });
        }
    }

    /// The model of this file is to have this size, which is being written: it goes there at once.
    /// None when only the project knows which one it is.
    pub fn expect_size(&mut self, file: &str, factor: Option<f64>, cx: &mut Context<Self>) {
        if self.shows(file) {
            self.sizing.is_sent = true;
            if let Some(factor) = factor {
                self.give_size(factor, cx);
            }
        }
    }

    /// What the project says of the model of this file now. None when it was not written: the model
    /// goes back to the size it had.
    pub fn size_is(&mut self, file: &str, factor: Option<f64>, cx: &mut Context<Self>) {
        if self.shows(file) {
            self.sizing.is_sent = false;
            let read = self.shown.as_ref().map(|shown| shown.factor());
            if let Some(factor) = factor.or(read) {
                self.give_size(factor, cx);
            }
        }
    }

    /// Whether the picture is the one of this file, and of the tab that is shown.
    fn shows(&self, file: &str) -> bool {
        self.next.is_none() && self.shown.as_ref().is_some_and(|it| &*it.file == file)
    }

    /// The model that is shown goes to the size that is tried on it, or back to the one that was read.
    pub(super) fn follow_tried(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown.as_ref().filter(|_| self.next.is_none());
        let factor = shown.and_then(|shown| {
            let bounds = (*shown.ready).as_ref().bounds?;
            Some(Tried::on(self.sizing.tried.as_ref(), bounds, shown).1)
        });
        if let Some(factor) = factor {
            self.give_size(factor, cx);
        }
    }

    fn give_size(&mut self, factor: f64, cx: &mut Context<Self>) {
        if self.pose.factor.is_none_or(|before| before == factor) {
            return;
        }
        let drawn = self.shown.as_ref().and_then(|shown| {
            let bounds = (*shown.ready).as_ref().bounds?;
            Some((bounds, (factor / shown.factor()) as f32))
        });
        let Some((bounds, by)) = drawn else {
            return;
        };
        // From the one that was read: back to its size, it has the very same bounds.
        let bounds = as_large(&bounds, by);
        self.grow(bounds, factor, cx);
        self.sizing.is_guessed = true;
        cx.notify();
    }

    /// The model that is in the picture goes to these bounds, so many times the size of its file.
    pub(super) fn grow(&mut self, bounds: Bounds, factor: f64, cx: &App) {
        self.stay_in_the_reference();
        let by = factor / self.pose.factor.unwrap_or(1.0);
        self.pose.resize(bounds, by as f32, moment(cx));
        self.pose.factor = Some(factor);
    }

    /// The model that is on the card may be the one from before its size was changed.
    pub(super) fn growth(&self, now: Instant) -> Growth {
        let drawn = self.shown.as_ref().and_then(|shown| {
            let bounds = (*shown.ready).as_ref().bounds?;
            Some((bounds, self.pose.factor? / shown.factor()))
        });
        drawn.map_or_else(Growth::default, |(bounds, by)| {
            self.pose.growth(&bounds, by as f32, now)
        })
    }
}
