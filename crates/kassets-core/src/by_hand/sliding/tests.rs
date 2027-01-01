use super::*;
use crate::by_hand::carrying::Taken;
use crate::by_hand::standing::{Before, Given, Stand, Stands};
use crate::by_hand::writing::Gesture;
use crate::by_hand::{Does, Moved};
use crate::model::{Mesh, Part, Surface};
use crate::solids::{Axis, Place};

const CRATE: &str = "yard/crate";

/// Where the eye is.
const EYE: Vec3 = Vec3::new(0.0, 5.0, 10.0);

/// Where the crate is taken, from the middle of its foot: on its front.
const TAKEN: Vec3 = Vec3::new(0.1, 0.5, 0.5);

pub(crate) struct Yard {
    pub model: Model,
    pub stands: Vec<Stand>,
    /// The parts that draw a rope.
    pub ropes: Vec<usize>,
}

impl Yard {
    /// With a slab whose top is at 0 and whose foot is the lowest point.
    pub fn new() -> Self {
        let mut yard = Self {
            model: Model::default(),
            stands: Vec::new(),
            ropes: Vec::new(),
        };
        yard.put("yard", None, Place::HERE, None);
        yard.put("slab", Some(0), at([0.0, -0.1, 0.0]), Some([8.0, 0.1, 8.0]));
        yard
    }

    /// Adds a part, with a box that stands on its pivot.
    pub fn put(
        &mut self,
        name: &str,
        parent: Option<usize>,
        place: Place,
        size: Option<[f32; 3]>,
    ) -> usize {
        let mesh = size.map(|size| self.mesh(cuboid(size)));
        self.part(name, parent, place, mesh)
    }

    pub fn mesh(&mut self, surface: Surface) -> usize {
        self.model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
        self.model.meshes.len() - 1
    }

    pub fn part(
        &mut self,
        name: &str,
        parent: Option<usize>,
        place: Place,
        mesh: Option<usize>,
    ) -> usize {
        let stand = Stand {
            given: Some(Box::new(Given {
                before: Before {
                    place,
                    is_added: false,
                },
                left: Place::HERE,
                remade: None,
            })),
            ..Stand::of(&place, parent.map(|parent| &self.stands[parent]))
        };
        self.model.parts.push(Part {
            name: name.to_owned(),
            rank: 1,
            parent,
            local: stand.local.matrix(),
            world: stand.world.matrix(),
            mesh,
            volume: None,
        });
        self.stands.push(stand);
        self.stands.len() - 1
    }

    pub fn placer(&self) -> Placer {
        let stands = Stands {
            parts: self.stands.clone(),
            pieces: Arc::default(),
            ropes: (0..self.stands.len())
                .map(|part| self.ropes.contains(&part))
                .collect(),
        };
        Placer::new(&self.model, Arc::new(stands))
    }

    /// Takes the crate, whose foot is at `foot` in the model.
    #[track_caller]
    fn take(&self, foot: Vec3) -> Slide {
        let trees = Arc::new(Trees::new(Arc::new(self.model.clone())));
        let said: (&[Piece], &Worlds) = (&[], &as_made(&trees));
        Slide::new(trees, &self.placer(), said, CRATE, to(foot), None).expect("a piece")
    }
}

/// Where all is as the model was made.
pub(crate) fn as_made(trees: &Trees) -> Worlds {
    trees.worlds(&Puts::default()).unwrap()
}

pub(crate) fn at(at: [f64; 3]) -> Place {
    Place::HERE.moved(at).unwrap()
}

/// A box that stands on the origin.
pub(crate) fn cuboid([width, height, depth]: [f32; 3]) -> Surface {
    let corner = |index: u32| {
        let side = |bit: u32| (index >> bit & 1) as f32;
        let (x, z) = ((side(0) - 0.5) * width, (side(2) - 0.5) * depth);
        Vec3::new(x, side(1) * height, z)
    };
    let sides = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    Surface {
        positions: (0..8).map(corner).collect(),
        triangles: sides
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect(),
        ..Surface::default()
    }
}

/// The line of a pointer that brings what was taken where the foot of the crate is at `foot`.
fn to(foot: Vec3) -> (Vec3, Vec3) {
    (EYE, foot + TAKEN - EYE)
}

#[track_caller]
pub(crate) fn assert_near(found: [f64; 3], expected: [f64; 3], far: f64) {
    let mut both = found.iter().zip(expected);
    let is_near = both.all(|(found, expected)| (found - expected).abs() <= far);
    assert!(is_near, "{found:?}, and not {expected:?}");
}

#[test]
fn a_piece_slides_on_what_looks_up() {
    let mut yard = Yard::new();
    let piece = yard.put("crate", Some(0), at([-2.0, 0.0, 0.0]), Some([1.0; 3]));
    // What it holds is no floor for it.
    yard.put(
        "lid",
        Some(piece),
        at([0.0, 1.0, 0.0]),
        Some([1.2, 0.1, 1.2]),
    );
    yard.put("other", Some(0), at([2.0, 0.0, 0.0]), Some([1.0, 0.8, 1.0]));
    let was = Vec3::new(-2.0, 0.0, 0.0);
    let mut slide = yard.take(was);
    // The first pixel moves nothing.
    assert_eq!(slide.follow(to(was)), [-2.0, 0.0, 0.0]);
    // On the slab, then on the lid of another one, on the edge of its two triangles.
    assert_eq!(
        slide.follow(to(Vec3::new(1.234, 0.0, 2.5))),
        [1.234, 0.0, 2.5]
    );
    assert_eq!(slide.follow(to(Vec3::new(2.0, 0.8, 0.0))), [2.0, 0.8, 0.0]);
    // On its front, which does not look up: it goes down before it, against it, its lid over the top of the other.
    let before = slide.follow(to(Vec3::new(2.0, 0.4, 0.5)));
    assert_near(before, [2.0, 0.0, 1.0], 2e-3);
    // Past the slab, the ground is at the lowest point of the model.
    assert_eq!(
        slide.follow(to(Vec3::new(-5.0, -0.1, 1.0))),
        [-5.0, -0.1, 1.0]
    );
    // Whatever way it went, it is back where it was.
    assert_eq!(slide.follow(to(was)), [-2.0, 0.0, 0.0]);
}

