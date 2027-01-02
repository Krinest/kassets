//! What the points of a script hold together, under `Fixings` in the panel: a line for each, with its two
//! ends, and a mark at its point as long as the section is open. A line that is pointed at, or chosen,
//! lights what it holds: the two parts, or the pieces that carry them once they are broken. See
//! `docs/fixings.md`.
//!
//! How far each is from its parts is measured away from the window, and only while somebody looks.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::{iter, mem};

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, CutText, Icon, ProgressRing, Tooltip, fade, hoverable, palette};
use gpui_kit::{
    App, AppContext, Bounds, Context, Div, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt,
    Window, canvas, div, px,
};
use kassets_core::by_hand::Piece;
use kassets_core::changes::Looks;
use kassets_core::fixings::{self, Cut, FixingFacts, Near, OncePut, Reason, turned_off};
use kassets_core::glam::Vec3;
use kassets_core::made_of::{Ends, Fixing};
use kassets_core::model::Bounds as Bounds3;
use kassets_core::project;
use kassets_core::report::Finding;
use kassets_core::ropes::{self, TieFacts};
use kassets_core::solids::grouped;
use kassets_render::{Loaded, PieceKey, Prepared, Told};

use super::breaking::{Drawing, says, to_write, wrong};
use super::by_hand::by_key;
use super::nearing::Held;
use super::rope::{Tied, tied};
use super::sections::{self, Drawn, Section};
use super::{Model, ModelView};
use crate::output::{away, shown};
use crate::window::said::sentence;
use crate::window::zoned::{Way, Wish};

/// At both ends of a line, as for the pieces.
const SIDE: f32 = 14.0;
/// The height of a line: its name, then its ends.
const LINE: f32 = 44.0;
/// What one that holds nothing has under them: why, in so many rows at the most. Every line has a height that
/// is known, so that only those in sight are laid out.
const WHY: f32 = WHY_ROWS as f32 * WHY_ROW + 6.0;
const WHY_ROWS: usize = 4;
const WHY_ROW: f32 = 16.0;
/// The lines that are laid out around those in sight.
const AROUND: f32 = 4.0 * LINE;
/// With more of them, the section comes folded.
pub(super) const MANY: usize = 12;
/// The models that are named over the lines as their fixings are not looked at: a yard may place a thousand of them.
const MOST_REFUSED: usize = 3;

/// What a search is asked for, and its answer is of.
#[derive(Clone, PartialEq)]
struct Wanted {
    model: u64,
    /// All that it takes from what the parts look like: see [`hidden_of`].
    hidden: Arc<[bool]>,
    /// The model in its pieces, by its number.
    pieces: Option<u64>,
}

/// What was found, away from the window. It has no place among the parts: another model may be there since.
struct Found {
    of: Wanted,
    /// By the path of each point, which tells a fixing from the others when the model is read again. One that is
    /// not there has nothing to say.
    judged: HashMap<String, Judged>,
    /// What holds each rope, by the path of its part. One that is not there is hidden, or none was looked at.
    ropes: HashMap<String, Tied>,
    /// Why they were not looked at, all of them or those of some models.
    unseen: Option<String>,
    /// Why the pieces that carry them were not looked for.
    uncarried: Option<String>,
}

#[derive(Default)]
struct Judged {
    /// Why it does not hold.
    left_out: Option<Reason>,
    /// The sentence of that, or that it is as near to two places of its rope. Then the same once the parts are broken,
    /// with that a hair decides which piece carries it.
    said: [Option<SharedString>; 2],
    /// Each of its ends that is on a rope, and the place of its line there, in the space of the part.
    on_rope: Vec<(usize, [f64; 3])>,
    /// How far each of its ends is from its part, in the words of `ka inspect`: nothing when it is not.
    away: Vec<String>,
    /// The piece that carries each of its ends, by its number in the part, and its lines.
    carriers: Vec<Option<Carried>>,
}

type Carried = (u32, Arc<Drawing>);

/// What a hand makes of them before the script runs again.
#[derive(Default)]
struct OfHand {
    found: Option<FoundOfHand>,
    followed: Option<Followed>,
    /// What is still true of it, by the path of each point.
    said: HashMap<String, Becomes>,
    /// How many times that was another one.
    heard: usize,
    /// How many times the fixings were gone through for it.
    #[cfg(test)]
    times: usize,
}

/// What it is still true with.
struct Followed {
    /// The number of the reading, and its pieces.
    read: u64,
    pieces: Arc<[Piece]>,
    /// The keys of those that are others than when it was found.
    others: HashSet<String>,
}

/// What was found once the hand let go.
struct FoundOfHand {
    /// The number of the reading that the pieces are put on.
    read: u64,
    pieces: Arc<[Piece]>,
    /// By the point of each.
    fixings: HashMap<usize, OncePut>,
}

/// See [`OncePut`].
#[derive(PartialEq)]
enum Becomes {
    Holds,
    /// With its sentence.
    LeftOut(Reason, SharedString),
    Gone,
}

/// What the fixings that are listed are of, and by what was known then.
#[derive(Clone, Copy, PartialEq)]
struct Of {
    model: u64,
    part: Option<usize>,
    /// See [`Fixings::heard`] and [`OfHand::heard`].
    heard: [usize; 2],
    are_broken: bool,
}

#[derive(Clone)]
struct Listed {
    /// By their places among those of the model. Those of which something is said come first.
    rows: Rc<[usize]>,
    said: usize,
    /// How many hold nothing, and how many are left out as something is hidden, or was taken away.
    wrong: usize,
    left_out: usize,
}

#[derive(Default)]
pub struct Fixings {
    /// That of the model before stays until there is something newer to say.
    found: Option<Found>,
    /// How many times something was found.
    heard: usize,
    of_hand: OfHand,
    /// What is looked for. Dropped, it is given up.
    finding: Option<(Wanted, Way)>,
    /// What is hidden of a model, by what its parts look like.
    hidden: Option<(u64, Arc<Looks>, Arc<[bool]>)>,
    listed: Option<(Of, Listed)>,
    /// The section was drawn open for this image, and for the one before.
    is_drawn: bool,
    is_open: bool,
    /// The same for that of the rope that is chosen.
    pub(super) is_rope_drawn: bool,
    is_rope_open: bool,
    /// The line under the pointer, and the one that is chosen, by their paths.
    over: Option<SharedString>,
    chosen: Option<SharedString>,
    /// The one under the pointer among the ties of a rope.
    pub(super) over_tie: Option<SharedString>,
    /// Around each line that is laid out, by its path: whether it has the keyboard.
    keys: HashMap<String, FocusHandle>,
    /// The height of what is said over the lines.
    head: Rc<Cell<f32>>,
    /// The pieces that carry the one that is lit, or was, with the model in its pieces that they are of.
    carriers: Option<(u64, Vec<Arc<Drawing>>)>,
    /// How much of their lines is there.
    carriers_shown: f32,
    /// As long as a test holds the other end, nothing is found.
    #[cfg(test)]
    gate: Option<async_channel::Receiver<()>>,
}

