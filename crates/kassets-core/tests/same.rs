//! Which objects of a model are the same, on pieces made here and on the demo chair.

use std::f32::consts::TAU;
use std::path::Path;
use std::time::{Duration, Instant};

use kassets_core::glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use kassets_core::model::{Mesh, Model, Part, Surface};
use kassets_core::same::{Object, Same, Shape};
use kassets_core::{Folder, Limits, read_model};

/// A surface as the comparison reads it.
struct Shown<'a>(&'a Surface);

impl Shape for Shown<'_> {
    fn triangles(&self) -> &[[u32; 3]] {
        &self.0.triangles
    }

    fn place(&self, vertex: u32) -> Vec3 {
        self.0.positions[vertex as usize]
    }

    fn normal(&self, vertex: u32) -> Vec3 {
        self.0.normals[vertex as usize]
    }

    fn colour(&self, vertex: u32) -> [u8; 4] {
        let colour = self.0.colours.get(vertex as usize);
        colour.map_or([255; 4], |it| {
            it.to_array().map(|value| (value * 255.0) as u8)
        })
    }
}

fn same_of(model: &Model) -> Same {
    let mut shapes = Vec::new();
    let meshes = model.meshes.iter().map(|mesh| {
        let surfaces = mesh.surfaces.iter();
        let shows = surfaces.map(|surface| {
            shapes.push(Shown(surface));
            (shapes.len() - 1, surface.material)
        });
        shows.collect()
    });
    let meshes: Vec<Vec<(usize, Option<usize>)>> = meshes.collect();
    let objects = model.parts.iter().map(|part| Object {
        parent: part.parent,
        world: part.world,
        shows: part.mesh.map_or(Vec::new(), |mesh| meshes[mesh].clone()),
    });
    Same::of(&objects.collect::<Vec<_>>(), &shapes)
}

// ---------------------------------------------------------------- pieces

/// Numbers that look like any, and are the same each time.
struct Chance(u64);

impl Chance {
    /// From 0 to 1.
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() * count as f32) as usize % count
    }

    /// A turn, and a place up to so far.
    fn place(&mut self, far: f32) -> Mat4 {
        let [a, b, c] = [(); 3].map(|()| self.next() * TAU);
        let turn = Quat::from_euler(EulerRot::XYZ, a, b, c);
        let at = Vec3::from([(); 3].map(|()| (self.next() - 0.5) * 2.0 * far));
        Mat4::from_rotation_translation(turn, at)
    }
}

/// Adds a flat polygon, cut from its corner `start`.
fn polygon(surface: &mut Surface, corners: &[Vec3], start: usize) {
    let first = surface.positions.len() as u32;
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    surface.positions.extend(corners);
    let count = corners.len();
    surface.normals.extend(vec![normal.normalize(); count]);
    let corner = |step: usize| first + ((start + step) % count) as u32;
    let cut = (1..count - 1).map(|step| [corner(0), corner(step), corner(step + 1)]);
    surface.triangles.extend(cut);
}

/// Boxes by their lowest and highest corners, each side cut from its corner `start`.
fn boxes(sides: &[[f32; 6]], start: usize) -> Surface {
    let mut surface = Surface::default();
    for &[x, y, z, far_x, far_y, far_z] in sides {
        let at = |corner: usize| {
            let side = |bit: usize, near, far| if corner >> bit & 1 == 0 { near } else { far };
            Vec3::new(side(0, x, far_x), side(1, y, far_y), side(2, z, far_z))
        };
        for face in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            polygon(&mut surface, &face.map(at), start);
        }
    }
    surface
}

/// A post with an arm on two sides: no turn makes it its mirror.
const HOOK: [[f32; 6]; 3] = [
    [0.0, 0.0, 0.0, 0.1, 0.5, 0.1],
    [0.1, 0.4, 0.0, 0.4, 0.5, 0.1],
    [0.0, 0.2, 0.1, 0.1, 0.3, 0.3],
];

fn hook() -> Surface {
    boxes(&HOOK, 0)
}

