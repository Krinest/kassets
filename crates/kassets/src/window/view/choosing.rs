//! The page where a zone is chosen on the picture: a region that grows from a click, and a brush. It takes the
//! place of the list of the parts. Nothing of it is in the changes until it is done, and then it is one step.
//!
//! What is under the pointer and what is taken are found away from the window, one thing at a time: what the
//! pointer did meanwhile waits together, and of the places it only went over the last one alone. What is taken
//! is a mask over the picture; the model itself only gets the zone once it is done.

use std::mem;
use std::path::Path;
use std::sync::Arc;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{
    Button, Icon, NumberChange, Segmented, Slider, Type, fade, palette, presence, space,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, Keystroke, ParentElement, Pixels, Point, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, black, div, point, px, white,
};
use kassets_core::Model as Geometry;
use kassets_core::changes::{Looks, Target};
use kassets_core::glam::{Mat3, Vec3};
use kassets_core::scripts::is_script;
use kassets_core::zones::{MOST_PLACES, MOST_STEPS, MOST_ZONES, Step, Steps};
use kassets_render::{Draft, Request};

use super::changing::control_line;
use super::panel::HEAD;
use super::{Model, ModelView};
use crate::output::shown;
use crate::window::controls::Click;
use crate::window::said::sentence;
use crate::window::variants::Of;
use crate::window::zoned::{Way, Wish, lock};

/// How far the page comes from.
const SLIDE: f32 = 24.0;
/// What the brush goes from, to and starts at, in shares of the diagonal of the object, and what a key adds
/// to it.
const SIZES: [f64; 3] = [0.005, 0.25, 0.06];
const SIZE_STEP: f64 = 0.01;
/// What a key adds to the reach.
const REACH_STEP: f32 = 0.02;
/// Two places of a stroke are never nearer than this share of its radius: they would change nothing.
const APART: f32 = 0.25;

const WAYS: [(&str, &str); 2] = [("region", "Region"), ("brush", "Brush")];
const DOES: [(&str, &str); 2] = [("add", "Add"), ("less", "Take away")];

const TOO_MANY: &str = "A zone has 1,000 steps and 20,000 places at most.";

pub struct Choosing {
    page: Option<Page>,
    /// Around the controls.
    focus: FocusHandle,
    /// The page that is drawn while it goes away.
    held: Held,
}

/// What the controls show.
#[derive(Clone, Default)]
struct Held {
    title: SharedString,
    is_brush: bool,
    is_less: bool,
    /// From 0 to 1.
    reach: f32,
    /// In metres, and the least and the most there may be.
    size: f64,
    sizes: [f64; 2],
    has_steps: bool,
    trouble: Option<SharedString>,
}

struct Page {
    /// What the model wore when it was opened: the zone is for it.
    of: Of,
    read: u64,
    model: Arc<Geometry>,
    object: String,
    /// The place of the object among the parts.
    on: usize,
    /// The one that is corrected, and what the model looks like without it. None for a new one.
    zone: Option<(Target, Option<Arc<Looks>>)>,
    steps: Vec<Step>,
    /// Those that were taken back, the last one last.
    undone: Vec<Step>,
    /// The number of the stroke whose step is the last one, and may go on.
    stroke: Option<u64>,
    held: Held,
    /// The lines of sight to be followed, in the space of the object at rest.
    asked: Vec<(What, (Vec3, Vec3))>,
    /// The mask is not the one of the steps.
    is_due: bool,
    /// The last thing that was found is a place: a hand that does not stop sees what it does.
    has_looked: bool,
    /// The card was given a mask for the model of this number, or could not take it.
    masked: Option<u64>,
    /// The hand holds the brush, for this stroke, which takes away or adds.
    painting: Option<(u64, bool)>,
    strokes: u64,
    /// How far from the eye the surface under the pointer is. Some of none beside it, and none until it is
    /// known.
    over: Option<Option<f32>>,
    working: Option<Way>,
}

/// What a line of sight is followed for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// The pointer goes over it.
    Over,
    Region,
    /// A place of a stroke, which takes away or adds.
    Stroke(u64, bool),
}

