//! What a view has on the device that draws the windows: the model it shows, the last ones it
//! showed, and the texture the picture is drawn in.
//!
//! A model is sent, and freed, in the background: the thread of the interface only draws.

use std::env;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::{AppContext, Bounds, Context, Pixels, Task, Window};
use kassets_core::changes::Looks;
use kassets_core::{Folder, Limits};
use kassets_render::{
    Answer, Beside, Companion, Dressed, Error, Light, Outline, Prepared, Question, Renderer,
    Request, Scene, Wardrobe,
};

use super::controls::Click;
use super::shared::{Shared, Shown};
use super::view::ModelView;
use crate::output::message_line;

/// The bytes of the card that the models shown before may take, beside the one that is shown. They
/// come back at once; the others are sent again from the memory of the machine.
pub const SEEN: u64 = 512 << 20;

/// The bytes of the card that the textures nobody wears any more may take: those that are pointed at
/// again come back at once.
const NOT_WORN: u64 = 512 << 20;

/// Tells the window, from another thread, that something was read.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// What the thread that sends takes with it.
pub type Ready = Arc<dyn AsRef<Prepared> + Send + Sync>;

pub struct Card {
    shared: Box<dyn Shared>,
    renderer: Option<Renderer>,
    /// The textures of the changes. It comes with the renderer, or cannot be made.
    wardrobe: Option<Wardrobe>,
    wake: Wake,
    /// By the number of what was sent. The last one shown is the last.
    scenes: Vec<(u64, Scene)>,
    sending: Option<Sending>,
    /// What could not be made beside a model: the model is shown without it.
    not_beside: Option<Beside>,
    texture: Option<((u32, u32), Box<dyn Shown>)>,
    /// What was last drawn: the same is not drawn again. None while its light is not the exact one.
    drawn: Option<(u64, Request, Outline)>,
    /// The last changes that were put on a model, and on which one.
    worn: Option<(u64, Arc<Looks>)>,
    /// Some of their textures are still read, or some of their masks computed.
    is_waiting: bool,
    /// What is under a click, on its way. One at a time.
    question: Option<(Question, Click)>,
    /// The models that were sent, and the times changes were put on one.
    #[cfg(test)]
    pub counts: [usize; 2],
}

/// A model on its way. Dropped, it is given up at its next step.
struct Sending {
    id: u64,
    is_wanted: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Sending {
    fn drop(&mut self) {
        self.is_wanted.store(false, Ordering::Relaxed);
    }
}

/// What a sending ends with.
pub struct Sent {
    /// It was made on the way.
    renderer: Option<Renderer>,
    /// None when it was given up, or was there already.
    scene: Option<Result<Scene, Error>>,
    beside: Option<(Beside, Result<Companion, Error>)>,
}

impl Card {
    pub fn new(shared: Box<dyn Shared>, wake: Wake) -> Self {
        Self {
            shared,
            renderer: None,
            wardrobe: None,
            wake,
            scenes: Vec::new(),
            sending: None,
            not_beside: None,
            texture: None,
            drawn: None,
            worn: None,
            is_waiting: false,
            question: None,
            #[cfg(test)]
            counts: [0; 2],
        }
    }

    /// Whether this is the device that draws the windows now.
    pub fn is(&self, current: Option<&dyn Shared>) -> bool {
        current.is_some_and(|current| current.device() == self.shared.device())
    }

    pub fn is_lost(&self) -> bool {
        self.shared.is_lost()
    }

    pub fn has(&self, id: u64) -> bool {
        self.scenes.iter().any(|(there, _)| *there == id)
    }

    pub fn has_beside(&self, beside: &Beside) -> bool {
        (self.renderer.as_ref()).is_some_and(|renderer| renderer.has_beside(beside))
    }

    /// Whether there is nothing to send for this to be beside a model.
    pub fn is_beside_known(&self, beside: &Beside) -> bool {
        self.not_beside.as_ref() == Some(beside) || self.has_beside(beside)
    }

    /// Says which model is wanted: another one that is on its way is given up.
    pub fn want(&self, id: Option<u64>) {
        if let Some(sending) = &self.sending {
            let is_wanted = Some(sending.id) == id;
            sending.is_wanted.store(is_wanted, Ordering::Relaxed);
        }
    }