/// A wheel of round sides and flat ends. `cut` chooses the diagonal of each square, and where the
/// ends are cut from.
fn wheel(sides: usize, smooth: bool, mut cut: impl FnMut() -> usize) -> Surface {
    let at = |index: usize, z: f32| {
        let (sin, cos) = (index as f32 / sides as f32 * TAU).sin_cos();
        Vec3::new(cos * 0.3, sin * 0.3, z)
    };
    let mut surface = Surface::default();
    for index in 0..sides {
        let (here, next) = (index, index + 1);
        let square = [at(here, 0.0), at(next, 0.0), at(next, 0.1), at(here, 0.1)];
        let first = surface.normals.len();
        polygon(&mut surface, &square, cut() % 4);
        if smooth {
            for (normal, corner) in surface.normals[first..].iter_mut().zip(square) {
                *normal = corner.with_z(0.0).normalize();
            }
        }
    }
    let over: Vec<_> = (0..sides).map(|index| at(index, 0.1)).collect();
    let under: Vec<_> = (0..sides).rev().map(|index| at(index, 0.0)).collect();
    polygon(&mut surface, &over, cut() % sides);
    polygon(&mut surface, &under, cut() % sides);
    surface
}

/// The same surface with its place applied to its points, as some exports write it.
fn applied(surface: &Surface, place: Mat4) -> Surface {
    let mut surface = surface.clone();
    for point in &mut surface.positions {
        *point = place.transform_point3(*point);
    }
    let for_normals = place.inverse().transpose();
    for normal in &mut surface.normals {
        *normal = for_normals.transform_vector3(*normal).normalize();
    }
    if place.determinant() < 0.0 {
        surface.triangles.iter_mut().for_each(|t| t.swap(0, 1));
    }
    surface
}

/// The same surface written by another tool: every corner has its own vertex, in another order.
fn written_again(surface: &Surface, chance: &mut Chance) -> Surface {
    let mut triangles = surface.triangles.clone();
    for last in (1..triangles.len()).rev() {
        triangles.swap(last, chance.below(last + 1));
        triangles[last].rotate_left(chance.below(3));
    }
    let corners = || triangles.iter().flatten().map(|&vertex| vertex as usize);
    Surface {
        material: surface.material,
        positions: corners().map(|v| surface.positions[v]).collect(),
        normals: corners().map(|v| surface.normals[v]).collect(),
        triangles: (0..triangles.len() as u32)
            .map(|index| [index * 3, index * 3 + 1, index * 3 + 2])
            .collect(),
        ..Surface::default()
    }
}

// ---------------------------------------------------------------- models

#[derive(Default)]
struct Bench(Model);

impl Bench {
    fn mesh(&mut self, surfaces: Vec<Surface>) -> usize {
        self.0.meshes.push(Mesh {
            name: String::new(),
            surfaces,
        });
        self.0.meshes.len() - 1
    }

    fn part(&mut self, parent: Option<usize>, local: Mat4, mesh: Option<usize>) -> usize {
        let parts = &mut self.0.parts;
        parts.push(Part {
            name: "part".into(),
            rank: parts.len() + 1,
            parent,
            local,
            world: parent.map_or(local, |parent| parts[parent].world * local),
            mesh,
        });
        parts.len() - 1
    }

    /// An object of its own mesh.
    fn piece(&mut self, surface: Surface) -> usize {
        let mesh = self.mesh(vec![surface]);
        self.part(None, Mat4::IDENTITY, Some(mesh))
    }

    /// The groups by their parts, each with whether it is mirrored.
    fn groups(&self) -> Vec<Vec<(usize, bool)>> {
        groups(&self.0)
    }
}

fn groups(model: &Model) -> Vec<Vec<(usize, bool)>> {
    let same = same_of(model);
    let groups = same.groups().iter();
    let twins = groups.map(|group| {
        group
            .iter()
            .map(|twin| (twin.part, twin.mirrored))
            .collect()
    });
    twins.collect()
}

fn mirror() -> Mat4 {
    Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))
}

