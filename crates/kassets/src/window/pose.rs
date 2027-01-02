//! Where a model is looked at from, and where its light comes from: plain values, which know
//! nothing of a window. The time is given to them.

mod alone;
mod aside;
mod company;
mod growing;
mod kept;
mod near;
mod referred;
mod spread;

use std::time::{Duration, Instant};

use gpui_design_system::motion::{COVER, HOVER, Motion, PANEL};
use gpui_kit::SharedString;
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::{Beside, Camera, Company, EyeLevel, FIELD_OF_VIEW, Light, View};

use alone::Alone;
use aside::Aside;
use growing::Growing;
use near::Near;
pub use near::{Point, roof_line};
use spread::Spread;

/// The distance after one step closer, for a distance of 1.
pub const CLOSER: f32 = 0.87;
// The lengths below are for a model whose corners are at 1 from its middle.
const NEAREST: f32 = 0.1;
const FARTHEST: f32 = 20.0;
/// How far from the middle of the model the target goes, along each axis.
const ASIDE: f32 = 2.0;
/// The least height of the eye above the ground.
const ABOVE_GROUND: f32 = 0.01;
/// How much farther the camera goes for the lines of the sizes and their labels to have room.
const ROOM: f32 = 1.12;
/// The height that the eyes gain when the camera turns up by a radian, at one metre of the model.
const RISE: f32 = 0.4;

/// Something done to a [`Pose`], by the mouse, a key or a button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// The camera goes around the model: to its right, then up, in degrees. At eye level, up is
    /// the height of the eyes.
    Turn(f32, f32),
    /// The model goes to the right, then up, in shares of the height of the picture. Not at eye
    /// level: the eyes look at the middle of the model.
    Move(f32, f32),
    /// The camera comes closer, toward a point of the picture: from its middle to the right, then
    /// up, in shares of its height. At eye level, toward the model.
    Closer {
        steps: f32,
        toward: [f32; 2],
    },
    /// The light goes around the model, in degrees. The one of the inside has no direction.
    Light(f32),
    /// The light of the inside, or the one that has a direction again.
    Inside,
    /// The whole model is in the middle again, from the same side.
    Centre,
    Look(View),
    /// Someone looks at the model, or no longer.
    EyeLevel,
    Eyes(EyeLevel),
    /// Someone looks at the model with these numbers, from this side of it, in degrees, and in the
    /// light of the inside or not.
    From(EyeLevel, f32, bool),
    /// The sizes of the model and something beside it, or no longer.
    Sizes,
}

impl Act {
    /// How long it takes when it is not the hand that leads it.
    pub fn duration(self) -> Duration {
        match self {
            Self::Turn(..) | Self::Move(..) | Self::Closer { .. } | Self::Eyes(_) => HOVER,
            Self::Light(_)
            | Self::Inside
            | Self::Centre
            | Self::Look(_)
            | Self::EyeLevel
            | Self::From(..)
            | Self::Sizes => COVER,
        }
    }
}

/// What the window says of the time.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub now: Instant,
    /// Nothing is animated for this person: everything jumps.
    pub is_calm: bool,
}

/// One of the three numbers of the eye level: its limits, the step of its buttons and its decimals.
pub struct Scale {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: usize,
}

pub const HEIGHT: Scale = Scale {
    min: 0.1,
    max: 10.0,
    step: 0.1,
    decimals: 2,
};
pub const DISTANCE: Scale = Scale {
    min: 0.3,
    max: 100.0,
    step: 0.5,
    decimals: 2,
};
pub const FIELD: Scale = Scale {
    min: 10.0,
    max: 120.0,
    step: 5.0,
    decimals: 0,
};

impl Scale {
    /// The number as it is written.
    pub fn written(&self, value: f32) -> f64 {
        let by = 10_f64.powi(self.decimals as i32);
        (f64::from(value) * by).round() / by
    }

    fn within(&self, value: f32) -> f32 {
        value.clamp(self.min as f32, self.max as f32)
    }
}

/// The view that a model opens with by itself.
const OPENS_WITH: View = View::ThreeQuarters;

/// The camera held by a view or by the hand, away from the eye level.
#[derive(Clone, Copy, Debug)]
struct Free {
    camera: Camera,
    /// The view that is chosen. None once the camera is moved by hand.
    named: Option<View>,
    /// What was done to see what is beside the model too: the distance multiplied, and the target
    /// moved.
    back: (f32, Vec3),
}

/// Someone who looks at the model.
#[derive(Clone, Copy, Debug)]
struct Eyes {
    /// Before they are rounded, for slow moves of the mouse to add up.
    values: EyeLevel,
    yaw: f32,
    named: Option<View>,
}

/// The camera and the light, still or on their way.
#[derive(Clone, Debug)]
pub struct Pose {
    /// The file of the model that was last framed.
    pub file: SharedString,
    /// What the project corrected its size by: the lengths of the camera are for it. None when that is
    /// not known.
    pub factor: Option<f64>,
    bounds: Bounds,
    /// The lowest point of all the shapes a hand gave the model since it was framed: what stands on
    /// the ground stands there, and the ground does not go up with a part.
    ground: f32,
    /// The width of the picture over its height.
    aspect: f32,
    free: Free,
    /// Kept from a model to another, and while nobody looks.
    eyes: Eyes,
    is_at_eye_level: bool,
    has_sizes: bool,
    /// How much of the sizes is there.
    sizes: Motion,
    from: Camera,
    goal: Camera,
    /// From `from`, 0, to `goal`, 1.
    way: Motion,
    /// It goes to a view, or back to the middle. A step by hand stops it, but goes on after
    /// another step.
    is_travel: bool,
    /// The yaw of the light.
    light: Motion,
    /// How much of the light of the inside is there.
    inside: Motion,
    aside: Aside,
    /// Whether all of the model was in the picture before a hand changed its shape.
    was_whole: Option<bool>,
    /// It is on its way to the size that the project gives it.
    growing: Option<Growing>,
    company: Option<Company>,
    /// What is seen alone, and where the camera was before.
    alone: Option<Alone>,
    spread: Spread,
    /// What the camera came near.
    near: Option<Near>,
}

