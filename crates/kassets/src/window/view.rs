//! The view of a model: its picture, the panel of its parts and the bar under it.

mod alone;
mod breaking;
mod by_hand;
mod changing;
mod choosing;
mod command;
mod eyes;
mod fixings;
mod giving;
mod guest;
mod history;
mod keeping;
mod kept;
mod knowing;
mod limiting;
mod look_kept;
mod looking;
mod losing;
mod luau;
mod made_of;
mod marking;
mod more;
mod motions;
mod nearing;
mod numbers;
mod panel;
mod pixels;
mod placed;
mod playing;
mod reference;
mod references;
mod rope;
mod running;
mod scaling;
mod script;
mod sections;
mod setting;
mod sizing;
mod stacking;
mod texturing;
mod timing;
mod zoning;

use std::mem;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::{fade, keys_held, palette, space};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Bounds, Context, DispatchPhase, DragMoveEvent, Entity, EventEmitter, ExternalPaths,
    FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, ScrollEvent, SharedString, Styled,
    Subscription, Task, Window, black, canvas, div, px, rgb,
};
use kassets_core::Folder;
use kassets_core::model::Bounds as Bounds3;
use kassets_render::{Beside, Camera, Error, Marked, Outline, PieceKey, Request};

use super::bar::{Extras, Folded, bar};
use super::beat::{Beat, PERIOD};
use super::card::{As, Card, Sent, Wake, is_measured};
use super::choice::How;
use super::controls::{self, Click, Hand};
use super::parts::{Around, KeptParts, Occurrence};
use super::pictures::Pictures;
use super::pose::{Act, Moment, Pose};
use super::said::{self, Model, Page};
use super::shared::Shared;
use super::sizes::{Framing, Overlay};
use super::tabs::{Id, LIBRARY};
use super::trials::Trials;
use super::variants::Of;
use crate::output::message_line;
use alone::Lonely;
pub use breaking::BreakUp;
use breaking::{Breaking, PieceLines};
use by_hand::{ByHand, Guides, Ring, Sweep};
pub use by_hand::{FindMoves, Found, PutDown};
use changing::Changing;
use choosing::Choosing;
use eyes::Eyeing;
pub use eyes::{OnView, SAME};
use fixings::Fixings;
use giving::Giving;
pub use giving::{Adrift, Give, Taker, last_of};
use guest::Guesting;
pub use guest::{Ask, Guest, Offer, Who};
use history::Comparing;
use keeping::Keeping;
pub use keeping::{Keep, TakeBack, ThrowAll};
use kept::end_gestures;
use knowing::Knowing;
pub use knowing::Sought;
use limiting::Limiting;
pub use limiting::{Goes, NoLimits, OnLimits, Set, Would};
use look_kept::KeptLook;
use looking::Looking;
pub use looking::{AboutLook, Onto, Seen};
use losing::Losing;
pub use made_of::{OpenSource, UsedBy};
#[cfg(test)]
pub use marking::{ARROW, Drawn, DrawnPoint, Face};
use marking::{Marking, Marks};
pub use more::{Line, More};
use motions::Motions;
pub use motions::{NoteMotions, WantMotions};
use nearing::Nearing;
use panel::Panel;
pub use pixels::KeepPixels;
use pixels::Pixels as Seeing;
pub use placed::OpenPlaced;
use playing::Playing;
use reference::Placing;
pub use reference::{Laying, OnReference, Source, Writing};
use references::Referring;
pub use references::SAME as SAME_REFERENCE;
#[cfg(test)]
pub use running::RUN_LATE;
pub use running::{RunScripts, StopRun};
use running::{Running, Stale};
pub use scaling::{By, OnSizes, Whom, keys as size_keys};
use scaling::{Scaling, Tried};
use script::Scripting;
pub use script::{
    Answer, Base, Draft, Inscription, NeedsRoom, Save, WriteSettings, script_to_read,
};
use sections::Sections;
use setting::Deciding;
pub use sizing::Resize;
use sizing::Sizing;
use stacking::Stacking;
use texturing::Texturing;
pub use texturing::Trouble;
use timing::Timing;
use zoning::Zoning;

/// A model that comes sooner is not said to be coming: nothing blinks.
const LATE: Duration = Duration::from_millis(120);

/// A picture that takes longer is slow: one of a card is far from it, one of a software driver takes a second.
const SLOW: Duration = Duration::from_millis(100);

/// The grey of the studio, seen behind a picture that is dimmed.
const STUDIO: u32 = 0x00b0_b2b5;

/// What is left of a picture whose model is being replaced.
const DIMMED: f32 = 0.3;

/// The least that is left to the words over the picture: the panel is over them in a smaller one.
const LEAST_WORDS: f32 = 240.0;

/// Gives the device that draws the windows now.
pub type Current = Box<dyn Fn() -> Option<Box<dyn Shared>>>;

/// What is over the picture, laid out before it is painted.
type Laid = (
    Vec<Overlay>,
    [Option<PieceLines>; 3],
    Option<Marks>,
    Option<Sweep>,
    Option<Ring>,
    Option<Guides>,
);

/// The user wants the model that is not shown to be read again.
pub struct Retry;

impl EventEmitter<Retry> for ModelView {}

/// The picture is not the one of this tab any more. Where its model was looked at from.
pub struct Left {
    pub tab: Id,
    pub pose: Pose,
}

impl EventEmitter<Left> for ModelView {}