#[test]
fn a_piece_that_a_hand_put_under_all_is_no_ground_for_itself() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 0.0]), Some([1.0; 3]));
    let does = Does::Moves(Moved {
        at: Some([-2.0, -3.0, 0.0]),
        ..Moved::default()
    });
    let pieces = [Piece {
        line: 1,
        key: CRATE.to_owned(),
        does,
        meant: Arc::default(),
    }];
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let placer = yard.placer();
    let puts = placer.put(&pieces).unwrap();
    let worlds = trees.worlds(&puts).unwrap();
    let said: (&[Piece], &Worlds) = (&pieces, &worlds);
    let line = to(Vec3::new(-2.0, -3.0, 0.0));
    let mut slide = Slide::new(trees, &placer, said, CRATE, line, None).expect("a piece");
    // Past the slab, it comes up to the foot of it.
    let there = slide.follow(to(Vec3::new(-9.0, -3.0, 1.0)));
    assert_near(there, [-9.0, -0.1, 1.0], 2e-3);
    // The check has the same ground.
    let ground = Ground::of(&yard.model, &placer, (&pieces, &puts));
    assert!(ground.holds(-0.1) && ground.holds(0.0) && !ground.holds(-3.0));
}

#[test]
fn a_rope_that_hangs_low_is_no_ground() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 0.0]), Some([1.0; 3]));
    // It sags 2 m under the slab, beside it, from a post that is on it.
    yard.put("post", Some(0), at([3.9, 0.0, 0.0]), Some([0.1, 2.0, 0.1]));
    let rope = yard.put(
        "rope",
        Some(0),
        at([4.5, -2.0, 0.0]),
        Some([1.0, 4.0, 0.03]),
    );
    yard.ropes.push(rope);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 0.0));
    // Past the slab, it stands as low as the slab, and not where the rope sags.
    let there = slide.follow(to(Vec3::new(-5.0, -0.1, 1.0)));
    assert_eq!(there, [-5.0, -0.1, 1.0]);
    let ground = Ground::of(&yard.model, &yard.placer(), (&[], &Puts::default()));
    assert!(ground.holds(-0.1) && !ground.holds(-2.0));
}

#[test]
fn a_low_line_moves_a_piece_across_only() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-1.0, 0.0, 1.0]), Some([1.0; 3]));
    let mut slide = yard.take(Vec3::new(-1.0, 0.0, 1.0));
    assert_eq!(
        slide.follow(to(Vec3::new(-1.0, 0.0, 2.0))),
        [-1.0, 0.0, 2.0]
    );
    // Nine degrees under the horizon, then over it: 8 m before the eye, as it was.
    for down in [9.0_f32, 0.0, -30.0] {
        let along = Vec3::new(0.0, -down.to_radians().tan(), -1.0);
        let [x, y, z] = slide.follow((EYE, along));
        assert_near([x, y, z], [-0.1, 0.0, 2.0], 1e-3);
    }
}

#[test]
fn a_piece_seen_over_another_does_not_go_on_it_at_once() {
    let mut yard = Yard::new();
    // Tall, behind a low one that hides its foot.
    yard.put(
        "crate",
        Some(0),
        at([0.0, 0.0, -1.0]),
        Some([1.0, 2.0, 1.0]),
    );
    yard.put("other", Some(0), at([0.0, 0.0, 0.0]), Some([1.0, 0.6, 0.8]));
    let was = Vec3::new(0.0, 0.0, -1.0);
    let mut slide = yard.take(was);
    assert_eq!(slide.follow(to(was)), [0.0, 0.0, -1.0]);
    let beside = Vec3::new(0.01, 0.0, -1.0);
    assert_eq!(slide.follow(to(beside)), [0.01, 0.0, -1.0]);
    // Once it was left, it is a floor as any other.
    slide.follow(to(Vec3::new(3.0, 0.0, -1.0)));
    assert_eq!(slide.follow(to(Vec3::new(0.0, 0.6, 0.1))), [0.0, 0.6, 0.1]);
}

#[test]
fn a_pile_is_dragged_over_where_it_was() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), Place::HERE, Some([1.0; 3]));
    yard.put("high", Some(0), at([0.0, 1.0, 0.0]), Some([1.0; 3]));
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let placer = yard.placer();
    let said: (&[Piece], &Worlds) = (&[], &as_made(&trees));
    let load = Load::new(&trees, &placer, said, CRATE).expect("a piece");
    assert_eq!(load.keys().collect::<Vec<_>>(), ["yard/high"]);
    let line = to(Vec3::ZERO);
    let mut slide = Slide::new(trees, &placer, said, CRATE, line, Some(&load)).expect("a piece");
    // These lines go through where the higher one was.
    for z in [-2.5, 2.0, -3.5] {
        let there = Vec3::new(0.0, 0.0, z);
        assert_eq!(slide.follow(to(there)), [0.0, 0.0, f64::from(z)]);
    }
}

