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
use kassets_core::by_hand::standing::Puts;
use kassets_core::changes::Looks;
use kassets_core::glam::Mat4;
use kassets_core::motions::Noted;
use kassets_core::solids::grouped;
use kassets_core::{Folder, Limits};
use kassets_render::{
    Answer, Beside, Companion, Counted, Draft, Dressed, Error, Guest, Light, Outline, Posing,
    Prepared, Question, Renderer, Request, Scene, Took, Uploader, Wardrobe,
};

use super::controls::Click;
use super::shared::{Shared, Shown};
use super::view::ModelView;
use crate::output::message_line;

/// The bytes of the card that the models shown before may take, beside the one that is shown. They
/// come back at once; the others are sent again, once their textures are decoded again from what their
/// files held.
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
    /// The model that the one that is shown is compared with. It is no part of those that were seen.
    guest: Option<Seated>,
    sending: Option<Sending>,
    /// What could not be made beside a model: the model is shown without it.
    not_beside: Option<Beside>,
    texture: Option<((u32, u32), Box<dyn Shown>)>,
    /// What was last drawn: the same is not drawn again. None when it is to be.
    drawn: Option<Drawn>,
    /// Whether nothing is left to do for the light of what was last drawn.
    is_lit: bool,
    /// The last changes that were put on a model, and on which one.
    worn: Option<(u64, Arc<Looks>)>,
    /// Some of their textures are still read, or some of their masks computed.
    is_waiting: bool,
    /// What is under a click, on its way. One at a time.
    question: Option<(Question, Click)>,
    /// The model whose parts are not where it was made with them, and where they are.
    posed: Option<(u64, Posed)>,
    /// What writing the places of the last moment took, and of which script, for its line.
    moment: Option<(String, Duration)>,
    /// The models that were sent, and the times changes were put on one.
    #[cfg(test)]
    pub counts: [usize; 2],
    /// Each picture that was drawn: of which model, and of which time of a movement.
    #[cfg(test)]
    pub pictures: Vec<(u64, Option<f32>)>,
    /// The maps of the light that each of them drew.
    #[cfg(test)]
    pub lights: Vec<usize>,
}

/// What moves the parts of a model that is shown, without its script.
#[derive(Clone)]
pub enum Posed {
    /// A movement, so many seconds from its start.
    Moment(Arc<Noted>, f32),
    /// A hand, which puts its pieces elsewhere.
    ByHand(Arc<Puts>),
}

impl Posed {
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Moment(noted, at), Self::Moment(other, seconds)) => {
                Arc::ptr_eq(noted, other) && at.to_bits() == seconds.to_bits()
            }
            (Self::ByHand(puts), Self::ByHand(other)) => Arc::ptr_eq(puts, other),
            _ => false,
        }
    }
}

/// All that a picture depends on, but for what the models wear.
type Drawn = (u64, Request, Outline, Option<Part>);

/// What the guest has of a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Which model it is.
    pub id: u64,
    /// Where the line is, as a share of the width: the guest is on its right.
    pub from: f32,
    /// How far to the right the guest is slid, in shares of the height.
    pub aside: f32,
}

struct Seated {
    id: u64,
    scene: Scene,
    worn: Option<Arc<Looks>>,
    is_waiting: bool,
}

/// What a model is sent for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum As {
    Shown,
    /// A hand is changing it: see [`Card::hold`].
    Held,
    Guest,
}

/// A model on its way. Dropped, it is given up at its next step.
struct Sending {
    id: u64,
    is_guest: bool,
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
    is_guest: bool,
    /// It was made on the way.
    renderer: Option<Renderer>,
    /// None when it was given up, or was there already.
    scene: Option<Result<Scene, Error>>,
    beside: Option<(Beside, Result<Companion, Error>)>,
    /// What the model took to be sent.
    took: Duration,
}

impl Sent {
    pub fn took(&self) -> Duration {
        self.took
    }

    /// A guest may be the model that is shown as it was, of the same number.
    pub fn is_guest(&self) -> bool {
        self.is_guest
    }
}