/// There is one for all the tabs, and so one [`Card`]: a tab that is not shown takes nothing of it
/// but what is left there of the last models seen.
pub struct ModelView {
    current: Current,
    /// Told when a texture was read. The window then calls [`Self::woken`].
    wake: Wake,
    /// The opened one, where the textures are.
    folder: Option<Folder>,
    /// What is in the picture.
    shown: Option<Model>,
    /// What was read last and is on its way to the card.
    coming: Option<Coming>,
    /// The one of the same file that a hand asked for since: what is on its way is shown first.
    after: Option<Model>,
    /// What was chosen last, until it is shown or cannot be.
    waiting: Option<Waiting>,
    /// The model came where there was none: it is beside the panel from its first picture.
    comes_alone: bool,
    /// The variant the ground of the pose was found on.
    grounded_on: Option<Of>,
    /// Its name, which is still read while the words go away.
    name: SharedString,
    /// What is in place of the picture.
    page: Option<Page>,
    /// The file of the model that is shown is not there any more.
    is_gone: bool,
    /// Kassets was updated since the window opened: what a script asks may be newer than it.
    pub is_behind: bool,
    /// Its script gives no model any more: this is the last one.
    stale: Stale,
    running: Running,
    /// All that is on the device: dropped together when it is lost.
    card: Option<Card>,
    /// How often it was.
    losing: Losing,
    /// The tab the picture is of. Another one may be shown already, whose model is not there yet.
    tab: Id,
    pub pose: Pose,
    /// That other tab, and where its model is looked at from.
    next: Option<(Id, Pose)>,
    /// The model that is asked for is framed when it comes: it is not one that comes back.
    is_new: bool,
    hand: Hand,
    /// Those of the model that is shown.
    pub parts: KeptParts,
    /// What is tried on the models of the folder.
    pub trials: Trials,
    panel: Panel,
    /// What is said of what is chosen, under the list.
    sections: Sections,
    /// What the last occurrence that was chosen came from, still said while its lines go away.
    occurrence: Option<Occurrence>,
    /// What is chosen, seen alone.
    lonely: Lonely,
    nearing: Nearing,
    /// The last occurrence that what was chosen was in, still said while its line goes away.
    around: Option<Around>,
    /// The models of the folder that place the one that is shown.
    used_by: UsedBy,
    deciding: Deciding,
    playing: Playing,
    motions: Motions,
    /// The pieces that a hand places, and the text that says where.
    by_hand: ByHand,
    /// What the parts of the model break into, when it is looked at.
    breaking: Breaking,
    /// What its points hold together, when that is looked at.
    fixings: Fixings,
    scripting: Scripting,
    changing: Changing,
    look_kept: KeptLook,
    stacking: Stacking,
    giving: Giving,
    texturing: Texturing,
    zoning: Zoning,
    /// The page where a zone is chosen.
    choosing: Choosing,
    looking: Looking,
    /// The name that is asked for what is tried.
    keeping: Keeping,
    /// What there is to know about the model that is shown.
    knowing: Knowing,
    /// What the project says its models may be, and the page where it is changed.
    limiting: Limiting,
    /// The views of the project, and the name that is asked for a new one.
    eyeing: Eyeing,
    /// How the textures look from close.
    pixels: Seeing,
    /// The points and the pivot that are seen over the picture.
    marking: Marking,
    /// The number of the picture that is typed.
    sizing: Sizing,
    /// The row where the size of several models is typed.
    scaling: Scaling,
    /// The model is seen as it was opened, as long as something holds it.
    comparing: Comparing,
    /// The other model it is compared with.
    pub guesting: Guesting,
    /// The pictures of reference of the models, and the one that is seen.
    pub placing: Placing,
    /// The references of the project, and the name that is asked for a new one.
    referring: Referring,
    /// What the bar has no room for.
    bar_menu: Entity<More>,
    /// The last click, until the card is asked what is under it.
    click: Option<Click>,
    /// The one that was asked about: the camera of the user, then what the picture was drawn with.
    asked: Option<(Camera, (Camera, f32))>,
    /// What has an outline, which goes away after the choice, and how much of it is there.
    outlined: (Vec<PieceKey>, f32),
    /// The same for the hidden part whose row is pointed at, or for what the line of the caret makes.
    pointed: (Vec<PieceKey>, f32),
    /// The keys act on the picture while it, or the bar, has the focus.
    pub focus: FocusHandle,
    /// Around the fields of the bar: what is typed in them is not for the picture.
    fields: FocusHandle,
    /// The time of the image that is being drawn, the same for the picture and what is over it.
    now: Instant,
    beat: Option<Beat>,
    /// Where the time of each pose goes, when it is asked.
    pub timing: Timing,
    /// The last picture was [slow](SLOW).
    is_slow: bool,
    /// The image that is drawn is one that the window shows: see [`Self::paint`].
    is_framed: bool,
    /// The pictures drawn since the start.
    #[cfg(test)]
    pub draws: usize,
    /// What the labels over the picture say.
    #[cfg(test)]
    pub said: Vec<String>,
    /// The pixels of the screen, along a side, for one of the picture: a test that looks at no
    /// picture does not wait for a whole one.
    #[cfg(test)]
    pub coarse: u32,
    /// How long a picture takes, for the window: a card of a test draws at once.
    #[cfg(test)]
    pub pictures_take: Duration,
    _wake: Subscription,
}

struct Coming {
    model: Model,
    /// Nothing else was chosen since.
    is_last: bool,
}

struct Waiting {
    /// It is said to be coming.
    is_late: bool,
    _timer: Task<()>,
}