#[test]
fn a_piece_goes_down_along_a_steep_side() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 0.0]), Some([1.0; 3]));
    // A cone of four sides, at 75 degrees from the ground.
    let (half, steep) = (0.5_f32, 75.0_f32.to_radians().tan());
    let corners = [[-half, half], [half, half], [half, -half], [-half, -half]];
    let base = corners.map(|[x, z]| Vec3::new(x, 0.0, z));
    let top = Vec3::new(0.0, half * steep, 0.0);
    let cone = yard.mesh(Surface {
        positions: base.into_iter().chain([top]).collect(),
        triangles: vec![
            [0, 1, 4],
            [1, 2, 4],
            [2, 3, 4],
            [3, 0, 4],
            [0, 2, 1],
            [0, 3, 2],
        ],
        ..Surface::default()
    });
    yard.part("cone", Some(0), at([2.0, 0.0, 0.0]), Some(cone));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 0.0));
    // On the side that is before the eye, a metre high: it stands against the foot of that side, which
    // comes out farther.
    let far = half - 1.0 / steep;
    let foot = slide.follow(to(Vec3::new(2.0, 1.0, far)));
    assert_near(foot, [2.0, 0.0, f64::from(half) + 0.5], 2e-3);
}

/// The line of a pointer that brings the foot of the piece to `foot`, wherever it was taken.
fn towards(slide: &Slide, foot: Vec3) -> (Vec3, Vec3) {
    (EYE, foot - (EYE + slide.shift.as_vec3()))
}

/// A wall 2 m high whose front, which the eye sees, is at z = -0.9.
fn put_wall(yard: &mut Yard) {
    yard.put("wall", Some(0), at([0.0, 0.0, -1.0]), Some([6.0, 2.0, 0.2]));
}

#[test]
fn a_crate_dragged_to_a_wall_stands_against_it() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let there = slide.follow(towards(&slide, Vec3::new(1.0, 0.6, -0.9)));
    assert_near(there, [1.0, 0.0, -0.4], 2e-3);
    // What it is lined up with may move it along the wall, or away from it, and not into it.
    assert!(!slide.goes_into([1.03, 0.0, -0.4]) && !slide.goes_into([1.0, 0.0, -0.37]));
    assert!(slide.goes_into([1.0, 0.0, -0.43]));

    // A place that a nearer crate hides: the line meets its front first, 0.45 m high.
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    yard.put("other", Some(0), at([1.0, 0.0, 0.0]), Some([0.8; 3]));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let hidden = slide.follow(to(Vec3::new(1.0, 0.0, -0.6)));
    assert_near(hidden, [0.891, 0.0, 0.9], 2e-3);
}

#[test]
fn a_turned_crate_stands_against_a_wall_by_its_corner() {
    let mut yard = Yard::new();
    let turned = Place::HERE.turned(Axis::Y, 30.0).unwrap();
    let turned = turned.moved([-2.0, 0.0, 2.0]).unwrap();
    yard.put("crate", Some(0), turned, Some([1.0; 3]));
    put_wall(&mut yard);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let there = slide.follow(towards(&slide, Vec3::new(0.5, 0.5, -0.9)));
    // Half of its side, along and across: as far as its corner reaches.
    let corner = 0.5 * (30.0_f64.to_radians().cos() + 30.0_f64.to_radians().sin());
    assert_near(there, [0.5, 0.0, -0.9 + corner], 2e-3);
}

#[test]
fn a_pile_dragged_to_a_wall_goes_as_one() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    yard.put("high", Some(0), at([-2.0, 1.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let placer = yard.placer();
    let said: (&[Piece], &Worlds) = (&[], &as_made(&trees));
    let load = Load::new(&trees, &placer, said, CRATE).expect("a piece");
    let line = to(Vec3::new(-2.0, 0.0, 2.0));
    let mut slide = Slide::new(trees, &placer, said, CRATE, line, Some(&load)).expect("a piece");
    // On the wall where the one on top will be.
    let there = slide.follow(towards(&slide, Vec3::new(0.5, 1.5, -0.9)));
    assert_near(there, [0.5, 0.0, -0.4], 2e-3);
    let riders = load.follow(there, 0.0);
    let [(key, Gesture::Moves { at: Some(high), .. })] = &riders[..] else {
        panic!("{riders:?}");
    };
    assert_eq!(key, "yard/high");
    assert_near(*high, [0.5, 1.0, -0.4], 2e-3);
}

#[test]
fn a_crate_dragged_along_a_wall_stays_against_it() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    // Farther than it reaches, it is where the pointer is.
    let far = slide.follow(towards(&slide, Vec3::new(-1.0, 0.0, -0.3)));
    assert_near(far, [-1.0, 0.0, -0.3], 2e-3);
    // Then nearer on the floor, at the foot of the wall, up it and along it: against it all the way.
    for [x, y, z] in [
        [-1.0, 0.0, -0.45],
        [-1.0, 0.0, -0.7],
        [-0.5, 0.0, -0.88],
        [-0.5, 0.02, -0.9],
        [-0.5, 0.3, -0.9],
        [0.0, 0.9, -0.9],
        [1.5, 0.9, -0.9],
        [2.0, 1.6, -0.9],
    ] {
        let there = slide.follow(towards(&slide, Vec3::new(x, y, z)));
        assert_near(there, [f64::from(x), 0.0, -0.4], 2e-3);
    }
}

#[test]
fn a_crate_between_two_walls_that_has_no_room_is_where_the_pointer_is() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    // 0.4 m before the wall, low enough for the line to pass over it.
    yard.put("low", Some(0), at([0.0, 0.0, -0.4]), Some([6.0, 0.9, 0.2]));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let there = slide.follow(towards(&slide, Vec3::new(0.5, 0.8, -0.9)));
    assert_near(there, [0.5, 0.0, -0.9], 2e-3);
}

