//! On lavapipe: a yard with two walls and a lamp, whole and in its pieces. What the card moves is held
//! against a model whose parts are the pieces themselves, each put where it has to go.

use std::collections::HashSet;
use std::io::{self, Write};

use kassets_core::changes::Look;
use kassets_core::engine::breaks::OfPart;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::matters::Painted;
use kassets_core::model::{Material, Mesh, Part, Transparency};
use kassets_core::solids::{Detail, Solid, cuboid};
use kassets_core::{Folder, Limits, Model};

use super::*;
use crate::lighting::Shadows;
use crate::prepared::LookKind;
use crate::renderer::view_projection;
use crate::{
    Answer, Background, COLOR_FORMAT, Camera, Driver, FIELD_OF_VIEW, Gpu, Marked, Outline, Picture,
    PieceKey, Prepared, Renderer, Request, View,
};

const PAINT: usize = 0;
const CONCRETE: usize = 1;
const IRON: usize = 2;
const GLASS: usize = 3;
const AMBER: usize = 4;

const INSIDE: u32 = 1;
const LAMP: Vec3 = Vec3::new(1.5, 0.3, 0.3);

fn block(size: [f64; 3]) -> Solid {
    cuboid(size, 0.0, Detail::Fine, &mut Budget::default()).unwrap()
}

/// 2 m wide, 1.5 m high and 0.2 m thick, around its middle.
fn wall() -> Solid {
    block([2.0, 1.5, 0.2])
}

fn broken(solid: &Solid, size: f64, seed: u64) -> solids::BrokenPart {
    let broken = solid.broken(size, seed, INSIDE, &mut Budget::default());
    broken.unwrap_or_else(|refusal| panic!("{refusal}")).into()
}

/// The pieces of the wall, concrete inside.
fn pieces() -> InPieces {
    pieces_of(&wall(), 0.5)
}

/// The same of another solid, broken in pieces of about that size.
fn pieces_of(solid: &Solid, size: f64) -> InPieces {
    let faces = |(mark, material)| Faces {
        mark,
        material: Some(material),
        pattern: None,
        cover: None,
    };
    InPieces {
        broken: Arc::new(broken(solid, size, 1)),
        inside: INSIDE,
        faces: vec![[(0, PAINT), (INSIDE, CONCRETE)].map(faces).to_vec()],
        is_inside_said: true,
    }
}

/// The same without their cracks.
fn without_cracks() -> InPieces {
    let mut pieces = pieces();
    for contact in &mut Arc::make_mut(&mut pieces.broken).contacts {
        contact.cracks.clear();
    }
    pieces
}

/// The paint is grey, the concrete red and the iron green: each is told by its colour.
fn materials() -> Vec<Material> {
    let colours = [[0.5, 0.5, 0.5], [0.7, 0.02, 0.02], [0.02, 0.5, 0.02]];
    let material = |colour: [f32; 3]| Material {
        base_color: Vec3::from(colour),
        ..Material::default()
    };
    colours.map(material).to_vec()
}

fn surface(solid: &Solid, material: usize) -> Surface {
    Surface {
        material: Some(material),
        ..solid.surface(None, &mut Budget::default()).unwrap()
    }
}

fn model(parts: impl IntoIterator<Item = (Vec<Surface>, Mat4)>) -> Model {
    let mut model = Model {
        materials: materials(),
        ..Model::default()
    };
    for (index, (surfaces, world)) in parts.into_iter().enumerate() {
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces,
        });
        model.parts.push(Part {
            name: "thing".to_owned(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(index),
            volume: None,
        });
    }
    model
}

fn lamp() -> (Vec<Surface>, Mat4) {
    let lamp = surface(&block([0.2, 0.6, 0.2]), IRON);
    (vec![lamp], Mat4::from_translation(LAMP))
}

/// A wall that stands on the ground, and a lamp on its right.
fn yard() -> Model {
    let world = Mat4::from_translation(Vec3::Y * 0.75);
    model([(vec![surface(&wall(), PAINT)], world), lamp()])
}

fn prepare(model: &Model) -> Prepared {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    Prepared::new(&folder, model, &Limits::default())
}

fn renderer() -> Renderer {
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap()
}

/// From the front, with nothing behind the model.
fn in_front() -> Request {
    let camera = Camera {
        target: Vec3::new(0.3, 0.75, 0.0),
        yaw: 0.0,
        pitch: 0.0,
        distance: 7.0,
        field_of_view: FIELD_OF_VIEW,
    };
    let mut request = Request::new(camera, 320, 240);
    request.background = Background::Transparent;
    request.shadow = false;
    request
}

fn at(request: &Request, apart: f32, colours: f32) -> Request {
    Request {
        breaking: Breaking {
            apart,
            colours,
            faint: 0.0,
        },
        ..*request
    }
}

/// Where a point of the model is seen in a picture.
fn seen_at(scene: &Scene, request: &Request, point: Vec3) -> [f32; 2] {
    let seen = view_projection(request, scene, None).project_point3(point);
    let x = (seen.x + 1.0) / 2.0 * request.width as f32;
    let y = (1.0 - seen.y) / 2.0 * request.height as f32;
    [x, y]
}

/// The pixel that is there.
fn pixel(picture: &Picture, scene: &Scene, request: &Request, point: Vec3) -> [u8; 4] {
    let [x, y] = seen_at(scene, request, point);
    picture.rgba.as_chunks::<4>().0[(y as u32 * picture.width + x as u32) as usize]
}

fn is_green([r, g, _, a]: [u8; 4]) -> bool {
    a == 255 && g > r.saturating_add(30)
}

fn is_red([r, g, _, a]: [u8; 4]) -> bool {
    a == 255 && r > g.saturating_add(60)
}

fn count(picture: &Picture, is_one: impl Fn([u8; 4]) -> bool) -> usize {
    let pixels = picture.rgba.as_chunks::<4>().0;
    pixels.iter().filter(|pixel| is_one(**pixel)).count()
}

/// The mean of the differences of the channels, and the share of the pixels that are seen to differ.
fn difference(what: &str, one: &Picture, other: &Picture) -> (f64, f64) {
    let moved = |(a, b): (&u8, &u8)| f64::from(a.abs_diff(*b));
    let sum: f64 = one.rgba.iter().zip(&other.rgba).map(moved).sum();
    let mean = sum / one.rgba.len() as f64;
    let pixels = one.rgba.as_chunks::<4>().0;
    let pairs = pixels.iter().zip(other.rgba.as_chunks::<4>().0);
    let seen = pairs.filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 24));
    let seen = seen.count() as f64 / pixels.len() as f64;
    let _ = writeln!(
        io::stderr(),
        "{what}: {mean:.3} on the average, {:.2} % of the pixels seen apart",
        seen * 100.0
    );
    (mean, seen)
}

/// Lights a model from where another one is, so that only its places tell them apart.
fn light_as(scene: &mut Scene, other: &Scene) {
    (scene.center, scene.radius, scene.ground) = (other.center, other.radius, other.ground);
}

