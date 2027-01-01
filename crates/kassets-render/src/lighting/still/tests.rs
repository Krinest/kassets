//! On lavapipe: the shadows of a yard while its gate turns. What each image asks for is counted, never
//! timed.

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use kassets_core::by_hand::standing::{Put, Puts};
use kassets_core::changes::{Changes, Look, Places, Said, Settings, Target, TextureFile, Worn};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::motions::{Noted, Track};
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Role};
use kassets_script::motions::{Runs, note};
use kassets_script::{Asked, Made, Stop};
use tempfile::TempDir;

use super::super::tests::{difference, followed};
use super::super::{AROUND, DRAWS_AN_IMAGE, FEWEST, TRIANGLES_AN_IMAGE, few, kept, memory};
use super::*;
use crate::{
    COLOR_FORMAT, Camera, Driver, Gpu, Picture, Prepared, Renderer, Request, View, Wardrobe,
};

const TOO_LONG: Duration = Duration::from_secs(60);

/// Forty crates that stay, and one that a gate carries. A barrier moves by itself. A pane of glass and a
/// screen with holes stay. The ground and the mast reach further than all that moves.
const YARD: &str = "return ka.model({ version = 1,
    settings = {
        ka.angle('open', 0, { min = 0, max = 90 }),
        ka.angle('lift', 0, { min = 0, max = 90 }),
    },
    motions = {
        ka.motion('open', 'open', 0, 90, { seconds = 1 }),
        ka.motion('lift', 'lift', 0, 90, { seconds = 1 }),
    },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a', roughness = 0.6 })
        local steel = ka.material('steel', { tint = '#8a8f94', roughness = 0.3 })
        local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
        local net = ka.material('net', { texture = { color = './net.png' }, cutout = 0.5 })
        local crate = ka.part('crate', { ka.box(0.3, 0.3, 0.3):paint(wood) })
        local leaf = ka.part('leaf', { ka.box(1, 1.6, 0.06):move(0.5, 0.8, 0):paint(wood) })
        local bar = ka.part('bar', { ka.box(1.2, 0.08, 0.08):move(0.6, 0, 0):paint(steel) })
        local things = {
            ka.part('ground', { ka.box(6, 0.1, 6):move(0, -0.05, 0):paint(steel) }),
            ka.part('mast', { ka.box(0.1, 3, 0.1):move(-2.5, 1.5, -2.5):paint(steel) }),
            ka.part('pane', { ka.box(0.8, 0.8, 0.02):move(1.8, 0.4, 0.4):paint(glass) }),
            ka.part('screen', { ka.box(1.2, 1.2, 0.02):move(-1, 0.6, 0.8):paint(net) }),
            ka.part('gate', { leaf, crate:move(0.5, 1, 0.2):named('load') }):turn('y', -s.open),
            ka.part('barrier', { bar }):turn('z', s.lift):move(-2, 0.6, 1.5),
        }
        for i = 1, 40 do
            local x, z = -2.4 + (i % 10) * 0.5, -2.2 + (i // 10) * 0.4
            table.insert(things, crate:move(x, 0.15, z):named('crate_' .. i))
        end
        return ka.part('yard', things)
    end })";

/// The triangles of a box.
const BOX: usize = 12;
/// Those that the gate moves, and those of the barrier.
const GATE: usize = 2 * BOX;
const BARRIER: usize = BOX;

/// What changes the looks of a scene of the yard.
struct Looking {
    folder: Folder,
    made: Made,
    wardrobe: Wardrobe,
    woken: Receiver<()>,
}

struct Yard {
    _home: TempDir,
    _gpu: Gpu,
    renderer: Renderer,
    looking: Looking,
    prepared: Prepared,
    /// The gate that opens, then the barrier that is lifted.
    motions: [Arc<Noted>; 2],
    scene: Scene,
    request: Request,
    /// The triangles of the yard, and those an image may ask for.
    triangles: usize,
    most: usize,
}