/// A wall 2 m high along the one of [`put_wall`], whose side that the eye sees is at x = 1.5: a corner.
fn put_side_wall(yard: &mut Yard) {
    yard.put("side", Some(0), at([1.6, 0.0, 0.5]), Some([0.2, 2.0, 3.0]));
}

#[test]
fn a_crate_dragged_into_a_corner_stands_against_both_walls() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    put_side_wall(&mut yard);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    // It would go 200 mm into the side.
    let there = slide.follow(towards(&slide, Vec3::new(1.2, 0.6, -0.9)));
    assert_near(there, [1.0, 0.0, -0.4], 2e-3);
    assert!(!slide.goes_into([1.0, 0.0, -0.4]));
}

#[test]
fn a_crate_slid_along_a_wall_into_a_corner_stands_against_both_walls() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    put_side_wall(&mut yard);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let there = slide.follow(towards(&slide, Vec3::new(0.0, 0.6, -0.9)));
    assert_near(there, [0.0, 0.0, -0.4], 2e-3);
    // 100, then 400 mm into the side.
    for x in [1.1, 1.4] {
        let there = slide.follow(towards(&slide, Vec3::new(x, 0.9, -0.9)));
        assert_near(there, [1.0, 0.0, -0.4], 2e-3);
    }
}

#[test]
fn a_crate_between_two_sides_nearer_than_it_is_wide_stays_in_them() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    put_wall(&mut yard);
    put_side_wall(&mut yard);
    // Its side that the crate meets is at x = 0.7: 800 mm from the other one.
    yard.put("left", Some(0), at([0.6, 0.0, 0.5]), Some([0.2, 2.0, 3.0]));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let there = slide.follow(towards(&slide, Vec3::new(1.1, 0.6, -0.9)));
    assert_near(there, [1.1, 0.0, -0.4], 2e-3);
}

/// A round thing that stands on its pivot, of rings `[height, radius]` from its foot up, closed at both ends.
/// The first corner of each ring looks at the eye, along Z.
fn lathe(rings: &[[f32; 2]], sides: u32) -> Surface {
    let count = rings.len() as u32;
    let ring = |&[height, radius]: &[f32; 2]| {
        (0..sides).map(move |side| {
            let (sin, cos) = (side as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            Vec3::new(radius * sin, height, radius * cos)
        })
    };
    let mut positions: Vec<Vec3> = rings.iter().flat_map(ring).collect();
    let at = |ring: u32, side: u32| ring * sides + side % sides;
    let mut triangles = Vec::new();
    for ring in 0..count - 1 {
        for side in 0..sides {
            let [a, b] = [at(ring, side), at(ring, side + 1)];
            let [c, d] = [at(ring + 1, side + 1), at(ring + 1, side)];
            triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    let [foot, top] = [rings[0][0], rings[count as usize - 1][0]];
    positions.extend([Vec3::new(0.0, foot, 0.0), Vec3::new(0.0, top, 0.0)]);
    let [under, over] = [count * sides, count * sides + 1];
    for side in 0..sides {
        triangles.push([under, at(0, side + 1), at(0, side)]);
        triangles.push([over, at(count - 1, side), at(count - 1, side + 1)]);
    }
    Surface {
        positions,
        triangles,
        ..Surface::default()
    }
}

/// The middle of a face of a [lathe] of so many sides, at a height where it is so far from its axis.
fn on_face(radius: f64, sides: u32, face: u32, height: f64) -> Vec3 {
    let (sin, cos) = ((f64::from(face) + 0.5) * std::f64::consts::TAU / f64::from(sides)).sin_cos();
    let far = radius * (std::f64::consts::PI / f64::from(sides)).cos();
    DVec3::new(far * sin, height, far * cos).as_vec3()
}

#[test]
fn a_crate_stands_against_a_round_post() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    let post = yard.mesh(lathe(&[[0.0, 0.1], [2.0, 0.1]], 32));
    yard.part("post", Some(0), Place::HERE, Some(post));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    // On a face that looks 28 degrees aside, whose plane the crate would touch by a corner 96 mm off.
    let there = slide.follow(towards(&slide, on_face(0.1, 32, 2, 0.6)));
    // Its back against the corner of the post that is nearest to the eye.
    assert_near(there, [0.321, 0.0, 0.6], 2e-3);
}

#[test]
fn a_crate_stands_against_the_corner_of_a_wall() {
    let mut yard = Yard::new();
    let turned = Place::HERE.turned(Axis::Y, 30.0).unwrap();
    let turned = turned.moved([-2.0, 0.0, 2.0]).unwrap();
    yard.put("crate", Some(0), turned, Some([1.0; 3]));
    put_wall(&mut yard);
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    // 100 mm from the end of the wall: the corner of the crate that the face puts against it is past that
    // end, and the crate would stand 48 mm off.
    let there = slide.follow(towards(&slide, Vec3::new(2.9, 0.5, -0.9)));
    assert_near(there, [2.9, 0.0, -0.265], 2e-3);
}

#[test]
fn a_barrel_stands_against_a_barrel() {
    let mut yard = Yard::new();
    let barrel = yard.mesh(lathe(&[[0.0, 0.25], [0.45, 0.3], [0.9, 0.25]], 16));
    yard.part("crate", Some(0), at([-2.0, 0.0, 2.0]), Some(barrel));
    yard.part("other", Some(0), Place::HERE, Some(barrel));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    // Over the belly, where it is narrower: the face would put one belly 27 mm into the other.
    let there = slide.follow(towards(
        &slide,
        on_face(0.3 - 0.05 / 0.45 * 0.25, 16, 0, 0.7),
    ));
    // The bellies face to face.
    let way = on_face(1.0, 16, 0, 0.0).as_dvec3().normalize();
    let far = 2.0 * 0.3 * (std::f64::consts::PI / 16.0).cos();
    assert_near(there, (way * far).to_array(), 2e-3);
}

#[test]
fn a_crate_never_goes_behind_the_post_it_is_dragged_to() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
    // Its cap is steep: seen from high over it, the far side of that looks away from the eye.
    let post = yard.mesh(lathe(&[[0.0, 0.15], [1.0, 0.15], [1.3, 0.02]], 32));
    yard.part("post", Some(0), Place::HERE, Some(post));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
    let (eye, shift) = (Vec3::new(0.0, 8.5, 2.0), slide.shift.as_vec3());
    let on_cap = |turn: f32| {
        let (sin, cos) = turn.sin_cos();
        let on_cap = Vec3::new(0.07 * sin, 1.15, 0.07 * cos);
        (eye, on_cap - (eye + shift))
    };
    let there = slide.follow(on_cap(std::f32::consts::PI * 33.0 / 32.0));
    // Its face would have put it 0.6 m behind: it comes from the side of the eye, against the post.
    assert_near(there, [-0.163, 0.0, 0.65], 2e-3);
    // From the front of the cap to its back, by less than 1.5 degrees: it goes around the post, and from one
    // step to the next no farther than between two faces before the cap turns away, 169 mm. It went 0.8 m
    // where a face of the cap turned away.
    let steps = 128;
    let feet: Vec<DVec3> = (0..=steps)
        .map(|step| std::f32::consts::PI * step as f32 / steps as f32)
        .map(|turn| DVec3::from_array(slide.follow(on_cap(turn))))
        .collect();
    let longest = feet.windows(2).map(|two| two[0].distance(two[1]));
    let longest = longest.fold(0.0, f64::max);
    assert!(longest < 0.2, "{longest} m");
}

/// Drums 0.3 m wide and 1 m high, in a row along Z from the origin, 0.7 m apart, as one surface.
fn drums(count: u32) -> Surface {
    let mut row = Surface::default();
    for drum in 0..count {
        let shape = lathe(&[[0.0, 0.3], [1.0, 0.3]], 16);
        let (first, along) = (row.positions.len() as u32, -0.7 * drum as f32);
        let corners = shape.positions.iter().map(|it| *it + Vec3::Z * along);
        row.positions.extend(corners);
        let triangles = shape.triangles.iter().map(|it| it.map(|at| at + first));
        row.triangles.extend(triangles);
    }
    row
}

#[test]
fn a_crate_dragged_to_a_drum_of_a_dense_part_stands_against_it() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([0.2, 0.0, -2.6]), Some([1.0; 3]));
    let row = yard.mesh(drums(3));
    yard.part("drums", Some(0), Place::HERE, Some(row));
    let mut slide = yard.take(Vec3::new(0.2, 0.0, -2.6));
    // Behind the row, it is seen over the last drum as it is taken.
    assert!(!slide.before.is_empty());
    // To the face of the first one: the line goes on through the row, which it never leaves, and lands
    // between the drums.
    let there = slide.follow(towards(&slide, on_face(0.3, 16, 0, 0.6)));
    // It comes on its way until it is against the last one, and goes into none.
    assert!(there[2] > -2.25, "{there:?}");
    for drum in [0.0, -0.7, -1.4] {
        let off = |from: f64, to: f64| ((from - to).abs() - 0.5).max(0.0);
        let far = off(there[0], 0.0).hypot(off(there[2], drum));
        assert!(far >= 0.29, "{there:?} is {far} m from the drum at {drum}");
    }
    // It stays there as the pointer goes on.
    let again = slide.follow(towards(&slide, on_face(0.3, 16, 1, 0.5)));
    assert!(again[2] < -2.1, "{again:?}");
}

