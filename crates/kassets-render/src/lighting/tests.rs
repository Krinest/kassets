//! On lavapipe. What an image asks for is counted, never timed.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use kassets_core::changes::Look;
use kassets_core::glam::Quat;
use kassets_core::model::Bounds;
use kassets_core::motions::{Noted, Track};
use kassets_core::{Folder, Limits, read_model};

use wgpu::naga;

use super::*;
use crate::{
    Beside, COLOR_FORMAT, Camera, Driver, Error, Gpu, Outline, Picture, Prepared, Progress,
    Renderer, Request, Uploader, View,
};

/// One of the ways an [`Uploader`] sends a model.
type Way = fn(&Uploader, &Prepared, Light, &dyn Fn() -> bool) -> Option<Result<Scene, Error>>;

/// A renderer, and the chair as it has it.
struct Studio {
    _gpu: Gpu,
    renderer: Renderer,
    prepared: Prepared,
    scene: Scene,
    request: Request,
    bounds: Bounds,
    /// The triangles of the chair, and those an image may ask for.
    triangles: usize,
    most: usize,
}

impl Studio {
    /// `most` gives what an image may ask for from the triangles of the chair, which is large or
    /// small by that alone.
    fn new(most: impl Fn(usize) -> usize) -> Self {
        Self::shaded(most, Shadows::EXACT)
    }

    fn shaded(most: impl Fn(usize) -> usize, shadows: Shadows) -> Self {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
        let limits = Limits::default();
        let opened = Folder::open(&folder).unwrap();
        let read = read_model(&opened, &folder.join("chair_simple.glb"), &limits).unwrap();
        let prepared = Prepared::new(&opened, &read.model, &limits);
        let triangles = prepared.triangles_drawn();
        let most = most(triangles);

        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let mut renderer =
            Renderer::shaded(&gpu.device, &gpu.queue, COLOR_FORMAT, shadows).unwrap();
        let common = Arc::get_mut(&mut renderer.common).unwrap();
        common.triangles_an_image = most;
        let scene = renderer.upload(&prepared).unwrap();
        let bounds = prepared.bounds.unwrap();
        let camera = Camera::named(View::ThreeQuarters, &bounds, 1.25);
        let mut studio = Self {
            _gpu: gpu,
            renderer,
            prepared,
            scene,
            request: Request::new(camera, 200, 160),
            bounds,
            triangles,
            most,
        };
        // A window has it from an `Uploader`, with its light.
        studio.exact();
        studio.scene.lighting.asked.take();
        studio
    }

    /// The picture of `ka render`.
    fn exact(&mut self) -> Picture {
        self.renderer.picture(&self.scene, &self.request).unwrap()
    }

    /// Takes the model as an `Uploader` sends it, and gives the triangles its light took.
    fn send(&mut self, way: Way) -> usize {
        let sent = way(
            &self.renderer.uploader(),
            &self.prepared,
            self.request.light,
            &|| true,
        );
        self.scene = sent.expect("it is wanted").unwrap();
        self.scene.lighting.asked.take()
    }

    /// The next image of a window, whether it is the last one it needs, and the triangles its light
    /// took.
    fn image(&mut self) -> (Picture, bool, usize) {
        let (picture, is_last) = followed(&mut self.renderer, &self.scene, &self.request);
        (picture, is_last, self.scene.lighting.asked.take())
    }

    /// The same when the window has this very picture: only its light goes on.
    fn go_on(&mut self) -> (Progress, usize) {
        let progress = self.renderer.go_on(&self.scene, &self.request, None);
        (progress, self.scene.lighting.asked.take())
    }

    /// Draws images until nothing is left to do. The last one, and how many there were.
    fn rest(&mut self) -> (Picture, usize) {
        for count in 1..100 {
            let (picture, is_last, asked) = self.image();
            assert!(asked <= self.most, "{asked} triangles");
            if is_last {
                return (picture, count);
            }
        }
        panic!("the light is never there");
    }

