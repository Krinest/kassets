//! On lavapipe: a yard whose pieces a hand moves, beside the models that its script makes with the same
//! text.

use std::path::PathBuf;

use kassets_core::by_hand::read;
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::glam::Vec3;
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Model};
use kassets_script::{Asked, Made, Stop};
use tempfile::TempDir;

use crate::prepared::PLACE_FLOATS;
use crate::{
    COLOR_FORMAT, Camera, Driver, Gpu, Outline, Picture, Prepared, Renderer, Request, Scene, View,
};

const YARD: &str = "\
local wood = ka.material('wood', { tint = '#8a6a4a', roughness = 0.6 })
local stone = ka.material('stone', { tint = '#8a8f94', roughness = 0.9 })
local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
local crate = ka.model({ version = 1, make = function()
    return ka.part('crate', {
        ka.box(0.6, 0.5, 0.4):move(0, 0.25, 0):paint(wood),
        ka.part('lid', {
            ka.box(0.62, 0.04, 0.42):paint(stone),
            ka.box(0.1, 0.1, 0.1):move(0.2, 0.05, 0.1):paint(glass),
        }):turn('z', 8):move(0, 0.53, 0),
    })
end })
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
    return ka.part('yard', {
        ka.part('slab', { ka.box(3, 0.1, 2):move(0, -0.05, 0):paint(stone) }),
        crate:make():move(-0.9, 0, 0.3):named('crate_1'),
        crate:make():turn('y', 20):move(0, 0, -0.4):named('crate_2'),
        ka.part('row', {
            crate:make():move(0.3, 0, 0.1):named('crate_3'),
        }):mirror('x'):turn('y', 33):move(1, 0, 0),
    })
end })";

const NOTHING: &str = "version = 1\n";

const MOVED: &str = "\
[[placed]]
key = 'yard/crate_1'
at = [-0.4, 0, 0.6]
turn = 40

[[placed]]
key = 'yard/row/crate_3'
at = [0.1, 0.2, 0.3]
turn = 15
";

const AWAY: &str = "\
[[placed]]
key = 'yard/crate_1'
at = [-0.7, 0, 0.5]

[[placed]]
key = 'yard/crate_2'
gone = true
";

struct Yard {
    _home: TempDir,
    folder: Folder,
    script: PathBuf,
    gpu: Gpu,
    renderer: Renderer,
}

/// The yard with a text, on the card.
struct Shown {
    made: Made,
    prepared: Prepared,
    scene: Scene,
}

impl Yard {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let script = home.path().join("yard.kasset");
        std::fs::write(&script, YARD).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        Self {
            _home: home,
            folder,
            script,
            gpu,
            renderer,
        }
    }

    /// What a run gives with this text.
    fn show(&self, text: &str) -> Shown {
        std::fs::write(self.script.with_file_name("yard.placed.toml"), text).unwrap();
        let script = Runnable::named(&self.folder, &self.script);
        let script = script.unwrap_or_else(|error| panic!("{error}"));
        let limits = kassets_script::Limits::default();
        let (stop, mut files) = (Stop::default(), Default::default());
        let made = kassets_script::model(&script, &Asked::default(), &limits, &stop, &mut files);
        let made = made.unwrap_or_else(|error| panic!("{error}"));
        let prepared = Prepared::new(&self.folder, &made.reading.model, &Limits::default());
        let scene = self.renderer.upload(&prepared).unwrap();
        Shown {
            made,
            prepared,
            scene,
        }
    }

    fn request(&self, shown: &Shown) -> Request {
        let bounds = shown.prepared.bounds.unwrap();
        Request::new(Camera::named(View::ThreeQuarters, &bounds, 1.25), 200, 160)
    }

    fn picture(&mut self, scene: &Scene, request: &Request) -> Picture {
        self.renderer.picture(scene, request).unwrap()
    }

    /// Draws the next image of a window.
    fn follow(&mut self, scene: &Scene, request: &Request) {
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: crate::offscreen::extent(request.width, request.height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let outline = Outline::default();
        let drawn = self.renderer.follow(scene, request, &outline, &view);
        drawn.unwrap();
    }
}

/// What this text changes in what is shown.
fn puts(shown: &Shown, text: &str) -> Puts {
    let placer = Placer::new(&shown.made.reading.model, shown.made.stands.clone());
    placer.put(&read(text).unwrap().pieces).unwrap()
}

