//! Going near a part of the model, to look at it: from where nothing of the model is before it.

use gpui_design_system::motion::{COVER, Motion};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds;
use kassets_render::Camera;

use super::{Free, Moment, Pose, keep_above, middle, radius};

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
/// Of the size of the model, the half side of what is seen around the point of a large part, at least.
const AROUND_MODEL: f32 = 0.07;
/// Of the size of that part, the same: a long part shows more of itself.
const AROUND_PART: f32 = 0.25;
/// Of the half sides of the picture, what is left between the point and its edges.
const MARGIN: f32 = 0.1;
/// Of the size of what is gone near, how far from the point what is met is what holds it, and not before it.
const HAIR: f32 = 0.02;
/// Of the room behind the camera under a roof, what it leaves before the wall.
const BEFORE_WALL: f32 = 0.1;
/// Of the size of the part, how far from it a line starts that looks for what is around it: not on
/// its own faces.
const OFF: f32 = 1e-3;

/// How far a line goes from a point before it meets something of the model, in lengths of its way.
pub type Sight<'a> = &'a dyn Fn(Vec3, Vec3) -> Option<f32>;

/// What has to be seen of what the camera goes near: the point of a fixing.
pub struct Point<'a> {
    pub at: Vec3,
    /// The part that is held there, whole: the eye is never in it, and it is not before the point.
    pub part: Bounds,
    /// What a line meets, without that part.
    pub sight: Sight<'a>,
}

/// The same, as the places that are tried look for it.
struct Aim<'a> {
    at: Vec3,
    /// What a line to it meets there is not before it.
    clear: Bounds,
    /// Where the eye never is.
    out_of: Bounds,
    sight: Sight<'a>,
}

