//! On lavapipe. What a picture asks for is counted, never timed, and is held against the same picture
//! whose pieces are all drawn, each alone.

use std::sync::Arc;

use kassets_core::changes::Look;
use kassets_core::glam::Quat;
use kassets_core::model::{Material, Mesh, Part, Surface, Transparency};
use kassets_core::motions::{Noted, Track};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::{Folder, Limits, Model};

use super::*;
use crate::camera::axes;
use crate::renderer::view_projection;
use crate::{
    COLOR_FORMAT, Camera, Driver, FIELD_OF_VIEW, Gpu, Light, Marked, Outline, Picture, Prepared,
    Renderer, Request,
};

const RED: usize = 0;
const GREEN: usize = 1;
const LEAF: usize = 2;
const FLOWER: usize = 3;
const AMBER: usize = 4;
const BLUE: usize = 5;

/// A crate of 40 cm, a post of 1 m and a pane.
const CRATE: [f64; 3] = [0.4, 0.4, 0.4];
const POST: [f64; 3] = [0.1, 1.0, 0.1];
const PANE: [f64; 3] = [0.8, 0.8, 0.02];

/// Two that are solid, two that are cut out, of the same colours, and two of glass.
fn materials() -> Vec<Material> {
    let material = |colour: [f32; 3]| Material {
        base_color: Vec3::from(colour),
        ..Material::default()
    };
    let (red, green) = (material([0.7, 0.02, 0.02]), material([0.02, 0.5, 0.02]));
    let cut = |of: &Material| Material {
        transparency: Transparency::Cutout(0.5),
        double_sided: true,
        ..of.clone()
    };
    let glass = |colour| Material {
        opacity: 0.5,
        transparency: Transparency::Blend,
        ..material(colour)
    };
    let (leaf, flower) = (cut(&green), cut(&red));
    let (amber, blue) = (glass([0.8, 0.4, 0.02]), glass([0.02, 0.1, 0.8]));
    vec![red, green, leaf, flower, amber, blue]
}

/// A part for each thing: its size, its material and its place. Those of one size and one material have
/// one mesh.
type Thing = ([f64; 3], usize, Mat4);

fn model(things: &[Thing]) -> Model {
    let mut model = Model {
        materials: materials(),
        ..Model::default()
    };
    let mut meshes: Vec<([f64; 3], usize)> = Vec::new();
    for (index, &(size, material, world)) in things.iter().enumerate() {
        let known = meshes.iter().position(|mesh| *mesh == (size, material));
        let mesh = known.unwrap_or_else(|| {
            let budget = &mut Budget::default();
            let solid = cuboid(size, 0.0, Detail::Fine, budget).unwrap();
            model.meshes.push(Mesh {
                name: String::new(),
                surfaces: vec![Surface {
                    material: Some(material),
                    ..solid.surface(None, budget).unwrap()
                }],
            });
            meshes.push((size, material));
            meshes.len() - 1
        });
        model.parts.push(Part {
            name: "thing".to_owned(),
            rank: index + 1,
            parent: None,
            local: world,
            world,
            mesh: Some(mesh),
            volume: None,
        });
    }
    model
}

fn at(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}

struct Bench {
    renderer: Renderer,
    scene: Scene,
    request: Request,
}

impl Bench {
    /// Seen from the front, so far from the origin.
    fn new(things: &[Thing], distance: f32) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let prepared = Prepared::new(&folder, &model(things), &Limits::default());
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let scene = renderer.upload(&prepared).unwrap();
        let camera = Camera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance,
            field_of_view: FIELD_OF_VIEW,
        };
        Self {
            renderer,
            scene,
            request: Request::new(camera, 200, 160),
        }
    }

    /// The picture, with the draws that it asked for and their triangles.
    fn picture(&mut self) -> (Picture, [usize; 2]) {
        self.scene.asked.take();
        let picture = self.renderer.picture(&self.scene, &self.request).unwrap();
        (picture, self.scene.asked.take())
    }

    /// The same as it was drawn before: each piece alone, in sight or not.
    fn alone(&mut self) -> (Picture, [usize; 2]) {
        self.scene.alone.set(true);
        let drawn = self.picture();
        self.scene.alone.set(false);
        drawn
    }

    /// The image of a window with this outline.
    fn image(&mut self, outline: &Outline) -> Picture {
        let common = self.renderer.common.clone();
        let (device, queue) = (&common.device, &common.queue);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: crate::offscreen::extent(self.request.width, self.request.height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let renderer = &mut self.renderer;
        while !renderer
            .follow(&self.scene, &self.request, outline, &view)
            .unwrap()
        {}
        Picture::read(device, queue, &texture).unwrap()
    }

    /// The part that a click in the middle of the picture finds.
    fn clicked(&self) -> Option<usize> {
        let question = self
            .renderer
            .ask(&self.scene, &self.request, [100.5, 80.5])
            .unwrap();
        loop {
            match question.answer() {
                Some(answer) => return answer.unwrap().piece.map(|piece| piece.part),
                None => std::thread::yield_now(),
            }
        }
    }

    /// The triangles of all its pieces.
    fn triangles(&self) -> usize {
        let pieces = self.scene.pieces.iter();
        pieces.map(|piece| self.scene.triangles(piece)).sum()
    }
}

