//! The view, driven by a false mouse in a window of GPUI that has no screen. The pictures are real
//! ones: they are drawn by a device of their own, in textures of the format of the window's.

mod changes;
mod command;
mod findings;
mod glide;
mod layers;
mod look;
mod parts;
mod same;
mod textures;
mod unkept;

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use gpui_design_system::Identity;
use gpui_design_system::motion::COVER;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, PlatformInput,
    Point, ScrollDelta, ScrollEvent, SharedString, TestAppContext, VisualTestContext, Window,
    point, px, size,
};
use kassets_core::changes::{Changes, Places};
use kassets_core::facts::Facts;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::{Folder, Limits, Model as Geometry, Reading, glb, read_model};
use kassets_render::{
    Beside, COLOR_FORMAT, Camera, Driver, EyeLevel, Gpu, Light, Picture, Prepared, Renderer,
    Request, Shadows, View, Viewpoint,
};

use super::bar;
use super::controls::{CONTROLS, Mouse, With};
use super::parts::Tree;
use super::pose::{Act, Moment, Pose};
use super::said::{Model, Page};
use super::shared::{Draw, Shared, Shown};
use super::trials::Opened;
use super::variants::Of;
use super::view::{Current, Guest, ModelView, Who};
use crate::{Cli, Command, inspect, render};

type Painted = (wgpu::Texture, Bounds<Pixels>);

/// The false screen: its device, and what it was given to show.
#[derive(Clone, Default)]
pub struct Screen {
    card: Rc<RefCell<Option<Card>>>,
    shown: Rc<RefCell<Option<Painted>>>,
    /// The times the window was painted.
    paints: Rc<Cell<usize>>,
    /// Who draws with OpenGL, when the window was refused Vulkan.
    opengl: Rc<RefCell<Option<String>>>,
    /// The light is coarse: see [`Shadows::COARSE`].
    is_coarse: Rc<Cell<bool>>,
}

#[derive(Clone)]
struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    lost: Arc<AtomicBool>,
}

struct Target {
    screen: Screen,
    texture: wgpu::Texture,
}

impl Screen {
    /// One whose models, portraits and thumbnails have a coarse light, or the exact one.
    pub fn lit(shadows: Shadows) -> Self {
        let screen = Self::default();
        screen.is_coarse.set(shadows == Shadows::COARSE);
        screen
    }

    pub fn plug_a_card(&self) {
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        gpu.device
            .set_device_lost_callback(move |_, _| flag.store(true, Ordering::Relaxed));
        *self.card.borrow_mut() = Some(Card {
            device: gpu.device,
            queue: gpu.queue,
            lost,
        });
    }

    /// The window is given OpenGL from now on, or Vulkan again.
    pub fn draw_with_opengl(&self, name: Option<&str>) {
        *self.opengl.borrow_mut() = name.map(str::to_owned);
    }

    fn card(&self) -> Card {
        self.card.borrow().clone().expect("a card is there")
    }

    /// The device ends, as with a driver that starts again. It stays there until another one is
    /// [plugged](Self::plug_a_card).
    pub fn lose_the_card(&self) {
        let lost = self.card();
        lost.device.destroy();
        // It is lost once what it was drawing is over.
        let start = Instant::now();
        while !lost.lost.load(Ordering::Relaxed) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the device is not lost"
            );
            let _ = lost.device.poll(wgpu::PollType::Poll);
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// What gives the view its device.
    pub fn current(&self) -> Current {
        let screen = self.clone();
        Box::new(move || {
            let card = screen.card.borrow().clone()?;
            Some(Box::new((card, screen.clone())) as Box<dyn Shared>)
        })
    }

    /// What is in the window now.
    pub fn picture(&self) -> Picture {
        let card = self.card();
        let shown = self.shown.borrow();
        let (texture, _) = shown.as_ref().expect("something is shown");
        Picture::read(&card.device, &card.queue, texture).unwrap()
    }
}

impl Shared for (Card, Screen) {
    fn device(&self) -> &wgpu::Device {
        &self.0.device
    }

    fn queue(&self) -> &wgpu::Queue {
        &self.0.queue
    }

    fn format(&self) -> wgpu::TextureFormat {
        wgpu::TextureFormat::Bgra8Unorm
    }

    fn is_lost(&self) -> bool {
        self.0.lost.load(Ordering::Relaxed)
    }

    fn without_vulkan(&self) -> Option<String> {
        self.1.opengl.borrow().clone()
    }

    fn shadows(&self) -> Shadows {
        match self.1.is_coarse.get() {
            true => Shadows::COARSE,
            false => Shadows::EXACT,
        }
    }

    fn texture(&self, width: u32, height: u32) -> Result<Box<dyn Shown>, String> {
        let texture = self.0.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shared with the window"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Ok(Box::new(Target {
            screen: self.1.clone(),
            texture,
        }))
    }
}

impl Shown for Target {
    fn draw(&self, _: &mut Window, draw: Draw) -> Result<(), String> {
        draw(&self.texture.create_view(&Default::default())).map_err(|error| error.to_string())
    }

    fn paint(&self, _: &mut Window, bounds: Bounds<Pixels>) -> Result<(), String> {
        *self.screen.shown.borrow_mut() = Some((self.texture.clone(), bounds));
        self.screen.paints.set(self.screen.paints.get() + 1);
        Ok(())
    }
}