/// What was found away from the window.
enum Found {
    Places(Vec<(What, (Vec3, Vec3), Option<Vec3>)>),
    /// None when the card is not there.
    Mask(Result<Option<Draft>, String>, Option<f32>),
}

impl Page {
    /// So many times a length of the object makes a metre.
    fn unit(&self) -> f32 {
        let world = Mat3::from_mat4(self.model.parts[self.on].world);
        world.determinant().abs().cbrt()
    }

    /// Whether there may be one more place.
    fn has_room(&self) -> bool {
        let there = self.steps.iter().map(|step| step.places().len());
        there.sum::<usize>() < MOST_PLACES
    }

    /// Something is done after the steps that are there. Whether there is room for it.
    fn push(&mut self, step: Step) -> bool {
        if self.steps.len() == MOST_STEPS || !self.has_room() {
            self.held.trouble = Some(TOO_MANY.into());
            return false;
        }
        self.steps.push(step);
        self.undone.clear();
        self.is_due = true;
        true
    }

    fn take(&mut self, what: What, at: Vec3) {
        match what {
            What::Over => {}
            What::Region => {
                self.stroke = None;
                // The first reach of a mesh is the one of any mesh.
                self.push(Step::Region { at, reach: None });
            }
            What::Stroke(stroke, is_less) => {
                if self.stroke == Some(stroke) && self.go_on_with(at) {
                    return;
                }
                let radius = (self.held.size as f32) / self.unit();
                let places = vec![at];
                let is_there = self.push(match is_less {
                    true => Step::Erase { places, radius },
                    false => Step::Paint { places, radius },
                });
                self.stroke = is_there.then_some(stroke);
            }
        }
    }

    /// Adds a place to the last stroke. Whether there is one.
    fn go_on_with(&mut self, at: Vec3) -> bool {
        let has_room = self.has_room();
        let last = self.steps.last_mut();
        let Some(Step::Paint { places, radius } | Step::Erase { places, radius }) = last else {
            return false;
        };
        let is_near = |last: &Vec3| last.distance(at) < *radius * APART;
        if places.last().is_some_and(is_near) {
            return true;
        }
        if has_room {
            places.push(at);
            self.is_due = true;
        } else {
            self.held.trouble = Some(TOO_MANY.into());
        }
        true
    }

    /// The last region: the reach is its own.
    fn region(&mut self) -> Option<&mut Option<f32>> {
        self.steps.iter_mut().rev().find_map(|step| match step {
            Step::Region { reach, .. } => Some(reach),
            _ => None,
        })
    }

    fn reach(&mut self, reach: f32) {
        self.held.reach = reach.clamp(0.0, 1.0);
        let now = self.held.reach;
        if let Some(reach) = self.region() {
            *reach = Some(now);
            self.is_due = true;
        }
    }
}

impl Choosing {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            page: None,
            focus: cx.focus_handle(),
            held: Held::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }

    /// Nothing of what is not done is left.
    pub fn leave(&mut self) {
        self.page = None;
    }

    pub fn is_painting(&self) -> bool {
        let page = self.page.as_ref();
        page.is_some_and(|page| page.painting.is_some())
    }

    /// Whether the keyboard writes in one of its fields.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        // The context of every field of GPUI Kit.
        let is_field = || window.context_stack().iter().any(|it| it.contains("Input"));
        self.is_open() && self.focus.contains_focused(window, cx) && is_field()
    }

    /// What the model wears while one of its zones is corrected.
    pub fn looks(&self) -> Option<&Arc<Looks>> {
        self.page.as_ref()?.zone.as_ref()?.1.as_ref()
    }

    /// Whether a step can be taken back, then done again.
    pub fn history(&self) -> Option<[bool; 2]> {
        let page = self.page.as_ref()?;
        Some([!page.steps.is_empty(), !page.undone.is_empty()])
    }
}

impl ModelView {
    pub fn is_choosing_a_zone(&self) -> bool {
        self.choosing.is_open()
    }