impl Yard {
    /// `most` gives what an image may ask for from the triangles of the yard. The scene is in its exact
    /// light, under a hand.
    fn new(most: impl Fn(usize) -> usize) -> Self {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("yard.kasset");
        std::fs::write(&path, YARD).unwrap();
        std::fs::write(home.path().join("net.png"), picture(true)).unwrap();
        std::fs::write(home.path().join("plain.png"), picture(false)).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let runnable = Runnable::named(&folder, &path).unwrap_or_else(|error| panic!("{error}"));
        let limits = kassets_script::Limits::default();
        let run = |asked: &Asked| {
            let mut files = Default::default();
            kassets_script::model(&runnable, asked, &limits, &Stop::default(), &mut files)
        };
        let asked = Asked::default();
        let made = run(&asked).unwrap_or_else(|error| panic!("{error}"));
        let mut runs = Runs::new(1);
        let motions = [0, 1].map(|at| {
            let noted = note(
                &made.motions[at],
                &made,
                &asked,
                &Stop::default(),
                &mut runs,
                run,
            );
            Arc::new(noted.unwrap_or_else(|error| panic!("{error}")))
        });
        let prepared = Prepared::new(&folder, &made.reading.model, &Limits::default());
        let triangles = prepared.triangles_drawn();
        let most = most(triangles);

        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let common = Arc::get_mut(&mut renderer.common).unwrap();
        common.triangles_an_image = most;
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let uploader = renderer.uploader();
        let wardrobe = Wardrobe::new(&uploader, Limits::default(), 1 << 26, wake).unwrap();
        let scene = renderer.upload(&prepared).unwrap();
        let camera = Camera::named(View::ThreeQuarters, &prepared.bounds.unwrap(), 1.25);
        let mut yard = Self {
            _home: home,
            _gpu: gpu,
            renderer,
            looking: Looking {
                folder,
                made,
                wardrobe,
                woken,
            },
            prepared,
            motions,
            scene,
            request: Request::new(camera, 200, 160),
            triangles,
            most,
        };
        yard.scene = yard.fresh();
        yard.scene.hold(true);
        yard
    }

    /// Another scene of the yard, at rest and in its exact light.
    fn fresh(&mut self) -> Scene {
        let scene = self.renderer.upload(&self.prepared).unwrap();
        self.renderer.picture(&scene, &self.request).unwrap();
        scene.lighting.asked.take();
        scene
    }

    /// The gate is open so far, from 0 to 1.
    fn open(&mut self, share: f32) {
        self.scene.pose(&self.motions[0], share);
    }

    /// The crate of this name so far from its place, as a hand puts it.
    fn puts(&self, name: &str, by: Vec3) -> Puts {
        let parts = &self.looking.made.reading.model.parts;
        let part = parts.iter().position(|part| part.name == name).unwrap();
        // The yard that holds it is at the origin.
        let place = Mat4::from_translation(by) * parts[part].world;
        let put = Put {
            part,
            local: place,
            world: place,
        };
        Puts {
            moved: vec![put],
            gone: Vec::new(),
        }
    }

    /// A movement of a second that takes the crate of this name so far from its place.
    fn slides(&self, name: &str, by: Vec3) -> Arc<Noted> {
        let parts = &self.looking.made.reading.model.parts;
        let part = parts.iter().position(|part| part.name == name).unwrap();
        let (scale, turn, from) = self.scene.tree.locals[part].to_scale_rotation_translation();
        Arc::new(Noted {
            times: vec![0.0, 1.0],
            values: vec![0.0, 1.0],
            tracks: vec![Track {
                part,
                translations: vec![from, from + by],
                rotations: vec![turn, turn],
                scales: vec![scale],
            }],
            stays: Vec::new(),
        })
    }

    /// The ball that each map of what comes from around was drawn from.
    fn balls(&self) -> [[f32; 4]; AROUND] {
        *self.scene.lighting.around.borrow()
    }

    /// The first of the maps of the light that is seen: it is another one each time a light is shown.
    fn shown_from(&self) -> usize {
        let state = self.scene.lighting.state.borrow();
        state.shown.as_ref().unwrap().maps.start
    }

    /// The next image of a window, and the triangles its light took.
    fn image(&mut self) -> (Picture, usize) {
        let (picture, _) = followed(&mut self.renderer, &self.scene, &self.request);
        let asked = self.scene.lighting.asked.take();
        assert!(asked <= self.most, "{asked} triangles in an image");
        (picture, asked)
    }

    /// Whether the shadows that are seen are of the places and of the light of now.
    fn is_lit(&self) -> bool {
        let state = self.scene.lighting.state.borrow();
        let shown = state.shown.as_ref().unwrap();
        !state.is_old && shown.light == self.request.light
    }

    /// Draws images until the shadows are those of now: the last one, how many there were, and the
    /// triangles that the light took in all.
    fn settled(&mut self) -> (Picture, usize, usize) {
        let mut all = 0;
        for count in 1..50 {
            let (picture, asked) = self.image();
            all += asked;
            if self.is_lit() {
                return (picture, count, all);
            }
        }
        panic!("the shadow never comes");
    }