impl OfHand {
    /// Whether a fixing has no line any more, by the path of its point: the next run gives none.
    fn is_gone(&self, path: &str) -> bool {
        self.said.get(path) == Some(&Becomes::Gone)
    }
}

impl Wanted {
    /// Whether what is found for it says all that another one asks.
    fn answers(&self, asked: &Self) -> bool {
        // Without their pieces, there is nothing more to say.
        let has_pieces = asked.pieces.is_none() || self.pieces == asked.pieces;
        has_pieces && self.model == asked.model && self.hidden == asked.hidden
    }
}

impl Found {
    /// What is said over the lines, of the fixings and then of their pieces: each as long as what it was found for is
    /// what is seen. Its numbers are of nothing else.
    fn over(&self, model: u64, are_broken: bool) -> [Option<&str>; 2] {
        let unseen = self.unseen.as_deref();
        let uncarried = self.uncarried.as_deref();
        [
            unseen.filter(|_| self.of.model == model),
            uncarried.filter(|_| are_broken),
        ]
    }
}

impl Judged {
    /// What is said of it, when the numbers of the pieces are.
    fn said(&self, are_broken: bool) -> Option<&SharedString> {
        self.said[usize::from(are_broken)].as_ref()
    }
}

impl Listed {
    /// Where a line is, from the first one: its top and its bottom.
    fn place(&self, at: usize) -> (f32, f32) {
        let said = at.min(self.said);
        let top = at as f32 * LINE + said as f32 * WHY;
        let why = if at < self.said { WHY } else { 0.0 };
        (top, top + LINE + why)
    }

    fn height(&self) -> f32 {
        self.place(self.rows.len()).0
    }
}

impl Fixings {
    /// Another model is there, or none.
    pub fn leave(&mut self) {
        self.found = None;
        self.of_hand = OfHand::default();
        self.finding = None;
        self.hidden = None;
        self.listed = None;
        self.over = None;
        self.over_tie = None;
        self.chosen = None;
        self.carriers = None;
    }

    /// None is chosen any more. Whether one was.
    pub fn let_go(&mut self) -> bool {
        self.chosen.take().is_some()
    }

    /// None is pointed at any more. Whether one was.
    pub fn look_away(&mut self) -> bool {
        let was_over = self.over_tie.take().is_some();
        self.over.take().is_some() || was_over
    }

    /// Whether the panel shows something of them: their list, or a rope.
    pub(super) fn is_looked_at(&self) -> bool {
        self.is_open || self.is_rope_open
    }

    /// What holds a rope, by the path of its part, and whether that was found of `model`, and not of the one before.
    /// None before it is known.
    pub(super) fn tied(&self, path: &str, model: u64) -> Option<(&Tied, bool)> {
        let found = self.found.as_ref()?;
        Some((found.ropes.get(path)?, found.of.model == model))
    }

    /// The path of the one that is chosen.
    pub(super) fn chosen(&self) -> Option<&SharedString> {
        self.chosen.as_ref()
    }

    /// What becomes of them with these pieces on a reading, by its number.
    pub(super) fn hear_hand(
        &mut self,
        (read, pieces): (u64, Arc<[Piece]>),
        fixings: HashMap<usize, OncePut>,
    ) {
        self.of_hand.followed = None;
        self.of_hand.found = Some(FoundOfHand {
            read,
            pieces,
            fixings,
        });
    }

    /// The model in its pieces, those that carry what is lit, and how much of their lines is there.
    pub(super) fn carriers(&self) -> Option<(u64, &[Arc<Drawing>], f32)> {
        let (of, carriers) = self.carriers.as_ref()?;
        Some((*of, carriers, self.carriers_shown))
    }
}

