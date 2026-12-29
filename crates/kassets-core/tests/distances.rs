//! How far each place is from an edge and a hollow, in a picture of its own, and where each face lies
//! in it: see docs/one-picture.md.

use kassets_core::Model;
use kassets_core::distances::{Distances, Setting};
use kassets_core::glam::{DVec2, Mat4, Vec2, Vec3};
use kassets_core::layout::{Asked, Picture, Signs};
use kassets_core::masks::reach_of;
use kassets_core::model::{Mesh, Part, Surface};

/// A box of `side` metres around the origin, each face an island of its own laid flat in metres, as
/// a script lays it.
fn cube(side: f32) -> Mesh {
    sized([side; 3])
}

fn sized(sides: [f32; 3]) -> Mesh {
    let half = Vec3::from(sides) / 2.0;
    let mut surface = Surface::default();
    let mut spots = Vec::new();
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for sign in [-1.0, 1.0] {
            let first = surface.positions.len() as u32;
            for [along_a, along_b] in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]] {
                let mut place = Vec3::ZERO;
                place[axis] = sign * half[axis];
                place[a] = along_a * half[a];
                place[b] = along_b * half[b];
                surface.positions.push(place);
                spots.push(Vec2::new(place[a] + half[a], place[b] + half[b]));
            }
            let [p, q, r, s] = [0, 1, 2, 3].map(|at| first + at);
            // Turned the other way to a clock, seen from outside.
            if sign > 0.0 {
                surface.triangles.extend([[p, q, r], [p, r, s]]);
            } else {
                surface.triangles.extend([[p, r, q], [p, s, r]]);
            }
        }
    }
    surface.uv_sets = vec![spots];
    Mesh {
        name: String::new(),
        surfaces: vec![surface],
    }
}

fn part(mesh: usize, at: Vec3) -> Part {
    let world = Mat4::from_translation(at);
    Part {
        name: String::new(),
        rank: 1,
        parent: None,
        local: world,
        world,
        mesh: Some(mesh),
        volume: None,
    }
}

/// A model of these meshes, each shown by the parts at these places.
fn model(meshes: Vec<Mesh>, parts: &[(usize, Vec3)]) -> Model {
    Model {
        meshes,
        parts: parts.iter().map(|&(mesh, at)| part(mesh, at)).collect(),
        ..Model::default()
    }
}

fn asked(density: u32) -> Asked {
    Asked {
        density,
        distances: None,
    }
}

fn painted(models: &[&Model], asked: Asked) -> Distances {
    Distances::of(models, asked, &|| true).unwrap_or_else(|why| panic!("{why}"))
}

/// The corners of each triangle of each written mesh, in texels of the picture, with the triangle.
fn faces<'a>(
    distances: &'a Distances,
    setting: &'a Setting,
) -> impl Iterator<Item = (usize, usize, usize, [DVec2; 3])> + 'a {
    let size = DVec2::new(distances.width.into(), distances.height.into());
    let written = setting.meshes.iter().enumerate();
    written.flat_map(move |(w, written)| {
        let surfaces = written.corners.iter().enumerate();
        surfaces.flat_map(move |(s, triangles)| {
            let triangles = triangles.iter().enumerate();
            triangles.filter_map(move |(t, corners)| {
                let corners = (*corners)?;
                Some((w, s, t, corners.map(|it| it.as_dvec2() * size)))
            })
        })
    })
}

/// The middles of the texels well inside a triangle, with the weights of its corners there.
fn inside(corners: [DVec2; 3]) -> Vec<(usize, usize, [f64; 3])> {
    let [a, b, c] = corners;
    let twice = (b - a).perp_dot(c - a);
    let low = a.min(b).min(c).floor();
    let high = a.max(b).max(c).ceil();
    let mut found = Vec::new();
    for y in low.y as usize..high.y as usize {
        for x in low.x as usize..high.x as usize {
            let middle = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
            let weights = [(b, c), (c, a), (a, b)]
                .map(|(from, to)| (to - from).perp_dot(middle - from) / twice);
            if weights.iter().all(|&weight| weight > 0.01) {
                found.push((x, y, weights));
            }
        }
    }
    found
}