    /// A movement of a second that takes the whole model aside, by so many times its radius, and turns it.
    fn movement(&self, aside: f32, degrees: f32) -> Arc<Noted> {
        let tree = &self.scene.tree;
        let turned = Quat::from_rotation_y(degrees.to_radians());
        let roots = (0..tree.parents.len()).filter(|part| tree.parents[*part].is_none());
        let tracks = roots.map(|part| {
            let (scale, turn, from) = tree.locals[part].to_scale_rotation_translation();
            Track {
                part,
                translations: vec![from, from + Vec3::X * aside * self.scene.radius],
                rotations: vec![turn, turned * turn],
                scales: vec![scale],
            }
        });
        Arc::new(Noted {
            times: vec![0.0, 1.0],
            values: vec![0.0, 1.0],
            tracks: tracks.collect(),
            stays: Vec::new(),
        })
    }

    fn shown(&self) -> Main {
        self.scene.lighting.state.borrow().shown.clone().unwrap()
    }
}

/// An image of a window, and whether it is the last one it needs.
pub(super) fn followed(
    renderer: &mut Renderer,
    scene: &Scene,
    request: &Request,
) -> (Picture, bool) {
    let common = renderer.common.clone();
    let texture = common.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(request.width, request.height),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    let is_last = renderer.follow(scene, request, &Outline::default(), &view);
    let picture = Picture::read(&common.device, &common.queue, &texture).unwrap();
    (picture, is_last.unwrap())
}

/// The largest difference of a channel, the mean of them, and how much lighter the second one is.
pub(super) fn difference(one: &Picture, other: &Picture) -> (u8, f64, f64) {
    let pairs = || one.rgba.iter().zip(&other.rgba);
    let largest = pairs().map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    let count = one.rgba.len() as f64;
    let mean = pairs().map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / count;
    let lighter = pairs().map(|(a, b)| f64::from(*b) - f64::from(*a));
    (largest, mean, lighter.sum::<f64>() / count)
}

#[test]
fn the_shader_reads_the_lights_as_they_are_written() {
    let module = naga::front::wgsl::parse_str(include_str!("../shaders/lights.wgsl")).unwrap();
    let mut types = module.types.iter().map(|(_, own)| own);
    let lights = types.find(|own| own.name.as_deref() == Some("Lights"));
    let naga::TypeInner::Struct { members, span } = &lights.unwrap().inner else {
        panic!("it is no struct");
    };
    let place = |name: &str| {
        let member = members.iter().find(|it| it.name.as_deref() == Some(name));
        member.unwrap().offset as usize
    };
    assert_eq!(place("center"), offset_of!(LightsValues, center));
    assert_eq!(place("ground"), offset_of!(LightsValues, ground));
    assert_eq!(place("lift"), offset_of!(LightsValues, lift));
    assert_eq!(place("main_rays"), offset_of!(LightsValues, main_rays));
    assert_eq!(place("rays"), offset_of!(LightsValues, rays));
    assert_eq!(place("around"), offset_of!(LightsValues, around));
    assert_eq!(*span as usize, size_of::<LightsValues>());
}

#[test]
fn the_light_of_a_large_model_follows_the_hand() {
    // Sixteen directions fit in an image. Of the other model not even three do, and one of them is
    // cut in two.
    for (twice, directions, late) in [(40, 16, 0), (5, 8, 6)] {
        let mut studio = Studio::new(|triangles| triangles * twice / 2);
        let mut lights = vec![studio.request.light];
        let mut moves = 0;
        for _ in 0..10 {
            studio.request.light.yaw += 5.0;
            lights.push(studio.request.light);
            let before = studio.shown();
            let (_, is_last, asked) = studio.image();
            assert!((1..=studio.most).contains(&asked), "{asked} triangles");
            assert!(!is_last);
            let shown = studio.shown();
            moves += usize::from(shown != before);
            assert!(late > 0 || shown.maps.len() == directions);
            let behind = lights.iter().rev().position(|light| *light == shown.light);
            assert!(behind.is_some_and(|behind| behind <= late), "{behind:?}");
        }
        assert!(moves >= 2, "the light moved {moves} times");
        assert_eq!(studio.shown().maps.len(), directions);
    }
}