#[test]
fn what_is_out_of_sight_is_not_drawn() {
    // A row of crates, the first one in front of the camera, and one towards the light, behind the eye.
    let light = Light::default();
    let above = axes(light.yaw, light.pitch)[2] * 5.0;
    let mut things: Vec<Thing> = (0..5)
        .map(|index| (CRATE, RED, at(index as f32 * 3.0, 0.0, 0.0)))
        .collect();
    things.push(([1.0; 3], GREEN, Mat4::from_translation(above)));
    let mut bench = Bench::new(&things, 1.5);
    let all = bench.triangles();
    let own = bench.scene.triangles(&bench.scene.pieces[0]);

    // Its depth, then its light.
    let (near, [_, triangles]) = bench.picture();
    assert_eq!(triangles, own * 2);
    let (alone, asked) = bench.alone();
    assert_eq!(asked, [things.len() * 2, all * 2]);
    assert!(near == alone, "it is not the same picture");
    // From far away, all of them.
    bench.request.camera.distance = 60.0;
    let (far, [_, triangles]) = bench.picture();
    assert_eq!(triangles, all * 2);
    assert!(far == bench.alone().0, "it is not the same picture");

    // A movement brings the second one in sight.
    bench.request.camera.distance = 1.5;
    let track = Track {
        part: 1,
        translations: vec![Vec3::X * 3.0, Vec3::new(0.3, 0.2, -0.6)],
        rotations: vec![Quat::IDENTITY; 2],
        scales: vec![Vec3::ONE],
    };
    let noted = Arc::new(Noted {
        times: vec![0.0, 1.0],
        values: vec![0.0, 1.0],
        tracks: vec![track],
        stays: Vec::new(),
    });
    bench.scene.pose(&noted, 1.0);
    let (moved, [_, triangles]) = bench.picture();
    assert_eq!(triangles, own * 4);
    assert!(moved == bench.alone().0, "it is not the same picture");
    bench.scene.rest();
    assert!(near == bench.picture().0, "it is not back");

    // The one behind the eye has its shadow all the same: hidden, it has none.
    let last = things.len() - 1;
    bench.scene.wear_each(|key| Look {
        hidden: key.part == last,
        ..Look::default()
    });
    assert!(near != bench.picture().0, "its shadow was not there");
}

/// Two rows of crates and posts, one after the other, and three crates cut out, one of them in a mirror.
fn yard() -> Vec<Thing> {
    let row = |index: usize| {
        let (size, material) = [(CRATE, RED), (POST, GREEN)][index % 2];
        let (across, high) = ((index % 6) as f32, (index / 6) as f32);
        let place = at(across * 0.7 - 1.75, high * 1.2 - 0.6, index as f32 * -0.1);
        (size, material, place)
    };
    let cut = |across: f32| (CRATE, LEAF, at(across, 1.7, across * 0.3));
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let (size, material, place) = cut(0.0);
    let mirrored = (size, material, place * mirror);
    let mut things: Vec<Thing> = (0..12).map(row).collect();
    things.extend([cut(-0.9), mirrored, cut(0.9)]);
    things
}

