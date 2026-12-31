//! What a part that only pulls is, under `Rope` in the panel: how long and how wide it is, how much it hangs, and what
//! it is tied to, from its start to its end. See `docs/ropes.md`.
//!
//! What holds it is found with the fixings of the model, by the one look that they ask for.

use std::collections::HashMap;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{CutText, fade, hoverable, palette, presence};
use gpui_kit::{
    Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::ropes::{RopeFacts, hangs};
use kassets_core::solids::grouped;
use kassets_render::Loaded;

use super::ModelView;
use super::breaking::{LABEL, SIDE, pair, says};
use super::changing::metres_read;
use super::fixings::under_root;
use super::sections::{Drawn, Section};

/// The height of the line of a tie.
const LINE: f32 = 26.0;
/// The ties that are listed at the most: all of them are under `Fixings`, which only lays out those in sight.
const LISTED: usize = 40;

/// What holds a rope.
pub(super) struct Tied {
    /// From its start to its end.
    ties: Vec<Tie>,
    /// Whether nothing holds its start, and its end.
    free: [bool; 2],
}

#[derive(Clone)]
struct Tie {
    /// The path of its point.
    fixing: SharedString,
    /// At how many metres from the start, and at how many others when it is as near to them.
    along: f64,
    also: Option<f64>,
    /// The part at its other end. None when that is outside.
    other: Option<SharedString>,
}

impl Tie {
    /// `2.00 m`, or `2.00 m or 6.03 m`.
    fn place(&self) -> String {
        let also = self.also.map(|also| format!(" or {}", metres_read(also)));
        metres_read(self.along) + &also.unwrap_or_default()
    }
}

/// What holds each rope of a model, by the path of its part.
pub(super) fn tied(read: &Loaded, ropes: &[RopeFacts]) -> HashMap<String, Tied> {
    let tied = ropes.iter().map(|rope| {
        let free = rope.free();
        let ties = rope.ties.iter().map(|tie| {
            let ends = read.script.made_of.fixings[tie.row].ends.all().iter();
            let other = ends.enumerate().find(|(end, _)| *end != tie.end);
            Tie {
                fixing: tie.fixing.clone().into(),
                along: tie.along,
                also: tie.also,
                other: other.map(|(_, other)| under_root(read, other.part)),
            }
        });
        let mut ties: Vec<Tie> = ties.collect();
        ties.sort_by(|one, other| one.along.total_cmp(&other.along));
        (rope.path.clone(), Tied { ties, free })
    });
    tied.collect()
}

impl ModelView {
    /// `Rope`, for a part that is one. What holds it comes once it is found, and stays while that is looked for again.
    pub(super) fn rope_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let part = self.part_chosen()?;
        let shown = self.shown.as_ref()?;
        let (read, model) = (shown.read.as_ref()?, shown.id());
        let rope = read.script.made_of.ropes.get(part)?.as_ref()?;
        let length = rope.line.last().map_or(0.0, |it| it[3]);
        let (length, width) = (metres_read(length), metres_read(rope.width));
        let under = hangs(rope, &read.model.parts[part].world);
        let path = &read.facts.parts[part].path;
        let tied = self.fixings.tied(path, model);
        let is_known = tied.is_some();
        // The ties of the model before stay while this one is looked at: what is free in it is not said of this one.
        let (ties, free) = tied.map_or((&[][..], [false; 2]), |(tied, is_this)| {
            (&tied.ties[..], tied.free.map(|free| free && is_this))
        });
        let more = ties.len().saturating_sub(LISTED);
        let ties: Vec<Tie> = ties.iter().take(LISTED).cloned().collect();
        // Nothing says that the pointer left one that is not there any more.
        let is_there = |path: &SharedString| ties.iter().any(|tie| tie.fixing == *path);
        self.fixings.over_tie.take_if(|path| !is_there(path));
        self.fixings.is_rope_drawn = self.sections.is_open(Section::Rope, false);

        let hangs = (under > 0.0).then(|| {
            let under = format!("{} from a straight line", metres_read(under));
            pair("rope-hangs", "Hangs", under, cx)
        });
        let title = (!ties.is_empty()).then(|| {
            let title = div().px(px(SIDE)).pt(px(4.0)).text_size(px(12.0));
            title.text_color(palette(cx).mute).child("Tied to")
        });
        let ties = ties.iter().enumerate().map(|(at, tie)| {
            // Chosen as the line of its fixing under `Fixings` is.
            let is_chosen = self.fixings.chosen() == Some(&tie.fixing);
            let id = ElementId::Name(format!("rope-tie-{}~on", tie.fixing).into());
            let chosen = fade(id, is_chosen, HOVER, window, cx);
            tie_line(at, tie, part, (is_chosen, chosen), cx)
        });
        let ties: Vec<Div> = ties.collect();
        let more = (more > 0).then(|| {
            let what = format!("and {} more, under Fixings", grouped(more as u64));
            says("rope-more", &what, cx)
        });
        // It is right for a rope that hangs, or that is tied by what places its model.
        let [start, end] = free;
        let start = start.then(|| says("rope-free-start", "Free at its start", cx));
        let end = end.then(|| says("rope-free-end", "Free at its end", cx));
        let ties = (!ties.is_empty()).then(|| {
            let list = div().id("rope-ties").role(Role::List);
            list.aria_label("Tied to").children(ties)
        });
        let held = div()
            .children(start)
            .children(title)
            .children(ties)
            .children(more)
            .children(end);
        let body = div()
            .flex()
            .flex_col()
            .pb(px(8.0))
            .child(pair("rope-length", "Length", length, cx))
            .child(pair("rope-width", "Width", width, cx))
            .children(hangs)
            .child(presence("rope-held", is_known, held));
        Some(Drawn {
            section: Section::Rope,
            note: None,
            label: None,
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Rope, cx),
            body: body.into_any_element(),
        })
    }
}