/// Of use once a model is shown.
impl Default for Pose {
    fn default() -> Self {
        let bounds = Bounds {
            min: Vec3::NEG_ONE,
            max: Vec3::ONE,
        };
        let view = OPENS_WITH;
        let camera = Camera::named(view, &bounds, 1.0);
        Self {
            file: SharedString::default(),
            factor: None,
            bounds,
            ground: bounds.min.y,
            aspect: 1.0,
            free: Free {
                camera,
                named: Some(view),
                back: (1.0, Vec3::ZERO),
            },
            eyes: Eyes {
                values: EyeLevel::default(),
                yaw: camera.yaw,
                named: Some(view),
            },
            is_at_eye_level: false,
            has_sizes: false,
            sizes: Motion::settled(0.0),
            from: camera,
            goal: camera,
            way: Motion::settled(1.0),
            is_travel: false,
            light: Motion::settled(Light::default().yaw),
            inside: Motion::settled(0.0),
            aside: Aside::default(),
            was_whole: None,
            growing: None,
            company: None,
            alone: None,
            spread: Spread::default(),
            near: None,
        }
    }
}

impl Pose {
    /// Frames another model at once: from the view that is chosen, or else from the same side. The
    /// eyes stay where they are.
    pub fn show(&mut self, bounds: Bounds) {
        self.forget_near();
        self.growing = None;
        self.alone = None;
        self.gather(false);
        self.bounds = bounds;
        self.ground = bounds.min.y;
        self.was_whole = None;
        self.frame();
        self.goal = self.wanted();
        self.way = Motion::settled(1.0);
        self.place_anew();
    }

    /// The same model has another shape. A view that is chosen is framed again, and a camera held by
    /// the hand stays, but for the ground.
    pub fn reshape(&mut self, bounds: Bounds) {
        self.growing = None;
        self.bounds = bounds;
        self.ground = bounds.min.y;
        self.was_whole = None;
        if self.free.named.is_some() {
            self.frame();
        } else {
            keep_above(self.lowest(), &mut self.free.camera);
        }
        self.goal = self.wanted();
        self.jump();
    }

    /// The same model has another shape, and a hand may still be giving it others: nothing moves
    /// until [`Self::step_back`].
    pub fn hold(&mut self, bounds: Bounds) {
        self.was_whole.get_or_insert(self.is_whole());
        self.aside.keep();
        self.bounds = bounds;
        self.ground = self.ground.min(bounds.min.y);
    }

    /// Whether a hand gives the model other shapes: nothing moves meanwhile.
    fn is_held(&self) -> bool {
        self.was_whole.is_some()
    }

    /// The same model has another shape, for its script is typed: nothing moves.
    pub fn stay(&mut self, bounds: Bounds) {
        self.bounds = bounds;
        self.ground = self.ground.min(bounds.min.y);
    }

    /// The ground is the lowest point of the model as it is now, as when it was framed first: what
    /// was tried before is gone.
    pub fn stand_anew(&mut self) {
        self.ground = self.bounds.min.y;
    }

    /// The height of the ground.
    pub fn ground(&self) -> f32 {
        self.ground
    }

    /// The hand is away. The camera steps back when the model left the picture, from the same side;
    /// otherwise it stays, but for what would cut the model. One that was looked at from close is
    /// not one that left.
    pub fn step_back(&mut self, at: Moment) {
        let Some(was_whole) = self.was_whole.take() else {
            return;
        };
        // The numbers of the eye level say where the eyes are, whatever is seen from there.
        if self.is_at_eye_level || !was_whole || self.is_whole() {
            return self.clear(at);
        }
        self.frame();
        self.travel(COVER, at);
        self.place_again(COVER, at);
    }

    /// The picture has this width over its height. A view that is chosen is framed again.
    pub fn shape(&mut self, aspect: f32) {
        if aspect == self.aspect {
            return;
        }
        self.aspect = aspect;
        if self.free.named.is_some() {
            self.frame();
            self.goal = self.wanted();
        }
    }

    /// Comes from another pose of the same model, instead of jumping where this one is.
    pub fn come_from(&mut self, other: &Self, at: Moment) {
        self.goal = other.camera(at.now);
        self.way = Motion::settled(1.0);
        self.travel(COVER, at);
        let (from, to) = (other.light.value(at.now), self.light.target());
        // By the shortest way round.
        self.light = Motion::settled(to + (from - to + 180.0).rem_euclid(360.0) - 180.0);
        self.light.animate(to, COVER, at.now, at.is_calm);
        let to = self.inside.target();
        self.inside = Motion::settled(other.inside(at.now));
        self.inside.animate(to, COVER, at.now, at.is_calm);
        let to = self.sizes.target();
        self.sizes = Motion::settled(other.sizes(at.now));
        self.sizes.animate(to, PANEL, at.now, at.is_calm);
        self.aside.come_from(&other.aside, at);
    }

    pub fn aspect(&self) -> f32 {
        self.aspect
    }

    pub fn named(&self) -> Option<View> {
        match self.is_at_eye_level {
            true => self.eyes.named,
            false => self.free.named,
        }
    }

    pub fn is_at_eye_level(&self) -> bool {
        self.is_at_eye_level
    }

    /// The numbers of the eye level, as they are written: `ka render`, given what is read in the
    /// window, draws the same.
    pub fn eyes(&self) -> EyeLevel {
        written(self.eyes.values)
    }

    /// The side the eyes are on, in degrees as they are written: from -180 to 180.
    pub fn side(&self) -> f32 {
        let round = |yaw: f32| (yaw * 100.0).round() / 100.0;
        let around = round(self.eyes.yaw).rem_euclid(360.0);
        round(if around > 180.0 {
            around - 360.0
        } else {
            around
        })
    }

    /// Whether someone looks at the model with these numbers, as they are written, from this side and
    /// in this light.
    pub fn looks_from(&self, eyes: &EyeLevel, yaw: f32, is_inside: bool) -> bool {
        self.is_at_eye_level
            && self.eyes() == written(*eyes)
            && is_same_side(self.eyes.yaw, yaw)
            && self.is_inside() == is_inside
    }

    pub fn has_sizes(&self) -> bool {
        self.has_sizes
    }

    /// How much of the sizes is there, from 0 to 1.
    pub fn sizes(&self, now: Instant) -> f32 {
        self.sizes.value(now)
    }

    /// What is beside the model, with its sizes.
    pub fn beside(&self, now: Instant) -> Option<Beside> {
        let shown = self.sizes(now);
        (shown > 0.0).then(|| Beside {
            shown,
            ..self.stands_beside(now)
        })
    }

    pub fn bounds(&self) -> &Bounds {
        &self.bounds
    }