    /// The picture of a scene, the whole of which is drawn for each of the few directions, as it was
    /// before anything was kept.
    fn truth(&mut self, scene: &mut Scene) -> Picture {
        scene.hold(true);
        let main = Main {
            light: self.request.light,
            maps: RAYS..RAYS + scene.lighting.few,
            step: 1,
        };
        let common = self.renderer.common.clone();
        assert!(scene.light_with(&common, main, &mut |_| true));
        scene.lighting.asked.take();
        let (picture, is_last) = followed(&mut self.renderer, scene, &self.request);
        assert!(is_last && scene.lighting.asked.take() == 0);
        picture
    }
}

impl Looking {
    /// Hides the part of this name, and shows the others.
    fn hide(&self, scene: &mut Scene, name: &str) {
        let parts = &self.made.reading.model.parts;
        scene.wear_each(|piece| Look {
            hidden: parts[piece.part].name == name,
            ..Look::default()
        });
    }

    /// Puts a picture without holes on a part.
    fn cover(&self, scene: &mut Scene, name: &str) {
        let file = TextureFile::inside(Path::new("plain.png")).unwrap();
        let settings = Settings {
            texture: Worn::new([(Role::Colour, file)].into()).map(Said::To),
            ..Settings::default()
        };
        let mut changes = Changes::default();
        changes.put(Target::Object(format!("yard/{name}")), settings);
        let looks = Places::of(&self.made.reading.model).looks(&changes);
        while self.wardrobe.dress(scene, &self.folder, &looks).is_waiting {
            self.woken.recv_timeout(TOO_LONG).expect("it never comes");
        }
        let parts = &self.made.reading.model.parts;
        let mut pieces = scene.pieces.iter();
        let piece = pieces.find(|piece| parts[piece.key.part].name == name);
        assert!(piece.unwrap().worn.is_some(), "{name} wears nothing");
    }
}

/// As in the yard of the audit: a shadow of all of it takes four images.
fn four_images(triangles: usize) -> usize {
    triangles * FEWEST / 4
}

/// A picture of 8 x 8, whose alpha is a checker when it has holes.
fn picture(has_holes: bool) -> Vec<u8> {
    let is_hole = |at: usize| has_holes && (at % 8 + at / 8) % 2 == 1;
    let rgba = (0..64).flat_map(|at| [200, 160, 90, if is_hole(at) { 0 } else { 255 }]);
    let rgba: Vec<u8> = rgba.collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 8, 8);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgba).unwrap();
    writer.finish().unwrap();
    bytes
}

#[test]
fn the_shadow_of_a_gate_is_the_one_of_its_place() {
    let mut yard = Yard::new(four_images);
    yard.open(0.1);
    // No later than a shadow of all of it came.
    let (_, images, _) = yard.settled();
    assert!(images <= 4, "{images} images");
    for share in [0.2, 0.45, 0.7, 0.95, 0.3] {
        yard.open(share);
        // In this very image, and to the bit.
        let (seen, _) = yard.image();
        assert!(yard.is_lit(), "the shadow comes later");
        let mut there = yard.fresh();
        there.pose(&yard.motions[0], share);
        assert!(seen == yard.truth(&mut there), "at {share}");
    }
    // It is seen in the picture: with the shadow of another place, it is not the same.
    let (seen, _) = yard.image();
    let mut late = yard.fresh();
    late.pose(&yard.motions[0], 0.9);
    yard.truth(&mut late);
    late.pose(&yard.motions[0], 0.3);
    late.lighting.state.borrow_mut().is_old = false;
    let (late, _) = followed(&mut yard.renderer, &late, &yard.request);
    assert!(seen != late);
}

#[test]
fn what_does_not_move_is_drawn_once_for_a_movement() {
    let mut yard = Yard::new(four_images);
    let (mut all, mut shadows) = (0, 0);
    for at in 1..=12 {
        yard.open(at as f32 / 12.0);
        all += yard.image().1;
        shadows += usize::from(yard.is_lit());
    }
    // From the fourth image on, each has its own.
    assert_eq!(shadows, 9);
    let still = yard.triangles - GATE;
    assert_eq!(all, (still + shadows * GATE) * FEWEST);

    // The same movement again finds it there.
    yard.scene.rest();
    yard.settled();
    yard.open(0.5);
    assert_eq!(yard.image().1, GATE * FEWEST);
    assert!(yard.is_lit());

    // Another model has its own.
    yard.scene = yard.fresh();
    yard.scene.hold(true);
    yard.open(0.5);
    assert_eq!(yard.settled().2, yard.triangles * FEWEST);
}