impl ModelView {
    /// `Fixings`, for the whole model or for the part that is chosen. None where a script says none.
    pub(super) fn fixings_section(
        &mut self,
        is_whole: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let part = match is_whole {
            true => None,
            false => Some(self.part_chosen()?),
        };
        let read = self.shown.as_ref()?.read.clone();
        let read = read.filter(|read| !read.script.made_of.fixings.is_empty())?;
        let listed = self.listed_fixings(&read, part)?;
        let count = listed.rows.len();
        if count == 0 {
            return None;
        }
        let of = part.and_then(|part| read.facts.parts.get(part));
        let of = of.map_or("", |part| part.path.as_str());
        self.sections
            .holds_many((Section::Fixings, is_whole), of, count > MANY);
        self.fixings.is_drawn = self.sections.is_open(Section::Fixings, is_whole);
        let mut note = vec![grouped(count as u64)];
        match listed.wrong {
            0 => {}
            1 => note.push("1 holds nothing".to_owned()),
            many => note.push(format!("{} hold nothing", grouped(many as u64))),
        }
        if listed.left_out > 0 {
            note.push(format!("{} left out", grouped(listed.left_out as u64)));
        }
        let note = note.join(", ");
        let off = fixings_off(&read, &listed.rows, is_whole, cx);
        let model = self.shown.as_ref()?.id();
        let are_broken = self.fixings_carried().is_some();
        let found = self.fixings.found.as_ref();
        let over = found.map(|found| found.over(model, are_broken));
        let [unseen, uncarried] = over.unwrap_or_default();
        let unseen = unseen.map(|why| wrong("fixings-unseen", why, cx));
        let uncarried = uncarried.map(|why| wrong("fixings-uncarried", why, cx));
        let lines = self.fixing_lines(&read, &listed, window, cx);
        let tall = self.fixings.head.clone();
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let height = f32::from(bounds.size.height);
            if tall.replace(height) != height {
                window.request_animation_frame();
            }
        };
        let head = div()
            .relative()
            .flex_none()
            .children(off)
            .children(unseen)
            .children(uncarried)
            .child(canvas(measure, |_, (), _, _| {}).absolute().size_full());
        let body = div().flex().flex_col().pb(px(8.0)).child(head).child(lines);
        let is_finding = self.fixings.finding.is_some();
        let finding = fade("fixings-finding-there", is_finding, HOVER, window, cx);
        let ring = (finding > 0.0).then(|| {
            let ring = ProgressRing::unknown("fixings-finding")
                .size(px(14.0))
                .label("The fixings are being looked at");
            let ring = div().flex_none().opacity(finding).child(ring);
            ring.id("fixings-sought").test_support()
        });
        Some(Drawn {
            section: Section::Fixings,
            label: Some(format!("Fixings, {note}").into()),
            note: Some((note.into(), 1.0)),
            dot: 0.0,
            beside: ring.map(IntoElement::into_any_element),
            focus: self.sections.title(Section::Fixings, cx),
            body: body.into_any_element(),
        })
    }

    /// Those that a part is in, or that its point is, or all of them: found once for the same ones.
    fn listed_fixings(&mut self, read: &Loaded, part: Option<usize>) -> Option<Listed> {
        let of = Of {
            model: self.shown.as_ref()?.id(),
            part,
            heard: [self.fixings.heard, self.fixings.of_hand.heard],
            are_broken: self.fixings_carried().is_some(),
        };
        if let Some((_, listed)) = self.fixings.listed.as_ref().filter(|(it, _)| *it == of) {
            return Some(listed.clone());
        }
        let all = &read.script.made_of.fixings;
        let own = all.iter().enumerate();
        let own = own.filter(|(_, fixing)| is_listed(read, fixing, part));
        let of_hand = &self.fixings.of_hand;
        let rows = own.map(|(at, _)| at);
        let rows = rows.filter(|at| !of_hand.is_gone(path_of(read, *at)));
        let mut rows: Vec<usize> = rows.collect();
        let state = |at: usize| self.state_of(path_of(read, at), of.are_broken);
        let is_said = |at: usize| state(at).1.is_some();
        // What holds the part to something else is what is looked for: what it holds inside comes after.
        rows.sort_by_cached_key(|at| (!is_said(*at), is_within(read, &all[*at], part)));
        let count = |why: Reason| {
            let own = rows.iter();
            own.filter(|at| state(**at).0 == Some(why)).count()
        };
        let left_out = [Reason::Hidden, Reason::TakenAway, Reason::MovedByHand];
        let left_out = left_out.into_iter().map(count).sum::<usize>();
        let wrong = count(Reason::TooFar);
        let said = rows.partition_point(|at| is_said(*at));
        // What is not listed any more is neither pointed at nor chosen.
        let is_there = |path: &str| rows.iter().any(|at| path_of(read, *at) == path);
        let [over, chosen] = [&self.fixings.over, &self.fixings.chosen]
            .map(|path| path.clone().filter(|path| is_there(path)));
        (self.fixings.over, self.fixings.chosen) = (over, chosen);
        let listed = Listed {
            rows: rows.into(),
            said,
            wrong,
            left_out,
        };
        self.fixings.listed = Some((of, listed.clone()));
        Some(listed)
    }

    /// What was found of a fixing, by its path. None when there is nothing to say, or not yet.
    fn judged(&self, path: &str) -> Option<&Judged> {
        self.fixings.found.as_ref()?.judged.get(path)
    }

    /// Why a fixing does not hold, and what is said of it, by its path. What a hand did since the last run comes first,
    /// but for one that is hidden, or not looked at: nothing that is moved changes that.
    fn state_of(&self, path: &str, are_broken: bool) -> (Option<Reason>, Option<&SharedString>) {
        let judged = self.judged(path);
        let reason = judged.and_then(|judged| judged.left_out);
        let last = (reason, judged.and_then(|judged| judged.said(are_broken)));
        match (self.fixings.of_hand.said.get(path), reason) {
            (Some(Becomes::LeftOut(Reason::TakenAway, why)), _) => {
                (Some(Reason::TakenAway), Some(why))
            }
            (_, Some(Reason::Hidden | Reason::NotLookedAt)) => last,
            (Some(Becomes::LeftOut(reason, why)), _) => (Some(*reason), Some(why)),
            (Some(Becomes::Holds), Some(Reason::TooFar | Reason::MovedByHand)) => (None, None),
            _ => last,
        }
    }

    /// Whether a hand undid a fixing, by its path: what it held, it does not hold any more. The same look as its line
    /// under `Fixings`, so that a rope does not say otherwise.
    pub(super) fn is_undone_by_hand(&self, path: &str) -> bool {
        let (reason, _) = self.state_of(path, false);
        matches!(reason, Some(Reason::MovedByHand | Reason::TakenAway))
    }

    /// Before each image: what is still true, with these pieces, of what a hand made of the fixings. Once the script ran
    /// again, that stays as long as nothing newer is known of them, if it is looked for. A drag gives other pieces at each
    /// move, of which the same ones go: the fixings are gone through for the first alone.
    pub(super) fn follow_hand(&mut self, pieces: Option<Arc<[Piece]>>) {
        let Some(shown) = &self.shown else { return };
        let (model, id, Some(read)) = (shown.id(), shown.read_id(), &shown.read) else {
            return;
        };
        let is_looked_at = self.fixings.is_looked_at();
        let last = self.fixings.found.as_ref();
        let is_known = !is_looked_at || last.is_some_and(|last| last.of.model == model);
        let of_hand = &mut self.fixings.of_hand;
        let found = of_hand.found.as_ref().filter(|found| found.read == id);
        let said = match found.zip(pieces) {
            Some((found, pieces)) => {
                let followed = of_hand.followed.as_mut().filter(|it| it.read == id);
                if let Some(followed) = &followed
                    && Arc::ptr_eq(&followed.pieces, &pieces)
                {
                    return;
                }
                let others = others(&found.pieces, &pieces);
                if let Some(followed) = followed
                    && followed.others.len() == others.len()
                    && others.iter().all(|key| followed.others.contains(*key))
                {
                    followed.pieces = pieces.clone();
                    return;
                }
                let said = still_so(read, found, &others);
                let others = others.into_iter().map(str::to_owned).collect();
                #[cfg(test)]
                {
                    of_hand.times += 1;
                }
                of_hand.followed = Some(Followed {
                    read: id,
                    pieces,
                    others,
                });
                said
            }
            None if is_known => {
                of_hand.followed = None;
                HashMap::new()
            }
            None => return,
        };
        if of_hand.said != said {
            of_hand.said = said;
            of_hand.heard += 1;
        }
    }

    /// The pieces that carry the ends of a fixing, by its path. Nothing unless they are looked at.
    fn carriers_of(&self, path: &str) -> &[Option<Carried>] {
        let are_broken = self.fixings_carried().is_some();
        let judged = self.judged(path).filter(|_| are_broken);
        judged.map_or(&[], |judged| &judged.carriers[..])
    }

    /// The place of a fixing among those of the model that is shown, by its path.
    fn fixing_at(&self, path: &str) -> Option<usize> {
        let read = self.shown.as_ref()?.read.as_ref()?;
        let count = read.script.made_of.fixings.len();
        (0..count).find(|at| path_of(read, *at) == path)
    }

    /// The one under the pointer in a list, or else the one that is chosen, while such a section is open: by its
    /// place among those of the model that is shown.
    fn lit_fixing(&self) -> Option<usize> {
        let fixings = &self.fixings;
        let over = fixings.over_tie.as_ref().or(fixings.over.as_ref());
        let path = over.or(fixings.chosen.as_ref());
        self.fixing_at(path.filter(|_| fixings.is_looked_at())?)
    }

    /// Where a fixing on a rope is on its line, in the space of the part of that rope: of the rope that is chosen when it
    /// is between two, otherwise of the first. None for another one, and as long as it is not known of this very model.
    pub(super) fn place_on_rope(&self, at: usize) -> Option<(usize, Vec3)> {
        let shown = self.shown.as_ref()?;
        let read = shown.read.as_ref()?;
        let found = self.fixings.found.as_ref()?;
        let judged = found.judged.get(path_of(read, at));
        let judged = judged.filter(|_| found.of.model == shown.id())?;
        let ends = read.script.made_of.fixings[at].ends.all();
        let places = judged.on_rope.iter();
        let mut places = places.filter_map(|&(end, place)| Some((ends.get(end)?.part, place)));
        let chosen = self.part_chosen();
        let first = places.clone().next();
        let (part, place) = places.find(|(part, _)| Some(*part) == chosen).or(first)?;
        Some((part, Vec3::from_array(place.map(|it| it as f32))))
    }

    /// The point of the one that is lit.
    pub(super) fn lit_point(&self) -> Option<usize> {
        let at = self.lit_fixing()?;
        let read = self.shown.as_ref()?.read.as_ref()?;
        Some(read.script.made_of.fixings.get(at)?.point)
    }

    /// The lines in sight, and the one that has the keyboard: what is not laid out hears no key.
    fn fixing_lines(
        &mut self,
        read: &Loaded,
        listed: &Listed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // Before they are laid out, as many as a window shows.
        let seen = self.sections.seen(Section::Fixings);
        let (from, to) = seen.unwrap_or((0.0, 2000.0));
        let head = self.fixings.head.get();
        let (from, to) = (from - head - AROUND, to - head + AROUND);
        let mut before = mem::take(&mut self.fixings.keys);
        let held = before
            .iter()
            .find(|(_, keys)| keys.contains_focused(window, cx))
            .map(|(path, _)| path.clone());
        let mut rows = Vec::new();
        for (at, row) in listed.rows.iter().enumerate() {
            let (top, bottom) = listed.place(at);
            let path = path_of(read, *row);
            let is_seen = bottom > from && top < to;
            if !is_seen && held.as_deref() != Some(path) {
                continue;
            }
            let keys = before.remove(path).unwrap_or_else(|| cx.focus_handle());
            let line = self.fixing_line(read, *row, window, cx);
            // Its button as well as itself.
            let has_keys = keys.contains_focused(window, cx);
            let line = line.track_focus(&keys).absolute();
            let line = line.children(sections::stop(has_keys));
            rows.push(line.top(px(top)).h(px(bottom - top)).left_0().right_0());
            self.fixings.keys.insert(path.to_owned(), keys);
        }
        // Nothing says that the pointer left one that is not there any more.
        let is_laid = |path: &str| self.fixings.keys.contains_key(path);
        if !self.fixings.over.as_ref().is_some_and(|path| is_laid(path)) {
            self.fixings.over = None;
        }
        let all = div()
            .id("fixing-lines")
            .role(Role::List)
            .aria_label("Fixings")
            .relative()
            .flex_none()
            .h(px(listed.height()))
            .children(rows);
        div().flex_none().child(all)
    }

    /// A line. All that it holds between two images goes by its path, and not by its row: another one may come
    /// there.
    fn fixing_line(
        &self,
        read: &Loaded,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = palette(cx);
        let fixing = &read.script.made_of.fixings[at];
        let path = SharedString::from(path_of(read, at).to_owned());
        // No path has this sign before a letter.
        let words_of = |part: &str| SharedString::from(format!("fixing-{path}~{part}"));
        let id = |part: &str| ElementId::Name(words_of(part));
        let name = under_root(read, fixing.point);
        let role = read.facts.parts[fixing.point].role.as_deref();
        let role = role.map(|role| SharedString::from(shown(role)));
        // The numbers are of the pieces that are looked at.
        let carriers = self.carriers_of(&path);
        // How far it is, once that is known of this very model.
        let model = self.shown.as_ref().map(Model::id);
        let found = self.fixings.found.as_ref();
        let found = found.filter(|found| Some(found.of.model) == model);
        let far = found.and_then(|found| found.judged.get(&*path));
        let far = far.map_or(&[][..], |judged| &judged.away[..]);
        let ends = fixing.ends.all().iter().enumerate().map(|(at, end)| {
            let name = under_root(read, end.part);
            let far = far.get(at).map_or("", String::as_str);
            match carriers.get(at) {
                Some(Some((piece, _))) => format!("{name}{far}, piece {piece}"),
                _ => format!("{name}{far}"),
            }
        });
        let mut ends: Vec<String> = ends.collect();
        if matches!(fixing.ends, Ends::Anchored(_)) {
            ends.push("outside".to_owned());
        }
        if let Ends::Undone { gone, .. } = &fixing.ends {
            ends.push(format!("{}, taken away", shown(gone)));
        }
        let are_broken = self.fixings_carried().is_some();
        let (left_out, why) = self.state_of(&path, are_broken);
        // As in the table of `ka inspect`. Why is over the lines, once for all of them.
        if left_out == Some(Reason::NotLookedAt) {
            ends.push("not looked at".to_owned());
        }
        let is_error = left_out == Some(Reason::TooFar);
        let why = why.cloned();
        let mut words = vec![name.to_string()];
        words.extend(role.as_ref().map(ToString::to_string));
        words.extend(ends.iter().cloned());
        words.extend(why.as_ref().map(ToString::to_string));
        let is_chosen = self.fixings.chosen.as_ref() == Some(&path);
        let chosen = fade(id("on"), is_chosen, HOVER, window, cx);
        let name = CutText::new(words_of("name"), name);
        let first = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(20.0))
            .text_size(px(12.5))
            .text_color(colors.text)
            .child(div().flex_1().min_w_0().child(name))
            .children(role.map(|role| {
                div()
                    .flex_none()
                    .max_w(px(96.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(11.5))
                    .text_color(colors.faint)
                    .child(role)
            }));
        let second = div()
            .h(px(17.0))
            .text_size(px(11.5))
            .line_height(px(17.0))
            .text_color(colors.mute)
            .child(CutText::new(words_of("ends"), ends.join(" · ")));
        let why = why.map(|why| {
            let whole = why.clone();
            div()
                .id(id("why"))
                .text_size(px(11.5))
                .line_height(px(WHY_ROW))
                .line_clamp(WHY_ROWS)
                .text_ellipsis()
                .text_color(if is_error { colors.fail } else { colors.wait })
                .tooltip(move |_, cx| Tooltip::view(whole.clone(), cx))
                .child(why)
        });
        let gone_to = path.clone();
        let own = div()
            .id(ElementId::Name(format!("fixing-{path}").into()))
            .role(Role::ListItem)
            .aria_label(words.join(", "))
            .aria_selected(is_chosen)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .pt(px(3.0))
            .pl(px(SIDE))
            .pr(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.go_to_fixing(&gone_to, None, cx)))
            .child(first)
            .child(second)
            .children(why);
        let own = sections::keyed(own, &format!("fixing-{path}"), window, cx);
        let own = hoverable(own, move |line, hover| line.bg(colors.hover.opacity(hover)));
        let from = fixing.line.clone();
        let from = from.filter(|_| self.scripting.has_script());
        let button = from.map(|(script, number)| {
            let stop = sections::stop_of(&words_of("line"), window, cx);
            let button = Button::icon(id("line"), Icon::Lucide("code"), "Its line in the script");
            let button =
                button
                    .track_focus(&stop)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.scripting
                            .seek_line(script.to_path_buf(), number as usize);
                        let by_keys = window.last_input_was_keyboard();
                        view.turn_side(true, by_keys, window, cx);
                    }));
            div().flex_none().pt(px(6.0)).pr(px(9.0)).child(button)
        });
        let around = div()
            .id(id("around"))
            .size_full()
            .flex()
            .items_start()
            .bg(colors.sel.opacity(chosen))
            .on_hover(cx.listener(move |view, is_there: &bool, _, cx| {
                view.point_at_fixing(&path, *is_there, cx);
            }))
            .child(own)
            .children(button)
            .test_support();
        div().child(around)
    }

    fn point_at_fixing(&mut self, path: &SharedString, is_there: bool, cx: &mut Context<Self>) {
        let over = &mut self.fixings.over;
        match is_there {
            true => *over = Some(path.clone()),
            // The next line may have said it first.
            false => drop(over.take_if(|it| *it == *path)),
        }
        cx.notify();
    }

    /// The same on the line of a tie.
    pub(super) fn point_at_tie(
        &mut self,
        path: &SharedString,
        is_there: bool,
        cx: &mut Context<Self>,
    ) {
        let over = &mut self.fixings.over_tie;
        match is_there {
            true => *over = Some(path.clone()),
            false => drop(over.take_if(|it| *it == *path)),
        }
        cx.notify();
    }

    /// A click on its line: the camera goes near what it holds, on the parts where the picture shows them. From a rope,
    /// near what is at the other end alone: the rope may be as long as the model.
    pub(super) fn go_to_fixing(
        &mut self,
        path: &SharedString,
        rope: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let Some((at, read)) = self.fixing_at(path).zip(read) else {
            return;
        };
        let ends = read.script.made_of.fixings[at].ends.all().iter();
        let is_other = |part: usize| Some(part) != rope;
        let has_other = ends.clone().any(|end| is_other(end.part));
        let ends: Vec<usize> = ends
            .filter(|end| !has_other || is_other(end.part))
            .map(|end| end.part)
            .collect();
        let framed = self.pieces_framed();
        let bounds_of = |parts: &[usize]| {
            let keys = parts.iter().flat_map(|part| pieces_of(read, *part));
            let keys: HashSet<PieceKey> = keys.collect();
            match framed {
                Some((prepared, apart)) => prepared.bounds_apart_of(&keys, apart),
                None => {
                    let shown = self.shown.as_ref();
                    shown.and_then(|shown| (*shown.ready).as_ref().bounds_of(&keys))
                }
            }
        };
        let each = ends
            .iter()
            .filter_map(|part| Some((*part, bounds_of(&[*part])?)));
        let each: Vec<(usize, Bounds3)> = each.collect();
        // Apart, the point stays where the pieces left it.
        let point = framed.is_none().then(|| {
            let point = read.script.made_of.fixings[at].point;
            read.model
                .parts
                .get(point)
                .map(|it| it.world.w_axis.truncate())
        });
        let around = match (&each[..], point.flatten()) {
            ([one, other], point) => {
                let (small, large) = match room(&one.1) <= room(&other.1) {
                    true => (one, other),
                    false => (other, one),
                };
                match point {
                    // What is gone near is the point, with what is around it of the smaller part.
                    Some(at) => {
                        let held = Held {
                            to: large.0,
                            point: Some((at, small.0, small.1)),
                        };
                        Some((self.pose.around_point(&small.1, at), Some(held)))
                    }
                    // What holds a part to what covers it is seen by that part, under what may hide it.
                    None if room(&small.1) < room(&large.1) * SMALLER => {
                        let held = Held {
                            to: large.0,
                            point: None,
                        };
                        Some((small.1, Some(held)))
                    }
                    None => Some((small.1.and(large.1), None)),
                }
            }
            _ => bounds_of(&ends).map(|around| (around, None)),
        };
        self.fixings.chosen = Some(path.clone());
        if let Some((around, held_to)) = around {
            self.come_near_held(&around, held_to, cx);
        }
        cx.notify();
    }

    /// A click on the mark of a point, by its row: chooses the line of what it holds, which comes in sight.
    /// Whether it has one.
    pub(super) fn choose_fixing(&mut self, row: usize, cx: &mut Context<Self>) -> bool {
        let point = self.parts.tree().object_of(row);
        let at = point.filter(|_| self.fixings.is_looked_at());
        let Some(at) = at.and_then(|point| self.fixing_marked(point)) else {
            return false;
        };
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let Some(path) = read.map(|read| path_of(read, at).to_owned()) else {
            return false;
        };
        self.fixings.chosen = Some(path.into());
        let place = self.fixings.listed.as_ref().and_then(|(_, listed)| {
            let at = listed.rows.iter().position(|row| *row == at)?;
            Some(listed.place(at))
        });
        if let Some((top, bottom)) = place.filter(|_| self.fixings.is_open) {
            let head = self.fixings.head.get();
            let place = (head + top, head + bottom);
            self.sections.bring(Section::Fixings, place, cx);
        }
        cx.notify();
        true
    }

    /// What a point of the model holds, by its place among the fixings, when that is listed.
    pub(super) fn fixing_marked(&self, point: usize) -> Option<usize> {
        let shown = self.shown.as_ref()?;
        let read = shown.read.as_ref()?;
        let all = &read.script.made_of.fixings;
        // They are in the order of their points.
        let at = all.binary_search_by_key(&point, |it| it.point).ok()?;
        // It is asked of each point at each image: the rows are not gone through for it.
        if self.fixings.of_hand.is_gone(path_of(read, at)) {
            return None;
        }
        let (of, _) = self.fixings.listed.as_ref()?;
        let listed = is_listed(read, &all[at], of.part);
        (listed && of.model == shown.id()).then_some(at)
    }

    /// The model in its pieces, by its number, when it is looked at and the pieces that carry the fixings are
    /// known.
    fn fixings_carried(&self) -> Option<u64> {
        let (prepared, _) = self.pieces_framed()?;
        let known = self.fixings.found.as_ref()?.of.pieces;
        known.filter(|id| *id == prepared.id)
    }

    /// Escape: whether there was one to let go of, in the list.
    pub(super) fn let_go_of_fixing(&mut self, cx: &mut Context<Self>) -> bool {
        let was_there = self.fixings.is_looked_at() && self.fixings.let_go();
        if was_there {
            cx.notify();
        }
        was_there
    }

    /// Finds the parts that the one that is lit holds. A piece that carries it has its own lines. Whether
    /// there is one.
    pub(super) fn point_fixing(&mut self) -> bool {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let Some((at, read)) = self.lit_fixing().zip(read) else {
            return false;
        };
        let carriers = self.carriers_of(path_of(read, at));
        let ends = read.script.made_of.fixings[at].ends.all().iter();
        let whole = ends.enumerate().filter(|(at, _)| {
            let carrier = carriers.get(*at);
            !carrier.is_some_and(Option::is_some)
        });
        let keys = whole.flat_map(|(_, end)| pieces_of(read, end.part));
        let mut keys: Vec<PieceKey> = keys.collect();
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() {
            return false;
        }
        self.pointed.0 = keys;
        true
    }

    /// Once the panel is laid out: whether it has the section open, or that of a rope, what is to be found, and how
    /// much of its marks and of the pieces that carry the one that is lit is there.
    pub(super) fn settle_fixings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = mem::take(&mut self.fixings.is_drawn);
        let is_rope_open = mem::take(&mut self.fixings.is_rope_drawn);
        let was_open = mem::replace(&mut self.fixings.is_open, is_open);
        let was_rope_open = mem::replace(&mut self.fixings.is_rope_open, is_rope_open);
        if (was_open, was_rope_open) != (is_open, is_rope_open) {
            // What is lit was looked for before.
            window.request_animation_frame();
        }
        if !is_open {
            self.fixings.over = None;
        }
        if !is_rope_open {
            self.fixings.over_tie = None;
        }
        self.find_fixings(window, cx);
        let is_marked = self.fixings.is_looked_at() && self.can_be_marked(cx);
        self.marking.held = fade("fixings-marked", is_marked, HOVER, window, cx);

        // Nothing is around what is compared.
        let lit = self.lit_fixing().filter(|_| !self.comparing.is_on());
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let carriers = lit.zip(read);
        let carriers = carriers.map(|(at, read)| self.carriers_of(path_of(read, at)));
        let carriers = carriers.unwrap_or_default().iter().flatten();
        let carriers: Vec<Arc<Drawing>> = carriers.map(|(_, lines)| lines.clone()).collect();
        let has_carriers = !carriers.is_empty();
        if let Some(id) = self.fixings_carried().filter(|_| has_carriers) {
            self.fixings.carriers = Some((id, carriers));
        }
        let shown = fade("fixing-carriers", has_carriers, HOVER, window, cx);
        self.fixings.carriers_shown = shown;
        if shown <= 0.0 {
            self.fixings.carriers = None;
        }
    }

    /// Asks for what is not known of the fixings, away from the window, while such a section is open. Nothing is asked
    /// while a hand changes something: each step of it would ask again.
    fn find_fixings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.shown.as_ref().map(Model::id);
        // Another model does not wait for the one before.
        self.fixings
            .finding
            .take_if(|(of, _)| Some(of.model) != model);
        if !self.fixings.is_looked_at() || self.trials.is_held() || self.is_setting_moved() {
            return;
        }
        let (Some(shown), Some(looks)) = (&self.shown, self.trials.looks().cloned()) else {
            return;
        };
        let Some(read) = shown.read.clone() else {
            return;
        };
        let model = shown.id();
        let known = self.fixings.hidden.as_ref();
        let known = known.filter(|(of, known, _)| *of == model && Arc::ptr_eq(known, &looks));
        let hidden = match known {
            Some((.., hidden)) => hidden.clone(),
            None => hidden_of(&read, &looks),
        };
        self.fixings.hidden = Some((model, looks.clone(), hidden.clone()));
        let prepared = self.pieces_framed().map(|(prepared, _)| prepared.clone());
        let wanted = Wanted {
            model,
            hidden,
            pieces: prepared.as_ref().map(|prepared| prepared.id),
        };
        let found = self.fixings.found.as_ref();
        if found.is_some_and(|found| found.of.answers(&wanted)) {
            // What is looked for is not wanted any more, and would come over what is.
            if self.fixings.finding.take().is_some() {
                window.request_animation_frame();
            }
            return;
        }
        let finding = self.fixings.finding.as_ref();
        if finding.is_some_and(|(of, _)| of.answers(&wanted)) {
            return;
        }
        let made = prepared.zip(self.shards().map(|shards| shards.told()));
        let is_wanted = Wish::default();
        let still = is_wanted.clone();
        #[cfg(test)]
        let gate = self.fixings.gate.clone();
        let of = wanted.clone();
        let found = cx.background_spawn(async move {
            #[cfg(test)]
            {
                if let Some(gate) = gate {
                    // An error is that the test let go of it.
                    let _ = gate.recv().await;
                }
            }
            look_at(&read, &looks, made.as_ref(), &still, of)
        });
        let task = cx.spawn(async move |view, cx| {
            let found = found.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.fixings.finding = None;
                view.fixings.heard += 1;
                view.fixings.found = Some(found);
                cx.notify();
            });
        });
        self.fixings.finding = Some((wanted, Way::new(is_wanted, task)));
        // The title says it.
        window.request_animation_frame();
    }

    /// The parts of what is lit, and how many pieces that carry it have their lines.
    #[cfg(test)]
    pub fn fixing_lit(&self) -> (Vec<usize>, usize) {
        let mut parts: Vec<usize> = match self.pointed.1 > 0.0 {
            true => self.pointed.0.iter().map(|piece| piece.part).collect(),
            false => Vec::new(),
        };
        parts.dedup();
        let carriers = self.fixings.carriers();
        (parts, carriers.map_or(0, |(_, carriers, _)| carriers.len()))
    }

    /// How many times the fixings were gone through to know what is still true of what a hand made of them.
    #[cfg(test)]
    pub fn times_followed(&self) -> usize {
        self.fixings.of_hand.times
    }

    /// Whether something was looked for of the fixings.
    #[cfg(test)]
    pub fn has_sought_fixings(&self) -> bool {
        self.fixings.finding.is_some() || self.fixings.found.is_some()
    }

    /// The paths of those that are listed, in their order.
    #[cfg(test)]
    pub fn fixings_listed(&self) -> Vec<String> {
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let listed = self.fixings.listed.as_ref();
        let rows = read.zip(listed).map(|(read, (_, listed))| {
            let rows = listed.rows.iter();
            rows.map(|at| path_of(read, *at).to_owned()).collect()
        });
        rows.unwrap_or_default()
    }

    /// How many times something was found, how many ends have a piece, and how many outlines there are for them.
    #[cfg(test)]
    pub fn fixings_found(&self) -> [usize; 3] {
        let judged = self
            .fixings
            .found
            .iter()
            .flat_map(|found| found.judged.values());
        let carriers = judged.flat_map(|judged| judged.carriers.iter().flatten());
        let outlines: Vec<_> = carriers.map(|(_, lines)| Arc::as_ptr(lines)).collect();
        let apart: HashSet<_> = outlines.iter().collect();
        [self.fixings.heard, outlines.len(), apart.len()]
    }

    /// The searches that begin from now on wait until the test lets go of the other end. None holds none.
    #[cfg(test)]
    pub fn hold_fixings(&mut self, gate: Option<async_channel::Receiver<()>>) {
        self.fixings.gate = gate;
    }
}

