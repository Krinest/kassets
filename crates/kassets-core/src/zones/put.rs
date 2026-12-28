//! The zones of the changes, found again on a model: each becomes a part of it.

use std::borrow::Cow;
use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3};

use super::nearest::Tree;
use super::{Region, Shape, Spot, Step, Weights};
use crate::Model;
use crate::changes::{Changes, Target};
use crate::model::{Cover, Mesh, Part, ZonePart};

/// How far from the surface the place of a step may be: a share of the diagonal of the object. A mesh
/// that is made again is not quite where it was.
const FAR: f64 = 0.05;
/// What may be looked at for all the zones of a model, in faces and in boxes of them: some seconds.
const MOST_LOOKS: usize = 400_000_000;
/// The faces that the zones of a model may be looked for on, each time counted.
const MOST_FACES: usize = 16_000_000;
/// The triangles that the zones of a model may have, all together. They are held twice.
const MOST_COVERED: usize = 4_000_000;

/// Something of a zone that is not there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfound {
    pub zone: Target,
    /// Why, or which of its steps.
    pub what: String,
}

enum Stop {
    NotWanted,
    Because(&'static str),
}

/// What the zones of a model may still take.
struct Work<'a> {
    left: usize,
    faces: usize,
    covered: usize,
    still_wanted: &'a dyn Fn() -> bool,
}

impl<'a> Work<'a> {
    fn new(left: usize, still_wanted: &'a dyn Fn() -> bool) -> Self {
        Self {
            left,
            faces: MOST_FACES,
            covered: MOST_COVERED,
            still_wanted,
        }
    }

    fn spend(&mut self, looks: usize) -> Result<(), Stop> {
        if !(self.still_wanted)() {
            return Err(Stop::NotWanted);
        }
        let left = self.left.checked_sub(looks);
        self.left = left.unwrap_or(0);
        left.map(drop).ok_or(Stop::Because(
            "the zones of the model take too long to find",
        ))
    }
}

/// The surface of an object, for all its zones.
struct Skin {
    mesh: usize,
    /// From the space of the object to the one its zones are looked for in: the same, unless it is
    /// stretched. It is then as it is seen, but for its size, so that a hollow has its true angle and
    /// a ball is round.
    seen: Mat3,
    shape: Shape,
    tree: Tree,
}

impl Skin {
    fn nearest(&self, at: Vec3, work: &mut Work) -> Result<Option<Spot>, Stop> {
        let point = (self.seen * at).as_dvec3();
        let far = self.tree.size() * FAR;
        let (spot, looks) = self.tree.nearest(&self.shape, point, far);
        work.spend(looks)?;
        Ok(spot)
    }
}

fn as_seen(world: &Mat4) -> Mat3 {
    let linear = Mat3::from_mat4(*world);
    let seen = linear * linear.determinant().abs().cbrt().recip();
    let squares = seen.transpose() * seen;
    // To turn an object, to mirror it or to make it larger changes none of its angles.
    if !seen.is_finite() || squares.abs_diff_eq(Mat3::IDENTITY, 1e-3) {
        Mat3::IDENTITY
    } else {
        seen
    }
}

/// The weights that some steps gave, on one surface.
struct Made {
    skin: Arc<Skin>,
    steps: Vec<Step>,
    weights: Arc<Weights>,
    /// The ranks of the steps that found nothing.
    missed: Vec<usize>,
    turn: u64,
}

/// What the click of a last step may take, for another reach.
struct Grown {
    skin: Arc<Skin>,
    at: Vec3,
    region: Arc<Region>,
    turn: u64,
}

/// What was worked out for the zones of one model, so that nothing is done twice: a zone that did not
/// change, the steps before its last one, the region of a last click whose reach moves. A model that
/// was read or made again starts from nothing.
#[derive(Default)]
pub struct Worked {
    skins: Vec<Arc<Skin>>,
    made: Vec<Made>,
    grown: Vec<Grown>,
    /// What was not asked for the last time is let go.
    turn: u64,
    /// The turn of the zones that were last put on the model, which a draft does not let go.
    put: u64,
}