fn chair(file: &str) -> Model {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let reading = read_model(&folder, &demo.join(file), &Limits::default());
    reading.unwrap().model
}

/// The groups of a model by the names of its parts, in the order of the names.
fn names(model: &Model) -> Vec<Vec<(String, bool)>> {
    let named = |group: Vec<(usize, bool)>| {
        let twins = group.into_iter();
        let twins = twins.map(|(part, mirrored)| (model.parts[part].name.clone(), mirrored));
        let mut twins: Vec<_> = twins.collect();
        twins.sort();
        twins
    };
    let mut all: Vec<_> = groups(model).into_iter().map(named).collect();
    all.sort();
    all
}

/// What the chair has several times.
fn assert_chair(model: &Model, what: &str) {
    let found = names(model);
    assert_eq!(found.len(), 2, "{what}: {found:?}");
    let armrests: Vec<_> = found[0].iter().map(|twin| twin.0.as_str()).collect();
    assert_eq!(armrests, ["armrest_left", "armrest_right"], "{what}");
    // The first of the file is the one the other is mirrored from.
    let mirrored = found[0].iter().filter(|twin| twin.1).count();
    assert_eq!(mirrored, 1, "{what}");
    let casters = (1..=5).map(|rank| (format!("caster_{rank}"), false));
    assert_eq!(found[1], casters.collect::<Vec<_>>(), "{what}");
}

// ---------------------------------------------------------------- the scenarios

#[test]
fn objects_that_share_a_mesh_are_the_same() {
    let mut chance = Chance(1);
    let mut bench = Bench::default();
    let mesh = bench.mesh(vec![hook()]);
    let scale = |by: Vec3| Mat4::from_scale(by);
    for _ in 0..4 {
        bench.part(None, chance.place(3.0), Some(mesh));
    }
    // Another size is another piece, and so is another stretch.
    let twice = scale(Vec3::splat(2.0));
    let long = scale(Vec3::new(1.0, 1.0, 1.2));
    bench.part(None, chance.place(3.0) * twice, Some(mesh));
    bench.part(None, chance.place(3.0) * long, Some(mesh));
    bench.part(None, chance.place(3.0) * twice, Some(mesh));
    bench.part(None, scale(Vec3::splat(1.01)), Some(mesh));
    let same = |parts: &[usize]| parts.iter().map(|&part| (part, false)).collect::<Vec<_>>();
    assert_eq!(bench.groups(), [same(&[0, 1, 2, 3]), same(&[4, 6])]);

    let others = same_of(&bench.0);
    let others = |part| {
        others
            .others(part)
            .map(|twin| twin.part)
            .collect::<Vec<_>>()
    };
    assert_eq!(others(1), [0, 2, 3]);
    assert_eq!(others(4), [6]);
    assert!(others(5).is_empty());
}

#[test]
fn what_an_object_holds_makes_it_the_same_or_not() {
    let mut chance = Chance(2);
    let mut bench = Bench::default();
    let post = bench.mesh(vec![hook()]);
    let pad = bench.mesh(vec![boxes(&[[0.0, 0.0, 0.0, 0.2, 0.05, 0.4]], 0)]);
    let mut armrest = |pad_at: f32, reversed: bool| {
        let whole = bench.part(None, chance.place(2.0), None);
        let place = Mat4::from_translation(Vec3::new(0.0, pad_at, 0.0));
        let mut held = [(Mat4::IDENTITY, post), (place, pad)];
        if reversed {
            held.reverse();
        }
        for (place, mesh) in held {
            bench.part(Some(whole), place, Some(mesh));
        }
        whole
    };
    // The third has its pad higher, and the last its objects in another order.
    let all = [(0.5, false), (0.5, false), (0.55, false), (0.5, true)];
    let all = all.map(|(at, reversed)| armrest(at, reversed));
    assert_eq!(all, [0, 3, 6, 9]);
    // One that only holds another shows as much, and is not it.
    let same = |parts: &[usize]| parts.iter().map(|&part| (part, false)).collect::<Vec<_>>();
    let expected = [same(&[0, 3, 9]), same(&[1, 4, 7, 11]), same(&[2, 5, 8, 10])];
    assert_eq!(bench.groups(), expected);

    let mut bench = Bench::default();
    let mesh = bench.mesh(vec![hook()]);
    for _ in 0..2 {
        let holder = bench.part(None, chance.place(2.0), None);
        bench.part(Some(holder), Mat4::IDENTITY, Some(mesh));
    }
    assert_eq!(bench.groups(), [same(&[0, 2]), same(&[1, 3])]);
}