/// Under this share of the room of the larger end of a fixing, the smaller one is not about as large: it is gone
/// near alone.
const SMALLER: f32 = 0.5;

/// The room that a box takes, a flat one too.
fn room(bounds: &Bounds3) -> f32 {
    let size = bounds.size();
    let size = size.max(Vec3::splat(size.max_element() * 0.01));
    size.x * size.y * size.z
}

/// The path of the point of a fixing, by its place among those of a model: it tells it from the others when the model
/// is read again.
fn path_of(read: &Loaded, at: usize) -> &str {
    let point = read.script.made_of.fixings[at].point;
    &read.facts.parts[point].path
}

/// Whether a part, or a point, is this one or is in it, however deep.
pub(super) fn is_in(read: &Loaded, part: usize, holder: usize) -> bool {
    let parts = &read.model.parts;
    let mut holders = iter::successors(Some(part), |&part| parts[part].parent);
    holders.any(|it| it == holder)
}

/// Whether a fixing is listed for a part: its point, or one of its ends, is in it. All of them are for the whole model.
fn is_listed(read: &Loaded, fixing: &Fixing, part: Option<usize>) -> bool {
    part.is_none_or(|part| {
        let mut ends = fixing.ends.all().iter();
        is_in(read, fixing.point, part) || ends.any(|end| is_in(read, end.part, part))
    })
}

