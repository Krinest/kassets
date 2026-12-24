//! The view of a model, turned by the mouse.

use std::env;
use std::time::Instant;

use gpui_design_system::{Type, palette, space};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Bounds, Context, DispatchPhase, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, Styled,
    Subscription, Window, canvas, div, px,
};
use kassets_core::glam::Vec3;
use kassets_core::model::Bounds as Bounds3;
use kassets_render::{Camera, Prepared, Renderer, Request, Scene, View};

use super::shared::{Shared, Shown};
use super::turning::Turning;
use crate::output::message_line;

/// Gives the device that draws the windows now.
pub type Current = Box<dyn Fn() -> Option<Box<dyn Shared>>>;

pub struct ModelView {
    current: Current,
    /// What is shown: nothing before the first model, and none when it cannot be.
    model: Option<Box<dyn AsRef<Prepared>>>,
    pub turning: Turning,
    /// All that is on the device: dropped together when it is lost.
    on_device: Option<OnDevice>,
    /// The sentence shown in place of the picture.
    failure: Option<String>,
    /// The pictures drawn since the start.
    #[cfg(test)]
    pub draws: usize,
    _wake: Subscription,
}

struct OnDevice {
    shared: Box<dyn Shared>,
    renderer: Option<Renderer>,
    scene: Option<Scene>,
    texture: Option<((u32, u32), Box<dyn Shown>)>,
    /// What was last asked for: the same is not drawn again, nor tried again when it failed.
    asked: Option<Request>,
}

impl ModelView {
    pub fn new(current: Current, cx: &mut Context<Self>) -> Self {
        let view = cx.entity().downgrade();
        let wake = cx.on_system_wake(move |cx| {
            // The view may be closed.
            let _ = view.update(cx, Self::start_again);
        });
        Self {
            current,
            model: None,
            // Of no use before a model, which brings its own.
            turning: Turning::new(framing(&Bounds3 {
                min: Vec3::NEG_ONE,
                max: Vec3::ONE,
            })),
            on_device: None,
            failure: None,
            #[cfg(test)]
            draws: 0,
            _wake: wake,
        }
    }

    /// Shows another model, framed, in place of the one that is there.
    pub fn show(&mut self, model: impl AsRef<Prepared> + 'static, cx: &mut Context<Self>) {
        let Some(bounds) = model.as_ref().bounds else {
            return self.tell("This model shows nothing.".into(), cx);
        };
        self.turning = Turning::new(framing(&bounds));
        self.replace(Some(Box::new(model)), None, cx);
    }