#[test]
fn a_copy_that_does_not_share_its_mesh_is_the_same() {
    let mut chance = Chance(3);
    let mut bench = Bench::default();
    bench.piece(hook());
    for far in [0.0, 1.0, 10.0, 50.0] {
        let turned = applied(&hook(), chance.place(far));
        bench.piece(written_again(&turned, &mut chance));
    }
    // Its place partly on the object, partly in the points.
    let mesh = bench.mesh(vec![applied(&hook(), chance.place(1.0))]);
    bench.part(None, chance.place(1.0), Some(mesh));
    let all: Vec<_> = (0..6).map(|part| (part, false)).collect();
    assert_eq!(bench.groups(), [all]);

    // A mesh that is turned has its squares and its ends cut otherwise by the reader of FBX.
    for smooth in [false, true] {
        let mut bench = Bench::default();
        for _ in 0..4 {
            let cut = wheel(24, smooth, || chance.below(24));
            bench.piece(applied(&cut, chance.place(2.0)));
        }
        let all: Vec<_> = (0..4).map(|part| (part, false)).collect();
        assert_eq!(bench.groups(), [all], "smooth: {smooth}");
    }
}

#[test]
fn the_casters_of_the_chair_are_the_same_once_applied() {
    for file in ["chair.fbx", "chair.glb"] {
        let mut model = chair(file);
        assert_chair(&model, file);
        let mut chance = Chance(4);
        for index in 0..model.parts.len() {
            let part = &model.parts[index];
            let Some(mesh) = part.mesh else { continue };
            let place = part.world;
            let surfaces = model.meshes[mesh].surfaces.iter();
            let surfaces = surfaces.map(|surface| {
                let applied = applied(surface, place);
                written_again(&applied, &mut chance)
            });
            let surfaces = surfaces.collect();
            model.meshes.push(Mesh {
                name: String::new(),
                surfaces,
            });
            model.parts[index].mesh = Some(model.meshes.len() - 1);
            model.parts[index].world = Mat4::IDENTITY;
        }
        assert_chair(&model, &format!("{file}, applied"));
    }
}

#[test]
fn a_mirrored_one_is_the_same_and_said_so() {
    let mut chance = Chance(5);
    let mut bench = Bench::default();
    let mesh = bench.mesh(vec![hook()]);
    bench.part(None, chance.place(1.0) * mirror(), Some(mesh));
    bench.part(None, chance.place(1.0), Some(mesh));
    let copy = applied(&hook(), chance.place(1.0) * mirror());
    bench.piece(written_again(&copy, &mut chance));
    bench.piece(applied(&hook(), chance.place(1.0)));
    let expected = [(0, false), (1, true), (2, false), (3, true)];
    assert_eq!(bench.groups(), [expected]);
    // From another one, the others are seen otherwise.
    let same = same_of(&bench.0);
    let from_second: Vec<_> = same.others(1).map(|t| (t.part, t.mirrored)).collect();
    assert_eq!(from_second, [(0, true), (2, true), (3, false)]);

    // A wheel in a mirror is a wheel.
    let mut bench = Bench::default();
    let mesh = bench.mesh(vec![wheel(24, true, || 0)]);
    bench.part(None, chance.place(1.0), Some(mesh));
    bench.part(None, chance.place(1.0) * mirror(), Some(mesh));
    bench.piece(applied(
        &wheel(24, true, || 1),
        chance.place(1.0) * mirror(),
    ));
    assert_eq!(bench.groups(), [[(0, false), (1, false), (2, false)]]);
}