impl Worked {
    fn skin(
        &mut self,
        model: &Model,
        (on, mesh): (usize, usize),
        work: &mut Work,
    ) -> Result<Arc<Skin>, Stop> {
        let seen = as_seen(&model.parts[on].world);
        let is_it = |skin: &&Arc<Skin>| skin.mesh == mesh && skin.seen == seen;
        if let Some(known) = self.skins.iter().find(is_it) {
            return Ok(known.clone());
        }
        work.spend(model.meshes[mesh].triangle_count() * 8)?;
        let shape = Shape::new(&model.meshes[mesh].surfaces, Mat4::from_mat3(seen));
        let skin = Arc::new(Skin {
            mesh,
            seen,
            tree: Tree::new(&shape),
            shape,
        });
        self.skins.push(skin.clone());
        Ok(skin)
    }

    /// The weights of some steps, and the ranks of those that found nothing.
    fn weights(
        &mut self,
        skin: &Arc<Skin>,
        steps: &[Step],
        work: &mut Work,
    ) -> Result<(Arc<Weights>, Vec<usize>), Stop> {
        let mut weights = Arc::new(skin.shape.nothing());
        let mut missed = Vec::new();
        let mut from = 0;
        for made in &mut self.made {
            if !Arc::ptr_eq(&made.skin, skin) || !steps.starts_with(&made.steps) {
                continue;
            }
            // The steps before the last one stay, for when the last one changes.
            if made.steps.len() + 1 >= steps.len() {
                made.turn = self.turn;
            }
            if made.steps.len() > from {
                from = made.steps.len();
                weights = made.weights.clone();
                missed.clone_from(&made.missed);
            }
        }
        if let Some(Step::Region { at, .. }) = steps.last() {
            let mut grown = self.grown.iter_mut();
            if let Some(grown) = grown.find(|it| Arc::ptr_eq(&it.skin, skin) && it.at == *at) {
                grown.turn = self.turn;
            }
        }
        for (rank, step) in steps.iter().enumerate().skip(from) {
            let is_last = rank + 1 == steps.len();
            if rank > from && is_last {
                self.keep(skin, &steps[..rank], &weights, &missed);
            }
            work.spend(skin.shape.faces.len())?;
            let weights = Arc::make_mut(&mut weights);
            if !self.do_step(skin, (step, is_last), weights, work)? {
                missed.push(rank);
            }
        }
        if from < steps.len() {
            self.keep(skin, steps, &weights, &missed);
        }
        Ok((weights, missed))
    }

    fn keep(&mut self, skin: &Arc<Skin>, steps: &[Step], weights: &Arc<Weights>, missed: &[usize]) {
        self.made.push(Made {
            skin: skin.clone(),
            steps: steps.to_vec(),
            weights: weights.clone(),
            missed: missed.to_vec(),
            turn: self.turn,
        });
    }

    /// Whether the step found something of the surface.
    fn do_step(
        &mut self,
        skin: &Arc<Skin>,
        (step, is_last): (&Step, bool),
        weights: &mut Weights,
        work: &mut Work,
    ) -> Result<bool, Stop> {
        let (places, radius) = match step {
            Step::Region { at, reach } => {
                let Some(region) = self.region(skin, (*at, is_last), work)? else {
                    return Ok(false);
                };
                let reach = reach.unwrap_or_else(|| region.first_reach());
                weights.add(&region.weights(reach));
                return Ok(true);
            }
            Step::Paint { places, radius } | Step::Erase { places, radius } => (places, *radius),
        };
        let mut stroke = skin.shape.nothing();
        let mut is_there = false;
        for place in places {
            if let Some(spot) = skin.nearest(*place, work)? {
                work.spend(skin.shape.brush(spot, radius, &mut stroke))?;
                is_there = true;
            }
        }
        match step {
            Step::Erase { .. } => weights.take_away(&stroke),
            _ => weights.add(&stroke),
        }
        Ok(is_there)
    }

