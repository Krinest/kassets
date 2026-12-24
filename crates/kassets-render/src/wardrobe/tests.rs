//! On lavapipe. No time decides of a result: a file is read once the test lets it be. The delays are
//! only there for a test that fails to end.

use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use kassets_core::Model;
use kassets_core::changes::{Changes, Places, Said, Settings, Target};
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

/// Nine squares that do not touch, and a wardrobe of flat textures named by their colour.
struct Bench {
    renderer: Renderer,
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
        let square = Surface {
            positions: [(-0.4, -0.4), (0.4, -0.4), (0.4, 0.4), (-0.4, 0.4)]
                .map(|(x, y)| Vec3::new(x, y, 0.0))
                .to_vec(),
            normals: vec![Vec3::Z; 4],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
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
        let file = TextureFile::inside(Path::new(&format!("{index}.png"))).unwrap();
        let settings = Settings {
            texture: Worn::new([(Role::Colour, file)].into()).map(Said::To),
            ..Settings::default()
        };
        let mut changes = Changes::default();
        changes.put(Target::Model, settings);
        let looks = self.places.looks(&changes);
        self.wardrobe.dress(&mut self.scene, &self.folder, &looks)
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