#[test]
fn the_same_shape_in_other_colours_is_not() {
    let mut chance = Chance(61);
    let mut bench = Bench::default();
    let (red, blue) = (Vec4::new(1.0, 0.0, 0.0, 1.0), Vec4::new(0.0, 0.0, 1.0, 1.0));
    for colour in [Some(red), None, Some(red), Some(blue), Some(Vec4::ONE)] {
        let mut hook = applied(&hook(), chance.place(1.0));
        if let Some(colour) = colour {
            hook.colours = vec![colour; hook.positions.len()];
        }
        bench.piece(hook);
    }
    // White is what a corner without a colour is.
    let expected = [[(0, false), (2, false)], [(1, false), (4, false)]];
    assert_eq!(bench.groups(), expected);
}

#[test]
fn the_same_shape_in_another_material_is_not() {
    let mut chance = Chance(6);
    let with = |material: usize, sides: &[[f32; 6]]| Surface {
        material: Some(material),
        ..boxes(sides, 0)
    };
    let mut moved = HOOK;
    // The arm is lower by a hundredth of the height: as many triangles, as much area.
    moved[1][1] -= 0.005;
    moved[1][4] -= 0.005;
    let mut bench = Bench::default();
    let first = bench.piece(with(0, &HOOK));
    bench.piece(with(1, &HOOK));
    // Without a material.
    bench.piece(boxes(&HOOK, 0));
    // Another shape.
    bench.piece(with(0, &moved));
    let place = chance.place(1.0);
    bench.piece(applied(
        &with(0, &HOOK),
        place * Mat4::from_scale(Vec3::splat(1.005)),
    ));
    let again = bench.piece(applied(&with(0, &HOOK), chance.place(1.0)));
    assert_eq!(bench.groups(), [[(first, false), (again, false)]]);

    // The same materials on other pieces, in one object of two surfaces.
    let [post, arm] = [0, 1].map(|index| [HOOK[index]]);
    let end = [HOOK[2]];
    let mut bench = Bench::default();
    for (a, b) in [(&arm, &end), (&end, &arm), (&arm, &end)] {
        let place = chance.place(1.0);
        let surfaces = [with(0, &post), with(1, a), with(2, b)];
        let mesh = bench.mesh(surfaces.map(|s| applied(&s, place)).into());
        bench.part(None, Mat4::IDENTITY, Some(mesh));
    }
    assert_eq!(bench.groups(), [[(0, false), (2, false)]]);

    // The light tells soft edges from sharp ones.
    let mut bench = Bench::default();
    bench.piece(wheel(4, true, || 0));
    bench.piece(wheel(4, false, || 0));
    bench.piece(applied(&wheel(4, false, || 1), chance.place(1.0)));
    assert_eq!(bench.groups(), [[(1, false), (2, false)]]);
}

/// The limit written in `docs/same.md`: a thousandth of the reach.
#[test]
fn a_difference_of_rounding_does_not_matter_and_one_that_is_seen_does() {
    let reach = |surface: &Surface| {
        let middle = Vec3::new(0.1, 0.3, 0.1);
        let far = surface.positions.iter().map(|at| at.distance(middle));
        far.fold(0.0, f32::max)
    };
    let found = |other: Surface| {
        let mut bench = Bench::default();
        bench.piece(hook());
        bench.piece(other);
        !bench.groups().is_empty()
    };
    // One corner of the post is moved: all its vertices together.
    let moved = |share: f32| {
        let mut surface = hook();
        let by = Vec3::new(0.0, -share * reach(&surface), 0.0);
        let at = surface.positions[0];
        for point in surface.positions.iter_mut().filter(|point| **point == at) {
            *point += by;
        }
        surface
    };
    assert!(found(moved(0.0005)));
    assert!(!found(moved(0.002)));

    // Every vertex is moved at random, each on its own.
    for share in [1e-6, 1e-5, 1e-4, 3e-4, 1e-3, 3e-3] {
        let tries = (0..20).filter(|&seed| {
            let mut chance = Chance(100 + seed);
            let mut surface = applied(&hook(), chance.place(1.0));
            let most = reach(&hook()) * share;
            for point in &mut surface.positions {
                *point += Vec3::from([(); 3].map(|()| (chance.next() * 2.0 - 1.0) * most));
            }
            found(surface)
        });
        let tries = tries.count();
        eprintln!("moved by {share:e} of the reach: {tries} of 20 are the same");
        assert!(share > 1e-5 || tries == 20, "{share}: {tries}");
    }

    // Far from the origin, a file has fewer digits left for the piece.
    for far in [10.0, 100.0, 1_000.0, 10_000.0] {
        let tries = (0..20).filter(|&seed| {
            let turn = Chance(200 + seed).place(0.0);
            let place = Mat4::from_translation(Vec3::new(far, 0.3 * far, 0.0)) * turn;
            found(applied(&hook(), place))
        });
        let tries = tries.count();
        eprintln!("a piece of half a metre {far} m away: {tries} of 20 are the same");
        assert!(far > 100.0 || tries == 20, "{far}: {tries}");
    }
}

