//! The bar under the picture: the views, the eye level and its three numbers, the sizes, the light,
//! and back to the middle.

use std::borrow::Cow;

use gpui_design_system::{
    Button, Icon, Icons, NumberField, Segmented, Type, look, palette, presence, tipped,
};
use gpui_kit::{
    AnyElement, App, AssetSource, Entity, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Result, SharedString, Styled, Window, div, px,
};
use kassets_render::{EyeLevel, View};

use super::controls::{
    CENTRE_CONTROL, Control, EYE_CONTROL, LIGHT_CONTROL, SIZES_CONTROL, VIEWS_CONTROL,
};
use super::pose::{Act, DISTANCE, FIELD, HEIGHT as EYES, Pose, Scale};
use super::tabs::Id;
use super::view::ModelView;

/// Of each of its two lines. The one of the eye level comes and goes.
pub const HEIGHT: f32 = 46.0;

gpui_kit::assets::icon_assets!(Lucide, [Sun, Focus, LayoutList, Box]);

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

fn words(view: View) -> (&'static str, &'static str) {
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
    div()
        // Each tab has its own: what is being typed does not go from one to the other.
        .id(("eye-fields-of", tab.0))
        .track_focus(focus)
        // It only holds them: a press beside a field leaves the keyboard where it was.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .flex()
        .items_center()
        .gap(px(22.0))
        .h(px(HEIGHT))
        .px(px(12.0))
        .overflow_hidden()
        .border_b_1()
        .border_color(colors.line)
        .ui_text()
        .text_size(px(12.5))
        .text_color(colors.mute)
        .children(fields)
}

/// `pose` is the one of `tab`, and `focus` is around the fields where something is typed.
pub fn bar(
    view: &Entity<ModelView>,
    (tab, pose): (Id, &Pose),
    focus: &FocusHandle,
    has_model: bool,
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
        let views = Segmented::optional("view", "Views", View::ALL.map(words), chosen);
        let views = match View::ALL.iter().position(|view| *view == View::Top) {
            // Nobody looks from right above.
            Some(top) if is_at_eye_level => views.unavailable(top),
            _ => views,
        };
        views.disabled(!has_model).on_choose(move |index, _, cx| {
            view.update(cx, |view, cx| view.act(Act::Look(View::ALL[index]), cx));
        })
    };
    let views = tipped(
        // Room for one of them at least: without any width, the kit asks for images without end.
        div().id("views").min_w(px(80.0)).child(views),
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
    let line = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        // The border of the bar is the last pixel.
        .h(px(HEIGHT - 1.0))
        .px(px(10.0))
        .child(views)
        .child(choice("eye-level", &EYE_CONTROL, is_at_eye_level))
        .child(div().flex_1())
        .child(choice("sizes", &SIZES_CONTROL, pose.has_sizes()))
        .child(button("turn-light", "sun", &LIGHT_CONTROL, true))
        // The eyes always look at the middle.
        .child(button("centre", "focus", &CENTRE_CONTROL, !is_at_eye_level));
    let fields = fields(view, (tab, pose), focus, cx);
    div()
        .flex_none()
        .bg(colors.rail)
        .border_t_1()
        .border_color(colors.line)
        .child(presence("eye-fields", is_at_eye_level && has_model, fields))
        .child(line)
        .into_any_element()
}