#[test]
fn a_crate_against_a_flat_wall_stands_where_it_did() {
    let corner = 0.5 * (30.0_f64.to_radians().cos() + 30.0_f64.to_radians().sin());
    for (turn, z) in [(0.0, -0.4), (30.0, -0.9 + corner)] {
        let mut yard = Yard::new();
        let place = Place::HERE.turned(Axis::Y, turn).unwrap();
        yard.put(
            "crate",
            Some(0),
            place.moved([-2.0, 0.0, 2.0]).unwrap(),
            Some([1.0; 3]),
        );
        put_wall(&mut yard);
        let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
        let there = slide.follow(towards(&slide, Vec3::new(0.5, 0.6, -0.9)));
        assert_eq!(there, to_millimetre([0.5, 0.0, z]));
        // The shape was looked at, and found where the face is: the place is not changed by a bit.
        let (out, wall) = (slide.against.expect("a side"), slide.others.len() - 1);
        let deep = slide.reach(out) + slide.reach(-out);
        let touches = || Touches {
            work: Work::of(TOUCHES),
            cut: Vec::new(),
        };
        let far = slide
            .touch(slide.now, out, wall, [-deep, deep], &mut touches())
            .expect("a touch");
        assert!(far.abs() < FLAT, "{far}");
        assert_eq!(
            slide.stand(slide.now, out, wall, &mut touches()).to_array(),
            slide.now.to_array()
        );
    }
}