#[test]
fn the_exact_light_after_a_movement_is_the_one_of_today() {
    let mut yard = Yard::new(four_images);
    for is_back in [false, true] {
        yard.scene.hold(true);
        for share in [0.1, 0.2, 0.3, 0.4, 0.5, 0.6] {
            yard.open(share);
            yard.image();
        }
        assert!(yard.is_lit() && !yard.scene.has_exact_light());
        // The picture of `ka render`, whose scene has kept nothing.
        let mut there = yard.renderer.upload(&yard.prepared).unwrap();
        if is_back {
            yard.scene.rest();
        } else {
            there.pose(&yard.motions[0], 0.6);
        }
        let exact = yard.renderer.picture(&there, &yard.request).unwrap();
        yard.scene.hold(false);
        let mut images = 0;
        while !yard.scene.has_exact_light() {
            yard.image();
            images += 1;
            assert!(images < 200, "the light is never there");
        }
        let (rest, asked) = yard.image();
        assert!(asked == 0 && rest == exact, "back at rest: {is_back}");
    }
}

#[test]
fn a_light_that_turns_lets_go_of_what_was_kept() {
    let mut yard = Yard::new(four_images);
    yard.open(0.5);
    yard.settled();
    yard.request.light.yaw += 40.0;
    let (seen, _, asked) = yard.settled();
    assert_eq!(asked, yard.triangles * FEWEST);
    let mut there = yard.fresh();
    there.pose(&yard.motions[0], 0.5);
    assert!(seen == yard.truth(&mut there), "it is another light");

    // It turns at each image, and nothing is left of an image once what does not move is drawn: the shadows
    // come late, as they did, and do not wait for the light to stop.
    let mut yard = Yard::new(|triangles| (triangles - GATE) * FEWEST / 4);
    let light = |yard: &Yard| {
        let state = yard.scene.lighting.state.borrow();
        state.shown.as_ref().unwrap().light
    };
    let mut moves = 0;
    for at in 1..=20 {
        let before = light(&yard);
        yard.request.light.yaw += 3.0;
        yard.open(at as f32 / 20.0);
        yard.image();
        moves += usize::from(light(&yard) != before);
    }
    assert!(moves >= 3, "the light moved {moves} times");
}

#[test]
fn a_piece_that_is_hidden_or_shown_lets_go_of_what_was_kept() {
    let mut yard = Yard::new(four_images);
    yard.open(0.5);
    yard.settled();
    let (all, gate) = (yard.triangles * FEWEST, GATE * FEWEST);
    let one = BOX * FEWEST;
    // The last one moves: what does not is as it was once the crate is shown again.
    for (hidden, expected) in [("crate_3", all - one), ("", all), ("load", gate - one)] {
        yard.looking.hide(&mut yard.scene, hidden);
        let (seen, _, asked) = yard.settled();
        assert_eq!(asked, expected, "{hidden:?} is hidden");
        let mut there = yard.fresh();
        yard.looking.hide(&mut there, hidden);
        there.pose(&yard.motions[0], 0.5);
        assert!(seen == yard.truth(&mut there), "{hidden:?} is hidden");
    }
}

#[test]
fn other_pieces_that_move_let_go_of_what_was_kept() {
    let mut yard = Yard::new(four_images);
    yard.open(0.5);
    yard.settled();
    yard.scene.pose(&yard.motions[1], 0.5);
    let (seen, _, asked) = yard.settled();
    assert_eq!(asked, yard.triangles * FEWEST);
    let mut there = yard.fresh();
    there.pose(&yard.motions[1], 0.5);
    assert!(seen == yard.truth(&mut there));
    yard.scene.pose(&yard.motions[1], 0.8);
    assert_eq!(yard.image().1, BARRIER * FEWEST);
}