fn is_same((mean, seen): (f64, f64)) -> bool {
    mean < 0.3 && seen < 0.005
}

#[test]
fn the_pieces_side_by_side_are_the_model_but_for_the_edges() {
    let mut renderer = renderer();
    let model = yard();
    let whole = prepare(&model);
    let upload = |given: InPieces| {
        let broken = whole.with_pieces(&model, &[(0, Arc::new(given))]);
        renderer.upload(&broken.unwrap()).unwrap()
    };
    let plain = upload(without_cracks());
    let cracked = upload(pieces());
    let mut truth = renderer.upload(&whole).unwrap();
    light_as(&mut truth, &plain);

    let camera = Camera::named(View::ThreeQuarters, &whole.bounds.unwrap(), 1.25);
    let request = Request::new(camera, 320, 256);
    let truth = renderer.picture(&truth, &request).unwrap();
    let together = renderer.picture(&plain, &request).unwrap();
    assert!(is_same(difference("side by side", &truth, &together)));

    // The cracks are what tells them, and they are gone once the pieces are away from each other.
    let seen = renderer.picture(&cracked, &request).unwrap();
    assert!(difference("with the cracks", &together, &seen).1 > 0.002);
    let [plain_apart, cracked_apart] = [&plain, &cracked].map(|scene| {
        let request = at(&request, 0.3, 0.0);
        renderer.picture(scene, &request).unwrap()
    });
    assert_eq!(plain_apart, cracked_apart);
    assert!(difference("apart", &together, &plain_apart).1 > 0.02);

    // And back.
    assert_eq!(renderer.picture(&plain, &request).unwrap(), together);
}

/// The wall of the yard and a beam in front of it, sunk in it by 2 mm: one part, whose matter says nothing of the inside.
#[test]
fn the_pieces_of_several_shapes_are_the_picture_of_before() {
    let beam = block([1.6, 0.2, 0.2]).moved([0.0, 0.3, 0.198]).unwrap();
    let shapes = [(wall(), PAINT), (beam, IRON)];
    let surfaces = shapes.iter().map(|(shape, paint)| surface(shape, *paint));
    let world = Mat4::from_translation(Vec3::Y * 0.75);
    let model = model([(surfaces.collect(), world)]);
    let painted = shapes.iter().map(|(shape, paint)| Painted {
        shape: shape.clone(),
        faces: vec![Faces {
            mark: 0,
            material: Some(*paint),
            pattern: None,
            cover: None,
        }],
        paint: Some(*paint),
    });
    let made = Break {
        breakable: Arc::new(Breakable {
            shapes: painted.collect(),
            inside: None,
        }),
        shapes: shapes.iter().map(|(shape, _)| shape.clone()).collect(),
        ..to_break(0.5)
    };
    let mut given = InPieces::of(&made).unwrap();
    assert!(given.broken.pieces.len() > 12);
    for contact in &mut Arc::make_mut(&mut given.broken).contacts {
        contact.cracks.clear();
    }
    let joined = given.joined().unwrap();
    let inside = joined.iter().filter(|own| own.is_inside);
    let inside: HashSet<Option<usize>> = inside.map(|own| own.surface.material).collect();
    assert_eq!(inside, HashSet::from([Some(PAINT), Some(IRON)]));

    let mut renderer = renderer();
    let whole = prepare(&model);
    let broken = whole.with_pieces(&model, &[(0, Arc::new(given))]).unwrap();
    let broken = renderer.upload(&broken).unwrap();
    let mut truth = renderer.upload(&whole).unwrap();
    light_as(&mut truth, &broken);
    let camera = Camera::named(View::ThreeQuarters, &whole.bounds.unwrap(), 1.25);
    let request = Request::new(camera, 320, 256);
    let truth = renderer.picture(&truth, &request).unwrap();
    let together = renderer.picture(&broken, &request).unwrap();
    assert!(is_same(difference("several shapes", &truth, &together)));
}

#[test]
fn the_pieces_go_from_each_other_and_show_what_is_inside() {
    let mut renderer = renderer();
    let model = yard();
    let whole = prepare(&model);
    let given = Arc::new(without_cracks());
    let prepared = whole.with_pieces(&model, &[(0, given.clone())]).unwrap();
    let scene = renderer.upload(&prepared).unwrap();
    let request = in_front();
    let foot = foot(&whole.bounds.unwrap());
    let together = renderer.picture(&scene, &request).unwrap();
    let apart = renderer.picture(&scene, &at(&request, 0.3, 0.0)).unwrap();

    // Between two pieces that touched, nothing is left.
    let wide = given.broken.contacts.iter().filter(|it| it.area > 0.04);
    let middle_of = |piece: u32| middle(&given.broken.pieces[piece as usize]);
    let (mut touch, mut open, mut all) = (0, 0, 0);
    for contact in wide {
        let point = Vec3::from(contact.centre.map(|it| it as f32)) + Vec3::Y * 0.75;
        let between = contact.pieces.map(middle_of);
        let between = (between[0] + between[1]) / 2.0 + Vec3::Y * 0.75;
        let gone = point + (between - foot) * 0.3;
        all += 1;
        touch += usize::from(pixel(&together, &scene, &request, point)[3] == 255);
        open += usize::from(pixel(&apart, &scene, &request, gone)[3] < 255);
    }
    // Some of them lean, and hide what is behind them.
    assert!(all >= 8 && touch == all && open * 2 > all, "{open} {all}");

    // The faces between them have their own material, and are not there before.
    let mut beside = request;
    beside.camera = Camera::named(View::ThreeQuarters, &whole.bounds.unwrap(), 4.0 / 3.0);
    let [none, red] = [0.0, 0.3].map(|apart| {
        let picture = renderer.picture(&scene, &at(&beside, apart, 0.0));
        count(&picture.unwrap(), is_red)
    });
    assert!(none == 0 && red > 500, "{none} {red}");

    // The lamp stays whole, on the ground, and goes as far as the middle of its foot does.
    let low = LAMP.with_y(0.05);
    let way = (LAMP.with_y(0.0) - foot) * 0.3;
    assert_eq!(way.y, 0.0);
    assert!(way.x > 0.25);
    assert!(is_green(pixel(&together, &scene, &request, low)));
    assert!(is_green(pixel(&apart, &scene, &request, low + way)));
    assert_eq!(pixel(&apart, &scene, &request, low)[3], 0);
    let bounds = prepared.bounds_apart(0.3).unwrap();
    assert!(bounds.max.x >= LAMP.x + 0.1 + way.x - 1e-4);
    assert_eq!(prepared.bounds_apart(0.0), whole.bounds);
}