#[test]
fn pieces_of_one_shape_are_drawn_together() {
    let mut bench = Bench::new(&yard(), 12.0);
    let all = bench.triangles();
    let cut = bench.scene.triangles(&bench.scene.pieces[12]) * 3;
    // The depth of the crates and of the posts at once, then their light, and what is cut out, whose two
    // faces are seen in a mirror or not.
    let (together, asked) = bench.picture();
    assert_eq!(asked, [4, (all - cut) * 2 + cut]);
    let (alone, asked) = bench.alone();
    assert_eq!(asked, [12 * 2 + 3, (all - cut) * 2 + cut]);
    assert!(together == alone, "it is not the same picture");

    // One that is hidden cuts nothing in two.
    bench.scene.wear_each(|key| Look {
        hidden: key.part == 4,
        ..Look::default()
    });
    let (hidden, [draws, _]) = bench.picture();
    assert_eq!(draws, 4);
    assert!(hidden == bench.alone().0 && hidden != together);

    // What a mirror turns over has its other faces left out: it is not drawn with the others.
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let mut bench = Bench::new(
        &[(CRATE, RED, at(-0.5, 0.0, 0.0)), (CRATE, RED, mirror)],
        4.0,
    );
    let (mirrored, [draws, _]) = bench.picture();
    assert_eq!(draws, 4);
    assert!(mirrored == bench.alone().0, "it is not the same picture");
}

#[test]
fn a_model_whose_pieces_are_all_different_asks_no_more_draws() {
    let things = [
        (CRATE, RED, at(-0.8, 0.0, 0.0)),
        (CRATE, GREEN, at(0.0, 0.0, 0.0)),
        (POST, LEAF, at(0.6, 0.0, 0.0)),
        (PANE, BLUE, at(0.0, 0.0, 0.5)),
    ];
    let mut bench = Bench::new(&things, 6.0);
    assert_eq!(bench.scene.order, [0, 1, 2, 3]);
    // The depth of the two crates at once, then each for its light; what is cut out, and the glass.
    let (picture, asked) = bench.picture();
    assert_eq!(asked[0], 1 + 2 + 1 + 2);
    let (alone, [each, _]) = bench.alone();
    assert!(picture == alone && each == asked[0] + 1);
}

#[test]
fn the_picture_is_the_same_whatever_the_order() {
    let mut things = yard();
    things.extend([
        (PANE, AMBER, at(-0.5, 0.1, 0.8)),
        (PANE, BLUE, at(0.0, 0.0, 1.1)),
        (PANE, AMBER, at(0.4, -0.2, 1.4)),
    ]);
    let mut bench = Bench::new(&things, 12.0);
    let (picture, [draws, _]) = bench.picture();
    let (alone, [each, _]) = bench.alone();
    assert!(draws < each, "{draws} draws, and {each} for each alone");
    assert!(picture == alone, "it is not the same picture");
    things.reverse();
    let mut turned = Bench::new(&things, 12.0);
    let (reversed, asked) = turned.picture();
    assert_eq!(asked[0], draws);
    assert!(picture == reversed, "it hangs on the order of the model");
}

#[test]
fn a_click_finds_what_is_seen_where_two_faces_share_a_plane() {
    // The second and the third are at the same place, and the third is drawn with the first. Of what is
    // solid the last one drawn is seen, and of what is cut out the first one.
    for (first, second, seen) in [(RED, GREEN, 1), (FLOWER, LEAF, 2)] {
        let things = [
            (CRATE, first, at(-0.8, 0.0, 0.0)),
            (CRATE, second, at(0.0, 0.0, 0.0)),
            (CRATE, first, at(0.0, 0.0, 0.0)),
        ];
        let mut bench = Bench::new(&things, 4.0);
        assert_eq!(bench.scene.order, [0, 2, 1]);
        // Neither what is hidden nor what is out of sight changes it.
        for (is_hidden, distance) in [(false, 4.0), (true, 4.0), (false, 1.0)] {
            bench.scene.wear_each(|key| Look {
                hidden: is_hidden && key.part == 0,
                ..Look::default()
            });
            bench.request.camera.distance = distance;
            let (picture, _) = bench.picture();
            let [r, g, ..] = picture.rgba.as_chunks::<4>().0[80 * 200 + 100];
            assert_eq!(r > g, seen == 2, "{r} {g}");
            assert_eq!(bench.clicked(), Some(seen));
        }
    }
}

#[test]
fn a_click_finds_what_is_cut_out_before_the_glass_in_its_plane() {
    // Whichever comes first in the model.
    let (glass, cut) = (
        (PANE, BLUE, at(0.0, 0.0, 0.0)),
        (PANE, FLOWER, at(0.0, 0.0, 0.0)),
    );
    for (things, seen) in [([glass, cut], 1), ([cut, glass], 0)] {
        let mut bench = Bench::new(&things, 4.0);
        let (picture, _) = bench.picture();
        let [r, _, b, _] = picture.rgba.as_chunks::<4>().0[80 * 200 + 100];
        assert!(r > b, "the glass is over it: {r} {b}");
        assert_eq!(bench.clicked(), Some(seen));
    }
}