/// The work is counted, not timed, as for [`a_large_model_is_not_looked_at_whole`].
#[test]
fn against_a_large_shape_it_stands_as_before() {
    // The face 20 degrees aside, of a tower 4 m wide whose axis is 3 m away.
    let (sin, cos) = (14.5 * std::f64::consts::TAU / 256.0).sin_cos();
    let way = DVec3::new(sin, 0.0, cos);
    let face = on_face(2.0, 256, 14, 0.6) - Vec3::Z * 3.0;
    let before = face.as_dvec3().with_y(0.0) + way * 0.5 * (sin + cos);
    // With a ring each quarter of a millimetre, two millions of triangles: the crate touches a thousand
    // of them along its corner. With two rings, it comes 22 mm nearer, by that corner.
    for (rings, expected) in [(4_000, before), (1, before - way * 0.0218)] {
        let is_cut = rings > 1;
        let mut yard = Yard::new();
        yard.put("crate", Some(0), at([-2.0, 0.0, 2.0]), Some([1.0; 3]));
        let rings: Vec<[f32; 2]> = (0..=rings)
            .map(|ring| [ring as f32 / rings as f32, 2.0])
            .collect();
        let tower = yard.mesh(lathe(&rings, 256));
        yard.part("tower", Some(0), at([0.0, 0.0, -3.0]), Some(tower));
        let mut slide = yard.take(Vec3::new(-2.0, 0.0, 2.0));
        let there = slide.follow(towards(&slide, face));
        assert_near(there, expected.to_array(), 2e-3);
        assert!(
            slide.looks.get() < TOUCHES + 5_000,
            "{} looks",
            slide.looks.get()
        );
        // Past the bound, the tower is stood against by its face until the crate is let go: it is not looked
        // at again, and the crate does not flip between two places from one move to the next.
        assert_eq!(slide.cut.is_empty(), !is_cut);
        assert_eq!(slide.follow(towards(&slide, face)), there);
        if is_cut {
            assert!(slide.looks.get() < 5_000, "{} looks", slide.looks.get());
        }
    }
}

#[test]
fn a_table_over_a_stool_goes_on_it_only_once_it_comes_back() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), Place::HERE, Some([1.2, 0.75, 1.0]));
    yard.put("stool", Some(0), Place::HERE, Some([0.4, 0.3, 0.4]));
    let mut slide = yard.take(Vec3::ZERO);
    assert_eq!(slide.follow(to(Vec3::ZERO)), [0.0, 0.0, 0.0]);
    let beside = Vec3::new(0.01, 0.0, 0.0);
    assert_eq!(slide.follow(to(beside)), [0.01, 0.0, 0.0]);
    // Dragged away and back, on its lid.
    assert_eq!(slide.follow(to(Vec3::new(3.0, 0.0, 0.0))), [3.0, 0.0, 0.0]);
    assert_eq!(slide.follow(to(Vec3::new(0.0, 0.3, 0.0))), [0.0, 0.3, 0.0]);
}

#[test]
fn a_piece_that_is_sunk_goes_as_deep_in_what_it_goes_on() {
    // In the slab, which is 10 cm thick, then through it: the ground is then at the foot of the piece, or under
    // it when another one is longer.
    for (deep, longest) in [(0.02, None), (0.4, None), (0.4, Some(-0.6))] {
        let mut yard = Yard::new();
        yard.put("crate", Some(0), at([-2.0, -deep, 0.0]), Some([1.0; 3]));
        yard.put("other", Some(0), at([2.0, 0.0, 0.0]), Some([1.0, 0.8, 1.0]));
        if let Some(low) = longest {
            yard.put(
                "post",
                Some(0),
                at([-3.5, low, -3.0]),
                Some([0.1, 1.0, 0.1]),
            );
        }
        let mut slide = yard.take(Vec3::new(-2.0, -deep as f32, 0.0));
        assert_near([slide.depth(), 0.0, 0.0], [deep, 0.0, 0.0], 1e-6);
        // The first pixel moves it aside only.
        let there = Vec3::new(-1.99, -deep as f32, 1.0);
        assert_eq!(slide.follow(to(there)), [-1.99, -deep, 1.0], "{longest:?}");
        // On the lid of another one, and past its edge.
        let on_lid = slide.follow(to(Vec3::new(2.45, 0.8 - deep as f32, 0.0)));
        assert_eq!(on_lid, [2.45, to_millimetre([0.8 - deep; 3])[0], 0.0]);
        assert_eq!(slide.settle(on_lid), on_lid);
        let past = [2.55, on_lid[1], 0.0];
        assert_eq!(slide.settle(past), [2.55, -deep, 0.0]);
    }
}

#[test]
fn a_piece_leaves_its_pot_as_deep_as_it_was() {
    let mut yard = Yard::new();
    // The pot is on the slab, and so is what the piece goes on next.
    yard.put("pot", Some(0), Place::HERE, Some([2.0, 0.5, 2.0]));
    yard.put("crate", Some(0), at([0.0, 0.3, 0.0]), Some([1.0; 3]));
    let mut slide = yard.take(Vec3::new(0.0, 0.3, 0.0));
    assert_eq!(slide.follow(to(Vec3::new(0.2, 0.3, 0.1))), [0.2, 0.3, 0.1]);
    assert_eq!(
        slide.follow(to(Vec3::new(3.0, -0.2, 0.0))),
        [3.0, -0.2, 0.0]
    );
}

#[test]
fn a_piece_in_the_earth_under_a_paving_is_as_deep_as_both() {
    let mut yard = Yard::new();
    yard.put(
        "earth",
        Some(0),
        at([0.0, -1.1, 0.0]),
        Some([8.0, 1.0, 8.0]),
    );
    // A wall that is higher than the piece stands around it: it is not in what holds it.
    yard.put("wall", Some(0), Place::HERE, Some([0.4, 3.0, 0.4]));
    yard.put("crate", Some(0), at([0.0, -0.4, 0.0]), Some([1.0; 3]));
    assert_near(
        [yard.take(Vec3::new(0.0, -0.4, 0.0)).depth(), 0.0, 0.0],
        [0.4, 0.0, 0.0],
        1e-6,
    );
}