#[test]
fn two_pieces_that_touch_never_have_the_same_colour() {
    for (solid, size) in [(wall(), 0.5), (wall(), 0.25), (block([3.0, 2.0, 0.1]), 0.3)] {
        for seed in 0..6 {
            let pieces = broken(&solid, size, seed);
            let own = colours(&pieces);
            for contact in &pieces.contacts {
                let [one, other] = contact.pieces.map(|piece| own[piece as usize]);
                assert_ne!(one, other, "{size} {seed}");
            }
            assert_eq!(own, colours(&broken(&solid, size, seed)));
        }
    }

    let mut renderer = renderer();
    let model = yard();
    let given = Arc::new(without_cracks());
    let prepared = prepare(&model).with_pieces(&model, &[(0, given.clone())]);
    let scene = renderer.upload(&prepared.unwrap()).unwrap();
    let request = in_front();
    let plain = renderer.picture(&scene, &request).unwrap();
    let coloured = renderer.picture(&scene, &at(&request, 0.0, 1.0)).unwrap();
    let seen = |picture: &Picture, piece: u32| {
        let middle = middle(&given.broken.pieces[piece as usize]);
        pixel(picture, &scene, &request, middle + Vec3::Y * 0.75)
    };
    let apart = |picture: &Picture, pieces: [u32; 2]| {
        let [one, other] = pieces.map(|piece| seen(picture, piece));
        let channels = one.iter().zip(&other);
        channels.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
    };
    for contact in &given.broken.contacts {
        assert!(apart(&plain, contact.pieces) < 20);
        assert!(apart(&coloured, contact.pieces) > 20);
    }
    // What is not broken is grey.
    assert!(is_green(pixel(&plain, &scene, &request, LAMP)));
    let [r, g, b, _] = pixel(&coloured, &scene, &request, LAMP);
    assert!(r.abs_diff(g).max(g.abs_diff(b)) < 6, "{r} {g} {b}");
}

/// Both share their mesh.
#[test]
fn a_wall_in_a_mirror_and_a_turned_one_go_apart_the_right_way() {
    let mirrored = Mat4::from_translation(Vec3::new(-1.2, 0.75, -0.6))
        * Mat4::from_rotation_y(0.3)
        * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let turned = Mat4::from_translation(Vec3::new(1.0, 0.9, -1.2))
        * Mat4::from_rotation_y(-0.7)
        * Mat4::from_scale(Vec3::splat(1.2));
    let walls = [mirrored, turned];
    let parts = walls.map(|world| (vec![surface(&wall(), PAINT)], world));
    let model = model(parts.into_iter().chain([lamp()]));
    let whole = prepare(&model);
    let given = Arc::new(without_cracks());
    let parts = [(0, given.clone()), (1, given.clone())];
    let prepared = whole.with_pieces(&model, &parts).unwrap();
    let shapes = |part: usize| -> Vec<usize> {
        let own = prepared.pieces.iter().filter(|it| it.key.part == part);
        own.map(|piece| piece.shape).collect()
    };
    assert_eq!(shapes(0), shapes(1));
    assert_eq!(shapes(0).len(), 2);

    let mut renderer = renderer();
    let scene = renderer.upload(&prepared).unwrap();
    let bounds = prepared.bounds_apart(0.3).unwrap();
    let camera = Camera::named(View::ThreeQuarters, &bounds, 1.25);
    let request = Request::new(camera, 320, 256);
    let together = renderer.picture(&scene, &request).unwrap();
    let apart = renderer.picture(&scene, &at(&request, 0.3, 0.0)).unwrap();

    let foot = foot(&whole.bounds.unwrap());
    let moved = |middle: Vec3, world: Mat4| Mat4::from_translation((middle - foot) * 0.3) * world;
    let mut truth = Vec::new();
    for (part, world) in walls.into_iter().enumerate() {
        for piece in &given.broken.pieces {
            let shape = &piece.bits[0].shape;
            let surfaces = shape.surfaces(|_| None, &mut Budget::default());
            let surfaces = surfaces
                .unwrap()
                .into_iter()
                .map(|(mark, surface)| Surface {
                    material: Some(if mark == INSIDE { CONCRETE } else { PAINT }),
                    ..surface
                });
            let middle = world.transform_point3(middle(piece));
            let (surfaces, place): (Vec<Surface>, _) = (surfaces.collect(), moved(middle, world));
            // What a window draws of a piece goes where the card has it.
            let own = prepared.piece_apart(part, piece.centre, 0.3);
            let corners = surfaces.iter().flat_map(|surface| &surface.positions);
            let corners: Vec<Vec3> = corners.map(|at| place.transform_point3(*at)).collect();
            for end in piece.outline(INSIDE).into_iter().flatten() {
                let end = own.transform_point3(end);
                let mut far = corners.iter().map(|corner| corner.distance(end));
                assert!(far.any(|far| far < 1e-4), "{part} {end}");
            }
            truth.push((surfaces, place));
        }
    }
    let (surfaces, world) = lamp();
    truth.push((surfaces, moved(LAMP.with_y(0.0), world)));
    let mut truth = renderer.upload(&prepare(&self::model(truth))).unwrap();
    light_as(&mut truth, &scene);
    let truth = renderer.picture(&truth, &request).unwrap();
    assert!(difference("together", &truth, &together).1 > 0.02);
    assert!(is_same(difference("apart", &truth, &apart)));
}

/// The materials of what is outlined of a scene when these ones of its first part are asked for.
fn outlined(scene: &Scene, asked: &[usize]) -> Vec<Option<usize>> {
    let request = at(&in_front(), 0.5, 0.0);
    scene.break_up(request.breaking);
    let keys = asked.iter().map(|material| PieceKey {
        part: 0,
        material: Some(*material),
    });
    let outline = Outline {
        chosen: Marked {
            pieces: keys.collect(),
            shown: 1.0,
        },
        ..Outline::default()
    };
    let view = view_projection(&request, scene, None);
    let found = scene.outlined(&outline, &view, (request.width, request.height));
    let chosen = found.expect("it is in the picture").chosen;
    assert!(chosen.iter().all(|piece| piece.key.part == 0));
    chosen.iter().map(|piece| piece.key.material).collect()
}

#[test]
fn a_part_is_outlined_with_what_is_inside_of_it() {
    let renderer = renderer();
    let model = yard();
    let whole = prepare(&model);
    let upload = |given: InPieces| {
        let prepared = whole.with_pieces(&model, &[(0, Arc::new(given))]);
        renderer.upload(&prepared.unwrap()).unwrap()
    };
    // Its concrete is on no row of a list: only the paint is asked for.
    let scene = upload(pieces());
    assert_eq!(outlined(&scene, &[PAINT]), [Some(PAINT), Some(CONCRETE)]);

    // A wall whose right end is of iron.
    let end = wall().cut([0.9, 0.0, 0.0], [1.0, 0.0, 0.0], 1, &mut Budget::default());
    let end = end.unwrap().expect("most of it is left");
    let inside = kassets_core::engine::breaks::INSIDE;
    let broken = end.broken(0.5, 1, inside, &mut Budget::default());
    let faces = [(0, PAINT), (1, IRON), (inside, CONCRETE)];
    let scene = upload(InPieces {
        broken: Arc::new(broken.unwrap().into()),
        inside,
        faces: vec![
            faces
                .map(|(mark, material)| Faces {
                    mark,
                    material: Some(material),
                    pattern: None,
                    cover: None,
                })
                .to_vec(),
        ],
        is_inside_said: true,
    });
    // One of the two is not the part.
    assert_eq!(outlined(&scene, &[IRON]), [Some(IRON)]);
    let mut all = outlined(&scene, &[PAINT, IRON]);
    all.sort_unstable();
    assert_eq!(all, [Some(PAINT), Some(CONCRETE), Some(IRON)]);
}