/// Whether a fixing holds two parts that are both in this one: it holds the part to nothing else.
fn is_within(read: &Loaded, fixing: &Fixing, part: Option<usize>) -> bool {
    let Some(part) = part else { return false };
    let mut ends = fixing.ends.all().iter();
    matches!(fixing.ends, Ends::Between(_)) && ends.all(|end| is_in(read, end.part, part))
}

/// The keys of the pieces that are others in `now` than they were `then`, or that are in one of the two alone. What is
/// dragged keeps its place in the list, or comes at its end: no map is made then.
fn others<'a>(then: &'a [Piece], now: &'a [Piece]) -> HashSet<&'a str> {
    let both = || then.iter().zip(now);
    if both().all(|(one, other)| one.key == other.key) {
        let moved = both().filter(|(one, other)| one.does != other.does);
        let moved = moved.map(|(one, _)| one);
        let count = then.len().min(now.len());
        let alone = then[count..].iter().chain(&now[count..]);
        return moved.chain(alone).map(|it| &*it.key).collect();
    }
    let (then, now) = (by_key(then), by_key(now));
    let is_another =
        |key: &&str| then.get(*key).map(|it| &it.does) != now.get(*key).map(|it| &it.does);
    let keys = then.keys().chain(now.keys()).copied();
    keys.filter(is_another).collect()
}

