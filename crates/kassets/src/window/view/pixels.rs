//! How the pixels of a texture look from close: the button of the bar that says which way is seen and
//! tries the other one, and what keeps it for the project.
//!
//! What is tried is of the window: it is on every model that is looked at, and in no file. The view
//! asks; the window writes.

use std::rc::Rc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, Icon, changing, fade};
use gpui_kit::{
    AnyElement, App, Context, EventEmitter, InteractiveElement, IntoElement, Keystroke,
    ParentElement, SharedString, Styled, Window, div,
};
use kassets_render::Filter;

use super::ModelView;
use crate::window::bar::{Droppable, Offered, Room};

/// The key that tries the other way.
const KEY: &str = "i";

/// The project is to say that its textures look this way.
#[derive(Clone, Copy)]
pub struct KeepPixels(pub Filter);

impl EventEmitter<KeepPixels> for ModelView {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    /// What the project says.
    project: Filter,
    /// The other way is tried.
    is_tried: bool,
}

impl Pixels {
    pub fn seen(self) -> Filter {
        match self.is_tried {
            true => self.project.other(),
            false => self.project,
        }
    }

    /// What is seen, when it is only tried.
    pub fn tried(self) -> Option<Filter> {
        self.is_tried.then_some(self.seen())
    }

    /// The project says this now. What it said before was all that a try was against.
    fn follow(&mut self, project: Filter) {
        if self.project != project {
            *self = Self {
                project,
                is_tried: false,
            };
        }
    }

    /// The same, and nothing changes in the picture.
    fn say(&mut self, project: Filter) {
        *self = Self {
            project,
            is_tried: self.seen() != project,
        };
    }
}

fn word(filter: Filter) -> &'static str {
    match filter {
        Filter::Smooth => "Smooth",
        Filter::Sharp => "Sharp",
    }
}

impl ModelView {
    /// Something wrote it in the project, or it was just read.
    pub fn pixels_follow(&mut self, project: Filter, cx: &mut Context<Self>) {
        self.pixels.follow(project);
        cx.notify();
    }

    /// What is seen was kept for the project, or that was taken back: it is still what is seen.
    pub fn pixels_were_kept(&mut self, project: Filter, cx: &mut Context<Self>) {
        self.pixels.say(project);
        cx.notify();
    }

    fn turn_pixels(&mut self, cx: &mut Context<Self>) {
        self.pixels.is_tried = !self.pixels.is_tried;
        cx.notify();
    }

    /// Whether it was the key that tries the other way.
    pub(super) fn pixels_key(&mut self, pressed: &Keystroke, cx: &mut Context<Self>) -> bool {
        let is_it = pressed.key == KEY && !pressed.modifiers.modified();
        if is_it {
            self.turn_pixels(cx);
        }
        is_it
    }

    /// In the bar: how the textures are seen now.
    pub(super) fn pixels_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let has_model = self.shown.is_some();
        let (seen, project) = (self.pixels.seen(), self.pixels.project);
        let said = match self.pixels.is_tried {
            true => format!("tried only, the project says {}", project.name()),
            false => format!("click for {}", seen.other().name()),
        };
        let tooltip = format!("{} textures: {said} ({})", word(seen), KEY.to_uppercase());
        let is_small = self.folded().has_no_word();
        let view = cx.weak_entity();
        let button = changing("pixels-said", word(seen), move |name| {
            let button = Button::choice("pixels", name, seen == Filter::Sharp && has_model)
                .tooltip(tooltip)
                .disabled(!has_model)
                .on_click(move |_, _, cx| {
                    // The view draws it: it is there.
                    let _ = view.update(cx, Self::turn_pixels);
                });
            let icon = match seen {
                Filter::Smooth => "blend",
                Filter::Sharp => "grid-2x2",
            };
            match is_small {
                true => button.icon_only(true).leading(Icon::Lucide(icon)),
                false => button,
            }
            .into_any_element()
        });
        div().flex_none().child(button).into_any_element()
    }

    /// Beside it, as long as what is seen is not what the project says.
    pub(super) fn pixels_keep(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Droppable> {
        let is_there = self.shown.is_some() && self.pixels.is_tried;
        let shown = fade("pixels-keep-there", is_there, HOVER, window, cx);
        let folded = self.folded();
        // A line of the menu does not fade.
        if shown <= 0.0 || !is_there && !folded.has_room(Room::Narrowest) {
            return None;
        }
        let filter = self.pixels.seen();
        let tooltip = SharedString::from(match is_there {
            true => format!("Keep for the project: {} textures", filter.name()),
            // It goes away: what is seen is what was kept.
            false => "Keep for the project".to_owned(),
        });
        let button = match folded.word_of_keep() {
            Some(word) => Button::secondary("pixels-keep", word).tooltip(tooltip),
            None => Button::icon("pixels-keep", Icon::Lucide("save"), tooltip),
        };
        let button = button
            .disabled(!is_there)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(KeepPixels(filter))));
        let button = div()
            .flex_none()
            .opacity(shown)
            // It goes away once it is pressed: the keyboard stays where it was.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(button);
        let view = cx.weak_entity();
        let offered = Offered {
            id: "pixels-keep",
            word: "Keep for the project",
            key: SharedString::default(),
            is_on: None,
            why_not: None,
            act: Rc::new(move |_: &mut Window, cx: &mut App| {
                // The view may be closed.
                let _ = view.update(cx, |_, cx| cx.emit(KeepPixels(filter)));
            }),
        };
        Some(Droppable {
            offered,
            button: button.into_any_element(),
            room: Room::Narrowest,
        })
    }
}
