//! What there is to know about the model that is shown: one line over both sides of the panel, that
//! opens on a list. A line of it leads to its part, and to the line of the script that made it.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_design_system::motion::HOVER;
use gpui_design_system::rows::TWO_LINES;
use gpui_design_system::{
    Button, Icon, KeyList, Tooltip, TreeNode, TreeRow, Type, fade, hoverable, icon, palette,
    presence, turning,
};
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, FocusHandle, FontWeight, HighlightStyle, Hsla,
    InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Task, TestSupportExt, Transformation, Window,
    canvas, div, px, radians,
};
use kassets_core::facts::{Facts, Memory};
use kassets_core::limits::{Kind, Line as Limit};
use kassets_core::solids::grouped;
use kassets_core::{Finding, FindingKind};
use kassets_render::{Judged, PieceKey};

use super::{Model, ModelView, OnLimits, Waiting, moment, sections};
use crate::window::known::{Known, LimitOf, Line, Spot, Words};
use crate::window::parts::Tree;

/// The height of the line that says how many there are.
const LINE: f32 = 36.0;
/// The least and the most that the list takes of the panel. What is under it is still worked with.
const LEAST: f32 = 120.0;
const SHARE: f32 = 0.4;
/// The most of the words of the one that is chosen: past that, they scroll.
const WORDS: f32 = 90.0;
/// The line while what is said is of the model before: it is judged once nothing moves.
const AWAITED: &str = "Things to know once the hand rests";
/// After what was judged of the model before, until this one is.
pub(super) const CHECKED: &str = ", being checked";
/// How long the line waits before it says so: a judgement that is short makes nothing blink.
const LONG: Duration = Duration::from_secs(1);

pub struct Knowing {
    /// It stays as it was left, from a model to the next.
    is_open: bool,
    /// None until it is found.
    known: Option<Arc<Known>>,
    /// The parts that it was found for: its rows are of no other.
    of: Option<Arc<Tree>>,
    /// A model that comes takes the place of this one.
    _finding: Option<Task<()>>,
    /// What is put right by what is tried or worn.
    mended: HashSet<Spot>,
    lines: Rc<[Line]>,
    /// The things that are open on their parts, by their keys.
    unfolded: HashSet<SharedString>,
    /// The line that was gone to.
    chosen: Option<SharedString>,
    /// Its rank in the list.
    on: Option<usize>,
    /// Its words. They stay while they fold away.
    words: Words,
    /// The rows of the parts that have something, each with whether it is an error.
    signs: Rc<HashMap<usize, bool>>,
    /// Those that hold one of these.
    holding: Rc<HashSet<usize>>,
    /// How many there are, said while the line goes away.
    count: usize,
    /// The limits that the model goes over, each with what it may have.
    over: Rc<BTreeMap<Kind, SharedString>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    tall: Rc<Cell<f32>>,
    /// What is still to be gone to, once its model is there.
    sought: Option<Sought>,
    /// What is judged of a reading once nothing moves, its gaps too, by its number: None while it is.
    gaps: Option<(u64, Option<Judged>)>,
    _measuring: Option<Task<()>>,
    /// Tells it to stop once it is of no use.
    _wanted: Option<Wanted>,
    /// What is said is of a pose before: the model that is shown waits for the hand to rest.
    awaits: bool,
    /// The last model that was judged, with its parts.
    judged: Option<(Arc<Tree>, Judged)>,
    /// None while nothing is said of the model that is shown.
    basis: Option<Basis>,
    /// Since what is said is of the model before, whatever came meanwhile.
    waiting: Option<Waiting>,
    /// A test looks at what is said before the judgement.
    #[cfg(test)]
    is_held_back: bool,
}

/// What all that is said of the model that is shown is found from.
#[derive(Clone)]
pub struct Basis {
    judged: Judged,
    /// What is counted of the model that is shown, and what it takes on a card, when it waits to be judged:
    /// the rest is then of the one before.
    counted: Option<(Arc<Facts>, Memory)>,
}

