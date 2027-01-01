//! On lavapipe: the moments of a movement, drawn without its script, beside the models that its
//! script makes there. What a moment asks of the card is counted, never timed.

use std::io::{self, Write};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use kassets_core::changes::{
    Changes, Given, Layer, LayerId, Layers, Mask, Places, Said, Settings, Share, Target, Tint,
};
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Model};
use kassets_script::motions::{Runs, note};
use kassets_script::{Asked, Made, Stop};
use tempfile::TempDir;

use super::*;
use crate::renderer::{Common, view_projection};
use crate::studio::RAYS;
use crate::{
    COLOR_FORMAT, Camera, Driver, Gpu, Outline, Picture, PieceKey, Prepared, Renderer, Request,
    View, Wardrobe,
};

const TOO_LONG: Duration = Duration::from_secs(60);

/// A gate whose leaf turns, and holds a board, a pane of glass, a knob on each side, placed twice, and
/// a handle in a mirror, whose shape the script mirrors. A post and a stone stay.
const GATE: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a', roughness = 0.6 })
        local steel = ka.material('steel', { tint = '#8a8f94', roughness = 0.3 })
        local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
        local knob = ka.part('knob', { ka.box(0.06, 0.06, 0.06):paint(steel) })
        local handle = ka.part('handle', { ka.box(0.12, 0.03, 0.03):move(0.06, 0, 0):paint(steel) })
        local leaf = ka.part('leaf', {
            ka.part('board', { ka.box(0.9, 2, 0.04):move(0.45, 1, 0):paint(wood) }),
            ka.part('pane', { ka.box(0.4, 0.5, 0.01):move(0.45, 1.5, 0.03):paint(glass) }),
            knob:move(0.8, 1, 0.05):named('front_knob'),
            knob:move(0.8, 1, -0.05):named('back_knob'),
            handle:mirror('x'):move(0.75, 0.9, 0.05):named('mirrored'),
        })
        return ka.part('gate', {
            ka.part('post', { ka.box(0.1, 2.2, 0.1):move(-0.05, 1.1, 0):paint(wood) }),
            ka.part('stone', { ka.box(0.3, 0.3, 0.3):move(1.2, 0.15, 0.5):paint(wood) }),
            leaf:turn('y', -s.open),
        })
    end })";

struct Gate {
    _home: TempDir,
    folder: Folder,
    runnable: Runnable,
    gpu: Gpu,
    renderer: Renderer,
    wardrobe: Wardrobe,
    woken: Receiver<()>,
}

/// A model of the gate on the card, and what it was made from.
struct Shown {
    made: Made,
    prepared: Prepared,
    scene: Scene,
}

impl Gate {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("gate.kasset");
        std::fs::write(&path, GATE).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let runnable = Runnable::named(&folder, &path).unwrap_or_else(|error| panic!("{error}"));
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let uploader = renderer.uploader();
        let wardrobe = Wardrobe::new(&uploader, Limits::default(), 1 << 26, wake).unwrap();
        Self {
            _home: home,
            folder,
            runnable,
            gpu,
            renderer,
            wardrobe,
            woken,
        }
    }

    /// What the window asks of the script: the gate open so wide, or as it is written.
    fn asked(open: Option<f64>) -> Asked {
        let mut asked = Asked::default();
        let open = open.map(Given::Number);
        asked.kept.put("open", open, &["open"]);
        asked
    }

    fn made(&self, open: Option<f64>) -> Made {
        let limits = kassets_script::Limits::default();
        let (stop, mut files) = (Stop::default(), Default::default());
        let asked = Self::asked(open);
        let made = kassets_script::model(&self.runnable, &asked, &limits, &stop, &mut files);
        made.unwrap_or_else(|error| panic!("{error}"))
    }

    /// The places of its movement, from the gate as it is shown.
    fn noted(&self, rest: &Made, open: Option<f64>) -> Arc<Noted> {
        let limits = kassets_script::Limits::default();
        // And not the card beside, which threads do not share.
        let runnable = &self.runnable;
        let run = |asked: &Asked| {
            let mut files = Default::default();
            kassets_script::model(runnable, asked, &limits, &Stop::default(), &mut files)
        };
        let motion = &rest.motions[0];
        let noted = note(
            motion,
            rest,
            &Self::asked(open),
            &Stop::default(),
            &mut Runs::new(1),
            run,
        );
        Arc::new(noted.unwrap_or_else(|error| panic!("{error}")))
    }

    fn show(&self, open: Option<f64>) -> Shown {
        let made = self.made(open);
        let prepared = Prepared::new(&self.folder, &made.reading.model, &Limits::default());
        let scene = self.renderer.upload(&prepared).unwrap();
        Shown {
            made,
            prepared,
            scene,
        }
    }

    /// With worn edges on its board, whose masks are made where its parts are now.
    fn dress(&self, shown: &mut Shown) {
        let model = &shown.made.reading.model;
        let looks = Places::of(model).looks(&worn(model));
        let scene = &mut shown.scene;
        while self.wardrobe.dress(scene, &self.folder, &looks).is_waiting {
            self.woken.recv_timeout(TOO_LONG).expect("it never comes");
        }
    }

    fn request(&self, shown: &Shown) -> Request {
        let bounds = shown.prepared.bounds.unwrap();
        Request::new(Camera::named(View::ThreeQuarters, &bounds, 1.25), 200, 160)
    }

    /// The next image of a window, and whether it is the last one it needs.
    fn image(&mut self, shown: &Shown, request: &Request) -> (Picture, bool) {
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: crate::offscreen::extent(request.width, request.height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let outline = Outline::default();
        let is_last = (self.renderer.follow(&shown.scene, request, &outline, &view)).unwrap();
        let picture = Picture::read(&self.gpu.device, &self.gpu.queue, &texture).unwrap();
        (picture, is_last)
    }
}

