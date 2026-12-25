//! On lavapipe. What an image asks for is counted, never timed.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use kassets_core::changes::Look;
use kassets_core::model::Bounds;
use kassets_core::{Folder, Limits, read_model};

use super::*;
use crate::{
    Beside, COLOR_FORMAT, Camera, Driver, Gpu, Outline, Picture, Prepared, Renderer, Request, View,
};

/// A renderer, and the chair as it has it.
struct Studio {
    gpu: Gpu,
    renderer: Renderer,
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
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
        let limits = Limits::default();
        let opened = Folder::open(&folder).unwrap();
        let read = read_model(&opened, &folder.join("chair_simple.glb"), &limits).unwrap();
        let prepared = Prepared::new(&opened, &read.model, &limits);
        let triangles = prepared.triangles_drawn();
        let most = most(triangles);

        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let common = Arc::get_mut(&mut renderer.common).unwrap();
        common.triangles_an_image = most;
        let scene = renderer.upload(&prepared).unwrap();
        let bounds = prepared.bounds.unwrap();
        let camera = Camera::named(View::ThreeQuarters, &bounds, 1.25);
        let mut studio = Self {
            gpu,
            renderer,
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

    /// The next image of a window, whether it is the last one it needs, and the triangles its light
    /// took.
    fn image(&mut self) -> (Picture, bool, usize) {
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(self.request.width, self.request.height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let is_last = (self.renderer)
            .follow(&self.scene, &self.request, &Outline::default(), &view)
            .unwrap();
        let picture = Picture::read(&self.gpu.device, &self.gpu.queue, &texture).unwrap();
        (picture, is_last, self.scene.lighting.asked.take())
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

    fn shown(&self) -> Main {
        self.scene.lighting.state.borrow().shown.clone().unwrap()
    }
}

/// The largest difference of a channel, the mean of them, and how much lighter the second one is.
fn difference(one: &Picture, other: &Picture) -> (u8, f64, f64) {
    let pairs = || one.rgba.iter().zip(&other.rgba);
    let largest = pairs().map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    let count = one.rgba.len() as f64;
    let mean = pairs().map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / count;
    let lighter = pairs().map(|(a, b)| f64::from(*b) - f64::from(*a));
    (largest, mean, lighter.sum::<f64>() / count)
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
    // One whose exact light fits in an image, and one of which only a few directions do.
    for twice in [2 * RAYS, 40] {
        let mut studio = Studio::new(|triangles| triangles * twice / 2);
        let exact = studio.exact();
        studio.scene.lighting.state.take();
        assert!(studio.scene.hold(true));
        let light = studio.request.light;
        (studio.scene).light_coarsely(&studio.renderer.common, light, &mut |_| true);
        let few = RAYS / COARSE;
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
            "under a hand: {largest} at most, {mean:.3} on the average, {lighter:+.3} lighter, \
             {images} images to be exact"
        );
        assert!(mean < 1.5 && lighter.abs() < 0.5, "{mean} {lighter}");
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