#[test]
fn what_a_hand_drags_has_the_shadow_of_its_place() {
    let mut yard = Yard::new(four_images);
    let puts = yard.puts("crate_3", Vec3::new(0.1, 0.4, 0.0));
    yard.scene.place(&puts);
    let (_, images, _) = yard.settled();
    assert!(images <= 4, "{images} images");
    for step in 2..6 {
        let puts = yard.puts("crate_3", Vec3::new(0.1 * step as f32, 0.4, 0.2));
        yard.scene.place(&puts);
        // What stays is there: in this very image, and to the bit.
        let (seen, asked) = yard.image();
        assert!(yard.is_lit(), "the shadow comes later");
        assert_eq!(asked, BOX * FEWEST);
        let mut there = yard.fresh();
        there.place(&puts);
        assert!(seen == yard.truth(&mut there), "at {step}");
    }

    // One that is taken away is of what stays: all of it is drawn again, without it.
    let mut puts = yard.puts("crate_3", Vec3::new(0.5, 0.4, 0.2));
    let parts = &yard.looking.made.reading.model.parts;
    puts.gone = vec![parts.iter().position(|it| it.name == "crate_9").unwrap()];
    yard.scene.place(&puts);
    let (seen, _, asked) = yard.settled();
    assert_eq!(asked, (yard.triangles - BOX) * FEWEST);
    let mut there = yard.fresh();
    there.place(&puts);
    assert!(seen == yard.truth(&mut there));

    // Let go of, it has the exact light of its place.
    let mut there = yard.renderer.upload(&yard.prepared).unwrap();
    there.place(&puts);
    let exact = yard.renderer.picture(&there, &yard.request).unwrap();
    yard.scene.hold(false);
    let mut images = 0;
    while !yard.scene.has_exact_light() {
        yard.image();
        images += 1;
        assert!(images < 200, "the light is never there");
    }
    assert!(yard.image().0 == exact);
}

#[test]
fn the_shadow_follows_what_a_hand_takes_out_of_the_model() {
    let mut yard = Yard::new(four_images);
    // The ball around the model is another one at each image.
    let at = |step: usize| Vec3::new(3.0 + 0.2 * step as f32, 0.0, 0.0);
    let mut moves = 0;
    for step in 1..=20 {
        let before = yard.shown_from();
        let puts = yard.puts("crate_9", at(step));
        yard.scene.place(&puts);
        yard.image();
        moves += usize::from(yard.shown_from() != before);
    }
    assert!(moves >= 3, "the shadow moved {moves} times");
    // The hand stays there: the shadow is that of the place, and not of one on the way.
    let (seen, ..) = yard.settled();
    let mut there = yard.fresh();
    there.place(&yard.puts("crate_9", at(20)));
    assert!(seen == yard.truth(&mut there));
}

#[test]
fn a_look_that_changes_the_holes_lets_go_of_what_was_kept() {
    let mut yard = Yard::new(four_images);
    yard.open(0.3);
    yard.settled();
    // What is solid hides as much light, whatever it wears.
    yard.looking.cover(&mut yard.scene, "crate_3");
    yard.open(0.4);
    assert_eq!(yard.image().1, GATE * FEWEST);
    yard.looking.cover(&mut yard.scene, "screen");
    yard.open(0.6);
    let (seen, _, asked) = yard.settled();
    assert_eq!(asked, yard.triangles * FEWEST);
    let mut there = yard.fresh();
    yard.looking.cover(&mut there, "screen");
    there.pose(&yard.motions[0], 0.6);
    assert!(seen == yard.truth(&mut there), "it has the holes of before");
}

#[test]
fn a_model_whose_maps_fit_in_an_image_keeps_nothing() {
    let mut yard = Yard::new(|triangles| triangles * FEWEST);
    assert_eq!([yard.scene.lighting.few, yard.scene.lighting.kept], [8, 0]);
    yard.open(0.5);
    let (seen, asked) = yard.image();
    assert!(yard.is_lit() && yard.scene.lighting.state.borrow().still.is_none());
    assert_eq!(asked, yard.triangles * FEWEST);
    let mut there = yard.fresh();
    there.pose(&yard.motions[0], 0.5);
    assert!(seen == yard.truth(&mut there));
}

#[test]
fn what_is_kept_is_counted_on_the_card() {
    let kept_of = |triangles, draws| {
        let few = few(triangles, draws, TRIANGLES_AN_IMAGE);
        kept(few, triangles, draws, TRIANGLES_AN_IMAGE)
    };
    assert_eq!(kept_of(10_000, 10), 0);
    assert_eq!(kept_of(TRIANGLES_AN_IMAGE / FEWEST, 1), 0);
    assert_eq!(kept_of(TRIANGLES_AN_IMAGE / FEWEST + 1, 1), FEWEST);
    assert_eq!(kept_of(1_000, DRAWS_AN_IMAGE / FEWEST + 1), FEWEST);
    // Eight maps of 512 x 512, of two bytes a pixel.
    assert_eq!(memory(512, 768, 8, 8) - memory(512, 768, 8, 0), 4 << 20);
}