/// What is still true, once these pieces are others, of what was found: nothing of a fixing whose point, or a part of it,
/// is one of them, or in one.
fn still_so(
    read: &Loaded,
    found: &FoundOfHand,
    others: &HashSet<&str>,
) -> HashMap<String, Becomes> {
    let all = &read.script.made_of.fixings;
    let path = |part: usize| read.facts.parts[part].path.as_str();
    let is_another = |part: usize| {
        let mut holders = iter::successors(Some(path(part)), |path| Some(path.rsplit_once('/')?.0));
        holders.any(|key| others.contains(key))
    };
    let still = found.fixings.iter().filter_map(|(point, once_put)| {
        // They are in the order of their points.
        let at = all.binary_search_by_key(point, |it| it.point).ok()?;
        let ends = all[at].ends.all().iter().map(|end| end.part);
        if ends.chain([*point]).any(is_another) {
            return None;
        }
        let becomes = match once_put {
            OncePut::Holds => Becomes::Holds,
            OncePut::LeftOut(it, _) => Becomes::LeftOut(it.reason, sentence(&it.what).into()),
            OncePut::Gone => Becomes::Gone,
        };
        Some((path(*point).to_owned(), becomes))
    });
    still.collect()
}

/// A part, or a point, under the root of its model: the name of the root says nothing there.
pub(super) fn under_root(read: &Loaded, part: usize) -> SharedString {
    let mut root = part;
    while let Some(up) = read.model.parts[root].parent {
        root = up;
    }
    let path = |part: usize| read.facts.parts[part].path.as_str();
    let under = path(part).strip_prefix(path(root));
    let under = under.and_then(|under| under.strip_prefix('/'));
    shown(under.unwrap_or(path(part))).into()
}