pub fn demo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/demo"))
}

fn chair() -> Prepared {
    placed(1.0, Vec3::ZERO)
}

/// What the chair can be changed by, wherever it is.
static OPENED: LazyLock<Arc<Opened>> = LazyLock::new(|| {
    let folder = Folder::open(demo()).unwrap();
    let file = demo().join("chair_simple.glb");
    let reading = read_model(&folder, &file, &Limits::default()).unwrap();
    opened(&reading, &folder)
});

fn opened(reading: &Reading, folder: &Folder) -> Arc<Opened> {
    let facts = Facts::of(Path::new("model.glb"), reading, folder).unwrap();
    let tree = Tree::of(&"model".into(), &facts);
    let places = Arc::new(Places::of(&reading.model));
    Arc::new(Opened::of(places, &facts, &tree))
}

fn named(prepared: Prepared) -> Model {
    Model {
        name: "chair".into(),
        file: "chair.glb".into(),
        ready: Arc::new(prepared),
        parts: Arc::default(),
        opened: OPENED.clone(),
        settings: Arc::default(),
        lines: Arc::default(),
        facts: Arc::default(),
        measures: Arc::default(),
        correction: None,
        read: None,
        zones: None,
    }
}

/// The chair, made larger or smaller and put somewhere.
fn placed(scale: f32, place: Vec3) -> Prepared {
    let folder = Folder::open(demo()).unwrap();
    Prepared::new(&folder, &moved(scale, place), &Limits::default())
}

fn moved(scale: f32, place: Vec3) -> Geometry {
    let folder = Folder::open(demo()).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &demo().join("chair_simple.glb"), &limits).unwrap();
    let mut model = reading.model;
    let there = Mat4::from_translation(place) * Mat4::from_scale(Vec3::splat(scale));
    for part in &mut model.parts {
        part.world = there * part.world;
        if part.parent.is_none() {
            part.local = there * part.local;
        }
    }
    model
}

/// The pixels of the screen, along a side, for one of a picture that no test looks at: drawn without
/// a card, a whole one takes longer than all the rest of the test.
pub const COARSE: u32 = 16;

/// A window with a chair in a picture of 200 x 150, on a screen with 2 pixels for each of them.
fn open(cx: &mut TestAppContext) -> (Screen, Entity<ModelView>, VisualTestContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    open_on(chair(), cx)
}

/// The same for a test that does not look at the picture: it is a coarse one.
fn open_unseen(cx: &mut TestAppContext) -> (Entity<ModelView>, VisualTestContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (_, view, cx) = open_with(chair(), COARSE, cx);
    (view, cx)
}

fn open_on(
    model: Prepared,
    cx: &mut TestAppContext,
) -> (Screen, Entity<ModelView>, VisualTestContext) {
    open_with(model, 1, cx)
}

fn open_with(
    model: Prepared,
    coarse: u32,
    cx: &mut TestAppContext,
) -> (Screen, Entity<ModelView>, VisualTestContext) {
    open_model(named(model), coarse, cx)
}