#[test]
fn a_model_in_its_pieces_can_be_stopped() {
    let model = yard();
    let parts = [(0, Arc::new(pieces()))];
    let stopped = prepare(&model).with_pieces_while(&model, &parts, &|| false);
    let refusal = stopped.err().expect("nobody waits for it");
    assert!(!refusal.over_budget, "{refusal}");
}

#[test]
fn a_model_without_pieces_is_drawn_as_before() {
    let mut renderer = renderer();
    let model = yard();
    let whole = prepare(&model);
    let scene = renderer.upload(&whole).unwrap();
    let request = in_front();
    let plain = renderer.picture(&scene, &request).unwrap();
    // What asks for pieces asks nothing of it.
    let asked = at(&request, 0.5, 1.0);
    assert_eq!(renderer.picture(&scene, &asked).unwrap(), plain);
    assert!(scene.apart.is_none());
    assert!(renderer.common.broken.get().is_none());

    let broken = whole.with_pieces(&model, &[(0, Arc::new(pieces()))]);
    let broken = renderer.upload(&broken.unwrap()).unwrap();
    assert!(renderer.common.broken.get().is_some());
    renderer.picture(&broken, &asked).unwrap();
    assert_eq!(renderer.picture(&scene, &asked).unwrap(), plain);
    // It has the same bytes on the card as ever.
    let again = renderer.upload(&prepare(&model)).unwrap();
    assert_eq!(again.memory, scene.memory);
}

#[test]
fn too_many_pieces_for_the_card_are_refused_in_a_sentence() {
    let given = Arc::new(pieces());
    let triangles = given.broken.pieces.iter();
    let triangles = triangles.map(|piece| piece.triangle_count()).sum::<usize>();
    let enough = MOST as usize / triangles;
    let parts = vec![(0, given); enough + 1];
    assert!(check(&parts[..enough]).is_ok());
    let model = yard();
    let refused = prepare(&model).with_pieces(&model, &parts);
    let refusal = refused.err().expect("it is too much");
    assert!(refusal.over_budget);
    let said = "and 10,000,000 are shown at most";
    assert!(refusal.what.ends_with(said), "{refusal}");
}

/// What a wall of this material wears, concrete inside.
fn wearing(paint: usize) -> Arc<Breakable> {
    Arc::new(Breakable {
        shapes: vec![Painted {
            shape: wall(),
            faces: vec![Faces {
                mark: 0,
                material: Some(paint),
                pattern: None,
                cover: None,
            }],
            paint: Some(paint),
        }],
        inside: Some(CONCRETE),
    })
}

fn to_break(size: f64) -> Break {
    Break {
        breakable: wearing(PAINT),
        shapes: vec![wall()],
        size,
        into: None,
        seed: 1,
        from: [0; 32],
        of: 0,
    }
}

/// A part that has this break.
fn of_part(at: usize, paint: usize) -> Option<Result<OfPart, String>> {
    Some(Ok(OfPart {
        at,
        breakable: wearing(paint),
    }))
}

#[test]
fn parts_that_share_a_break_share_their_pieces() {
    let all = Breaks {
        parts: vec![
            of_part(0, PAINT),
            None,
            Some(Err("it is open".to_owned())),
            of_part(1, PAINT),
            of_part(0, PAINT),
            of_part(0, IRON),
        ],
        // The second has far too many pieces.
        breaks: vec![to_break(0.5), to_break(0.002)],
        outputs: vec![0; 6],
    };
    let shattered = Shattered::of(&all, &|| true, None).unwrap();
    let [(0, one), (4, other), (5, iron)] = &shattered.parts[..] else {
        panic!("{:?}", shattered.whole);
    };
    assert!(Arc::ptr_eq(one, other));
    let shows = |own: &InPieces, mark: u32| {
        let mut faces = own.faces_on(0).iter();
        faces.find(|it| it.mark == mark).unwrap().material
    };
    assert_eq!(shows(one, one.inside), Some(CONCRETE));
    // Another one breaks alike, and keeps its own material.
    let volumes = |own: &InPieces| {
        let pieces = own.broken.pieces.iter();
        pieces.map(|piece| piece.volume).collect::<Vec<_>>()
    };
    assert_eq!(volumes(one), volumes(iron));
    let outside = [one, iron].map(|own| shows(own, 0));
    assert_eq!(outside, [Some(PAINT), Some(IRON)]);
    let whole: Vec<usize> = shattered.whole.iter().map(|(part, _)| *part).collect();
    assert_eq!(whole, [2, 3]);
    assert_eq!(shattered.whole[0].1, "it is open");
}

#[test]
fn what_is_too_much_for_the_card_is_said() {
    let own = InPieces::of(&to_break(0.5)).unwrap();
    let enough = (MOST / own.triangles()) as usize;
    let mut parts = vec![of_part(0, PAINT); enough + 1];
    // Nothing looks for this one, which has no break.
    parts.push(of_part(1, PAINT));
    let all = Breaks {
        outputs: vec![0; parts.len()],
        parts,
        breaks: vec![to_break(0.5)],
    };
    let shattered = Shattered::of(&all, &|| true, None).expect("what fits is drawn");
    assert_eq!(shattered.parts.len(), enough);
    assert!(check(&shattered.parts).is_ok());
    let whole: Vec<usize> = shattered.whole.iter().map(|(part, _)| *part).collect();
    assert_eq!(whole, [enough, enough + 1]);
    let drawn = solids::grouped((enough * own.broken.pieces.len()) as u64);
    for (_, why) in &shattered.whole {
        assert!(why.contains("10,000,000 are shown at most"), "{why}");
        assert!(
            why.contains(&format!(
                "the {drawn} pieces of the parts before it are drawn"
            )),
            "{why}"
        );
    }
}

#[test]
fn what_is_broken_for_the_picture_can_be_stopped() {
    let all = Breaks {
        parts: vec![of_part(0, PAINT)],
        breaks: vec![to_break(0.5)],
        outputs: vec![0],
    };
    // Inside a break too.
    let calls = Cell::new(0);
    let stopped = Shattered::of(
        &all,
        &|| {
            calls.set(calls.get() + 1);
            calls.get() < 5
        },
        None,
    );
    assert_eq!(stopped.unwrap_err(), Unshattered::Stopped);
}

