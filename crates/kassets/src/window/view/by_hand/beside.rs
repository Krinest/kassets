//! `Repeat`: as many more of a piece, or of a group, in a line, each with its key. Nothing ties them
//! afterwards. The script runs once for all of them.

use std::collections::HashMap;

use gpui_design_system::{Button, NumberField};
use gpui_kit::{Context, InteractiveElement, IntoElement, ParentElement, Styled, div, px};
use kassets_core::Model;
use kassets_core::by_hand::repeating::{Assembly, repeated_all};
use kassets_core::by_hand::standing::Puts;
use kassets_core::by_hand::writing::Gesture;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::Bounds;

use super::super::ModelView;
use super::super::sections::{Drawn, Section};
use super::super::setting::SIDE;
use super::hand::COMING;
use super::side::named;

/// How many more there may be, and how far apart, in metres.
const MOST: f64 = 50.0;
const FARTHEST: f64 = 100.0;

/// What the panel asks for, from one piece to the next.
#[derive(Clone, Copy)]
pub struct Repeating {
    more: usize,
    gap: f64,
}

impl Default for Repeating {
    fn default() -> Self {
        Self { more: 3, gap: 0.1 }
    }
}

/// Which way the others go, in the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    X,
    Z,
}

impl Along {
    fn way(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Z => Vec3::Z,
        }
    }
}

/// The box around some parts and all that they hold, once `puts` are on the model. None when they show
/// nothing.
pub(super) fn bounds_of(model: &Model, puts: &Puts, pieces: &[usize]) -> Option<Bounds> {
    let moved = puts.moved.iter().map(|put| (put.part, put.world));
    let moved: HashMap<usize, Mat4> = moved.collect();
    // Each part comes after the one that holds it.
    let mut is_in = vec![false; model.parts.len()];
    let mut all: Option<Bounds> = None;
    for (at, part) in model.parts.iter().enumerate() {
        is_in[at] = pieces.contains(&at) || part.parent.is_some_and(|holder| is_in[holder]);
        let Some(mesh) = part.mesh.filter(|_| is_in[at]) else {
            continue;
        };
        let world = moved.get(&at).copied().unwrap_or(part.world);
        for corner in model.meshes[mesh]
            .surfaces
            .iter()
            .flat_map(|it| &it.positions)
        {
            let corner = world.transform_point3(*corner);
            let one = Bounds {
                min: corner,
                max: corner,
            };
            all = Some(all.map_or(one, |all| all.and(one)));
        }
    }
    all
}

impl ModelView {
    /// `Repeat`, for what is chosen: how many more, how far from each other, and which way.
    pub(in crate::window::view) fn repeat_section(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        if !self.is_placing() {
            return None;
        }
        // One that was taken away is not repeated.
        self.chosen_to_place()?.pieces.first()?;
        let Repeating { more, gap } = self.by_hand.repeating;
        let (count, apart) = (cx.weak_entity(), cx.weak_entity());
        let more = NumberField::new("repeat-more", "How many more", more as f64)
            .min(1.0)
            .max(MOST)
            .step(1.0)
            .decimals(0)
            .on_change(move |to, _, cx| {
                // The view may be closed.
                let _ = count.update(cx, |view, cx| {
                    view.by_hand.repeating.more = to.value().round().clamp(1.0, MOST) as usize;
                    cx.notify();
                });
            });
        let gap = NumberField::new("repeat-gap", "How far apart", gap)
            .min(0.0)
            .max(FARTHEST)
            .step(0.01)
            .decimals(3)
            .unit("m")
            .on_change(move |to, _, cx| {
                // The view may be closed.
                let _ = apart.update(cx, |view, cx| {
                    view.by_hand.repeating.gap = to.value();
                    cx.notify();
                });
            });
        let [x, z] = ["repeat-x", "repeat-z"].map(|id| self.by_hand.button(id, cx));
        let body = div()
            .track_focus(&self.by_hand.focuses[1])
            .flex()
            .flex_col()
            .pb(px(6.0))
            .child(named("repeat-more", "More", more, cx))
            .child(named("repeat-gap", "Gap", gap, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(SIDE))
                    .py(px(4.0))
                    .child(along("repeat-x", "Along X", Along::X, cx).track_focus(&x))
                    .child(along("repeat-z", "Along Z", Along::Z, cx).track_focus(&z)),
            );
        Some(Drawn {
            section: Section::Repeat,
            note: None,
            label: None,
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Repeat, cx),
            body: body.into_any_element(),
        })
    }

    /// Puts down so many more of what is chosen, each so many metres from the one before: that is what is left
    /// between the two. Several go as a group, by the box around them all. It is one step.
    pub(super) fn repeat(
        &mut self,
        (more, gap): (usize, f64),
        along: Along,
        cx: &mut Context<Self>,
    ) {
        let done = self.can_add();
        match done.and_then(|()| self.more_of((more, gap), along)) {
            Ok(done) => {
                let from = self.chosen_to_place();
                let from = from.iter().flat_map(|chosen| &chosen.pieces);
                let from: Vec<String> = from.map(|(_, key)| key.clone()).collect();
                // The last group, in the order of the first.
                let last = done.iter().skip(done.len() - from.len());
                let last = last.map(|(key, _)| key.clone()).collect();
                if self.write_gestures(&done, None, false, cx).is_some() {
                    self.by_hand.chooses = Some((from, last));
                    let stays = self.why_stays();
                    self.say_these([None, stays], None, cx);
                }
            }
            Err(why) => {
                // Those that waited to go on from this one cannot either.
                let given_up = self.waiting_given_up();
                self.say_these([Some(why), given_up], None, cx);
            }
        }
    }

    fn more_of(
        &mut self,
        (more, gap): (usize, f64),
        along: Along,
    ) -> Result<Vec<(String, Gesture)>, String> {
        let chosen = self.chosen_to_place().ok_or(COMING)?;
        let placer = self.placer().ok_or(COMING)?;
        let there = self.by_hand.there.as_ref().ok_or(COMING)?;
        let puts = placer.put(there).map_err(|_| self.why_waits())?;
        let file = self.places_file().ok_or(COMING)?;
        let text = self.text_of(&file).ok_or(COMING)?;
        let from = self.places_from().ok_or(COMING)?;
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let read = read.ok_or(COMING)?;
        let parts: Vec<usize> = chosen.pieces.iter().map(|(part, _)| *part).collect();
        let bounds = bounds_of(&read.model, &puts, &parts);
        let long = bounds.map_or(0.0, |bounds| bounds.size().dot(along.way()));
        let way = along.way().as_dvec3() * (f64::from(long) + gap);
        let group = chosen.pieces.iter().map(|(part, key)| {
            let way = placer.way_back(*part)? * way;
            Some((key.clone(), way.to_array()))
        });
        let group: Vec<_> = group.collect::<Option<_>>().ok_or(COMING)?;
        let assembly = Assembly {
            model: &read.model,
            made_of: &read.script.made_of,
            placer: &placer,
            text,
            from: &from,
        };
        // One of several that cannot be repeated leaves them all.
        repeated_all(&assembly, &group, more).map_err(|why| match group.len() {
            1 => why,
            _ => format!("{why}. Nothing is repeated"),
        })
    }
}

fn along(
    id: &'static str,
    label: &'static str,
    along: Along,
    cx: &mut Context<ModelView>,
) -> Button {
    Button::secondary(id, label).on_click(cx.listener(move |view, _, _, cx| {
        let Repeating { more, gap } = view.by_hand.repeating;
        view.repeat((more, gap), along, cx);
    }))
}