    /// The one of the user. The picture has the one of [`Self::seen`].
    pub fn camera(&self, now: Instant) -> Camera {
        if let Some(camera) = self.waiting(now) {
            return camera;
        }
        // To the last bit once it is there.
        if !self.way.is_running(now) {
            return self.goal;
        }
        let share = self.way.value(now);
        let (from, to) = (&self.from, &self.goal);
        let between = |from: f32, to: f32| from + (to - from) * share;
        let mut camera = Camera {
            target: from.target.lerp(to.target, share),
            yaw: between(from.yaw, to.yaw),
            pitch: between(from.pitch, to.pitch),
            distance: between(from.distance.ln(), to.distance.ln()).exp(),
            field_of_view: between(from.field_of_view, to.field_of_view),
        };
        // The eyes of someone may be lower than what is kept for a large model.
        let lowest = self.lowest().min(from.eye().y).min(to.eye().y);
        keep_above(lowest, &mut camera);
        camera
    }

    pub fn light(&self, now: Instant) -> Light {
        Light {
            yaw: self.light.value(now),
            ..Light::default()
        }
    }

    /// Whether the light is the one of the inside, or about to be.
    pub fn is_inside(&self) -> bool {
        self.inside.target() > 0.0
    }

    /// How much of it is there, from 0 to 1.
    pub fn inside(&self, now: Instant) -> f32 {
        self.inside.value(now)
    }

    /// Whether another picture is needed after this one.
    pub fn is_moving(&self, now: Instant) -> bool {
        let is_running = |motion: &Motion| motion.is_running(now);
        [&self.way, &self.light, &self.inside, &self.sizes]
            .into_iter()
            .any(is_running)
            || self.is_growing()
            || self.aside.is_moving(now)
    }

    /// The camera stays where it is now. At eye level it goes on: it is not held by the hand, but
    /// by the three numbers.
    pub fn stop(&mut self, now: Instant) {
        if self.way.is_running(now) && !self.is_at_eye_level {
            let mut camera = self.camera(now);
            // On its way back from the eye level: the model stays as large in the picture.
            let seen = |field: f32| (field.to_radians() / 2.0).tan();
            if camera.field_of_view != FIELD_OF_VIEW {
                camera.distance *= seen(camera.field_of_view) / seen(FIELD_OF_VIEW);
                camera.field_of_view = FIELD_OF_VIEW;
                keep_above(self.lowest(), &mut camera);
            }
            camera.distance *= self.aside.back(now);
            self.aside.hold(now);
            self.goal = camera;
            self.way = Motion::settled(1.0);
            self.free.camera = camera;
            self.free.named = None;
        }
    }

    /// Does it over that time: none when the hand leads.
    pub fn act(&mut self, act: Act, over: Duration, at: Moment) {
        if !matches!(act, Act::Light(_)) {
            self.free_camera(at);
        }
        if matches!(act, Act::Inside | Act::From(..)) {
            self.keep_light();
        }
        if matches!(
            act,
            Act::Centre | Act::Look(_) | Act::EyeLevel | Act::From(..)
        ) {
            self.leave_near(at);
        }
        match act {
            Act::Light(degrees) => self.turn_light(degrees, over, at),
            Act::Inside => self.light_inside(!self.is_inside(), over, at),
            Act::EyeLevel => self.change_level(over, at),
            Act::From(values, yaw, is_inside) => {
                self.light_inside(is_inside, over, at);
                self.look_from(values, yaw, over, at);
            }
            Act::Sizes => self.change_sizes(over, at),
            _ if self.is_at_eye_level => self.act_at_eye_level(act, over, at),
            Act::Look(view) => {
                self.free.named = Some(view);
                self.frame();
                self.travel(over, at);
                self.place_framed(over, at);
            }
            Act::Centre => {
                self.frame();
                self.travel(over, at);
                self.place_framed(over, at);
            }
            Act::Turn(..) | Act::Move(..) | Act::Closer { .. } => self.step(act, over, at),
            // Kept for when someone looks.
            Act::Eyes(values) => self.eyes.values = within(values),
        }
    }

    fn turn_light(&mut self, degrees: f32, over: Duration, at: Moment) {
        // Nobody would see it turn.
        if self.is_inside() {
            return;
        }
        if over.is_zero() || !self.light.is_running(at.now) {
            self.light = Motion::settled(self.light.value(at.now) % 360.0);
        }
        // Two presses of a key are two steps, however fast.
        let to = self.light.target() + degrees;
        self.light.animate(to, over, at.now, at.is_calm);
    }

    /// The direction of the other light stays as it is.
    fn light_inside(&mut self, is_inside: bool, over: Duration, at: Moment) {
        let to = f32::from(u8::from(is_inside));
        if self.inside.target() != to {
            self.inside.animate(to, over, at.now, at.is_calm);
        }
    }

    /// Goes to the eye level from the side that is seen, or back to where the camera was.
    fn change_level(&mut self, over: Duration, at: Moment) {
        self.is_at_eye_level = !self.is_at_eye_level;
        if self.is_at_eye_level {
            self.eyes.yaw = self.free.camera.yaw;
            // Nobody looks from right above, where the front is at the bottom of the picture.
            self.eyes.named = match self.free.named {
                Some(View::Top) => Some(View::Front),
                named => named,
            };
        }
        self.travel(over, at);
        self.place_again(over, at);
    }

    /// The numbers are those of a view that is kept: they are not brought back to the limits of the
    /// fields, which a view written by hand may pass.
    fn look_from(&mut self, values: EyeLevel, yaw: f32, over: Duration, at: Moment) {
        let mut sides = View::ALL.into_iter().filter(|view| *view != View::Top);
        self.is_at_eye_level = true;
        self.eyes = Eyes {
            values,
            yaw,
            named: sides.find(|view| is_same_side(view.yaw(), yaw)),
        };
        self.travel(over, at);
        self.place_again(over, at);
    }

    /// The camera steps back for what is beside the model to be seen, or comes forward again. What
    /// was done by hand meanwhile stays.
    fn change_sizes(&mut self, over: Duration, at: Moment) {
        self.has_sizes = !self.has_sizes;
        let to = f32::from(u8::from(self.has_sizes));
        let fade = over.min(PANEL);
        self.sizes.animate(to, fade, at.now, at.is_calm);
        if self.free.named.is_some() {
            self.frame();
        } else {
            let now = &self.free.camera;
            let mut camera = *now;
            let mut back = (1.0, Vec3::ZERO);
            if self.has_sizes {
                let aspect = self.part_of(self.aspect);
                let framed = self.framed(now.yaw, now.pitch, aspect);
                camera.target = framed.target;
                camera.distance = framed.distance.max(now.distance);
                back = (camera.distance / now.distance, camera.target - now.target);
            } else {
                camera.distance /= self.free.back.0;
                camera.target = self.near_the_model(camera.target - self.free.back.1);
            }
            keep_above(self.lowest(), &mut camera);
            self.free.camera = camera;
            self.free.back = back;
        }
        self.travel(over, at);
        self.place_again(over, at);
    }