    /// Says a sentence in place of the picture.
    pub fn tell(&mut self, sentence: String, cx: &mut Context<Self>) {
        self.replace(None, Some(sentence), cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.replace(None, None, cx);
    }

    fn replace(
        &mut self,
        model: Option<Box<dyn AsRef<Prepared>>>,
        failure: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.model = model;
        self.failure = failure;
        if let Some(on_device) = &mut self.on_device {
            on_device.scene = None;
            on_device.asked = None;
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn told(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// Sends everything to the device again. Some drivers lose what a card holds while the machine
    /// sleeps and say nothing; and a device that is lost is only noticed by drawing.
    pub fn start_again(&mut self, cx: &mut Context<Self>) {
        self.on_device = None;
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button == Some(MouseButton::Left) {
            self.turning.follow(place(event.position));
        } else {
            // The button was released where the window could not know.
            self.turning.release();
        }
        cx.notify();
    }

    /// Shows the picture, drawn first if it is not the one that is there.
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(model) = &self.model else { return };
        let current = (self.current)().filter(|shared| !shared.is_lost());
        let is_current = |on: &OnDevice| {
            let now = current.as_ref();
            now.is_some_and(|now| now.device() == on.shared.device())
        };
        if !self.on_device.as_ref().is_some_and(is_current) {
            // Before a new device is made: nothing may hold the old one.
            self.on_device = None;
        }
        // Once the device is replaced, the window draws everything again, this view included.
        let Some(shared) = current else { return };
        let on_device = self.on_device.get_or_insert_with(|| OnDevice {
            shared,
            renderer: None,
            scene: None,
            texture: None,
            asked: None,
        });

        // The pixels of the screen, as the window rounds them.
        let scale = window.scale_factor();
        let low = window.pixel_snap_point(bounds.origin);
        let high = window.pixel_snap_point(bounds.bottom_right());
        let pixels = |length: Pixels| (f32::from(length) * scale).round() as u32;
        let (width, height) = (pixels(high.x - low.x), pixels(high.y - low.y));
        if width == 0 || height == 0 {
            return;
        }
        let request = Request::new(self.turning.camera, width, height);
        let mut failure = self.failure.clone();
        if on_device.asked != Some(request) {
            let drawn = on_device.draw((**model).as_ref(), &request, window);
            failure = drawn.err().map(not_drawn);
            #[cfg(test)]
            {
                self.draws += 1;
            }
        }
        if failure.is_none()
            && let Some((_, texture)) = &on_device.texture
        {
            failure = texture.paint(window, bounds).err().map(not_drawn);
        }
        if failure != self.failure {
            self.failure = failure;
            // The words around the picture are already laid out for this frame.
            let view = cx.entity();
            window.defer(cx, move |_, cx| view.update(cx, |_, cx| cx.notify()));
        }
    }
}

impl OnDevice {
    fn draw(
        &mut self,
        prepared: &Prepared,
        request: &Request,
        window: &mut Window,
    ) -> Result<(), String> {
        self.asked = Some(*request);
        let renderer = match &mut self.renderer {
            Some(renderer) => renderer,
            none => {
                let (device, queue) = (self.shared.device(), self.shared.queue());
                let renderer = Renderer::new(device, queue, self.shared.format());
                none.insert(renderer.map_err(|error| error.to_string())?)
            }
        };
        let scene = match &mut self.scene {
            Some(scene) => scene,
            none => {
                let scene = renderer.upload(prepared);
                none.insert(scene.map_err(|error| error.to_string())?)
            }
        };
        let size = (request.width, request.height);
        if self.texture.as_ref().is_none_or(|(old, _)| *old != size) {
            // The old one goes first: both may not fit.
            self.texture = None;
            self.texture = Some((size, self.shared.texture(size.0, size.1)?));
        }
        let (_, texture) = self.texture.as_ref().expect("it was just made");
        let start = Instant::now();
        texture.draw(window, &mut |view| renderer.draw(scene, request, view))?;
        if env::var_os("KASSETS_TIMES").is_some() {
            // The card is waited for only when it is measured.
            let _ = (self.shared.device()).poll(wgpu::PollType::wait_indefinitely());
            let time = start.elapsed().as_secs_f64() * 1e3;
            let what = format!("{} x {} in {time:.2} ms", size.0, size.1);
            message_line("picture", None, None, &what);
        }
        Ok(())
    }
}

impl Render for ModelView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let view = cx.entity();
        let held = self.turning.is_held();
        let picture = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                view.update(cx, |this, cx| this.paint(bounds, window, cx));
                if held {
                    follow_everywhere(view, window);
                }
            },
        );
        div()
            .relative()
            .size_full()
            .bg(colors.bg)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.turning.hold(place(event.position));
                    cx.notify();
                }),
            )
            .map(|view| {
                if held {
                    view.cursor_grabbing()
                } else {
                    view.cursor_grab()
                }
            })
            .child(picture.size_full())
            .children(self.failure.as_ref().map(|reason| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(space::XXL)
                    .ui_text()
                    .text_color(colors.text)
                    .child(div().max_w(px(440.0)).text_center().child(reason.clone()))
            }))
    }
}

/// While it is held, the mouse is followed outside of the view and of the window too.
fn follow_everywhere(view: Entity<ModelView>, window: &mut Window) {
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                view.update(cx, |this, cx| this.moved(event, cx));
            }
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            view.update(cx, |this, cx| {
                this.turning.release();
                cx.notify();
            });
        }
    });
}

/// As in a square, so that the model stays whole in a window that is a little narrow.
fn framing(bounds: &Bounds3) -> Camera {
    Camera::named(View::ThreeQuarters, bounds, 1.0)
}

fn not_drawn(reason: String) -> String {
    format!("The model cannot be drawn: {reason}")
}

fn place(at: Point<Pixels>) -> [f32; 2] {
    [at.x.into(), at.y.into()]
}
