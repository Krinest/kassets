//! The bar under the picture: the views, the eye level and its three numbers, how textures look, the
//! sizes, the light, and back to the middle.

use std::borrow::Cow;

use gpui_design_system::{
    AskedName, Button, Icon, Icons, NumberField, Segmented, Select, SelectOption, Type, look,
    palette, presence, tipped,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AssetSource, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Result, SharedString, Styled, Window, div, px,
};
use kassets_render::{EyeLevel, View};

use super::controls::{
    CENTRE_CONTROL, Control, INSIDE_CONTROL, LIGHT_CONTROL, SIZES_CONTROL, VIEWS_CONTROL,
};
use super::pose::{Act, DISTANCE, FIELD, HEIGHT as EYES, Pose, Scale};
use super::tabs::Id;
use super::view::ModelView;
use super::widths::LEAST_VIEW;

/// Of each of its lines. Those of the eye level, of a size, of the comparison and of a reference come
/// and go.
pub const HEIGHT: f32 = 46.0;

gpui_kit::assets::icon_assets!(
    Lucide,
    [
        Sun,
        LampCeiling,
        Focus,
        Box,
        Bookmark,
        Clapperboard,
        Code,
        LayoutGrid,
        LayoutList,
        Eye,
        EyeOff,
        ScanEye,
        FilePlus,
        Hourglass,
        Package,
        CornerLeftUp,
        Component,
        Star,
        StarFill,
        RotateCcwClock,
        Redo2,
        RotateCcw,
        Undo2,
        ArrowLeft,
        ChevronRight,
        Image,
        Upload,
        RefreshCw,
        PanelRight,
        Columns2,
        Move,
        Ruler,
        Scaling,
        Blend,
        Grid2x2,
        Save,
        ListChecks,
        Lasso,
        Clipboard,
        Target,
        Axis3d,
        Repeat,
        Puzzle
    ]
);

/// How wide the view is for the numbers of the eye level to be on one line. Under the least that the
/// list leaves to it, nothing more is done.
const NUMBERS: f32 = 740.0;
/// The same for what the bar has, at its fullest: a view that is worn, something tried on the model,
/// and the way textures look that is not the one of the project. What gives way first is what keeps
/// that way, then `Before` and the length of the name of the view, the names of the buttons, the views,
/// the points, the word that says how textures look, and at last the sizes, the light and the middle: their
/// keys and the mouse are left.
const WHOLE: f32 = 1225.0;
const KEEP: f32 = 1100.0;
const NAMES: f32 = 950.0;
const VIEWS: f32 = 770.0;
const POINTS: f32 = 555.0;
const WORD: f32 = 515.0;
const LEAST: f32 = 480.0;
/// The letters of the name of a view.
const LETTERS: usize = 18;
const FEW_LETTERS: usize = 13;
/// The width of the menu.
const MENU: f32 = 76.0;

/// What a bar changes when it has no room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Folded {
    /// The numbers are on several lines.
    numbers: bool,
    /// What keeps the way textures look does not say whom it is for.
    whole: bool,
    /// It is an icon, as `Before`, and the name of a view is shorter.
    keep: bool,
    /// The eye level, the sizes and the light of the inside are icons.
    names: bool,
    /// The views are in a menu.
    views: bool,
    /// The points have no button.
    points: bool,
    /// How textures look is said by an icon.
    word: bool,
    /// The sizes, the light and the middle are not there.
    least: bool,
}

impl Folded {
    /// Whether the eye level has no room for its name.
    pub fn has_no_name(self) -> bool {
        self.names
    }

    /// Whether a button that comes and goes has to be small.
    pub fn has_only_icons(self) -> bool {
        self.keep
    }

    /// The same for the one that says how textures look: its word is what is asked of it.
    pub fn has_no_word(self) -> bool {
        self.word
    }

    /// What the button that keeps it says. None when it is an icon.
    pub fn word_of_keep(self) -> Option<&'static str> {
        match (self.keep, self.whole) {
            (true, _) => None,
            (false, true) => Some("Keep"),
            (false, false) => Some("Keep for the project"),
        }
    }

    /// How many letters of the name of a view the button of the eye level shows.
    pub fn letters(self) -> usize {
        match self.keep {
            true => FEW_LETTERS,
            false => LETTERS,
        }
    }

    /// Between two buttons.
    fn gap(self) -> f32 {
        match self {
            Self { least: true, .. } => 0.0,
            Self { names: true, .. } => 2.0,
            Self { keep: true, .. } => 4.0,
            _ => 8.0,
        }
    }

    /// In a view of this width.
    pub fn of(width: f32) -> Self {
        let is_under = |least: f32| width > 0.0 && width < least;
        Self {
            numbers: (LEAST_VIEW..NUMBERS).contains(&width),
            whole: is_under(WHOLE),
            keep: is_under(KEEP),
            names: is_under(NAMES),
            views: is_under(VIEWS),
            points: is_under(POINTS),
            word: is_under(WORD),
            least: is_under(LEAST),
        }
    }
}