    fn act_at_eye_level(&mut self, act: Act, over: Duration, at: Moment) {
        let mut eyes = self.eyes;
        let mut is_travel = false;
        match act {
            Act::Turn(across, above) => {
                eyes.yaw += across;
                eyes.values.height += above.to_radians() * eyes.values.distance * RISE;
                if across != 0.0 {
                    eyes.named = None;
                }
            }
            Act::Closer { steps, .. } => eyes.values.distance *= CLOSER.powf(steps),
            Act::Eyes(values) => eyes.values = values,
            Act::Look(View::Top) | Act::Move(..) | Act::Centre => return,
            Act::Look(view) => {
                eyes.yaw = Camera::named(view, &self.bounds, self.aspect).yaw;
                eyes.named = Some(view);
                is_travel = true;
            }
            Act::Light(_) | Act::Inside | Act::EyeLevel | Act::From(..) | Act::Sizes => {
                unreachable!("done by its own")
            }
        }
        eyes.values = within(eyes.values);
        self.eyes = eyes;
        if is_travel {
            self.travel(over, at);
            return self.place_framed(over, at);
        }
        self.glide(over, at);
        let goal = self.wanted();
        if over.is_zero() && self.way.is_running(at.now) {
            // It is still coming: it arrives where the hand leads.
            self.goal = goal;
        } else if goal != self.goal {
            self.go(goal, over, at);
            self.is_travel = false;
        }
    }

    /// Moves the camera by hand.
    fn step(&mut self, act: Act, over: Duration, at: Moment) {
        if self.is_travel || over.is_zero() {
            self.stop(at.now);
        }
        if !self.way.is_running(at.now) {
            self.goal.yaw %= 360.0;
        }
        // From where it is seen, which the hand takes with it.
        let back = self.aside.back(at.now);
        let mut goal = self.goal;
        goal.distance *= back;
        let start = goal;
        let [right, up, _] = goal.axes();
        // The height of what is seen at one metre.
        let seen = 2.0 * (goal.field_of_view.to_radians() / 2.0).tan();
        match act {
            Act::Turn(across, above) => {
                goal.yaw += across;
                goal.pitch = (goal.pitch + above).min(90.0);
            }
            Act::Move(across, above) => {
                goal.target -= (right * across + up * above) * seen * goal.distance;
            }
            Act::Closer { steps, toward } => {
                let radius = radius(&self.around());
                // A view may be farther than that, in a narrow window.
                let nearest = (radius * NEAREST).min(goal.distance);
                let farthest = (radius * FARTHEST).max(goal.distance);
                let distance = (goal.distance * CLOSER.powf(steps)).clamp(nearest, farthest);
                // What is under the pointer, at the distance of the target, stays under it.
                let [across, above] = toward.map(|share| share * seen * (goal.distance - distance));
                goal.target += right * across + up * above;
                goal.distance = distance;
            }
            _ => unreachable!("not a step"),
        }
        goal.target = self.near_the_model(goal.target);
        keep_above(self.lowest(), &mut goal);
        if goal != start {
            self.leave_near(at);
            self.from.distance *= back;
            self.goal.distance *= back;
            self.aside.hold(at.now);
            self.free.camera = goal;
            self.free.named = None;
            self.go(goal, over, at);
            self.is_travel = false;
        }
    }

    /// Goes to where the camera has to be.
    fn travel(&mut self, over: Duration, at: Moment) {
        let goal = self.wanted();
        if goal == self.goal {
            return;
        }
        self.go(goal, over, at);
        // By the shortest way round.
        let turn = self.from.yaw - goal.yaw;
        self.from.yaw = goal.yaw + (turn + 180.0).rem_euclid(360.0) - 180.0;
        self.is_travel = true;
    }

    fn go(&mut self, goal: Camera, over: Duration, at: Moment) {
        self.from = self.camera(at.now);
        self.stop_waiting();
        self.goal = goal;
        self.way = Motion::settled(0.0);
        self.way.animate(1.0, over, at.now, at.is_calm);
    }

    fn wanted(&self) -> Camera {
        if !self.is_at_eye_level {
            return self.free.camera;
        }
        // The same as `ka render --view eye-level`.
        let eyes = self.eyes();
        Camera::at_eye_level_over(
            self.ground,
            &self.bounds,
            self.eyes.yaw,
            eyes.height,
            eyes.distance,
            eyes.field_of_view,
        )
    }

    /// Puts the whole model in the middle: from the view that is chosen, or else from the same
    /// side.
    fn frame(&mut self) {
        (self.free.camera, self.free.back) = self.framed_in(self.aspect);
    }

    /// The same for a picture of that shape, and what is done in it for what is beside the model.
    fn framed_in(&self, aspect: f32) -> (Camera, (f32, Vec3)) {
        let Camera { yaw, pitch, .. } = self.free.camera;
        let (both, aspect) = (self.both(), self.part_of(aspect));
        let mut camera = match self.free.named {
            // The same as `ka render --view`: nothing is changed in it.
            Some(view) => Camera::named(view, &both, aspect),
            None => Camera::framing(&both, yaw, pitch, aspect),
        };
        let mut back = (1.0, Vec3::ZERO);
        if self.has_sizes {
            let framed = self.framed(camera.yaw, camera.pitch, aspect);
            back = (
                framed.distance / camera.distance,
                framed.target - camera.target,
            );
            camera = framed;
        }
        if self.free.named.is_none() {
            keep_above(self.lowest(), &mut camera);
        }
        (camera, back)
    }

    /// The model with what is beside it.
    fn framed(&self, yaw: f32, pitch: f32, aspect: f32) -> Camera {
        let mut camera = Camera::framing(&self.around(), yaw, pitch, aspect);
        camera.distance *= ROOM;
        camera
    }

    /// The box of all that is there.
    fn around(&self) -> Bounds {
        // The other model is what tells the size: nobody stands beside the two.
        match self.has_sizes && self.company.is_none() {
            true => self
                .bounds
                .and(self.on_ground(Beside::of(&self.bounds)).bounds()),
            false => self.both(),
        }
    }

    fn near_the_model(&self, target: Vec3) -> Vec3 {
        let around = self.around();
        let (middle, far) = (middle(&around), Vec3::splat(radius(&around) * ASIDE));
        let mut target = target.clamp(middle - far, middle + far);
        target.y = target.y.max(self.ground);
        target
    }

    /// The least height of the eye.
    fn lowest(&self) -> f32 {
        self.ground + radius(&self.bounds) * ABOVE_GROUND
    }