impl ModelView {
    pub fn new(current: Current, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let view = cx.entity().downgrade();
        let wake = cx.on_system_wake(move |cx| {
            // The view may be closed.
            let _ = view.update(cx, Self::start_again);
        });
        // A key that is let go once the window is not there is never heard of.
        cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.let_go_of_b(cx);
                view.let_go_of_reference(window, cx);
            }
        })
        .detach();
        let focus = cx.focus_handle().tab_stop(true);
        Self {
            current,
            wake: Arc::new(|| {}),
            folder: None,
            shown: None,
            coming: None,
            after: None,
            waiting: None,
            comes_alone: false,
            grounded_on: None,
            name: SharedString::default(),
            page: None,
            is_gone: false,
            is_behind: false,
            stale: Stale::default(),
            running: Running::default(),
            card: None,
            losing: Losing::default(),
            tab: LIBRARY,
            pose: Pose::default(),
            next: None,
            is_new: true,
            hand: Hand::default(),
            parts: KeptParts::default(),
            trials: Trials::default(),
            panel: Panel::new(window, cx),
            sections: Sections::new(),
            occurrence: None,
            lonely: Lonely::default(),
            nearing: Nearing::default(),
            around: None,
            used_by: UsedBy::default(),
            deciding: Deciding::new(cx),
            playing: Playing::default(),
            motions: Motions::default(),
            by_hand: ByHand::new(cx),
            breaking: Breaking::default(),
            fixings: Fixings::default(),
            scripting: Scripting::default(),
            changing: Changing::new(cx),
            look_kept: KeptLook::default(),
            stacking: Stacking::new(cx),
            giving: Giving::default(),
            texturing: Texturing::new(window, cx),
            zoning: Zoning::default(),
            choosing: Choosing::new(cx),
            looking: Looking::default(),
            keeping: Keeping::default(),
            knowing: Knowing::new(cx),
            limiting: Limiting::new(cx),
            eyeing: Eyeing::new(window, cx),
            pixels: Seeing::default(),
            marking: Marking::default(),
            sizing: Sizing::new(cx),
            scaling: Scaling::new(window, cx),
            comparing: Comparing::new(cx),
            guesting: Guesting::default(),
            placing: Placing::default(),
            referring: Referring::new(window, cx),
            bar_menu: Self::new_bar_menu(window, cx),
            click: None,
            asked: None,
            outlined: (Vec::new(), 0.0),
            pointed: (Vec::new(), 0.0),
            focus,
            fields: cx.focus_handle(),
            now: cx.background_executor().now(),
            beat: None,
            timing: Timing::default(),
            is_slow: false,
            is_framed: false,
            #[cfg(test)]
            draws: 0,
            #[cfg(test)]
            said: Vec::new(),
            #[cfg(test)]
            coarse: 1,
            #[cfg(test)]
            pictures_take: Duration::ZERO,
            _wake: wake,
        }
    }

    /// `wake` is called in another thread, and tells the window to call [`Self::woken`]. The
    /// pictures are those of the textures.
    pub fn read_with(&mut self, wake: Wake, pictures: Option<Pictures>) {
        self.wake = wake;
        if let Some(pictures) = pictures {
            self.texturing.has_pictures(pictures);
        }
    }

    /// What is asked for from now on is another model of the same tab.
    pub fn expect_another(&mut self) {
        self.is_new = true;
        self.knowing.seek_nothing();
    }

    /// A folder is opened again on this tab. Its model, asked for from now on, is looked at as it
    /// was, and nothing moves.
    pub fn begin(&mut self, tab: Id, mut pose: Pose, cx: &mut Context<Self>) {
        pose.shape(self.pose.aspect());
        pose.share_room(&self.pose);
        self.tab = tab;
        self.pose = pose;
        self.next = None;
        self.is_new = false;
        cx.notify();
    }

    /// Another tab is shown. Its model, asked for from now on, comes back as it was looked at.
    pub fn turn_to(&mut self, tab: Id, pose: Pose) {
        // What is on its way was for the tab before.
        self.lonely.leave();
        self.pose.forget_alone();
        self.breaking.let_go();
        self.pose.gather(false);
        self.zoning.give_up();
        self.choosing.leave();
        self.coming = None;
        self.after = None;
        self.is_new = false;
        if tab != self.tab {
            self.by_hand.leave_tab(self.tab);
        }
        // Its own picture may still be there.
        self.next = (tab != self.tab).then_some((tab, pose));
    }

    /// Whether the picture is still the one of the tab before.
    #[cfg(test)]
    pub fn is_turning(&self) -> bool {
        self.next.is_some()
    }

    /// The model that is there, or asked for, is now the one of another tab: nothing moves. Where it
    /// is looked at from, for both.
    pub fn hand_over(&mut self, to: Id, cx: &mut Context<Self>) -> Pose {
        cx.notify();
        match &mut self.next {
            Some((tab, pose)) => {
                *tab = to;
                pose.clone()
            }
            None => {
                self.tab = to;
                let mut pose = self.pose.clone();
                // The pieces stay with the tab that goes on.
                pose.gather(false);
                pose
            }
        }
    }

    /// The model that was asked for is there, or cannot be: the picture is the one of its tab.
    fn arrive(&mut self, is_same: bool, cx: &mut Context<Self>) {
        let Some((tab, mut pose)) = self.next.take() else {
            return;
        };
        pose.shape(self.pose.aspect());
        pose.share_room(&self.pose);
        if is_same {
            pose.come_from(&self.pose, moment(cx));
        }
        cx.emit(Left {
            tab: mem::replace(&mut self.tab, tab),
            pose: mem::replace(&mut self.pose, pose),
        });
    }

    /// A model was chosen and is being read. The one that is there stays, and so does the one that
    /// was read before and is about to be there: with a key held down, some are seen on the way.
    pub fn expect(&mut self, name: SharedString, cx: &mut Context<Self>) {
        if let Some(coming) = &mut self.coming {
            coming.is_last = false;
        }
        self.after = None;
        self.zoning.give_up();
        self.choosing.leave();
        self.deciding.leave();
        self.stop_playing(cx);
        self.leave_motions(cx);
        // What is in the picture stays until the other model is there, which lets go of it.
        self.breaking.give_up();
        self.measure(&name, cx);
        self.name = name;
        self.is_gone = false;
        match &self.waiting {
            Some(waiting) if waiting.is_late => cx.notify(),
            Some(_) => {}
            None => self.waiting = Some(Self::wait(cx)),
        }
    }

    fn wait(cx: &mut Context<Self>) -> Waiting {
        let timer = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(LATE).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                if let Some(waiting) = &mut view.waiting {
                    waiting.is_late = true;
                    view.page = None;
                    cx.notify();
                }
            });
        });
        Waiting {
            is_late: false,
            _timer: timer,
        }
    }

    /// Shows a model that was read, once the card has it. One that was not [expected](Self::expect)
    /// is the one of the picture, whose file changed: it takes its place, and nothing is said.
    pub fn show(&mut self, model: Model, cx: &mut Context<Self>) {
        let Some(bounds) = (*model.ready).as_ref().bounds else {
            return self.tell(Page::nothing(&model), cx);
        };
        let is_same = |coming: &Coming| coming.model.file == model.file;
        self.timing.comes(&model);
        self.after = None;
        let is_read_again = self.shown.as_ref().map(Model::read_id) != Some(model.read_id());
        if is_read_again {
            self.zoning.give_up();
        }
        if self.is_setting_moved() && self.coming.as_ref().is_some_and(is_same) {
            // Each shape of a hand that goes on is seen, or none would be.
            self.after = Some(model);
        } else if !is_read_again {
            // It was left, then chosen again, or it is in both tabs.
            self.coming = None;
            self.waiting = None;
            self.is_new = false;
            self.is_gone = false;
            let is_there = self.next.is_none();
            self.arrive(true, cx);
            self.frame(bounds, &model, (false, is_there), cx);
            cx.notify();
        } else if self.has_zones_first(&model, cx) {
            self.measure(&model.name, cx);
        } else {
            self.measure(&model.name, cx);
            self.coming = Some(Coming {
                model,
                is_last: true,
            });
        }
        self.advance(cx);
    }

    /// Frames the model that is there from now on, if it is not the one the pose is of. A hand that
    /// changes its settings keeps what it looks at. One that the project corrects otherwise goes to its
    /// new size when it `is_there`, in the picture of this tab.
    fn frame(
        &mut self,
        bounds: Bounds3,
        model: &Model,
        (is_by_hand, is_there): (bool, bool),
        cx: &App,
    ) {
        let (bounds, factor) = Tried::on(self.sizing.tried.as_ref(), bounds, model);
        let is_tried = factor != model.factor();
        let is_same = self.pose.file == model.file;
        let before = self.pose.factor.filter(|_| is_same && !self.is_new);
        if let Some(before) = before.filter(|before| *before != factor) {
            if is_there && self.sizing.is_sent() {
                // It was read before the size that it is going to was written.
                return;
            }
            let by = (factor / before) as f32;
            match is_there {
                true => self.grow(bounds, factor, cx),
                false => {
                    self.pose.rescale(bounds, by);
                    self.pose.factor = Some(factor);
                }
            }
            self.sizing.was_guessed();
            if is_tried {
                self.sizing.guesses();
            }
            return;
        }
        let was_guessed = self.sizing.was_guessed();
        if self.is_new {
            self.pose.show(bounds);
        } else if *self.pose.bounds() != bounds {
            match is_same {
                // It is on its way there, or is there already.
                true if was_guessed => self.pose.stay(bounds),
                true if is_by_hand => self.pose.hold(bounds),
                true => self.pose.reshape(bounds),
                false => self.pose.show(bounds),
            }
        }
        self.pose.file = model.file.clone();
        self.pose.factor = Some(factor);
        if is_tried {
            self.sizing.guesses();
        }
    }

    /// Says over the picture that its file is not there any more. Whether there is a picture of it.
    pub fn say_gone(&mut self, cx: &mut Context<Self>) -> bool {
        // While another one is waited for, the picture is not the one of this file.
        let is_there = self.shown.is_some() && self.waiting.is_none();
        self.is_gone |= is_there;
        // The model of the value that was let go does not come either.
        self.forget_held_moment();
        cx.notify();
        is_there
    }

    /// Shows a page in place of the picture.
    pub fn tell(&mut self, page: Page, cx: &mut Context<Self>) {
        self.arrive(false, cx);
        self.empty(cx);
        self.page = Some(page);
    }

    /// Nothing is there any more, and the library is shown.
    pub fn clear(&mut self, library: &Pose, cx: &mut Context<Self>) {
        self.next = None;
        self.is_new = true;
        if self.tab != LIBRARY {
            self.tab = LIBRARY;
            self.pose = library.clone();
        }
        self.run_ends(cx);
        self.empty(cx);
        self.guesting.leave();
        if let Some(card) = &mut self.card {
            card.forget_guest(cx);
        }
        self.trials.forget();
        self.knowing.seek_nothing();
        self.scripting.leave();
        self.eyeing.leave();
        self.scaling.leave();
        self.limiting.leave(cx);
        self.placing.leave();
        self.referring.leave();
        self.pixels = Seeing::default();
        self.leave_folder();
        self.beat = None;
    }

    fn empty(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        self.coming = None;
        self.after = None;
        self.waiting = None;
        self.page = None;
        self.is_gone = false;
        self.lonely.leave();
        self.pose.forget_alone();
        // After it: what is alone keeps the camera that stepped back for the pieces.
        self.pieces_leave(false, cx);
        self.parts = KeptParts::default();
        // It would hold the looks of a model that is not there.
        self.look_kept = KeptLook::default();
        self.stacking.leave();
        self.by_hand.leave();
        self.giving.leave();
        self.keeping = Keeping::default();
        self.sizing.leave();
        self.knowing.leave();
        self.trials.leave();
        self.zoning.give_up();
        self.choosing.leave();
        self.comparing.release();
        self.outlined.0.clear();
        self.pointed.0.clear();
        self.marking.leave();
        self.fixings.leave();
        self.click = None;
        self.advance(cx);
        cx.notify();
    }

    /// Goes on toward the model that has to be there: sends it if the card does not have it, else
    /// shows it. Of no effect while there is no device: the window is drawn again with the next one.
    fn advance(&mut self, cx: &mut Context<Self>) {
        let current = (self.current)().filter(|shared| !shared.is_lost());
        if (self.card.as_ref()).is_some_and(|card| !card.is(current.as_deref())) {
            // Before a new device is made: nothing may hold the old one.
            self.loses(moment(cx).now, cx);
        }
        if let Some(shared) = &current {
            self.is_drawn_by(shared.without_vulkan(), cx);
        }
        if self.losing.is_given_up() {
            // The panel, the texts and the keys go on with the model that is wanted.
            if let Some(coming) = self.coming.take() {
                let bounds = (*coming.model.ready).as_ref().bounds;
                self.comes(coming, bounds, cx);
            }
            return;
        }
        let Some(shared) = current else { return };
        // The one it will be seen with.
        let pose = match &self.next {
            Some((_, pose)) if self.coming.is_some() => pose,
            _ => &self.pose,
        };
        let light = pose.light(moment(cx).now);
        let has_sizes = pose.has_sizes();
        let ground = pose.ground();
        let is_held = self.is_setting_moved();
        let guest = self.guesting.wanted();
        let pieces = self.pieces_wanted();
        let card = self
            .card
            .get_or_insert_with(|| Card::new(shared, self.wake.clone()));
        let coming = self.coming.as_ref().map(|coming| &coming.model);
        let Some(model) = coming.or(self.shown.as_ref()) else {
            return card.want(None, None, guest);
        };
        card.want(Some(model.id()), pieces, guest);
        let bounds = (*model.ready).as_ref().bounds;
        // The one that is there may be on its way to another size.
        let standing = match &self.coming {
            Some(_) => {
                let tried = self.sizing.tried.as_ref();
                bounds.map(|bounds| Tried::on(tried, bounds, model).0)
            }
            None => bounds.map(|_| *self.pose.bounds()),
        };
        // On the ground that the model will have: only a hand on a setting keeps the one of before.
        let is_by_hand = self.shown.as_ref().is_some_and(|shown| {
            let (before, with) = (&shown.settings.with, &model.settings.with);
            shown.file == model.file && before != with && before.typed == with.typed
        });
        let keeps_ground = self.coming.is_none() || (is_by_hand && self.next.is_none());
        let ground = |bounds: &Bounds3| match keeps_ground {
            true => ground.min(bounds.min.y),
            false => bounds.min.y,
        };
        let beside = standing.filter(|_| has_sizes).map(|bounds| {
            let mut beside = Beside::of(&bounds);
            beside.place.y = ground(&bounds);
            beside
        });
        // What is beside it comes with it: it does not leave, then come back.
        let is_beside = beside.is_none_or(|beside| card.is_beside_known(&beside));
        if !card.has(model.id()) || !is_beside {
            let sent_as = if is_held { As::Held } else { As::Shown };
            let ready = (model.ready.clone(), sent_as);
            card.send(ready, light, beside, Vec::new(), cx);
        } else if let Some(coming) = self.coming.take() {
            self.comes(coming, bounds, cx);
        } else if !self.send_pieces(cx) {
            self.send_guest(cx);
        }
    }

    /// The model that was on its way is there: it takes the place of the one before.
    fn comes(
        &mut self,
        Coming { model, is_last }: Coming,
        bounds: Option<Bounds3>,
        cx: &mut Context<Self>,
    ) {
        if let Some(card) = &mut self.card {
            card.show(model.id(), cx);
        }
        self.comes_alone = self.shown.is_none();
        let places = self.places_file();
        let before = self.shown.take().filter(|shown| shown.file == model.file);
        if before.is_none() {
            // It was a way of looking at the model before.
            self.lonely.leave();
            self.pose.forget_alone();
        }
        let is_other = |it: &Model| it.settings.with != model.settings.with;
        let is_by_hand = before.as_ref().is_some_and(is_other);
        let is_other = |it: &Model| it.settings.with.typed != model.settings.with.typed;
        let is_typed = before.as_ref().is_some_and(is_other);
        // The last model of a script is shown again when the next one is wrong.
        if let Some(before) = before.as_ref().filter(|it| it.id() != model.id())
            && let Some(card) = &mut self.card
        {
            card.forget(before.id(), cx);
        }
        self.pieces_leave(before.is_some(), cx);
        let is_there = before.is_some() && self.next.is_none();
        self.arrive(false, cx);
        if let Some(bounds) = bounds {
            match is_typed && !self.is_new {
                true => self.pose.stay(bounds),
                false => self.frame(bounds, &model, (is_by_hand, is_there), cx),
            }
        }
        self.parts.show(model.parts.clone(), before.is_some());
        (self.trials).show(&model.file, &model.opened, &model.parts);
        // Only a hand on a setting keeps the ground: another variant, another text of the script or
        // the script saved start from the model again.
        let worn = self.trials.worn();
        if !is_by_hand || is_typed || worn != self.grounded_on {
            self.pose.stand_anew();
        }
        self.grounded_on = worn;
        let is_same = before.is_some();
        if !is_same {
            self.comparing.release();
            self.sizing.leave();
        }
        self.outlined.0 = self.parts.pieces();
        self.pointed.0.clear();
        self.marking.leave();
        self.zoning.is_worn_still = false;
        self.changing.pointed = None;
        self.click = None;
        // Another one was chosen since: it is framed too.
        self.is_new &= !is_last;
        self.shown = Some(model);
        self.know(is_same, cx);
        self.page = None;
        self.is_gone = false;
        // Another one was chosen since: it has its own time before it is late.
        let waiting = self.waiting.take().filter(|_| !is_last);
        self.waiting = waiting.map(|_| Self::wait(cx));
        // A movement is of the model it was noted with: another value of a setting stops it.
        self.stop_motion(cx);
        // What was pointed at was given back with the model before.
        match is_same {
            true => {
                self.try_again(cx);
                self.follow_alone(cx);
                // Its script may ask for other places now.
                self.by_hand.is_due = true;
                self.scripting.is_due |= self.places_file() != places;
            }
            false => {
                self.shut_textures(cx);
                self.stacking.leave();
                self.deciding.let_go();
                self.sections.let_go();
                self.fixings.leave();
                self.stop_playing(cx);
                self.leave_motions(cx);
                self.by_hand.leave();
                // What was read before it was there is without its places.
                self.scripting.is_due = true;
                self.giving.leave();
                self.keeping = Keeping::default();
            }
        }
        cx.notify();
        if let Some(model) = self.after.take() {
            let is_last = true;
            self.coming = Some(Coming { model, is_last });
            self.advance(cx);
        }
    }

    /// A sending has ended, well or not.
    pub fn sent(&mut self, id: u64, sent: Sent, cx: &mut Context<Self>) {
        let Some(card) = &mut self.card else { return };
        let is_guest = sent.is_guest();
        if !is_guest {
            self.timing.sent(id, sent.took());
        }
        if let Err(error) = card.receive(id, sent, cx) {
            if card.is_lost() {
                self.loses(moment(cx).now, cx);
            } else {
                self.not_sent(id, is_guest, &error, cx);
            }
        }
        self.forget_late_pieces(id, cx);
        self.guest_is_there(cx);
        if self.guesting.wanted().is_none()
            && let Some(card) = &mut self.card
        {
            card.forget_guest(cx);
        }
        self.advance(cx);
        cx.notify();
    }

    fn not_sent(&mut self, id: u64, is_guest: bool, error: &Error, cx: &mut Context<Self>) {
        if is_guest {
            self.guest_not_sent(id, error, cx);
            return;
        }
        if self.pieces_not_sent(id, error, cx) {
            return;
        }
        // Another one was chosen since: nobody waits for this one.
        self.coming.take_if(|coming| !coming.is_last);
        let coming = self.coming.as_ref().map(|coming| &coming.model);
        let model = coming.or(self.shown.as_ref()).filter(|it| it.id() == id);
        let Some(model) = model.cloned() else { return };
        let is_moved = self.is_setting_moved();
        if matches!(error, Error::Memory(_))
            && let Some(card) = &mut self.card
        {
            // It may fit alone: the models seen leave first, then the one that is shown.
            let shown = self.shown.as_ref().map(Model::id);
            let before = card.make_room(shown);
            if !before.is_empty() {
                if self.coming.is_some() && shown.is_some_and(|shown| !card.has(shown)) {
                    self.shown = None;
                }
                let pose = self.next.as_ref().map_or(&self.pose, |(_, pose)| pose);
                let light = pose.light(moment(cx).now);
                let sent_as = match is_moved {
                    true => As::Held,
                    false => As::Shown,
                };
                let ready = (model.ready, sent_as);
                return card.send(ready, light, None, before, cx);
            }
        }
        self.tell(Page::of_device(&model, error), cx);
    }

    /// Measures how long the interface stops until the model is there, if it is asked for.
    fn measure(&mut self, name: &SharedString, cx: &mut Context<Self>) {
        if let Some(beat) = &mut self.beat {
            return beat.go_on(name.clone());
        }
        if !is_measured() {
            return;
        }
        self.beat = Some(Beat::of(name.clone()));
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(PERIOD).await;
                let is_over = view.update(cx, |view, _| {
                    let Some(beat) = &mut view.beat else {
                        return true;
                    };
                    let Some(what) = beat.beat(Instant::now()) else {
                        return false;
                    };
                    message_line("interface", None, None, &what);
                    view.beat = None;
                    true
                });
                // The view may be closed.
                if is_over.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn tab(&self) -> Id {
        self.tab
    }

    pub fn told(&self) -> Option<&Page> {
        self.page.as_ref()
    }

    pub fn shown(&self) -> Option<&Model> {
        self.shown.as_ref()
    }

    /// The name of the model in the picture while the next one is made.
    pub fn name_before(&self) -> Option<&SharedString> {
        let shown = self.waiting.as_ref().and(self.shown.as_ref());
        shown.map(|model| &model.name)
    }

    #[cfg(test)]
    pub fn is_gone(&self) -> bool {
        self.is_gone
    }

    /// Where the picture is in the window.
    #[cfg(test)]
    pub fn picture(&self) -> Bounds<Pixels> {
        self.hand.picture
    }

    #[cfg(test)]
    pub fn card(&self) -> Option<&Card> {
        self.card.as_ref()
    }

    /// Whether the model that comes is said, and the picture dimmed.
    fn is_late(&self) -> bool {
        self.waiting.as_ref().is_some_and(|waiting| waiting.is_late)
    }

    /// Sends everything to the device again. Some drivers lose what a card holds while the machine
    /// sleeps and say nothing; and a device that is lost is only noticed by drawing.
    pub fn start_again(&mut self, cx: &mut Context<Self>) {
        self.losing = Losing::default();
        if let Some(card) = self.card.take() {
            card.leave(cx);
        }
        cx.notify();
    }

    pub fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        if matches!(act, Act::Centre | Act::Look(_)) {
            self.frame_alone_now();
        }
        let was = self.lit_near();
        self.pose.act(act, act.duration(), moment(cx));
        if matches!(act, Act::Turn(..) | Act::Move(..) | Act::Closer { .. }) {
            self.stay_lit(was, cx);
        }
        cx.notify();
    }

    /// Whether the keys are for a field of the bar or of the panel.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        // The context of every field of GPUI Kit, as that of the number of a slider.
        let is_field = || window.context_stack().iter().any(|it| it.contains("Input"));
        self.focus.contains_focused(window, cx) && is_field()
            || self.fields.contains_focused(window, cx)
            || self.panel.is_typed(window, cx)
            || self.deciding.is_typed(window, cx)
            || self.by_hand.is_typed(window, cx)
            || self.scripting.has_keys(window, cx)
            || self.changing.is_typed(window, cx)
            || self.texturing.is_typed(window, cx)
            || self.choosing.is_typed(window, cx)
            || self.zoning.is_naming()
            || self.limiting.is_typed(window, cx)
            || self.referring.is_typed(window, cx)
            || self.sizing.is_typed(window, cx)
            || self.scaling.is_typed(window, cx)
    }

    /// A key that is not one of the picture goes on to who wants it.
    pub fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if keys_held(cx) {
            return;
        }
        // The field of a long list takes its letters itself, once they go on.
        if !self.is_typed(window, cx) && self.is_typed_in_put_list(&event.keystroke) {
            return cx.stop_propagation();
        }
        if self.limits_key(&event.keystroke, window, cx) {
            return cx.stop_propagation();
        }
        if self.sizes_key(&event.keystroke, false, window, cx) {
            return cx.stop_propagation();
        }
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if is_escape && self.giving.is_taking() && !self.is_typed(window, cx) {
            self.take_nothing(cx);
            return cx.stop_propagation();
        }
        if is_escape && self.moved_by().is_some() && !self.is_typed(window, cx) {
            self.stop_motion(cx);
            return cx.stop_propagation();
        }
        if is_escape
            && !self.is_typed(window, cx)
            && (self.let_go_of_piece(cx) || !self.is_piece_held() && self.let_go_of_fixing(cx))
        {
            return cx.stop_propagation();
        }
        if self.shown.is_none() {
            // There may be its script, with nothing behind.
            let is_plain = !event.keystroke.modifiers.modified();
            if !is_plain || !self.has_panel() || self.is_typed(window, cx) {
                return;
            }
            match event.keystroke.key.as_str() {
                "escape" => self.turn_side(false, false, window, cx),
                "p" => self.turn_panel(false, cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        if !self.is_typed(window, cx) && self.paste_reference(&event.keystroke, cx) {
            return cx.stop_propagation();
        }
        if !self.is_typed(window, cx) && self.place_key(event, window, cx) {
            return cx.stop_propagation();
        }
        if self.panel_key(&event.keystroke, window, cx) {
            return cx.stop_propagation();
        }
        if self.is_typed(window, cx) {
            return;
        }
        if self.before_key(event, window, cx) {
            return cx.stop_propagation();
        }
        if self.reference_key(event, window, cx) {
            return cx.stop_propagation();
        }
        if self.eyes_key(&event.keystroke, window, cx) {
            return cx.stop_propagation();
        }
        if self.pixels_key(&event.keystroke, cx) || self.marks_key(&event.keystroke, cx) {
            return cx.stop_propagation();
        }
        if self.pieces_key(&event.keystroke, cx) {
            return cx.stop_propagation();
        }
        if !event.keystroke.modifiers.modified() && self.guest_key(&event.keystroke.key, cx) {
            return cx.stop_propagation();
        }
        if let Some(act) = controls::of_key(&event.keystroke) {
            cx.stop_propagation();
            self.act(act, cx);
        }
    }

    fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // What is not there is not moved: it may come, and is then as it was left.
        if self.shown.is_none() {
            return;
        }
        let held = event.modifiers;
        let is_brush = event.button == MouseButton::Left && !held.shift && !held.control;
        if is_brush && self.press_brush(event.position, held.alt, cx) {
            return cx.notify();
        }
        // Beside the pieces, it is for the camera, or for the light with Ctrl.
        let is_for_a_piece = event.button == MouseButton::Left && !held.shift;
        if is_for_a_piece && self.press_piece(event.position, (held.control, held.alt), cx) {
            return cx.notify();
        }
        if !self.press_reference(event.button, event.position) {
            self.hand.press(event, &mut self.pose, moment(cx));
        }
        cx.notify();
    }

    fn follow(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_held = event.pressed_button == Some(MouseButton::Left);
        if self.drag_brush(event.position, is_held, cx) || self.follow_piece(event, cx) {
            return cx.notify();
        }
        if !self.drag_reference(event, cx) {
            let was = self.lit_near();
            self.hand.follow(event, &mut self.pose, moment(cx));
            self.stay_lit(was, cx);
        }
        cx.notify();
    }

    fn release(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.lift_brush() || self.let_piece_go(cx) || self.drop_reference() {
            return cx.notify();
        }
        if let Some(click) = self.hand.release(event) {
            match self.choosing.is_open() {
                true => self.click_zone(&click, cx),
                // A mark is over the model: the card knows nothing of it.
                false => match self.mark_at(click.at) {
                    Some(row) if click.how == How::Alone && self.choose_fixing(row, cx) => {}
                    Some(row) => self.choose_mark(row, click.how, cx),
                    None => self.click = Some(click),
                },
            }
        }
        cx.notify();
    }

    /// Looks, at each image, whether the card says what is under a click.
    fn hear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = &mut self.card else { return };
        let answer = card.answer();
        if card.is_asked() {
            cx.on_next_frame(window, Self::hear);
        }
        // Without it, nothing wakes the window for the next image.
        cx.notify();
        let Some((answer, click)) = answer else {
            return;
        };
        let camera = self.pose.camera(moment(cx).now);
        let is_shown = self.is_shown_as(answer.model);
        // Not the one of the picture: a model that glides is still seen from the same place.
        let is_same = self.asked.is_some_and(|(asked, _)| asked == camera);
        if !is_shown || !is_same {
            return;
        }
        let piece = answer.piece.map(|piece| self.parts.tree().known(piece));
        if self.giving.is_taking() {
            if let Some(piece) = piece {
                self.give_to_piece(piece, cx);
            }
            return;
        }
        if piece.is_none() && click.is_double && click.how == How::Alone {
            return self.act(Act::Centre, cx);
        }
        let broken = piece.zip(answer.broken).filter(|_| {
            let is_alone = click.how == How::Alone;
            is_alone && self.is_in_pieces(answer.model)
        });
        match broken {
            Some((piece, number)) => self.click_piece(piece, number, cx),
            None => self.parts.click(piece, click.how),
        }
        self.chose_by_hand(cx);
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.shown.is_none() || self.scroll_reference(event, cx) {
            return;
        }
        // From the middle of the model that is under the pointer.
        let is_on_guest = self.is_on_guest(event.position.x, self.hand.picture);
        let aside = self.cut().map_or(0.0, |cut| match is_on_guest {
            true => cut.guest,
            false => cut.host,
        });
        let was = self.lit_near();
        self.hand.scroll(event, &mut self.pose, aside, moment(cx));
        self.stay_lit(was, cx);
        cx.notify();
    }

    /// What the bar does with the width that the last image gave to the picture.
    fn folded(&self) -> Folded {
        Folded::of(self.hand.picture.size.width.into())
    }

    /// Finds where the camera is for this image, and lays out what is over the picture.
    fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Laid {
        // What the panel holds was laid out by the height the picture had.
        let is_as_high = bounds.size.height == self.hand.picture.size.height;
        if !is_as_high || Folded::of(bounds.size.width.into()) != self.folded() {
            window.request_animation_frame();
        }
        self.hand.picture = bounds;
        self.now = moment(cx).now;
        let (width, height) = pixels(bounds, window);
        if width > 0 && height > 0 {
            // As `ka render` does for a picture of that size.
            self.pose.shape(width as f32 / height as f32);
            let was_moving = self.pose.is_moving(self.now);
            let taken = self.taken(window) / f32::from(bounds.size.height);
            let taken = self.leave_to_reference(taken, cx);
            self.seat_guest(taken, cx);
            match (mem::take(&mut self.comes_alone), self.has_turned()) {
                (true, _) => self.pose.come_beside(taken),
                (false, true) => self.pose.slide_room(taken, moment(cx)),
                (false, false) => self.pose.leave_room(taken, moment(cx)),
            }
            self.go_to_reference(cx);
            if !was_moving && self.pose.is_moving(self.now) {
                window.request_animation_frame();
            }
            if self.follow_camera() {
                // What it is lined up with was taken before this image.
                window.request_animation_frame();
            }
        }
        // The sizes of a model that is not in the picture are not said.
        let is_there = (self.shown.as_ref().zip(self.card.as_ref()))
            .is_some_and(|(model, card)| card.has(model.id()));
        let beside = self.pose.beside(self.now).filter(|_| is_there);
        let overlay = beside.map(|beside| {
            let (camera, across) = self.pose.seen(self.now);
            let taken = self.taken(window);
            let numbers = self.numbers_in_place(cx);
            let own = self.pose.bounds_now(self.now);
            let sizes = (&own, &beside);
            let framing = |aside| Framing::new((camera, across + aside), bounds.size, taken);
            let Some(cut) = self.cut() else {
                let framing = framing(0.0);
                let own = Overlay::new(&framing, sizes, numbers.as_ref(), bounds, window, cx);
                return vec![own];
            };
            let whole = f32::from(bounds.size.width);
            let line = whole * cut.line;
            let host = framing(cut.host).without_reference(1.0 - cut.there);
            let host = if cut.apart > 0.0 {
                host.within([0.0, line])
            } else {
                host
            };
            let own = Overlay::new(&host, sizes, numbers.as_ref(), bounds, window, cx);
            // One over the other, the lines of both would be mixed.
            let theirs = Beside {
                shown: beside.shown * cut.there * cut.apart,
                ..beside
            };
            let guest = framing(cut.guest).without_reference(0.0);
            let guest = guest.within([line, whole - taken]);
            let guest = self
                .guest_bounds()
                .map(|bound| Overlay::new(&guest, (&bound, &theirs), None, bounds, window, cx));
            [own].into_iter().chain(guest).collect()
        });
        let marks = self.lay_marks(bounds, window, cx);
        let pieces = [
            self.lay_carriers(bounds, window),
            self.lay_piece(bounds, window),
            self.lay_shapes(bounds, window),
        ];
        let sweep = self.lay_swept(bounds, window);
        let ring = self.lay_ring(bounds, window);
        let guides = self.lay_guides(bounds, window, cx);
        (
            overlay.unwrap_or_default(),
            pieces,
            marks,
            sweep,
            ring,
            guides,
        )
    }

    /// Shows the picture, drawn first if it is not the one that is there.
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let is_framed = mem::take(&mut self.is_framed);
        if self.waiting.is_none()
            && self.coming.is_none()
            && let Some(beat) = &mut self.beat
        {
            beat.is_over = true;
        }
        // Once the device is replaced, the window draws everything again, this view included.
        self.advance(cx);
        let cut = self.cut();
        let seen = self.pose.seen(self.now);
        let part = self.guest_part(cut, seen.1);
        let growth = self.growth(self.now);
        let (breaking, are_pieces_moved) = self.pieces_asked();
        self.pose_card();
        let is_moved = self.is_setting_moved()
            || self.is_motion_played()
            || self.is_moment_held()
            || self.is_piece_moved()
            || are_pieces_moved;
        let Some(id) = self.scene_drawn() else { return };
        let Some(card) = &mut self.card else { return };
        if !card.has(id) {
            return;
        }
        card.hold(id, is_moved);
        let looks = match self.comparing.is_on() {
            true => self.trials.as_opened(),
            false => self.choosing.looks().or_else(|| self.trials.looks()),
        };
        let looks = looks.filter(|_| !self.zoning.is_worn_still).cloned();
        let looks = looks.map(|looks| self.seen_alone(looks));
        let looks = looks.map(|looks| match self.comparing.is_on() {
            true => looks,
            false => self.met_looks(looks),
        });
        let (Some(model), Some(card)) = (&self.shown, &mut self.card) else {
            return;
        };
        if let Some(looks) = &looks {
            let dressed = card.dress(id, self.folder.as_ref(), looks);
            let troubles = self.texturing.troubles(dressed.wrong);
            let missing = self.stacking.troubles(&model.file, dressed.missing);
            for trouble in troubles.into_iter().chain(missing) {
                cx.emit(trouble);
            }
        }
        self.dress_guest();
        let (Some(model), Some(card)) = (&self.shown, &mut self.card) else {
            return;
        };

        let (width, height) = pixels(bounds, window);
        if width == 0 || height == 0 {
            return;
        }
        #[cfg(test)]
        let (width, height) = (width.div_ceil(self.coarse), height.div_ceil(self.coarse));
        let mut request = Request::new(seen.0, width, height);
        request.aside = seen.1 + cut.map_or(0.0, |cut| cut.host);
        request.light = self.pose.light(self.now);
        request.inside = self.pose.inside(self.now);
        request.textures = self.pixels.seen();
        request.growth = growth;
        request.breaking = breaking;
        // In the space of the model that is drawn, which may be on its way to another size.
        let ground = self.pose.ground() - growth.to.y;
        request.ground = Some(growth.from.y + ground / growth.by);
        request.beside = self.pose.beside(self.now).and_then(|it| {
            if card.has_beside(&it) {
                return Some(it);
            }
            // It stays where it stands as the model grows, whatever the place it was made for.
            let there = card.last_beside().filter(|there| {
                let is_growing = self.pose.is_growing();
                is_growing && there.reference == it.reference
            })?;
            request.growth.apart = it.place - there.place;
            Some(Beside {
                shown: it.shown,
                ..there
            })
        });
        if let Some(cut) = cut {
            // The guest is what tells the size.
            request.beside = request.beside.filter(|_| cut.there < 1.0).map(|it| Beside {
                shown: it.shown * (1.0 - cut.there),
                ..it
            });
        }
        let marked = |(pieces, shown): &(Vec<PieceKey>, f32)| {
            let is_there = *shown > 0.0 && !pieces.is_empty();
            is_there.then(|| Marked {
                pieces: pieces.clone(),
                shown: *shown,
            })
        };
        let (chosen, pointed) = (marked(&self.outlined), marked(&self.pointed));
        let mut outline = Outline::default();
        if chosen.is_some() || pointed.is_some() {
            outline.scale = window.scale_factor();
        }
        outline.chosen = chosen.unwrap_or_default();
        outline.pointed = pointed.unwrap_or_default();
        if let Some(cut) = cut {
            // The guest is only looked at.
            let line = bounds.left() + bounds.size.width * cut.line;
            self.click.take_if(|click| click.at.x >= line);
        }
        let mut painted = Ok(());
        // The window draws before it reads each key that waits, and shows none of these images: a slow picture
        // would make the keys wait for pictures nobody sees. They are taken together, and the picture waits for
        // an image that is shown.
        let is_held_back = self.is_slow && !is_framed;
        if !is_held_back && card.is_new(id, &request, &outline, part) {
            let start = Instant::now();
            let drawn = card.draw(id, &request, &outline, part, window);
            let took = start.elapsed();
            // A card of a test draws at once: how long it takes is said.
            #[cfg(test)]
            let took = {
                let _ = took;
                self.pictures_take
            };
            self.is_slow = took > SLOW;
            painted = drawn.map(|measuring| {
                self.losing.draws(self.now);
                if let Some(beat) = &mut self.beat {
                    beat.leave_out(measuring);
                }
                self.timing.drawn(id);
            });
            #[cfg(test)]
            {
                self.draws += 1;
            }
        } else if !is_held_back {
            card.go_on(id, &request, part);
        }
        if painted.is_ok() && (is_held_back || card.is_unfinished()) {
            // The light of a large model takes several images, and a picture held back is drawn in the next.
            cx.on_next_frame(window, |view, _, cx| {
                view.is_framed = true;
                cx.notify();
            });
        }
        if painted.is_ok()
            && !card.is_asked()
            && let Some(click) = self.click.take()
        {
            let from = click.at - bounds.origin;
            let at = [
                from.x / bounds.size.width * width as f32,
                from.y / bounds.size.height * height as f32,
            ];
            let camera = self.pose.camera(self.now);
            match self.asked {
                // The second of two clicks is for what was under the first one, which the model may
                // be leaving.
                Some((asked, seen)) if click.is_double && asked == camera => {
                    (request.camera, request.aside) = seen;
                }
                _ => self.asked = Some((camera, (seen.0, request.aside))),
            }
            card.ask(id, &request, at, click);
            cx.on_next_frame(window, Self::hear);
        }
        if let Err(reason) = painted.and_then(|()| card.paint(window, bounds)) {
            // A lost device draws again once it is replaced.
            if card.is_lost() {
                return;
            }
            let page = Page::not_drawn(model, &reason, false);
            // The words around the picture are already laid out for this frame.
            let view = cx.entity();
            window.defer(cx, move |_, cx| {
                view.update(cx, |view, cx| view.tell(page, cx))
            });
        }
    }
}