impl Basis {
    /// The facts and the measures to say it from. Away from the window: they may be copied.
    pub fn whole(self) -> Judged {
        let (before, measures) = self.judged;
        let Some((counted, memory)) = self.counted else {
            return (before, measures);
        };
        let mut facts = Facts::clone(&counted);
        facts.findings.clone_from(&before.findings);
        // It is said by the rank of its texture: one that is there now, or is another one, lacks nothing.
        let is_left_out = |at: usize| {
            let [was, is] = [&before, &counted].map(|facts| facts.textures.get(at));
            was.zip(is).is_some_and(|(was, is)| {
                is.source == "missing" && (&was.name, &was.named) == (&is.name, &is.named)
            })
        };
        facts
            .findings
            .retain(|it| it.texture.is_none_or(is_left_out));
        // The card over the picture goes by the size that is counted.
        let of_size = counted.size_m.and_then(|size| size.finding());
        let kind = of_size.as_ref().map(|it| it.kind);
        let is_of_size =
            |it: &Finding| matches!(it.kind, FindingKind::TooSmall | FindingKind::TooBig);
        facts
            .findings
            .retain(|it| !is_of_size(it) || Some(it.kind) == kind);
        if !facts.findings.iter().any(is_of_size) {
            facts.findings.extend(of_size);
        }
        let measures = measures.meanwhile(&counted, memory);
        (Arc::new(facts), Arc::new(measures))
    }

    /// Whether what is not counted is of the model before: this one is not judged yet.
    pub fn waits(&self) -> bool {
        self.counted.is_some()
    }

    pub fn is_measured_apart(&self) -> bool {
        self.judged.1.is_measured_apart()
    }
}

/// Whether what is judged away from the window is still wanted: no longer once this is dropped.
struct Wanted(Arc<AtomicBool>);

impl Drop for Wanted {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Something of a model that may not be there yet.
pub enum Sought {
    /// One of the things to know about a model, by its file and by its key.
    Finding(SharedString, SharedString),
    /// The line of a script, for the model of the first one.
    Line {
        of: PathBuf,
        script: PathBuf,
        line: usize,
    },
}

impl Knowing {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            is_open: false,
            known: None,
            of: None,
            _finding: None,
            mended: HashSet::new(),
            lines: Rc::default(),
            unfolded: HashSet::new(),
            chosen: None,
            on: None,
            words: Words::default(),
            signs: Rc::default(),
            holding: Rc::default(),
            count: 0,
            over: Rc::default(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            tall: Rc::default(),
            sought: None,
            gaps: None,
            _measuring: None,
            _wanted: None,
            awaits: false,
            judged: None,
            basis: None,
            waiting: None,
            #[cfg(test)]
            is_held_back: false,
        }
    }

    /// Another model is asked for: what was sought was of the one before.
    pub fn seek_nothing(&mut self) {
        self.sought = None;
    }

    /// Another model is there, or none.
    pub fn leave(&mut self) {
        self.known = None;
        self.of = None;
        self.awaits = false;
        self.judged = None;
        self.basis = None;
        self.waiting = None;
        self._finding = None;
        self.judge_no_more();
        self.mended.clear();
        self.unfolded.clear();
        self.chosen = None;
        self.signs = Rc::default();
        self.holding = Rc::default();
        self.over = Rc::default();
        self.arrange();
    }