/// What a rope is tied to, at so many metres: as a line of `Fixings`, it lights what it holds, and a click goes near
/// what is at its other end. `chosen` is whether it is, and how much of its background is there.
fn tie_line(
    at: usize,
    tie: &Tie,
    rope: usize,
    (is_chosen, chosen): (bool, f32),
    cx: &mut Context<ModelView>,
) -> Div {
    let colors = palette(cx);
    let place = tie.place();
    let label = match &tie.other {
        Some(other) => format!("Tied to {other}, at {place}"),
        None => format!("Tied to what is outside, at {place}"),
    };
    let name = tie.other.clone().unwrap_or_else(|| "outside".into());
    let id = |part: &str| SharedString::from(format!("rope-tie-{at}{part}"));
    let (gone_to, over) = (tie.fixing.clone(), tie.fixing.clone());
    let line = div()
        .id(ElementId::Name(id("")))
        .role(Role::ListItem)
        .aria_label(label)
        .aria_selected(is_chosen)
        .tab_index(0)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(LINE))
        .px(px(SIDE))
        .text_size(px(12.0))
        .cursor_pointer()
        .focus_visible(|line| line.bg(colors.hover))
        .on_click(cx.listener(move |view, _, _, cx| {
            view.go_to_fixing(&gone_to, Some(rope), cx);
        }))
        .child(
            div()
                .flex_none()
                .min_w(px(LABEL - 8.0))
                .text_color(colors.mute)
                .child(place),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(colors.text)
                .child(CutText::new(id("-name"), name)),
        );
    let line = hoverable(line, move |line, hover| {
        line.bg(colors.hover.opacity(hover))
    });
    let around = div()
        .id(ElementId::Name(id("-around")))
        .bg(colors.sel.opacity(chosen))
        .on_hover(cx.listener(move |view, is_there: &bool, _, cx| {
            view.point_at_tie(&over, *is_there, cx);
        }))
        .child(line)
        .test_support();
    div().child(around)
}