fn open_model(
    model: Model,
    coarse: u32,
    cx: &mut TestAppContext,
) -> (Screen, Entity<ModelView>, VisualTestContext) {
    let screen = Screen::default();
    screen.plug_a_card();
    let current = screen.current();
    let window = cx.open_window(around(200.0, 150.0), |window, cx| {
        let mut view = ModelView::new(current, window, cx);
        view.coarse = coarse;
        view.show(model, cx);
        window.focus(&view.focus, cx);
        view
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    settle(&mut cx);
    (screen, view, cx)
}

/// The size of a window whose picture has this one.
fn around(width: f32, height: f32) -> gpui_kit::Size<Pixels> {
    size(px(width), px(height + bar::HEIGHT))
}

/// Lets the time go by, then gives the window its next image. Whether it asked for one.
fn pass(time: Duration, cx: &mut VisualTestContext) -> bool {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
    let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    asked > 0
}

/// Lets the time go by until nothing moves.
fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..50 {
        if !pass(Duration::from_millis(100), cx) {
            return;
        }
    }
    panic!("something still moves after five seconds");
}

fn state(view: &Entity<ModelView>, cx: &VisualTestContext) -> (Camera, usize) {
    view.read_with(cx, |view, cx| {
        let now = cx.background_executor().now();
        (view.pose.camera(now), view.draws)
    })
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// The picture of `ka render`, which writes it in `output`.
fn rendered(model: &Path, output: &Path, options: &[&str]) -> Picture {
    let mut words = vec!["ka", "render", model.to_str().unwrap()];
    words.extend(["--output", output.to_str().unwrap()]);
    words.extend(["--force", "--driver", "software"]);
    words.extend(options);
    let Some(Command::Render(options)) = Cli::parse_from(words).command else {
        panic!("not the command that draws");
    };
    render::run(&options, false).unwrap();
    let file = BufReader::new(File::open(output).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let read = reader.next_frame(&mut rgba).unwrap();
    Picture {
        width: read.width,
        height: read.height,
        rgba,
    }
}

/// The words that a shell gives a command, for the quotes that [`crate::named::typed`] writes.
pub fn words_of(line: &str) -> Vec<String> {
    let (mut words, mut word) = (Vec::new(), None::<String>);
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            ' ' => words.extend(word.take()),
            '\'' => {
                let quoted = letters.by_ref().take_while(|letter| *letter != '\'');
                word.get_or_insert_default().extend(quoted);
            }
            '\\' => word.get_or_insert_default().extend(letters.next()),
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    words
}

/// The share of the pixels that are not the same, a rounding apart.
pub fn difference(one: &Picture, other: &Picture) -> f32 {
    assert_eq!((one.width, one.height), (other.width, other.height));
    let pixels = one.rgba.as_chunks::<4>().0.iter();
    let pixels = pixels.zip(other.rgba.as_chunks::<4>().0);
    let differ = |(a, b): &(&[u8; 4], &[u8; 4])| (0..4).any(|i| a[i].abs_diff(b[i]) > 1);
    pixels.filter(differ).count() as f32 / (one.width * one.height) as f32
}

/// The part of a picture that is in the middle of its width.
fn middle(picture: &Picture, width: u32) -> Picture {
    let start = (picture.width - width) as usize / 2 * 4;
    let rows = picture.rgba.chunks(picture.width as usize * 4);
    Picture {
        width,
        height: picture.height,
        rgba: rows
            .flat_map(|row| &row[start..start + width as usize * 4])
            .copied()
            .collect(),
    }
}

#[gpui_kit::test]
fn the_view_follows_the_mouse(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    let (first, draws) = state(&view, &cx);
    let before = screen.picture();
    assert_eq!(draws, 1);

    // It is not held yet.
    cx.simulate_mouse_move(at(40.0, 40.0), None, Modifiers::none());
    assert_eq!(state(&view, &cx), (first, 1));

    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(150.0, 85.0), MouseButton::Left, Modifiers::none());
    let (turned, draws) = state(&view, &cx);
    assert_eq!(draws, 2);
    assert!((turned.yaw - (first.yaw - 20.0)).abs() < 1e-3);
    assert!((turned.pitch - (first.pitch + 4.0)).abs() < 1e-3);
    assert_eq!(
        (turned.target, turned.distance),
        (first.target, first.distance)
    );
    assert!(difference(&before, &screen.picture()) > 0.02);

    // Out of the window too.
    cx.simulate_mouse_move(at(-50.0, 85.0), MouseButton::Left, Modifiers::none());
    let (out, draws) = state(&view, &cx);
    assert_eq!(draws, 3);
    assert_ne!(out.yaw, turned.yaw);

    cx.simulate_mouse_up(at(-50.0, 85.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(60.0, 20.0), None, Modifiers::none());
    assert_eq!(state(&view, &cx), (out, 3));

    // A release that the window was not told of.
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(60.0, 20.0), None, Modifiers::none());
    cx.simulate_mouse_move(at(90.0, 20.0), MouseButton::Left, Modifiers::none());
    assert_eq!(state(&view, &cx), (out, 3));
}

#[gpui_kit::test]
fn a_still_view_draws_nothing(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    let paints = screen.paints.get();
    // Nothing wakes the window: no timer, no next frame.
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
    cx.run_until_parked();
    assert_eq!(screen.paints.get(), paints);

    // The window has its own reasons to be drawn: the picture that is there is shown again.
    redraw(&mut cx);
    // On the background: nothing is chosen.
    cx.simulate_mouse_down(at(3.0, 3.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(3.0, 3.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(3.0, 3.0), MouseButton::Left, Modifiers::none());
    settle(&mut cx);
    assert!(screen.paints.get() > paints);
    assert_eq!(state(&view, &cx).1, 1);
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
}

#[gpui_kit::test]
fn a_lost_device_is_replaced(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(170.0, 60.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(170.0, 60.0), MouseButton::Left, Modifiers::none());
    let (camera, draws) = state(&view, &cx);
    let before = screen.picture();
    screen.shown.take();

    screen.lose_the_card();
    redraw(&mut cx);
    assert!(screen.shown.borrow().is_none());

    // The window has none for a moment.
    screen.card.take();
    redraw(&mut cx);
    assert!(screen.shown.borrow().is_none());
    assert_eq!(state(&view, &cx), (camera, draws));

    screen.plug_a_card();
    redraw(&mut cx);
    assert_eq!(state(&view, &cx), (camera, draws + 1));
    assert_eq!(difference(&before, &screen.picture()), 0.0);

    // After a sleep the same device may have lost what it held, and say nothing.
    view.update(&mut cx, |view, cx| view.start_again(cx));
    cx.run_until_parked();
    assert_eq!(state(&view, &cx), (camera, draws + 2));
    assert_eq!(difference(&before, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn a_resized_window_keeps_its_proportions(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    // By hand, for the camera to be kept.
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(110.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(110.0, 75.0), MouseButton::Left, Modifiers::none());
    let camera = state(&view, &cx).0;
    let narrow = screen.picture();
    // The pixels of the screen, not those of the interface.
    assert_eq!((narrow.width, narrow.height), (400, 300));

    cx.simulate_resize(around(350.0, 150.0));
    cx.run_until_parked();
    let wide = screen.picture();
    assert_eq!((wide.width, wide.height), (700, 300));
    assert_eq!(state(&view, &cx), (camera, 3));
    // What is added is on the sides.
    let changed = difference(&narrow, &middle(&wide, 400));
    assert!(changed < 0.01, "{changed} of the pixels");

    cx.simulate_scale_factor_change(1.0);
    cx.run_until_parked();
    let coarse = screen.picture();
    assert_eq!((coarse.width, coarse.height), (350, 150));
    let (_, bounds) = screen.shown.borrow().clone().unwrap();
    assert_eq!(bounds.size, size(px(350.0), px(150.0)));
}

/// `ka render` draws with a device of its own, in sRGB.
#[gpui_kit::test]
fn the_window_has_the_colours_of_the_command_line(cx: &mut TestAppContext) {
    let (screen, view, cx) = open(cx);
    let gpu = Gpu::open(Driver::Software).unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let scene = renderer.upload(&chair()).unwrap();
    let request = Request::new(state(&view, &cx).0, 400, 300);
    let picture = renderer.picture(&scene, &request).unwrap();
    assert_eq!(difference(&picture, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn the_model_is_framed_when_it_opens(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    // A pin of 2 cm, and a building of 40 m under the ground and far away.
    let whole = chair().bounds.unwrap().size().y;
    for (height, place) in [(0.02, Vec3::ZERO), (40.0, Vec3::new(150.0, -60.0, 90.0))] {
        let model = placed(height / whole, place);
        let bounds = model.bounds.unwrap();
        assert!((bounds.size().y - height).abs() < height * 1e-3);
        let (screen, view, cx) = open_on(model, cx);
        let expected = Camera::named(View::ThreeQuarters, &bounds, 400.0 / 300.0);
        assert_eq!(state(&view, &cx), (expected, 1));

        // The seat, orange on a grey background, is there and whole.
        let picture = screen.picture();
        let pixels = picture.rgba.as_chunks::<4>().0.iter().enumerate();
        let seat = pixels.filter(|(_, [red, _, blue, _])| *red > blue.saturating_add(30));
        let places: Vec<(usize, usize)> = seat.map(|(at, _)| (at % 400, at / 400)).collect();
        assert!(
            places.len() > 400 * 300 / 100,
            "{height} m: {}",
            places.len()
        );
        let inside = |(x, y): &(usize, usize)| (5..395).contains(x) && (5..295).contains(y);
        assert!(places.iter().all(inside), "{height} m: it is cut");
    }
}

#[gpui_kit::test]
fn a_named_view_moves_the_camera_there(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    let model = chair();
    let bounds = model.bounds.unwrap();
    let gpu = Gpu::open(Driver::Software).unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let scene = renderer.upload(&model).unwrap();

    // The last one is the key of 1 on a French keyboard, without Shift.
    for (key, side) in [
        ("4", View::Back),
        ("6", View::Top),
        ("&", View::ThreeQuarters),
    ] {
        let first = state(&view, &cx).0;
        cx.simulate_keystrokes(key);
        let draws = state(&view, &cx).1;
        assert!(pass(COVER / 3, &mut cx));
        let (midway, more) = state(&view, &cx);
        assert_eq!(more, draws + 1, "{key}: one picture for each image");
        settle(&mut cx);
        let (last, draws) = state(&view, &cx);
        // That of `ka render --view`.
        let expected = Viewpoint::Side(side).camera(&bounds, 400.0 / 300.0);
        assert_eq!(last, expected);
        assert!(midway != first && midway != last);
        let picture = renderer.picture(&scene, &Request::new(expected, 400, 300));
        assert_eq!(difference(&picture.unwrap(), &screen.picture()), 0.0);

        // It is there: nothing is drawn any more.
        assert!(!pass(Duration::from_secs(60), &mut cx));
        assert_eq!(state(&view, &cx), (last, draws));
    }
}

#[gpui_kit::test]
fn a_named_view_is_framed_again_in_a_window_of_another_size(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    let bounds = chair().bounds.unwrap();
    cx.simulate_resize(around(60.0, 150.0));
    settle(&mut cx);
    let expected = Camera::named(View::ThreeQuarters, &bounds, 120.0 / 300.0);
    assert_eq!(state(&view, &cx).0, expected);
}

#[gpui_kit::test]
fn many_moves_of_the_mouse_give_one_picture(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    let (first, draws) = state(&view, &cx);
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    // All of them before the next image.
    cx.update(|window, cx| {
        for step in 1..=20 {
            let event = MouseMoveEvent {
                position: at(100.0 + step as f32, 75.0),
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::none(),
            };
            window.dispatch_event(PlatformInput::MouseMove(event), cx);
        }
    });
    cx.run_until_parked();
    let (turned, more) = state(&view, &cx);
    assert!((turned.yaw - (first.yaw - 8.0)).abs() < 1e-3);
    assert_eq!(more, draws + 1);
}

fn double_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_click(at, Modifiers::none());
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
}

/// A camera, and a light with how much of the one of the inside there is.
type Seen = (Camera, (Light, f32));

/// What a thing done on the picture changes: the side it is seen from, the target, the distance
/// and the light.
fn changed(before: Seen, after: Seen) -> [bool; 4] {
    let ((before, light), (after, other)) = (before, after);
    [
        (before.yaw, before.pitch) != (after.yaw, after.pitch),
        before.target != after.target,
        before.distance != after.distance,
        light != other,
    ]
}

#[gpui_kit::test]
fn everything_the_mouse_does_has_a_key(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    // Wide enough for all the buttons.
    cx.simulate_resize(around(800.0, 150.0));
    // Nothing to wait for.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    settle(&mut cx);
    let bounds = chair().bounds.unwrap();
    let pose = |cx: &VisualTestContext| {
        view.read_with(cx, |view, cx| {
            let now = cx.background_executor().now();
            let light = (view.pose.light(now), view.pose.inside(now));
            (view.pose.camera(now), light)
        })
    };
    // The same start for each, away from every view for all of them to change something.
    let mut effect = |what: &str, act: &mut dyn FnMut(&mut VisualTestContext)| {
        view.update(&mut cx, |view, cx| {
            let at = Moment {
                now: cx.background_executor().now(),
                is_calm: true,
            };
            view.pose = Pose::default();
            view.pose.show(bounds);
            let closer = Act::Closer {
                steps: 0.5,
                toward: [0.0, 0.0],
            };
            for act in [Act::Turn(50.0, 10.0), Act::Move(0.1, 0.1), closer] {
                view.pose.act(act, Duration::ZERO, at);
            }
            cx.notify();
        });
        cx.run_until_parked();
        let before = pose(&cx);
        act(&mut cx);
        settle(&mut cx);
        let after = pose(&cx);
        let changed = changed(before, after);
        assert!(changed.contains(&true), "{what} does nothing");
        (changed, after.0)
    };

    let middle = at(400.0, 75.0);
    for control in &CONTROLS {
        let name = control.name;
        let keys: Vec<_> = (control.keys.iter())
            .map(|(key, _)| effect(key, &mut |cx| cx.simulate_keystrokes(key)))
            .collect();
        let Some((expected, _)) = keys.first() else {
            panic!("{name}: no key does it");
        };
        assert!(keys.iter().all(|(effect, _)| effect == expected), "{name}");
        for way in control.mouse {
            let what = format!("{name}, {way:?}");
            let effects = match *way {
                Mouse::Drag(button, with, _) => {
                    let held = Modifiers {
                        control: with == With::Control,
                        shift: with == With::Shift,
                        ..Modifiers::none()
                    };
                    vec![effect(&what, &mut |cx| {
                        cx.simulate_mouse_down(middle, button, held);
                        cx.simulate_mouse_move(at(425.0, 95.0), button, held);
                        cx.simulate_mouse_up(at(425.0, 95.0), button, held);
                    })]
                }
                Mouse::Wheel => vec![effect(&what, &mut |cx| {
                    cx.simulate_event(ScrollEvent {
                        position: middle,
                        delta: ScrollDelta::Lines(point(0.0, 3.0)),
                        ..ScrollEvent::default()
                    });
                })],
                // Beside the model.
                Mouse::DoubleClick => vec![effect(&what, &mut |cx| {
                    double_click(at(20.0, 20.0), cx);
                })],
                Mouse::Button => {
                    let buttons: &[&'static str] = match name {
                        "Views" => &[
                            "view-three-quarters",
                            "view-front",
                            "view-right",
                            "view-back",
                            "view-left",
                            "view-top",
                        ],
                        "Centre" => &["centre"],
                        "Turn the light" => &["turn-light"],
                        "Inside" => &["inside"],
                        "Eye level" => &["eye-level"],
                        "Sizes" => &["sizes"],
                        _ => panic!("{name}: which button?"),
                    };
                    let click = |id: &&'static str| {
                        let id = *id;
                        effect(id, &mut |cx| cx.update(|window, cx| window.click(id, cx)))
                    };
                    let effects: Vec<_> = buttons.iter().map(click).collect();
                    // A button and its key lead to the same place.
                    let ends = keys.iter().map(|(_, camera)| camera);
                    assert!(effects.iter().zip(ends).all(|((_, end), key)| end == key));
                    effects
                }
            };
            assert!(
                effects.iter().all(|(effect, _)| effect == expected),
                "{what}"
            );
        }
    }
}

#[gpui_kit::test]
fn a_click_with_shift_turns_the_light_the_other_way(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    // Wide enough for the button of the light.
    cx.simulate_resize(around(770.0, 150.0));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    settle(&mut cx);
    let yaw = |cx: &VisualTestContext| {
        view.read_with(cx, |view, cx| {
            view.pose.light(cx.background_executor().now()).yaw
        })
    };
    // In degrees, from -180 to 180.
    let turned = |from: f32, to: f32| (to - from + 540.0).rem_euclid(360.0) - 180.0;
    let start = yaw(&cx);
    cx.simulate_keystrokes("shift-l");
    settle(&mut cx);
    let by_key = turned(start, yaw(&cx));
    assert!(by_key.abs() > 1.0, "{by_key}");

    let start = yaw(&cx);
    cx.update(|window, cx| window.click_with_modifiers("turn-light", Modifiers::shift(), cx));
    settle(&mut cx);
    let by_click = turned(start, yaw(&cx));
    assert!((by_click - by_key).abs() < 1e-3, "{by_click}, {by_key}");
}

#[gpui_kit::test]
fn another_model_takes_the_place_of_the_one_shown(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    cx.simulate_keystrokes("4");
    settle(&mut cx);

    // In place of the picture, which is not painted any more.
    let page = Page {
        title: "No.".into(),
        file: "chair.glb".into(),
        why: "Because.".into(),
        act: super::said::Act::Again,
        of_script: false,
    };
    view.update(&mut cx, |view, cx| view.tell(page, cx));
    settle(&mut cx);
    screen.shown.take();
    redraw(&mut cx);
    assert!(screen.shown.borrow().is_none());

    // From the side that was chosen, which no key changes while there is nothing to look at.
    cx.simulate_keystrokes("6");
    let other = placed(3.0, Vec3::new(5.0, 0.0, 0.0));
    let bounds = other.bounds.unwrap();
    view.update(&mut cx, |view, cx| view.show(named(other), cx));
    settle(&mut cx);
    let expected = Camera::named(View::Back, &bounds, 400.0 / 300.0);
    assert_eq!(state(&view, &cx).0, expected);
    assert_eq!(view.read_with(&cx, |view, _| view.told().cloned()), None);
    assert!(screen.shown.borrow().is_some());
}

/// What the labels over the picture say.
fn said(view: &Entity<ModelView>, cx: &VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| view.said.clone())
}

fn eyes(view: &Entity<ModelView>, cx: &VisualTestContext) -> EyeLevel {
    view.read_with(cx, |view, _| view.pose.eyes())
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

/// Types a number over the one of a field, which keeps the keyboard.
fn type_in(id: &'static str, number: &'static str, cx: &mut VisualTestContext) {
    click(id, cx);
    cx.update(|window, cx| window.press("ctrl-a", cx));
    cx.update(|window, cx| window.input(number, cx));
    settle(cx);
}

#[gpui_kit::test]
fn the_sizes_are_those_of_inspect(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    // Large enough for the three lines to be long.
    cx.simulate_resize(around(500.0, 400.0));
    settle(&mut cx);
    let before = screen.picture();
    let camera = state(&view, &cx).0;
    assert!(said(&view, &cx).is_empty());

    cx.simulate_keystrokes("s");
    settle(&mut cx);
    let labels = said(&view, &cx);
    let [width, depth, height, person] = &labels[..] else {
        panic!("three sizes and a person, not {labels:?}");
    };
    let inspected = inspect::said(&demo().join("chair_simple.glb"));
    let line = format!("size       {width} × {depth} × {height} (width × depth × height)");
    assert!(inspected.lines().any(|said| said == line), "{line}");
    assert_eq!(person, "1.75 m");

    // The lines are over the picture, which is the one of the renderer.
    let (seen, draws) = state(&view, &cx);
    let model = chair();
    let gpu = Gpu::open(Driver::Software).unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let scene = renderer.upload(&model).unwrap();
    let mut request = Request::new(seen, 1000, 800);
    request.beside = Some(Beside::of(&model.bounds.unwrap()));
    let picture = renderer.picture(&scene, &request).unwrap();
    assert_eq!(difference(&picture, &screen.picture()), 0.0);

    // It is there: nothing is drawn any more.
    assert!(!pass(Duration::from_secs(60), &mut cx));
    assert_eq!(state(&view, &cx), (seen, draws));

    cx.simulate_keystrokes("s");
    settle(&mut cx);
    assert!(said(&view, &cx).is_empty());
    assert_eq!(state(&view, &cx).0, camera);
    assert_eq!(difference(&before, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn what_is_beside_a_model_comes_with_it(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_keystrokes("s");
    settle(&mut cx);
    let (_, draws) = state(&view, &cx);

    // Elsewhere on the ground, so that another figure is needed.
    let other = placed(1.0, Vec3::new(5.0, 0.0, 0.0));
    view.update(&mut cx, |view, cx| view.show(named(other), cx));
    settle(&mut cx);
    let (camera, after) = state(&view, &cx);
    // Not a picture of the model alone first.
    assert_eq!(after, draws + 1);

    let model = placed(1.0, Vec3::new(5.0, 0.0, 0.0));
    let gpu = Gpu::open(Driver::Software).unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let scene = renderer.upload(&model).unwrap();
    let mut request = Request::new(camera, 400, 300);
    request.beside = Some(Beside::of(&model.bounds.unwrap()));
    let picture = renderer.picture(&scene, &request).unwrap();
    assert_eq!(difference(&picture, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn the_light_of_a_large_model_ends_as_the_one_of_the_command_line(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    // The chair, with thirty others that are too small to be seen.
    let folder = Folder::open(demo()).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &demo().join("chair_simple.glb"), &limits).unwrap();
    let mut model = reading.model;
    let parts = model.parts.clone();
    for time in 1..=30 {
        model.parts.extend(parts.iter().cloned().map(|mut part| {
            part.rank += time * 1000;
            part.world = Mat4::from_scale(Vec3::splat(0.01)) * part.world;
            part
        }));
    }
    let large = || Prepared::new(&folder, &model, &limits);

    let (screen, view, mut cx) = open_on(large(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    // It was seen before the light that it came with was exact, which may be another picture.
    let (_, seen) = state(&view, &cx);
    cx.simulate_keystrokes("l");
    let (camera, draws) = state(&view, &cx);
    assert!(draws > seen, "{draws} pictures, {seen} before");
    // The hand is still, and the window goes on by itself until the light is the exact one.
    settle(&mut cx);
    let (_, after) = state(&view, &cx);
    assert!(after > draws, "{after} pictures");
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);

    let gpu = Gpu::open(Driver::Software).unwrap();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let scene = renderer.upload(&large()).unwrap();
    let mut request = Request::new(camera, 400, 300);
    request.light.yaw += 30.0;
    let picture = renderer.picture(&scene, &request).unwrap();
    assert_eq!(difference(&picture, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn the_window_and_the_command_light_the_inside_the_same(cx: &mut TestAppContext) {
    let (screen, _view, mut cx) = open(cx);
    // It is the same wherever the main light comes from.
    cx.simulate_keystrokes("l");
    settle(&mut cx);
    let usual = screen.picture();
    cx.simulate_keystrokes("shift-i");
    settle(&mut cx);
    let inside = screen.picture();
    let changed = difference(&usual, &inside);
    assert!(changed > 0.05, "{changed} of the pixels: the light stays");

    let home = tempfile::tempdir().unwrap();
    let model = demo().join("chair_simple.glb");
    let options = ["--size", "400x300", "--light", "inside"];
    let picture = rendered(&model, &home.path().join("inside.png"), &options);
    assert_eq!(difference(&picture, &inside), 0.0);

    // The direction is found again as it was left.
    cx.simulate_keystrokes("shift-i");
    settle(&mut cx);
    assert_eq!(difference(&usual, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn a_render_beside_is_the_picture_of_the_window(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    // The line over the bar has room for its buttons.
    cx.simulate_resize(around(760.0, 200.0));
    settle(&mut cx);

    // The other one is half as large, and its file puts it elsewhere.
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("small.glb");
    let small = moved(0.5, Vec3::new(4.0, 1.0, -2.0));
    glb::write(&small, &file, &glb::Options::default()).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &file, &limits).unwrap();
    let small = Model {
        name: "small".into(),
        file: "small.glb".into(),
        opened: opened(&reading, &folder),
        ..named(Prepared::new(&folder, &reading.model, &limits))
    };
    let who = Who {
        of: Of::opened(&small.file),
        is_as_kept: false,
        is_now: false,
    };
    let changes = Changes::default();
    let name = small.name.clone();
    let guest = Guest::new(&who, name, "As opened".into(), changes.clone());
    view.update(&mut cx, |view, cx| {
        view.expect_guest(guest, cx);
        view.guest_read(small, Arc::new(changes), cx);
    });
    settle(&mut cx);

    let other = file.to_str().unwrap();
    let check = |way: &str, side: &str| {
        let seen = screen.picture();
        let size = format!("{}x{}", seen.width, seen.height);
        let output = home.path().join(format!("{side}{way}.png"));
        let options = [way, other, "--view", side, "--size", &size];
        let drawn = rendered(&demo().join("chair_simple.glb"), &output, &options);
        assert_eq!(difference(&drawn, &seen), 0.0, "{way} from {side}");
        drawn
    };
    check("--beside", "three-quarters");
    // Another side is framed for both too.
    cx.simulate_keystrokes("4");
    settle(&mut cx);
    let beside = check("--beside", "back");
    let curtain = SharedString::from("compare-way-curtain");
    cx.update(|window, cx| window.click(curtain, cx));
    settle(&mut cx);
    let over = check("--curtain", "back");
    assert!(difference(&beside, &over) > 0.01);
}

#[gpui_kit::test]
fn an_eye_level_view_gives_the_picture_of_the_command_line(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    // The line of the three fields takes its height from the picture.
    // GPUI tells of a focus that leaves only in an active window.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(around(760.0, 200.0 + bar::HEIGHT));
    cx.simulate_keystrokes("e");
    settle(&mut cx);
    let folder = tempfile::tempdir().unwrap();
    let check = |name: &str, options: &[&str], cx: &VisualTestContext| {
        let model = demo().join("chair_simple.glb");
        let output = folder.path().join(name);
        let words = [&["--size", "1520x400", "--view", "eye-level"], options].concat();
        let picture = rendered(&model, &output, &words);
        assert_eq!(difference(&picture, &screen.picture()), 0.0, "{name}");
        // Not a rounding apart: the same camera, to the last bit.
        let eyes = Viewpoint::EyeLevel(eyes(&view, cx), View::ThreeQuarters.yaw());
        let bounds = chair().bounds.unwrap();
        assert_eq!(state(&view, cx).0, eyes.camera(&bounds, 1520.0 / 400.0));
    };
    check("usual.png", &[], &cx);

    type_in("eye-height-text", "1,25", &mut cx);
    type_in("eye-distance-text", "2.2", &mut cx);
    type_in("eye-field-text", "45", &mut cx);
    // Checked when the field is left, or with Enter.
    cx.update(|window, cx| window.press("enter", cx));
    settle(&mut cx);
    let given: [&str; 6] = ["--eye-height", "1.25", "--distance", "2.2", "--fov", "45"];
    check("given.png", &given, &cx);

    // Held by the mouse: what the fields say then is what the command is given.
    let picture = screen.shown.borrow().as_ref().unwrap().1;
    let middle = picture.center();
    let none = Modifiers::none();
    cx.simulate_mouse_down(middle, MouseButton::Left, none);
    let up = middle - point(px(0.0), px(17.0));
    cx.simulate_mouse_move(up, MouseButton::Left, none);
    cx.simulate_mouse_up(up, MouseButton::Left, none);
    cx.simulate_event(ScrollEvent {
        position: middle,
        delta: ScrollDelta::Lines(point(0.0, 3.0)),
        ..ScrollEvent::default()
    });
    settle(&mut cx);
    let held = eyes(&view, &cx);
    assert!(held.height < 1.2 && held.distance < 2.0, "{held:?}");
    let [height, distance] = [held.height, held.distance].map(|metres| format!("{metres:.2}"));
    let given: [&str; 6] = [
        "--eye-height",
        &height,
        "--distance",
        &distance,
        "--fov",
        "45",
    ];
    check("held.png", &given, &cx);
}

#[gpui_kit::test]
fn the_distance_is_kept_when_the_model_changes(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    // GPUI tells of a focus that leaves only in an active window.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(around(760.0, 200.0 + bar::HEIGHT));
    cx.simulate_keystrokes("e");
    settle(&mut cx);
    type_in("eye-distance-text", "4", &mut cx);
    cx.update(|window, cx| window.press("enter", cx));
    settle(&mut cx);
    let chosen = eyes(&view, &cx);
    assert_eq!((chosen.height, chosen.distance), (1.6, 4.0));

    // The height of the orange seat, in pixels.
    let seen = || {
        let picture = screen.picture();
        let rows = picture.rgba.chunks(picture.width as usize * 4);
        let is_warm = |pixel: &[u8; 4]| pixel[0] > pixel[2].saturating_add(30);
        rows.filter(|row| row.as_chunks::<4>().0.iter().any(is_warm))
            .count() as f32
    };
    let large = seen();
    let half = placed(0.5, Vec3::new(20.0, 3.0, 0.0));
    let bounds = half.bounds.unwrap();
    view.update(&mut cx, |view, cx| view.show(named(half), cx));
    settle(&mut cx);
    assert_eq!(eyes(&view, &cx), chosen);
    let camera = state(&view, &cx).0;
    let eye = camera.eye() - (bounds.min + bounds.size() / 2.0);
    assert!((eye.x.hypot(eye.z) - 4.0).abs() < 1e-3, "{eye}");
    assert!((camera.eye().y - bounds.min.y - 1.6).abs() < 1e-3);
    // What is half as large looks half as large, or nearly: it is seen from a little higher.
    let small = seen();
    assert!(small > 4.0, "{small}");
    let share = small / large;
    assert!((0.3..0.75).contains(&share), "{small} of {large} pixels");

    // It is framed once nobody looks any more.
    click("eye-level", &mut cx);
    let (camera, _) = state(&view, &cx);
    assert_eq!(
        camera,
        Camera::named(View::ThreeQuarters, &bounds, 1520.0 / 492.0)
    );
}

#[gpui_kit::test]
fn a_digit_typed_in_a_field_does_not_change_the_view(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    // GPUI tells of a focus that leaves only in an active window.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(around(760.0, 200.0 + bar::HEIGHT));
    cx.simulate_keystrokes("e");
    settle(&mut cx);
    let before = state(&view, &cx).0;
    click("eye-height-text", &mut cx);
    cx.update(|window, cx| window.press("ctrl-a", cx));
    for key in ["2", "4", "0", "-", "s", "e", "l", "left"] {
        cx.update(|window, cx| window.press(key, cx));
        settle(&mut cx);
        assert_eq!(state(&view, &cx).0, before, "{key}");
    }
    assert!(said(&view, &cx).is_empty());

    // What is not a number gives way to the one that was there, and the keys are those of the
    // picture again.
    let picture = at(380.0, 100.0);
    cx.simulate_click(picture, Modifiers::none());
    settle(&mut cx);
    assert_eq!(state(&view, &cx).0, before);
    cx.simulate_keystrokes("4");
    settle(&mut cx);
    assert_eq!(state(&view, &cx).0.yaw, 180.0);
    cx.simulate_keystrokes("e");
    settle(&mut cx);
    assert!(view.read_with(&cx, |view, _| !view.pose.is_at_eye_level()));
}

#[gpui_kit::test]
fn the_views_are_in_a_menu_when_there_is_no_room(cx: &mut TestAppContext) {
    let (view, mut cx) = open_unseen(cx);
    let find = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, _| window.try_find(id).map(|found| found.bounds()))
    };
    let named = |cx: &VisualTestContext| view.read_with(cx, |view, _| view.pose.named());
    // The least that the list leaves to the picture.
    cx.simulate_resize(around(330.0, 200.0));
    settle(&mut cx);
    assert!(find("view-back", &mut cx).is_none());
    click("view", &mut cx);
    click("view-back", &mut cx);
    assert_eq!(named(&cx), Some(View::Back));
    // The numbers go to the next line, and the buttons have their place.
    click("eye-level", &mut cx);
    for id in ["eye-height-text", "eye-field-text", "pixels", "reference"] {
        let bounds = find(id, &mut cx).expect(id);
        assert!(bounds.right() <= px(330.0), "{id}: {bounds:?}");
    }

    cx.simulate_resize(around(800.0, 200.0));
    settle(&mut cx);
    assert!(find("view-back", &mut cx).is_some());
}
