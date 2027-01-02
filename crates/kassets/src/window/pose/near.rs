//! Going near a part of the model, to look at it: from where nothing of the model is before it.

use gpui_design_system::motion::{COVER, Motion};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::{Moment, Pose, keep_above, middle, radius};

/// How much farther than what frames the part alone: what is around it tells which one it is.
const AWAY: f32 = 1.8;
/// Of the distance that frames the whole model: a part that is smaller is not seen from closer.
const NEAREST: f32 = 0.12;
/// How far the camera looks from the middle of the part, toward that of the model.
const TOWARD: f32 = 0.18;
/// From a little above, in degrees: a part that lies flat has a side to see.
const PITCH: f32 = 25.0;
/// Of the size of the model: a part nearer than that to its middle is on no side of it.
const CENTRAL: f32 = 0.16;
/// The sides that are tried, in degrees from the first one: the nearest first.
const SIDES: [f32; 8] = [0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0];
/// Of the nine lines toward a part, how many reach it for it to be seen: a thin beam hides little.
const SEEN: usize = 5;
/// Of the room behind the camera under a roof, what it leaves before the wall.
const BEFORE_WALL: f32 = 0.1;
/// Of the size of the part, how far from it a line starts that looks for what is around it: not on
/// its own faces.
const OFF: f32 = 1e-3;

/// How far a line goes from a point before it meets something of the model, in lengths of its way.
pub type Sight<'a> = &'a dyn Fn(Vec3, Vec3) -> Option<f32>;

/// The camera is under what covers the part it came near.
#[derive(Clone, Copy, Debug)]
pub(super) struct Covered {
    /// The light of the inside was turned on for it, and is turned off when the camera leaves.
    lent: bool,
}

impl Pose {
    /// Goes near what is in these bounds, on its side of the model, out of the eye level. `Centre`
    /// shows the whole model again from there.
    pub fn come_near(&mut self, part: &Bounds, at: Moment) {
        self.come_near_seeing(part, &|_: Vec3, _: Vec3| None::<f32>, at);
    }

    /// The same where what is before the part is seen: when something of the model is, another side is
    /// tried, then under what covers the part, in the light of the inside. Whether the camera is under.
    pub fn come_near_seeing(&mut self, part: &Bounds, sight: Sight, at: Moment) -> bool {
        let whole = self.both();
        let (size, from) = (radius(&whole), middle(part) - middle(&whole));
        let first = match from.x.hypot(from.z) > size * CENTRAL {
            // Rather from the front, where it is the same.
            true => from.x.atan2(from.z + size * 0.6).to_degrees(),
            false => self.camera(at.now).yaw,
        };
        let today = self.from_side(part, first);
        let mut sides = SIDES.iter().map(|turn| self.from_side(part, first + turn));
        let side = sides.next().filter(|_| true);
        let under = side
            .is_none()
            .then(|| self.under(part, first, sight))
            .flatten();
        self.lend_light(under.is_some(), at);
        self.is_at_eye_level = false;
        self.free.named = None;
        self.free.camera = side.or(under).unwrap_or(today);
        self.free.back = (1.0, Vec3::ZERO);
        self.travel(COVER, at);
        self.place_framed(COVER, at);
        under.is_some()
    }

    /// Whether the camera is under what covers the part it came near.
    pub fn is_under(&self) -> bool {
        self.covered.is_some()
    }

    /// Whether the light of the inside is on only for that: it is not the choice of the user.
    pub fn is_inside_lent(&self) -> bool {
        self.covered.is_some_and(|covered| covered.lent)
    }

    /// A hand takes the light of the inside: nothing is given back.
    pub(super) fn keep_light(&mut self) {
        if let Some(covered) = &mut self.covered {
            covered.lent = false;
        }
    }

    /// The camera leaves what covers the part, and the light is given back.
    pub(super) fn leave_cover(&mut self, at: Moment) {
        self.lend_light(false, at);
    }

    /// The same at once, for another model.
    pub(super) fn forget_cover(&mut self) {
        if self.covered.take().is_some_and(|covered| covered.lent) {
            self.inside = Motion::settled(0.0);
        }
    }