#[test]
fn what_is_broken_stops_nothing() {
    let mut chance = Chance(7);
    let mut bench = Bench::default();
    let good = bench.piece(hook());
    bench.piece(Surface::default());
    let empty = bench.mesh(Vec::new());
    bench.part(None, Mat4::IDENTITY, Some(empty));
    for wrong in [f32::NAN, f32::INFINITY, f32::MAX] {
        for _ in 0..2 {
            let mut surface = hook();
            surface.positions[3].x = wrong;
            surface.normals[5] = Vec3::splat(wrong);
            bench.piece(surface);
            let mesh = bench.mesh(vec![hook()]);
            bench.part(None, Mat4::from_translation(Vec3::splat(wrong)), Some(mesh));
        }
    }
    // Everything at one point, along one line, or flattened by its place.
    for scale in [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0)] {
        for _ in 0..2 {
            bench.piece(applied_as_it_is(&hook(), scale));
            let mesh = bench.mesh(vec![hook()]);
            bench.part(None, Mat4::from_scale(scale), Some(mesh));
        }
    }
    // A triangle without a surface among the others, with a corner of its own.
    let mut thin = applied(&hook(), chance.place(1.0));
    let last = thin.triangles.len() - 1;
    thin.triangles[last] = [0, 0, 1];
    bench.piece(thin);
    let again = bench.piece(applied(&hook(), chance.place(1.0)));
    let groups = bench.groups();
    let of_good = groups.iter().find(|group| group[0].0 == good);
    let of_good: Vec<_> = of_good.unwrap().iter().map(|twin| twin.0).collect();
    assert_eq!(of_good, [good, again]);

    // Each object in the one before, twice.
    let mut bench = Bench::default();
    let mesh = bench.mesh(vec![hook()]);
    for _ in 0..2 {
        let mut parent = None;
        for _ in 0..1_000 {
            let place = Mat4::from_translation(Vec3::X * 0.01);
            parent = Some(bench.part(parent, place, Some(mesh)));
        }
    }
    assert_eq!(bench.groups().len(), 1_000);
}

fn applied_as_it_is(surface: &Surface, scale: Vec3) -> Surface {
    let mut surface = surface.clone();
    for point in &mut surface.positions {
        *point *= scale;
    }
    surface
}

/// A round whose corners are all as far from its middle: nothing tells which turn to try. Each row is
/// turned on its own.
fn round(rows: usize, columns: usize, chance: &mut Chance) -> Surface {
    let turns: Vec<f32> = (0..=rows).map(|_| chance.next()).collect();
    let at = |row: usize, column: usize| {
        let (sin, cos) = (row as f32 / rows as f32 * TAU / 2.0).sin_cos();
        let around = (column % columns) as f32 + turns[row];
        let (x, z) = (around / columns as f32 * TAU).sin_cos();
        Vec3::new(x * sin, cos, z * sin)
    };
    let mut surface = Surface::default();
    for row in 0..rows {
        for column in 0..columns {
            let first = surface.positions.len() as u32;
            for (down, along) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let place = at(row + down, column + along);
                surface.positions.push(place);
                surface.normals.push(place);
            }
            surface.triangles.push([first, first + 1, first + 2]);
            surface.triangles.push([first, first + 2, first + 3]);
        }
    }
    surface
}