#[test]
fn a_piece_that_floats_or_only_meets_another_rests() {
    // Over the slab, with a beam through it, then on the slab, with a lower crate through it.
    let beam = ([0.0, 0.9, 0.0], [6.0, 0.1, 0.2]);
    let low = ([0.3, 0.0, 0.0], [1.0, 0.5, 1.0]);
    for (height, (other, size)) in [(0.6, beam), (0.0, low)] {
        let mut yard = Yard::new();
        yard.put("crate", Some(0), at([0.0, height, 0.0]), Some([1.0; 3]));
        yard.put("other", Some(0), at(other), Some(size));
        let mut slide = yard.take(Vec3::new(0.0, height as f32, 0.0));
        assert_eq!(slide.depth(), 0.0, "{size:?}");
        let there = Vec3::new(-2.0, 0.0, 2.0);
        assert_eq!(slide.follow(to(there))[1], 0.0, "{size:?}");
        assert_eq!(slide.settle([-2.0, 0.0, 2.0])[1], 0.0, "{size:?}");
    }
}

#[test]
fn a_piece_lined_up_past_an_edge_goes_down() {
    let mut yard = Yard::new();
    yard.put("crate", Some(0), at([-2.0, 0.0, 0.0]), Some([1.0; 3]));
    yard.put("other", Some(0), at([2.0, 0.0, 0.0]), Some([1.0, 0.8, 1.0]));
    yard.put("low", Some(0), at([0.0, 0.0, 2.0]), Some([1.0, 0.3, 1.0]));
    let mut slide = yard.take(Vec3::new(-2.0, 0.0, 0.0));
    let on_lid = slide.follow(to(Vec3::new(2.45, 0.8, 0.0)));
    assert_eq!(on_lid, [2.45, 0.8, 0.0]);
    assert_eq!(slide.settle(on_lid), on_lid);
    // A line takes its middle past the edge of the lid, then over what is low.
    assert_eq!(slide.settle([2.55, 0.8, 0.0]), [2.55, 0.0, 0.0]);
    assert_eq!(slide.settle([0.0, 0.0, 1.6]), [0.0, 0.3, 1.6]);
}

#[test]
fn a_piece_in_a_group_goes_where_the_pointer_is() {
    let group = at([1.0, 0.0, -0.5]).turned(Axis::Y, 37.0).unwrap();
    for group in [group, group.mirrored(Axis::X)] {
        let mut yard = Yard::new();
        let group = yard.put("row", Some(0), group, None);
        let piece = yard.put("crate", Some(group), at([0.5, 0.0, 0.25]), Some([1.0; 3]));
        let key = "yard/row/crate";
        let was = yard.model.parts[piece].pivot();
        let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
        let placer = yard.placer();
        // Taken anywhere: the line passes beside it.
        let line = (EYE, was + Vec3::X - EYE);
        let said: (&[Piece], &Worlds) = (&[], &as_made(&trees));
        let mut slide = Slide::new(trees, &placer, said, key, line, None).unwrap();
        let by = Vec3::new(-1.5, 0.0, 0.75);
        // On the ground, a way of the pointer there is one of the piece.
        let from = EYE + slide.shift.as_vec3();
        let place = slide.follow((EYE, was + by - from));
        let does = Does::Moves(Moved {
            at: Some(place),
            ..Moved::default()
        });
        let text = Piece {
            line: 1,
            key: key.to_owned(),
            does,
            meant: Arc::default(),
        };
        let puts = placer.put(&[text]).unwrap();
        let pivot = puts.moved[0].world.w_axis.truncate();
        assert!(pivot.distance(was + by) < 2e-3, "{pivot} {was}");
    }
}

#[test]
fn a_line_finds_the_part_that_is_under_it() {
    let mut yard = Yard::new();
    let near = yard.put("crate", Some(0), at([0.0, 0.0, 1.0]), Some([1.0; 3]));
    let far = yard.put("other", Some(0), at([0.0, 0.0, -1.0]), Some([1.0; 3]));
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let line = (EYE, Vec3::new(0.0, 0.5, 0.0) - EYE);
    let with = |puts: &Puts| Under::new(trees.clone(), Arc::new(puts.clone()));
    let under = |puts: &Puts| with(puts).first(line, |_| true);
    assert_eq!(under(&Puts::default()), Some(near));
    let beside = (EYE, Vec3::new(50.0, 0.0, 0.0) - EYE);
    assert_eq!(with(&Puts::default()).first(beside, |_| true), None);
    // One that is not seen is not there, nor one that was taken away.
    let seen = with(&Puts::default()).first(line, |part| part != near);
    assert_eq!(seen, Some(far));
    let gone = |gone: Vec<usize>| Puts {
        moved: Vec::new(),
        gone,
    };
    assert_eq!(under(&gone(vec![near])), Some(far));
    let slab = 1;
    assert_eq!(under(&gone(vec![near, far])), Some(slab));
    // One that was moved is where it is now.
    let there = Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0));
    let moved = Puts {
        moved: vec![super::super::standing::Put {
            part: far,
            local: there,
            world: there,
        }],
        gone: vec![near],
    };
    assert_eq!(under(&moved), Some(far));
    assert!(with(&moved).is_of(&trees, &moved) && !with(&moved).is_of(&trees, &Puts::default()));
}

#[test]
fn of_two_that_are_as_near_the_first_is_under_a_line() {
    let mut yard = Yard::new();
    let crate_ = yard.put("crate", Some(0), Place::HERE, Some([1.0; 3]));
    // As a zone is, which has the triangles of its part.
    for name in ["one", "two", "three"] {
        yard.put(name, Some(crate_), Place::HERE, Some([1.0; 3]));
    }
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let under = Under::new(trees, Arc::default());
    let line = (EYE, Vec3::new(0.1, 0.5, 0.0) - EYE);
    assert_eq!(under.first(line, |_| true), Some(crate_));
    assert_eq!(under.first(line, |part| part > crate_), Some(crate_ + 1));
}