#[test]
fn the_light_at_rest_is_the_exact_one() {
    for (twice, directions) in [(5, 8), (40, 16)] {
        let mut studio = Studio::new(|triangles| triangles * twice / 2);
        studio.request.light.yaw += 40.0;
        let exact = studio.exact();
        // From elsewhere, so that all of it is drawn again.
        studio.request.light.yaw += 90.0;
        studio.exact();
        studio.scene.lighting.asked.take();

        studio.request.light.yaw -= 90.0;
        let moving = loop {
            let (picture, is_last, _) = studio.image();
            assert!(!is_last);
            if studio.shown().light == studio.request.light {
                break picture;
            }
        };
        assert_eq!(studio.shown().maps.len(), directions);
        // The picture that is seen while the others are drawn does not change.
        let (same, is_last, _) = studio.image();
        assert!(!is_last && same == moving);
        // A move half way starts again.
        studio.request.light.yaw += 10.0;
        assert!(!studio.image().1);
        studio.request.light.yaw -= 10.0;

        let (rest, count) = studio.rest();
        assert!(rest == exact, "it is not the picture of `ka render`");
        assert!(count <= 40, "{count} images");
        // Then nothing is asked for.
        assert!(studio.image() == (rest, true, 0));

        let (largest, mean, lighter) = difference(&exact, &moving);
        // Not `eprintln!`, which a test that passes keeps for itself.
        let _ = writeln!(
            io::stderr(),
            "{directions} directions: {largest} at most, {mean:.3} on the average, {lighter:+.3} \
             lighter, {count} images to be exact"
        );
        assert!(mean < 1.5 && lighter.abs() < 0.5, "{mean} {lighter}");
    }
}

#[test]
fn the_light_of_a_model_under_a_hand_waits_for_it_to_rest() {
    // One whose exact light fits in an image, and one of which only a few directions do: a value of its
    // settings asks half as much.
    for (twice, step, most) in [(2 * RAYS, COARSE, 1.5), (40, COARSEST, 2.0)] {
        let mut studio = Studio::new(|triangles| triangles * twice / 2);
        let exact = studio.exact();
        studio.scene.lighting.state.take();
        assert!(studio.scene.hold(true));
        let light = studio.request.light;
        (studio.scene).light_coarsely(&studio.renderer.common, light, &mut |_| true);
        let few = RAYS / step;
        assert_eq!(studio.scene.lighting.asked.take(), studio.triangles * few);

        // Nothing more is looked for, however long the hand stays.
        let (held, is_last, asked) = studio.image();
        assert!(is_last && asked == 0 && !studio.scene.has_exact_light());
        assert!(studio.image() == (held.clone(), true, 0));
        // Neither for a part that is hidden: its light is as coarse.
        let hide = |studio: &mut Studio, hidden| {
            studio.scene.wear_each(|_| Look {
                hidden,
                ..Look::default()
            });
        };
        if twice > 40 {
            for hidden in [true, false] {
                hide(&mut studio, hidden);
                let (_, is_last, asked) = studio.image();
                assert!(is_last && asked <= studio.triangles * few);
            }
            assert!(studio.image() == (held.clone(), true, 0));
        }

        // At rest the others come, some at each image, and nothing moves before they are all there.
        assert!(studio.scene.hold(false));
        let mut asked = 0;
        let mut images = 0;
        let rest = loop {
            let (picture, is_last, more) = studio.image();
            (asked, images) = (asked + more, images + 1);
            assert!(images < 100 && more <= studio.triangles * MAPS_AT_ONCE);
            if is_last {
                break picture;
            }
            assert!(picture == held);
        };
        assert_eq!(asked, studio.triangles * (RAYS - few));
        assert!(images > 1 && studio.scene.has_exact_light());
        assert!(rest == exact, "it is not the picture of `ka render`");

        let (largest, mean, lighter) = difference(&exact, &held);
        let _ = writeln!(
            io::stderr(),
            "{few} maps under a hand: {largest} at most, {mean:.3} on the average, {lighter:+.3} \
             lighter, {images} images to be exact"
        );
        assert!(
            mean < most && lighter.abs() < most / 3.0,
            "{mean} {lighter}"
        );
    }
}