    fn lend_light(&mut self, is_under: bool, at: Moment) {
        let is_under = is_under && false;
        let was = self.covered.take().is_some_and(|covered| covered.lent);
        if is_under {
            let lent = was || !self.is_inside();
            self.light_inside(true, COVER, at);
            self.covered = Some(Covered { lent });
        } else if was {
            self.light_inside(false, COVER, at);
        }
    }

    /// From a little above, on that side.
    fn from_side(&self, part: &Bounds, yaw: f32) -> Camera {
        let aspect = self.part_of(self.aspect);
        let framed = |bounds: &Bounds| Camera::framing(bounds, yaw, PITCH, aspect);
        let (near, far) = (framed(part), framed(&self.both()));
        let least = far.distance * NEAREST;
        let mut camera = Camera {
            target: near.target.lerp(far.target, TOWARD),
            distance: (near.distance * AWAY).clamp(least, far.distance),
            ..near
        };
        keep_above(self.lowest(), &mut camera);
        camera
    }

    /// At the height of the part, looking across: as far as it frames the part, or as the room behind
    /// lets it. The side where it is whole, or else the one with the most room. None when nothing
    /// covers it.
    fn under(&self, part: &Bounds, first: f32, sight: Sight) -> Option<Camera> {
        let (top, up) = roof_line(part);
        sight(top, up)?;
        let (aspect, target) = (self.part_of(self.aspect), middle(part));
        let off = radius(part) * OFF;
        let mut best: Option<(f32, Camera)> = None;
        for turn in SIDES {
            let yaw = first + turn;
            let framed = Camera::framing(part, yaw, 0.0, aspect);
            let whole = Camera::framing(&self.both(), yaw, 0.0, aspect);
            let wanted = (framed.distance * AWAY).clamp(whole.distance * NEAREST, whole.distance);
            let back = framed.axes()[2];
            let out = through(part, target, back).map_or(0.0, |[_, out]| out) + off;
            let room = sight(target + back * out, back).unwrap_or(f32::INFINITY);
            let mut camera = Camera {
                target,
                distance: wanted.min(out + room * (1.0 - BEFORE_WALL)),
                ..framed
            };
            keep_above(self.lowest(), &mut camera);
            if room <= 0.0 || !is_seen(camera.eye(), part, sight) {
                continue;
            }
            let share = camera.distance / framed.distance;
            if share >= 1.0 {
                return Some(camera);
            }
            if best.is_none_or(|(most, _)| share > most) {
                best = Some((share, camera));
            }
        }
        best.map(|(_, camera)| camera)
    }
}

/// The line that looks for what covers a part: up from the middle of its top.
pub fn roof_line(part: &Bounds) -> (Vec3, Vec3) {
    let top = middle(part).with_y(part.max.y + radius(part) * OFF);
    (top, Vec3::Y)
}

/// Whether enough of the lines from an eye to a part reach its box before they meet something: to
/// its middle, and halfway from there to each of its corners.
fn is_seen(eye: Vec3, part: &Bounds, sight: Sight) -> bool {
    let (centre, half) = (middle(part), part.size() / 2.0);
    let corner = |at: usize| {
        let side = |axis: usize| if at >> axis & 1 == 0 { -0.5 } else { 0.5 };
        centre + half * Vec3::new(side(0), side(1), side(2))
    };
    let points = std::iter::once(centre).chain((0..8).map(corner));
    let reaches = |point: &Vec3| {
        let way = *point - eye;
        let enters = through(part, eye, way).map_or(1.0, |[enters, _]| enters.max(0.0));
        // What is against the part is not before it.
        sight(eye, way).is_none_or(|met| met >= enters * (1.0 - OFF))
    };
    points.filter(reaches).count() >= SEEN
}

