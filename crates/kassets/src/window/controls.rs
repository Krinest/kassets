//! What the mouse and the keyboard do on the picture.

use std::time::Duration;

use gpui_kit::{
    Bounds, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, ScrollDelta, ScrollEvent,
};
use kassets_render::View;

use super::choice::How;
use super::pose::{Act, Moment, Pose};

/// The degrees the model turns by when the mouse moves by a pixel of the interface.
const TURN: f32 = 0.4;
/// The same for the light.
const LIGHT: f32 = 0.6;
/// The lines that one notch of a wheel gives.
const NOTCH: f32 = 3.0;
/// The pixels of the interface under which a mouse that is held did not move: it is a click.
pub const STILL: f32 = 4.0;
/// The pixels of a trackpad that are as much as a notch.
const TRACKPAD: f32 = 100.0;

/// What the same thing is done with, by the mouse and by the keyboard.
pub struct Control {
    pub name: &'static str,
    pub mouse: &'static [Mouse],
    /// Each as [`stroke`] writes it.
    pub keys: &'static [(&'static str, Act)],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    Drag(MouseButton, With, Drag),
    Wheel,
    DoubleClick,
    /// A button of the bar.
    Button,
}

/// What is held on the keyboard while the mouse drags.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum With {
    Nothing,
    Shift,
    Control,
    Anything,
}

/// What follows the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    Turn,
    Move,
    Light,
}

const IN_THE_MIDDLE: [f32; 2] = [0.0, 0.0];
const CLOSER: Act = Act::Closer {
    steps: 1.0,
    toward: IN_THE_MIDDLE,
};
const FURTHER: Act = Act::Closer {
    steps: -1.0,
    toward: IN_THE_MIDDLE,
};

pub const LIGHT_CONTROL: Control = Control {
    name: "Turn the light",
    mouse: &[
        Mouse::Drag(MouseButton::Left, With::Control, Drag::Light),
        Mouse::Button,
    ],
    keys: &[("l", Act::Light(30.0)), ("shift-l", Act::Light(-30.0))],
};

pub const INSIDE_CONTROL: Control = Control {
    name: "Inside",
    mouse: &[Mouse::Button],
    keys: &[("shift-i", Act::Inside)],
};

pub const CENTRE_CONTROL: Control = Control {
    name: "Centre",
    mouse: &[Mouse::DoubleClick, Mouse::Button],
    keys: &[("0", Act::Centre)],
};

pub const VIEWS_CONTROL: Control = Control {
    name: "Views",
    mouse: &[Mouse::Button],
    keys: &[
        ("1", Act::Look(View::ThreeQuarters)),
        ("2", Act::Look(View::Front)),
        ("3", Act::Look(View::Right)),
        ("4", Act::Look(View::Back)),
        ("5", Act::Look(View::Left)),
        ("6", Act::Look(View::Top)),
    ],
};

pub const EYE_CONTROL: Control = Control {
    name: "Eye level",
    mouse: &[Mouse::Button],
    keys: &[("e", Act::EyeLevel)],
};

pub const SIZES_CONTROL: Control = Control {
    name: "Sizes",
    mouse: &[Mouse::Button],
    keys: &[("s", Act::Sizes)],
};

/// All that is done on the picture. The mouse and the keys are both read from here, so that one
/// does nothing that the other does not.
pub static CONTROLS: [Control; 9] = [
    Control {
        name: "Turn",
        mouse: &[Mouse::Drag(MouseButton::Left, With::Nothing, Drag::Turn)],
        // The camera goes where the arrow points.
        keys: &[
            ("left", Act::Turn(-12.0, 0.0)),
            ("right", Act::Turn(12.0, 0.0)),
            ("up", Act::Turn(0.0, 8.0)),
            ("down", Act::Turn(0.0, -8.0)),
        ],
    },
    Control {
        name: "Move",
        mouse: &[
            Mouse::Drag(MouseButton::Left, With::Shift, Drag::Move),
            Mouse::Drag(MouseButton::Right, With::Anything, Drag::Move),
            Mouse::Drag(MouseButton::Middle, With::Anything, Drag::Move),
        ],
        // Here too: the model goes the other way.
        keys: &[
            ("shift-left", Act::Move(0.06, 0.0)),
            ("shift-right", Act::Move(-0.06, 0.0)),
            ("shift-up", Act::Move(0.0, -0.06)),
            ("shift-down", Act::Move(0.0, 0.06)),
        ],
    },
    Control {
        name: "Closer, further",
        mouse: &[Mouse::Wheel],
        keys: &[
            ("+", CLOSER),
            // The same key without Shift, and the one of the number pad.
            ("=", CLOSER),
            ("add", CLOSER),
            ("-", FURTHER),
            ("subtract", FURTHER),
        ],
    },
    LIGHT_CONTROL,
    INSIDE_CONTROL,
    CENTRE_CONTROL,
    VIEWS_CONTROL,
    EYE_CONTROL,
    SIZES_CONTROL,
];

impl Control {
    /// Its name and its keys, for a button.
    pub fn tooltip(&self) -> String {
        let keys: Vec<String> = self.keys.iter().map(|(key, _)| written(key)).collect();
        format!("{} ({})", self.name, keys.join(", "))
    }

    /// The key that does what its button does, for a line of a menu.
    pub fn key(&self) -> String {
        written(self.keys[0].0)
    }
}

