//! The mode `Place` of the picture: a hand moves, turns and takes away the pieces of an assembly. What it
//! does is the text of the places given by hand, which is not saved until it is asked: a draft, as that
//! of a script. The script does not run for it: only places change on the card, and each gesture is a
//! step of the history of the model. See `docs/window.md`.

mod beside;
mod chosen;
mod hand;
mod joining;
mod lines;
mod new;
mod over;
mod said;
mod side;
mod swept;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use gpui_design_system::motion::{Motion, PANEL};
use gpui_kit::{
    App, AppContext, Context, FocusHandle, Keystroke, Pixels, Point, SharedString, Task, Window,
};
use kassets_core::by_hand::carrying::around;
use kassets_core::by_hand::sliding::{Trees, Under};
use kassets_core::by_hand::standing::{NotPut, Placer, Puts};
use kassets_core::by_hand::{Does, ENDING, MOST_BYTES, Moved, Piece, is_by_hand, read};
use kassets_core::changes::PieceTried;
use kassets_core::folder::FolderError;
use kassets_core::scripts::asking::{asking, its_model};
use kassets_core::solids::grouped;
use kassets_core::typed::{Typed, shown as as_shown};
use kassets_core::{Folder, project, scripts};

use super::{ModelView, moment};
use crate::output::shown;
use crate::window::tabs::{Id, LIBRARY};
use crate::window::variants::Of;
use beside::{Along, Repeating};
use chosen::Chosen;
pub(super) use hand::KeptOn;
use hand::{COMING, Going, Held};
pub use lines::Guides;
use lines::Lined;
pub use new::{Found, PutDown};
use new::{New, Offered};
pub use over::Ring;
use over::{Grip, Told};
pub use said::FindMoves;
use said::Met;
pub(super) use said::by_key;
pub use swept::Sweep;

/// A text, and the pieces that it says.
type Said = (Arc<str>, Arc<[Piece]>);

/// A text of a script, and the same with the line that asks for its places, where it is sure.
type WithLine = (Arc<str>, Option<Arc<str>>);

/// What was asked while the pieces were made ready, and the pieces that were chosen then, the one that led first.
/// None is for the one more that was being made.
type Waiting = (Option<Vec<String>>, Asked);

/// A key, or a click that puts one more down, with the place of the pointer in the window and whether it lines
/// up with nothing. Enter is a click without a place.
enum Asked {
    Key(Keystroke),
    Press(Option<(Point<Pixels>, bool)>),
}

pub struct ByHand {
    is_on: bool,
    /// The tabs that were left in the mode: they have it again once they are shown.
    away: Vec<Id>,
    /// What the disk has of the places may not be what is known of it.
    pub is_due: bool,
    reading: Option<Task<()>>,
    /// What was read, until the window takes it.
    arrived: Option<Arrived>,
    own: Option<Own>,
    /// Why there is none.
    refused: Option<SharedString>,
    /// The pieces that the last texts say: that of the places, and that of the disk.
    said: [Option<Said>; 2],
    /// The text that is not saved, joined with what another tool wrote meanwhile.
    joined: Option<joining::Known>,
    /// The file that was joined last, over the one of before, once it was said.
    joined_said: Option<[Arc<str>; 2]>,
    /// The last gesture is one that goes on, by a key that is held or a number that is stepped through.
    is_repeated: bool,
    /// What is asked over the picture when both placed the same pieces.
    disputed: SharedString,
    /// What puts places on the reading that is shown, by its number, and the trees of its shapes, which
    /// are made away from the window.
    placer: Option<(u64, Arc<Placer>)>,
    trees: Option<(u64, Arc<Trees>)>,
    growing: Option<(u64, Task<()>)>,
    /// What was under the pointer last is found there.
    under: Option<Arc<Under>>,
    /// The places were saved while this reading was shown: its script asks for them, though it did not yet.
    pub saved_on: Option<u64>,
    /// The text that the script has to run with: only a run knows what it asks for.
    asks: Option<Arc<str>>,
    /// The last text that was typed in the script while it had to run for its places.
    typed_line: RefCell<Option<WithLine>>,
    /// The text that the steps of the history lead to, and what wore them.
    followed: Option<(Option<Of>, Arc<str>)>,
    /// The pieces as they are to be, and on their way there.
    there: Option<Arc<[Piece]>>,
    glide: Option<Glide>,
    held: Option<Held>,
    going: Option<Going>,
    chosen: Option<Arc<Chosen>>,
    /// The pieces that were repeated, and the last ones of their row, which are chosen once they are there.
    chooses: Option<(Vec<String>, Vec<String>)>,
    /// How many Ctrl D were pressed while the last copy was being made: each one is taken once it is chosen.
    copies: usize,
    /// The keys that wait for the pieces, in their order.
    waiting: Vec<Waiting>,
    new: Option<New>,
    offered: Offered,
    /// Where the pointer was last seen over the picture.
    pointer: Option<Point<Pixels>>,
    put: Option<Put>,
    /// The number of the panel that a hand steps through: all of it is one gesture.
    stepped: Option<side::Axis>,
    /// How many pieces are not saved, said while it goes away.
    unsaved: usize,
    /// The pointer is on a piece.
    is_over: bool,
    grip: Grip,
    lined: Lined,
    told: Told,
    /// What the pieces meet, once the hand let go.
    met: Met,
    /// What `Repeat` asks for.
    repeating: Repeating,
    /// Around the numbers of the panel: those of the piece, and those of `Repeat`.
    focuses: [FocusHandle; 2],
    /// `See it` and the word that it is right so, on the line over the picture: the keyboard reaches them.
    stops: [FocusHandle; 2],
    /// The other buttons that have no key: the keyboard reaches them too.
    buttons: HashMap<String, FocusHandle>,
    /// How many times what stands on a piece was looked for, for a key or a number.
    #[cfg(test)]
    loads: usize,
    /// How many times where all the parts are was found, for a gesture.
    #[cfg(test)]
    walks: std::cell::Cell<usize>,
    /// How many times the text was joined with that of the disk.
    #[cfg(test)]
    joins: usize,
}