#[test]
fn no_change_is_on_the_inside_that_a_matter_says() {
    let mut renderer = renderer();
    let model = yard();
    let whole = prepare(&model);
    let mut request = at(&in_front(), 0.3, 0.0);
    request.camera = Camera::named(View::ThreeQuarters, &whole.bounds.unwrap(), 4.0 / 3.0);
    let mut reds = |is_inside_said: bool, look: &dyn Fn(PieceKey) -> Look| {
        let given = InPieces {
            is_inside_said,
            ..without_cracks()
        };
        let prepared = whole.with_pieces(&model, &[(0, Arc::new(given))]).unwrap();
        let mut scene = renderer.upload(&prepared).unwrap();
        scene.wear_each(look);
        count(&renderer.picture(&scene, &request).unwrap(), is_red)
    };
    let blue = |_| Look {
        tint: Some(Tint([0, 0, 170])),
        ..Look::default()
    };
    let without = |key: PieceKey| Look {
        hidden: key.material == Some(CONCRETE),
        ..Look::default()
    };
    let nothing = |_| Look {
        hidden: true,
        ..Look::default()
    };
    let plain = reds(true, &|_| Look::default());
    assert!(plain > 500, "{plain}");
    // But for the edges, which have some of the outside.
    let under_blue = reds(true, &blue);
    assert!(under_blue * 10 > plain * 9, "{under_blue} of {plain}");
    assert_eq!(reds(true, &without), plain);
    // It goes with its part all the same.
    assert_eq!(reds(true, &nothing), 0);
    // That of the shape changes as the shape does.
    assert_eq!(reds(false, &blue), 0);
}

/// What is said to be where a point of the model is seen.
fn under(renderer: &Renderer, scene: &Scene, request: &Request, point: Vec3) -> Answer {
    let question = renderer.ask(scene, request, seen_at(scene, request, point));
    let question = question.unwrap();
    loop {
        match question.answer() {
            Some(answer) => break answer.unwrap(),
            None => std::thread::yield_now(),
        }
    }
}

#[test]
fn what_is_under_the_pointer_is_the_piece_that_is_seen_there() {
    let mut renderer = renderer();
    let model = yard();
    let given = Arc::new(without_cracks());
    let prepared = prepare(&model).with_pieces(&model, &[(0, given.clone())]);
    let prepared = prepared.unwrap();
    let scene = renderer.upload(&prepared).unwrap();
    let mut request = at(&in_front(), 0.5, 0.0);
    let bounds = prepared.bounds_apart(0.5).unwrap();
    request.camera = Camera::named(View::Front, &bounds, 4.0 / 3.0);
    let foot = foot(&prepared.bounds.unwrap());
    let asked = |point: Vec3| under(&renderer, &scene, &request, point).piece;
    // Before any picture: what is asked is where the picture would show it.
    let fronts = given.broken.pieces.iter().map(|piece| {
        let middle = middle(piece) + Vec3::Y * 0.75;
        middle.with_z(0.1) + (middle - foot) * 0.5
    });
    let fronts: Vec<Vec3> = fronts.collect();
    let answers: Vec<_> = fronts.iter().map(|point| asked(*point)).collect();
    let lamp = asked(LAMP + (LAMP.with_y(0.0) - foot) * 0.5);
    let picture = renderer.picture(&scene, &request).unwrap();
    let of = |part, material| {
        Some(PieceKey {
            part,
            material: Some(material),
        })
    };
    let mut seen = 0;
    for (point, answer) in fronts.iter().zip(answers) {
        if pixel(&picture, &scene, &request, *point)[3] == 255 {
            assert_eq!(answer, of(0, PAINT), "{point}");
            seen += 1;
        }
    }
    assert!(seen >= 8, "{seen}");
    assert_eq!(lamp, of(1, IRON));
}

#[test]
fn the_number_under_the_pointer_is_that_of_the_piece_that_is_seen_there() {
    let renderer = renderer();
    let model = yard();
    let given = Arc::new(without_cracks());
    let whole = prepare(&model);
    let prepared = whole.with_pieces(&model, &[(0, given.clone())]).unwrap();
    let scene = renderer.upload(&prepared).unwrap();
    let mut request = at(&in_front(), 0.5, 0.0);
    let bounds = prepared.bounds_apart(0.5).unwrap();
    request.camera = Camera::named(View::Front, &bounds, 4.0 / 3.0);
    // The wall is one piece thick: from the front, nothing is before the middle of any of them.
    for (number, piece) in given.broken.pieces.iter().enumerate() {
        let place = prepared.piece_apart(0, piece.centre, 0.5);
        let answer = under(
            &renderer,
            &scene,
            &request,
            place.transform_point3(middle(piece)),
        );
        assert_eq!(answer.piece.map(|piece| piece.part), Some(0), "{number}");
        assert_eq!(answer.broken, Some(number as u32));
    }
    // What is not broken has none, in this model and in the whole one.
    let foot = foot(&prepared.bounds.unwrap());
    let lamp = LAMP + (LAMP.with_y(0.0) - foot) * 0.5;
    let answer = under(&renderer, &scene, &request, lamp);
    assert_eq!(answer.piece.map(|piece| piece.part), Some(1));
    assert_eq!(answer.broken, None);
    let scene = renderer.upload(&whole).unwrap();
    let answer = under(&renderer, &scene, &in_front(), Vec3::Y * 0.75);
    assert_eq!(answer.piece.map(|piece| piece.part), Some(0));
    assert_eq!(answer.broken, None);
}

#[test]
fn the_box_of_the_faces_inside_goes_as_far_as_they_do() {
    let model = yard();
    let given = Arc::new(without_cracks());
    let prepared = prepare(&model).with_pieces(&model, &[(0, given.clone())]);
    let prepared = prepared.unwrap();
    let inside = PieceKey {
        part: 0,
        material: Some(CONCRETE),
    };
    // What is out of it is not looked for under the pointer.
    let around = prepared.bounds_apart_of(&HashSet::from([inside]), 1.0);
    let around = around.unwrap();
    for contact in &given.broken.contacts {
        let at = Vec3::from(contact.centre.map(|value| value as f32));
        for number in contact.pieces {
            let centre = given.broken.pieces[number as usize].centre;
            let at = prepared.piece_apart(0, centre, 1.0).transform_point3(at);
            let near = at.clamp(around.min, around.max);
            assert!(at.distance(near) < 1e-4, "{number}: {at} out of {around:?}");
        }
    }
}

/// Glass of a colour: a near one dims the light of a far one, and the order is read in a pixel.
fn glass(colour: Vec3) -> Material {
    Material {
        base_color: colour,
        opacity: 0.8,
        transparency: Transparency::Blend,
        ..Material::default()
    }
}

/// Those of [`materials`], then a blue glass and an amber one.
fn glassy() -> Vec<Material> {
    let mut all = materials();
    all.extend([
        glass(Vec3::new(0.1, 0.2, 0.6)),
        glass(Vec3::new(0.6, 0.35, 0.05)),
    ]);
    all
}