/// Where a line enters a box and leaves it, in lengths of its way, behind its start too. None when it
/// misses it.
fn through(bounds: &Bounds, from: Vec3, way: Vec3) -> Option<[f32; 2]> {
    let (low, high) = ((bounds.min - from) / way, (bounds.max - from) / way);
    // Along an axis that the line does not go along, a division is not a number, which min and max
    // leave out.
    let enters = low.min(high).max_element();
    let leaves = low.max(high).min_element();
    (enters <= leaves && leaves >= 0.0).then_some([enters, leaves])
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use gpui_kit::SharedString;

    use super::*;
    use crate::window::pose::Act;

    fn bounds(min: [f32; 3], size: f32) -> Bounds {
        let min = Vec3::from_array(min);
        Bounds {
            min,
            max: min + Vec3::splat(size),
        }
    }

    fn walls(boxes: &[([f32; 3], [f32; 3])]) -> Vec<Bounds> {
        let made = |&(min, max): &([f32; 3], [f32; 3])| Bounds {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        };
        boxes.iter().map(made).collect()
    }

    /// What a line meets first among boxes, seen from either side.
    fn seen_among(boxes: &[Bounds]) -> impl Fn(Vec3, Vec3) -> Option<f32> + '_ {
        move |from, way| {
            let met = boxes.iter().filter_map(|it| through(it, from, way));
            let met = met.map(|[enters, leaves]| if enters >= 0.0 { enters } else { leaves });
            met.min_by(f32::total_cmp)
        }
    }

    /// A yard, and a shed in it, 4 m by 3, whose walls and roof are 10 cm thick.
    fn shed() -> (Pose, Vec<Bounds>, Moment) {
        let at = Moment {
            now: Instant::now(),
            is_calm: true,
        };
        let mut pose = Pose::default();
        pose.show(bounds([-6.0, 0.0, -4.0], 12.0));
        pose.shape(1.6);
        let shed = walls(&[
            ([-2.0, 0.0, -1.5], [-1.9, 2.2, 1.5]),
            ([1.9, 0.0, -1.5], [2.0, 2.2, 1.5]),
            ([-2.0, 0.0, -1.5], [2.0, 2.2, -1.4]),
            ([-2.0, 0.0, 1.4], [2.0, 2.2, 1.5]),
            ([-2.0, 2.2, -1.5], [2.0, 2.3, 1.5]),
        ]);
        (pose, shed, at)
    }

    fn is_within(point: Vec3, min: [f32; 3], max: [f32; 3]) -> bool {
        point.cmpgt(Vec3::from_array(min)).all() && point.cmplt(Vec3::from_array(max)).all()
    }

    #[test]
    fn the_camera_goes_near_a_part_and_centre_goes_back() {
        let at = Moment {
            now: Instant::now(),
            is_calm: true,
        };
        let model = bounds([-1.0, 0.0, -1.0], 2.0);
        let mut pose = Pose::default();
        pose.show(model);
        pose.shape(1.6);
        pose.act(Act::EyeLevel, COVER, at);
        // On the right, and at the back.
        let part = bounds([0.8, 1.0, -0.9], 0.1);
        pose.come_near(&part, at);
        assert!(!pose.is_at_eye_level() && pose.named().is_none());
        let near = pose.camera(at.now);
        assert!(near.yaw > 45.0 && near.target.distance(middle(&part)) < 0.3);
        pose.act(Act::Centre, COVER, at);
        let whole = pose.camera(at.now);
        assert_eq!((whole.yaw, whole.target), (near.yaw, middle(&model)));
        assert!(near.distance < whole.distance / 2.0);

        // The whole model is framed, and nothing closer than it.
        pose.come_near(&model, at);
        assert!((pose.camera(at.now).distance / whole.distance - 1.0).abs() < 0.2);
    }

    #[test]
    fn going_near_a_thing_under_a_roof_goes_under_it() {
        let (mut pose, shed, at) = shed();
        let hook = bounds([0.2, 1.5, -0.5], 0.1);
        let sight = seen_among(&shed);
        assert!(pose.come_near_seeing(&hook, &sight, at));
        let camera = pose.camera(at.now);
        assert!(pose.is_under() && pose.is_inside());
        // In the shed, at the height of the hook, looking across at it.
        let eye = camera.eye();
        assert!(is_within(eye, [-1.9, 0.0, -1.4], [1.9, 2.2, 1.4]), "{eye}");
        assert!(camera.pitch.abs() < 1.0 && camera.target == middle(&hook));
        assert!(is_seen(eye, &hook, &sight));
    }

    #[test]
    fn a_wall_before_a_thing_is_gone_around() {
        let (mut pose, _, at) = shed();
        let post = bounds([3.0, 0.0, 2.0], 0.3);
        let mut today = pose.clone();
        today.come_near(&post, at);
        let before = today.camera(at.now);
        // A wall, as high as the camera, halfway from it to the post.
        let halfway = before.eye().lerp(middle(&post), 0.5);
        let wall = [Bounds {
            min: halfway - Vec3::splat(1.0),
            max: halfway + Vec3::splat(1.0),
        }];
        let sight = seen_among(&wall);
        assert!(!is_seen(before.eye(), &post, &sight));
        assert!(!pose.come_near_seeing(&post, &sight, at));
        let camera = pose.camera(at.now);
        assert!(!pose.is_under() && !pose.is_inside());
        assert!((camera.yaw - before.yaw).abs() > 10.0, "{camera:?}");
        assert_eq!(camera.pitch, before.pitch);
        assert!(is_seen(camera.eye(), &post, &sight));
    }

    #[test]
    fn a_small_room_still_shows_the_thing() {
        let (mut pose, _, at) = shed();
        // A crate, 60 cm wide inside, closed, and a box of 30 cm in it.
        let inside = [0.3, 0.02, 0.3];
        let crate_ = walls(&[
            ([0.0, 0.0, 0.0], [0.9, 0.02, 0.9]),
            ([0.0, 0.0, 0.0], [0.02, 0.9, 0.9]),
            ([0.88, 0.0, 0.0], [0.9, 0.9, 0.9]),
            ([0.0, 0.0, 0.0], [0.9, 0.9, 0.02]),
            ([0.0, 0.0, 0.88], [0.9, 0.9, 0.9]),
            ([0.0, 0.88, 0.0], [0.9, 0.9, 0.9]),
        ]);
        let thing = bounds(inside, 0.3);
        let sight = seen_among(&crate_);
        assert!(pose.come_near_seeing(&thing, &sight, at));
        let camera = pose.camera(at.now);
        let eye = camera.eye();
        // As close as the wall behind it, and never in it.
        assert!(
            is_within(eye, [0.02, 0.02, 0.02], [0.88, 0.88, 0.88]),
            "{eye}"
        );
        assert!(!is_within(eye, [0.3, 0.02, 0.3], [0.6, 0.32, 0.6]), "{eye}");
        assert!(is_seen(eye, &thing, &sight));
    }

    #[test]
    fn the_light_of_the_inside_is_given_back_as_it_was() {
        let file = SharedString::default();
        let hook = bounds([0.2, 1.5, -0.5], 0.1);
        let post = bounds([3.0, 0.0, 2.0], 0.3);
        let (mut pose, shed, at) = shed();
        let sight = seen_among(&shed);
        // Turned on for it, it is not what is kept, and it goes when the camera leaves.
        pose.come_near_seeing(&hook, &sight, at);
        assert!(pose.is_inside() && pose.is_inside_lent() && !pose.look(&file).is_inside);
        pose.act(Act::Centre, COVER, at);
        assert!(!pose.is_inside() && !pose.is_under());
        // By a hand on the camera, or by another line.
        pose.come_near_seeing(&hook, &sight, at);
        pose.act(Act::Turn(10.0, 0.0), Duration::ZERO, at);
        assert!(!pose.is_inside());
        pose.come_near_seeing(&hook, &sight, at);
        pose.come_near_seeing(&post, &sight, at);
        assert!(!pose.is_inside());
        // From one roof to another, it stays on.
        pose.come_near_seeing(&hook, &sight, at);
        pose.come_near_seeing(&hook, &sight, at);
        assert!(pose.is_inside_lent());
        pose.act(Act::Centre, COVER, at);
        // A hand that changes it meanwhile wins.
        pose.come_near_seeing(&hook, &sight, at);
        pose.act(Act::Inside, COVER, at);
        pose.act(Act::Inside, COVER, at);
        assert!(pose.look(&file).is_inside);
        pose.act(Act::Centre, COVER, at);
        assert!(pose.is_inside());
        // On before, it stays on.
        pose.come_near_seeing(&hook, &sight, at);
        assert!(!pose.is_inside_lent());
        pose.act(Act::Centre, COVER, at);
        assert!(pose.is_inside() && pose.look(&file).is_inside);
    }

    #[test]
    fn going_near_a_thing_in_the_open_changes_nothing() {
        let (mut pose, shed, at) = shed();
        let post = bounds([3.0, 0.0, 2.0], 0.3);
        let mut today = pose.clone();
        today.come_near(&post, at);
        assert!(!pose.come_near_seeing(&post, &seen_among(&shed), at));
        assert_eq!(pose.camera(at.now), today.camera(at.now));
        assert!(!pose.is_under() && !pose.is_inside());
    }
}
