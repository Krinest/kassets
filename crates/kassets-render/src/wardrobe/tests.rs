//! On lavapipe. No time decides of a result: a file is read once the test lets it be. The delays are
//! only there for a test that fails to end.

use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use kassets_core::Model;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Places, Said, Settings, Share, Target, Tint,
};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Mesh, Part, Surface};
use tempfile::TempDir;

use super::*;
use crate::{COLOR_FORMAT, Camera, Driver, Gpu, Picture, Prepared, Renderer, Request, View};

const TOO_LONG: Duration = Duration::from_secs(60);

/// Whether the files may be read.
#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    fn open(&self) {
        *self.is_open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn shut(&self) {
        *self.is_open.lock().unwrap() = false;
    }

    fn pass(&self) {
        let is_open = self.is_open.lock().unwrap();
        let is_shut = |is_open: &mut bool| !*is_open;
        let waited = self.changed.wait_timeout_while(is_open, TOO_LONG, is_shut);
        assert!(!waited.unwrap().1.timed_out(), "it is never let go");
    }
}

/// Nine squares that do not touch, each folded back at its top, and a wardrobe of flat textures named
/// by their colour.
struct Bench {
    renderer: Renderer,
    /// What the scene was made from.
    prepared: Option<Prepared>,
    scene: Scene,
    places: Places,
    request: Request,
    wardrobe: Wardrobe,
    gate: Arc<Gate>,
    /// The files whose reading begins.
    begun: Receiver<String>,
    woken: Receiver<()>,
    folder: Folder,
    _home: TempDir,
}

impl Bench {
    fn new(memory: u64) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let front = [(-0.4, -0.4), (0.4, -0.4), (0.4, 0.4), (-0.4, 0.4)];
        let top = [(-0.4, 0.0), (0.4, 0.0), (0.4, -0.4), (-0.4, -0.4)];
        let front = front.map(|(x, y)| Vec3::new(x, y, 0.0));
        let top = top.map(|(x, z)| Vec3::new(x, 0.4, z));
        let square = Surface {
            positions: [front, top].concat(),
            normals: [[Vec3::Z; 4], [Vec3::Y; 4]].concat(),
            triangles: vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]],
            ..Surface::default()
        };
        let part = |index: usize| {
            let world =
                Mat4::from_translation(Vec3::new((index % 3) as f32, (index / 3) as f32, 0.0));
            Part {
                name: "tile".to_owned(),
                rank: index + 1,
                parent: None,
                local: world,
                world,
                mesh: Some(0),
                volume: None,
            }
        };
        let model = Model {
            parts: (0..9).map(part).collect(),
            meshes: vec![Mesh {
                name: String::new(),
                surfaces: vec![square],
            }],
            ..Model::default()
        };
        let prepared = Prepared::new(&folder, &model, &Limits::default());
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let scene = renderer.upload(&prepared).unwrap();
        let camera = Camera::named(View::Front, &prepared.bounds.unwrap(), 1.0);

        let gate = Arc::new(Gate::default());
        let (begin, begun) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let door = gate.clone();
        let wardrobe = Wardrobe::with_reader(
            &renderer.uploader(),
            Limits::default(),
            memory,
            move || {
                let _ = wake.send(());
            },
            move |file, _| {
                let name = file.path().to_owned();
                let _ = begin.send(name.clone());
                door.pass();
                Ok(flat(&name))
            },
        );
        Self {
            prepared: Some(prepared),
            scene,
            places: Places::of(&model),
            request: Request::new(camera, 96, 96),
            wardrobe: wardrobe.unwrap(),
            gate,
            begun,
            woken,
            folder,
            renderer,
            _home: home,
        }
    }

    /// All the parts wear a texture.
    fn point(&mut self, index: usize) -> Dressed {
        self.point_on(Target::Model, index)
    }

    /// The same for a target alone.
    fn point_on(&mut self, target: Target, index: usize) -> Dressed {
        let file = TextureFile::inside(Path::new(&format!("{index}.png"))).unwrap();
        let settings = Settings {
            texture: Worn::new([(Role::Colour, file)].into()).map(Said::To),
            ..Settings::default()
        };
        let mut changes = Changes::default();
        changes.put(target, settings);
        let looks = self.places.looks(&changes);
        self.wardrobe.dress(&mut self.scene, &self.folder, &looks)
    }

    /// All the parts have these layers.
    fn cover(&mut self, layers: &[(Mask, f32, Settings)]) -> Dressed {
        let layer = |(id, (mask, strength, settings)): (u64, &(Mask, f32, Settings))| Layer {
            id: LayerId::new(id).unwrap(),
            name: "made".into(),
            strength: Share::new(*strength).unwrap(),
            mask: *mask,
            settings: settings.clone(),
        };
        let mut changes = Changes::default();
        let list = (1..).zip(layers).map(layer).collect();
        let layers = Layers {
            list,
            ..Layers::default()
        };
        changes.put_layers(Target::Model, layers);
        let looks = self.places.looks(&changes);
        self.wardrobe.dress(&mut self.scene, &self.folder, &looks)
    }

    fn cover_whole(&mut self, layers: &[(Mask, f32, Settings)]) {
        while self.cover(layers).is_waiting {
            self.woken.recv_timeout(TOO_LONG).expect("it never comes");
        }
    }

    /// The same, as a window does until it is there.
    fn wear(&mut self, index: usize) {
        while self.point(index).is_waiting {
            self.woken.recv_timeout(TOO_LONG).expect("it never comes");
        }
    }

    fn picture(&mut self) -> Picture {
        self.renderer.picture(&self.scene, &self.request).unwrap()
    }

    fn begun(&self) -> Vec<String> {
        self.begun.try_iter().collect()
    }

    fn known(&self) -> usize {
        self.wardrobe.shared.lock().known.len()
    }
}