/// A glass of each of the colours of the pieces, at its place among [`HUES`]: as they are drawn with
/// all their colour.
fn hued() -> Vec<Material> {
    let hue = |colour: [u8; 3]| {
        let [r, g, b, _] = Corner::new(Vec3::ZERO, colour).colour.map(f32::from);
        glass(Vec3::new(r, g, b) / 255.0)
    };
    HUES.map(hue).to_vec()
}

/// The pieces of a shape of blue glass, amber inside.
fn of_glass(solid: &Solid, size: f64) -> Arc<InPieces> {
    let faces = |(mark, material)| Faces {
        mark,
        material: Some(material),
        pattern: None,
        cover: None,
    };
    Arc::new(InPieces {
        broken: Arc::new(broken(solid, size, 1)),
        inside: INSIDE,
        faces: vec![[(0, GLASS), (INSIDE, AMBER)].map(faces).to_vec()],
        is_inside_said: true,
    })
}

/// Each piece of these parts as a part of its own, where it is drawn when they are so far apart. `worn`
/// gives the material of its faces of a mark, from the place of its colour among [`HUES`]. A whole model
/// sorts what is seen through by its parts: it is right for these ones.
fn as_parts(
    broken: &[(&InPieces, Mat4)],
    foot: Vec3,
    apart: f32,
    worn: impl Fn(u32, usize) -> usize,
) -> Vec<(Vec<Surface>, Mat4)> {
    let mut parts = Vec::new();
    for (given, world) in broken {
        let pieces = given.broken.pieces.iter().zip(colours(&given.broken));
        for (piece, hue) in pieces {
            let bits = piece.bits.iter();
            let surfaces = bits.flat_map(|bit| {
                let surfaces = bit.shape.surfaces(|_| None, &mut Budget::default());
                surfaces.unwrap()
            });
            let surfaces = surfaces.map(|(mark, surface)| Surface {
                material: Some(worn(mark, hue)),
                ..surface
            });
            let middle = world.transform_point3(middle(piece));
            let place = Mat4::from_translation((middle - foot) * apart) * *world;
            parts.push((surfaces.collect(), place));
        }
    }
    parts
}

/// Looking at a point from a little above, turned by so many degrees from the front.
fn around(target: Vec3, yaw: f32, distance: f32) -> Request {
    let camera = Camera {
        target,
        yaw,
        pitch: 10.0,
        distance,
        field_of_view: FIELD_OF_VIEW,
    };
    Request {
        camera,
        ..in_front()
    }
}

/// Two in front of each other have two colours: in the wrong order, the far one is lit through the near one.
#[test]
fn the_pieces_of_a_pane_are_drawn_the_farthest_first() {
    let mut renderer = renderer();
    let solid = block([1.0, 1.0, 1.0]);
    let world = Mat4::from_translation(Vec3::Y * 0.5);
    let mut model = model([(vec![surface(&solid, GLASS)], world)]);
    model.materials = glassy();
    let whole = prepare(&model);
    let given = of_glass(&solid, 0.5);
    let prepared = whole.with_pieces(&model, &[(0, given.clone())]).unwrap();
    let scene = renderer.upload(&prepared).unwrap();
    let foot = foot(&whole.bounds.unwrap());
    let mut truth = self::model(as_parts(&[(&given, world)], foot, 0.3, |_, hue| hue));
    truth.materials = hued();
    let mut truth = renderer.upload(&prepare(&truth)).unwrap();
    light_as(&mut truth, &scene);
    // The order of the model is that of the pieces from one side: they are seen from both.
    for yaw in [20.0, 200.0] {
        let request = at(&around(Vec3::Y * 0.5, yaw, 5.0), 0.3, 1.0);
        let seen = renderer.picture(&scene, &request).unwrap();
        let truth = renderer.picture(&truth, &request).unwrap();
        assert!(is_same(difference(&format!("from {yaw}"), &truth, &seen)));
    }
}

#[test]
fn two_panes_apart_are_sorted_by_where_their_pieces_are() {
    let mut renderer = renderer();
    // The long one goes from behind the short one to before it, and its middle is behind it.
    let solids = [block([3.0, 1.0, 0.1]), block([1.0, 1.0, 0.1])];
    let worlds = [
        Mat4::from_translation(Vec3::new(-0.35, 0.5, -0.8))
            * Mat4::from_rotation_y(-60_f32.to_radians()),
        Mat4::from_translation(Vec3::new(0.65, 0.5, -0.2)),
    ];
    let parts = solids.iter().zip(worlds);
    let mut model = model(parts.map(|(solid, world)| (vec![surface(solid, GLASS)], world)));
    model.materials = glassy();
    let whole = prepare(&model);
    let given = solids.each_ref().map(|solid| of_glass(solid, 0.5));
    let parts = [(0, given[0].clone()), (1, given[1].clone())];
    let scene = renderer
        .upload(&whole.with_pieces(&model, &parts).unwrap())
        .unwrap();
    let foot = foot(&whole.bounds.unwrap());
    let broken = [(&*given[0], worlds[0]), (&*given[1], worlds[1])];
    let mut truth = self::model(as_parts(&broken, foot, 0.2, |_, hue| hue));
    truth.materials = hued();
    let mut truth = renderer.upload(&prepare(&truth)).unwrap();
    light_as(&mut truth, &scene);
    let request = at(&around(Vec3::new(-0.1, 0.5, -0.6), -20.0, 6.0), 0.2, 1.0);
    let seen = renderer.picture(&scene, &request).unwrap();
    let truth = renderer.picture(&truth, &request).unwrap();
    assert!(is_same(difference("two panes", &truth, &seen)));
}

/// What is seen through in a picture, as it is drawn.
fn through<'a>(scene: &'a Scene, request: &Request) -> Vec<Through<'a>> {
    let clear = scene.pieces_shown().filter(|piece| {
        piece.over.is_none() && scene.materials[piece.material].kind == LookKind::Clear
    });
    scene.farthest_first(clear, request.camera.axes()[2])
}

/// The yard, with a pane of glass before the wall when it is asked for.
fn yard_and(pane: bool) -> (Model, Vec<(Vec<Surface>, Mat4)>) {
    let standing = Mat4::from_translation(Vec3::Y * 0.75);
    let mut whole = vec![lamp()];
    if pane {
        let pane = surface(&block([1.0, 1.0, 0.05]), GLASS);
        whole.push((vec![pane], Mat4::from_translation(Vec3::new(0.3, 0.6, 0.6))));
    }
    let parts = [(vec![surface(&wall(), PAINT)], standing)]
        .into_iter()
        .chain(whole.clone());
    let mut model = model(parts);
    model.materials = glassy();
    (model, whole)
}