struct Arrived {
    own: Own,
    text: Result<Arc<str>, SharedString>,
}

/// Where the places of a model are, or would be when its script asks for none.
#[derive(PartialEq, Eq)]
struct Own {
    model: SharedString,
    file: PathBuf,
    /// It is where they would be if the script asked for none.
    is_own: bool,
    /// The real path of the script.
    script: PathBuf,
    /// Its text with the line that asks for the places. None when the disk has it, or when it is not sure where
    /// it goes.
    line: Option<Arc<str>>,
}

/// What some pieces change in a model, found once.
struct Put {
    read: u64,
    pieces: Arc<[Piece]>,
    puts: Arc<Puts>,
}

/// Where a piece is, and how it is turned, as a text says it.
type Stood = ([f64; 3], f64);

/// Pieces on their way to where a text puts them.
struct Glide {
    legs: Vec<(String, Stood, Stood)>,
    share: Motion,
    /// Those of the last image: several ask for them.
    last: Option<(Instant, Arc<[Piece]>)>,
}

impl ByHand {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        let stops = [(); 2].map(|()| cx.focus_handle().tab_stop(true));
        Self::around([cx.focus_handle(), cx.focus_handle()], stops)
    }

    /// Another model is there, or none.
    pub fn leave(&mut self) {
        let buttons = std::mem::take(&mut self.buttons);
        let away = std::mem::take(&mut self.away);
        *self = Self::around(self.focuses.clone(), self.stops.clone());
        // One of them may have the keyboard.
        self.buttons = buttons;
        self.away = away;
    }

    /// Another tab is shown than this one, which has the mode again when it comes back.
    pub fn leave_tab(&mut self, tab: Id) {
        if self.is_on && !self.away.contains(&tab) {
            self.away.push(tab);
        }
    }

    /// The stop of a button, by its id: the kit makes one only of a button that is given its focus.
    fn button(&mut self, id: &str, cx: &App) -> FocusHandle {
        let button = self.buttons.entry(id.to_owned());
        button
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// What the disk has is to be read once more, whatever is being read: that may be from before.
    pub fn read_again(&mut self) {
        self.is_due = true;
        self.reading = None;
        self.arrived = None;
    }

    fn around(focuses: [FocusHandle; 2], stops: [FocusHandle; 2]) -> Self {
        Self {
            is_on: false,
            away: Vec::new(),
            is_due: true,
            reading: None,
            arrived: None,
            own: None,
            refused: None,
            said: [None, None],
            joined: None,
            joined_said: None,
            is_repeated: false,
            disputed: SharedString::default(),
            placer: None,
            trees: None,
            growing: None,
            under: None,
            saved_on: None,
            asks: None,
            typed_line: RefCell::default(),
            followed: None,
            there: None,
            glide: None,
            held: None,
            going: None,
            chosen: None,
            chooses: None,
            copies: 0,
            waiting: Vec::new(),
            new: None,
            offered: Offered::default(),
            pointer: None,
            put: None,
            stepped: None,
            unsaved: 0,
            is_over: false,
            grip: Grip::default(),
            lined: Lined::default(),
            told: Told::default(),
            met: Met::default(),
            repeating: Repeating::default(),
            focuses,
            stops,
            buttons: HashMap::new(),
            #[cfg(test)]
            loads: 0,
            #[cfg(test)]
            walks: std::cell::Cell::default(),
            #[cfg(test)]
            joins: 0,
        }
    }
}