impl ModelView {
    /// Takes the keyboard back once what had it, of the view, is not drawn any more, as a line whose
    /// click shows something else: the keys would go to nobody.
    fn settle_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        // It was drawn in the image before.
        let had = window.focused(cx);
        let Some(had) = had.filter(|had| self.focus.contains(had, window)) else {
            return;
        };
        // Once this image is made. No listener of the focus says it: in a window that is behind, or once
        // what had the keyboard is forgotten, none is called.
        cx.defer_in(window, move |view, window, cx| {
            // What was given the keyboard since is only drawn in the next image.
            let now = window.focused(cx);
            if now.is_none_or(|now| now == had && !had.is_rendered(window)) {
                window.focus(&view.focus, cx);
            }
        });
    }
}

impl Render for ModelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let view = cx.entity();
        self.settle_guest(cx);
        self.settle_reference(window, cx);
        self.settle_playing(cx);
        self.settle_motions(cx);
        self.settle_by_hand(window, cx);
        let now = moment(cx).now;
        if self.pose.is_moving(now) || self.guesting.is_moving(now) {
            window.request_animation_frame();
        }
        let is_painting = self.choosing.is_painting();
        let is_held = self.hand.is_holding()
            || self.is_dragging_reference()
            || self.is_piece_held()
            || is_painting;
        self.trials.settle();
        self.settle_zones(cx);
        self.settle_pieces(window, cx);
        self.settle_piece(window, cx);
        self.settle_gaps(cx);
        self.pose.end_growth(moment(cx));
        self.settle_known();
        self.settle_sought(window, cx);
        self.settle_keys(window, cx);
        if !self.is_setting_moved() && !self.comparing.is_on() {
            self.pose.step_back(moment(cx));
        }
        let is_outlined = self.parts.on().is_some() && !self.changing.is_judged;
        // What is taken is not judged with a line around it.
        let is_outlined = is_outlined && !self.choosing.is_open() && !self.breaking.has_piece();
        self.outlined.1 = fade("outlined", is_outlined, HOVER, window, cx);
        let is_pointed = self.point_taker()
            || self.point(window)
            || self.point_fixing()
            || self.point_from_text(window, cx);
        self.pointed.1 = fade("pointed", is_pointed, HOVER, window, cx);
        self.compare(window, cx);
        // Nothing is around what is compared.
        if self.comparing.is_on() {
            (self.outlined.1, self.pointed.1) = (0.0, 0.0);
        }
        self.settle_marks(window, cx);
        let hidden = self.all_hidden(window, cx);
        let alone = self.alone_line(window, cx);
        let roofed = self.under_line(window, cx);
        let not_there = self.lost_card(window, cx);
        let unmet = self.unmet(cx);
        let strange = self.strange_card(window, cx);
        let moved = self.moved_card(window, cx);
        let disputed = self.disputed_card(window, cx);
        // Where the pointer is, or among the messages.
        let (told_over, told) = match self.told_over(window, cx) {
            Some((true, told)) => (None, Some(told)),
            told => (told.map(|(_, told)| told), None),
        };
        let met = self.met_card(window, cx);
        let (panel, covered) = self.panel(window, cx);
        self.settle_fixings(window, cx);
        let before = self.before_button(window, cx);
        let pieces = self.pieces_button(window, cx);
        let reference_over = self.reference_over(window, cx);
        let guest_over = self.guest_over(window, cx);
        let zone_over = self.zone_over(window, cx);
        let drop_place = self.drop_place(window, cx);
        let compare = self.compare_button(cx);
        let extras = Extras {
            eyes: self.eyes_in_bar(),
            place: self.place_button(window, cx),
            keep: self.eye_keep(window, cx),
            asked: self.eye_name(cx),
            before,
            pieces,
            keep_pixels: self.pixels_keep(window, cx),
            pixels: self.pixels_button(cx),
            points: self.marks_button(cx),
            compare,
            references: self.references_in_bar(),
            is_referring: self.laying().is_some(),
            reference: self.reference_line(window, cx),
            is_comparing: self.guesting.is_on(),
            guest: self.guest_row(window, cx).into_any_element(),
            is_sizing: self.scaling.is_open(),
            sizing: self.size_row(window, cx),
            more: self.more_in_bar(cx),
            copy: self.command_in_bar(cx),
        };
        let prepare = {
            let view = view.clone();
            move |bounds, window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| this.prepare(bounds, window, cx))
            }
        };
        let picture = canvas(prepare, {
            let view = view.clone();
            move |bounds, laid: Laid, window, cx| {
                let (overlays, pieces, marks, sweep, ring, guides) = laid;
                view.update(cx, |this, cx| {
                    this.paint(bounds, window, cx);
                    this.wait_for_layers(window, cx);
                });
                #[cfg(test)]
                view.update(cx, |this, _| {
                    let said = overlays.iter().flat_map(|overlay| overlay.said.clone());
                    this.said = said.collect();
                });
                for overlay in overlays {
                    overlay.paint(bounds, window, cx);
                }
                for piece in pieces.into_iter().flatten() {
                    piece.paint(bounds, window);
                }
                if let Some(marks) = marks {
                    marks.paint(bounds, window, cx);
                }
                if let Some(sweep) = sweep {
                    sweep.paint(bounds, window);
                }
                if let Some(ring) = ring {
                    ring.paint(bounds, window);
                }
                if let Some(guides) = guides {
                    guides.paint(bounds, window, cx);
                }
                end_gestures(view.clone(), window);
                if is_held {
                    follow_everywhere(view, window);
                }
            }
        });
        let has_keys = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let ring = fade("picture-focus", has_keys, HOVER, window, cx);
        // Nothing comes in the place of a picture that is not tried any more.
        let is_late = self.is_late() && !self.losing.is_given_up();
        let lost = self.lost_page(window, cx);
        let running = self.running_card(window, cx);
        let wrong = self.wrong_card(window, cx);
        // The panel leaves the words over the picture beside it, as it does the model.
        let most = f32::from(self.hand.picture.size.width) - LEAST_WORDS;
        let covered = covered.min(most.max(0.0));
        let is_read = self.has_panel() && self.is_script_side();
        let can_read = self.scripting.has_script() && !is_read;
        let is_told = is_read && self.scripting.is_wrong_told();
        let shown = self.shown.as_ref();
        // Of this model: the one that takes its place is not dimmed, not even for a moment.
        let id = shown.map(Model::id);
        let late = fade(("late", id.unwrap_or(u64::MAX)), is_late, PANEL, window, cx);
        let is_old = self.are_pieces_old(moment(cx).now);
        let old = fade("pieces-old", is_old, PANEL, window, cx);
        // The same as long as something is in the picture: the words then go away by themselves.
        let place = ("coming", u64::from(id.is_some()));
        // Over a picture they are where a run is said: that one can be stopped, and has the name too.
        let is_covered = id.is_some() && self.is_run_said();
        let said = fade(place, is_late && !is_covered, HOVER, window, cx);
        let adrift = self.adrift_card(cx);
        let page = match self.adrift_page(cx) {
            Some(page) => Some(page),
            None => (self.page.as_ref()).map(|page| {
                said::page(page, (can_read, is_told, self.is_behind), cx).into_any_element()
            }),
        };
        let gone = fade("gone-said", self.is_gone, HOVER, window, cx);
        let gone = shown.filter(|_| gone > 0.0).map(|model| {
            let gone_card = match adrift {
                Some(adrift) => adrift,
                None => said::gone(&model.name, cx).into_any_element(),
            };
            div().absolute().inset_0().opacity(gone).child(gone_card)
        });
        let is_said = moved.is_some() || not_there.is_some() || unmet.is_some() || wrong.is_some();
        let is_said = is_said || strange.is_some() || disputed.is_some();
        let notices = is_said.then(|| {
            // No wider than what the panel leaves.
            let cards = div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::SM)
                .children(moved)
                .children(disputed)
                .children(wrong)
                .children(not_there)
                .children(unmet)
                .children(strange);
            let line = div().flex().items_start();
            line.opacity(1.0 - late).child(cards)
        });
        let met = met.map(|met| div().max_w_full().opacity(1.0 - late).child(met));
        let in_the_middle = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(space::SM)
            .children(alone)
            .children(roofed)
            .children(told)
            .children(met);
        // One under the other, however tall each is: none of them is over another one.
        let messages = div()
            .absolute()
            .top(space::MD)
            .left(space::MD)
            .right(space::MD)
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(notices)
            .child(in_the_middle);
        let picture = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
            // Of a button that is released before the next image.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, event, _, cx| view.release(event, cx)),
            )
            .on_scroll(cx.listener(Self::scroll))
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, _, cx| {
                view.look_again(cx);
                view.hover_zone(event.position, cx);
                view.hover_mark(event.position, cx);
                view.hover_piece(event.position, cx);
            }))
            .on_drag_move(
                cx.listener(|view, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    view.carry_reference(event, cx)
                }),
            )
            .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                view.receive_reference(paths, cx);
            }))
            .map(|picture| match (id.is_some(), is_held) {
                (false, _) => picture,
                (true, _) if self.holds_reference() => picture.bg(rgb(STUDIO)).cursor_move(),
                (true, true) if !is_painting => picture.bg(rgb(STUDIO)).cursor_grabbing(),
                (true, _) if self.giving.is_taking() || self.choosing.is_open() => {
                    picture.bg(rgb(STUDIO)).cursor_crosshair()
                }
                (true, _) if self.is_over_piece() => picture.bg(rgb(STUDIO)).cursor_move(),
                (true, _) => picture.bg(rgb(STUDIO)).cursor_grab(),
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(1.0 - (1.0 - DIMMED) * late.max(old))
                    .child(picture.size_full()),
            )
            .children(reference_over)
            .children(guest_over)
            .children(zone_over)
            .children(told_over)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .right(px(covered))
                    .children(page)
                    .children(lost)
                    .children(gone)
                    .children(hidden)
                    .child(messages)
                    .children((said > 0.0).then(|| {
                        let coming = said::coming(&self.name, id.is_some(), cx);
                        div().absolute().inset_0().opacity(said).child(coming)
                    }))
                    .children(running),
            )
            .children((ring > 0.0).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    // Not a colour of the theme: the background of the picture never changes.
                    .border_color(black().opacity(ring))
            }))
            .children(panel)
            .children(drop_place);
        let (under, in_menu) = bar(
            &view,
            (self.tab, &self.pose),
            &self.fields,
            (self.shown.is_some(), extras),
            self.folded(),
            window,
            cx,
        );
        self.keep_more(in_menu, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.bg)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(|view, _, window, cx| {
                view.turn_free(window.mouse_position(), window.modifiers().alt, cx);
            }))
            .child(picture)
            .child(under)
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

fn moment(cx: &App) -> Moment {
    Moment {
        now: cx.background_executor().now(),
        is_calm: cx.reduce_motion(),
    }
}