    /// The same thing, on the ground.
    fn on_ground(&self, mut beside: Beside) -> Beside {
        beside.place.y = self.ground;
        beside
    }

    /// The box of the model, down to the ground.
    pub fn standing(&self) -> Bounds {
        Bounds {
            min: self.bounds.min.with_y(self.ground),
            max: self.bounds.max,
        }
    }
}

/// The numbers as the fields write them.
fn written(eyes: EyeLevel) -> EyeLevel {
    EyeLevel {
        height: HEIGHT.written(eyes.height) as f32,
        distance: DISTANCE.written(eyes.distance) as f32,
        field_of_view: FIELD.written(eyes.field_of_view) as f32,
    }
}

/// Whether two yaws are the same once written, whatever the turns between them.
fn is_same_side(a: f32, b: f32) -> bool {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.01
}

/// The numbers brought back to their limits.
fn within(eyes: EyeLevel) -> EyeLevel {
    EyeLevel {
        height: HEIGHT.within(eyes.height),
        distance: DISTANCE.within(eyes.distance),
        field_of_view: FIELD.within(eyes.field_of_view),
    }
}

fn middle(bounds: &Bounds) -> Vec3 {
    bounds.min + bounds.size() / 2.0
}

/// From the middle of the model to its corners. A point has one too.
fn radius(bounds: &Bounds) -> f32 {
    (bounds.size().length() / 2.0).max(1e-4)
}

