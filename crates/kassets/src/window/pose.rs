//! Where a model is looked at from, and where its light comes from: plain values, which know
//! nothing of a window. The time is given to them.

use std::time::{Duration, Instant};

use gpui_design_system::motion::{COVER, HOVER, Motion};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::{Camera, Light, View};

/// The distance after one step closer, for a distance of 1.
const CLOSER: f32 = 0.87;
// The lengths below are for a model whose corners are at 1 from its middle.
const NEAREST: f32 = 0.1;
const FARTHEST: f32 = 20.0;
/// How far from the middle of the model the target goes, along each axis.
const ASIDE: f32 = 2.0;
/// The least height of the eye above the ground.
const ABOVE_GROUND: f32 = 0.01;

/// Something done to a [`Pose`], by the mouse, a key or a button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// The camera goes around the model: to its right, then up, in degrees.
    Turn(f32, f32),
    /// The model goes to the right, then up, in shares of the height of the picture.
    Move(f32, f32),
    /// The camera comes closer, toward a point of the picture: from its middle to the right, then
    /// up, in shares of its height.
    Closer {
        steps: f32,
        toward: [f32; 2],
    },
    /// The light goes around the model, in degrees.
    Light(f32),
    /// The whole model is in the middle again, from the same side.
    Centre,
    Look(View),
}