    /// The object that a zone would be chosen on, and the zone that would be corrected. None for a script,
    /// whose author makes a part instead.
    fn zone_place(&self) -> Option<(String, Option<Target>)> {
        let shown = self.shown.as_ref()?;
        let model = &shown.read.as_ref()?.model;
        if is_script(Path::new(&*shown.file)) || self.guesting.is_there() {
            return None;
        }
        let tree = self.parts.tree();
        // Of a model that is one piece, there is nothing to say.
        let only = || {
            let mut pieces = tree.pieces(0);
            let piece = pieces.next()?;
            let is_only = pieces.next().is_none();
            is_only.then(|| tree.target_of(piece))?
        };
        let target = match self.parts.chosen() {
            [] | [0] => only()?,
            [row] => &tree.get(*row)?.target,
            _ => return None,
        };
        let (object, zone) = match target {
            Target::Zone { object, .. } => (object, Some(target.clone())),
            Target::Object(object) | Target::MaterialOf { object, .. } => (object, None),
            Target::Model | Target::Material(_) => return None,
        };
        let mesh = model.parts[model.part_at(object)?].mesh?;
        let shows = model.meshes[mesh].triangle_count() > 0;
        shows.then(|| (object.clone(), zone))
    }

    /// The button that opens the page.
    pub(super) fn zone_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let (object, zone) = self.zone_place()?;
        let is_full = zone.is_none() && self.trials.zones_of(&object).1 >= MOST_ZONES;
        let what = match zone {
            _ if is_full => format!("{MOST_ZONES} zones at most on a model"),
            Some(_) => "Correct the zone (Z)".to_owned(),
            None => "Choose a zone (Z)".to_owned(),
        };
        let button = Button::icon("choose-zone", Icon::Lucide("lasso"), what);
        Some(
            button
                .disabled(is_full)
                .on_click(cx.listener(|view, _, window, cx| {
                    view.choose_zone(window, cx);
                })),
        )
    }

    /// Opens the page. Whether it could be.
    pub(super) fn choose_zone(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((object, zone)) = self.zone_place() else {
            return false;
        };
        if zone.is_none() && self.trials.zones_of(&object).1 >= MOST_ZONES {
            return false;
        }
        let Some((model, of)) = self.shown.as_ref().zip(self.trials.worn()) else {
            return false;
        };
        let read = model.read_id();
        let Some(loaded) = model.read.clone() else {
            return false;
        };
        let Some(on) = loaded.model.part_at(&object) else {
            return false;
        };
        // What is only pointed at is not there.
        self.shut_textures(cx);
        self.trials.finish();
        let around = loaded.model.part_bounds(on);
        let diagonal = around.map_or(1.0, |around| f64::from(around.size().length()));
        let steps = zone.as_ref().and_then(|zone| self.trials.steps_of(zone));
        let steps = steps.map(|steps| steps.list().to_vec()).unwrap_or_default();
        let title = match &zone {
            Some(Target::Zone { zone, .. }) => shown(zone),
            _ => "Zone".to_owned(),
        };
        let looks = |zone: Target| {
            let looks = self.trials.looks_without(&zone);
            (zone, looks)
        };
        let last = steps.iter().rev().find_map(|step| match step {
            Step::Region { reach, .. } => *reach,
            _ => None,
        });
        let mut page = Page {
            of,
            read,
            model: loaded.model.clone(),
            on,
            zone: zone.map(looks),
            is_due: !steps.is_empty(),
            has_looked: false,
            undone: Vec::new(),
            stroke: None,
            held: Held {
                title: title.into(),
                reach: last.unwrap_or(0.5),
                size: diagonal * SIZES[2],
                sizes: [diagonal * SIZES[0], diagonal * SIZES[1]],
                ..Held::default()
            },
            object,
            steps,
            asked: Vec::new(),
            masked: None,
            painting: None,
            strokes: 0,
            over: None,
            working: None,
        };
        page.held.has_steps = !page.steps.is_empty();
        self.choosing.page = Some(page);
        self.zoning.awaited = None;
        if self.parts.on().is_none() {
            // The page is in the panel, which is there for what is chosen.
            let first = self.parts.tree().pieces(0).next();
            self.parts.choose_pieces(first.as_slice());
            self.chose(cx);
        }
        // The keys are those of the picture.
        window.focus(&self.focus, cx);
        self.work_on_zone(cx);
        cx.notify();
        true
    }

    /// Leaves the page: nothing of it is kept.
    pub(super) fn give_zone_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing.leave();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The zone is in the changes, in one step, and is chosen in the list once the model has it.
    fn take_zone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.choosing.page else {
            return;
        };
        let steps = match Steps::new(page.steps.clone()) {
            Ok(steps) => steps,
            // The button is not there without a step.
            Err(_) if page.steps.is_empty() => return,
            Err(why) => {
                page.held.trouble = Some(sentence(why).into());
                return cx.notify();
            }
        };
        let object = page.object.clone();
        let zone = page.zone.as_ref().map(|(zone, _)| zone.clone());
        let is_corrected = zone.is_some();
        let zone = zone.unwrap_or_else(|| {
            let names = self.names_in(&object);
            let mut free = (1..=names.len() + 1).map(|number| format!("Zone {number}"));
            let name = free.find(|name| !names.contains(name));
            Target::Zone {
                object,
                zone: name.unwrap_or_default(),
            }
        });
        self.choosing.leave();
        self.trials.put_zone(&zone, Some(steps));
        // The mask stays over the picture until then.
        self.zoning.awaited = Some(zone);
        self.zoning.is_worn_still = is_corrected;
        self.panel.focus(window, cx);
        cx.notify();
    }

    /// Goes back by a step of the page, or forward. Whether the page is there: the history of the model is not
    /// for the keys then.
    pub(super) fn travel_in_zone(&mut self, is_back: bool, cx: &mut Context<Self>) -> bool {
        let Some(page) = &mut self.choosing.page else {
            return false;
        };
        let (from, to) = match is_back {
            true => (&mut page.steps, &mut page.undone),
            false => (&mut page.undone, &mut page.steps),
        };
        if let Some(step) = from.pop() {
            to.push(step);
            page.stroke = None;
            page.held.trouble = None;
            page.is_due = true;
        }
        self.work_on_zone(cx);
        cx.notify();
        true
    }

    /// The page goes with what it is about, and its mask with it.
    pub(super) fn settle_choosing(&mut self, cx: &mut Context<Self>) {
        let read = self.shown.as_ref().map(Model::read_id);
        let worn = self.trials.worn();
        let is_compared = self.guesting.is_there();
        self.choosing.page.take_if(|page| {
            is_compared || Some(page.read) != read || Some(&page.of) != worn.as_ref()
        });
        let id = self.shown.as_ref().map(Model::id);
        let card = self.card.as_ref();
        let has_mask = id.zip(card).is_some_and(|(id, card)| card.has_draft(id));
        match &mut self.choosing.page {
            None if has_mask && self.zoning.awaited.is_none() => self.drop_mask(),
            None => {}
            Some(page) => {
                // The model was sent again.
                let is_there = id.zip(card).is_some_and(|(id, card)| card.has(id));
                if is_there && !has_mask && page.masked != id && !page.steps.is_empty() {
                    page.masked = id;
                    page.is_due = true;
                    self.work_on_zone(cx);
                }
            }
        }
    }

    /// The same, for a test that asks where the picture has a point.
    #[cfg(test)]
    pub fn line_at(&self, at: Point<Pixels>) -> Option<(Vec3, Vec3)> {
        self.line_under(at)
    }

    /// The line of sight through a point of the window, in the space of the model: where the eye is, and the
    /// way it looks.
    pub(super) fn line_under(&self, at: Point<Pixels>) -> Option<(Vec3, Vec3)> {
        let bounds = self.hand.picture;
        let [width, height] = [bounds.size.width, bounds.size.height].map(f32::from);
        let line = self.cut().map_or(1.0, |cut| cut.line);
        let is_beside = at.x >= bounds.left() + bounds.size.width * line;
        if width < 1.0 || height < 1.0 || is_beside {
            return None;
        }
        let request = self.zone_request(width, height);
        let from = at - bounds.origin;
        Some(request.ray([f32::from(from.x), f32::from(from.y)]))
    }

    /// The same, in the space of the object.
    fn sight(&self, at: Point<Pixels>) -> Option<(Vec3, Vec3)> {
        let page = self.choosing.page.as_ref()?;
        let (eye, way) = self.line_under(at)?;
        // The object is where the picture shows it, which a movement may have moved.
        let id = self.shown.as_ref().map(Model::id);
        let moved = (self.card.as_ref())
            .zip(id)
            .and_then(|(card, id)| card.moved(id, page.on));
        let to_object = moved.unwrap_or(page.model.parts[page.on].world).inverse();
        let line = (
            to_object.transform_point3(eye),
            to_object.transform_vector3(way),
        );
        (line.0.is_finite() && line.1.is_finite()).then_some(line)
    }

    /// The picture of the last image, but for its pixels.
    fn zone_request(&self, width: f32, height: f32) -> Request {
        let (camera, aside) = self.pose.seen(self.now);
        let mut request = Request::new(camera, width as u32, height as u32);
        request.aside = aside + self.cut().map_or(0.0, |cut| cut.host);
        request.growth = self.growth(self.now);
        request
    }

    /// Where the camera looks, which is what the keyboard chooses.
    pub(super) fn zone_middle(&self) -> Point<Pixels> {
        let bounds = self.hand.picture;
        let [width, height] = [bounds.size.width, bounds.size.height].map(f32::from);
        let across = self.zone_request(width, height).aside;
        bounds.center() + point(bounds.size.height * across, px(0.0))
    }

    fn ask_zone(&mut self, what: What, at: Point<Pixels>, cx: &mut Context<Self>) {
        let sight = self.sight(at);
        let (Some(page), Some(sight)) = (&mut self.choosing.page, sight) else {
            return;
        };
        if what == What::Over {
            page.asked.retain(|(asked, _)| *asked != What::Over);
        }
        page.asked.push((what, sight));
        self.work_on_zone(cx);
    }

    /// A click, or the key that does the same, takes the region around it.
    pub(super) fn click_zone(&mut self, click: &Click, cx: &mut Context<Self>) {
        let is_region = |page: &Page| !page.held.is_brush;
        if !click.is_double && self.choosing.page.as_ref().is_some_and(is_region) {
            self.ask_zone(What::Region, click.at, cx);
        }
    }

    /// Whether a press begins a stroke: beside the object, it is for the camera.
    pub(super) fn press_brush(
        &mut self,
        at: Point<Pixels>,
        is_turned: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(page) = &mut self.choosing.page else {
            return false;
        };
        if !page.held.is_brush || page.over == Some(None) {
            return false;
        }
        page.strokes += 1;
        let (stroke, is_less) = (page.strokes, page.held.is_less != is_turned);
        page.painting = Some((stroke, is_less));
        self.ask_zone(What::Stroke(stroke, is_less), at, cx);
        true
    }

    /// The pointer moved with the brush held. Whether it is.
    pub(super) fn drag_brush(
        &mut self,
        at: Point<Pixels>,
        is_held: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(page) = &mut self.choosing.page else {
            return false;
        };
        let Some((stroke, is_less)) = page.painting else {
            return false;
        };
        if !is_held {
            // It was let go where the window could not know.
            page.painting = None;
            return false;
        }
        self.ask_zone(What::Over, at, cx);
        self.ask_zone(What::Stroke(stroke, is_less), at, cx);
        true
    }

    /// Whether the brush was held.
    pub(super) fn lift_brush(&mut self) -> bool {
        let page = self.choosing.page.as_mut();
        page.is_some_and(|page| page.painting.take().is_some())
    }

    /// The pointer goes over the picture.
    pub(super) fn hover_zone(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let page = self.choosing.page.as_ref();
        if page.is_some_and(|page| page.held.is_brush && page.painting.is_none()) {
            self.ask_zone(What::Over, at, cx);
            cx.notify();
        }
    }

    /// Goes on with what is asked, away from the window and one thing at a time: the places, then the mask of
    /// the steps they gave, before the places that came meanwhile.
    fn work_on_zone(&mut self, cx: &mut Context<Self>) {
        let uploader = self.card.as_ref().and_then(|card| card.uploader());
        let Some(page) = &mut self.choosing.page else {
            return;
        };
        if page.working.is_some() || (page.asked.is_empty() && !page.is_due) {
            return;
        }
        let worked = self.zoning.worked(page.read);
        let (model, on) = (page.model.clone(), page.on);
        let is_wanted = Wish::default();
        let still = is_wanted.clone();
        let is_mask = page.is_due && (page.asked.is_empty() || page.has_looked);
        page.has_looked = !is_mask;
        let (asked, steps) = if is_mask {
            page.is_due = false;
            (Vec::new(), Some(page.steps.clone()))
        } else {
            (mem::take(&mut page.asked), None)
        };
        let found = cx.background_spawn(async move {
            let still_wanted = || still.is_there();
            let mut worked = lock(&worked);
            let Some(steps) = steps else {
                let places = asked.into_iter().map(|(what, sight)| {
                    let at = worked.hit(&model, on, sight, &still_wanted);
                    (what, sight, at)
                });
                return Some(Found::Places(places.collect()));
            };
            let covers = worked.draft(&model, on, &steps, &still_wanted)?;
            // It is only looked for when nobody said it.
            let first = steps.iter().rev().find_map(|step| match step {
                Step::Region { at, reach } => Some((*at, *reach)),
                _ => None,
            });
            let reach = first.and_then(|(at, reach)| {
                reach.or_else(|| worked.first_reach(&model, on, at, &still_wanted))
            });
            drop(worked);
            let mask = covers.map_err(str::to_owned).and_then(|covers| {
                let mask = uploader.map(|uploader| uploader.draft(&model, on, &covers));
                mask.transpose().map_err(|error| error.to_string())
            });
            Some(Found::Mask(mask, reach))
        });
        let task = cx.spawn(async move |view, cx| {
            let found = found.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                if let Some(page) = &mut view.choosing.page {
                    page.working = None;
                }
                if let Some(found) = found {
                    view.zone_found(found);
                }
                view.work_on_zone(cx);
                cx.notify();
            });
        });
        page.working = Some(Way::new(is_wanted, task));
    }

    fn zone_found(&mut self, found: Found) {
        let id = self.shown.as_ref().map(Model::id);
        let Some(page) = &mut self.choosing.page else {
            return;
        };
        match found {
            Found::Places(places) => {
                page.held.trouble = None;
                for (what, (from, way), at) in places {
                    if what == What::Over {
                        // The way goes a metre further for the camera.
                        page.over = Some(at.map(|at| (at - from).length() / way.length()));
                    } else if let Some(at) = at {
                        page.take(what, at);
                    }
                }
            }
            Found::Mask(mask, reach) => {
                page.masked = id;
                // A hand may have gone further meanwhile.
                if let Some(reach) = reach.filter(|_| !page.is_due) {
                    page.held.reach = reach;
                }
                let (mask, trouble) = match mask {
                    Ok(mask) => (mask, None),
                    Err(why) => (None, Some(sentence(&why).into())),
                };
                page.held.trouble = trouble.or(page.held.trouble.take());
                if let (Some(id), Some(card)) = (id, &mut self.card)
                    && mask.is_some()
                {
                    card.draft(id, mask);
                }
            }
        }
    }

    /// What a key does while a zone is chosen. The others are for the camera, and none for the parts.
    pub(super) fn zone_key(
        &mut self,
        pressed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let held = pressed.modifiers;
        if held.control || held.platform || self.choosing.is_typed(window, cx) {
            return false;
        }
        let on_picture = self.focus.is_focused(window);
        let middle = self.zone_middle();
        let Some(page) = &mut self.choosing.page else {
            return false;
        };
        let is_brush = page.held.is_brush;
        match pressed.key.as_str() {
            "escape" => self.give_zone_up(window, cx),
            "enter" if on_picture => self.take_zone(window, cx),
            "space" if on_picture && is_brush => {
                page.strokes += 1;
                let what = What::Stroke(page.strokes, page.held.is_less != held.alt);
                self.ask_zone(what, middle, cx);
            }
            "space" if on_picture => self.ask_zone(What::Region, middle, cx),
            "r" => page.held.is_brush = false,
            "b" => page.held.is_brush = true,
            "+" | "=" | "add" if is_brush => page.held.is_less = false,
            "-" | "subtract" if is_brush => page.held.is_less = true,
            key @ ("[" | "]") => {
                let way = if key == "]" { 1.0 } else { -1.0 };
                if is_brush {
                    let [least, most] = page.held.sizes;
                    // The most is a quarter of the diagonal.
                    let step = most / SIZES[1] * SIZE_STEP * way;
                    page.held.size = (page.held.size + step).clamp(least, most);
                } else {
                    let reach = page.held.reach + REACH_STEP * way as f32;
                    page.reach(reach);
                    self.work_on_zone(cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Something of the page is changed by its controls.
    fn set_zone(&mut self, change: impl FnOnce(&mut Page), cx: &mut Context<Self>) {
        if let Some(page) = &mut self.choosing.page {
            change(page);
            self.work_on_zone(cx);
            cx.notify();
        }
    }

    /// The page, over what is under the head of the panel, and how much of it is there.
    pub(super) fn zone_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (f32, Option<AnyElement>) {
        if let Some(page) = &mut self.choosing.page {
            page.held.has_steps = !page.steps.is_empty();
            self.choosing.held = page.held.clone();
        }
        let is_open = self.choosing.is_open();
        let share = fade("zone-page-there", is_open, PANEL, window, cx);
        if share <= 0.0 {
            return (0.0, None);
        }
        let held = self.choosing.held.clone();
        let colors = palette(cx);
        let back = Button::icon("zone-back", Icon::Lucide("arrow-left"), "Back (Escape)")
            .on_click(cx.listener(|view, _, window, cx| view.give_zone_up(window, cx)));
        let head = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(HEAD))
            .px(px(9.0))
            .child(back)
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(held.title.clone()),
            );
        let trouble = div()
            .px(space::SM)
            .py(space::SM)
            .text_size(px(12.0))
            .line_height(px(17.0))
            .text_color(colors.wait)
            .children(held.trouble.clone());
        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(6.0))
            .child(self.zone_ways(&held, window, cx))
            .child(presence(
                "zone-reach-there",
                !held.is_brush,
                reach_line(&held, cx),
            ))
            .child(presence(
                "zone-size-there",
                held.is_brush,
                size_line(&held, cx),
            ))
            .child(presence(
                "zone-trouble-there",
                held.trouble.is_some(),
                trouble,
            ));
        let cancel = Button::secondary("zone-cancel", "Cancel")
            .on_click(cx.listener(|view, _, window, cx| view.give_zone_up(window, cx)));
        let done = Button::primary("zone-done", "Done")
            .tooltip("Done (Enter)")
            .disabled(!held.has_steps || !is_open)
            .on_click(cx.listener(|view, _, window, cx| view.take_zone(window, cx)));
        let foot = div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(px(6.0))
            .p(px(9.0))
            .child(cancel)
            .child(done);
        let page = div()
            .id("zone-page")
            .role(Role::Group)
            .aria_label("Zone")
            .track_focus(&self.choosing.focus)
            .absolute()
            .top_0()
            .left(px((1.0 - share) * SLIDE))
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .bg(colors.side)
            .opacity(share)
            .ui_text()
            .text_color(colors.text)
            .child(head)
            .child(body)
            .child(foot)
            .test_support();
        (share, Some(page.into_any_element()))
    }

    /// How it is chosen, then what the brush does.
    fn zone_ways(&self, held: &Held, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (view, told) = (cx.weak_entity(), cx.weak_entity());
        let ways = Segmented::new(
            "zone-way",
            "How it is chosen",
            WAYS,
            usize::from(held.is_brush),
        )
        .on_choose(move |at, _, cx| {
            // It is what is drawn: it is there.
            let _ = view.update(cx, |view, cx| {
                view.set_zone(|page| page.held.is_brush = at == 1, cx);
            });
        });
        // Alt turns it over for as long as it is held.
        let is_less = held.is_less != window.modifiers().alt;
        let does = Segmented::new(
            "zone-does",
            "What the brush does",
            DOES,
            usize::from(is_less),
        )
        .on_choose(move |at, _, cx| {
            let _ = told.update(cx, |view, cx| {
                view.set_zone(|page| page.held.is_less = at == 1, cx);
            });
        });
        let shown = fade("zone-does-there", held.is_brush, HOVER, window, cx);
        div()
            .flex()
            .items_center()
            .justify_between()
            .px(space::SM)
            .py(px(8.0))
            .child(ways)
            .children((shown > 0.0).then(|| div().opacity(shown).child(does)))
    }

    /// Over the picture: the brush as large as it is on the surface, or where the keyboard chooses.
    pub(super) fn zone_over(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let bounds = self.hand.picture;
        let page = self.choosing.page.as_ref();
        let at = window.mouse_position();
        let right = bounds.right() - px(self.taken(window));
        let is_in = bounds.contains(&at) && at.x < right;
        let is_open = page.is_some();
        let by_keys = is_open && self.focus.is_focused(window) && window.last_input_was_keyboard();
        let far = page
            .filter(|page| page.held.is_brush)
            .and_then(|page| page.over);
        let brush = far.flatten().filter(|_| is_in && !by_keys);
        let cross = fade("zone-cross", by_keys, HOVER, window, cx);
        let ring = brush.zip(page).map(|(far, page)| {
            let height = f32::from(bounds.size.height);
            let camera = self
                .zone_request(f32::from(bounds.size.width), height)
                .camera;
            let high = (camera.field_of_view.to_radians() / 2.0).tan();
            let radius = page.held.size as f32 * height / (2.0 * high * far);
            let from = at - bounds.origin;
            let line = || div().rounded_full().border_1();
            line()
                .id("zone-brush")
                .absolute()
                .left(from.x - px(radius))
                .top(from.y - px(radius))
                .size(px(radius * 2.0))
                // Not colours of the theme: the background of the picture never changes.
                .border_color(black().opacity(0.6))
                .child(line().size_full().border_color(white()))
                .test_support()
        });
        let cross = (cross > 0.0).then(|| {
            let from = self.zone_middle() - bounds.origin;
            let bar = |width: f32, height: f32| {
                div()
                    .absolute()
                    .left(from.x - px(width / 2.0))
                    .top(from.y - px(height / 2.0))
                    .w(px(width))
                    .h(px(height))
            };
            let dark = || black().opacity(0.6);
            div()
                .absolute()
                .inset_0()
                .opacity(cross)
                .child(bar(19.0, 3.0).bg(dark()))
                .child(bar(3.0, 19.0).bg(dark()))
                .child(bar(17.0, 1.0).bg(white()))
                .child(bar(1.0, 17.0).bg(white()))
        });
        if ring.is_none() && cross.is_none() {
            return None;
        }
        let over = div().absolute().inset_0().children(ring).children(cross);
        Some(over.into_any_element())
    }
}

fn reach_line(held: &Held, cx: &mut Context<ModelView>) -> Div {
    let view = cx.weak_entity();
    let hundredths = (f64::from(held.reach) * 1000.0).round() / 10.0;
    let reach = Slider::new("zone-reach", "Reach", hundredths, 0.0..=100.0)
        .written(
            |value| format!("{value:.0} %"),
            |text| text.trim().trim_end_matches('%').trim().parse().ok(),
        )
        .on_change(move |change: NumberChange, _, cx| {
            let reach = (change.value() / 100.0) as f32;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.set_zone(|page| page.reach(reach), cx));
        });
    control_line("Reach", true, reach, cx)
}

/// In centimetres, as large as the ball of the brush is.
fn size_line(held: &Held, cx: &mut Context<ModelView>) -> Div {
    let view = cx.weak_entity();
    let [least, most] = held.sizes.map(|metres| metres * 100.0);
    let size = Slider::new("zone-size", "Size", held.size * 100.0, least..=most)
        .step((most - least) / 200.0)
        .written(
            |value| match value < 1.0 {
                true => format!("{value:.2} cm"),
                false => format!("{value:.1} cm"),
            },
            |text| text.trim().trim_end_matches("cm").trim().parse().ok(),
        )
        .on_change(move |change: NumberChange, _, cx| {
            let metres = change.value() / 100.0;
            let _ = view.update(cx, |view, cx| {
                view.set_zone(|page| page.held.size = metres, cx);
            });
        });
    control_line("Size", true, size, cx)
}