#[test]
fn the_piece_under_the_pointer_is_found_by_the_tree() {
    let mut yard = Yard::new();
    let count = 400;
    let place = |rank: usize| [(rank % 20) as f64 * 2.0, 0.0, (rank / 20) as f64 * -2.0];
    let pieces: Vec<usize> = (0..count)
        .map(|rank| {
            let name = format!("crate_{rank}");
            yard.put(&name, Some(0), at(place(rank)), Some([1.0; 3]))
        })
        .collect();
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let over = |x: f32, z: f32| (Vec3::new(x, 5.0, z), Vec3::NEG_Y);
    let as_made = Under::new(trees.clone(), Arc::default());
    assert!(as_made.moved.parts.is_empty());
    let mut most = 0;
    for (rank, piece) in pieces.iter().enumerate() {
        let [x, _, z] = place(rank).map(|it| it as f32);
        let found = as_made.nearest(over(x + 0.1, z + 0.2), |_| true);
        assert_eq!(found.met, Some(*piece));
        most = most.max(found.looks);
    }
    assert!((1..count / 2).contains(&most), "{most} looks");

    // Only what a hand moved is looked at apart: it is where it is now, and not where it was.
    let there = Mat4::from_translation(Vec3::new(-5.0, 0.0, 3.0));
    let put = |part: usize| super::super::standing::Put {
        part,
        local: there,
        world: there,
    };
    let puts = Puts {
        moved: vec![put(pieces[0]), put(pieces[1])],
        gone: vec![pieces[1], pieces[2]],
    };
    let under = Under::new(trees, Arc::new(puts));
    let moved = under.moved.parts.iter().map(|(part, _)| *part);
    assert_eq!(moved.collect::<Vec<_>>(), [pieces[0]]);
    assert_eq!(under.first(over(-4.9, 3.1), |_| true), Some(pieces[0]));
    for rank in [0, 1, 2] {
        let [x, _, z] = place(rank).map(|it| it as f32);
        let found = under.first(over(x + 0.1, z + 0.2), |_| true);
        assert!(found.is_none_or(|part| !pieces.contains(&part)));
    }
    let [x, _, z] = place(3).map(|it| it as f32);
    assert_eq!(
        under.first(over(x + 0.1, z + 0.2), |_| true),
        Some(pieces[3])
    );
}

/// The work is counted, not timed: the machine of the tests is slow and shared.
#[test]
fn a_large_model_is_not_looked_at_whole() {
    const SIDE: u32 = 58;
    let mut yard = Yard::new();
    // Sixty meshes of 6,728 triangles, each shown by five parts: two millions of them.
    let meshes: Vec<usize> = (0..60)
        .map(|mesh| {
            let mut surface = Surface::default();
            for z in 0..=SIDE {
                for x in 0..=SIDE {
                    let (x, z) = (x as f32 / SIDE as f32, z as f32 / SIDE as f32);
                    let height = 0.3 + 0.1 * (x * 9.0 + mesh as f32).sin() * (z * 9.0).cos();
                    surface.positions.push(Vec3::new(x - 0.5, height, z - 0.5));
                }
            }
            for z in 0..SIDE {
                for x in 0..SIDE {
                    let at = z * (SIDE + 1) + x;
                    let (right, below) = (at + 1, at + SIDE + 1);
                    let both = [[at, below, right], [right, below, below + 1]];
                    surface.triangles.extend(both);
                }
            }
            yard.mesh(surface)
        })
        .collect();
    for piece in 0..300 {
        let (row, rank) = (piece / 20, piece % 20);
        let place = at([rank as f64 * 1.1 - 10.0, 0.0, row as f64 * -1.1]);
        let mesh = meshes[piece % meshes.len()];
        yard.part(&format!("crate_{piece}"), Some(0), place, Some(mesh));
    }
    assert!(yard.model.triangle_count() > 2_000_000);
    yard.put("crate", Some(0), at([0.0, 0.0, 2.0]), Some([1.0; 3]));
    let mut slide = yard.take(Vec3::new(0.0, 0.0, 2.0));
    let mut most = 0;
    for step in 0..200 {
        let along = Vec3::new(step as f32 / 100.0 - 1.0, -0.2 - step as f32 / 400.0, -1.0);
        slide.follow((EYE, along));
        most = most.max(slide.looks.get());
    }
    assert!((1..5_000).contains(&most), "{most} looks");
}

#[test]
fn a_piece_that_leads_the_pile_that_it_is_on_keeps_its_height() {
    let mut yard = Yard::new();
    yard.put("low", Some(0), Place::HERE, Some([1.0; 3]));
    yard.put("crate", Some(0), at([0.0, 1.0, 0.0]), Some([1.0; 3]));
    let trees = Arc::new(Trees::new(Arc::new(yard.model.clone())));
    let placer = yard.placer();
    let said: (&[Piece], &Worlds) = (&[], &as_made(&trees));
    let taken = Taken {
        key: CRATE,
        others: &["yard/low".to_owned()],
    };
    let load = Load::new(&trees, &placer, said, taken).expect("a piece");
    let line = to(Vec3::Y);
    let mut slide = Slide::new(trees, &placer, said, CRATE, line, Some(&load)).expect("a piece");
    assert_near(slide.follow(line), [0.0, 1.0, 0.0], 1e-3);
    let there = slide.follow(to(Vec3::new(2.0, 1.0, 1.0)));
    assert_near(there, [2.0, 1.0, 1.0], 1e-3);
    assert_near(slide.settle(there), [2.0, 1.0, 1.0], 1e-3);
}