impl Act {
    /// How long it takes when it is not the hand that leads it.
    pub fn duration(self) -> Duration {
        match self {
            Self::Turn(..) | Self::Move(..) | Self::Closer { .. } => HOVER,
            Self::Light(_) | Self::Centre | Self::Look(_) => COVER,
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

/// The camera and the light, still or on their way.
#[derive(Clone, Debug)]
pub struct Pose {
    bounds: Bounds,
    /// The width of the picture over its height.
    aspect: f32,
    /// The view that is chosen. None once the camera is moved by hand.
    named: Option<View>,
    from: Camera,
    goal: Camera,
    /// From `from`, 0, to `goal`, 1.
    way: Motion,
    /// It goes to a view, or back to the middle. A step by hand stops it, but goes on after
    /// another step.
    is_travel: bool,
    /// The yaw of the light.
    light: Motion,
}

/// Of use once a model is shown.
impl Default for Pose {
    fn default() -> Self {
        let bounds = Bounds {
            min: Vec3::NEG_ONE,
            max: Vec3::ONE,
        };
        let view = View::ThreeQuarters;
        let camera = Camera::named(view, &bounds, 1.0);
        Self {
            bounds,
            aspect: 1.0,
            named: Some(view),
            from: camera,
            goal: camera,
            way: Motion::settled(1.0),
            is_travel: false,
            light: Motion::settled(Light::default().yaw),
        }
    }
}

impl Pose {
    /// Frames another model at once: from the view that is chosen, or else from the same side.
    pub fn show(&mut self, bounds: Bounds) {
        self.bounds = bounds;
        self.goal = self.framed();
        self.way = Motion::settled(1.0);
    }

    /// The picture has this width over its height. A view that is chosen is framed again.
    pub fn shape(&mut self, aspect: f32) {
        if aspect == self.aspect {
            return;
        }
        self.aspect = aspect;
        if self.named.is_some() {
            self.goal = self.framed();
        }
    }

    pub fn named(&self) -> Option<View> {
        self.named
    }

    pub fn camera(&self, now: Instant) -> Camera {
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
        self.keep_above_ground(&mut camera);
        camera
    }

    pub fn light(&self, now: Instant) -> Light {
        Light {
            yaw: self.light.value(now),
            ..Light::default()
        }
    }

    /// Whether another picture is needed after this one.
    pub fn is_moving(&self, now: Instant) -> bool {
        self.way.is_running(now) || self.light.is_running(now)
    }

    /// The camera stays where it is now.
    pub fn stop(&mut self, now: Instant) {
        if self.way.is_running(now) {
            self.goal = self.camera(now);
            self.way = Motion::settled(1.0);
            self.named = None;
        }
    }

    /// Does it over that time: none when the hand leads.
    pub fn act(&mut self, act: Act, over: Duration, at: Moment) {
        match act {
            Act::Look(view) => {
                self.named = Some(view);
                self.travel(over, at);
            }
            Act::Centre => self.travel(over, at),
            Act::Light(degrees) => self.turn_light(degrees, over, at),
            Act::Turn(..) | Act::Move(..) | Act::Closer { .. } => self.step(act, over, at),
        }
    }

    fn turn_light(&mut self, degrees: f32, over: Duration, at: Moment) {
        if over.is_zero() || !self.light.is_running(at.now) {
            self.light = Motion::settled(self.light.value(at.now) % 360.0);
        }
        // Two presses of a key are two steps, however fast.
        let to = self.light.target() + degrees;
        self.light.animate(to, over, at.now, at.is_calm);
    }

    /// Moves the camera by hand.
    fn step(&mut self, act: Act, over: Duration, at: Moment) {
        if self.is_travel || over.is_zero() {
            self.stop(at.now);
        }
        if !self.way.is_running(at.now) {
            self.goal.yaw %= 360.0;
        }
        let mut goal = self.goal;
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
                let radius = self.radius();
                // A view may be farther than that, in a narrow window.
                let nearest = (radius * NEAREST).min(goal.distance);
                let farthest = (radius * FARTHEST).max(goal.distance);
                let distance = (goal.distance * CLOSER.powf(steps)).clamp(nearest, farthest);
                // What is under the pointer, at the distance of the target, stays under it.
                let [across, above] = toward.map(|share| share * seen * (goal.distance - distance));
                goal.target += right * across + up * above;
                goal.distance = distance;
            }
            Act::Light(_) | Act::Centre | Act::Look(_) => unreachable!("not a step"),
        }
        goal.target = self.near_the_model(goal.target);
        self.keep_above_ground(&mut goal);
        if goal != self.goal {
            self.named = None;
            self.go(goal, over, at);
            self.is_travel = false;
        }
    }

    /// Goes to where the model is framed.
    fn travel(&mut self, over: Duration, at: Moment) {
        let goal = self.framed();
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
        self.goal = goal;
        self.way = Motion::settled(0.0);
        self.way.animate(1.0, over, at.now, at.is_calm);
    }

    fn framed(&self) -> Camera {
        // The same as `ka render --view`: nothing is changed in it.
        if let Some(view) = self.named {
            return Camera::named(view, &self.bounds, self.aspect);
        }
        let Camera { yaw, pitch, .. } = self.goal;
        let mut camera = Camera::framing(&self.bounds, yaw, pitch, self.aspect);
        self.keep_above_ground(&mut camera);
        camera
    }

    fn middle(&self) -> Vec3 {
        self.bounds.min + self.bounds.size() / 2.0
    }

    /// From the middle of the model to its corners. A point has one too.
    fn radius(&self) -> f32 {
        (self.bounds.size().length() / 2.0).max(1e-4)
    }

    fn near_the_model(&self, target: Vec3) -> Vec3 {
        let (middle, far) = (self.middle(), Vec3::splat(self.radius() * ASIDE));
        let mut target = target.clamp(middle - far, middle + far);
        target.y = target.y.max(self.bounds.min.y);
        target
    }

    /// Raises the eye, around the target, when it is in the ground.
    fn keep_above_ground(&self, camera: &mut Camera) {
        let lowest = self.bounds.min.y + self.radius() * ABOVE_GROUND;
        let sine = (lowest - camera.target.y) / camera.distance;
        let least = sine.clamp(-1.0, 1.0).asin().to_degrees();
        camera.pitch = camera.pitch.max(least);
    }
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

    /// Numbers that look like chance, the same at each run.
    struct Dice(u32);

    impl Dice {
        fn between(&mut self, low: f32, high: f32) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low + (high - low) * (self.0 >> 8) as f32 / (1 << 24) as f32
        }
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
                let act = match dice.between(0.0, 5.0) as u32 {
                    0 | 1 => Act::Turn(dice.between(-200.0, 200.0), dice.between(-90.0, 90.0)),
                    2 => Act::Move(dice.between(-0.6, 0.6), dice.between(-0.6, 0.6)),
                    3 => Act::Closer {
                        steps: dice.between(-8.0, 8.0),
                        toward,
                    },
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
                    let aside = (camera.target - pose.middle()).abs().max_element();
                    assert!(aside <= radius * ASIDE + error, "{act:?}: {camera:?}");
                    at = after(at, Duration::from_millis(dice.between(0.0, 90.0) as u64));
                }
            }
        }
    }
}