#[test]
fn a_large_model_is_seen_before_its_light_is_exact() {
    let mut studio = Studio::new(|triangles| triangles * 20);
    let exact = studio.exact();
    let few = RAYS / COARSE;
    assert_eq!(studio.send(Uploader::upload_seen), studio.triangles * few);
    let (seen, is_last, first) = studio.image();
    assert!(!is_last && !studio.scene.has_exact_light());
    // The whole of its light, from fewer directions.
    let (_, mean, lighter) = difference(&exact, &seen);
    assert!(mean < 1.5 && lighter.abs() < 0.5, "{mean} {lighter}");
    // Then the others alone, over the images that follow, and what is seen does not change before.
    let mut asked = first;
    let rest = loop {
        let (picture, is_last, more) = studio.image();
        asked += more;
        if is_last {
            break picture;
        }
        assert!(picture == seen);
    };
    assert_eq!(asked, studio.triangles * (RAYS - few));
    assert!(rest == exact, "it is not the picture of `ka render`");
}

#[test]
fn a_small_model_is_seen_at_once_with_its_exact_light() {
    let mut studio = Studio::new(|triangles| triangles * MAIN);
    let exact = studio.exact();
    assert_eq!(studio.send(Uploader::upload_seen), studio.triangles * RAYS);
    assert!(studio.scene.has_exact_light());
    assert!(studio.image() == (exact, true, 0));
}

#[test]
fn the_same_picture_is_not_drawn_again_while_the_light_comes() {
    let mut studio = Studio::new(|triangles| triangles * 20);
    let exact = studio.exact();
    studio.send(Uploader::upload_seen);
    let (_, is_last, mut asked) = studio.image();
    assert!(!is_last);
    // A hand has the priority: nothing is looked for as long as it stays.
    studio.scene.hold(true);
    let held = Progress {
        is_exact: true,
        is_changed: false,
    };
    assert_eq!(studio.go_on(), (held, 0));
    studio.scene.hold(false);
    for images in 1.. {
        let (progress, more) = studio.go_on();
        assert!(images < 100 && more > 0);
        asked += more;
        // Only the last maps change the picture.
        assert_eq!(progress.is_changed, progress.is_exact);
        if progress.is_exact {
            break;
        }
    }
    assert_eq!(asked, studio.triangles * (RAYS - RAYS / COARSE));
    assert!(studio.image() == (exact, true, 0));

    // What is hidden no longer hides the light around it, a direction after the other: that is seen.
    studio.scene.wear_each(|_| Look {
        hidden: true,
        ..Look::default()
    });
    assert!(!studio.image().1);
    studio.scene.wear_each(|_| Look::default());
    assert!(!studio.image().1);
    let mut changes = 0;
    loop {
        let (progress, _) = studio.go_on();
        changes += usize::from(progress.is_changed);
        if progress.is_exact {
            break;
        }
    }
    assert!(changes > 1, "{changes}");
}

#[test]
fn a_large_model_that_stops_has_the_shadow_of_where_it_stops() {
    // Not even three directions fit in an image. Between the two moments, the ball of the model stays, then
    // it grows: turned by half a quarter, it is wider than at both ends.
    let mut studio = Studio::new(|triangles| triangles * 5 / 2);
    for (aside, degrees) in [(1.0, 0.0), (0.0, 90.0)] {
        let noted = studio.movement(aside, degrees);
        let mut seen = Vec::new();
        for is_seen_on_its_way in [false, true] {
            studio.exact();
            studio.scene.lighting.asked.take();
            studio.scene.hold(true);
            studio.scene.pose(&noted, 0.25);
            let radius = studio.scene.radius;
            if is_seen_on_its_way {
                // Its light is half way as the hand goes on.
                assert!(!studio.image().1);
            }
            studio.scene.pose(&noted, 0.5);
            assert_eq!(studio.scene.radius > radius, degrees > 0.0);
            seen.push(studio.rest().0);
            studio.scene.rest();
            studio.scene.hold(false);
        }
        assert!(seen[0] == seen[1], "it has the shadow of two places");
    }
}