/// What is drawn of a part.
fn pieces_of(read: &Loaded, part: usize) -> impl Iterator<Item = PieceKey> {
    let mesh = read.model.parts[part].mesh;
    let surfaces = mesh.map_or(&[][..], |mesh| &read.model.meshes[mesh].surfaces);
    surfaces.iter().map(move |surface| PieceKey {
        part,
        material: surface.material,
    })
}

/// What is hidden of the points, of the parts that they hold and of the ropes, always in one order: a colour or a
/// texture changes nothing of what is said of them. A rope that nothing holds is said to be free.
fn hidden_of(read: &Loaded, looks: &Looks) -> Arc<[bool]> {
    let made_of = &read.script.made_of;
    let all = &made_of.fixings;
    let points = all.iter().map(|fixing| looks.hides(fixing.point));
    let parts = all.iter().flat_map(|fixing| fixing.ends.all());
    let ropes = made_of.ropes.iter().enumerate();
    let ropes = ropes.filter_map(|(part, rope)| rope.as_ref().map(|_| part));
    let parts: BTreeSet<usize> = parts.map(|end| end.part).chain(ropes).collect();
    let parts = parts.into_iter().flat_map(|part| {
        let pieces = pieces_of(read, part).map(move |piece| looks.of(piece).hidden);
        iter::once(looks.hides(part)).chain(pieces)
    });
    points.chain(parts).collect()
}

/// That a project does not turn `destruction` on: a build then leaves them out, but for what holds a rope.
/// Where it says nothing of it, `Pieces` has the lines to write already when a part asks for some.
fn fixings_off(
    read: &Loaded,
    rows: &[usize],
    is_whole: bool,
    cx: &mut Context<ModelView>,
) -> Option<Div> {
    let made_of = &read.script.made_of;
    let left_out = rows.iter().filter(|at| {
        let fixing = made_of.fixings.get(**at);
        fixing.is_some_and(|fixing| !made_of.is_on_rope(fixing))
    });
    let first = *left_out.clone().min()?;
    let is_said_here = is_whole && !read.script.asks_for_destruction;
    match read.modules() {
        Ok(modules) => match modules.destruction {
            Some(true) => None,
            Some(false) => {
                let fixing = made_of.fixings.get(first)?;
                let id = &read.facts.parts.get(fixing.point)?.id;
                let what = turned_off(fixing, id, left_out.count());
                Some(says("fixings-off", &what, cx))
            }
            None => is_said_here.then(|| to_write(cx)),
        },
        Err(why) => is_said_here.then(|| {
            let why = format!("{}: {why}. No module is on", project::FILE);
            wrong("fixings-module", &why, cx)
        }),
    }
}