/// The text of the places as the disk has it. None when there is no such file. For the background.
pub(super) fn on_disk(project: &Folder, file: &Path) -> Result<Option<Arc<str>>, String> {
    let bytes = match project.read(file, MOST_BYTES) {
        Ok(bytes) => bytes,
        Err(FolderError::NotFound) => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let text = String::from_utf8(bytes).map_err(|_| "it is not UTF-8".to_owned())?;
    Ok(Some(text.into()))
}

/// The file of the places of a script that asks for none: beside it, under its name, there or not.
fn own_file(project: &Folder, script: &Path) -> Result<PathBuf, String> {
    let script = project.locate(script).map_err(|why| why.to_string())?;
    let own = script.with_extension(&ENDING[1..]);
    match project.locate(&own) {
        Ok(real) if is_by_hand(&real) => Ok(real),
        // The script would refuse it too.
        Ok(_) => {
            let own = name_of(&own);
            Err(format!(
                "{own} is a link to a file whose name does not end with {ENDING}"
            ))
        }
        Err(FolderError::NotFound) if !own.is_symlink() => Ok(own),
        Err(why) => Err(why.to_string()),
    }
}

/// The text of a script with the line that asks for its places, for a run before that line is written. It is on
/// the line that comes after it: the others keep their numbers.
fn with_line(project: &Folder, script: &Path) -> Option<Arc<str>> {
    let bytes = project.read(script, scripts::MOST_BYTES).ok()?;
    line_in(&String::from_utf8(bytes).ok()?, script)
}

/// The same, for this text of the script.
fn line_in(text: &str, script: &Path) -> Option<Arc<str>> {
    let own = script.with_extension(&ENDING[1..]);
    let places = format!("./{}", own.file_name()?.to_string_lossy());
    let mut text = asking(&as_shown(text), &places)?;
    let line = format!("placed = {places:?},");
    let end = text.find(&line)? + line.len();
    if text[end..].starts_with('\n') {
        text.remove(end);
    }
    Some(text.into())
}

fn name_of(file: &Path) -> String {
    shown(&file.file_name().unwrap_or_default().to_string_lossy())
}

/// What a text does to a piece. None when it says nothing of it.
fn does<'a>(pieces: &'a [Piece], key: &str) -> Option<&'a Does> {
    pieces.iter().find(|it| it.key == key).map(|it| &it.does)
}

/// The turn that a text gives to a piece, over that of its script.
fn turn_said(does: Option<&Does>) -> f64 {
    match does {
        Some(Does::Moves(moved)) => moved.turn,
        Some(Does::Adds(added)) => added.turn,
        Some(Does::TakesAway { .. }) | None => 0.0,
    }
}

/// The settings and the variant that a text gives to a piece of the script. None when it says none.
fn made_with(does: Option<&Does>) -> Option<&PieceTried> {
    match does {
        Some(Does::Moves(moved)) if !moved.with.is_empty() => Some(&moved.with),
        _ => None,
    }
}

/// Whether a piece is made with the same settings and the same variant by two texts.
fn is_made_alike(one: Option<&Does>, other: Option<&Does>) -> bool {
    match (one, other) {
        (Some(Does::Adds(one)), Some(Does::Adds(other))) => {
            one.settings == other.settings && one.variant == other.variant
        }
        _ => made_with(one) == made_with(other),
    }
}

/// The same pieces, but for this one, which is there.
fn with_piece(mut pieces: Vec<Piece>, key: &str, stood: Stood) -> Vec<Piece> {
    let rank = pieces.iter().position(|it| it.key == key);
    put_at(&mut pieces, rank, key, stood);
    pieces
}

/// Puts a piece there. `rank` is its place among them, when they have it.
fn put_at(pieces: &mut Vec<Piece>, rank: Option<usize>, key: &str, (at, turn): Stood) {
    match rank.map(|rank| &mut pieces[rank]) {
        Some(Piece {
            does: Does::Adds(added),
            ..
        }) => (added.at, added.turn) = (Some(at), turn),
        // What it is made with stays: only a run changes it.
        Some(Piece {
            does: Does::Moves(moved),
            ..
        }) => (moved.at, moved.turn, moved.was) = (Some(at), turn, None),
        own => {
            let does = Does::Moves(Moved {
                at: Some(at),
                turn,
                ..Moved::default()
            });
            match own {
                Some(own) => own.does = does,
                None => pieces.push(Piece {
                    line: 0,
                    key: key.to_owned(),
                    does,
                    meant: Arc::default(),
                }),
            }
        }
    }
}

/// Where a piece is with these places. None when it is not there.
fn stood(placer: &Placer, pieces: &[Piece], key: &str) -> Option<Stood> {
    let does = does(pieces, key);
    let (part, at) = placer.at(key, pieces)?;
    let is_added = placer.before(part)?.is_added;
    let is_there = match does {
        Some(does) => !matches!(does, Does::TakesAway { .. }),
        None => !is_added,
    };
    is_there.then(|| (at, turn_said(does)))
}

impl Glide {
    fn at(&mut self, to: &Arc<[Piece]>, now: Instant) -> Arc<[Piece]> {
        if let Some((_, last)) = self.last.as_ref().filter(|(at, _)| *at == now) {
            return last.clone();
        }
        let share = f64::from(self.share.value(now));
        let mut pieces = to.to_vec();
        let ranks = to.iter().enumerate();
        let ranks: HashMap<&str, usize> = ranks.map(|(rank, it)| (&*it.key, rank)).collect();
        for (key, from, to) in &self.legs {
            let mut at = from.0;
            for (at, to) in at.iter_mut().zip(to.0) {
                *at += (to - *at) * share;
            }
            // By the shorter way around.
            let turn = from.1 + around(to.1 - from.1) * share;
            put_at(&mut pieces, ranks.get(&**key).copied(), key, (at, turn));
        }
        let pieces: Arc<[Piece]> = pieces.into();
        self.last = Some((now, pieces.clone()));
        pieces
    }
}

