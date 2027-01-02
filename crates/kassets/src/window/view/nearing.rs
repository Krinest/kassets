//! Going near a part where the picture shows it: around what is before it, or under what covers it.

use gpui_design_system::motion::HOVER;
use gpui_design_system::{fade, palette};
use gpui_kit::{
    Context, Div, InteractiveElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;

use super::{ModelView, moment};
use crate::window::pose::roof_line;
use crate::window::said::floating;

#[derive(Default)]
pub(super) struct Nearing {
    /// Gone near before the model had its trees, with what it is held to: done again once they are there,
    /// if the camera is still there.
    unseen: Option<(Bounds, Option<usize>)>,
    /// The name of what covers it, still read while the line goes away.
    roof: SharedString,
}

impl ModelView {
    /// Comes near what is in these bounds, in the space of the model: a part, or a shape of it.
    pub(super) fn come_near(&mut self, part: &Bounds, cx: &mut Context<Self>) {
        self.come_near_held(part, None, cx);
    }

    /// The same for a part held to another, by its place among the parts: that one is not what covers it
    /// while something else does.
    pub(super) fn come_near_held(
        &mut self,
        part: &Bounds,
        held_to: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let at = moment(cx);
        // The pieces that are drawn are not the parts that the trees know.
        let is_whole = self.pieces_framed().is_none();
        let Some(trees) = self.trees().filter(|_| is_whole) else {
            self.pose.come_near(part, at);
            if is_whole {
                self.nearing.unseen = Some((*part, held_to));
                self.grow_trees(cx);
            }
            return;
        };
        self.nearing.unseen = None;
        let under = self.under_now(&trees);
        let count = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let count = count.map_or(0, |read| read.model.parts.len());
        let is_seen = self.is_part_seen();
        let seen: Vec<bool> = (0..count).map(is_seen).collect();
        let is_seen = |part: usize| seen.get(part).copied().unwrap_or(false);
        let sight = |from: Vec3, way: Vec3| {
            let met = under.met((from, way), is_seen);
            met.map(|(_, far)| far as f32)
        };
        if self.pose.come_near_seeing(part, &sight, at) {
            let other = |part: usize| is_seen(part) && Some(part) != held_to;
            let roof = under.first(roof_line(part), other);
            let roof = roof.or_else(|| under.first(roof_line(part), is_seen));
            let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
            let name = read
                .zip(roof)
                .map(|(read, roof)| read.model.parts[roof].name.clone());
            self.nearing.roof = name.unwrap_or_default().into();
        }
    }

    /// Whether the camera went near something before the trees were there to see what is before it.
    pub(super) fn is_near_unseen(&self) -> bool {
        self.nearing.unseen.is_some()
    }

    /// The trees are there: what was gone near without them is seen again, once.
    pub(super) fn near_again(&mut self, cx: &mut Context<Self>) {
        let unseen = self.nearing.unseen.take();
        if let Some((part, held_to)) = unseen.filter(|(part, _)| self.pose.near() == Some(*part)) {
            self.come_near_held(&part, held_to, cx);
        }
    }

    /// The line over the picture while the camera is under what covers a part.
    pub(super) fn under_line(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let is_under = self.pose.is_under();
        let shown = fade("under-there", is_under, HOVER, window, cx);
        if shown <= 0.0 {
            return None;
        }
        let roof = &self.nearing.roof;
        let said = match roof.is_empty() {
            true => "Under a roof".to_owned(),
            false => format!("Under {roof}"),
        };
        let lent = self.pose.is_inside_lent().then(|| {
            div()
                .flex_none()
                .text_color(palette(cx).mute)
                .child("Inside until the camera leaves")
        });
        let card = floating(cx)
            .id("under-said")
            .role(Role::Status)
            .aria_label(said.clone())
            .px(px(8.0))
            .py(px(3.0))
            .gap(px(8.0))
            .items_center()
            .child(div().min_w_0().child(said))
            .children(lent)
            .test_support();
        Some(div().max_w_full().opacity(shown).child(card))
    }
}