/// Looks at the fixings of a model, with the pieces that carry them when it is `made` in its pieces: what there is to
/// say of each, by its path, and why some were not looked at, or their pieces. It takes the time to measure each to
/// its parts, unless it is not wanted any more: what it gives is then for nobody. `of` is what it is asked for.
fn look_at(
    read: &Loaded,
    looks: &Looks,
    made: Option<&(Arc<Prepared>, Told)>,
    is_wanted: &Wish,
    of: Wanted,
) -> Found {
    let (model, made_of) = (&*read.model, &*read.script.made_of);
    let still = is_wanted.clone();
    let known = fixings::facts(model, made_of, looks, move || still.is_there());
    let (mut facts, refused) = match known {
        Ok(known) => known,
        Err(why) => {
            return Found {
                of,
                judged: HashMap::new(),
                ropes: HashMap::new(),
                unseen: Some(why),
                uncarried: None,
            };
        }
    };
    let carriers = made.map(|made| carry(&made_of.fixings, &mut facts, made, is_wanted));
    let (carriers, uncarried) = match carriers {
        Some(Ok(carriers)) => (carriers, None),
        Some(Err(Cut)) => {
            // Which ones were found goes by their order alone.
            for end in facts.iter_mut().flat_map(|facts| &mut facts.ends) {
                (end.piece, end.beside) = (None, None);
            }
            (Vec::new(), Some(fixings::no_carriers(facts.len())))
        }
        None => (Vec::new(), None),
    };
    let ropes = ropes::facts(model, made_of, looks, &facts, || is_wanted.is_there());
    // By the place of each fixing among those of the model.
    let mut ties: HashMap<usize, Vec<&TieFacts>> = HashMap::new();
    for tie in ropes.iter().flat_map(|rope| &rope.ties) {
        ties.entry(tie.row).or_default().push(tie);
    }
    let mut carriers = carriers.into_iter();
    let mut judged = HashMap::new();
    for (row, facts) in facts.into_iter().enumerate() {
        let ties = ties.remove(&row).unwrap_or_default();
        // In the words of the commands.
        let places = ties.iter().filter_map(|tie| tie.what.as_deref());
        let mut said: Vec<String> = places.map(sentence).collect();
        let whole = said.len();
        let found = facts.findings().into_iter();
        said.extend(found.map(|finding| sentence(&finding.what)));
        // Of one that holds, the last ones are of its pieces.
        let whole = match facts.left_out {
            Some(_) => &said[..],
            None => &said[..whole],
        };
        let joined = |said: &[String]| -> Option<SharedString> {
            (!said.is_empty()).then(|| said.join(" ").into())
        };
        let one = Judged {
            left_out: facts.left_out,
            said: [joined(whole), joined(&said)],
            on_rope: ties.iter().map(|tie| (tie.end, tie.at)).collect(),
            away: facts.ends.iter().map(|end| away(end.distance)).collect(),
            carriers: carriers.next().unwrap_or_default(),
        };
        let [_, said] = &one.said;
        let has_place = said.is_some() || !one.on_rope.is_empty();
        let is_carried = one.carriers.iter().any(Option::is_some);
        let is_far = one.away.iter().any(|far| !far.is_empty());
        if one.left_out.is_some() || has_place || is_carried || is_far {
            judged.insert(facts.path, one);
        }
    }
    Found {
        of,
        judged,
        ropes: tied(read, &ropes),
        unseen: refusals(&refused),
        uncarried,
    }
}

/// What is said over the lines of the models whose fixings are not looked at. None when there is none.
fn refusals(refused: &[Finding]) -> Option<String> {
    let first = refused.iter().take(MOST_REFUSED);
    let mut said: Vec<String> = first.map(|finding| sentence(&finding.what)).collect();
    match refused.len().saturating_sub(MOST_REFUSED) {
        0 => {}
        1 => said.push("Nor are those of 1 other model.".to_owned()),
        more => said.push(format!(
            "Nor are those of {} other models.",
            grouped(more as u64)
        )),
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// Finds the piece that carries each end of the fixings that hold, and puts it in their facts. Its lines are made once,
/// however many ends it carries. What does not hold is carried by nothing.
fn carry(
    all: &[Fixing],
    facts: &mut [FixingFacts],
    (prepared, told): &(Arc<Prepared>, Told),
    is_wanted: &Wish,
) -> Result<Vec<Vec<Option<Carried>>>, Cut> {
    let broken = |part: usize| {
        let at = *told.parts.get(part)?.as_ref()?.as_ref().ok()?;
        Some((at, told.breaks.get(at)?.as_ref()?.as_ref().ok()?))
    };
    // Of each break that carries one.
    let mut near: HashMap<usize, Option<Near>> = HashMap::new();
    for (fixing, facts) in all.iter().zip(facts.iter()) {
        let ends = fixing.ends.all().iter();
        for end in ends.filter(|_| facts.left_out.is_none()) {
            if !is_wanted.is_there() {
                return Err(Cut);
            }
            if let Some((at, own)) = broken(end.part) {
                let near = near.entry(at);
                near.or_insert_with(|| Near::of_broken(&own.broken).ok());
            }
        }
    }
    let still = is_wanted.clone();
    let work = fixings::work_on(near.values().flatten());
    let mut work = work.asking(move || still.is_there());
    let mut drawings: HashMap<(usize, u32), Arc<Drawing>> = HashMap::new();
    let mut carriers = Vec::with_capacity(all.len());
    for (fixing, facts) in all.iter().zip(facts) {
        let holds = facts.left_out.is_none();
        let mut own_carriers = Vec::new();
        for (end, facts) in fixing.ends.all().iter().zip(&mut facts.ends) {
            let own = broken(end.part).filter(|_| holds);
            let own = own.and_then(|(at, own)| Some((near.get(&at)?.as_ref()?, own)));
            let carrier = match own {
                Some((near, own)) => near.carrier(end, &mut work)?.zip(Some(own)),
                None => None,
            };
            own_carriers.push(carrier.and_then(|(carrier, own)| {
                (facts.piece, facts.beside) = (Some(carrier.piece), carrier.beside);
                facts.is_cut = carrier.is_cut;
                let piece = own.broken.pieces.get(carrier.piece as usize)?;
                let lines = drawings.entry((end.part, carrier.piece));
                let lines = lines.or_insert_with(|| {
                    Arc::new(Drawing::of(prepared, end.part, piece, own.inside))
                });
                Some((carrier.piece, lines.clone()))
            }));
        }
        carriers.push(own_carriers);
    }
    Ok(carriers)
}

#[cfg(test)]
mod tests {
    use kassets_core::report::FindingKind;

    use super::*;

    #[test]
    fn what_is_said_over_the_lines_goes_with_what_it_is_said_of() {
        let of = Wanted {
            model: 1,
            hidden: Vec::new().into(),
            pieces: Some(7),
        };
        let found = Found {
            of,
            judged: HashMap::new(),
            ropes: HashMap::new(),
            unseen: Some("fixings".to_owned()),
            uncarried: Some("pieces".to_owned()),
        };
        assert_eq!(found.over(1, true), [Some("fixings"), Some("pieces")]);
        // The pieces are let go of.
        assert_eq!(found.over(1, false), [Some("fixings"), None]);
        // The model is read again.
        assert_eq!(found.over(2, false), [None, None]);
    }

    #[test]
    fn a_few_of_the_models_that_are_refused_are_named() {
        let refused = |count: usize| {
            let all = (1..=count).map(|at| {
                let what = format!("those of yard {at} are not looked at");
                Finding::new(FindingKind::NotRead, "fixings", what)
            });
            refusals(&all.collect::<Vec<_>>())
        };
        assert_eq!(refused(0), None);
        let two = "Those of yard 1 are not looked at. Those of yard 2 are not looked at.";
        assert_eq!(refused(2).as_deref(), Some(two));
        let ends = |count: usize, end: &str| refused(count).is_some_and(|it| it.ends_with(end));
        assert!(ends(3, "yard 3 are not looked at."));
        assert!(ends(
            4,
            "yard 3 are not looked at. Nor are those of 1 other model."
        ));
        assert!(ends(1_003, " Nor are those of 1,000 other models."));
    }
}