#[test]
fn a_light_is_read_from_the_ball_it_was_drawn_from() {
    let mut studio = Studio::new(|triangles| triangles * 5 / 2);
    let (light, center) = (studio.request.light, studio.scene.center);
    let other = center + Vec3::X * studio.scene.radius * 0.2;
    let mut seen = Vec::new();
    for is_half_way in [false, true] {
        studio.exact();
        studio.scene.hold(true);
        studio.request.light.yaw += 40.0;
        assert!(!studio.image().1);
        // As a movement does that reaches further than it did, or that is left.
        if is_half_way {
            studio.scene.center = other;
        }
        for images in 1.. {
            assert!(images < 100, "it is never there");
            if studio.go_on().0.is_changed {
                break;
            }
        }
        studio.scene.center = other;
        seen.push(studio.image().0);
        studio.scene.hold(false);
        studio.scene.center = center;
        studio.request.light = light;
    }
    assert!(
        seen[0] == seen[1],
        "its shadows are not where they were drawn"
    );
}

#[test]
fn a_shadow_goes_on_when_each_image_changes_the_ball() {
    let mut studio = Studio::new(|triangles| triangles * 5 / 2);
    let noted = studio.movement(0.0, 90.0);
    studio.scene.hold(true);
    let mut radius = 0.0;
    let mut moves = 0;
    for image in 0..12 {
        studio.scene.pose(&noted, 0.3 + image as f32 * 0.01);
        assert!(studio.scene.radius > radius, "the ball is the same");
        radius = studio.scene.radius;
        let before = studio.shown();
        assert!(!studio.image().1);
        moves += usize::from(studio.shown() != before);
    }
    assert!(moves >= 2, "its shadow moved {moves} times");
}

#[test]
fn the_exact_light_is_the_one_of_today() {
    let mut studio = Studio::new(|triangles| triangles * 20);
    let exact = studio.exact();
    let ways: [Way; 3] = [
        Uploader::upload,
        Uploader::upload_seen,
        Uploader::upload_held,
    ];
    for way in ways {
        for is_turned in [false, true] {
            studio.send(way);
            studio.scene.hold(false);
            if is_turned {
                // The light goes away and comes back before all of its maps are there.
                studio.image();
                for turn in [30.0, -30.0] {
                    studio.request.light.yaw += turn;
                    studio.image();
                }
            }
            let (rest, _) = studio.rest();
            assert!(rest == exact, "it is not the picture of `ka render`");
            assert!(studio.scene.has_exact_light());
        }
    }
}

#[test]
fn a_picture_asked_by_a_command_is_exact() {
    let mut studio = Studio::new(|triangles| triangles * 20);
    let exact = studio.exact();
    // The small pictures and the portraits come from an `Uploader`: all is lit in its small steps, and
    // nothing is left to ask at once for the picture.
    assert_eq!(studio.send(Uploader::upload), studio.triangles * RAYS);
    assert!(studio.scene.has_exact_light());
    assert!(studio.exact() == exact);
    // `ka render` and `ka shot` draw what has no light yet. Were it a coarse one, it is finished first.
    studio.scene = studio.renderer.upload(&studio.prepared).unwrap();
    assert!(studio.exact() == exact);
    studio.send(Uploader::upload_seen);
    assert!(studio.exact() == exact);
    assert!(studio.scene.has_exact_light());
}

#[test]
fn a_shadow_follows_its_ground_while_the_exact_light_comes() {
    let mut studio = Studio::new(|triangles| triangles * 20);
    studio.send(Uploader::upload_seen);
    assert!(!studio.image().1);
    studio.request.ground = Some(studio.scene.ground - 0.2);
    let (moved, is_last, _) = studio.image();
    assert!(!is_last);
    studio.send(Uploader::upload_seen);
    let (there, ..) = studio.image();
    assert!(moved == there, "the shadow is that of the ground of before");
}