/// Moves the yard, which has to change the ball around it, and checks that what comes from around is seen
/// where it was drawn. Gives a scene that shows the same, whose maps are all of the ball of now, and the
/// most that a picture may differ from its own.
fn stays_in_its_place(yard: &mut Yard, moves: impl Fn(&mut Scene)) -> (Scene, f64) {
    let at_rest = yard.scene.half_map();
    moves(&mut yard.scene);
    let now = yard.scene.half_map();
    assert!(now[3] > at_rest[3] * 1.2, "the ball is the same");
    let (seen, ..) = yard.settled();
    assert!(yard.balls().iter().all(|ball| *ball == at_rest));

    // What comes from around is of the yard at rest there too.
    let mut there = yard.renderer.upload(&yard.prepared).unwrap();
    (there.center, there.radius) = (yard.scene.center, yard.scene.radius);
    yard.renderer.picture(&there, &yard.request).unwrap();
    moves(&mut there);
    let truth = yard.truth(&mut there);
    // As it was when all the maps were read with one ball.
    let mut shifted = yard.fresh();
    moves(&mut shifted);
    shifted.lighting.around.borrow_mut().fill(now);
    let shifted = yard.truth(&mut shifted);

    // The pixels of the two sets of maps are not the same.
    let most = difference(&shifted, &truth).1 / 4.0;
    let (_, mean, _) = difference(&seen, &truth);
    assert!(mean < most, "{mean} on the average, and {most} at most");
    (there, most)
}

#[test]
fn the_light_from_around_stays_in_its_place_while_a_part_moves() {
    let mut yard = Yard::new(four_images);
    let noted = yard.slides("crate_9", Vec3::new(7.0, 0.0, 0.0));
    stays_in_its_place(&mut yard, |scene| scene.pose(&noted, 0.25));
}

#[test]
fn the_light_from_around_stays_in_its_place_under_a_hand() {
    let mut yard = Yard::new(four_images);
    let puts = yard.puts("crate_9", Vec3::new(7.0, 0.0, 0.0));
    let (mut there, most) = stays_in_its_place(&mut yard, |scene| scene.place(&puts));

    // The hand lets go: the maps come back one after the other, from the ball of now, beside those of before.
    let at_rest = yard.balls()[0];
    let now = yard.scene.half_map();
    yard.scene.hold(false);
    there.hold(false);
    for _ in 0..30 {
        yard.image();
        followed(&mut yard.renderer, &there, &yard.request);
    }
    let (seen, _) = yard.image();
    let (truth, _) = followed(&mut yard.renderer, &there, &yard.request);
    let balls = yard.balls();
    assert!(balls.contains(&now) && balls.contains(&at_rest));
    let (_, mean, _) = difference(&seen, &truth);
    assert!(mean < most, "{mean} on the average, and {most} at most");

    // It takes the crate again before they are all there: they stay as they are.
    yard.scene.hold(true);
    let puts = yard.puts("crate_9", Vec3::new(9.0, 0.0, 0.0));
    yard.scene.place(&puts);
    yard.settled();
    assert!(yard.scene.half_map() != now && yard.balls() == balls);
}

#[test]
fn a_model_at_rest_is_drawn_as_before() {
    let mut yard = Yard::new(four_images);
    let exact = yard.renderer.picture(&yard.scene, &yard.request).unwrap();
    let at_rest = yard.scene.half_map();
    let is_of_one_ball = |yard: &Yard| yard.balls().iter().all(|ball| *ball == at_rest);
    assert!(is_of_one_ball(&yard));
    let puts = yard.puts("crate_9", Vec3::new(7.0, 0.0, 0.0));
    yard.scene.place(&puts);
    yard.settled();
    // Its exact light begins there, and is not ended.
    yard.scene.hold(false);
    yard.image();
    assert!(!is_of_one_ball(&yard));
    yard.scene.rest();
    let mut images = 0;
    while !yard.scene.has_exact_light() {
        yard.image();
        images += 1;
        assert!(images < 200, "the light is never there");
    }
    assert!(is_of_one_ball(&yard));
    assert!(yard.image().0 == exact, "it is not the picture it was");
}