/// What the camera came near, until it leaves.
#[derive(Clone, Copy, Debug)]
pub(super) struct Near {
    part: Bounds,
    /// It is under what covers it.
    is_under: bool,
    /// The light of the inside was turned on for that, and is turned off when the camera leaves.
    lent: bool,
    /// Where the camera was before it came near: another model is framed from there.
    before: Free,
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
        self.come_near_point(part, None, sight, at)
    }

    /// The same, where what has to be seen is a point, or else the middle of the part: in the picture, and
    /// nothing before it. Under only when something of the model is over the eye.
    pub fn come_near_point(
        &mut self,
        part: &Bounds,
        point: Option<Point>,
        sight: Sight,
        at: Moment,
    ) -> bool {
        let aim = match point {
            Some(point) => {
                let hair = Vec3::splat(radius(part) * HAIR);
                Aim {
                    at: point.at,
                    clear: Bounds {
                        min: point.at - hair,
                        max: point.at + hair,
                    },
                    out_of: point.part,
                    sight: point.sight,
                }
            }
            None => Aim {
                at: middle(part),
                clear: *part,
                out_of: *part,
                sight,
            },
        };
        let whole = self.both();
        let (size, from) = (radius(&whole), middle(part) - middle(&whole));
        let first = match from.x.hypot(from.z) > size * CENTRAL {
            // Rather from the front, where it is the same.
            true => from.x.atan2(from.z + size * 0.6).to_degrees(),
            false => self.camera(at.now).yaw,
        };
        let today = self.on_side(part, first);
        let mut sides = SIDES.iter().map(|turn| self.on_side(part, first + turn));
        let side = sides.find(|camera| self.is_seen_from(camera, &aim));
        let under = side
            .is_none()
            .then(|| self.under(part, first, sight, &aim))
            .flatten();
        let camera = side.or(under).unwrap_or(today);
        let is_under = is_covered(camera.eye(), sight);
        self.stay_near(part, is_under, at);
        self.is_at_eye_level = false;
        self.free.named = None;
        self.free.camera = camera;
        self.free.back = (1.0, Vec3::ZERO);
        self.travel(COVER, at);
        self.place_framed(COVER, at);
        is_under
    }

    /// What is seen around the point of a fixing of this part: the part when it is small, or else what of
    /// it is near the point, by the size of the model and of the part. With the point.
    pub fn around_point(&self, part: &Bounds, point: Vec3) -> Bounds {
        let size = radius(part);
        let half = (radius(&self.both()) * AROUND_MODEL).max(size * AROUND_PART);
        let spot = Bounds {
            min: point,
            max: point,
        };
        if size <= half * 2.0 {
            return part.and(spot);
        }
        let near = Bounds {
            min: part.min.max(point - half),
            max: part.max.min(point + half),
        };
        match near.min.cmple(near.max).all() {
            true => near.and(spot),
            false => spot,
        }
    }

    /// A hand took the camera from what it came near, in the light lent for it: while something of the
    /// model is over the eye, the light stays, or a closed room would be black. Whether it stays.
    pub fn stay_under(&mut self, part: &Bounds, sight: Sight, at: Moment) -> bool {
        if self.near.is_some() || !is_covered(self.goal.eye(), sight) {
            return false;
        }
        self.stay_near(part, true, at);
        true
    }

    /// Whether the wanted place of the camera shows the point, and nothing before it, from out of the part.
    fn is_seen_from(&self, camera: &Camera, aim: &Aim) -> bool {
        let eye = camera.eye();
        let is_in = eye.cmpgt(aim.out_of.min).all() && eye.cmplt(aim.out_of.max).all();
        !is_in && self.frames(camera, aim.at) && reaches(eye, aim)
    }

    /// Whether a point is in the picture, with a margin, beside what covers it: there, the camera comes
    /// near in the width that is left.
    fn frames(&self, camera: &Camera, point: Vec3) -> bool {
        let [right, up, back] = camera.axes();
        let away = point - camera.eye();
        let seen = (camera.field_of_view.to_radians() / 2.0).tan() * (1.0 - MARGIN);
        let half = -away.dot(back) * seen;
        half > 0.0
            && away.dot(up).abs() <= half
            && away.dot(right).abs() <= half * self.near_aspect()
    }

    /// The shape of the picture that the camera comes near in.
    fn near_aspect(&self) -> f32 {
        self.left()
            .map_or(self.part_of(self.aspect), |[start, end]| end - start)
    }

    /// Where the eye goes, or went, to come near.
    pub fn near_eye(&self) -> Vec3 {
        self.free.camera.eye()
    }

    /// What the camera came near, while it has not left.
    pub fn near(&self) -> Option<Bounds> {
        self.near.map(|near| near.part)
    }

    /// Whether the camera is under what covers the part it came near.
    pub fn is_under(&self) -> bool {
        self.near.is_some_and(|near| near.is_under)
    }

    /// Whether the light of the inside is on only for that: it is not the choice of the user.
    pub fn is_inside_lent(&self) -> bool {
        self.near.is_some_and(|near| near.lent)
    }

    /// A hand takes the light of the inside: nothing is given back.
    pub(super) fn keep_light(&mut self) {
        if let Some(near) = &mut self.near {
            near.lent = false;
        }
    }

    /// The camera leaves what it came near, and the light is given back.
    pub(super) fn leave_near(&mut self, at: Moment) {
        if self.near.take().is_some_and(|near| near.lent) {
            self.light_inside(false, COVER, at);
        }
    }

    /// The same at once, for another model, which is framed as if the camera had not come near.
    pub(super) fn forget_near(&mut self) {
        let Some(near) = self.near.take() else {
            return;
        };
        if near.lent {
            self.inside = Motion::settled(0.0);
        }
        self.free = near.before;
    }

    /// From a roof to another, the light stays as it is.
    fn stay_near(&mut self, part: &Bounds, is_under: bool, at: Moment) {
        let near = self.near.take();
        let was = near.is_some_and(|near| near.lent);
        let before = near.map_or(self.free, |near| near.before);
        let lent = is_under && (was || !self.is_inside());
        if is_under {
            self.light_inside(true, COVER, at);
        } else if was {
            self.light_inside(false, COVER, at);
        }
        self.near = Some(Near {
            part: *part,
            is_under,
            lent,
            before,
        });
    }

    /// From a little above, on that side.
    fn on_side(&self, part: &Bounds, yaw: f32) -> Camera {
        let aspect = self.near_aspect();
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
    fn under(&self, part: &Bounds, first: f32, sight: Sight, aim: &Aim) -> Option<Camera> {
        let (top, up) = roof_line(part);
        sight(top, up)?;
        let (aspect, target) = (self.near_aspect(), middle(part));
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
            if room <= 0.0 || !self.is_seen_from(&camera, aim) {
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
fn roof_line(part: &Bounds) -> (Vec3, Vec3) {
    let top = middle(part).with_y(part.max.y + radius(part) * OFF);
    (top, Vec3::Y)
}

/// Whether something of the model is over the eye.
fn is_covered(eye: Vec3, sight: Sight) -> bool {
    sight(eye, Vec3::Y).is_some()
}

/// Whether the line from an eye to the point reaches it before it meets something.
fn reaches(eye: Vec3, aim: &Aim) -> bool {
    let way = aim.at - eye;
    let enters = through(&aim.clear, eye, way).map_or(1.0, |[enters, _]| enters.max(0.0));
    // What is against the point is not before it.
    (aim.sight)(eye, way).is_none_or(|met| met >= enters * (1.0 - OFF))
}

/// Whether the line from an eye to the middle of a part reaches it before it meets something.
#[cfg(test)]
fn is_seen(eye: Vec3, part: &Bounds, sight: Sight) -> bool {
    let aim = Aim {
        at: middle(part),
        clear: *part,
        out_of: *part,
        sight,
    };
    reaches(eye, &aim)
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

// The same large models as those of the library, for a time of its own.
#[cfg(test)]
#[allow(clippy::duplicate_mod)]
#[path = "../../../../kassets-core/tests/large/mod.rs"]
mod models;

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use gpui_kit::SharedString;
    use kassets_core::by_hand::sliding::{Trees, Under};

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
            min: halfway - Vec3::splat(0.6),
            max: halfway + Vec3::splat(0.6),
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

    /// Not a scenario: what it takes in a large model, where every side is in the way.
    #[test]
    fn going_near_among_ten_thousand_parts_takes_little() {
        let model = Arc::new(models::posts(models::TEN_THOUSAND_PARTS));
        let under = Under::new(Arc::new(Trees::new(model)), Arc::default());
        let sight = |from: Vec3, way: Vec3| {
            let met = under.met((from, way), |_| true);
            met.map(|(_, far)| far as f32)
        };
        let at = Moment {
            now: Instant::now(),
            is_calm: true,
        };
        let mut pose = Pose::default();
        // Posts of 5 cm, a metre high, every 10 cm.
        pose.show(Bounds {
            min: Vec3::new(-0.025, -0.5, -0.025),
            max: Vec3::new(9.925, 0.5, 9.925),
        });
        pose.shape(1.6);
        // Under one of the posts in the middle.
        let thing = Bounds {
            min: Vec3::new(4.99, -0.6, 4.99),
            max: Vec3::new(5.01, -0.55, 5.01),
        };
        let took = Instant::now();
        pose.come_near_seeing(&thing, &sight, at);
        let most = Duration::from_secs(1);
        models::holds("going near among ten thousand parts", took.elapsed(), most);
    }
}