/// The picture that says whether a coarse light looks wrong: thin legs under a low light. All three are
/// written in `target/image-tests/`.
#[test]
fn a_table_under_a_low_light_is_seen_from_few_directions() {
    let mut made = Made::new(
        "return ka.model({ version = 1, make = function()
    local grey = ka.material('grey', { tint = '#b9bcc0', roughness = 0.8 })
    local wood = ka.material('wood', { tint = '#a9794a', roughness = 0.6 })
    local leg = ka.part('leg', { ka.box(0.03, 0.7, 0.03):move(0, 0.4, 0):paint(wood) })
    return ka.part('room', {
        ka.part('floor', { ka.box(3, 0.1, 3):paint(grey) }),
        ka.part('top', { ka.box(1.2, 0.04, 0.7):move(0, 0.77, 0):paint(wood) }),
        leg:move(-0.55, 0, -0.3):named('leg_1'),
        leg:move(0.55, 0, -0.3):named('leg_2'),
        leg:move(-0.55, 0, 0.3):named('leg_3'),
        leg:move(0.55, 0, 0.3):named('leg_4'),
    })
end })
",
    );
    (made.request.width, made.request.height) = (1000, 800);
    made.request.light.pitch = 20.0;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/image-tests");
    std::fs::create_dir_all(&folder).unwrap();
    let write = |picture: &Picture, maps: usize| {
        let file = folder.join(format!("table-{maps}-maps.png"));
        std::fs::write(file, picture.png().unwrap()).unwrap();
    };
    let exact = made.renderer.picture(&made.scene, &made.request).unwrap();
    write(&exact, RAYS);
    // Its light stays as it is given.
    made.scene.hold(true);
    let common = made.renderer.common.clone();
    for step in [COARSE, COARSEST] {
        let main = Main::coarse(made.request.light, step);
        made.scene.light_with(&common, main, &mut |_| true);
        let (seen, is_last) = followed(&mut made.renderer, &made.scene, &made.request);
        assert!(is_last && !made.scene.has_exact_light());
        write(&seen, RAYS / step);
        let (largest, mean, lighter) = difference(&exact, &seen);
        println!(
            "{} maps: {largest} at most, {mean:.3} on the average, {lighter:+.3} lighter",
            RAYS / step
        );
        assert!(mean < 3.0 && lighter.abs() < 1.0, "{mean} {lighter}");
    }
}

#[test]
fn what_is_beside_a_large_model_has_the_same_light() {
    let mut studio = Studio::new(|triangles| triangles * 5 / 2);
    studio.request.beside = Some(Beside::of(&studio.bounds));
    studio.exact();
    for _ in 0..5 {
        studio.request.light.yaw += 5.0;
        studio.image();
        let beside = studio.renderer.beside.as_ref().unwrap();
        let beside = beside.scene.lighting.state.borrow().shown.clone().unwrap();
        assert_eq!(beside.light, studio.shown().light);
    }
    let (rest, _) = studio.rest();
    assert!(rest == studio.exact());
}

/// What a test whose light is not compared with the command line draws with.
#[test]
fn a_coarse_picture_is_lit_from_one_direction_of_four() {
    let mut studio = Studio::shaded(|triangles| triangles * MAIN, Shadows::COARSE);
    assert_eq!(
        studio.send(Uploader::upload),
        studio.triangles * RAYS / COARSE
    );
    assert!(studio.scene.has_exact_light());
    studio.request.light.yaw += 5.0;
    studio.exact();
    assert_eq!(
        studio.scene.lighting.asked.take(),
        studio.triangles * MAIN / COARSE
    );
    // A window sees its light come, whatever its light.
    assert_eq!(studio.send(Uploader::upload_seen), studio.triangles * RAYS);
    assert!(studio.scene.has_exact_light());
}

#[test]
fn the_light_of_a_small_model_is_exact_at_every_image() {
    let mut studio = Studio::new(|triangles| triangles * MAIN);
    for _ in 0..3 {
        studio.request.light.yaw += 5.0;
        let (picture, is_last, asked) = studio.image();
        assert!(is_last);
        assert_eq!(asked, studio.triangles * MAIN);
        assert_eq!(studio.shown().maps, EXACT);
        // Lit from the start for this light.
        studio.scene.lighting.state.take();
        assert!(picture == studio.exact());
        studio.scene.lighting.asked.take();
    }
}