/// A picture of 64 x 64, of a colour told by its name: 21,844 bytes on the card.
fn flat(name: &str) -> Vec<u8> {
    let index: u8 = name.trim_end_matches(".png").parse().unwrap();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels = [index * 12, 200 - index * 8, 40, 255].repeat(64 * 64);
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

#[test]
fn the_view_does_not_wait_for_a_texture() {
    let mut bench = Bench::new(1 << 20);
    let opened = bench.picture();
    // The two threads are held by the first two files, one after the other.
    for index in 0..2 {
        let dressed = bench.point(index);
        assert!(dressed.is_waiting && dressed.wrong.is_empty());
        let begun = bench.begun.recv_timeout(TOO_LONG).unwrap();
        assert_eq!(begun, format!("{index}.png"));
        assert!(bench.picture() == opened);
    }
    // The pointer goes on: nothing waits for them, and what it left is never read.
    for index in 2..20 {
        assert!(bench.point(index).is_waiting);
    }
    assert!(bench.picture() == opened);
    bench.gate.open();
    bench.wear(19);
    let last = bench.picture();
    assert!(last != opened);
    assert_eq!(bench.begun(), ["19.png"]);
    // The first two were given up half way.
    assert_eq!(bench.known(), 1);

    // What was worn is drawn until the next one is there.
    bench.gate.shut();
    assert!(bench.point(3).is_waiting);
    assert!(bench.picture() == last);
    bench.gate.open();
    bench.wear(3);
    assert!(bench.picture() != last);
}

#[test]
fn what_wears_a_texture_is_drawn_alone() {
    let mut bench = Bench::new(1 << 20);
    bench.gate.open();
    let draws = |bench: &mut Bench| {
        bench.scene.asked.take();
        bench.picture();
        bench.scene.asked.take()[0]
    };
    // The nine of them, for their depth then for their light.
    assert_eq!(draws(&mut bench), 2);
    bench.wear(3);
    // Each alone, with what it wears: the card is asked for them at once, as they wear the same.
    assert_eq!(draws(&mut bench), 2);
    bench.scene.one_by_one.set(true);
    assert_eq!(draws(&mut bench), 18);
    bench.scene.one_by_one.set(false);
    let bare = bench.places.looks(&Changes::default());
    bench.wardrobe.dress(&mut bench.scene, &bench.folder, &bare);
    assert_eq!(draws(&mut bench), 2);
}

#[test]
fn a_piece_that_wears_a_texture_leaves_the_order_as_it_was() {
    let mut bench = Bench::new(1 << 20);
    bench.gate.open();
    let order = bench.scene.order.clone();
    let middle = Target::Object("tile#5".to_owned());
    while bench.point_on(middle.clone(), 3).is_waiting {
        bench.woken.recv_timeout(TOO_LONG).expect("it never comes");
    }
    let worn = (0..9).filter(|at| bench.scene.pieces[*at].worn.is_some());
    assert_eq!(worn.collect::<Vec<_>>(), [4]);
    assert_eq!(bench.scene.order, order);
    // Their depth at once, then the light of those before it, of itself and of those after it.
    bench.scene.asked.take();
    bench.picture();
    assert_eq!(bench.scene.asked.take()[0], 1 + 3);
}

#[test]
fn a_texture_is_on_the_card_once_and_leaves_it() {
    // Room for one that nobody wears.
    let mut bench = Bench::new(30_000);
    bench.gate.open();
    bench.wear(0);
    let first = bench.picture();
    let outfits = bench.scene.pieces.iter().map(|piece| {
        let outfit = piece.worn.as_ref().unwrap();
        Arc::as_ptr(outfit)
    });
    assert_eq!(outfits.collect::<HashSet<_>>().len(), 1);
    assert_eq!((bench.known(), bench.begun().len()), (1, 1));

    bench.wear(1);
    assert_eq!((bench.known(), bench.begun().len()), (2, 1));
    // The one just left comes back at once.
    assert!(!bench.point(0).is_waiting);
    assert!(bench.picture() == first);
    assert_eq!(bench.begun().len(), 0);
    // The oldest leaves.
    bench.wear(1);
    bench.wear(2);
    assert_eq!((bench.known(), bench.begun().len()), (2, 1));
    assert!(!bench.point(1).is_waiting);
    assert!(bench.point(0).is_waiting);
    bench.wear(0);
    assert!(bench.picture() == first);
}

fn tint(color: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    }
}

