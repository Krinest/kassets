//! The view, driven by a false mouse in a window of GPUI that has no screen. The pictures are real
//! ones: they are drawn by a device of their own, in textures of the format of the window's.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_design_system::Identity;
use gpui_kit::{
    Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
    Window, point, px, size,
};
use kassets_core::{Folder, Limits, read_model};
use kassets_render::{COLOR_FORMAT, Camera, Driver, Gpu, Picture, Prepared, Renderer, Request};

use super::shared::{Draw, Shared, Shown};
use super::view::{Current, ModelView};

type Painted = (wgpu::Texture, Bounds<Pixels>);

/// The false screen: its device, and what it was given to show.
#[derive(Clone, Default)]
pub struct Screen {
    card: Rc<RefCell<Option<Card>>>,
    shown: Rc<RefCell<Option<Painted>>>,
    /// The times the window was painted.
    paints: Rc<Cell<usize>>,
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

    fn card(&self) -> Card {
        self.card.borrow().clone().expect("a card is there")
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
    fn picture(&self) -> Picture {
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
    let folder = Folder::open(demo()).unwrap();
    let limits = Limits::default();
    let reading = read_model(&folder, &demo().join("chair_simple.glb"), &limits).unwrap();
    Prepared::new(&folder, &reading.model, &limits)
}

/// A window of 200 x 150 with a chair in it, on a screen with 2 pixels for each of them.
fn open(cx: &mut TestAppContext) -> (Screen, Entity<ModelView>, VisualTestContext) {
    let screen = Screen::default();
    screen.plug_a_card();
    let current = screen.current();
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let window = cx.open_window(size(px(200.0), px(150.0)), |_, cx| {
        let mut view = ModelView::new(current, cx);
        view.show(chair(), cx);
        view
    });
    let view = window.root(cx).unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (screen, view, cx)
}

fn state(view: &Entity<ModelView>, cx: &VisualTestContext) -> (Camera, usize) {
    view.read_with(cx, |view, _| (view.turning.camera, view.draws))
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// The share of the pixels that are not the same, a rounding apart.
fn difference(one: &Picture, other: &Picture) -> f32 {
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
    assert!((turned.yaw - (first.yaw - 20.0).rem_euclid(360.0)).abs() < 1e-3);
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
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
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

    let lost = screen.card();
    lost.device.destroy();
    let _ = lost.device.poll(wgpu::PollType::Poll);
    assert!(lost.lost.load(Ordering::Relaxed), "the device is not lost");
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
    let (screen, view, cx) = open(cx);
    let narrow = screen.picture();
    // The pixels of the screen, not those of the interface.
    assert_eq!((narrow.width, narrow.height), (400, 300));

    cx.simulate_resize(size(px(350.0), px(150.0)));
    cx.run_until_parked();
    let wide = screen.picture();
    assert_eq!((wide.width, wide.height), (700, 300));
    assert_eq!(state(&view, &cx).1, 2);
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
fn another_model_takes_the_place_of_the_one_shown(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open(cx);
    let (camera, _) = state(&view, &cx);
    let before = screen.picture();
    cx.simulate_mouse_down(at(100.0, 75.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(170.0, 60.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(170.0, 60.0), MouseButton::Left, Modifiers::none());

    // In place of the picture, which is not painted any more.
    view.update(&mut cx, |view, cx| view.tell("No.".into(), cx));
    cx.run_until_parked();
    screen.shown.take();
    redraw(&mut cx);
    assert!(screen.shown.borrow().is_none());

    // Framed again, whatever was done with the one before.
    view.update(&mut cx, |view, cx| view.show(chair(), cx));
    cx.run_until_parked();
    assert_eq!(state(&view, &cx).0, camera);
    assert_eq!(
        view.read_with(&cx, |view, _| view.told().map(str::to_owned)),
        None
    );
    assert_eq!(difference(&before, &screen.picture()), 0.0);
}