/// The same yard, its wall in its pieces as parts and the rest where it goes: what a model that is not in
/// its pieces draws.
fn yard_apart(model: &Model, whole: Vec<(Vec<Surface>, Mat4)>, given: &InPieces) -> Model {
    let from = foot(&prepare(model).bounds.unwrap());
    let standing = Mat4::from_translation(Vec3::Y * 0.75);
    let worn = |mark: u32, _: usize| if mark == INSIDE { CONCRETE } else { PAINT };
    let mut parts = as_parts(&[(given, standing)], from, 0.3, worn);
    for (surfaces, world) in whole {
        let corners = surfaces.iter().flat_map(|surface| &surface.positions);
        let corners = corners.map(|at| world.transform_point3(*at));
        let bounds = corners
            .map(|at| Bounds { min: at, max: at })
            .reduce(Bounds::and);
        let way = (foot(&bounds.expect("it has corners")) - from) * 0.3;
        parts.push((surfaces, Mat4::from_translation(way) * world));
    }
    let mut truth = self::model(parts);
    truth.materials = glassy();
    truth
}

#[test]
fn pieces_that_go_out_of_sight_are_not_drawn() {
    let model = yard();
    let broken = prepare(&model).with_pieces(&model, &[(0, Arc::new(pieces()))]);
    let mut renderer = renderer();
    let scene = renderer.upload(&broken.unwrap()).unwrap();
    let mut close = in_front();
    close.camera.target = LAMP;
    close.camera.distance = 0.6;
    // The lamp alone at first. Then it leaves, and the wall comes.
    for apart in [0.0, 0.5, 1.0] {
        let request = at(&close, apart, 0.0);
        let mut drawn = |alone| {
            scene.alone.set(alone);
            scene.asked.take();
            let picture = renderer.picture(&scene, &request).unwrap();
            (picture, scene.asked.take())
        };
        let (picture, [draws, _]) = drawn(false);
        let (whole, [all, _]) = drawn(true);
        assert!(draws < all, "{apart}: {draws} draws of {all}");
        assert!(picture == whole, "{apart}: it is not the same picture");
    }
}

#[test]
fn an_opaque_model_apart_is_drawn_as_before() {
    let mut renderer = renderer();
    let (model, whole) = yard_and(false);
    let given = Arc::new(without_cracks());
    let prepared = prepare(&model).with_pieces(&model, &[(0, given.clone())]);
    let scene = renderer.upload(&prepared.unwrap()).unwrap();
    let truth = prepare(&yard_apart(&model, whole, &given));
    let mut truth = renderer.upload(&truth).unwrap();
    light_as(&mut truth, &scene);
    let request = at(&around(Vec3::new(0.3, 0.75, 0.0), 30.0, 7.0), 0.3, 0.0);
    assert!(through(&scene, &request).is_empty());
    let seen = renderer.picture(&scene, &request).unwrap();
    let truth = renderer.picture(&truth, &request).unwrap();
    assert!(is_same(difference("opaque", &truth, &seen)));
}

#[test]
fn a_whole_pane_is_drawn_as_before() {
    let mut renderer = renderer();
    let (model, whole) = yard_and(true);
    let given = Arc::new(without_cracks());
    let prepared = prepare(&model).with_pieces(&model, &[(0, given.clone())]);
    let scene = renderer.upload(&prepared.unwrap()).unwrap();
    let truth = prepare(&yard_apart(&model, whole, &given));
    let mut truth = renderer.upload(&truth).unwrap();
    light_as(&mut truth, &scene);
    let request = at(&around(Vec3::new(0.3, 0.75, 0.0), 30.0, 7.0), 0.3, 0.0);
    // In one draw for each side, as it ever was.
    let drawn = through(&scene, &request);
    assert!(matches!(&drawn[..], [one] if one.triangles.is_none()));
    let seen = renderer.picture(&scene, &request).unwrap();
    let truth = renderer.picture(&truth, &request).unwrap();
    assert!(is_same(difference("a whole pane", &truth, &seen)));
}

/// So many walls of one mesh in a row, and the pieces of the wall on each.
fn walls(count: usize) -> (Model, Vec<(usize, Arc<InPieces>)>) {
    let mut model = model([(vec![surface(&wall(), PAINT)], Mat4::IDENTITY)]);
    let first = model.parts[0].clone();
    model.parts = (0..count)
        .map(|at| {
            let world = Mat4::from_translation(Vec3::new(at as f32 * 2.5, 0.75, 0.0));
            Part {
                rank: at + 1,
                local: world,
                world,
                ..first.clone()
            }
        })
        .collect();
    let given = Arc::new(pieces());
    (model, (0..count).map(|at| (at, given.clone())).collect())
}

#[test]
fn turning_a_model_in_pieces_works_out_nothing_again() {
    let mut renderer = renderer();
    // The draws of an image and what its light asked, while the camera turns around the walls.
    let mut turning = |count: usize, is_broken: bool| {
        let (model, parts) = walls(count);
        let whole = prepare(&model);
        let prepared = match is_broken {
            true => whole.with_pieces(&model, &parts).unwrap(),
            false => whole,
        };
        let scene = renderer.upload(&prepared).unwrap();
        let bounds = prepared.bounds_apart(0.5).unwrap();
        let camera = Camera::named(View::Front, &bounds, 1.25);
        let mut request = at(&Request::new(camera, 160, 120), 0.5, 0.0);
        renderer.picture(&scene, &request).unwrap();
        scene.asked.take();
        scene.lighting.forget_asked();
        let mut all = Vec::new();
        for _ in 0..3 {
            request.camera.yaw += 2.0;
            renderer.picture(&scene, &request).unwrap();
            all.push((scene.asked.take()[0], scene.lighting.forget_asked()));
        }
        all
    };
    let whole = turning(8, false);
    let [few, many] = [4, 8].map(|count| turning(count, true));
    // Nothing of the light, and as many draws for twice as many parts: as for the model whole, whose one
    // mesh is now the outside and the inside, whose depth is asked with that of the outside.
    assert_eq!(few, many);
    assert_eq!(
        many,
        whole
            .iter()
            .map(|(draws, light)| (draws + 1, *light))
            .collect::<Vec<_>>()
    );
    assert!(many.iter().all(|(_, light)| *light == 0), "{many:?}");
}

/// So many walls in a row whose meshes are all different, and for each, the pieces of the wall, which are
/// all different too.
fn different_walls(count: usize) -> (Model, Vec<(usize, Arc<InPieces>)>) {
    let model = model((0..count).map(|at| {
        let wall = block([2.0 + at as f64 * 0.01, 1.5, 0.2]);
        let world = Mat4::from_translation(Vec3::new(at as f32 * 2.5, 0.75, 0.0));
        (vec![surface(&wall, PAINT)], world)
    }));
    let given = pieces();
    let parts = (0..count).map(|at| (at, Arc::new(given.clone())));
    (model, parts.collect())
}