    /// Sends a model and what is beside it, or the one of them that is not there, unless one is
    /// still on its way: only one is at a time. `before` is freed first. The view is told of the
    /// end by [`ModelView::sent`]. `is_held` is for one that a hand is changing: see
    /// [`Self::hold`].
    pub fn send(
        &mut self,
        (ready, is_held): (Ready, bool),
        light: Light,
        beside: Option<Beside>,
        before: Vec<Scene>,
        cx: &mut Context<ModelView>,
    ) {
        if self.sending.is_some() {
            return;
        }
        let id = (*ready).as_ref().id;
        let is_there = self.has(id);
        let beside = beside.filter(|beside| !self.is_beside_known(beside));
        let is_wanted = Arc::new(AtomicBool::new(true));
        let still_wanted = is_wanted.clone();
        let uploader = self.renderer.as_ref().map(Renderer::uploader);
        let (device, queue) = (self.shared.device().clone(), self.shared.queue().clone());
        let format = self.shared.format();
        // It never waits half way: what the device says of its errors is said to a thread.
        let work = cx.background_spawn(async move {
            before.into_iter().for_each(Scene::free);
            let (renderer, uploader) = match uploader {
                Some(uploader) => (None, uploader),
                None => match Renderer::new(&device, &queue, format) {
                    Ok(renderer) => {
                        let uploader = renderer.uploader();
                        (Some(renderer), uploader)
                    }
                    Err(error) => {
                        return Sent {
                            renderer: None,
                            scene: Some(Err(error)),
                            beside: None,
                        };
                    }
                },
            };
            let still_wanted = || still_wanted.load(Ordering::Relaxed);
            let scene = match is_there {
                true => None,
                false if is_held => uploader.upload_held((*ready).as_ref(), light, &still_wanted),
                false => uploader.upload((*ready).as_ref(), light, &still_wanted),
            };
            let is_shown = is_there || matches!(scene, Some(Ok(_)));
            let beside = beside.filter(|_| is_shown && still_wanted());
            Sent {
                renderer,
                scene,
                beside: beside.map(|beside| (beside, uploader.beside(&beside, light))),
            }
        });
        let task = cx.spawn(async move |view, cx| {
            let sent = work.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.sent(id, sent, cx));
        });
        self.sending = Some(Sending {
            id,
            is_wanted,
            _task: task,
        });
    }

    /// Takes what was sent.
    pub fn receive(&mut self, id: u64, sent: Sent, cx: &Context<ModelView>) -> Result<(), Error> {
        self.sending = None;
        if let Some(renderer) = sent.renderer {
            let (uploader, wake) = (renderer.uploader(), self.wake.clone());
            let wardrobe = Wardrobe::new(&uploader, Limits::default(), NOT_WORN, move || wake());
            match wardrobe {
                Ok(wardrobe) => self.wardrobe = Some(wardrobe),
                Err(error) => {
                    let what = format!("textures cannot be read: {error}");
                    message_line("warning", None, None, &what);
                }
            }
            self.renderer = Some(renderer);
        }
        match (sent.beside, &mut self.renderer) {
            (Some((_, Ok(companion))), Some(renderer)) => {
                if let Some(before) = renderer.put_beside(companion) {
                    cx.background_spawn(async move { before.free() }).detach();
                }
            }
            (Some((beside, Err(error))), _) => {
                message_line("warning", None, None, &error.to_string());
                self.not_beside = Some(beside);
            }
            _ => {}
        }
        if let Some(scene) = sent.scene {
            self.scenes.push((id, scene?));
            // It is as it was opened, even one that was there before.
            self.worn = None;
            #[cfg(test)]
            {
                self.counts[0] += 1;
            }
        }
        Ok(())
    }

    /// Takes the models that are not `shown` away, to make room for another. That one goes too when
    /// there is no other.
    pub fn make_room(&mut self, shown: Option<u64>) -> Vec<Scene> {
        let (kept, mut before): (Vec<_>, Vec<_>) = mem::take(&mut self.scenes)
            .into_iter()
            .partition(|(id, _)| Some(*id) == shown);
        if before.is_empty() {
            before = kept;
        } else {
            self.scenes = kept;
        }
        before.into_iter().map(|(_, scene)| scene).collect()
    }

