//! The view of a model: its picture, and the bar under it.

use std::env;
use std::time::Instant;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Type, fade, keys_held, palette, space};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Bounds, Context, DispatchPhase, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Render, ScrollEvent, Styled, Subscription, Window, black, canvas, div, px,
};
use kassets_render::{Prepared, Renderer, Request, Scene};

use super::bar::bar;
use super::controls::{self, Hand};
use super::pose::{Act, Moment, Pose};
use super::shared::{Shared, Shown};
use super::sizes::Overlay;
use crate::output::message_line;

/// Gives the device that draws the windows now.
pub type Current = Box<dyn Fn() -> Option<Box<dyn Shared>>>;

pub struct ModelView {
    current: Current,
    /// What is shown: nothing before the first model, and none when it cannot be.
    model: Option<Box<dyn AsRef<Prepared>>>,
    pub pose: Pose,
    hand: Hand,
    /// The keys act on the picture while it, or the bar, has the focus.
    pub focus: FocusHandle,
    /// Around the fields of the bar: what is typed in them is not for the picture.
    fields: FocusHandle,
    /// The time of the image that is being drawn, the same for the picture and what is over it.
    now: Instant,
    /// All that is on the device: dropped together when it is lost.
    on_device: Option<OnDevice>,
    /// The sentence shown in place of the picture.
    failure: Option<String>,
    /// The pictures drawn since the start.
    #[cfg(test)]
    pub draws: usize,
    /// What the labels over the picture say.
    #[cfg(test)]
    pub said: Vec<String>,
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
            pose: Pose::default(),
            hand: Hand::default(),
            focus: cx.focus_handle().tab_stop(true),
            fields: cx.focus_handle(),
            now: cx.background_executor().now(),
            on_device: None,
            failure: None,
            #[cfg(test)]
            draws: 0,
            #[cfg(test)]
            said: Vec::new(),
            _wake: wake,
        }
    }

    /// Shows another model in place of the one that is there, framed from the same side.
    pub fn show(&mut self, model: impl AsRef<Prepared> + 'static, cx: &mut Context<Self>) {
        let Some(bounds) = model.as_ref().bounds else {
            return self.tell("This model shows nothing.".into(), cx);
        };
        self.pose.show(bounds);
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

    pub fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.pose.act(act, act.duration(), moment(cx));
        cx.notify();
    }

    /// A key that is not one of the picture goes on to who wants it.
    pub fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_typed = self.fields.contains_focused(window, cx);
        if keys_held(cx) || self.model.is_none() || is_typed {
            return;
        }
        if let Some(act) = controls::of_key(&event.keystroke) {
            cx.stop_propagation();
            self.act(act, cx);
        }
    }

    fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.hand.press(event, &mut self.pose, moment(cx));
        cx.notify();
    }

    fn follow(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.hand.follow(event, &mut self.pose, moment(cx));
        cx.notify();
    }

    fn release(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        self.hand.release(event);
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.hand.scroll(event, &mut self.pose, moment(cx));
        cx.notify();
    }

    /// Finds where the camera is for this image, and lays out what is over the picture.
    fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Overlay {
        self.hand.picture = bounds;
        self.now = moment(cx).now;
        let (width, height) = pixels(bounds, window);
        if width > 0 && height > 0 {
            // As `ka render` does for a picture of that size.
            self.pose.shape(width as f32 / height as f32);
        }
        let beside = self.pose.beside(self.now);
        let beside = beside.filter(|_| self.model.is_some() && self.failure.is_none());
        let overlay = beside.map(|beside| {
            let camera = self.pose.camera(self.now);
            Overlay::new(&camera, self.pose.bounds(), &beside, bounds, window, cx)
        });
        overlay.unwrap_or_default()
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

        let (width, height) = pixels(bounds, window);
        if width == 0 || height == 0 {
            return;
        }
        let mut request = Request::new(self.pose.camera(self.now), width, height);
        request.light = self.pose.light(self.now);
        request.beside = self.pose.beside(self.now);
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let view = cx.entity();
        if self.pose.is_moving(moment(cx).now) {
            window.request_animation_frame();
        }
        let is_held = self.hand.is_holding();
        let prepare = {
            let view = view.clone();
            move |bounds, window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| this.prepare(bounds, window, cx))
            }
        };
        let picture = canvas(prepare, {
            let view = view.clone();
            move |bounds, overlay: Overlay, window, cx| {
                view.update(cx, |this, cx| this.paint(bounds, window, cx));
                #[cfg(test)]
                view.update(cx, |this, _| this.said.clone_from(&overlay.said));
                overlay.paint(bounds, window, cx);
                if is_held {
                    follow_everywhere(view, window);
                }
            }
        });
        let has_keys = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let ring = fade("picture-focus", has_keys, HOVER, window, cx);
        let picture = div()
            .relative()
            .flex_1()
            .min_h_0()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
            .on_scroll(cx.listener(Self::scroll))
            .map(|picture| {
                if is_held {
                    picture.cursor_grabbing()
                } else {
                    picture.cursor_grab()
                }
            })
            .child(picture.absolute().size_full())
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
            .children((ring > 0.0).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    // Not a colour of the theme: the background of the picture never changes.
                    .border_color(black().opacity(ring))
            }));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.bg)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(picture)
            .child(bar(
                &view,
                &self.pose,
                &self.fields,
                self.model.is_some(),
                window,
                cx,
            ))
    }
}

/// While it is held, the mouse is followed outside of the view and of the window too.
fn follow_everywhere(view: Entity<ModelView>, window: &mut Window) {
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                view.update(cx, |this, cx| this.follow(event, cx));
            }
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            view.update(cx, |this, cx| this.release(event, cx));
        }
    });
}

/// The width and the height in pixels of the screen, as the window rounds them.
fn pixels(bounds: Bounds<Pixels>, window: &Window) -> (u32, u32) {
    let scale = window.scale_factor();
    let low = window.pixel_snap_point(bounds.origin);
    let high = window.pixel_snap_point(bounds.bottom_right());
    let pixels = |length: Pixels| (f32::from(length) * scale).round() as u32;
    (pixels(high.x - low.x), pixels(high.y - low.y))
}

fn not_drawn(reason: String) -> String {
    format!("The model cannot be drawn: {reason}")
}

fn moment(cx: &App) -> Moment {
    Moment {
        now: cx.background_executor().now(),
        is_calm: cx.reduce_motion(),
    }
}