#[test]
fn the_masks_of_a_model_are_computed_once() {
    let mut bench = Bench::new(1 << 20);
    let opened = bench.picture();
    let blue = (Mask::Everywhere, 0.5, tint([20, 40, 220]));
    let worn = (Mask::Edges, 1.0, tint([250, 240, 230]));
    // What draws the layers is made in the background too.
    assert!(bench.cover(std::slice::from_ref(&blue)).is_waiting);
    assert!(bench.picture() == opened);
    bench.cover_whole(std::slice::from_ref(&blue));
    let below = bench.picture();
    assert!(below != opened);
    assert!(bench.scene.near.is_none());

    // As long as they are looked for, here by this test, the others are drawn and nothing waits.
    let held = Arc::new(Slot::default());
    bench.scene.near = Some(held.clone());
    let both = [blue, worn];
    assert!(bench.cover(&both).is_waiting);
    assert!(bench.picture() == below);
    drop(held);
    // Given up, they are looked for again.
    bench.cover_whole(&both);
    let whole = bench.picture();
    assert!(whole != below);
    let slot = bench.scene.near.clone().unwrap();
    let memory = bench.scene.memory;

    // Then they are there, whatever is asked for.
    assert!(!bench.cover(&both[..1]).is_waiting);
    assert!(bench.picture() == below);
    let dirt = (Mask::Hollows, 0.3, tint([10, 10, 10]));
    assert!(!bench.cover(&[dirt]).is_waiting);
    assert!(!bench.cover(&both).is_waiting);
    assert!(bench.picture() == whole);
    assert!(Arc::ptr_eq(&slot, bench.scene.near.as_ref().unwrap()));
    assert_eq!(bench.scene.memory, memory);
}