#[test]
fn a_part_of_a_large_model_is_hidden_without_waiting() {
    let mut studio = Studio::new(|triangles| triangles * 20);
    let with_it = studio.exact();
    let hide = |studio: &mut Studio, hidden| {
        let look = || Look {
            hidden,
            ..Look::default()
        };
        assert!(studio.scene.wear_each(|_| look()));
        assert!(!studio.scene.wear_each(|_| look()));
    };
    for (hidden, asked_first) in [(true, 0), (false, FEW)] {
        hide(&mut studio, hidden);
        // The main light is there at once, from a few directions.
        let (_, is_last, asked) = studio.image();
        assert!(!is_last);
        assert_eq!(asked, studio.triangles * asked_first);
        assert_eq!(studio.shown().maps.len(), FEW);
        assert_eq!(studio.shown().light, studio.request.light);
        // Then all of it, a little for each image.
        let (rest, count) = studio.rest();
        assert!(count <= 20, "{count} images");
        assert!(studio.image() == (rest.clone(), true, 0));
        assert_eq!(rest == with_it, !hidden);
        // Lit from the start, it is the same.
        studio.scene.lighting.state.take();
        assert!(rest == studio.exact());
        studio.scene.lighting.asked.take();
    }
    // The light moves before what comes from around the model is there again.
    hide(&mut studio, true);
    studio.image();
    hide(&mut studio, false);
    studio.image();
    studio.image();
    studio.request.light.yaw += 30.0;
    studio.image();
    assert_eq!(studio.shown().light, studio.request.light);
    let (rest, _) = studio.rest();
    studio.scene.lighting.state.take();
    assert!(rest == studio.exact());
}

/// A renderer and a model that a script makes, with a picture beside it whose alpha is a checker.
struct Made {
    _home: tempfile::TempDir,
    _gpu: Gpu,
    renderer: Renderer,
    scene: Scene,
    request: Request,
    /// The name of the part of each piece.
    names: Vec<String>,
}

impl Made {
    fn new(script: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("holes.png"), holes()).unwrap();
        let path = home.path().join("model.kasset");
        std::fs::write(&path, script).unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let runnable = kassets_core::trust::Runnable::named(&folder, &path);
        let runnable = runnable.unwrap_or_else(|error| panic!("{error}"));
        let limits = kassets_script::Limits::default();
        let (stop, mut files) = (kassets_script::Stop::default(), Default::default());
        let made =
            kassets_script::model(&runnable, &Default::default(), &limits, &stop, &mut files);
        let made = made.unwrap_or_else(|error| panic!("{error}"));
        let model = &made.reading.model;
        let prepared = Prepared::new(&folder, model, &Limits::default());
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let scene = renderer.upload(&prepared).unwrap();
        let camera = Camera::named(View::ThreeQuarters, &prepared.bounds.unwrap(), 1.25);
        let pieces = scene.pieces.iter();
        let names = pieces.map(|piece| model.parts[piece.key.part].name.clone());
        Self {
            _home: home,
            _gpu: gpu,
            names: names.collect(),
            renderer,
            scene,
            request: Request::new(camera, 200, 160),
        }
    }

    /// The picture of `ka render`, its light drawn again from nothing, each piece alone or not, and
    /// the draws of its maps.
    fn picture(&mut self, alone: bool) -> (Picture, usize) {
        let lighting = &self.scene.lighting;
        lighting.alone.set(alone);
        lighting.state.take();
        lighting.drawn.take();
        let picture = self.renderer.picture(&self.scene, &self.request).unwrap();
        (picture, self.scene.lighting.drawn.take())
    }

    /// Hides the pieces of the part of that name, and shows the others.
    fn hide(&mut self, name: &str) {
        let pieces = self.scene.pieces.iter().zip(&self.names);
        let keys: Vec<_> = pieces
            .filter(|(_, own)| *own == name)
            .map(|(piece, _)| piece.key)
            .collect();
        assert!(!keys.is_empty(), "no part is {name}");
        self.scene.wear_each(|key| Look {
            hidden: keys.contains(&key),
            ..Look::default()
        });
    }
}

/// A picture of 8 x 8 whose alpha is a checker.
fn holes() -> Vec<u8> {
    let rgba: Vec<u8> = (0..64)
        .flat_map(|at| {
            [
                200,
                160,
                90,
                if (at % 8 + at / 8) % 2 == 0 { 255 } else { 0 },
            ]
        })
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 8, 8);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgba).unwrap();
    writer.finish().unwrap();
    bytes
}