impl ModelView {
    /// Whether the pieces of the model that is shown can be placed: those of a script, in its own tab, with
    /// nothing beside it.
    fn can_place(&self) -> bool {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let is_script = read.is_some_and(|read| !read.script.stands.parts.is_empty());
        is_script && self.tab != LIBRARY && self.next.is_none() && !self.guesting.is_on()
    }

    /// Whether what is done on the picture is for the pieces.
    pub(super) fn is_placing(&self) -> bool {
        // What is given to another part, and a picture of reference that is held, have the pointer first.
        let is_for_pieces = !self.giving.is_taking() && !self.holds_reference();
        self.by_hand.is_on && self.can_place() && !self.choosing.is_open() && is_for_pieces
    }

    /// In the mode, or no longer. What was moved stays, not saved.
    pub(super) fn turn_place(&mut self, cx: &mut Context<Self>) {
        self.give_piece_back(cx);
        self.forget_put_list();
        self.by_hand.is_on = !self.by_hand.is_on && self.can_place();
        self.by_hand.told.hush();
        if self.by_hand.is_on {
            self.choosing.leave();
            self.by_hand.is_due = true;
        }
        cx.notify();
    }

    /// The tab that is shown was left in the mode, and has it again once its model is there. One whose model
    /// is there and places nothing now stays out of it. A page in its place, or another model beside it,
    /// does not make it forgotten: both may go by themselves.
    fn place_again(&mut self, cx: &mut Context<Self>) {
        let is_read = self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.read.is_some());
        let is_there = self.next.is_none() && is_read && !self.guesting.is_on();
        let tab = self.tab;
        let away = &mut self.by_hand.away;
        let Some(at) = away.iter().position(|it| *it == tab).filter(|_| is_there) else {
            return;
        };
        away.remove(at);
        if !self.by_hand.is_on && self.can_place() {
            self.turn_place(cx);
        }
    }

    /// Out of the mode, for what is looked at in its place.
    pub(super) fn leave_place(&mut self, cx: &mut Context<Self>) {
        if self.by_hand.is_on {
            self.turn_place(cx);
        }
    }

    /// The file of the places of the model that is shown, there or not. None while it is not known.
    pub(super) fn places_file(&self) -> Option<PathBuf> {
        let shown = self.shown.as_ref()?;
        let script = &shown.read.as_ref()?.script;
        if let Some(asked) = &script.by_hand {
            return Some(asked.path.clone());
        }
        let own = self.own_places().filter(|own| own.is_own);
        own.map(|own| own.file.clone())
    }

    /// The same, as the disk was read for the model that is shown.
    fn own_places(&self) -> Option<&Own> {
        let shown = self.shown.as_ref()?;
        self.by_hand
            .own
            .as_ref()
            .filter(|own| own.model == shown.file)
    }

    /// The text of the places that the pieces are to follow: one that is not saved, or that of the disk when
    /// the script asks for it. None when neither is known.
    fn places_text(&self) -> Option<Arc<str>> {
        let file = self.places_file()?;
        let shown = self.shown.as_ref()?;
        let is_asked = shown.read.as_ref()?.script.by_hand.is_some()
            || self.by_hand.saved_on == Some(shown.read_id());
        let is_followed = is_asked || self.draft_of(&file).is_some();
        self.text_of(&file).filter(|_| is_followed).cloned()
    }

    /// The pieces that a text says. `slot` is where they are kept, for them to be read once.
    fn pieces_said(&mut self, text: &Arc<str>, slot: usize) -> Option<Arc<[Piece]>> {
        let known = self.by_hand.said[slot].as_ref();
        if let Some((_, pieces)) = known.filter(|(of, _)| Arc::ptr_eq(of, text) || of == text) {
            return Some(pieces.clone());
        }
        // One that is not understood is an error of the script, which is said there.
        let pieces: Arc<[Piece]> = read(&as_shown(text)).ok()?.pieces.into();
        self.by_hand.said[slot] = Some((text.clone(), pieces.clone()));
        Some(pieces)
    }

    /// The texts to run the script of the model that is shown with. That of the places is the one that it was
    /// made with, whatever a hand did since, until something is asked that only a run can do.
    pub(super) fn typed_to_run(&self) -> Typed {
        let typed = self.typed();
        let Some(file) = self.places_file() else {
            return typed;
        };
        let Some(asks) = self.by_hand.asks.clone() else {
            if typed.get(&file).is_none() {
                return typed;
            }
            let ran = self.shown.as_ref().map(|shown| &shown.settings.with.typed);
            return match ran.and_then(|ran| ran.get(&file)) {
                Some(text) => typed.with(&file, text.clone()),
                None => typed.without(&file),
            };
        };
        let typed = typed.with(&file, asks);
        // A script that does not ask for them yet would run without them.
        let own = self.own_places();
        match own.and_then(|own| Some((&own.script, self.line_of(own)?))) {
            Some((script, line)) => typed.with(script, line),
            None => typed,
        }
    }

    /// The text of the script with the line that asks for its places: over what is typed in it, or else over
    /// what the disk has.
    fn line_of(&self, own: &Own) -> Option<Arc<str>> {
        let Some(draft) = self.draft_of(&own.script) else {
            return own.line.clone();
        };
        let mut known = self.by_hand.typed_line.borrow_mut();
        let (_, line) = match known.take().filter(|(text, _)| *text == draft.text) {
            Some(same) => known.insert(same),
            None => known.insert((draft.text.clone(), line_in(&draft.text, &own.script))),
        };
        line.clone()
    }

    /// Why the pieces cannot be taken: the script runs for their places, or did and does not ask for them.
    fn why_waits(&self) -> String {
        let read = self.shown.as_ref().and_then(|shown| {
            let read = shown.read.as_ref()?;
            Some((read.script.by_hand.is_none(), &shown.settings.with.typed))
        });
        let is_without = self.by_hand.asks.is_some()
            && read.is_some_and(|(is_without, ran)| is_without && *ran == self.typed_to_run());
        match is_without {
            true => self.why_unsure(),
            false => COMING.to_owned(),
        }
    }

    /// Whether the script has to run before the pieces can move, or what they rest on and go with is still
    /// being found in the model it made: they are being made ready.
    fn are_pieces_coming(&mut self) -> bool {
        let (Some(placer), Some(there)) = (self.placer(), self.by_hand.there.clone()) else {
            return false;
        };
        let is_coming = self.trees().is_none() || matches!(placer.put(&there), Err(NotPut::Runs));
        is_coming && self.why_waits() == COMING
    }

    fn why_unsure(&self) -> String {
        let script = self.script_name();
        let places = self.places_file().map(|file| name_of(&file));
        let places = places.unwrap_or_default();
        let text = self.own_places().and_then(|own| self.text_of(&own.script));
        let model = its_model(text.map_or("", |text| &**text));
        format!(
            "it is not sure where {script} is to ask for its places: write placed = \"./{places}\" in {model} \
             first"
        )
    }

    /// The script runs with what the disk has once no draft of the places is left, as after an undo back to it:
    /// whoever runs it looks again. Whether it ran with something else.
    pub(super) fn runs_as_saved(&mut self) -> bool {
        let file = self.places_file();
        let has_draft = file.is_some_and(|file| self.draft_of(&file).is_some());
        !has_draft && self.by_hand.new.is_none() && self.by_hand.asks.take().is_some()
    }

    /// Whether the model that is shown was made with the places as they are now.
    pub fn is_made_as_placed(&self) -> bool {
        let (Some(shown), Some(file)) = (&self.shown, self.places_file()) else {
            return true;
        };
        shown.settings.with.typed.get(&file) == self.typed().get(&file)
    }

    /// What puts places on the model that is shown.
    fn placer(&mut self) -> Option<Arc<Placer>> {
        let shown = self.shown.as_ref()?;
        let (id, read) = (shown.read_id(), shown.read.as_ref()?);
        let known = self.by_hand.placer.as_ref();
        if let Some((_, placer)) = known.filter(|(of, _)| *of == id) {
            return Some(placer.clone());
        }
        let placer = Arc::new(Placer::new(&read.model, read.script.stands.clone()));
        self.by_hand.placer = Some((id, placer.clone()));
        Some(placer)
    }

    /// Where the pieces are for an image: under the hand, on their way, or where they are to be.
    fn pieces_at(&mut self, now: Instant) -> Option<Arc<[Piece]>> {
        if let Some(held) = &self.by_hand.held {
            return Some(held.pieces.clone());
        }
        let there = self.by_hand.there.clone()?;
        Some(match &mut self.by_hand.glide {
            Some(glide) => glide.at(&there, now),
            None => there,
        })
    }

    /// Whether pieces move now: the light is that of a hand meanwhile.
    pub(super) fn is_piece_moved(&self) -> bool {
        self.by_hand.held.as_ref().is_some_and(|held| held.is_far)
            || self.by_hand.glide.is_some()
            || self.is_met_played(self.now)
    }

    pub(super) fn is_piece_held(&self) -> bool {
        self.by_hand.held.is_some()
    }

    /// What is elsewhere than the script put it for this image. None when nothing is.
    pub(super) fn placed_now(&mut self) -> Option<Arc<Puts>> {
        let now = self.now;
        let id = self.shown.as_ref()?.read_id();
        let pieces = self.pieces_at(now)?;
        let known = self.by_hand.put.as_ref().filter(|put| put.read == id);
        let is_known = known.is_some_and(|put| Arc::ptr_eq(&put.pieces, &pieces));
        if !is_known {
            let before = known.map(|put| put.puts.clone());
            let ran = &self.shown.as_ref()?.read.as_ref()?.script.stands.pieces;
            let puts = match *ran == pieces {
                true => Arc::default(),
                false => match self.placer()?.put(&pieces) {
                    Ok(puts) => Arc::new(puts),
                    // It stays as it is until the script has run, or for good where it cannot go.
                    Err(_) => before.unwrap_or_default(),
                },
            };
            self.by_hand.put = Some(Put {
                read: id,
                pieces,
                puts,
            });
        }
        let puts = &self.by_hand.put.as_ref()?.puts;
        (**puts != Puts::default()).then(|| puts.clone())
    }

    /// Says which rows are of the pieces that a hand took away, and that the model still has.
    pub(super) fn rows_away(&self) -> impl Fn(usize) -> bool + use<> {
        let puts = self.by_hand.put.as_ref().map(|put| put.puts.clone());
        let puts = puts.filter(|puts| !puts.gone.is_empty());
        let tree = self.parts.tree().clone();
        move |row| {
            let Some(puts) = &puts else { return false };
            let object = tree.object_of(row).filter(|_| row > 0);
            object.is_some_and(|object| puts.gone.binary_search(&object).is_ok())
        }
    }

    /// Before each image: the text of the places is read when it may be another one, and the pieces go where
    /// it says.
    pub(super) fn settle_by_hand(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_places(window, cx);
        self.join_places(cx);
        if self.by_hand.is_on && !self.can_place() {
            self.give_piece_back(cx);
            self.forget_put_list();
            self.by_hand.is_on = false;
        }
        self.place_again(cx);
        self.read_places(cx);
        self.grow_trees(cx);
        self.settle_new(cx);
        if self.runs_as_saved() {
            cx.notify();
        }
        // The text that a gesture would start from, followed or not: that of another file is no step of it.
        let now = self.places_file();
        let now = now.and_then(|file| self.text_of(&file).cloned());
        self.follow_history(now.as_ref());
        let text = self.places_text();
        let Some(shown) = &self.shown else { return };
        let Some(read) = &shown.read else { return };
        let (id, ran) = (shown.read_id(), read.script.stands.pieces.clone());
        let said = text.as_ref().and_then(|text| self.pieces_said(text, 0));
        let to = said.unwrap_or(ran);
        if self.by_hand.held.is_none() {
            let is_new = self.by_hand.there.as_ref() != Some(&to);
            if is_new {
                if let Some(from) = self.by_hand.there.clone() {
                    self.let_go_of_unplaced(&from, &to, cx);
                }
                self.glide_to(to.clone(), cx);
            }
            let is_judged = |put: &Put| put.read == id && put.pieces == to;
            // Only a run gives the pieces that the model breaks into, and what holds its parts, where a hand put
            // what it holds.
            let is_shown = self.are_pieces_looked_at() || self.fixings.is_looked_at();
            let is_late = is_shown && !self.is_made_as_placed();
            if is_new || is_late || !self.by_hand.put.as_ref().is_some_and(is_judged) {
                self.judge_places(text.as_ref(), &to, is_late, cx);
            }
        }
        let now = moment(cx).now;
        if let Some(glide) = &self.by_hand.glide {
            if !glide.share.is_running(now) {
                self.by_hand.glide = None;
            }
            // The last image has the exact light.
            window.request_animation_frame();
        }
        self.settle_met(window, cx);
        let pieces = self.pieces_now().cloned();
        self.follow_hand(pieces);
        self.settle_repeated(cx);
        self.settle_waiting(window, cx);
        self.settle_grip(window, cx);
        self.settle_guides(window, cx);
    }

    /// The last piece of a row that was repeated, or the last group, is chosen as soon as the script made it, for
    /// the next one to go on from there: a Ctrl D that waited for it is then taken. Not when another one was chosen
    /// since, or when the row was taken back: what waited is then given up, and said.
    fn settle_repeated(&mut self, cx: &mut Context<Self>) {
        let Some((from, last)) = self.by_hand.chooses.take() else {
            if let Some(given_up) = self.waiting_given_up() {
                self.say_by_hand(given_up, None, cx);
            }
            return;
        };
        // The run failed: what waited would go on from a copy that is not there.
        if self.by_hand.copies > 0 && self.is_stale() {
            self.by_hand.chooses = Some((from, last));
            let (why, given_up) = (self.why_stale(), self.waiting_given_up());
            self.say_these([Some(why), given_up], None, cx);
            return;
        }
        let Some(chosen) = self.chosen_to_place() else {
            return;
        };
        let is_same = chosen.pieces.iter().map(|(_, key)| key).eq(&from);
        let is_there = |key: &String| does(&chosen.there, key).is_some();
        if !(is_same && last.iter().all(is_there)) {
            if let Some(given_up) = self.waiting_given_up() {
                self.say_by_hand(given_up, None, cx);
            }
            return;
        }
        if !self.choose_these(&last, cx) {
            // The run with it is over and did not make it: nothing goes on from it.
            if self.is_made_as_placed()
                && let Some(given_up) = self.waiting_given_up()
            {
                self.say_by_hand(given_up, None, cx);
            }
            self.by_hand.chooses = Some((from, last));
            return;
        }
        if self.by_hand.copies > 0 {
            self.by_hand.copies -= 1;
            self.repeat((1, 0.0), Along::X, cx);
        }
    }

    /// The Ctrl D that waited for a copy are given up: what says it. None when none waited.
    fn waiting_given_up(&mut self) -> Option<String> {
        match std::mem::take(&mut self.by_hand.copies) {
            0 => None,
            1 => Some("The copy that waited is given up".to_owned()),
            many => Some(format!(
                "The {} copies that waited are given up",
                grouped(many as u64)
            )),
        }
    }

    /// Asks for a run when a text says more than places, or when `is_late`: what is looked at is of the last
    /// run. Only that of a hand: when a file changed, the script runs already.
    fn judge_places(
        &mut self,
        text: Option<&Arc<str>>,
        pieces: &Arc<[Piece]>,
        is_late: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = text.filter(|text| self.by_hand.asks.as_ref() != Some(text)) else {
            return;
        };
        let is_draft = self
            .places_file()
            .is_some_and(|file| self.draft_of(&file).is_some());
        // The one that is about to be put down has its own run.
        let is_awaited = self.by_hand.new.as_ref().is_some_and(New::is_made);
        let has_more = self.runs_with_more(pieces);
        let ran = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let is_same = ran.is_none_or(|read| read.script.stands.pieces == *pieces);
        if !is_draft || is_awaited || (is_same && !has_more) {
            return;
        }
        let put = self.placer().map(|placer| placer.put(pieces));
        if has_more || is_late || matches!(put, Some(Err(NotPut::Runs))) {
            self.by_hand.asks = Some(text.clone());
            // Whoever runs the scripts looks at what they are to run with.
            cx.notify();
        }
    }

    /// Whether the script runs, or ran, with a piece that a hand put down and that is not there any more: it
    /// would count in the model for good, or be what makes it fail.
    fn runs_with_more(&self, pieces: &[Piece]) -> bool {
        let ran = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let asked = self.by_hand.asks.as_ref();
        let asked = asked.and_then(|text| read(&as_shown(text)).ok());
        let asked = match (&asked, ran) {
            (Some(asked), _) => &asked.pieces[..],
            (None, Some(ran)) => &ran.script.stands.pieces[..],
            (None, None) => return false,
        };
        let is_added = |piece: &&Piece| matches!(piece.does, Does::Adds(_));
        let there = pieces.iter().filter(is_added);
        let there: BTreeSet<&str> = there.map(|piece| &*piece.key).collect();
        let mut asked = asked.iter().filter(is_added);
        asked.any(|piece| !there.contains(&*piece.key))
    }

    /// The steps of the history lead to the text that is there, or are forgotten: another tool may have
    /// written it, or a step of another variant.
    fn follow_history(&mut self, text: Option<&Arc<str>>) {
        let Some(text) = text else { return };
        let worn = self.trials.worn();
        let known = self.by_hand.followed.as_ref();
        if known.is_some_and(|(of, known)| *of == worn && known == text) {
            return;
        }
        self.trials.follow_text(text);
        self.by_hand.followed = Some((worn, text.clone()));
    }

    /// The pieces that are not where they are to be go there.
    fn glide_to(&mut self, to: Arc<[Piece]>, cx: &mut Context<Self>) {
        let at = moment(cx);
        let from = self.pieces_at(at.now);
        self.by_hand.glide = None;
        self.by_hand.there = Some(to.clone());
        // A model that is only looked at has no use for what places its pieces.
        let Some(from) = from else { return };
        let Some(placer) = self.placer() else {
            return;
        };
        let keys = from.iter().chain(to.iter()).map(|piece| &*piece.key);
        let keys: BTreeSet<&str> = keys.collect();
        // One that is made otherwise is seen where it goes already: its place is only said in another way.
        let keys = keys
            .into_iter()
            .filter(|key| is_made_alike(does(&from, key), does(&to, key)));
        let legs = keys.filter_map(|key| {
            let from = stood(&placer, &from, key)?;
            let to = stood(&placer, &to, key)?;
            (from != to).then(|| (key.to_owned(), from, to))
        });
        let legs: Vec<_> = legs.collect();
        let mut share = Motion::settled(0.0);
        share.animate(1.0, PANEL, at.now, at.is_calm);
        if !legs.is_empty() && share.is_running(at.now) {
            self.by_hand.glide = Some(Glide {
                legs,
                share,
                last: None,
            });
        }
    }

    /// Reads the places from the disk, away from the window, when they are of use and may be others.
    fn read_places(&mut self, cx: &mut Context<Self>) {
        if !self.by_hand.is_due || self.by_hand.reading.is_some() {
            return;
        }
        let (Some(shown), Some(folder)) = (&self.shown, self.folder.clone()) else {
            return;
        };
        let Some(script) = shown.read.as_ref().map(|read| &read.script) else {
            return;
        };
        if script.stands.parts.is_empty() {
            return;
        }
        let model = shown.file.clone();
        let path = folder.root().join(&*model);
        let has_text = self
            .places_file()
            .is_some_and(|file| self.text_of(&file).is_some());
        let has_draft = self
            .drafts_of(&path)
            .iter()
            .any(|(file, _)| is_by_hand(file));
        // What is tried on a piece may be kept there.
        let tried = self.trials.seen().map(|changes| changes.placed());
        let is_tried = tried.is_some_and(|placed| !placed.is_empty());
        let is_of_use = self.by_hand.is_on || script.by_hand.is_some() || is_tried;
        if !(is_of_use || has_draft || has_text) {
            return;
        }
        self.by_hand.is_due = false;
        let asked = script.by_hand.as_ref().map(|asked| asked.path.clone());
        let reading = cx.background_spawn(async move {
            // The project may be above the folder that is opened, as for a run.
            let project = Folder::open(project::root_of(&folder)).map_err(|why| why.to_string())?;
            let script = project.locate(&path).map_err(|why| why.to_string())?;
            let own = own_file(&project, &path);
            let (is_own, file) = match asked {
                Some(file) => (own.is_ok_and(|own| own == file), file),
                None => (true, own?),
            };
            // The first gesture makes the file: until then, it is an empty one.
            let text = on_disk(&project, &file).map(Option::unwrap_or_default);
            let text = text.map_err(SharedString::from);
            let own = Own {
                model,
                line: with_line(&project, &script),
                is_own,
                file,
                script,
            };
            Ok::<_, String>(Arrived { own, text })
        });
        self.by_hand.reading = Some(cx.spawn(async move |view, cx| {
            let read = reading.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.by_hand.reading = None;
                view.by_hand.refused = read.as_ref().err().map(|why| why.clone().into());
                if read.is_err() {
                    view.by_hand.own = None;
                }
                match read {
                    Ok(arrived) => view.by_hand.arrived = Some(arrived),
                    Err(why) if view.by_hand.is_on => view.say_by_hand(why, None, cx),
                    Err(_) => {}
                }
                cx.notify();
            });
        }));
    }

    fn take_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Arrived { own, text }) = self.by_hand.arrived.take() else {
            return;
        };
        // Another one may be shown since.
        let shown = self.shown.as_ref();
        if shown.is_some_and(|shown| shown.file == own.model) {
            let file = own.file.clone();
            let own = Some(own);
            if self.by_hand.own != own {
                // Its tab is among those of the script, which may have to run with another line.
                self.scripting.is_due = true;
                cx.notify();
            }
            self.by_hand.own = own;
            self.take_text(file, text, window, cx);
        }
    }

    /// The trees are made once for a reading, while the mode is on, or while the numbers of a piece are there
    /// without it: what stands on it goes with it all the same. Also for the camera to see what is before what it
    /// went near. A hand on a setting makes many models: only the last one has its trees.
    pub(in crate::window::view) fn grow_trees(&mut self, cx: &mut Context<Self>) {
        let is_of_use = self.is_placing() || self.has_numbers() || self.is_near_unseen();
        if !is_of_use || self.is_setting_moved() {
            return;
        }
        let Some(shown) = &self.shown else { return };
        let (id, Some(read)) = (shown.read_id(), &shown.read) else {
            return;
        };
        let is_it = |of: u64| of == id;
        let is_there = self
            .by_hand
            .trees
            .as_ref()
            .is_some_and(|(of, _)| is_it(*of));
        let is_coming = self
            .by_hand
            .growing
            .as_ref()
            .is_some_and(|(of, _)| is_it(*of));
        if is_there || is_coming {
            return;
        }
        let model = read.model.clone();
        let grown = cx.background_spawn(async move { Arc::new(Trees::new(model)) });
        let task = cx.spawn(async move |view, cx| {
            let trees = grown.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.by_hand.growing = None;
                view.by_hand.trees = Some((id, trees));
                view.by_hand.under = None;
                view.near_again(cx);
                cx.notify();
            });
        });
        self.by_hand.growing = Some((id, task));
    }

    /// Whether the panel has the numbers of a piece, out of the mode too.
    fn has_numbers(&mut self) -> bool {
        // With none that a hand placed, what places them is not to be made to know it.
        let is_none = self.by_hand.there.as_ref().is_none_or(|it| it.is_empty());
        if is_none || !(self.can_place() && self.has_panel()) {
            return false;
        }
        let chosen = self.chosen_to_place();
        chosen.is_some_and(|chosen| chosen.is_by_hand)
    }

    /// Whether a hand can take a piece: the mode is on, and all that it needs is there.
    #[cfg(test)]
    pub fn is_ready_to_place(&self) -> bool {
        let file = self.places_file();
        let has_text = file.is_some_and(|file| self.text_of(&file).is_some());
        self.is_placing() && self.trees().is_some() && has_text
    }

    /// Whether what puts places on the model was made.
    #[cfg(test)]
    pub fn has_placer(&self) -> bool {
        self.by_hand.placer.is_some()
    }

    #[cfg(test)]
    pub fn loads(&self) -> usize {
        self.by_hand.loads
    }

    #[cfg(test)]
    pub fn walks(&self) -> usize {
        self.by_hand.walks.get()
    }

    #[cfg(test)]
    pub fn joins(&self) -> usize {
        self.by_hand.joins
    }

    /// Whether one more piece follows the pointer.
    pub fn has_new_piece(&self) -> bool {
        self.by_hand.held.as_ref().is_some_and(|held| held.is_new)
    }

    /// The trees of the model that is shown, once they are made.
    pub(in crate::window::view) fn trees(&self) -> Option<Arc<Trees>> {
        let id = self.shown.as_ref()?.read_id();
        let trees = self.by_hand.trees.as_ref().filter(|(of, _)| *of == id);
        trees.map(|(_, trees)| trees.clone())
    }
}