#[test]
fn the_masks_of_a_model_under_a_hand_wait_for_it_to_rest() {
    let mut bench = Bench::new(1 << 20);
    let blue = (Mask::Everywhere, 0.5, tint([20, 40, 220]));
    let worn = (Mask::Edges, 1.0, tint([250, 240, 230]));
    bench.cover_whole(std::slice::from_ref(&blue));
    let below = bench.picture();
    let both = [blue, worn];
    assert!(bench.scene.hold(true) && !bench.scene.hold(true));
    // The other layers are there, nothing waits, and nothing is said to be missing.
    let dressed = bench.cover(&both);
    assert!(!dressed.is_waiting && dressed.missing.is_empty());
    assert!(!bench.scene.has_masks());
    assert!(bench.picture() == below);
    assert!(bench.scene.hold(false));
    bench.cover_whole(&both);
    assert!(bench.scene.has_masks() && bench.picture() != below);
    // Those that are there stay under the next hand.
    let whole = bench.picture();
    bench.scene.hold(true);
    assert!(!bench.cover(&both).is_waiting);
    assert!(bench.picture() == whole);
}

#[test]
fn a_scene_does_not_hold_its_model_for_its_masks() {
    let mut bench = Bench::new(1 << 20);
    let blue = (Mask::Everywhere, 0.5, tint([20, 40, 220]));
    let worn = (Mask::Edges, 1.0, tint([250, 240, 230]));
    assert!(bench.scene.geometry.get().is_some());
    drop(bench.prepared.take());
    assert!(bench.scene.geometry.get().is_none());

    // The others are drawn, and nothing waits for what never comes.
    bench.cover_whole(std::slice::from_ref(&blue));
    let below = bench.picture();
    let dressed = bench.cover(&[blue, worn]);
    assert!(!dressed.is_waiting);
    let [missing] = &dressed.missing[..] else {
        panic!("{:?}", dressed.missing);
    };
    assert!(missing.contains("not there any more"), "{missing}");
    assert!(bench.picture() == below);
}

#[test]
fn a_part_without_a_layer_costs_nothing_more() {
    let mut bench = Bench::new(1 << 20);
    bench.gate.open();
    bench.wear(3);
    // Layers that change nothing are none.
    let nothing = [
        (Mask::Edges, 0.0, tint([250, 0, 0])),
        (Mask::Hollows, 1.0, Settings::default()),
    ];
    assert!(!bench.cover(&nothing).is_waiting);
    let common = bench.wardrobe.shared.common.clone();
    assert!(common.kit.get().is_none() && common.by_faces.get().is_none());
    assert!(bench.scene.near.is_none());
    assert!(bench.scene.pieces.iter().all(|it| it.layered.is_none()));
    // Nor do the edges, for a layer that is not there.
    bench.cover_whole(&[(Mask::FromAbove, 1.0, tint([250, 0, 0]))]);
    assert!(common.by_faces.get().is_none() && bench.scene.near.is_none());
}

#[test]
fn a_layer_that_changes_a_little_is_not_made_again() {
    let mut bench = Bench::new(1 << 20);
    bench.gate.open();
    let texture = |index: usize| {
        let file = TextureFile::inside(Path::new(&format!("{index}.png"))).unwrap();
        Settings {
            texture: Worn::new([(Role::Colour, file)].into()).map(Said::To),
            ..Settings::default()
        }
    };
    let layer = |strength, index| [(Mask::Edges, strength, texture(index))];
    bench.cover_whole(&layer(0.4, 3));
    let made = |bench: &Bench| -> HashSet<_> {
        let pieces = bench.scene.pieces.iter();
        let layered = pieces.map(|piece| Arc::as_ptr(piece.layered.as_ref().unwrap()));
        layered.collect()
    };
    let (first, before) = (made(&bench), bench.picture());
    assert_eq!(first.len(), 1);
    for step in 5..9 {
        let dressed = bench.cover(&layer(step as f32 / 10.0, 3));
        assert!(dressed.is_changed && !dressed.is_waiting);
    }
    assert!(!bench.cover(&layer(0.8, 3)).is_changed);
    assert_eq!(made(&bench), first);
    assert!(bench.picture() != before);
    bench.cover(&layer(0.4, 3));
    assert!(bench.picture() == before);

    // Until another texture is there, the layer is as it was.
    bench.gate.shut();
    assert!(bench.cover(&layer(1.0, 5)).is_waiting);
    assert!(bench.picture() == before);
    bench.gate.open();
    bench.cover_whole(&layer(1.0, 5));
    assert!(bench.picture() != before && made(&bench) != first);
}