/// The nearest of the twelve edges of a box of these sides at `at`.
fn to_an_edge(place: Vec3, sides: [f32; 3], at: Vec3) -> f32 {
    let local = (place - at).abs();
    let half = Vec3::from(sides) / 2.0;
    // Along each axis, the edges are where the two others are at their most.
    let mut nearest = f32::MAX;
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let across = Vec2::new(local[a] - half[a], local[b] - half[b]);
        let along = (local[axis] - half[axis]).max(0.0);
        nearest = nearest.min(across.length().hypot(along));
    }
    nearest
}

/// Checks each texel well inside a face of the box of these sides at `at`, in the written mesh `w`:
/// red is its distance to the nearest edge, green that there is no hollow. How many were checked.
fn check_box(
    distances: &Distances,
    setting: usize,
    w: usize,
    shape: (&Model, [f32; 3], Vec3),
) -> usize {
    let (model, sides, at) = shape;
    let setting_of = &distances.settings[setting];
    let written = &setting_of.meshes[w];
    let surface = &model.meshes[written.mesh].surfaces[0];
    let mut checked = 0;
    for (_, _, t, corners) in faces(distances, setting_of).filter(|it| it.0 == w) {
        let places = surface.triangles[t].map(|corner| surface.positions[corner as usize] + at);
        for (x, y, weights) in inside(corners) {
            let weights = weights.map(|it| it as f32);
            let place = places[0] * weights[0] + places[1] * weights[1] + places[2] * weights[2];
            let away = to_an_edge(place, sides, at).min(distances.reach);
            let expected = (away / distances.reach * 255.0).round();
            let [red, green] = distances.texels[y * distances.width as usize + x];
            assert!(
                (f32::from(red) - expected).abs() <= 1.0,
                "{red} at {x}, {y}, {expected} expected"
            );
            assert_eq!(green, 255, "no hollow, at {x}, {y}");
            checked += 1;
        }
    }
    checked
}

#[test]
fn a_distance_is_painted_at_a_quarter_of_the_texels() {
    let sides = [0.4; 3];
    let model = model(vec![cube(0.4)], &[(0, Vec3::ZERO)]);
    let distances = painted(&[&model], asked(2048));
    assert_eq!(distances.by_metre, 512.0);
    let diagonal = 0.4 * 3.0_f32.sqrt();
    assert!((distances.reach - reach_of(diagonal)).abs() < 1e-6);
    assert!(distances.width.is_power_of_two() && distances.height.is_power_of_two());
    assert_eq!(
        distances.texels.len(),
        (distances.width * distances.height) as usize
    );
    // Each face is 0.4 m at 512 texels by metre, with its margin, on blocks of 4.
    let checked = check_box(&distances, 0, 0, (&model, sides, Vec3::ZERO));
    assert!(checked > 6 * 190 * 190, "{checked}");
    // Near an edge, and far.
    let reds: Vec<u8> = distances.texels.iter().map(|it| it[0]).collect();
    assert!(reds.iter().any(|&red| red < 20));
    assert!(reds.contains(&255));
}

