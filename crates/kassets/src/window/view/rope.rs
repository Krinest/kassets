//! What a part that only pulls is, under `Rope` in the panel: how long and how wide it is, how much it hangs, and what
//! it is tied to, from its start to its end. See `docs/ropes.md`.
//!
//! What holds it is found with the fixings of the model, by the one look that they ask for.

use std::collections::{BTreeSet, HashMap};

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
use super::fixings::{is_in, under_root};
use super::sections::{self, Drawn, Section};
use crate::output;

/// The height of the line of a tie.
const LINE: f32 = 26.0;
/// The ties that are listed at the most, those of all the ropes of the section together: all of them are under
/// `Fixings`, which only lays out those in sight.
const LISTED: usize = 40;
/// The ropes that are said at the most, as a part of a yard may hold hundreds: the others are counted.
const ROPES: usize = 20;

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
    /// `2 m`, or `2 m or 6.03 m`, in the words of `ka inspect`.
    fn place(&self) -> String {
        output::along(self.along, self.also)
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
    /// `Rope`, for a part that is one, or for the ropes that a part holds or that are tied to what it holds. What holds
    /// them comes once it is found, and stays while that is looked for again.
    pub(super) fn rope_section(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let part = self.part_chosen()?;
        let read = self.shown.as_ref()?.read.clone()?;
        let ropes = match read.script.made_of.ropes.get(part) {
            Some(Some(_)) => vec![part],
            _ => ropes_of(&read, part),
        };
        if ropes.is_empty() {
            return None;
        }
        let is_named = ropes != [part];
        let mut ties = 0;
        let mut body = div().flex().flex_col().pb(px(8.0));
        let mut there = Vec::new();
        let more = ropes.len().saturating_sub(ROPES);
        for (at, rope) in ropes.into_iter().take(ROPES).enumerate() {
            let name = is_named.then(|| under_root(&read, rope));
            let (block, listed) =
                self.rope_block(&read, (at, rope, name), &mut ties, window, cx)?;
            body = body.child(block);
            there.extend(listed);
        }
        let more = (more > 0).then(|| {
            let ropes = if more == 1 { "rope" } else { "ropes" };
            let what = format!("and {} more {ropes}", grouped(more as u64));
            says("ropes-more", &what, cx)
        });
        body = body.children(more);
        // Nothing says that the pointer left one that is not there any more.
        self.fixings.over_tie.take_if(|path| !there.contains(path));
        self.fixings.is_rope_drawn = self.sections.is_open(Section::Rope, false);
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

    /// What is said of one rope, the `at`th of the section, under its `name` when the part that is chosen is not that
    /// rope, and the fixings of the ties that are listed. `ties` counts the ties of those before.
    fn rope_block(
        &mut self,
        read: &Loaded,
        (at, part, name): (usize, usize, Option<SharedString>),
        ties: &mut usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Div, Vec<SharedString>)> {
        let model = self.shown.as_ref()?.id();
        let rope = read.script.made_of.ropes.get(part)?.as_ref()?;
        // The first one has the words that a rope alone has.
        let id = |what: &str| -> SharedString {
            match at {
                0 => format!("rope-{what}").into(),
                at => format!("rope-{at}-{what}").into(),
            }
        };
        let length = rope.line.last().map_or(0.0, |it| it[3]);
        let (length, width) = (output::length(length), output::length(rope.width));
        let under = hangs(rope, &read.model.parts[part].world);
        let path = &read.facts.parts[part].path;
        let tied = self.fixings.tied(path, model);
        let is_known = tied.is_some();
        // The ties of the model before stay while this one is looked at: what is free in it is not said of this one.
        let (listed, free) = tied.map_or((&[][..], [false; 2]), |(tied, is_this)| {
            (&tied.ties[..], tied.free.map(|free| free && is_this))
        });
        let room = LISTED.saturating_sub(*ties);
        let more = listed.len().saturating_sub(room);
        let listed: Vec<Tie> = listed.iter().take(room).cloned().collect();

        let name = name.map(|name| pair(id("name"), "Rope", name.to_string(), cx));
        let hangs = (under > 0.0).then(|| {
            let under = format!("{} from a straight line", output::length(under));
            pair(id("hangs"), "Hangs", under, cx)
        });
        let undone: Vec<bool> = listed
            .iter()
            .map(|tie| self.is_undone_by_hand(&tie.fixing))
            .collect();
        // As the title of `Fixings` counts those that are left out.
        let heading = match undone.iter().filter(|was| **was).count() {
            0 => SharedString::from("Tied to"),
            count => format!("Tied to, {} left out", grouped(count as u64)).into(),
        };
        let title = (!listed.is_empty()).then(|| {
            let title = div()
                .id(id("tied"))
                .px(px(SIDE))
                .pt(px(4.0))
                .text_size(px(12.0));
            let title = title
                .aria_label(heading.clone())
                .text_color(palette(cx).mute);
            title.child(heading.clone()).test_support()
        });
        let lines = listed
            .iter()
            .zip(undone)
            .enumerate()
            .map(|(on, (tie, was))| {
                // Chosen as the line of its fixing under `Fixings` is. A fixing between two ropes is in both blocks.
                let is_chosen = self.fixings.chosen() == Some(&tie.fixing);
                let id = ElementId::Name(format!("rope-{at}-tie-{}~on", tie.fixing).into());
                let chosen = fade(id, is_chosen, HOVER, window, cx);
                tie_line(
                    *ties + on,
                    tie,
                    (part, was),
                    (is_chosen, chosen),
                    window,
                    cx,
                )
            });
        let lines: Vec<Div> = lines.collect();
        *ties += lines.len();
        let more = (more > 0).then(|| {
            let what = format!("and {} more, under Fixings", grouped(more as u64));
            says(id("more"), &what, cx)
        });
        // It is right for a rope that hangs, or that is tied by what places its model.
        let [start, end] = free;
        let start = start.then(|| says(id("free-start"), "Free at its start", cx));
        let end = end.then(|| says(id("free-end"), "Free at its end", cx));
        let lines = (!lines.is_empty()).then(|| {
            let list = div().id(id("ties")).role(Role::List);
            list.aria_label(heading).children(lines)
        });
        let held = div()
            .children(start)
            .children(title)
            .children(lines)
            .children(more)
            .children(end);
        let block = div()
            .flex()
            .flex_col()
            .children(name)
            .child(pair(id("length"), "Length", length, cx))
            .child(pair(id("width"), "Width", width, cx))
            .children(hangs)
            .child(presence(id("held"), is_known, held));
        let listed = listed.into_iter().map(|tie| tie.fixing).collect();
        Some((block, listed))
    }
}

/// The ropes that a part holds, however deep, and those that are tied to it or to what it holds, in the order of the
/// parts.
fn ropes_of(read: &Loaded, part: usize) -> Vec<usize> {
    let made_of = &read.script.made_of;
    let is_rope = |at: usize| made_of.ropes.get(at).is_some_and(Option::is_some);
    let mut ropes = BTreeSet::new();
    for fixing in &made_of.fixings {
        let ends = fixing.ends.all();
        if ends.iter().any(|end| is_in(read, end.part, part)) {
            ropes.extend(ends.iter().map(|end| end.part).filter(|end| is_rope(*end)));
        }
    }
    let inside = (0..made_of.ropes.len()).filter(|rope| is_rope(*rope) && is_in(read, *rope, part));
    ropes.extend(inside);
    ropes.into_iter().collect()
}

/// What a rope is tied to, at so many metres: as a line of `Fixings`, it lights what it holds, and a click goes near
/// what is at its other end. `was` is that a hand undid it. `chosen` is whether it is, and how much of its background is
/// there.
fn tie_line(
    at: usize,
    tie: &Tie,
    (rope, was): (usize, bool),
    (is_chosen, chosen): (bool, f32),
    window: &mut Window,
    cx: &mut Context<ModelView>,
) -> Div {
    let colors = palette(cx);
    let place = tie.place();
    let tied = if was { "Was tied to" } else { "Tied to" };
    let label = match &tie.other {
        Some(other) => format!("{tied} {other}, at {place}"),
        None => format!("{tied} what is outside, at {place}"),
    };
    let name = tie.other.clone().unwrap_or_else(|| "outside".into());
    let name = match was {
        true => SharedString::from(format!("was tied to {name}")),
        false => name,
    };
    let id = |part: &str| SharedString::from(format!("rope-tie-{at}{part}"));
    let (gone_to, over) = (tie.fixing.clone(), tie.fixing.clone());
    let line = div()
        .id(ElementId::Name(id("")))
        .role(Role::ListItem)
        .aria_label(label)
        .aria_selected(is_chosen)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(LINE))
        .px(px(SIDE))
        .text_size(px(12.0))
        .cursor_pointer()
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
    let line = sections::keyed(line, &id(""), window, cx);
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