    fn region(
        &mut self,
        skin: &Arc<Skin>,
        (at, is_last): (Vec3, bool),
        work: &mut Work,
    ) -> Result<Option<Arc<Region>>, Stop> {
        let mut known = self.grown.iter();
        if let Some(known) = known.find(|it| Arc::ptr_eq(&it.skin, skin) && it.at == at) {
            return Ok(Some(known.region.clone()));
        }
        let Some(spot) = skin.nearest(at, work)? else {
            return Ok(None);
        };
        // A face is looked at more than once, and in the order of its cost.
        work.spend(skin.shape.faces.len() * 4)?;
        let region = Arc::new(skin.shape.region(spot));
        if is_last {
            self.grown.push(Grown {
                skin: skin.clone(),
                at,
                region: region.clone(),
                turn: self.turn,
            });
        }
        Ok(Some(region))
    }

    /// What some steps take of a part, by surface, for who draws a zone while it is being chosen. The model
    /// is left as it is, and what was worked out for its zones is kept.
    ///
    /// As long as [`put()`] and in the same way: None once it is not wanted. Else, why there is nothing.
    pub fn draft(
        &mut self,
        model: &Model,
        on: usize,
        steps: &[Step],
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Result<Vec<Cover>, &'static str>> {
        if steps.is_empty() {
            return Some(Ok(Vec::new()));
        }
        self.turn += 1;
        let mut work = Work::new(MOST_LOOKS, still_wanted);
        let covers = match covers(model, on, steps, self, &mut work) {
            Ok((covers, _)) => Ok(covers),
            Err(Stop::Because(why)) => Err(why),
            Err(Stop::NotWanted) => return None,
        };
        self.let_go();
        Some(covers)
    }