#[test]
fn glass_keeps_its_order() {
    let mut things: Vec<Thing> = [AMBER, BLUE, AMBER, BLUE]
        .into_iter()
        .zip([0.0, -0.6, 0.3, -0.3])
        .map(|(material, z)| (PANE, material, at(z * 0.2, 0.0, z)))
        .collect();
    things.extend([-0.5, 0.5].map(|x| (CRATE, RED, at(x, 0.0, -1.2))));
    let mut bench = Bench::new(&things, 4.0);
    // From the front, from the back, then between two of them.
    let views: [(f32, f32, &[usize]); 3] = [
        (0.0, 4.0, &[1, 3, 0, 2]),
        (180.0, 4.0, &[2, 0, 3, 1]),
        (0.0, 0.15, &[1, 3, 0]),
    ];
    for (yaw, distance, expected) in views {
        bench.request.camera.yaw = yaw;
        bench.request.camera.distance = distance;
        let view = view_projection(&bench.request, &bench.scene, None);
        let back = bench.request.camera.axes()[2];
        let clear = bench.scene.clear_in_sight(&view, back);
        let parts: Vec<usize> = clear.iter().map(|seen| seen.piece.key.part).collect();
        assert_eq!(parts, expected);
        let (picture, [draws, _]) = bench.picture();
        // Each alone, dimmed then added, after the two crates, twice.
        assert_eq!(draws, 2 + expected.len() * 2);
        assert!(picture == bench.alone().0, "it is not the same picture");
    }
}

/// So many crates in a row, red and green one after the other, of sizes that are all different: so are
/// their meshes.
fn all_different(count: usize) -> Vec<Thing> {
    let things = (0..count).map(|index| {
        let size = 0.3 + index as f64 * 0.01;
        let x = index as f32 * 0.5 - count as f32 * 0.25;
        ([size; 3], [RED, GREEN][index % 2], at(x, 0.0, 0.0))
    });
    things.collect()
}

#[test]
fn what_is_hidden_alone_or_pointed_is_drawn_as_before() {
    let mut bench = Bench::new(&all_different(8), 6.0);
    let (all, _) = bench.picture();
    // Their depth together, then the light of the red ones and of the green ones, one left out or not.
    bench.scene.wear_each(|key| Look {
        hidden: key.part == 3,
        ..Look::default()
    });
    let (hidden, [draws, _]) = bench.picture();
    assert_eq!(draws, 3);
    assert!(hidden == bench.alone().0 && hidden != all);

    // One alone, all the others hidden.
    bench.scene.wear_each(|key| Look {
        hidden: key.part != 4,
        ..Look::default()
    });
    let (alone, [draws, _]) = bench.picture();
    assert_eq!(draws, 2);
    assert!(alone == bench.alone().0, "it is not the same picture");

    // Under the pointer, and outlined as drawn one after the other.
    bench.scene.wear_each(|_| Look::default());
    assert_eq!(bench.clicked(), Some(4));
    let pieces = bench
        .scene
        .pieces
        .iter()
        .filter(|piece| piece.key.part == 4);
    let outline = Outline {
        pointed: Marked {
            pieces: pieces.map(|piece| piece.key).collect(),
            shown: 1.0,
        },
        ..Outline::default()
    };
    let pointed = bench.image(&outline);
    bench.scene.one_by_one.set(true);
    assert!(pointed == bench.image(&outline), "it is not the same image");
    assert!(
        pointed != bench.image(&Outline::default()),
        "it has no outline"
    );
}

#[test]
fn a_place_that_is_no_number_hides_nothing_around_it() {
    let box_around = |middle: f32| [-0.5, 0.5].map(|side| Vec3::splat(middle + side));
    let view = Mat4::IDENTITY;
    let sound = [box_around(0.0), box_around(40.0)].concat();
    assert!(!is_away(&around(sound.iter()), &view, WIDER));
    // The one in sight comes before the one that is no number, and the one after is out of sight.
    let mixed = [box_around(0.0), [Vec3::NAN; 2], box_around(40.0)].concat();
    let corners = around(mixed.iter());
    assert!(!is_away(&corners, &view, WIDER) && !is_within(&corners, &view));
}