    /// What is judged of a reading that is not there any more is of no use.
    fn judge_no_more(&mut self) {
        self.gaps = None;
        self._measuring = None;
        self._wanted = None;
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// What it takes of the height of the panel.
    pub fn height(&self) -> f32 {
        self.tall.get()
    }

    /// The parts that have the sign, and those that hold one.
    pub fn signs(&self) -> (Rc<HashMap<usize, bool>>, Rc<HashSet<usize>>) {
        match self.awaits {
            // Those of a pose before.
            true => Default::default(),
            false => (self.signs.clone(), self.holding.clone()),
        }
    }

    /// The limits that the model goes over, each with what it may have. None of a pose before.
    pub fn over(&self) -> Rc<BTreeMap<Kind, SharedString>> {
        match self.awaits {
            true => Rc::default(),
            false => self.over.clone(),
        }
    }

    /// None while nothing is said of the model that is shown: it waits to be judged.
    pub fn basis(&self) -> Option<&Basis> {
        self.basis.as_ref()
    }

    /// Nothing is gone to any more.
    pub fn let_go(&mut self) {
        self.chosen = None;
        self.on = None;
    }

    /// Lays out the lines again.
    fn arrange(&mut self) {
        let lines = self.known.as_ref().map(|known| {
            let lines = known.lines(&self.mended, &self.unfolded);
            let is_it = |line: &Line| Some(known.key(*line)) == self.chosen.as_ref();
            self.on = lines.iter().position(is_it);
            if let Some(on) = self.on {
                self.words = known.words(lines[on]);
            }
            lines
        });
        if lines.is_none() {
            self.on = None;
        }
        self.lines = lines.unwrap_or_default().into();
    }
}

impl ModelView {
    /// Looks for what there is to know about the model that was just shown, away from the window. For
    /// one that takes the place of the same one, what was said stays until then: nothing blinks. So it is
    /// when the limits of the project change, or the category of the model.
    ///
    /// What was said stays too while the gaps of the model wait for the hand, and follows once. While its
    /// facts wait, see [`Self::said_meanwhile`]: when nothing is said, the line stays and says so.
    pub(super) fn know(&mut self, is_same: bool, cx: &mut Context<Self>) {
        if !is_same {
            self.knowing.leave();
        }
        let read = self.shown.as_ref().map(Model::read_id);
        if matches!(self.knowing.gaps, Some((it, None)) if Some(it) != read) {
            self.knowing.judge_no_more();
        }
        self.put_gaps();
        let judged = self.shown.as_ref().filter(|it| !it.waits_for_facts());
        let judged = judged.map(|it| (it.parts.clone(), (it.facts.clone(), it.measures.clone())));
        self.knowing.basis = match &judged {
            Some((_, judged)) => Some(Basis {
                judged: judged.clone(),
                counted: None,
            }),
            None => self.said_meanwhile(),
        };
        if judged.is_some() {
            self.knowing.judged = judged;
        }
        match self.knowing.basis.as_ref().is_some_and(Basis::waits) {
            false => self.knowing.waiting = None,
            true if self.knowing.waiting.is_some() => {}
            true => self.knowing.waiting = Some(Self::wait_for_judgement(cx)),
        }
        self.knowing.awaits = self.shown.is_some() && self.knowing.basis.is_none();
        if self.knowing.awaits {
            return self.judge_tried(cx);
        }
        if is_same && self.shown.as_ref().is_some_and(Model::waits_for_gaps) {
            return;
        }
        self.judge_tried(cx);
        let (Some(shown), Some(basis)) = (&self.shown, self.knowing.basis.clone()) else {
            return;
        };
        let (id, parts) = (shown.id(), shown.parts.clone());
        let (ready, file) = (shown.ready.clone(), shown.file.clone());
        let rules = self.limiting.saved();
        let of = parts.clone();
        let motions = self.said_of_motions();
        let found = cx.background_spawn(async move {
            let (mut facts, measures) = basis.whole();
            let mut found = (*ready).as_ref().findings.clone();
            found.extend(motions);
            let mut most = BTreeMap::new();
            if let Some((limits, category)) = rules {
                let own = limits.of(category.as_deref());
                if facts.findings.iter().any(|finding| own.replaces(finding)) {
                    Arc::make_mut(&mut facts)
                        .findings
                        .retain(|it| !own.replaces(it));
                }
                let over = own.judge_measured(Path::new(&*file), &facts, &measures);
                for over in over.iter().filter_map(|finding| finding.limit.as_deref()) {
                    let kind = Kind::named(over.name);
                    let line = kind.and_then(|kind| limits.get(kind, over.category.as_deref()));
                    most.extend(kind.zip(line.map(Limit::words)));
                }
                found.extend(over);
            }
            (Arc::new(Known::of(&facts, &found, &parts)), most)
        });
        self.knowing._finding = Some(cx.spawn(async move |view, cx| {
            let (known, most) = found.await;
            let most = most.into_iter();
            let most = most.map(|(kind, words): (Kind, String)| (kind, words.into()));
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                if view.shown.as_ref().map(Model::id) == Some(id) {
                    view.knowing.mended = view.mended_in(&known);
                    view.knowing.known = Some(known);
                    view.knowing.of = Some(of);
                    view.knowing.over = Rc::new(most.collect());
                    view.sign_parts();
                    cx.notify();
                }
            });
        }));
    }

    fn wait_for_judgement(cx: &mut Context<Self>) -> Waiting {
        let timer = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(LONG).await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                if let Some(waiting) = &mut view.knowing.waiting {
                    waiting.is_late = true;
                    cx.notify();
                }
            });
        });
        Waiting {
            is_late: false,
            _timer: timer,
        }
    }

    /// What is said of a model that waits to be judged, for nothing to blink: what was checked and measured
    /// of the one before, when the rows are the same, with what is counted of this one. None when a hand is on
    /// a setting, which moves what is judged, and as long as nothing was said of the one before.
    fn said_meanwhile(&self) -> Option<Basis> {
        let shown = self.shown.as_ref()?;
        let (parts, judged) = self.knowing.judged.as_ref()?;
        let is_silent = self.knowing.awaits || self.is_setting_moved();
        if is_silent || !parts.has_rows_of(&shown.parts) {
            return None;
        }
        let memory = shown.read.as_ref()?.prepared.on_card();
        Some(Basis {
            judged: judged.clone(),
            counted: Some((shown.facts.clone(), memory)),
        })
    }

    /// Gives the model that is shown what was judged of its reading, its gaps too.
    fn put_gaps(&mut self) {
        let (Some(shown), Some((read, Some((facts, measures))))) =
            (&mut self.shown, &self.knowing.gaps)
        else {
            return;
        };
        if shown.read_id() == *read && (shown.waits_for_facts() || shown.waits_for_gaps()) {
            shown.facts = facts.clone();
            shown.measures = measures.clone();
        }
    }

    /// Checks and measures the model that is there once nothing moves, how far its pieces are from each
    /// other too, and judges it again: its picture did not wait for it, as it may take seconds.
    /// The model is not made again for it.
    pub(super) fn settle_gaps(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        if self.knowing.is_held_back {
            return;
        }
        let is_other = self.waiting.is_some() || self.coming.is_some() || self.next.is_some();
        if is_other || self.is_setting_moved() {
            return;
        }
        let waits = |shown: &&Model| shown.waits_for_facts() || shown.waits_for_gaps();
        let Some(shown) = self.shown.as_ref().filter(waits) else {
            return;
        };
        let (read, loaded) = (shown.read_id(), shown.read.clone());
        let gaps = self.knowing.gaps.as_ref().filter(|(it, _)| *it == read);
        match gaps.map(|(_, measured)| measured.is_some()) {
            // Another model of the same reading was shown since.
            Some(true) => return self.know(true, cx),
            Some(false) => return,
            None => {}
        }
        let Some(loaded) = loaded else { return };
        self.knowing.gaps = Some((read, None));
        let wanted = Arc::new(AtomicBool::new(true));
        self.knowing._wanted = Some(Wanted(wanted.clone()));
        let measured = cx.background_spawn(async move {
            let still_wanted = || wanted.load(Ordering::Relaxed);
            if let Some(judging) = &loaded.judging {
                return judging.judge(&still_wanted);
            }
            let mut measures = (*loaded.measures).clone();
            measures.measure_apart(&loaded.model, &loaded.facts);
            Some((loaded.facts.clone(), Arc::new(measures)))
        });
        self.knowing._measuring = Some(cx.spawn(async move |view, cx| {
            // None once it is of no use.
            let Some(judged) = measured.await else { return };
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.knowing.gaps = Some((read, Some(judged)));
                if view
                    .shown
                    .as_ref()
                    .is_some_and(|shown| shown.read_id() == read)
                {
                    view.know(true, cx);
                    cx.emit(OnLimits::Judged);
                }
            });
        }));
    }

    /// Goes to something of a model as soon as that is there. Nothing moves when it is not found.
    pub fn seek(&mut self, sought: Sought, cx: &mut Context<Self>) {
        self.knowing.sought = Some(sought);
        cx.notify();
    }

    /// Goes to what is sought, if it is there.
    pub(super) fn settle_sought(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_there = match &self.knowing.sought {
            None => return,
            Some(Sought::Finding(file, _)) => {
                let shown = self.shown.as_ref();
                // What was said of the one before may not have it.
                let is_it = |shown: &Model| shown.file == *file && !shown.waits_for_facts();
                self.knowing.known.is_some() && shown.is_some_and(is_it)
            }
            Some(Sought::Line { of, .. }) => self.scripting.is_of(of),
        };
        if !is_there {
            return;
        }
        match self.knowing.sought.take() {
            Some(Sought::Finding(_, key)) => {
                let knowing = &self.knowing;
                let Some(known) = &knowing.known else { return };
                let mut lines = knowing.lines.iter();
                if let Some(at) = lines.position(|line| *known.key(*line) == key) {
                    // Whoever asked for it keeps its place beside the model.
                    self.show_finding(at, self.scripting.has_room(), window, cx);
                }
            }
            Some(Sought::Line { script, line, .. }) => {
                self.scripting.seek_line(script, line);
                if !(self.has_panel() && self.is_script_side()) {
                    self.turn_side(true, false, window, cx);
                }
            }
            None => {}
        }
    }

    fn mended_in(&self, known: &Known) -> HashSet<Spot> {
        let looks = self.trials.looks();
        known.mended(|piece| looks.is_some_and(|looks| looks.of(piece).texture.is_some()))
    }

    /// What is given to a part puts right what it missed, and takes it back with it.
    pub(super) fn settle_known(&mut self) {
        let Some(known) = self.knowing.known.clone() else {
            return;
        };
        let mended = self.mended_in(&known);
        if mended != self.knowing.mended {
            self.knowing.mended = mended;
            self.sign_parts();
        }
    }

    fn sign_parts(&mut self) {
        let knowing = &mut self.knowing;
        if let Some(known) = &knowing.known {
            let signs = known.signs(&knowing.mended);
            let rows: HashSet<usize> = signs.keys().copied().collect();
            knowing.holding = Rc::new(self.parts.tree().holding(&rows));
            knowing.signs = Rc::new(signs);
        }
        knowing.arrange();
    }

    /// How many things there are to know about the model that is shown.
    pub fn to_know(&self) -> usize {
        let known = self.knowing.known.as_ref();
        known.map_or(0, |known| known.count(&self.mended_in(known)))
    }

    /// No model is judged as long as it `is_held_back`.
    #[cfg(test)]
    pub fn hold_judgement(&mut self, is_held_back: bool, cx: &mut Context<Self>) {
        self.knowing.is_held_back = is_held_back;
        cx.notify();
    }

    /// How many parts are marked, how many numbers are red, and what all that is said is found from.
    #[cfg(test)]
    pub fn says(&self) -> (usize, usize, Option<Judged>) {
        let knowing = &self.knowing;
        let basis = knowing.basis.clone();
        let (marked, _) = knowing.signs();
        (marked.len(), knowing.over().len(), basis.map(Basis::whole))
    }

    /// The line, and the list under it once it is open.
    pub(super) fn things_to_know(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let count = self.to_know();
        if count > 0 {
            self.knowing.count = count;
        }
        let is_open = self.knowing.is_open;
        let list = div().child(self.known_list(cx)).child(self.known_words(cx));
        let block = div()
            .border_b_1()
            .border_color(palette(cx).line)
            .ui_text()
            .child(self.known_line(window, cx))
            .child(presence("findings-open", is_open, list));
        let tall = self.knowing.tall.clone();
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let height = f32::from(bounds.size.height);
            // The next image shares what is left of the panel.
            if tall.replace(height) != height {
                window.request_animation_frame();
            }
        };
        div()
            .relative()
            .flex_none()
            .child(presence("findings-there", count > 0, block))
            .child(canvas(measure, |_, (), _, _| {}).absolute().size_full())
    }

    fn known_line(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let is_open = self.knowing.is_open;
        let words = match self.knowing.count {
            // One that goes away is of another model.
            _ if self.knowing.awaits && self.knowing.known.is_some() => AWAITED.to_owned(),
            1 => "1 thing to know".to_owned(),
            many => format!("{} things to know", grouped(many as u64)),
        };
        let words = SharedString::from(words);
        let is_late = (self.knowing.waiting.as_ref()).is_some_and(|waiting| waiting.is_late);
        let (said, words) = match is_late {
            true => {
                let said = SharedString::from(format!("{words}{CHECKED}"));
                (said, being_checked(&words, cx).into_any_element())
            }
            false => (words.clone(), words.into_any_element()),
        };
        let turned = turning("findings", is_open, window, cx);
        let turn = Transformation::rotate(radians(-std::f32::consts::FRAC_PI_2 * turned));
        let chevron = icon(Icon::Chevron).flex_none().size(px(12.0));
        // The errors come first.
        let first = self.knowing.lines.first();
        let first = first.zip(self.knowing.known.as_ref());
        let has_errors = first.is_some_and(|(line, known)| known.words(*line).is_error);
        let line = div()
            .id("findings")
            .role(Role::Button)
            .aria_label(said)
            .aria_expanded(is_open)
            .flex()
            .items_center()
            .gap(px(7.0))
            .h(px(LINE))
            .pl(px(11.0))
            .pr(px(14.0))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .cursor_pointer()
            .on_click(cx.listener(|view, _, _, cx| {
                view.knowing.is_open = !view.knowing.is_open;
                cx.notify();
            }))
            .child(chevron.text_color(colors.faint).with_transformation(turn))
            .child(warning(ink(has_errors, cx)))
            .child(words);
        let line = sections::keyed(line, "findings", window, cx);
        hoverable(line, move |line, hover| {
            line.bg(colors.hover.opacity(hover))
        })
    }

    fn known_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let knowing = &self.knowing;
        let height = f32::from(self.hand.picture.size.height);
        let most = px((height * SHARE).max(LEAST));
        let known = knowing.known.clone().unwrap_or_default();
        let (lines, on) = (knowing.lines.clone(), knowing.on);
        let view = cx.weak_entity();
        let row = {
            let (known, lines, view) = (known.clone(), lines.clone(), view.clone());
            move |at: usize, _: &mut Window, cx: &mut App| {
                let line = lines[at];
                let words = known.words(line);
                let is_chosen = on == Some(at);
                let colors = palette(cx);
                let more = div()
                    .text_size(px(11.5))
                    .line_height(px(16.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(if is_chosen { colors.mute } else { colors.faint })
                    .child(words.more);
                let view = view.clone();
                let row = TreeRow::new(id_of(&known, line), words.title)
                    .selected(is_chosen)
                    .second(more)
                    .on_click(move |_, window, cx| {
                        // It is what is drawn: it is there.
                        let _ = view.update(cx, |view, cx| view.go_to_finding(at, window, cx));
                    });
                match line {
                    // Its own line has it already.
                    Line::Each(_) => row,
                    Line::One(_) | Line::Several(..) => {
                        row.leading(warning(ink(words.is_error, cx)))
                    }
                }
            }
        };
        let node = {
            let lines = lines.clone();
            move |at: usize| match lines[at] {
                Line::One(_) => TreeNode::leaf(1),
                Line::Each(_) => TreeNode::leaf(2),
                Line::Several(..) => {
                    let next = lines.get(at + 1);
                    TreeNode::branch(1, matches!(next, Some(Line::Each(_))))
                }
            }
        };
        let key = {
            let lines = lines.clone();
            move |at: usize| id_of(&known, lines[at]).into()
        };
        let chooses = view.clone();
        let list = KeyList::new("findings-list", "Things to know", &knowing.scroll, most)
            .track_focus(&knowing.focus)
            .chosen(on)
            .on_choose(move |at, window, cx| {
                let _ = chooses.update(cx, |view, cx| view.go_to_finding(at, window, cx));
            })
            .uniform_rows(lines.len(), px(TWO_LINES), key, row)
            .tree(node, move |at, unfolds, _, cx| {
                let _ = view.update(cx, |view, cx| view.unfold_finding(at, unfolds, cx));
            });
        div().px(px(6.0)).pb(px(6.0)).child(list)
    }

    /// The whole of what is said of the line that is chosen, which may be cut in the list, and what can
    /// be done there.
    fn known_words(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let words = &self.knowing.words;
        let texture = words.wants_texture.then(|| {
            let button = Button::secondary("finding-texture", "Choose a texture");
            let button = button.on_click(cx.listener(|view, _, window, cx| {
                if view.is_script_side() {
                    view.turn_side(false, false, window, cx);
                }
                view.open_textures(window, cx);
            }));
            div().flex().child(button)
        });
        let limit = words.limit.clone().map(|LimitOf { kind, category }| {
            let button = Button::secondary("finding-limit", "Its limit");
            let button = button.on_click(cx.listener(move |view, _, window, cx| {
                view.open_limits(category.clone(), Some(kind), window, cx);
            }));
            div().flex().child(button)
        });
        let whole = div()
            .id("finding-words")
            .role(Role::Label)
            .aria_label(words.whole.clone())
            .max_h(px(WORDS))
            .overflow_y_scroll()
            .text_size(px(12.0))
            .line_height(px(17.0))
            .text_color(palette(cx).mute)
            .child(words.whole.clone())
            .test_support();
        let block = div()
            .flex()
            .flex_col()
            .gap(px(7.0))
            .px(px(14.0))
            .pt(px(2.0))
            .pb(px(10.0))
            .child(whole)
            .children(texture)
            .children(limit);
        presence("finding-said", self.knowing.on.is_some(), block)
    }

    fn unfold_finding(&mut self, at: usize, unfolds: bool, cx: &mut Context<Self>) {
        let knowing = &mut self.knowing;
        // The list may have been drawn for the model before.
        let (Some(known), Some(line)) = (&knowing.known, knowing.lines.get(at)) else {
            return;
        };
        let key = known.key(*line).clone();
        match unfolds {
            true => knowing.unfolded.insert(key),
            false => knowing.unfolded.remove(&key),
        };
        knowing.arrange();
        cx.notify();
    }

    /// Chooses the parts of a line and goes near them, to their line in the script when one made them.
    /// One that is hidden stays so, with an outline where it was.
    fn go_to_finding(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        // The next one is an arrow away.
        window.focus(&self.knowing.focus, cx);
        self.show_finding(at, true, window, cx);
    }

    /// The same, and the keyboard stays. The script is shown only when it `may_turn` to it.
    fn show_finding(
        &mut self,
        at: usize,
        may_turn: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let knowing = &self.knowing;
        let line = knowing.lines.get(at).copied();
        let (Some(known), Some(line)) = (knowing.known.clone(), line) else {
            return;
        };
        // The model may be another one since, whose parts are not judged yet.
        let is_of_it = (knowing.of.as_ref()).is_some_and(|of| of.has_rows_of(self.parts.tree()));
        let rows = match is_of_it {
            true => known.rows(line, &knowing.mended),
            false => Vec::new(),
        };
        if !rows.is_empty() {
            self.parts.choose_all(&rows);
            self.chose_by_hand(cx);
        }
        let key = known.key(line).clone();
        let knowing = &mut self.knowing;
        if matches!(line, Line::Several(..)) {
            knowing.unfolded.insert(key.clone());
        }
        knowing.chosen = Some(key);
        knowing.arrange();
        cx.notify();
        let Some(first) = rows.first().copied() else {
            return;
        };
        if may_turn && self.has_lines(first) {
            if !self.is_script_side() {
                self.turn_side(true, false, window, cx);
            }
            self.goes_to_part();
        }
        if self.trials.hidden().contains(&first) {
            self.changing.pointed = Some(first);
        }
        let pieces: HashSet<PieceKey> = self.parts.pieces().into_iter().collect();
        let shown = self.shown.as_ref();
        let around = shown.and_then(|shown| (*shown.ready).as_ref().bounds_of(&pieces));
        if let Some(around) = around {
            self.pose.come_near(&around, moment(cx));
        }
    }
}