    /// This one is shown: the oldest of the others are freed when they take too much.
    pub fn show(&mut self, id: u64, cx: &Context<ModelView>) {
        if let Some(at) = self.scenes.iter().position(|(there, _)| *there == id) {
            let shown = self.scenes.remove(at);
            self.scenes.push(shown);
        }
        let others = &self.scenes[..self.scenes.len().saturating_sub(1)];
        let too_many = beyond(SEEN, others.iter().map(|(_, scene)| scene.memory));
        let oldest = self.scenes.drain(..too_many);
        free(oldest.map(|(_, scene)| scene).collect(), cx);
    }

    /// This one was read again since: it will not be shown any more.
    pub fn forget(&mut self, id: u64, cx: &Context<ModelView>) {
        let (gone, kept): (Vec<_>, Vec<_>) = mem::take(&mut self.scenes)
            .into_iter()
            .partition(|(there, _)| *there == id);
        self.scenes = kept;
        free(gone.into_iter().map(|(_, scene)| scene).collect(), cx);
    }

    /// Lets go of everything, away from the interface.
    pub fn leave(mut self, cx: &Context<ModelView>) {
        let scenes = mem::take(&mut self.scenes);
        free(scenes.into_iter().map(|(_, scene)| scene).collect(), cx);
    }

    /// How many models are there beside the one that is shown, and the bytes they take.
    #[cfg(test)]
    pub fn seen(&self) -> (usize, u64) {
        let others = &self.scenes[..self.scenes.len().saturating_sub(1)];
        let memory = others.iter().map(|(_, scene)| scene.memory);
        (others.len(), memory.sum())
    }

    /// A hand is changing the settings of this model, or was: its exact light and its masks come once
    /// it rests.
    pub fn hold(&mut self, id: u64, is_held: bool) {
        let scene = self.scenes.iter_mut().find(|(there, _)| *there == id);
        if scene.is_some_and(|(_, scene)| scene.hold(is_held)) {
            self.worn = None;
            self.drawn = None;
        }
    }

    /// Whether a model has the exact light, and whether its masks were looked for.
    #[cfg(test)]
    pub fn rests(&self, id: u64) -> Option<[bool; 2]> {
        let (_, scene) = self.scenes.iter().find(|(there, _)| *there == id)?;
        Some([scene.has_exact_light(), scene.has_masks()])
    }

    /// Puts the changes on a model that is there, unless it has them. Nothing of the model is sent.
    /// The textures are those of this folder, or from elsewhere: those that are not there yet are
    /// read in the background, and the model stays as it was until then.
    pub fn dress(&mut self, id: u64, folder: Option<&Folder>, looks: &Arc<Looks>) -> Dressed {
        let is_it = |(on, worn): &(u64, Arc<Looks>)| *on == id && Arc::ptr_eq(worn, looks);
        let is_same = self.worn.as_ref().is_some_and(is_it);
        if is_same && !self.is_waiting {
            return Dressed::default();
        }
        let scene = self.scenes.iter_mut().find(|(there, _)| *there == id);
        let Some((_, scene)) = scene else {
            return Dressed::default();
        };
        let dressed = match (&self.wardrobe, folder) {
            (Some(wardrobe), Some(folder)) => wardrobe.dress(scene, folder, looks),
            _ => Dressed {
                is_changed: scene.wear(looks),
                ..Dressed::default()
            },
        };
        if dressed.is_changed {
            self.drawn = None;
        }
        self.is_waiting = dressed.is_waiting;
        if !is_same {
            self.worn = Some((id, looks.clone()));
            #[cfg(test)]
            {
                self.counts[1] += 1;
            }
        }
        dressed
    }

    /// Whether some textures of the model, or some masks, are on their way.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// The files of the textures changed: they are read again. What is worn stays until then.
    pub fn read_again(&mut self) {
        if let Some(wardrobe) = &self.wardrobe {
            wardrobe.look_again();
        }
        self.worn = None;
    }

    /// Whether this picture has to be drawn: it is not the one that is there.
    pub fn is_new(&self, id: u64, request: &Request, outline: &Outline) -> bool {
        let is_it = |(drawn, asked, marked): &(u64, Request, Outline)| {
            *drawn == id && asked == request && marked == outline
        };
        !self.drawn.as_ref().is_some_and(is_it)
    }