/// Raises the eye to that height, around the target, when it is lower.
fn keep_above(lowest: f32, camera: &mut Camera) {
    let sine = (lowest - camera.target.y) / camera.distance;
    let least = sine.clamp(-1.0, 1.0).asin().to_degrees();
    camera.pitch = camera.pitch.max(least);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From a pin to a building, at the origin, far from it, and under the ground of the others.
    fn models() -> impl Iterator<Item = Bounds> {
        let sizes = [
            Vec3::new(0.004, 0.02, 0.004),
            Vec3::new(0.5, 0.9, 0.5),
            Vec3::new(40.0, 12.0, 25.0),
            Vec3::new(2.0, 0.0, 3.0),
        ];
        let places = [
            Vec3::ZERO,
            Vec3::new(120.0, 0.0, -80.0),
            Vec3::new(0.0, -30.0, 0.0),
        ];
        sizes.into_iter().flat_map(move |size| {
            places.map(|min| Bounds {
                min,
                max: min + size,
            })
        })
    }

    fn pose(bounds: Bounds) -> (Pose, Moment) {
        let mut pose = Pose::default();
        pose.show(bounds);
        pose.shape(1.6);
        let moment = Moment {
            now: Instant::now(),
            is_calm: false,
        };
        (pose, moment)
    }

    fn after(at: Moment, time: Duration) -> Moment {
        Moment {
            now: at.now + time,
            ..at
        }
    }

    fn chair() -> Bounds {
        Bounds {
            min: Vec3::ZERO,
            max: Vec3::new(0.5, 0.9, 0.5),
        }
    }

    #[test]
    fn a_model_is_framed_whatever_its_size_and_its_place() {
        for bounds in models() {
            let (pose, at) = pose(bounds);
            let expected = Camera::named(View::ThreeQuarters, &bounds, 1.6);
            assert_eq!(pose.camera(at.now), expected);
            assert_eq!(pose.light(at.now), Light::default());
            assert!(!pose.is_moving(at.now));
        }
    }

    #[test]
    fn someone_looks_from_where_a_view_says() {
        let (mut pose, at) = pose(chair());
        let values = EyeLevel {
            height: 1.2,
            distance: 1.4,
            field_of_view: 50.0,
        };
        assert!(!pose.looks_from(&values, 35.0, false));
        // More than a turn is a side like another, and the camera goes the shortest way.
        for (yaw, side, named) in [
            (-270.0, 90.0, Some(View::Right)),
            (540.0, 180.0, Some(View::Back)),
            (-180.0, 180.0, Some(View::Back)),
            (0.0, 0.0, Some(View::Front)),
            (-12.3, -12.3, None),
        ] {
            pose.act(Act::From(values, yaw, false), COVER, at);
            assert!(pose.looks_from(&values, yaw, false) && pose.looks_from(&values, side, false));
            assert!(!pose.looks_from(&values, yaw, true));
            assert_eq!((pose.side(), pose.named()), (side, named), "{yaw}");
            assert!((pose.from.yaw - pose.goal.yaw).abs() <= 180.1, "{yaw}");
            let there = pose.camera(after(at, COVER * 2).now);
            let expected = Camera::at_eye_level(&chair(), yaw, 1.2, 1.4, 50.0);
            assert_eq!(there, expected, "{yaw}");
        }
        assert!(!pose.looks_from(&values, -12.0, false));
        pose.act(Act::Turn(10.0, 0.0), Duration::ZERO, at);
        assert!(!pose.looks_from(&values, -12.3, false));
    }

    #[test]
    fn the_light_of_the_inside_fades_in_and_the_other_one_waits() {
        let (mut pose, mut at) = pose(chair());
        pose.act(Act::Light(30.0), Duration::ZERO, at);
        let light = pose.light(at.now);
        pose.act(Act::Inside, COVER, at);
        assert!(pose.is_inside() && pose.is_moving(at.now));
        let half_way = pose.inside(after(at, COVER / 2).now);
        assert!(half_way > 0.0 && half_way < 1.0, "{half_way}");
        at = after(at, COVER);
        assert!(!pose.is_moving(at.now));
        assert_eq!(pose.inside(at.now), 1.0);
        // It has no direction to turn.
        pose.act(Act::Light(30.0), COVER, at);
        assert!(!pose.is_moving(at.now));
        pose.act(Act::Inside, Duration::ZERO, at);
        assert_eq!((pose.inside(at.now), pose.light(at.now)), (0.0, light));
    }

    #[test]
    fn the_camera_steps_back_only_from_a_model_that_left_the_picture() {
        let (mut pose, at) = pose(chair());
        let first = pose.camera(at.now);
        for (size, is_in) in [
            (Vec3::new(0.52, 0.88, 0.5), true),
            (Vec3::splat(3.0), false),
        ] {
            let bounds = Bounds {
                min: Vec3::ZERO,
                max: size,
            };
            pose.hold(bounds);
            assert_eq!(pose.camera(at.now), first);
            pose.step_back(at);
            assert_eq!(pose.is_moving(at.now), !is_in);
            // Nothing jumps.
            assert_eq!(pose.camera(at.now), first);
            let end = pose.camera(at.now + COVER);
            match is_in {
                true => assert_eq!(end, first),
                false => assert_eq!(end, Camera::named(View::ThreeQuarters, &bounds, 1.6)),
            }
        }
        // Looked at from close, it was not in the picture before either.
        let (mut pose, at) = super::tests::pose(chair());
        let closer = Act::Closer {
            steps: 8.0,
            toward: [0.0, 0.0],
        };
        pose.act(closer, Duration::ZERO, at);
        let close = pose.camera(at.now);
        pose.hold(Bounds {
            min: Vec3::ZERO,
            max: Vec3::splat(3.0),
        });
        pose.step_back(at);
        assert_eq!(pose.camera(at.now + COVER), close);
    }

    #[test]
    fn a_view_is_reached_to_the_last_bit() {
        for bounds in models() {
            let (mut pose, mut at) = pose(bounds);
            pose.act(Act::Turn(700.0, 20.0), Duration::ZERO, at);
            pose.act(Act::Move(0.1, 0.2), Duration::ZERO, at);
            for view in View::ALL {
                pose.act(Act::Look(view), COVER, at);
                assert!(pose.is_moving(at.now));
                at = after(at, COVER);
                assert!(!pose.is_moving(at.now));
                assert_eq!(pose.camera(at.now), Camera::named(view, &bounds, 1.6));
                assert_eq!(pose.named(), Some(view));
            }
        }
    }

    #[test]
    fn a_view_is_reached_by_the_shortest_way() {
        let (mut pose, at) = pose(chair());
        // The back is at 180: 30 degrees from the first, and 10 from the others.
        for (start, longest) in [(150.0, 30.0), (-170.0, 10.0), (530.0, 10.0)] {
            pose.act(Act::Look(View::Front), Duration::ZERO, at);
            pose.act(Act::Turn(start, 0.0), Duration::ZERO, at);
            pose.act(Act::Look(View::Back), COVER, at);
            for time in 0..=COVER.as_millis() as u64 {
                let camera = pose.camera(at.now + Duration::from_millis(time));
                let away = (camera.yaw - 180.0).abs();
                assert!(away <= longest + 1e-3, "{start}: {}", camera.yaw);
            }
            pose.stop(at.now + COVER);
        }
    }

    #[test]
    fn a_pose_comes_from_another_one_without_a_jump() {
        let (mut left, at) = pose(chair());
        left.act(Act::Turn(200.0, 10.0), Duration::ZERO, at);
        left.act(Act::Light(300.0), Duration::ZERO, at);
        left.act(Act::Sizes, Duration::ZERO, at);
        let (mut there, _) = pose(chair());
        let (camera, light) = (there.camera(at.now), there.light(at.now));
        there.come_from(&left, at);
        let first = there.camera(at.now);
        assert!((first.eye() - left.camera(at.now).eye()).length() < 1e-3);
        assert_eq!(there.sizes(at.now), 1.0);
        // The light too, by the shortest way.
        let turn = there.light(at.now).yaw - light.yaw;
        assert!((turn + 60.0).abs() < 1e-3, "{turn}");
        let at = after(at, COVER);
        assert!(!there.is_moving(at.now));
        assert_eq!((there.camera(at.now), there.light(at.now)), (camera, light));
        assert_eq!(there.sizes(at.now), 0.0);
    }

    #[test]
    fn the_hand_stops_a_move_where_it_is() {
        for by_wheel in [false, true] {
            let (mut pose, at) = pose(chair());
            pose.act(Act::Look(View::Back), COVER, at);
            let at = after(at, COVER / 4);
            let there = pose.camera(at.now);
            assert_ne!(there, Camera::named(View::Back, &chair(), 1.6));
            if by_wheel {
                let toward = [0.0, 0.0];
                pose.act(Act::Closer { steps: 1.0, toward }, HOVER, at);
            } else {
                pose.stop(at.now);
            }
            assert_eq!(pose.named(), None);
            let last = pose.camera(at.now + COVER);
            assert_eq!((last.yaw, last.pitch), (there.yaw, there.pitch));
            assert_eq!(last.target, there.target);
        }
    }

    #[test]
    fn fast_steps_are_all_taken() {
        let (mut pose, at) = pose(chair());
        let first = pose.camera(at.now);
        for step in 0..30 {
            let at = after(at, Duration::from_millis(5 * step));
            pose.act(Act::Turn(12.0, 0.0), HOVER, at);
            pose.act(Act::Light(30.0), COVER, at);
        }
        let end = at.now + COVER * 2;
        assert!((pose.camera(end).yaw - first.yaw - 360.0).abs() < 1e-2);
        assert!((pose.light(end).yaw - Light::default().yaw - 900.0).abs() < 1e-2);
    }

    #[test]
    fn without_motion_everything_jumps() {
        let (mut pose, at) = pose(chair());
        let at = Moment {
            is_calm: true,
            ..at
        };
        pose.act(Act::Look(View::Top), COVER, at);
        pose.act(Act::Light(30.0), COVER, at);
        assert!(!pose.is_moving(at.now));
        assert_eq!(pose.camera(at.now), Camera::named(View::Top, &chair(), 1.6));
        assert_eq!(pose.light(at.now).yaw, Light::default().yaw + 30.0);
    }

    #[test]
    fn a_model_of_another_shape_leaves_the_hand_where_it_is() {
        let taller = Bounds {
            max: Vec3::new(0.5, 1.4, 0.5),
            ..chair()
        };
        let (mut pose, at) = pose(chair());
        pose.act(Act::Look(View::Left), Duration::ZERO, at);
        pose.reshape(taller);
        assert_eq!(pose.camera(at.now), Camera::named(View::Left, &taller, 1.6));

        pose.act(Act::Turn(5.0, 10.0), Duration::ZERO, at);
        pose.act(Act::Move(0.1, 0.1), Duration::ZERO, at);
        let held = pose.camera(at.now);
        pose.reshape(chair());
        assert_eq!(pose.camera(at.now), held);
        assert!(!pose.is_moving(at.now));

        // The eyes keep their distance from its middle, and their height.
        pose.act(Act::EyeLevel, Duration::ZERO, at);
        pose.reshape(taller);
        let eyes = pose.camera(at.now);
        let middle = middle(&taller);
        let away = eyes.eye() - middle;
        assert!((away.x.hypot(away.z) - pose.eyes().distance).abs() < 1e-3);
        pose.act(Act::EyeLevel, Duration::ZERO, at);
        assert_eq!(pose.camera(at.now), held);
    }

    #[test]
    fn a_picture_of_another_shape_frames_a_view_again_and_nothing_else() {
        let (mut pose, at) = pose(chair());
        pose.act(Act::Look(View::Left), COVER, at);
        pose.shape(0.4);
        let narrow = Camera::named(View::Left, &chair(), 0.4);
        assert_eq!(pose.camera(at.now + COVER), narrow);

        let at = after(at, COVER);
        pose.act(Act::Turn(5.0, 0.0), Duration::ZERO, at);
        let turned = pose.camera(at.now);
        assert_eq!(turned.distance, narrow.distance);
        pose.shape(1.6);
        assert_eq!(pose.camera(at.now), turned);
    }

    #[test]
    fn another_model_is_seen_from_the_same_side() {
        let (mut pose, at) = pose(chair());
        let small = models().next().unwrap();
        pose.act(Act::Look(View::Right), COVER, at);
        pose.act(Act::Light(50.0), Duration::ZERO, at);
        pose.show(small);
        assert!(!pose.is_moving(at.now));
        assert_eq!(pose.camera(at.now), Camera::named(View::Right, &small, 1.6));
        assert_eq!(pose.light(at.now).yaw, Light::default().yaw + 50.0);

        pose.act(Act::Turn(10.0, 5.0), Duration::ZERO, at);
        pose.act(Act::Move(0.3, 0.1), Duration::ZERO, at);
        pose.show(chair());
        assert_eq!(pose.named(), None);
        let expected = Camera::framing(&chair(), 100.0, 11.0, 1.6);
        assert_eq!(pose.camera(at.now), expected);

        // The same, back in the middle by hand.
        pose.act(Act::Move(0.3, 0.1), Duration::ZERO, at);
        pose.act(Act::Centre, COVER, at);
        assert_eq!(pose.camera(at.now + COVER), expected);
    }

    #[test]
    fn what_is_under_the_pointer_stays_under_it() {
        let (mut pose, at) = pose(chair());
        // A point of the plane of the target, in shares of the height of the picture.
        let at_pointer = |camera: Camera| {
            let [right, up, _] = camera.axes();
            let height = 2.0 * camera.distance * (camera.field_of_view.to_radians() / 2.0).tan();
            camera.target + (right * 0.4 + up * 0.2) * height
        };
        let before = at_pointer(pose.camera(at.now));
        for steps in [1.0, 0.1, 3.0, -1.5] {
            let toward = [0.4, 0.2];
            pose.act(Act::Closer { steps, toward }, Duration::ZERO, at);
            let now = at_pointer(pose.camera(at.now));
            assert!(before.distance(now) < 1e-4, "{before} {now}");
        }
    }

    #[test]
    fn the_distance_has_limits_that_come_from_the_model() {
        let toward = [0.0, 0.0];
        for bounds in models() {
            let radius = bounds.size().length() / 2.0;
            let (mut pose, at) = pose(bounds);
            for (steps, limit) in [(500.0, radius * NEAREST), (-500.0, radius * FARTHEST)] {
                pose.act(Act::Closer { steps, toward }, Duration::ZERO, at);
                let distance = pose.camera(at.now).distance;
                assert!((distance / limit - 1.0).abs() < 1e-4, "{distance} {limit}");
            }
            // A view that is farther than the limit is not brought back by a step away.
            pose.shape(0.05);
            pose.act(Act::Look(View::Front), Duration::ZERO, at);
            let far = pose.camera(at.now).distance;
            pose.act(
                Act::Closer {
                    steps: -1.0,
                    toward,
                },
                Duration::ZERO,
                at,
            );
            assert!(pose.camera(at.now).distance >= far);
        }
    }

    fn eyes(height: f32, distance: f32, field_of_view: f32) -> EyeLevel {
        EyeLevel {
            height,
            distance,
            field_of_view,
        }
    }

    #[test]
    fn leaving_the_eye_level_comes_back_to_where_the_camera_was() {
        for by_hand in [false, true] {
            let (mut pose, at) = pose(chair());
            if by_hand {
                pose.act(Act::Turn(40.0, 10.0), Duration::ZERO, at);
                pose.act(Act::Move(0.2, 0.1), Duration::ZERO, at);
            }
            let (before, named) = (pose.camera(at.now), pose.named());
            pose.act(Act::EyeLevel, COVER, at);
            assert!(pose.is_at_eye_level() && pose.is_moving(at.now));
            let at = after(at, COVER);
            let usual = Camera::at_eye_level(&chair(), before.yaw, 1.6, 3.0, 60.0);
            assert_eq!(pose.camera(at.now), usual);
            assert_eq!(pose.named(), named);

            pose.act(Act::Turn(90.0, 10.0), Duration::ZERO, at);
            assert_ne!(pose.camera(at.now), usual);
            pose.act(Act::EyeLevel, COVER, at);
            assert_eq!(pose.camera(at.now + COVER), before);
            assert_eq!(pose.named(), named);
        }
    }

    #[test]
    fn the_hand_holds_the_three_numbers_at_eye_level() {
        let (mut pose, at) = pose(chair());
        pose.act(Act::EyeLevel, Duration::ZERO, at);
        // Slow moves add up, although the numbers are written with two decimals.
        for _ in 0..100 {
            pose.act(Act::Turn(0.0, 0.1), Duration::ZERO, at);
        }
        let raised = 1.6 + 10_f32.to_radians() * 3.0 * RISE;
        assert!((pose.eyes().height - raised).abs() < 0.006);
        assert_eq!(pose.eyes().distance, 3.0);
        let toward = [0.3, 0.3];
        pose.act(Act::Closer { steps: 1.0, toward }, Duration::ZERO, at);
        assert_eq!(pose.eyes().distance, 2.61);
        pose.act(Act::Move(0.4, 0.4), Duration::ZERO, at);
        let camera = pose.camera(at.now);
        assert_eq!(camera.target, middle(&chair()));
        assert!((camera.eye().y - pose.eyes().height).abs() < 1e-5);

        // Nothing goes past the limits, whoever asks.
        pose.act(Act::Eyes(eyes(-3.0, 0.0, 500.0)), Duration::ZERO, at);
        assert_eq!(pose.eyes(), eyes(0.1, 0.3, 120.0));
        pose.act(Act::Eyes(eyes(1.65, 4.2, 47.0)), Duration::ZERO, at);
        assert_eq!(pose.eyes(), eyes(1.65, 4.2, 47.0));
    }

    #[test]
    fn a_hand_that_grabs_on_the_way_does_not_jump() {
        let (mut pose, at) = pose(chair());
        pose.act(Act::EyeLevel, COVER, at);
        let at = after(at, COVER / 4);
        let there = pose.camera(at.now);
        pose.stop(at.now);
        pose.act(Act::Turn(1.0, 0.0), Duration::ZERO, at);
        assert!((pose.camera(at.now).distance - there.distance).abs() < 1e-3);
        assert!((pose.camera(at.now).yaw - there.yaw).abs() < 1.0);
        let at = after(at, COVER);
        assert_eq!(pose.camera(at.now).field_of_view, 60.0);

        // On the way back, the camera is held with its own field of view.
        pose.act(Act::EyeLevel, COVER, at);
        let at = after(at, COVER / 4);
        pose.stop(at.now);
        assert_eq!(pose.camera(at.now).field_of_view, FIELD_OF_VIEW);
    }

    #[test]
    fn the_camera_steps_back_for_the_reference_and_comes_forward_again() {
        // Whether a box is whole in the picture.
        let holds = |camera: &Camera, bounds: &Bounds| {
            let [right, up, back] = camera.axes();
            let high = (camera.field_of_view.to_radians() / 2.0).tan();
            (0..8).all(|corner| {
                let pick = |axis: usize| [bounds.min, bounds.max][corner >> axis & 1][axis];
                let away = Vec3::new(pick(0), pick(1), pick(2)) - camera.eye();
                let depth = -away.dot(back) * high;
                away.dot(up).abs() < depth && away.dot(right).abs() < depth * 1.6
            })
        };
        for bounds in models() {
            for by_hand in [false, true] {
                let (mut pose, at) = pose(bounds);
                if by_hand {
                    pose.act(Act::Turn(200.0, 10.0), Duration::ZERO, at);
                }
                let before = pose.camera(at.now);
                assert_eq!(pose.beside(at.now), None);
                pose.act(Act::Sizes, COVER, at);
                let at = after(at, COVER);
                assert!(!pose.is_moving(at.now));
                let beside = pose.beside(at.now).unwrap();
                assert_eq!(beside.shown, 1.0);
                let seen = pose.camera(at.now);
                assert!(holds(&seen, &bounds), "{bounds:?}");
                assert!(holds(&seen, &beside.bounds()), "{bounds:?}");
                assert_eq!(pose.bounds(), &bounds);

                pose.act(Act::Sizes, COVER, at);
                let at = after(at, COVER);
                assert_eq!(pose.beside(at.now), None);
                let last = pose.camera(at.now);
                if by_hand {
                    let radius = radius(&bounds);
                    let apart = last.target.distance(before.target);
                    assert!(apart < radius * 1e-2 + 1e-4, "{bounds:?}: {apart}");
                    assert!((last.distance / before.distance - 1.0).abs() < 1e-3);
                } else {
                    assert_eq!(last, before);
                }
            }
        }
    }

    /// Numbers that look like chance, the same at each run.
    struct Dice(u32);

    impl Dice {
        fn between(&mut self, low: f32, high: f32) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low + (high - low) * (self.0 >> 8) as f32 / (1 << 24) as f32
        }
    }

    #[test]
    fn what_is_beside_stands_on_the_same_ground() {
        // An arm that hangs from a joint, then is raised by a hand.
        let down = Bounds {
            min: Vec3::new(-0.15, -1.0, -0.15),
            max: Vec3::new(0.15, 0.15, 0.15),
        };
        let up = Bounds {
            min: Vec3::new(-0.15, -0.2, -0.15),
            max: Vec3::new(1.0, 0.15, 0.15),
        };
        let (mut pose, at) = pose(down);
        pose.act(Act::Sizes, Duration::ZERO, at);
        pose.hold(up);
        pose.step_back(at);
        assert_eq!(pose.ground(), -1.0);
        let later = after(at, Duration::from_secs(5));
        // The reference.
        let beside = pose.beside(later.now).expect("sizes");
        assert_eq!(beside.place.y, -1.0);
        // The model that is compared.
        let company = Company {
            size: Vec3::splat(0.5),
            is_beside: true,
        };
        pose.keep_company(Some(company), later);
        assert_eq!(pose.standing().min.y, -1.0);
        assert_eq!(pose.both().min.y, -1.0);
        // The eyes, at their height above it.
        pose.act(Act::EyeLevel, Duration::ZERO, later);
        let eye = pose.camera(after(later, Duration::from_secs(5)).now).eye();
        let height = pose.eyes().height;
        assert!((eye.y - (height - 1.0)).abs() < 1e-4, "{eye}");
    }

    #[test]
    fn the_camera_never_enters_the_ground_or_flips() {
        let mut dice = Dice(18);
        for bounds in models() {
            let radius = bounds.size().length() / 2.0;
            // The numbers of a camera at 120 metres are only right to a few micrometres.
            let error = radius * 1e-4 + 5e-5;
            let (mut pose, mut at) = pose(bounds);
            for _ in 0..2000 {
                let toward = [dice.between(-0.8, 0.8), dice.between(-0.5, 0.5)];
                let act = match dice.between(0.0, 6.0) as u32 {
                    0 | 1 => Act::Turn(dice.between(-200.0, 200.0), dice.between(-90.0, 90.0)),
                    2 => Act::Move(dice.between(-0.6, 0.6), dice.between(-0.6, 0.6)),
                    3 => Act::Closer {
                        steps: dice.between(-8.0, 8.0),
                        toward,
                    },
                    5 if dice.between(0.0, 1.0) < 0.6 => Act::EyeLevel,
                    5 => Act::Eyes(EyeLevel {
                        height: dice.between(-1.0, 12.0),
                        distance: dice.between(-1.0, 120.0),
                        field_of_view: dice.between(0.0, 150.0),
                    }),
                    _ if dice.between(0.0, 1.0) < 0.3 => Act::Centre,
                    _ => Act::Look(View::ALL[dice.between(0.0, 5.99) as usize]),
                };
                let over = match dice.between(0.0, 1.0) < 0.5 {
                    true => Duration::ZERO,
                    false => act.duration(),
                };
                pose.act(act, over, at);
                for _ in 0..4 {
                    let camera = pose.camera(at.now);
                    let ground = bounds.min.y - error;
                    assert!(camera.eye().y >= ground, "{act:?}: {camera:?}");
                    assert!(camera.target.y >= ground, "{act:?}: {camera:?}");
                    assert!((-90.0..=90.0).contains(&camera.pitch), "{camera:?}");
                    // The top of the picture is never toward the ground.
                    assert!(camera.axes()[1].y >= -1e-6, "{act:?}: {camera:?}");
                    let aside = (camera.target - middle(&bounds)).abs().max_element();
                    assert!(aside <= radius * ASIDE + error, "{act:?}: {camera:?}");
                    at = after(at, Duration::from_millis(dice.between(0.0, 90.0) as u64));
                }
            }
        }
    }
}