fn id_of(known: &Known, line: Line) -> SharedString {
    format!("finding-{}", known.key(line)).into()
}

/// What was judged of the model before, then, fainter, that this one is being checked.
pub(super) fn being_checked(words: &str, cx: &App) -> StyledText {
    let mute = HighlightStyle {
        color: Some(palette(cx).mute),
        ..HighlightStyle::default()
    };
    let text = format!("{words}{CHECKED}");
    let marks = [(words.len()..text.len(), mute)];
    StyledText::new(text).with_highlights(marks)
}

fn warning(ink: Hsla) -> impl IntoElement {
    icon(Icon::Warning)
        .flex_none()
        .size(px(13.0))
        .text_color(ink)
}

fn ink(is_error: bool, cx: &App) -> Hsla {
    match is_error {
        true => palette(cx).fail,
        false => palette(cx).wait,
    }
}

/// The sign of a part in the tree, or a fainter one for a row that only holds such a part. Each comes
/// and goes by itself.
pub fn sign(
    part: usize,
    is_error: Option<bool>,
    is_holding: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let is_there = is_error.is_some() || is_holding;
    let shown = fade(("part-finding-there", part), is_there, HOVER, window, cx);
    if shown <= 0.0 {
        return None;
    }
    let (ink, what) = match is_error {
        Some(is_error) => (ink(is_error, cx), "There is something to know about it"),
        None => (palette(cx).faint, "Holds a part to know something about"),
    };
    let sign = div()
        .id(("part-finding", part))
        .role(Role::Image)
        .aria_label(what)
        .tooltip(move |_, cx| Tooltip::view(what.into(), cx))
        .flex_none()
        .opacity(shown)
        .child(warning(ink))
        .test_support();
    Some(sign.into_any_element())
}