    /// Where a line first meets the surface of a part, seen from either side: the place of a step. The line
    /// is in the coordinates of the part at rest too. The first call for a part makes its skin.
    pub fn hit(
        &mut self,
        model: &Model,
        on: usize,
        (from, towards): (Vec3, Vec3),
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Vec3> {
        let mesh = model.parts[on].mesh?;
        let mut work = Work::new(MOST_LOOKS, still_wanted);
        let skin = self.skin(model, (on, mesh), &mut work).ok()?;
        let spot = skin.shape.hit(skin.seen * from, skin.seen * towards)?;
        let at = skin.seen.inverse() * spot.point;
        at.is_finite().then_some(at)
    }

    /// The [first reach](Region::first_reach) of a click at a place of a part.
    pub fn first_reach(
        &mut self,
        model: &Model,
        on: usize,
        at: Vec3,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<f32> {
        let mesh = model.parts[on].mesh?;
        let mut work = Work::new(MOST_LOOKS, still_wanted);
        let skin = self.skin(model, (on, mesh), &mut work).ok()?;
        let region = self.region(&skin, (at, true), &mut work).ok()??;
        Some(region.first_reach())
    }

    fn let_go(&mut self) {
        let turns = [self.turn, self.put];
        self.made.retain(|made| turns.contains(&made.turn));
        self.grown.retain(|grown| turns.contains(&grown.turn));
        // One is held here, and by what was made on it.
        self.skins.retain(|skin| Arc::strong_count(skin) > 1);
    }
}

/// Finds the zones of these changes on a model, and puts them on it in place of those it had: see
/// [`ZonePart`]. A later one is over the others.
///
/// It may take seconds for a large surface: away from the window. `still_wanted` is asked between two
/// clicks and two places of a stroke. None once it says no: the model has then no zone.
///
/// Gives what was not found. An object that is not there is said by [`lost`](crate::changes::lost()).
pub fn put(
    model: &mut Model,
    changes: &Changes,
    worked: &mut Worked,
    still_wanted: &dyn Fn() -> bool,
) -> Option<Vec<Unfound>> {
    take_off(model);
    let mut unfound = Vec::new();
    if changes.zones().next().is_none() {
        return Some(unfound);
    }
    worked.turn += 1;
    worked.put = worked.turn;
    let mut work = Work::new(MOST_LOOKS, still_wanted);
    let mut found: Vec<(usize, &str, Vec<Cover>)> = Vec::new();
    for (target, steps) in changes.zones() {
        let Target::Zone { object, zone } = target else {
            continue;
        };
        let Some(on) = model.part_at(object) else {
            continue;
        };
        let mut say = |what: String| {
            unfound.push(Unfound {
                zone: target.clone(),
                what,
            });
        };
        let is_taken = |part: &Part| part.parent == Some(on) && part.name == *zone;
        if model.parts.iter().any(is_taken) {
            say("a part of the object has its name: it is left out".to_owned());
            continue;
        }
        if changes.get(target).hidden {
            found.push((on, zone.as_str(), Vec::new()));
            continue;
        }
        match covers(model, on, steps.list(), worked, &mut work) {
            Ok((covers, missed)) => {
                if !covers.is_empty() {
                    found.push((on, zone.as_str(), covers));
                    for step in missed {
                        let step = step + 1;
                        say(format!("its step {step} is too far from the surface"));
                    }
                } else if missed.is_empty() {
                    say("its steps leave nothing of the surface".to_owned());
                } else {
                    say("it is too far from the surface".to_owned());
                }
            }
            Err(Stop::Because(why)) => say(format!("it is left out: {why}")),
            Err(Stop::NotWanted) => return None,
        }
    }
    worked.let_go();

    let mut zones = Vec::with_capacity(found.len());
    for (on, name, covers) in found {
        let mesh = model.parts[on].mesh.filter(|_| !covers.is_empty());
        let mesh = mesh.map(|mesh| {
            let own = &model.meshes[mesh].surfaces;
            let surfaces = covers.iter();
            Mesh {
                name: name.to_owned(),
                surfaces: surfaces
                    .map(|cover| own[cover.surface].apart(&cover.triangles))
                    .collect(),
            }
        });
        let mesh = mesh.map(|mesh| {
            model.meshes.push(mesh);
            model.meshes.len() - 1
        });
        zones.push(ZonePart {
            part: model.parts.len(),
            on,
            covers,
        });
        model.parts.push(Part {
            name: name.to_owned(),
            rank: 1,
            parent: Some(on),
            local: Mat4::IDENTITY,
            world: model.parts[on].world,
            mesh,
            volume: None,
        });
    }
    model.zones = Some(zones);
    Some(unfound)
}

/// The model with the zones of some changes, for who draws it or writes it once. It is the same one when
/// they have none, or when it has them already.
pub fn on<'a>(model: &'a Model, changes: &Changes) -> (Cow<'a, Model>, Vec<Unfound>) {
    if model.zones.is_some() || changes.zones().next().is_none() {
        return (Cow::Borrowed(model), Vec::new());
    }
    let mut own = model.clone();
    let unfound = put(&mut own, changes, &mut Worked::default(), &|| true);
    (Cow::Owned(own), unfound.unwrap_or_default())
}

/// The zone of each triangle of a surface of a part, where one triangle has one material: the last of
/// those that have half of it, by its rank in [`Model::zones`]. There, the soft edge is lost.
pub fn owners(model: &Model, on: usize, surface: usize) -> Vec<Option<usize>> {
    let mesh = model.parts[on].mesh;
    let count = mesh.map_or(0, |mesh| {
        model.meshes[mesh].surfaces[surface].triangles.len()
    });
    let mut owners = vec![None; count];
    for (rank, zone) in model.zones.iter().flatten().enumerate() {
        let of_part = zone.covers.iter().filter(|_| zone.on == on);
        for cover in of_part.filter(|cover| cover.surface == surface) {
            for (triangle, weights) in cover.triangles.iter().zip(&cover.weights) {
                if weights.iter().sum::<f32>() >= 1.5 {
                    owners[*triangle as usize] = Some(rank);
                }
            }
        }
    }
    owners
}

fn take_off(model: &mut Model) {
    let zones = model.zones.take().unwrap_or_default();
    let mesh = zones.iter().find_map(|zone| model.parts[zone.part].mesh);
    if let Some(first) = zones.first() {
        model.parts.truncate(first.part);
    }
    if let Some(mesh) = mesh {
        model.meshes.truncate(mesh);
    }
}

/// What some steps have of each surface of a part, and the ranks of those that found nothing.
fn covers(
    model: &Model,
    on: usize,
    steps: &[Step],
    worked: &mut Worked,
    work: &mut Work,
) -> Result<(Vec<Cover>, Vec<usize>), Stop> {
    let nothing = Stop::Because("the object shows nothing");
    let Some(mesh) = model.parts[on].mesh else {
        return Err(nothing);
    };
    let count = model.meshes[mesh].triangle_count();
    if count == 0 {
        return Err(nothing);
    }
    let too_large = || Stop::Because("the zones of the model have too many triangles");
    work.faces = work.faces.checked_sub(count).ok_or_else(too_large)?;
    let skin = worked.skin(model, (on, mesh), work)?;
    let (weights, missed) = worked.weights(&skin, steps, work)?;
    let mut covers = Vec::new();
    let mut left = weights.corners();
    for (surface, of) in model.meshes[mesh].surfaces.iter().enumerate() {
        let (own, after) = left.split_at(of.triangles.len());
        left = after;
        let own = (0_u32..).zip(own.iter().copied());
        let own = own.filter(|(_, weights)| weights.iter().any(|weight| *weight > 0.0));
        let (triangles, weights): (Vec<u32>, Vec<[f32; 3]>) = own.unzip();
        if !triangles.is_empty() {
            let covered = work.covered.checked_sub(triangles.len());
            work.covered = covered.ok_or_else(too_large)?;
            covers.push(Cover {
                surface,
                triangles,
                weights,
            });
        }
    }
    Ok((covers, missed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zones::Steps;

    /// A square of a hundred faces on a side, whose far half is raised.
    fn sheet() -> Model {
        let mut surface = crate::model::Surface::default();
        for (z, x) in (0..=100).flat_map(|z| (0..=100).map(move |x| (z, x))) {
            let height = if z > 50 { 0.2 } else { 0.0 };
            surface
                .positions
                .push(Vec3::new(x as f32, height * 100.0, z as f32) / 100.0);
        }
        for (z, x) in (0..100).flat_map(|z| (0..100).map(move |x| (z, x))) {
            let a: u32 = z * 101 + x;
            surface
                .triangles
                .extend([[a, a + 101, a + 102], [a, a + 102, a + 1]]);
        }
        surface.normals = vec![Vec3::Y; surface.positions.len()];
        Model {
            parts: vec![Part {
                name: "sheet".into(),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: Some(0),
                volume: None,
            }],
            meshes: vec![Mesh {
                name: String::new(),
                surfaces: vec![surface],
            }],
            ..Model::default()
        }
    }

    fn of(steps: Vec<Step>) -> Changes {
        let mut changes = Changes::default();
        let zone = Target::Zone {
            object: "sheet".into(),
            zone: "near".into(),
        };
        changes.put_zone(zone, Some(Steps::new(steps).unwrap()));
        changes
    }

    /// The work is counted, not timed.
    #[test]
    fn the_last_step_changes_without_the_others() {
        let mut model = sheet();
        let mut worked = Worked::default();
        let mut looks = |steps: Vec<Step>| {
            let asked = std::cell::Cell::new(0);
            let count = || {
                asked.set(asked.get() + 1);
                true
            };
            let unfound = put(&mut model, &of(steps), &mut worked, &count).unwrap();
            assert_eq!(unfound, []);
            asked.get()
        };
        let click = |reach| Step::Region {
            at: Vec3::new(0.5, 0.0, 0.2),
            reach,
        };
        let stroke = |count: usize| Step::Paint {
            places: (0..count)
                .map(|at| Vec3::new(at as f32 / 100.0, 0.2, 0.8))
                .collect(),
            radius: 0.03,
        };
        // What is asked for each step is one, then two for a click, or for a place of a stroke.
        assert_eq!(looks(vec![click(None), stroke(20)]), 1 + 3 + 41);
        assert_eq!(looks(vec![click(None), stroke(20)]), 0);
        assert_eq!(looks(vec![click(None), stroke(21)]), 43);
        // What comes before was kept as it was, for the day the last step is taken back.
        assert_eq!(looks(vec![click(None)]), 0);
        assert_eq!(looks(vec![click(Some(0.5))]), 3);
        // Another reach does not walk on the surface again.
        assert_eq!(looks(vec![click(Some(0.6))]), 1);
        let zones = model.zones.as_ref().unwrap();
        assert_eq!(
            (zones.len(), model.parts.len(), model.meshes.len()),
            (1, 2, 2)
        );
        assert_eq!((worked.made.len(), worked.grown.len()), (1, 1));

        assert_eq!(
            put(&mut model, &of(vec![click(None)]), &mut worked, &|| false),
            None
        );
        assert!(model.zones.is_none() && model.parts.len() == 1);
    }

    /// What is drawn while a zone is chosen is what the model is then given, and costs its other zones
    /// nothing.
    #[test]
    fn a_draft_is_the_zone_that_is_then_put() {
        let mut model = sheet();
        let mut worked = Worked::default();
        let near = Step::Region {
            at: Vec3::new(0.5, 0.0, 0.2),
            reach: None,
        };
        let changes = of(vec![near]);
        put(&mut model, &changes, &mut worked, &|| true).unwrap();
        let asked = std::cell::Cell::new(0);
        let count = || {
            asked.set(asked.get() + 1);
            true
        };

        let down = (Vec3::new(0.3, 5.0, 0.8), Vec3::NEG_Y);
        let at = worked.hit(&model, 0, down, &count).unwrap();
        assert!(at.distance(Vec3::new(0.3, 0.2, 0.8)) < 1e-4, "{at}");
        let aside = (Vec3::new(3.0, 5.0, 0.8), Vec3::NEG_Y);
        assert_eq!(worked.hit(&model, 0, aside, &count), None);

        let reach = worked.first_reach(&model, 0, at, &count).unwrap();
        let far = Step::Region { at, reach: None };
        let drafted = |worked: &mut Worked, reach| {
            let steps = [Step::Region { at, reach }];
            worked.draft(&model, 0, &steps, &count).unwrap().unwrap()
        };
        let first = drafted(&mut worked, None);
        assert_eq!(drafted(&mut worked, Some(reach)), first);
        assert!(
            drafted(&mut worked, Some(reach / 2.0))[0].triangles.len() < first[0].triangles.len()
        );
        let nothing = worked.draft(&model, 0, &[], &count);
        assert_eq!(nothing, Some(Ok(Vec::new())));
        let elsewhere = Step::Region {
            at: Vec3::new(0.1, 0.0, 0.1),
            reach: None,
        };
        assert_eq!(worked.draft(&model, 0, &[elsewhere], &|| false), None);

        // The zone that was there is still known.
        asked.set(0);
        put(&mut model, &changes, &mut worked, &count).unwrap();
        assert_eq!(asked.get(), 0);
        put(&mut model, &of(vec![far]), &mut worked, &count).unwrap();
        assert_eq!(model.zones.as_ref().unwrap()[0].covers, first);
    }

    #[test]
    fn what_a_zone_asks_for_is_bounded() {
        // A brush as large as the sheet, over and over.
        let places = vec![Vec3::new(0.5, 0.0, 0.2); 20_000];
        let radius = 10.0;
        let still_wanted = || true;
        let mut work = Work::new(1_000_000, &still_wanted);
        let steps = [Step::Paint { places, radius }];
        let mut worked = Worked::default();
        let done = covers(&sheet(), 0, &steps, &mut worked, &mut work);
        assert!(matches!(done, Err(Stop::Because(_))));
        assert!(worked.made.is_empty());
    }
}