#[test]
fn many_turns_that_are_wrong_take_a_bounded_time() {
    let mut chance = Chance(9);
    let mut bench = Bench::default();
    for _ in 0..40 {
        bench.piece(round(60, 60, &mut chance));
    }
    let start = Instant::now();
    // One that is missed is not a mistake, one that is wrong is.
    assert!(bench.groups().is_empty());
    let took = start.elapsed();
    eprintln!("forty rounds that are not the same: {took:?}");
    assert!(took < Duration::from_secs(60), "{took:?}");
}

/// A ground of so many squares along a side, that no turn lays on itself.
fn ground(side: usize) -> Surface {
    let mut chance = Chance(10);
    let mut surface = Surface::default();
    for row in 0..=side {
        for column in 0..=side {
            let height = chance.next() * 0.002;
            let [x, z] = [column, row].map(|at| at as f32 / side as f32);
            surface.positions.push(Vec3::new(x, height, z));
            surface.normals.push(Vec3::Y);
        }
    }
    let at = |row: usize, column: usize| (row * (side + 1) + column) as u32;
    for row in 0..side {
        for column in 0..side {
            let [a, b] = [at(row, column), at(row + 1, column)];
            surface.triangles.push([a, b, b + 1]);
            surface.triangles.push([a, b + 1, a + 1]);
        }
    }
    surface
}

#[test]
fn ten_thousand_objects_are_compared_fast() {
    let mut chance = Chance(8);
    let mut bench = Bench::default();
    // A thousand wheels, each with its place in its points, among as many boxes as there is room
    // for: nothing but their sizes tells those apart.
    let shared = bench.mesh(vec![boxes(&[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]], 0)]);
    let root = bench.part(None, Mat4::IDENTITY, None);
    let mut wheels = Vec::new();
    for index in 0..10_000 {
        let place = chance.place(20.0);
        let size = Vec3::from([(); 3].map(|()| 0.1 + chance.next()));
        if index % 10 == 0 {
            let cut = wheel(32, true, || chance.below(32));
            let mesh = bench.mesh(vec![applied(&cut, place)]);
            wheels.push((bench.part(Some(root), Mat4::IDENTITY, Some(mesh)), false));
        } else if index % 2 == 0 {
            bench.part(Some(root), place * Mat4::from_scale(size), Some(shared));
        } else {
            let [x, y, z] = size.to_array();
            let mesh = bench.mesh(vec![applied(&boxes(&[[0.0, 0.0, 0.0, x, y, z]], 0), place)]);
            bench.part(Some(root), Mat4::IDENTITY, Some(mesh));
        }
    }
    let start = Instant::now();
    let groups = bench.groups();
    let took = start.elapsed();
    assert!(groups.contains(&wheels), "{} groups", groups.len());
    eprintln!("ten thousand objects: {took:?}");

    // Two copies of a mesh of a million triangles, and the chair.
    let mut bench = Bench::default();
    let large = ground(708);
    bench.piece(large.clone());
    bench.piece(applied(&large, chance.place(5.0)));
    let start = Instant::now();
    assert_eq!(bench.groups(), [[(0, false), (1, false)]]);
    let large = start.elapsed();
    eprintln!("two of a million triangles: {large:?}");
    for file in ["chair.fbx", "chair.glb"] {
        let model = chair(file);
        let start = Instant::now();
        assert_eq!(groups_count(&model), 2);
        eprintln!("{file}: {:?}", start.elapsed());
    }
    // The build of the tests is hardly optimized, and the machine is shared.
    assert!(took < Duration::from_secs(20), "{took:?}");
    assert!(large < Duration::from_secs(60), "{large:?}");
}

fn groups_count(model: &Model) -> usize {
    same_of(model).groups().len()
}