/// Five posts in a row, all of one mesh, the second one where `second` says.
fn posts(second: &str) -> String {
    format!(
        "return ka.model({{ version = 1, make = function()
    local steel = ka.material('steel', {{ tint = '#8a8f94', roughness = 0.3 }})
    local post = ka.part('post', {{ ka.box(0.1, 0.6, 0.1):paint(steel) }})
    return ka.part('row', {{
        post:move(0, 0, 0):named('post_1'),
        post:move({second}):named('post_2'),
        post:move(0.6, 0, 0):named('post_3'),
        post:move(0.9, 0, 0):named('post_4'),
        post:move(1.2, 0, 0):named('post_5'),
    }})
end }})
"
    )
}

#[test]
fn the_light_of_pieces_of_one_mesh_is_drawn_together() {
    // Three meshes placed again and again, one of them glass.
    let mut made = Made::new(&crate::measure::script(30, false));
    assert_eq!(made.scene.pieces.len(), 30);
    let (_, drawn) = made.picture(false);
    assert_eq!(drawn, RAYS * 3);
    assert_eq!(made.scene.shadow_draws(), 3);
    // Pieces that are all different are drawn each alone.
    let mut made = Made::new(&crate::measure::script(30, true));
    let (_, drawn) = made.picture(false);
    assert_eq!(drawn, RAYS * 30);
}

#[test]
fn the_light_drawn_together_is_the_same_light() {
    // A mirrored step beside the same, posts placed again and again, a piece with holes, glass.
    let mut made = Made::new(
        "return ka.model({ version = 1, make = function()
    local steel = ka.material('steel', { tint = '#8a8f94', roughness = 0.3 })
    local glass = ka.material('glass', { tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 })
    local leaf = ka.material('leaf', { texture = { color = './holes.png' }, cutout = 0.5 })
    local step = ka.part('step', {
        ka.box(0.4, 0.1, 0.1):move(0.15, 0, 0):paint(steel),
        ka.box(0.1, 0.5, 0.1):paint(steel),
    })
    local post = ka.part('post', { ka.box(0.1, 0.6, 0.1):paint(steel) })
    local pane = ka.part('pane', { ka.box(0.5, 0.4, 0.02):paint(glass) })
    local screen = ka.part('screen', { ka.box(0.5, 0.5, 0.02):paint(leaf) })
    return ka.part('assembly', {
        step:move(-0.6, 0, 0):named('step'),
        step:mirror('x'):move(0.6, 0, 0):named('mirrored'),
        post:move(0, 0, -0.4):named('post_1'),
        post:move(0.3, 0, -0.4):named('post_2'),
        post:move(-0.3, 0, -0.4):named('post_3'),
        post:move(0, 0, 0.4):named('hidden'),
        pane:move(0, 0.3, 0.2):named('pane_1'),
        pane:move(0, 0.3, -0.2):named('pane_2'),
        screen:move(0, 0.4, 0):named('screen'),
    })
end })
",
    );
    made.hide("hidden");
    let (alone, each) = made.picture(true);
    let (together, drawn) = made.picture(false);
    assert!(
        drawn < each,
        "{drawn} draws, and {each} for each piece alone"
    );
    assert!(together == alone, "it is not the same light");
}

#[test]
fn a_hidden_piece_has_no_shadow_when_its_mesh_is_drawn_together() {
    let mut made = Made::new(&posts("0.3, 0, 0"));
    let (shown, _) = made.picture(false);
    made.hide("post_3");
    let (alone, _) = made.picture(true);
    let (together, drawn) = made.picture(false);
    // The posts before it, and those after it.
    assert_eq!(drawn, RAYS * 2);
    assert!(together == alone, "it has a shadow");
    assert!(together != shown);
}

#[test]
fn what_moves_keeps_the_groups_of_its_light() {
    let mut there = Made::new(&posts("0.3, 0, 0"));
    let mut moved = Made::new(&posts("0.3, 0.2, 0.3"));
    let (_, drawn) = there.picture(false);
    assert_eq!(drawn, RAYS);
    assert_eq!(moved.scene.shadow_draws(), there.scene.shadow_draws());
    assert_eq!(moved.scene.casters, there.scene.casters);
    // Its shadow follows it.
    let (alone, _) = moved.picture(true);
    let (together, drawn) = moved.picture(false);
    assert_eq!(drawn, RAYS);
    assert!(together == alone, "its shadow did not follow it");
}