/// What the view adds to it.
pub struct Extras {
    /// The button of the eye level, with the views that are kept.
    pub eyes: AnyElement,
    /// What puts the picture in the mode where a hand places the pieces. None for a model without any.
    pub place: Option<Div>,
    /// What keeps the eye level, at the end of its numbers, and the name that is asked over them.
    pub keep: Option<AnyElement>,
    pub asked: AskedName,
    pub before: Option<AnyElement>,
    /// What shows the pieces of a model that breaks.
    pub pieces: Option<AnyElement>,
    /// How textures look, and what keeps it for the project.
    pub keep_pixels: Option<AnyElement>,
    pub pixels: AnyElement,
    /// What shows the points and the pivots.
    pub points: AnyElement,
    pub compare: AnyElement,
    pub is_comparing: bool,
    /// The line of the comparison.
    pub guest: AnyElement,
    /// The button that lists the references of the model.
    pub references: AnyElement,
    pub is_referring: bool,
    /// The row where the size of several models is typed.
    pub sizing: AnyElement,
    pub is_sizing: bool,
    /// The line of the picture that is on the model.
    pub reference: AnyElement,
}

/// The icons of the kit, and those it does not have.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Lucide.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Icons.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Icons.list(path)?;
        paths.extend(Lucide.list(path)?);
        Ok(paths)
    }
}

/// The name of a view, then what its button says.
pub fn words(view: View) -> (&'static str, &'static str) {
    match view {
        View::ThreeQuarters => ("three-quarters", "3/4"),
        View::Front => ("front", "Front"),
        View::Right => ("right", "Right"),
        View::Back => ("back", "Back"),
        View::Left => ("left", "Left"),
        View::Top => ("top", "Top"),
    }
}

/// The three numbers of the eye level. Which one, among them, a field changes.
type Number = fn(&mut EyeLevel) -> &mut f32;

fn fields(
    view: &Entity<ModelView>,
    (tab, pose): (Id, &Pose),
    focus: &FocusHandle,
    (keep, asked): (Option<AnyElement>, AskedName),
    is_folded: bool,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let colors = palette(cx);
    let numbers: [(&str, &str, &str, Scale, Number); 3] = [
        ("eye-height", "Height", "m", EYES, |eyes| &mut eyes.height),
        ("eye-distance", "Distance", "m", DISTANCE, |eyes| {
            &mut eyes.distance
        }),
        ("eye-field", "Field of view", "°", FIELD, |eyes| {
            &mut eyes.field_of_view
        }),
    ];
    let fields = numbers.map(|(id, label, unit, scale, number)| {
        let view = view.clone();
        let value = scale.written(*number(&mut pose.eyes()));
        let field = NumberField::new(id, label, value)
            .min(scale.min)
            .max(scale.max)
            .step(scale.step)
            .decimals(scale.decimals)
            .unit(unit)
            .disabled(!pose.is_at_eye_level())
            .on_change(move |change, _, cx| {
                view.update(cx, |view, cx| {
                    // Typed just before another tab came: it is not for that one.
                    if view.tab() != tab {
                        return;
                    }
                    let mut eyes = view.pose.eyes();
                    *number(&mut eyes) = change.value() as f32;
                    view.act(Act::Eyes(eyes), cx);
                });
            });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(9.0))
            .child(div().whitespace_nowrap().child(label))
            .child(div().w(px(132.0)).child(field))
    });
    let row = div()
        .flex()
        .items_center()
        .gap_x(px(22.0))
        .text_color(colors.mute)
        .when(is_folded, |line| line.flex_wrap().gap_y(px(6.0)))
        .children(fields)
        .children(keep);
    div()
        // Each tab has its own: what is being typed does not go from one to the other.
        .id(("eye-fields-of", tab.0))
        .track_focus(focus)
        // It only holds them: a press beside a field leaves the keyboard where it was.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .flex()
        .items_center()
        .map(|line| match is_folded {
            true => line.w_full().py(px(6.0)),
            false => line.h(px(HEIGHT)),
        })
        .px(px(12.0))
        .overflow_hidden()
        .border_b_1()
        .border_color(colors.line)
        .ui_text()
        .text_size(px(12.5))
        // The field of the name has none of its own.
        .text_color(colors.text)
        .child(div().w_full().max_w(px(NUMBERS)).child(asked.child(row)))
}