    /// Draws a model that is there. The time the card was waited for, when it is measured.
    pub fn draw(
        &mut self,
        id: u64,
        request: &Request,
        outline: &Outline,
        window: &mut Window,
    ) -> Result<Duration, String> {
        self.drawn = Some((id, *request, outline.clone()));
        let scene = self.scenes.iter().find(|(there, _)| *there == id);
        let (Some((_, scene)), Some(renderer)) = (scene, &mut self.renderer) else {
            return Ok(Duration::ZERO);
        };
        let size = (request.width, request.height);
        if self.texture.as_ref().is_none_or(|(old, _)| *old != size) {
            // The old one goes first: both may not fit.
            self.texture = None;
            self.texture = Some((size, self.shared.texture(size.0, size.1)?));
        }
        let (_, texture) = self.texture.as_ref().expect("it was just made");
        let start = Instant::now();
        let mut is_exact = false;
        texture.draw(window, &mut |view| {
            is_exact = renderer.follow(scene, request, outline, view)?;
            Ok(())
        })?;
        if !is_exact {
            self.drawn = None;
        }
        if !is_measured() {
            return Ok(Duration::ZERO);
        }
        // The card is waited for only when it is measured.
        let (given, held) = (Instant::now(), start.elapsed().as_secs_f64() * 1e3);
        let _ = (self.shared.device()).poll(wgpu::PollType::wait_indefinitely());
        let time = start.elapsed().as_secs_f64() * 1e3;
        let what = format!(
            "{} x {} in {time:.2} ms, {held:.2} of them in the interface",
            size.0, size.1
        );
        message_line("picture", None, None, &what);
        Ok(given.elapsed())
    }

    /// Asks what is under a click, at this pixel of a picture of a model that is there.
    pub fn ask(&mut self, id: u64, request: &Request, at: [f32; 2], click: Click) {
        let scene = self.scenes.iter().find(|(there, _)| *there == id);
        let (Some((_, scene)), Some(renderer)) = (scene, &self.renderer) else {
            return;
        };
        match renderer.ask(scene, request, at) {
            Ok(question) => self.question = Some((question, click)),
            Err(error) => message_line("warning", None, None, &error.to_string()),
        }
        // The time of a test goes by faster than the one of a card.
        #[cfg(test)]
        let _ = (self.shared.device()).poll(wgpu::PollType::wait_indefinitely());
    }

    /// Whether a question is on its way.
    pub fn is_asked(&self) -> bool {
        self.question.is_some()
    }

    /// What was under the click that was asked about. None as long as the card has not said it.
    pub fn answer(&mut self) -> Option<(Answer, Click)> {
        // Nothing may be asked of a lost device.
        if self.is_lost() {
            self.question = None;
        }
        let (question, click) = self.question.as_ref()?;
        let (answer, click) = (question.answer()?, *click);
        self.question = None;
        match answer {
            Ok(answer) => Some((answer, click)),
            Err(error) => {
                message_line("warning", None, None, &error.to_string());
                None
            }
        }
    }

    pub fn paint(&self, window: &mut Window, bounds: Bounds<Pixels>) -> Result<(), String> {
        match &self.texture {
            Some((_, texture)) => texture.paint(window, bounds),
            None => Ok(()),
        }
    }
}

/// Whether the times are written on the error output.
pub fn is_measured() -> bool {
    env::var_os("KASSETS_TIMES").is_some()
}

fn free(scenes: Vec<Scene>, cx: &Context<ModelView>) {
    if !scenes.is_empty() {
        cx.background_spawn(async move { scenes.into_iter().for_each(Scene::free) })
            .detach();
    }
}

/// How many of the first ones have to go for the others to stay within `most`.
fn beyond(most: u64, sizes: impl DoubleEndedIterator<Item = u64> + ExactSizeIterator) -> usize {
    let count = sizes.len();
    let mut held = 0;
    let kept = sizes.rev().take_while(|size| {
        held += size;
        held <= most
    });
    count - kept.count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_leave_the_card_first() {
        assert_eq!(beyond(10, [].into_iter()), 0);
        assert_eq!(beyond(10, [4, 3, 3].into_iter()), 0);
        assert_eq!(beyond(10, [4, 3, 4].into_iter()), 1);
        // One that is too large takes those before it with it.
        assert_eq!(beyond(10, [1, 20, 3].into_iter()), 2);
        assert_eq!(beyond(10, [11].into_iter()), 1);
    }
}
