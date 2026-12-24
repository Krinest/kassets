//! The bar under the picture: the views, the light, and back to the middle.

use std::borrow::Cow;

use gpui_design_system::{Button, Icon, Icons, Segmented, look, palette, tipped};
use gpui_kit::{
    AnyElement, App, AssetSource, Entity, InteractiveElement, IntoElement, ParentElement, Result,
    SharedString, Styled, Window, div, px,
};
use kassets_render::View;

use super::controls::{CENTRE_CONTROL, Control, LIGHT_CONTROL, VIEWS_CONTROL};
use super::pose::Act;
use super::view::ModelView;

pub const HEIGHT: f32 = 46.0;

gpui_kit::assets::icon_assets!(Lucide, [Sun, Focus]);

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

pub fn bar(
    view: &Entity<ModelView>,
    named: Option<View>,
    has_model: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let colors = palette(cx);
    let act = |act: Act| {
        let view = view.clone();
        move |cx: &mut App| view.update(cx, |view, cx| view.act(act, cx))
    };
    let views = {
        let view = view.clone();
        let chosen = named.and_then(|named| View::ALL.iter().position(|view| *view == named));
        Segmented::optional("view", "Views", View::ALL.map(words), chosen)
            .disabled(!has_model)
            .on_choose(move |index, _, cx| {
                view.update(cx, |view, cx| view.act(Act::Look(View::ALL[index]), cx));
            })
    };
    let views = tipped(
        div().id("views").min_w_0().child(views),
        VIEWS_CONTROL.tooltip(),
        f32::from(look().sizes.segmented),
        window,
        cx,
    )
    .into_any_element();
    let button = |id: &'static str, icon: &'static str, control: &Control| {
        let act = act(control.keys[0].1);
        Button::icon(id, Icon::Lucide(icon), control.tooltip())
            .disabled(!has_model)
            .on_click(move |_, _, cx| act(cx))
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(HEIGHT))
        .px(px(10.0))
        .bg(colors.rail)
        .border_t_1()
        .border_color(colors.line)
        .child(views)
        .child(div().flex_1())
        .child(button("turn-light", "sun", &LIGHT_CONTROL))
        .child(button("centre", "focus", &CENTRE_CONTROL))
        .into_any_element()
}