/// A key as a person reads it: `Shift L`.
fn written(key: &str) -> String {
    match key.strip_prefix("shift-") {
        Some(key) => format!("Shift {}", key.to_uppercase()),
        None => key.to_uppercase(),
    }
}

impl Drag {
    fn of(button: MouseButton, modifiers: Modifiers) -> Option<Self> {
        let held = match modifiers {
            Modifiers { control: true, .. } => With::Control,
            Modifiers { shift: true, .. } => With::Shift,
            _ => With::Nothing,
        };
        let mut ways = CONTROLS.iter().flat_map(|control| control.mouse);
        ways.find_map(|way| match *way {
            Mouse::Drag(with, keys, drag)
                if with == button && (keys == held || keys == With::Anything) =>
            {
                Some(drag)
            }
            _ => None,
        })
    }

    /// What a move of the mouse does, in pixels to the right and down, on a picture of that height.
    /// What is held follows the mouse: to the right, the camera goes to the left.
    fn act(self, across: f32, down: f32, height: f32) -> Act {
        match self {
            Self::Turn => Act::Turn(-across * TURN, down * TURN),
            Self::Move => Act::Move(across / height, -down / height),
            Self::Light => Act::Light(across * LIGHT),
        }
    }
}

/// What a key does. None when it is not one of ours.
pub fn of_key(pressed: &Keystroke) -> Option<Act> {
    let pressed = stroke(pressed)?;
    let mut keys = CONTROLS.iter().flat_map(|control| control.keys);
    keys.find_map(|(key, act)| (*key == pressed).then_some(*act))
}

fn stroke(pressed: &Keystroke) -> Option<String> {
    let modifiers = pressed.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform {
        return None;
    }
    // On a French keyboard the digits need Shift: their keys work without it too. That of 6 is
    // the minus.
    let key = match pressed.key.as_str() {
        "agrave" => "0",
        "&" => "1",
        "eacute" => "2",
        "\"" => "3",
        "'" => "4",
        "(" => "5",
        key => key,
    };
    let shift = if modifiers.shift { "shift-" } else { "" };
    Some(format!("{shift}{key}"))
}

/// The notches of a wheel, and whether they are those of a trackpad: small and many.
pub fn notches(delta: ScrollDelta) -> (f32, bool) {
    match delta {
        ScrollDelta::Lines(lines) => (lines.y / NOTCH, false),
        // A wheel that is set to go by pages: one for each notch.
        ScrollDelta::Pages(pages) => (pages.y, false),
        ScrollDelta::Pixels(pixels) => (f32::from(pixels.y) / TRACKPAD, true),
    }
}

/// The hand on the mouse.
#[derive(Default)]
pub struct Hand {
    /// Where the picture is in the window.
    pub picture: Bounds<Pixels>,
    held: Option<Held>,
}

struct Held {
    button: MouseButton,
    drag: Drag,
    /// Where the mouse was last seen.
    at: Point<Pixels>,
    /// What it is if it is released there. None once it moved, and for what only drags.
    click: Option<Click>,
}

/// The left button was pressed and released at the same place.
#[derive(Clone, Copy, Debug)]
pub struct Click {
    pub at: Point<Pixels>,
    pub how: How,
    pub is_double: bool,
}

impl Hand {
    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    pub fn press(&mut self, event: &MouseDownEvent, pose: &mut Pose, at: Moment) {
        let Some(drag) = Drag::of(event.button, event.modifiers) else {
            return;
        };
        if drag != Drag::Light {
            pose.stop(at.now);
        }
        let how = match drag {
            Drag::Turn => Some(How::Alone),
            Drag::Light => Some(How::Also),
            Drag::Move => None,
        };
        self.held = Some(Held {
            button: event.button,
            drag,
            at: event.position,
            click: how.map(|how| Click {
                at: event.position,
                how,
                is_double: event.click_count == 2,
            }),
        });
    }

    pub fn follow(&mut self, event: &MouseMoveEvent, pose: &mut Pose, at: Moment) {
        let Some(held) = &mut self.held else { return };
        if event.pressed_button != Some(held.button) {
            // It was released where the window could not know.
            self.held = None;
            return;
        }
        let moved = event.position - held.at;
        if held.click.is_some() && f32::from(moved.x).hypot(f32::from(moved.y)) < STILL {
            return;
        }
        held.click = None;
        held.at = event.position;
        let height = f32::from(self.picture.size.height).max(1.0);
        let act = held.drag.act(moved.x.into(), moved.y.into(), height);
        pose.act(act, Duration::ZERO, at);
    }

    /// The click it ends, if it did not drag.
    pub fn release(&mut self, event: &MouseUpEvent) -> Option<Click> {
        let held = self.held.take_if(|held| held.button == event.button)?;
        held.click
    }

    /// `aside` is how far the model that is under the pointer is from where the camera puts it.
    pub fn scroll(&mut self, event: &ScrollEvent, pose: &mut Pose, aside: f32, at: Moment) {
        let from_middle = event.position - self.picture.center();
        let height = f32::from(self.picture.size.height).max(1.0);
        let toward = [
            // From the middle of what the camera sees.
            f32::from(from_middle.x) / height - pose.across(at.now) - aside,
            -f32::from(from_middle.y) / height,
        ];
        let (steps, is_smooth) = notches(event.delta);
        let act = Act::Closer { steps, toward };
        // The steps of a trackpad are small and many: they are the motion.
        let over = match is_smooth {
            true => Duration::ZERO,
            false => act.duration(),
        };
        pose.act(act, over, at);
    }
}