/// The picture of so many different walls, whole or in their pieces, and the draws it asked for, at once and
/// one after the other, with the same as it was drawn before: each piece alone.
fn different(renderer: &mut Renderer, count: usize, is_broken: bool) -> [(Picture, usize); 3] {
    let (model, parts) = different_walls(count);
    let whole = prepare(&model);
    let prepared = match is_broken {
        true => whole.with_pieces(&model, &parts).unwrap(),
        false => whole,
    };
    let scene = renderer.upload(&prepared).unwrap();
    let bounds = prepared.bounds_apart(0.5).unwrap();
    let camera = Camera::named(View::Front, &bounds, 1.25);
    let request = at(&Request::new(camera, 160, 120), 0.5, 0.0);
    let mut drawn = || {
        let picture = renderer.picture(&scene, &request).unwrap();
        (picture, scene.asked.take()[0])
    };
    drawn();
    let at_once = drawn();
    scene.one_by_one.set(true);
    let one_by_one = drawn();
    scene.alone.set(true);
    [at_once, one_by_one, drawn()]
}

#[test]
fn parts_that_are_all_different_are_asked_together() {
    let mut renderer = renderer();
    // Their depth together, then their light; in pieces, that of the faces inside too, whatever their count.
    for (is_broken, draws) in [(false, 2), (true, 3)] {
        for count in [4, 8] {
            let [(picture, asked), _, (alone, _)] = different(&mut renderer, count, is_broken);
            assert_eq!(asked, draws, "{count} walls, in pieces: {is_broken}");
            assert!(picture == alone, "it is not the same picture");
        }
    }
    // What the card of the tests can do.
    let can = wgpu::Features::INDIRECT_FIRST_INSTANCE;
    assert!(renderer.common.device.features().contains(can));
}

#[test]
fn a_card_without_it_draws_the_same() {
    let mut renderer = renderer();
    for is_broken in [false, true] {
        let [(picture, asked), (each, one_by_one), (alone, draws)] =
            different(&mut renderer, 8, is_broken);
        // As few: each mesh is shown once, and they follow each other in their room.
        assert_eq!(asked, one_by_one);
        assert!(one_by_one < draws, "{one_by_one} and {draws}");
        assert!(
            picture == each && each == alone,
            "it is not the same picture"
        );
    }
}

/// So many tiles of 60 cm in rows of 50, whose meshes are all different, and for each, the pieces of a tile,
/// which are all different too.
fn tiles(count: usize) -> (Model, Vec<(usize, Arc<InPieces>)>) {
    let tile = |at: usize| block([0.6 + at as f64 * 1e-4, 0.6, 0.2]);
    let model = model((0..count).map(|at| {
        let place = Vec3::new((at % 50) as f32, 0.3 + (at / 50) as f32, 0.0);
        (
            vec![surface(&tile(at), PAINT)],
            Mat4::from_translation(place),
        )
    }));
    let given = pieces_of(&tile(0), 0.3);
    let parts = (0..count).map(|at| (at, Arc::new(given.clone())));
    (model, parts.collect())
}

/// A renderer on a device made as the one of the window: it cannot ask for several draws at once.
fn in_a_window() -> Renderer {
    let gpu = Gpu::as_a_window(Driver::Software).expect("the tests need lavapipe");
    let can = wgpu::Features::INDIRECT_FIRST_INSTANCE;
    assert!(!gpu.device.features().contains(can));
    Renderer::shaded(&gpu.device, &gpu.queue, COLOR_FORMAT, Shadows::COARSE).unwrap()
}

/// So many tiles in their pieces, half apart, and the whole of them from the front.
fn tiles_apart(renderer: &Renderer, count: usize) -> (Scene, Request) {
    let (model, parts) = tiles(count);
    let prepared = prepare(&model).with_pieces(&model, &parts).unwrap();
    let scene = renderer.upload(&prepared).unwrap();
    let bounds = prepared.bounds_apart(0.5).unwrap();
    let camera = Camera::named(View::Front, &bounds, 1.25);
    (scene, at(&Request::new(camera, 160, 120), 0.5, 0.0))
}

/// The rooms that the shapes of a scene are in.
fn rooms(scene: &Scene) -> usize {
    let shapes = scene.shapes.iter().flatten();
    let rooms: HashSet<_> = shapes.map(|shape| Arc::as_ptr(&shape.room)).collect();
    rooms.len()
}

#[test]
fn a_window_asks_the_pieces_of_a_model_in_few_draws() {
    let mut renderer = in_a_window();
    let (scene, request) = tiles_apart(&renderer, 2000);
    renderer.picture(&scene, &request).unwrap();
    scene.asked.take();
    let picture = renderer.picture(&scene, &request).unwrap();
    let [draws, _] = scene.asked.take();
    let took = renderer.took();
    let rooms = rooms(&scene);
    let _ = writeln!(
        io::stderr(),
        "2,000 different parts in pieces: {draws} draws in {rooms} rooms, commands {:?}, sent {:?}",
        took.commands,
        took.sent
    );
    // In each room, the depth, then the light of the outside and of the inside.
    assert!(draws <= 3 * rooms, "{draws} draws in {rooms} rooms");
    scene.alone.set(true);
    let alone = renderer.picture(&scene, &request).unwrap();
    assert!(picture == alone, "it is not the same picture");
}

#[test]
fn a_part_hidden_among_the_pieces_is_not_drawn() {
    let mut renderer = in_a_window();
    let (mut scene, request) = tiles_apart(&renderer, 8);
    let all = renderer.picture(&scene, &request).unwrap();
    scene.asked.take();
    renderer.picture(&scene, &request).unwrap();
    let [together, _] = scene.asked.take();
    scene.wear_each(|key| Look {
        hidden: key.part == 3,
        ..Look::default()
    });
    let hidden = renderer.picture(&scene, &request).unwrap();
    let [draws, _] = scene.asked.take();
    // The depth, the outside and the inside, each cut in two where it is, but the outside of those after it
    // and the inside of those before it, whose depth follows each other.
    assert_eq!(together, 3);
    assert!(draws <= 7, "{draws} draws");
    scene.alone.set(true);
    let alone = renderer.picture(&scene, &request).unwrap();
    assert!(
        hidden == alone && hidden != all,
        "it is not the same picture"
    );
}

#[test]
fn turning_the_camera_sorts_nothing_again() {
    let mut renderer = in_a_window();
    let (mut scene, mut request) = tiles_apart(&renderer, 200);
    renderer.picture(&scene, &request).unwrap();
    let sorted = scene.sorted.get();
    for _ in 0..3 {
        request.camera.yaw += 2.0;
        scene.looked.take();
        renderer.picture(&scene, &request).unwrap();
        // What is in sight is looked for by groups of pieces.
        let looked = scene.looked.take();
        assert!(
            looked * 8 < scene.pieces.len(),
            "{looked} boxes of {}",
            scene.pieces.len()
        );
    }
    assert_eq!(scene.sorted.get(), sorted);
    // What hides a part sorts them again, once.
    scene.wear_each(|key| Look {
        hidden: key.part == 5,
        ..Look::default()
    });
    for _ in 0..2 {
        request.camera.yaw += 2.0;
        renderer.picture(&scene, &request).unwrap();
    }
    assert_eq!(scene.sorted.get(), sorted + 1);
}