#[test]
fn the_settings_have_one_reach_and_inspect_says_it() {
    let small = model(vec![cube(0.4)], &[(0, Vec3::ZERO)]);
    let large = model(vec![cube(0.8)], &[(0, Vec3::ZERO)]);
    let alone = painted(&[&small], asked(512));
    let both = painted(&[&small, &large], asked(512));
    let reach = |side: f32| reach_of(side * 3.0_f32.sqrt());
    assert!((alone.reach - reach(0.4)).abs() < 1e-6);
    assert!((both.reach - reach(0.8)).abs() < 1e-6);
    // The small one is painted with the reach of the large one.
    let checked = check_box(&both, 0, 0, (&small, [0.4; 3], Vec3::ZERO));
    assert!(checked > 0);
    let checked = check_box(&both, 1, 0, (&large, [0.8; 3], Vec3::ZERO));
    assert!(checked > 0);
    // In another order, the same picture.
    let again = painted(&[&large, &small], asked(512));
    assert_eq!(
        (again.width, again.height, &again.texels),
        (both.width, both.height, &both.texels)
    );
    assert_eq!(again.settings[0], both.settings[1]);
    assert_eq!(again.settings[1], both.settings[0]);
}

/// Whether two rectangles of texels share one.
fn meet(a: [DVec2; 2], b: [DVec2; 2]) -> bool {
    a[0].x < b[1].x && b[0].x < a[1].x && a[0].y < b[1].y && b[0].y < a[1].y
}

#[test]
fn each_face_of_a_mesh_has_its_own_place_for_its_distances() {
    // Its six faces have the same metres, and the same distances.
    let model = model(vec![cube(0.4)], &[(0, Vec3::ZERO)]);
    let picture = Picture::of(&model, asked(512), &Signs::new());
    let laid = picture.layout.unwrap();
    assert_eq!(picture.islands.len(), 6);
    assert!(laid.places.iter().all(|it| it.at == laid.places[0].at));

    let distances = painted(&[&model], asked(512));
    let setting = &distances.settings[0];
    assert_eq!(setting.meshes.len(), 1);
    // The box around each face, from its two triangles.
    let mut boxes = [[DVec2::MAX, DVec2::MIN]; 6];
    for (_, _, t, corners) in faces(&distances, setting) {
        let [low, high] = &mut boxes[t / 2];
        for corner in corners {
            (*low, *high) = (low.min(corner), high.max(corner));
        }
    }
    let size = DVec2::new(distances.width.into(), distances.height.into());
    for (at, one) in boxes.iter().enumerate() {
        assert!(one[0].cmpge(DVec2::ZERO).all() && one[1].cmple(size).all());
        for other in &boxes[at + 1..] {
            assert!(!meet(*one, *other), "{one:?} {other:?}");
        }
    }
}

#[test]
fn a_mesh_shared_by_parts_of_other_distances_is_written_apart() {
    // Two boxes alone, far from each other, and a third on a slab. Their places are whole numbers of
    // eighths: the same box gives the same bytes there.
    let slab = [1.0, 0.25, 1.0];
    let model = model(
        vec![cube(0.25), sized(slab)],
        &[
            (0, Vec3::ZERO),
            (0, Vec3::new(0.0, 0.0, 32.0)),
            (0, Vec3::new(32.0, 0.25, 0.0)),
            (1, Vec3::new(32.0, 0.0, 0.0)),
        ],
    );
    let distances = painted(&[&model], asked(512));
    let setting = &distances.settings[0];
    let parts = &setting.parts;
    assert_eq!(parts[0], parts[1]);
    assert_ne!(parts[0], parts[2]);
    assert_eq!(setting.meshes.len(), 3, "{parts:?}");
    let mesh = |part: usize| setting.meshes[parts[part].unwrap()].mesh;
    assert_eq!([0, 1, 2, 3].map(mesh), [0, 0, 0, 1]);
    // The one on the slab has a hollow, the others none.
    let greens = |part: usize| {
        let w = parts[part].unwrap();
        let faces = faces(&distances, setting).filter(move |it| it.0 == w);
        let middles = faces.flat_map(|(_, _, _, corners)| inside(corners));
        let greens = middles.map(|(x, y, _)| distances.texels[y * distances.width as usize + x][1]);
        greens.collect::<Vec<_>>()
    };
    assert!(greens(0).iter().all(|&green| green == 255));
    assert!(greens(2).iter().any(|&green| green < 128));
}