/// `pose` is the one of `tab`, and `focus` is around the fields where something is typed.
pub fn bar(
    view: &Entity<ModelView>,
    (tab, pose): (Id, &Pose),
    focus: &FocusHandle,
    (has_model, extras): (bool, Extras),
    folded: Folded,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let colors = palette(cx);
    let act = |act: Act| {
        let view = view.clone();
        move |cx: &mut App| view.update(cx, |view, cx| view.act(act, cx))
    };
    let is_at_eye_level = pose.is_at_eye_level();
    let views = {
        let view = view.clone();
        let chosen = pose
            .named()
            .and_then(|named| View::ALL.iter().position(|view| *view == named));
        let look_from = move |view_named: View, cx: &mut App| {
            view.update(cx, |view, cx| view.act(Act::Look(view_named), cx));
        };
        // Nobody looks from right above.
        let is_there = |view: &View| !is_at_eye_level || *view != View::Top;
        if folded.views {
            let there: Vec<View> = View::ALL.into_iter().filter(is_there).collect();
            let options = there.iter().map(|view| {
                let (key, title) = words(*view);
                SelectOption::new(key, title)
            });
            let chosen = there.iter().position(|view| pose.named() == Some(*view));
            let menu = Select::new("view", options, chosen.unwrap_or(0));
            let menu = menu.compact().width(px(MENU)).disabled(!has_model);
            menu.when(chosen.is_none(), |menu| menu.mixed("Views"))
                .on_choose(move |index, _, cx| look_from(there[index], cx))
                .into_any_element()
        } else {
            let views = Segmented::optional("view", "Views", View::ALL.map(words), chosen);
            let views = match View::ALL.iter().position(|view| !is_there(view)) {
                Some(top) => views.unavailable(top),
                None => views,
            };
            views
                .disabled(!has_model)
                .on_choose(move |index, _, cx| look_from(View::ALL[index], cx))
                .into_any_element()
        }
    };
    let views = tipped(
        // Room for one of them at least: without any width, the kit asks for images without end.
        div()
            .id("views")
            .min_w(px(if folded.views { MENU } else { 80.0 }))
            .child(views),
        VIEWS_CONTROL.tooltip(),
        f32::from(look().sizes.segmented),
        window,
        cx,
    )
    .into_any_element();
    let choice = |id: &'static str, control: &Control, is_on: bool| {
        let act = act(control.keys[0].1);
        Button::choice(id, control.name, is_on && has_model)
            .tooltip(control.tooltip())
            .disabled(!has_model)
            .on_click(move |_, _, cx| act(cx))
    };
    let button = |id: &'static str, icon: &'static str, control: &Control, works: bool| {
        let act = act(control.keys[0].1);
        Button::icon(id, Icon::Lucide(icon), control.tooltip())
            .disabled(!has_model || !works)
            .on_click(move |_, _, cx| act(cx))
    };
    let sizes = choice("sizes", &SIZES_CONTROL, pose.has_sizes());
    let sizes = match folded.names {
        true => sizes.icon_only(true).leading(Icon::Lucide("ruler")),
        false => sizes,
    };
    let inside = choice("inside", &INSIDE_CONTROL, pose.is_inside());
    let inside = match folded.names {
        true => inside.icon_only(true).leading(Icon::Lucide("lamp-ceiling")),
        false => inside,
    };
    let line = div()
        .flex()
        .items_center()
        .gap(px(folded.gap()))
        // The border of the bar is the last pixel.
        .h(px(HEIGHT - 1.0))
        .px(px(if folded.views { 6.0 } else { 10.0 }))
        .child(views)
        .child(extras.eyes)
        .children(extras.place.filter(|_| !folded.least))
        .child(div().flex_1())
        .children(extras.before)
        .when(!folded.points, |line| line.children(extras.pieces))
        .children(extras.keep_pixels)
        .child(extras.pixels)
        .child(extras.compare)
        .child(extras.references)
        .when(!folded.points, |line| line.child(extras.points))
        .when(!folded.least, |line| {
            line.child(sizes)
                .child(inside)
                // The light of the inside has no direction.
                .child(button(
                    "turn-light",
                    "sun",
                    &LIGHT_CONTROL,
                    !pose.is_inside(),
                ))
                // The eyes always look at the middle.
                .child(button("centre", "focus", &CENTRE_CONTROL, !is_at_eye_level))
        });
    let named = (extras.keep, extras.asked);
    let fields = fields(view, (tab, pose), focus, named, folded.numbers, cx);
    div()
        .flex_none()
        .bg(colors.rail)
        .border_t_1()
        .border_color(colors.line)
        .child(presence("size-row-there", extras.is_sizing, extras.sizing))
        .child(presence("guest-row", extras.is_comparing, extras.guest))
        .child(presence(
            "reference-row",
            extras.is_referring,
            extras.reference,
        ))
        .child(presence("eye-fields", is_at_eye_level && has_model, fields))
        .child(line)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    /// The names of the icons that the code of a folder asks for by the file that holds them.
    fn asked(folder: &Path, names: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                asked(&path, names);
            } else {
                let text = fs::read_to_string(&path).unwrap();
                let each = text.split("Icon::Lucide(\"").skip(1);
                names.extend(each.filter_map(|it| Some(it.split_once('"')?.0.to_owned())));
            }
        }
    }

    /// One that is in no list is drawn as nothing, without a word.
    #[test]
    fn every_icon_that_is_asked_for_is_there() {
        let mut names = Vec::new();
        let code = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        asked(&code, &mut names);
        assert!(names.len() > 20, "{names:?}");
        names.sort();
        names.dedup();
        names.retain(|name| {
            let path = Icon::Lucide(name.clone().leak()).path();
            Assets.load(&path).ok().flatten().is_none()
        });
        assert_eq!(names, Vec::<String>::new());
    }
}