/// The mean of the differences of the channels, and the share of the pixels that differ by more than a step
/// that is seen.
fn difference(one: &Picture, other: &Picture) -> (f64, f64) {
    let pairs = one.rgba.iter().zip(&other.rgba);
    let count = one.rgba.len() as f64;
    let mean = pairs.map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / count;
    let pixels = one.rgba.chunks(4).zip(other.rgba.chunks(4));
    let seen = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24);
    let seen = pixels.filter(|it| seen(*it)).count() as f64;
    (mean, seen / (count / 4.0))
}

/// The path and the box of each piece that is shown.
fn boxes(scene: &Scene, model: &Model) -> Vec<(String, [Vec3; 8], Vec3, bool)> {
    let pieces = scene.pieces_shown().map(|piece| {
        let path = model.part_path(piece.key.part);
        (path, piece.corners, piece.center, piece.mirrored)
    });
    pieces.collect()
}

#[test]
fn a_piece_moved_by_hand_is_drawn_as_the_script_makes_it() {
    let mut yard = Yard::new();
    let mut shown = yard.show(NOTHING);
    let request = yard.request(&shown);
    let at_rest = yard.picture(&shown.scene, &request);
    for text in [MOVED, AWAY] {
        shown.scene.place(&puts(&shown, text));
        let mut made = yard.show(text);
        assert_eq!(
            boxes(&shown.scene, &shown.made.reading.model),
            boxes(&made.scene, &made.made.reading.model)
        );
        // The light of both from the same place, so that only the places of the parts tell them apart.
        let (placed, truth) = (&shown.scene, &mut made.scene);
        (truth.center, truth.radius, truth.ground) = (placed.center, placed.radius, placed.ground);
        let placed = yard.picture(&shown.scene, &request);
        let truth = yard.picture(&made.scene, &request);
        let (mean, seen) = difference(&placed, &truth);
        assert!(mean < 0.3 && seen < 0.005, "{mean} {seen}");
        let (_, moved) = difference(&placed, &at_rest);
        assert!(moved > 0.01, "nothing is seen to move: {moved}");
        made.scene.free();
    }
    shown.scene.free();
}

#[test]
fn a_hand_sends_only_places() {
    let yard = Yard::new();
    let mut shown = yard.show(NOTHING);
    let common = yard.renderer.common.clone();
    let sent = (common.shapes().count, common.sent().count);
    let memory = shown.scene.memory;
    let puts = puts(&shown, MOVED);
    // Two crates, each with its wood, the stone of its lid and its glass.
    for count in 1..4 {
        shown.scene.place(&puts);
        assert_eq!(shown.scene.written(), count * 6 * PLACE_FLOATS * 4);
    }
    assert_eq!((common.shapes().count, common.sent().count), sent);
    assert_eq!(shown.scene.memory, memory);
    shown.scene.free();
}

#[test]
fn a_gesture_that_is_given_up_leaves_the_scene_as_it_was() {
    let mut yard = Yard::new();
    let mut shown = yard.show(NOTHING);
    let request = yard.request(&shown);
    let of = |shown: &Shown| {
        let scene = &shown.scene;
        let boxes = boxes(scene, &shown.made.reading.model);
        (boxes, scene.center, scene.radius, scene.ground)
    };
    let (moved, away) = (puts(&shown, MOVED), puts(&shown, AWAY));
    let at_rest = (of(&shown), yard.picture(&shown.scene, &request));
    shown.scene.place(&moved);
    let placed = (of(&shown), yard.picture(&shown.scene, &request));

    // Another gesture comes over what was moved, with the light of a hand.
    shown.scene.hold(true);
    shown.scene.place(&away);
    yard.follow(&shown.scene, &request);
    assert!(!shown.scene.has_exact_light());
    shown.scene.hold(false);
    shown.scene.place(&moved);
    assert_eq!(of(&shown), placed.0);
    let again = yard.picture(&shown.scene, &request);
    assert!(again == placed.1, "it is not the picture it was");
    assert!(shown.scene.has_exact_light());

    // And before anything was moved.
    shown.scene.place(&away);
    shown.scene.place(&Puts::default());
    assert!(!shown.scene.is_posed());
    assert_eq!(of(&shown), at_rest.0);
    let again = yard.picture(&shown.scene, &request);
    assert!(again == at_rest.1, "it is not the picture it was");
    shown.scene.free();
}