/// A layer of a pale colour on the edges of the board.
fn worn(model: &Model) -> Changes {
    let board = model.parts.iter().position(|part| part.name == "board");
    let board = Target::Object(model.part_path(board.expect("a board")));
    let pale = Settings {
        tint: Some(Said::To(Tint([250, 240, 230]))),
        ..Settings::default()
    };
    let layer = Layer {
        id: LayerId::new(1).unwrap(),
        name: "worn".into(),
        strength: Share::new(1.0).unwrap(),
        mask: Mask::Edges,
        settings: pale,
    };
    let mut changes = Changes::default();
    let layers = Layers {
        list: vec![layer],
        ..Layers::default()
    };
    changes.put_layers(board, layers);
    changes
}

/// The pieces of the parts of the leaf, by their places among the pieces.
fn of_leaf(shown: &Shown) -> Vec<usize> {
    let model = &shown.made.reading.model;
    let pieces = shown.scene.pieces.iter().enumerate();
    let is_of_leaf = |piece: &Piece| model.part_path(piece.key.part).starts_with("gate/leaf");
    pieces
        .filter(|(_, piece)| is_of_leaf(piece))
        .map(|(at, _)| at)
        .collect()
}

/// The largest difference of a channel, the mean of them, and the share of the pixels that differ by
/// more than a step that is seen.
fn difference(one: &Picture, other: &Picture) -> (u8, f64, f64) {
    let pairs = || one.rgba.iter().zip(&other.rgba);
    let largest = pairs().map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    let count = one.rgba.len() as f64;
    let mean = pairs().map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / count;
    let pixels = one.rgba.chunks(4).zip(other.rgba.chunks(4));
    let seen = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24);
    let seen = pixels.filter(|it| seen(*it)).count() as f64;
    (largest, mean, seen / (count / 4.0))
}

fn near(one: Vec3, other: Vec3) -> bool {
    one.distance(other) <= 2e-3
}

#[test]
fn a_moment_is_drawn_as_the_script_makes_it() {
    let mut gate = Gate::new();
    // As it is written, and open by a third: the movement goes from the model that is shown.
    for shown_at in [None, Some(30.0)] {
        let mut shown = gate.show(shown_at);
        let noted = gate.noted(&shown.made, shown_at);
        let request = gate.request(&shown);
        for seconds in [0.0, 0.3, 0.5, 0.77, 1.0] {
            shown.scene.pose(&noted, seconds);
            gate.dress(&mut shown);
            let mut made = gate.show(Some(90.0 * f64::from(seconds)));
            // The light of both from the same place, so that only the places of the parts tell
            // them apart.
            let (posed, truth) = (&shown.scene, &mut made.scene);
            (truth.center, truth.radius, truth.ground) = (posed.center, posed.radius, posed.ground);
            gate.dress(&mut made);
            let posed = gate.renderer.picture(&shown.scene, &request).unwrap();
            let truth = gate.renderer.picture(&made.scene, &request).unwrap();
            let (largest, mean, seen) = difference(&posed, &truth);
            let _ = writeln!(
                io::stderr(),
                "open {shown_at:?}, at {seconds} s: {largest} at most, {mean:.3} on the average, \
                 {:.2} % of the pixels seen apart",
                seen * 100.0
            );
            assert!(mean < 0.3 && seen < 0.005, "{mean} {seen}");
            made.scene.free();
        }
        shown.scene.free();
    }
}

#[test]
fn a_moment_sends_only_places() {
    let gate = Gate::new();
    let mut shown = gate.show(None);
    let noted = gate.noted(&shown.made, None);
    let common = gate.renderer.common.clone();
    let sent = |common: &Common| (common.shapes().count, common.sent().count);
    let before = sent(&common);
    let memory = shown.scene.memory;
    // The board, the pane, both knobs and the handle.
    let moving = of_leaf(&shown).len();
    assert_eq!(moving, 5);
    for (count, seconds) in [0.1, 0.4, 0.9].into_iter().enumerate() {
        shown.scene.pose(&noted, seconds);
        assert_eq!(
            shown.scene.written(),
            (count + 1) * moving * PLACE_FLOATS * 4
        );
    }
    // Nothing was laid out nor sent, and nothing more is held on the card.
    assert_eq!(sent(&common), before);
    assert_eq!(shown.scene.memory, memory);
    shown.scene.free();
}