impl Card {
    pub fn new(shared: Box<dyn Shared>, wake: Wake) -> Self {
        Self {
            shared,
            renderer: None,
            wardrobe: None,
            wake,
            scenes: Vec::new(),
            guest: None,
            sending: None,
            not_beside: None,
            texture: None,
            drawn: None,
            is_lit: true,
            worn: None,
            is_waiting: false,
            question: None,
            posed: None,
            moment: None,
            #[cfg(test)]
            counts: [0; 2],
            #[cfg(test)]
            pictures: Vec::new(),
            #[cfg(test)]
            lights: Vec::new(),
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

    /// What was last beside a model, and may be drawn at once.
    pub fn last_beside(&self) -> Option<Beside> {
        self.renderer.as_ref()?.last_beside()
    }

    /// Whether there is nothing to send for this to be beside a model.
    pub fn is_beside_known(&self, beside: &Beside) -> bool {
        self.not_beside.as_ref() == Some(beside) || self.has_beside(beside)
    }

    /// Says which model is wanted, which one is the same in its pieces, and which guest: another one that
    /// is on its way is given up. So are the last two as long as there is something to send for the model,
    /// which does not wait for them.
    pub fn want(&self, id: Option<u64>, pieces: Option<u64>, guest: Option<u64>) {
        if let Some(sending) = &self.sending {
            let is_there = id.is_none_or(|id| self.has(id));
            let is_wanted = match sending.is_guest {
                true => Some(sending.id) == guest && is_there,
                false => Some(sending.id) == id || (Some(sending.id) == pieces && is_there),
            };
            sending.is_wanted.store(is_wanted, Ordering::Relaxed);
        }
    }

    /// Sends a model and what is beside it, or the one of them that is not there, unless one is
    /// still on its way: only one is at a time. `before` is freed first. The view is told of the
    /// end by [`ModelView::sent`].
    pub fn send(
        &mut self,
        (ready, sent_as): (Ready, As),
        light: Light,
        beside: Option<Beside>,
        before: Vec<Scene>,
        cx: &mut Context<ModelView>,
    ) {
        if self.sending.is_some() {
            return;
        }
        let id = (*ready).as_ref().id;
        let is_guest = sent_as == As::Guest;
        let is_there = !is_guest && self.has(id);
        let beside = beside.filter(|beside| !self.is_beside_known(beside));
        let is_wanted = Arc::new(AtomicBool::new(true));
        let still_wanted = is_wanted.clone();
        let uploader = self.renderer.as_ref().map(Renderer::uploader);
        let (device, queue) = (self.shared.device().clone(), self.shared.queue().clone());
        let (format, shadows) = (self.shared.format(), self.shared.shadows());
        // It never waits half way: what the device says of its errors is said to a thread.
        let work = cx.background_spawn(async move {
            before.into_iter().for_each(Scene::free);
            let (renderer, uploader) = match uploader {
                Some(uploader) => (None, uploader),
                None => match Renderer::shaded(&device, &queue, format, shadows) {
                    Ok(renderer) => {
                        let uploader = renderer.uploader();
                        (Some(renderer), uploader)
                    }
                    Err(error) => {
                        return Sent {
                            is_guest,
                            renderer: None,
                            scene: Some(Err(error)),
                            beside: None,
                            took: Duration::ZERO,
                        };
                    }
                },
            };
            let still_wanted = || still_wanted.load(Ordering::Relaxed);
            let start = Instant::now();
            let scene = match is_there {
                true => None,
                false if sent_as == As::Held => {
                    uploader.upload_held((*ready).as_ref(), light, &still_wanted)
                }
                false => uploader.upload_seen((*ready).as_ref(), light, &still_wanted),
            };
            let took = start.elapsed();
            let is_shown = is_there || matches!(scene, Some(Ok(_)));
            let beside = beside.filter(|_| is_shown && still_wanted());
            Sent {
                is_guest,
                renderer,
                scene,
                beside: beside.map(|beside| (beside, uploader.beside(&beside, light))),
                took,
            }
        });
        let task = cx.spawn(async move |view, cx| {
            let sent = work.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| view.sent(id, sent, cx));
        });
        self.sending = Some(Sending {
            id,
            is_guest,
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
            if sent.is_guest {
                let seated = Seated {
                    id,
                    scene: scene?,
                    worn: None,
                    is_waiting: false,
                };
                let before = self.guest.replace(seated);
                free(before.map(|it| it.scene).into_iter().collect(), cx);
                return Ok(());
            }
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

    pub fn has_guest(&self, id: u64) -> bool {
        self.guest.as_ref().is_some_and(|guest| guest.id == id)
    }

    /// Nothing is compared any more.
    pub fn forget_guest(&mut self, cx: &Context<ModelView>) {
        let guest = self.guest.take().map(|guest| guest.scene);
        free(guest.into_iter().collect(), cx);
    }

    /// Takes the models that are neither shown nor compared away, to make room for what comes beside the
    /// one that is shown: the guest, or its pieces.
    pub fn make_room_beside(&mut self, shown: Option<u64>) -> Vec<Scene> {
        let is_shown = |(id, _): &(u64, Scene)| Some(*id) == shown;
        let (kept, before) = mem::take(&mut self.scenes).into_iter().partition(is_shown);
        self.scenes = kept;
        let before: Vec<(u64, Scene)> = before;
        before.into_iter().map(|(_, scene)| scene).collect()
    }

    /// Takes the models that are not `shown` away, to make room for another. When there is no other,
    /// the guest goes, and that one after it.
    pub fn make_room(&mut self, shown: Option<u64>) -> Vec<Scene> {
        let (kept, mut before): (Vec<_>, Vec<_>) = mem::take(&mut self.scenes)
            .into_iter()
            .partition(|(id, _)| Some(*id) == shown);
        if before.is_empty() {
            if let Some(guest) = self.guest.take() {
                self.scenes = kept;
                return vec![guest.scene];
            }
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
        let (guest, sizes) = self.sizes();
        let most = SEEN.saturating_sub(guest);
        let too_many = beyond(most, sizes.into_iter());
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
        self.forget_guest(cx);
        let scenes = mem::take(&mut self.scenes);
        free(scenes.into_iter().map(|(_, scene)| scene).collect(), cx);
    }

    /// The bytes of the guest, and those of each model beside the one that is shown, from the oldest:
    /// what a model shares with the guest, the one that is shown or a newer one is theirs, and is not
    /// given back when it goes.
    fn sizes(&self) -> (u64, Vec<u64>) {
        let mut counted = Counted::default();
        let (others, shown) = self.scenes.split_at(self.scenes.len().saturating_sub(1));
        for (_, scene) in shown {
            scene.memory_beside(&mut counted);
        }
        let guest = self.guest.as_ref();
        let guest = guest.map_or(0, |guest| guest.scene.memory_beside(&mut counted));
        let others = others.iter().rev();
        let mut sizes: Vec<u64> = others
            .map(|(_, scene)| scene.memory_beside(&mut counted))
            .collect();
        sizes.reverse();
        (guest, sizes)
    }

    /// How many models are there beside the one that is shown, and the bytes they take.
    #[cfg(test)]
    pub fn seen(&self) -> (usize, u64) {
        let (_, sizes) = self.sizes();
        (sizes.len(), sizes.iter().sum())
    }

    /// A hand is changing the settings of this model, or was: its exact light and its masks come once
    /// it rests.
    pub fn hold(&mut self, id: u64, is_held: bool) {
        let scene = self.scenes.iter_mut().find(|(there, _)| *there == id);
        if scene.is_some_and(|(_, scene)| scene.hold(is_held)) {
            self.worn = None;
            // What it wears and its light say whether the picture changes.
            self.is_lit = false;
        }
    }

    /// Shows a model that is there where a movement or a hand puts its parts, or as it is made. One that
    /// was posed before is put back at rest. Nothing is sent but places.
    pub fn pose(&mut self, id: u64, posed: Option<Posed>, script: &str) {
        let is_same = match (&self.posed, &posed) {
            (Some((on, was)), Some(now)) => *on == id && was.is(now),
            (None, None) => true,
            _ => false,
        };
        if is_same {
            return;
        }
        self.drawn = None;
        if let Some((on, _)) = self.posed.take()
            && (on != id || posed.is_none())
            && let Some((_, scene)) = self.scenes.iter_mut().find(|(there, _)| *there == on)
        {
            scene.rest();
        }
        let Some(posed) = posed else {
            return;
        };
        let Some((_, scene)) = self.scenes.iter_mut().find(|(there, _)| *there == id) else {
            return;
        };
        let start = Instant::now();
        match &posed {
            Posed::Moment(noted, seconds) => scene.pose(noted, *seconds),
            Posed::ByHand(puts) => scene.place(puts),
        }
        if is_measured() {
            self.moment = Some((script.to_owned(), start.elapsed()));
        }
        self.posed = Some((id, posed));
    }

    /// Where a part of a model is as it is shown, when a movement or a hand moved it.
    pub fn moved(&self, id: u64, part: usize) -> Option<Mat4> {
        let (_, scene) = self.scenes.iter().find(|(there, _)| *there == id)?;
        scene.moved(part)
    }

    /// Whether a model has the exact light, and whether its masks were looked for.
    #[cfg(test)]
    pub fn rests(&self, id: u64) -> Option<[bool; 2]> {
        let (_, scene) = self.scenes.iter().find(|(there, _)| *there == id)?;
        Some([scene.has_exact_light(), scene.has_masks()])
    }

    /// What the model that is shown was dressed with last.
    #[cfg(test)]
    pub fn worn(&self) -> Option<&Arc<Looks>> {
        self.worn.as_ref().map(|(_, looks)| looks)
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
        let dressed = put_on(self.wardrobe.as_ref(), scene, folder, looks);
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

    /// The same for the guest, with what it wears. The wardrobe only looks for the textures of the
    /// last one it dressed: the guest lets the model have its own first.
    pub fn dress_guest(&mut self, folder: Option<&Folder>, looks: &Arc<Looks>) {
        let Some(guest) = self.guest.as_mut().filter(|_| !self.is_waiting) else {
            return;
        };
        let is_same = (guest.worn.as_ref()).is_some_and(|worn| Arc::ptr_eq(worn, looks));
        if is_same && !guest.is_waiting {
            return;
        }
        let dressed = put_on(self.wardrobe.as_ref(), &mut guest.scene, folder, looks);
        if dressed.is_changed {
            self.drawn = None;
        }
        guest.is_waiting = dressed.is_waiting;
        guest.worn = Some(looks.clone());
    }

    /// To send what is drawn over a model from another thread. None until something was sent.
    pub fn uploader(&self) -> Option<Uploader> {
        self.renderer.as_ref().map(Renderer::uploader)
    }

    /// Puts the mask of a zone that is being chosen over a model that is there, or takes it away.
    pub fn draft(&mut self, id: u64, draft: Option<Draft>) {
        let scene = self.scenes.iter_mut().find(|(there, _)| *there == id);
        if let Some((_, scene)) = scene {
            scene.put_draft(draft);
            self.drawn = None;
        }
    }

    pub fn has_draft(&self, id: u64) -> bool {
        let mut scenes = self.scenes.iter();
        scenes.any(|(there, scene)| *there == id && scene.has_draft())
    }

    /// Whether some textures of the model, or some masks, are on their way.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// The same for the guest.
    pub fn is_guest_waiting(&self) -> bool {
        self.guest.as_ref().is_some_and(|guest| guest.is_waiting)
    }

    /// The files of the textures changed: they are read again. What is worn stays until then, and
    /// for good on a guest that follows no file.
    pub fn read_again(&mut self, is_guest_frozen: bool) {
        if let Some(wardrobe) = &self.wardrobe {
            wardrobe.look_again();
        }
        if let Some(guest) = self.guest.as_mut().filter(|_| !is_guest_frozen) {
            guest.worn = None;
        }
        self.worn = None;
    }

    /// Whether this picture has to be drawn: it is not the one that is there.
    pub fn is_new(
        &self,
        id: u64,
        request: &Request,
        outline: &Outline,
        guest: Option<Part>,
    ) -> bool {
        let is_it = |(drawn, asked, marked, with): &Drawn| {
            *drawn == id && asked == request && marked == outline && *with == guest
        };
        !self.drawn.as_ref().is_some_and(is_it)
    }

    /// Whether the picture that is there waits for its light, or has to be drawn: the window comes back at
    /// its next image.
    pub fn is_unfinished(&self) -> bool {
        self.drawn.is_none() || !self.is_lit
    }

    /// Finds more of the light of the picture that is there, which is not drawn again: it will be once
    /// that light changes.
    pub fn go_on(&mut self, id: u64, request: &Request, guest: Option<Part>) {
        let scene = self.scenes.iter().find(|(there, _)| *there == id);
        let (Some((_, scene)), Some(renderer)) = (scene, &self.renderer) else {
            return;
        };
        if self.is_lit {
            return;
        }
        let guest = seen_guest(self.guest.as_ref(), guest);
        let progress = renderer.go_on(scene, request, guest.as_ref());
        self.is_lit = progress.is_exact;
        if progress.is_changed {
            self.drawn = None;
        }
    }

    /// Draws a model that is there, and what a guest that is there has of the picture. The time the
    /// card was waited for, when it is measured.
    pub fn draw(
        &mut self,
        id: u64,
        request: &Request,
        outline: &Outline,
        guest: Option<Part>,
        window: &mut Window,
    ) -> Result<Duration, String> {
        self.drawn = Some((id, *request, outline.clone(), guest));
        self.is_lit = true;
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
        let guest = seen_guest(self.guest.as_ref(), guest);
        let start = Instant::now();
        #[cfg(test)]
        let maps = scene.maps_drawn();
        let mut is_exact = false;
        texture.draw(window, &mut |view| {
            is_exact = match &guest {
                Some(guest) => renderer.follow_with(scene, request, outline, guest, view)?,
                None => renderer.follow(scene, request, outline, view)?,
            };
            Ok(())
        })?;
        self.is_lit = is_exact;
        #[cfg(test)]
        {
            let posed = self.posed.as_ref().filter(|(on, _)| *on == id);
            let seconds = posed.and_then(|(_, posed)| match posed {
                Posed::Moment(_, seconds) => Some(*seconds),
                Posed::ByHand(_) => None,
            });
            self.pictures.push((id, seconds));
            self.lights.push(scene.maps_drawn() - maps);
        }
        if !is_measured() {
            return Ok(Duration::ZERO);
        }
        // The card is waited for only when it is measured.
        let (given, held) = (Instant::now(), start.elapsed().as_secs_f64() * 1e3);
        let _ = (self.shared.device()).poll(wgpu::PollType::wait_indefinitely());
        let time = start.elapsed().as_secs_f64() * 1e3;
        let what = picture_said(size, (time, held), renderer.took());
        message_line("picture", None, None, &what);
        if let Some((script, places)) = self.moment.take() {
            let light = renderer.light_took();
            let posing = Posing {
                places,
                light,
                picture: start.elapsed().saturating_sub(light),
            };
            message_line("moment", None, None, &format!("{script}: {posing}"));
        }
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

/// The guest that is there, as a picture has it.
fn seen_guest(seated: Option<&Seated>, part: Option<Part>) -> Option<Guest<'_>> {
    let part = part?;
    let seated = seated.filter(|guest| guest.id == part.id)?;
    Some(Guest {
        scene: &seated.scene,
        from: part.from,
        aside: part.aside,
    })
}

/// What `KASSETS_TIMES` says of a picture that took so many milliseconds, and so many of them in the interface:
/// the steps of these, and what the pieces asked.
fn picture_said((width, height): (u32, u32), (time, held): (f64, f64), took: Took) -> String {
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    let pieces = took.pieces.map_or(String::new(), |count| {
        format!(" of {} pieces", grouped(count as u64))
    });
    format!(
        "{width} x {height} in {time:.2} ms, {held:.2} of them in the interface: light {:.2}, commands {:.2}, \
         sent {:.2}, for {} draws{pieces}",
        ms(took.light),
        ms(took.commands),
        ms(took.sent),
        grouped(took.draws as u64),
    )
}

/// Whether the times are written on the error output.
pub fn is_measured() -> bool {
    env::var_os("KASSETS_TIMES").is_some()
}

fn put_on(
    wardrobe: Option<&Wardrobe>,
    scene: &mut Scene,
    folder: Option<&Folder>,
    looks: &Arc<Looks>,
) -> Dressed {
    match (wardrobe, folder) {
        (Some(wardrobe), Some(folder)) => wardrobe.dress(scene, folder, looks),
        _ => Dressed {
            is_changed: scene.wear(looks),
            ..Dressed::default()
        },
    }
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
    fn the_time_of_an_image_says_what_the_pieces_took() {
        let took = Took {
            light: Duration::from_micros(50),
            commands: Duration::from_micros(400),
            sent: Duration::from_micros(150),
            draws: 52,
            pieces: Some(20_784),
        };
        let said = picture_said((1960, 1508), (4.1, 0.6), took);
        let steps = "light 0.05, commands 0.40, sent 0.15, for 52 draws";
        let interface = "1960 x 1508 in 4.10 ms, 0.60 of them in the interface";
        assert_eq!(said, format!("{interface}: {steps} of 20,784 pieces"));
        // A whole model has none.
        let whole = Took {
            pieces: None,
            ..took
        };
        assert_eq!(
            picture_said((1960, 1508), (4.1, 0.6), whole),
            format!("{interface}: {steps}")
        );
    }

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