#[test]
fn what_a_part_holds_moves_with_it() {
    let gate = Gate::new();
    let mut shown = gate.show(None);
    let noted = gate.noted(&shown.made, None);
    let rest: Vec<_> = (shown.scene.pieces.iter())
        .map(|piece| (piece.corners, piece.mirrored))
        .collect();
    shown.scene.pose(&noted, 0.5);
    let made = gate.show(Some(45.0));
    let leaf = of_leaf(&shown);
    assert_eq!(made.scene.pieces.len(), shown.scene.pieces.len());
    for (at, (piece, truth)) in shown
        .scene
        .pieces
        .iter()
        .zip(&made.scene.pieces)
        .enumerate()
    {
        let path = shown.made.reading.model.part_path(piece.key.part);
        let mut corners = piece.corners.iter().zip(&truth.corners);
        assert!(corners.all(|(a, b)| near(*a, *b)), "{path}");
        assert!(near(piece.center, truth.center), "{path}");
        assert_eq!(piece.mirrored, truth.mirrored, "{path}");
        // What the leaf does not hold stays where it was.
        if !leaf.contains(&at) {
            assert_eq!((piece.corners, piece.mirrored), rest[at], "{path}");
        }
    }
    shown.scene.free();
    made.scene.free();
}

#[test]
fn a_piece_is_picked_where_it_moved() {
    let gate = Gate::new();
    let mut shown = gate.show(None);
    let noted = gate.noted(&shown.made, None);
    let request = gate.request(&shown);
    let board = of_leaf(&shown)[0];
    let key = shown.scene.pieces[board].key;
    let was = shown.scene.pieces[board].center;
    shown.scene.pose(&noted, 1.0);
    let ask = |at: Vec3| {
        let view = view_projection(&request, &shown.scene, None);
        let seen = view.project_point3(at);
        let at = [
            (seen.x + 1.0) * 0.5 * request.width as f32,
            (1.0 - seen.y) * 0.5 * request.height as f32,
        ];
        let question = gate.renderer.ask(&shown.scene, &request, at).unwrap();
        let start = std::time::Instant::now();
        loop {
            if let Some(answer) = question.answer() {
                return answer.unwrap().piece;
            }
            assert!(start.elapsed() < TOO_LONG, "no answer");
            std::thread::yield_now();
        }
    };
    let now = shown.scene.pieces[board].center;
    assert!(now.distance(was) > 0.3, "it did not move");
    assert_eq!(ask(now), Some(key));
    let there: Option<PieceKey> = ask(was);
    assert_ne!(there, Some(key), "it is picked where it was");
    shown.scene.free();
}

#[test]
fn back_at_rest_the_scene_is_what_it_was() {
    let mut gate = Gate::new();
    let mut shown = gate.show(None);
    let noted = gate.noted(&shown.made, None);
    let request = gate.request(&shown);
    gate.dress(&mut shown);
    let scene = &shown.scene;
    let of = |scene: &Scene| {
        let pieces = scene.pieces.iter();
        let pieces = pieces.map(|piece| (piece.corners, piece.center, piece.mirrored));
        (
            pieces.collect::<Vec<_>>(),
            scene.center,
            scene.radius,
            scene.ground,
        )
    };
    let before = of(scene);
    let memory = scene.memory;
    let exact = gate.renderer.picture(scene, &request).unwrap();
    let common = gate.renderer.common.clone();
    let sent = (common.shapes().count, common.sent().count);

    // Played as the window plays it: held, with fewer directions of light.
    assert!(shown.scene.hold(true));
    let triangles = shown.prepared.triangles_drawn();
    // Not those of the exact light, before.
    shown.scene.lighting.forget_asked();
    for seconds in [0.2, 0.6, 1.0] {
        shown.scene.pose(&noted, seconds);
        gate.dress(&mut shown);
        let (_, is_last) = gate.image(&shown, &request);
        let asked = shown.scene.lighting.forget_asked();
        assert!(is_last && !shown.scene.has_exact_light());
        assert!(
            0 < asked && asked < triangles * RAYS / 2,
            "{asked} triangles"
        );
        assert!(shown.scene.radius >= before.2);
    }
    shown.scene.rest();
    assert!(!shown.scene.is_posed());
    assert!(shown.scene.hold(false));
    gate.dress(&mut shown);
    assert!(shown.scene.has_masks());
    assert_eq!(of(&shown.scene), before);
    assert_eq!(shown.scene.memory, memory);
    assert_eq!((common.shapes().count, common.sent().count), sent);
    let again = gate.renderer.picture(&shown.scene, &request).unwrap();
    assert!(again == exact, "it is not the picture it was");
    shown.scene.free();
}
