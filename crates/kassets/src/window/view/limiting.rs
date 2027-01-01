//! The limits of the project, in a page over the panel, beside a model that says what it has. They are
//! those of the whole project, or of one category. What is typed is a trial: nothing is judged with it
//! but for the page, and only `Save` has it written. The page asks; the window writes, and says what is
//! in the file.
//!
//! The lines are those of [`Kind::ALL`]: a new limit has its own without a word here.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, Icon, Select, SelectOption, Toast, Tone, TreeRow, Type, Unfolding, fade, palette,
    presence_of, toast,
};
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, Keystroke, ParentElement, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, TestSupportExt, Window,
    div, px,
};
use kassets_core::categories::key;
use kassets_core::limits::{Allowed, Form, Kind, ProjectLimits, Style, has};
use kassets_core::solids::grouped;
use serde_json::Value;

use super::ModelView;
use super::history::FOOT;
use super::knowing::{Basis, CHECKED, being_checked};
use super::panel::HEAD;
use crate::output::shown;
use crate::window::unit_field::UnitField;

/// How far the page comes from.
const SLIDE: f32 = 24.0;
/// The widths of a line: its name, then its field. What the model has takes the rest.
const NAME: f32 = 76.0;
const FIELD: f32 = 126.0;
/// Past that, what the model has would be far from its limit.
const WIDEST: f32 = 380.0;
const LINE: f32 = 33.0;
/// How wide the menu of the categories is.
const SCOPE: f32 = 158.0;
/// How long a line that another tool changed is lit.
const LIT: Duration = Duration::from_secs(2);
/// The toast of what was typed and given up.
const LEFT: &str = "limits-left";
/// What the model beside has of a limit that is measured only once it is saved.
const ONCE_SAVED: &str = "once saved";
/// The same of a model that a hand moves: nothing is judged before it rests.
const ONCE_STILL: &str = "once the hand rests";

/// Limits of the project, or of one of its categories, each with what it becomes.
pub type Set = (Option<String>, BTreeMap<Kind, Option<Allowed>>);

/// What the page asks of the window.
pub enum OnLimits {
    /// All of these have to be written.
    Save(Vec<Set>),
    /// Other limits are tried, or others are looked at: how many models would go over them.
    Count,
    /// This model has to be shown.
    LookAt(PathBuf),
    /// The model that is shown was measured again once nothing moved.
    Judged,
}

impl EventEmitter<OnLimits> for ModelView {}

/// Why no limit counts.
#[derive(Clone, Debug, PartialEq)]
pub struct NoLimits {
    pub title: SharedString,
    pub why: SharedString,
}

/// The models that would go over what is tried, among those that are known.
#[derive(Default)]
pub struct Would {
    /// How many are known.
    pub of: usize,
    pub count: usize,
    /// The first of them.
    pub over: Vec<Goes>,
}

/// One of them.
pub struct Goes {
    pub path: PathBuf,
    pub name: SharedString,
    /// Every limit that it goes over.
    pub what: SharedString,
}

/// What is typed on a line, and is not saved.
#[derive(Clone, Debug, PartialEq)]
struct Tried {
    category: Option<SharedString>,
    texts: Vec<SharedString>,
    /// What it means, None for no limit. Else, what it is not.
    allowed: Result<Option<Allowed>, &'static str>,
}

/// By the key of the category, None for the whole project.
type Trial = BTreeMap<(Option<String>, Kind), Tried>;

/// Where a limit is typed, or chosen.
struct Line {
    kind: Kind,
    /// None of them for a style.
    inputs: Vec<Entity<InputState>>,
    /// Of the menu of the styles.
    focus: FocusHandle,
    _typed: Vec<Subscription>,
}

/// What the model beside has, and the limits of the page that it goes over.
#[derive(Default)]
struct Seen {
    has: BTreeMap<Kind, SharedString>,
    over: BTreeSet<Kind>,
    /// What is [measured](is_measured) is of the model before.
    waits: bool,
}

pub struct Limiting {
    is_open: bool,
    /// As they are in the file. None until it is read.
    limits: Option<Result<Arc<ProjectLimits>, NoLimits>>,
    /// The key of the category of the model that is shown.
    of: Option<String>,
    /// The names of those of the folder.
    categories: Rc<[SharedString]>,
    /// The one that the page is about, None for the whole project.
    scope: Option<SharedString>,
    trial: Trial,
    /// Made the first time that the page is opened.
    lines: Vec<Line>,
    /// What the fields hold is not what they have to say.
    is_due: bool,
    /// The line to bring into sight.
    wanted: Option<Kind>,
    /// What another tool has just changed.
    lit: BTreeSet<Kind>,
    _lighting: Option<Task<()>>,
    seen: Seen,
    _judging: Option<Task<()>>,
    /// None until they are counted.
    would: Option<Would>,
    is_listed: bool,
    /// The list has just been unfolded: it is kept in sight while it grows.
    is_growing: bool,
    /// How many are not saved, said while that goes away.
    count: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Limiting {
    pub fn new(cx: &mut Context<ModelView>) -> Self {
        Self {
            is_open: false,
            limits: None,
            of: None,
            categories: Rc::default(),
            scope: None,
            trial: Trial::new(),
            lines: Vec::new(),
            is_due: false,
            wanted: None,
            lit: BTreeSet::new(),
            _lighting: None,
            seen: Seen::default(),
            _judging: None,
            would: None,
            is_listed: false,
            is_growing: false,
            count: 0,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Another folder is opened: nothing of the one before is left.
    pub fn leave(&mut self, cx: &mut App) {
        toast::withdraw(LEFT, cx);
        self.is_open = false;
        self.limits = None;
        self.of = None;
        self.categories = Rc::default();
        self.scope = None;
        self.trial.clear();
        self.lit.clear();
        self.seen = Seen::default();
        self._judging = None;
        self.would = None;
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether the keyboard is on one of its fields.
    pub fn is_typed(&self, window: &Window, cx: &App) -> bool {
        let mut inputs = self.lines.iter().flat_map(|line| &line.inputs);
        inputs.any(|input| input.focus_handle(cx).contains_focused(window, cx))
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx) || self.is_typed(window, cx)
    }

    fn known(&self) -> Option<&Arc<ProjectLimits>> {
        self.limits.as_ref()?.as_ref().ok()
    }

    /// What judges the model that is shown, with the key of its category. None when nothing is limited.
    pub fn saved(&self) -> Option<(Arc<ProjectLimits>, Option<String>)> {
        let limits = self.known().filter(|limits| !limits.is_empty())?;
        Some((limits.clone(), self.of.clone()))
    }

    /// Of the page, or of the project when it is not `own`.
    fn allowed(&self, kind: Kind, own: bool) -> Option<Allowed> {
        let category = self.scope.as_deref().filter(|_| own);
        self.known()?.get(kind, category).map(|line| line.allowed)
    }

    /// What is limited for the project, on the page of a category.
    fn inherited(&self, kind: Kind) -> Option<Allowed> {
        self.scope.as_ref()?;
        self.allowed(kind, false)
    }

    /// What each line of the page says when nothing is typed, and what it says in grey.
    fn on_page(&self) -> Vec<(Option<Allowed>, Option<Allowed>)> {
        let of = |kind| (self.allowed(kind, true), self.inherited(kind));
        Kind::ALL.into_iter().map(of).collect()
    }

    fn place(&self, kind: Kind) -> (Option<String>, Kind) {
        (self.scope.as_deref().and_then(key), kind)
    }

    fn tried(&self, kind: Kind) -> Option<&Tried> {
        self.trial.get(&self.place(kind))
    }

    /// What the page says of a limit now: what is typed, or else what is saved.
    fn now(&self, kind: Kind) -> Option<Allowed> {
        match self.tried(kind) {
            Some(tried) => tried.allowed.ok().flatten(),
            None => self.allowed(kind, true),
        }
    }

    fn is_wrong(&self) -> bool {
        self.trial.values().any(|tried| tried.allowed.is_err())
    }

    /// What is typed and makes sense, together for each category.
    fn sets(&self) -> Vec<Set> {
        let mut sets: BTreeMap<&Option<String>, Set> = BTreeMap::new();
        for ((category, kind), tried) in &self.trial {
            if let Ok(allowed) = tried.allowed {
                let name = || tried.category.as_ref().map(ToString::to_string);
                let set = sets
                    .entry(category)
                    .or_insert_with(|| (name(), BTreeMap::new()));
                set.1.insert(*kind, allowed);
            }
        }
        sets.into_values().collect()
    }

    /// The limits as they would be with what is typed.
    fn with_trial(&self) -> Option<ProjectLimits> {
        let limits = ProjectLimits::clone(self.known()?);
        let sets = self.sets().into_iter();
        Some(sets.fold(limits, |limits, (category, changes)| {
            limits.with(category.as_deref(), &changes)
        }))
    }

    /// Those that a line may be about: the categories of the folder, and those that only have limits.
    fn scopes(&self) -> Vec<SharedString> {
        let mut all = self.categories.to_vec();
        let limits = self.known().into_iter().flat_map(|limits| limits.iter());
        let named = limits.filter_map(|line| line.category.clone().map(SharedString::from));
        for name in named.chain(self.scope.clone()) {
            if !all.iter().any(|one| key(one) == key(&name)) {
                all.push(name);
            }
        }
        all
    }
}

/// A number as it is typed: `20,000` is one for a limit that is whole, and `0,4` for the others.
fn number(text: &str, is_whole: bool) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if !is_whole {
        return text.replace(',', ".").parse().ok();
    }
    let mut groups = text.split(',');
    let first = groups.next()?;
    let mut whole = first.to_owned();
    for group in groups {
        if group.len() != 3 || first.is_empty() || first.len() > 3 {
            return None;
        }
        whole.push_str(group);
    }
    whole.parse().ok()
}

/// What the texts of a line mean.
fn read(kind: Kind, texts: &[SharedString]) -> Result<Option<Allowed>, &'static str> {
    if texts.iter().all(|text| text.trim().is_empty()) {
        return Ok(None);
    }
    let numbers = texts.iter().map(|text| number(text, kind.is_whole()));
    let numbers: Option<Vec<f64>> = numbers.collect();
    let said = match numbers.as_deref() {
        Some(&[most]) => Some(Allowed::Most(most)),
        Some(&[from, to]) => Some(Allowed::Between(from, to)),
        _ => None,
    };
    kind.takes(said).map(Some)
}

/// The texts that mean it.
fn written(kind: Kind, allowed: Option<Allowed>) -> Vec<SharedString> {
    let texts = match (allowed, kind.form()) {
        (Some(Allowed::Most(most)), _) if kind.is_whole() => vec![grouped(most as u64)],
        (Some(Allowed::Most(most)), _) => vec![most.to_string()],
        (Some(Allowed::Between(from, to)), _) => vec![from.to_string(), to.to_string()],
        (Some(Allowed::Named(style)), _) => vec![style.name().to_owned()],
        (None, Form::Between) => vec![String::new(); 2],
        (None, Form::Most | Form::Named) => vec![String::new()],
    };
    texts.into_iter().map(SharedString::from).collect()
}

/// `Texture size`: the name of its line in the file, without the unit that is beside the field.
fn title(kind: Kind) -> String {
    let unit = format!("_{}", kind.unit().to_lowercase());
    let name = kind.name();
    let name = match kind.unit() {
        "" => name,
        _ => name.strip_suffix(&unit).unwrap_or(name),
    };
    let name = name.replace('_', " ");
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// An end of what a model has, in four letters or so.
fn end(number: f64, round: fn(f64) -> f64) -> String {
    match number {
        ..100.0 => format!("{:.1}", round(number * 10.0) / 10.0),
        ..10_000.0 => format!("{:.0}", round(number)),
        _ => format!("{:.0}k", round(number / 1000.0)),
    }
}

/// What a model has, for a narrow place.
fn said(value: &Value) -> SharedString {
    if let Some([least, most]) = value.as_array().map(Vec::as_slice) {
        if said(least) != said(most) {
            let [least, most] = [least, most].map(|end| end.as_f64().unwrap_or_default());
            // Away from each other: one that is just over a limit must not be read as the limit.
            return format!("{}–{}", end(least, f64::floor), end(most, f64::ceil)).into();
        }
        return said(least);
    }
    if let Some(count) = value.as_u64() {
        return grouped(count).into();
    }
    let number = value.as_f64().unwrap_or_default();
    let digits = if number < 10.0 { 2 } else { 1 };
    format!("{number:.digits$}").into()
}

/// The same for a limit. What has a most is never said less than it is: typed as it is read, it lets the
/// model through.
fn said_of(kind: Kind, value: &Value) -> SharedString {
    match value.as_f64() {
        Some(number) if kind.is_of_stretch() => {
            let steps = if number < 10.0 { 100.0 } else { 10.0 };
            // A rounding of the file is not more.
            let above = (number * (1.0 - 1e-5) * steps).ceil() / steps;
            said(&above.into())
        }
        // Some millimetres, in metres: to the tenth of one.
        Some(metres) if kind == Kind::Apart => {
            let above = (metres * (1.0 - 1e-5) * 1e4).ceil() / 1e4;
            let text = format!("{above:.4}");
            text.trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
                .into()
        }
        _ => said(value),
    }
}

/// Whether it is only known once nothing moves. The others are counted with the model.
fn is_measured(kind: Kind) -> bool {
    kind.is_of_pictures() || matches!(kind, Kind::TextureSize | Kind::SignTexels | Kind::Apart)
}

fn counted(count: usize) -> String {
    match count {
        1 => "1 limit".to_owned(),
        many => format!("{} limits", grouped(many as u64)),
    }
}

impl Would {
    /// `is_tried` when the limits are not saved.
    fn sentence(&self, is_tried: bool) -> String {
        let is = match (is_tried, self.of, self.count) {
            (true, 1, 0) => "would not go over",
            (true, _, _) => "would go over",
            (false, 1, 0) => "is not over",
            (false, _, 1) => "is over",
            (false, _, _) => "are over",
        };
        match (self.of, self.count) {
            (0, _) => "No model is known yet".to_owned(),
            (1, _) => format!("The only model known so far {is}"),
            (of, 0) => format!(
                "None of the {} models known so far {is}",
                grouped(of as u64)
            ),
            (of, some) => format!(
                "{} of the {} models known so far {is}",
                grouped(some as u64),
                grouped(of as u64)
            ),
        }
    }
}

impl ModelView {
    /// Opens the page of the project, or of a category, on one of its lines if one is given.
    pub fn open_limits(
        &mut self,
        category: Option<SharedString>,
        on: Option<Kind>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        toast::withdraw(LEFT, cx);
        self.shut_textures(cx);
        if self.limiting.lines.is_empty() {
            self.limiting.lines = Kind::ALL
                .into_iter()
                .map(|kind| Self::limit_fields(kind, window, cx))
                .collect();
        }
        let limiting = &mut self.limiting;
        limiting.is_open = true;
        limiting.is_listed = false;
        limiting.would = None;
        limiting.wanted = on;
        window.focus(&limiting.focus, cx);
        let line = limiting.lines.iter().find(|line| Some(line.kind) == on);
        if let Some(line) = line {
            match line.inputs.first().cloned() {
                Some(input) => {
                    input.update(cx, |input, cx| input.focus(window, cx));
                }
                None => window.focus(&line.focus, cx),
            }
        }
        self.look_at_limits_of(category, cx);
    }

    fn limit_fields(kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> Line {
        let count = match kind.form() {
            Form::Most => 1,
            Form::Between => 2,
            Form::Named => 0,
        };
        let mut line = Line {
            kind,
            inputs: Vec::new(),
            focus: cx.focus_handle().tab_stop(true),
            _typed: Vec::new(),
        };
        for _ in 0..count {
            let input = cx.new(|cx| {
                let mut input = InputState::new(window, cx);
                gpui_design_system::follow_theme(&mut input, cx);
                input
            });
            let typed = cx.subscribe(&input, move |view: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.limit_typed(kind, cx);
                }
            });
            line._typed.push(typed);
            line.inputs.push(input);
        }
        line
    }

    fn look_at_limits_of(&mut self, category: Option<SharedString>, cx: &mut Context<Self>) {
        self.limiting.scope = category;
        self.limiting.lit.clear();
        self.limiting.is_due = true;
        self.try_limits(cx);
    }

    /// Other limits are on the page: what the model beside has is judged with them, and so are the
    /// models that are known.
    fn try_limits(&mut self, cx: &mut Context<Self>) {
        self.judge_tried(cx);
        cx.emit(OnLimits::Count);
        cx.notify();
    }

    /// What the model beside has, and what it would go over. Away from the window: it may have a
    /// hundred thousand names.
    pub(super) fn judge_tried(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.as_ref().filter(|_| self.limiting.is_open) else {
            return;
        };
        // Nothing of the pose before is said of this one.
        let Some(basis) = self.knowing.basis().cloned() else {
            self.limiting.seen = Seen::default();
            self.limiting._judging = None;
            return;
        };
        let (file, of) = (shown.file.clone(), self.limiting.of.clone());
        let limits = self.limiting.with_trial();
        let judged = cx.background_spawn(async move {
            let waits = basis.waits();
            let (facts, measures) = basis.whole();
            let own = limits.unwrap_or_default().of(of.as_deref());
            let has = has(&own, &facts, &measures);
            let has = has
                .iter()
                .map(|(kind, value)| (*kind, said_of(*kind, value)));
            let over = own.judge_measured(Path::new(&*file), &facts, &measures);
            let over = over.into_iter().filter_map(|finding| finding.limit);
            Seen {
                has: has.collect(),
                over: over.filter_map(|over| Kind::named(over.name)).collect(),
                waits,
            }
        });
        self.limiting._judging = Some(cx.spawn(async move |view, cx| {
            let seen = judged.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.limiting.seen = seen;
                cx.notify();
            });
        }));
    }

    /// What is in the file now, or why nothing is known of it. What another tool changed is lit a
    /// moment, and what is typed stays.
    pub fn has_limits(
        &mut self,
        limits: Result<Arc<ProjectLimits>, NoLimits>,
        is_ours: bool,
        cx: &mut Context<Self>,
    ) {
        if self.limiting.limits.as_ref() == Some(&limits) {
            return;
        }
        let limiting = &mut self.limiting;
        let was_known = limiting.known().is_some();
        let before = limiting.on_page();
        limiting.limits = Some(limits);
        if let Some(limits) = limiting.known().cloned() {
            let is_other = |kind: Kind, tried: &Tried| {
                let line = limits.get(kind, tried.category.as_deref());
                tried.allowed != Ok(line.map(|line| line.allowed))
            };
            limiting
                .trial
                .retain(|(_, kind), tried| is_other(*kind, tried));
            if limiting.is_open && was_known && !is_ours {
                let after = limiting.on_page();
                let changed = Kind::ALL.into_iter().zip(before.iter().zip(&after));
                let changed = changed.filter(|(_, (before, after))| before != after);
                let lit: BTreeSet<Kind> = changed.map(|(kind, _)| kind).collect();
                limiting.lit = lit;
                limiting._lighting = Some(cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(LIT).await;
                    // The view may be closed.
                    let _ = view.update(cx, |view, cx| {
                        view.limiting.lit.clear();
                        cx.notify();
                    });
                }));
            }
        }
        limiting.is_due = true;
        self.know(true, cx);
        self.try_limits(cx);
    }

    /// The key of the category of the model that is shown, as the window knows it now.
    pub fn is_in_category(&mut self, category: Option<String>, cx: &mut Context<Self>) {
        if self.limiting.of == category {
            return;
        }
        self.limiting.of = category;
        let saved = self.limiting.saved();
        if saved.is_some_and(|(limits, _)| limits.has_categories()) {
            self.know(true, cx);
        }
        self.judge_tried(cx);
        cx.notify();
    }

    /// The names of the categories of the folder.
    pub fn has_categories(&mut self, names: Vec<SharedString>, cx: &mut Context<Self>) {
        if *self.limiting.categories != names[..] {
            self.limiting.categories = names.into();
            cx.notify();
        }
    }

    /// What has to be counted, with the key of the category that is looked at. None when nothing is.
    pub fn limits_to_count(&self) -> Option<(ProjectLimits, Option<String>)> {
        let limiting = &self.limiting;
        if !limiting.is_open {
            return None;
        }
        let limits = limiting.with_trial()?;
        let scope = limiting.scope.as_deref().and_then(key);
        (!limits.is_empty()).then_some((limits, scope))
    }

    pub fn would_go_over(&mut self, would: Option<Would>, cx: &mut Context<Self>) {
        if would.is_none() && self.limiting.would.is_none() {
            return;
        }
        self.limiting.would = would;
        cx.notify();
    }

    fn limit_typed(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let line = self.limiting.lines.iter().find(|line| line.kind == kind);
        let Some(line) = line else { return };
        let texts = line.inputs.iter().map(|input| input.read(cx).value());
        let texts: Vec<SharedString> = texts.collect();
        let allowed = read(kind, &texts);
        self.try_limit(kind, texts, allowed, cx);
    }

    /// Nothing is tried any more on a line that says again what is saved.
    fn try_limit(
        &mut self,
        kind: Kind,
        texts: Vec<SharedString>,
        allowed: Result<Option<Allowed>, &'static str>,
        cx: &mut Context<Self>,
    ) {
        let limiting = &mut self.limiting;
        if limiting.known().is_none() {
            return;
        }
        let place = limiting.place(kind);
        limiting.lit.remove(&kind);
        if allowed == Ok(limiting.allowed(kind, true)) {
            limiting.trial.remove(&place);
        } else {
            let category = limiting.scope.clone();
            let tried = Tried {
                category,
                texts,
                allowed,
            };
            limiting.trial.insert(place, tried);
        }
        self.try_limits(cx);
    }

    /// No limit there: that of the project counts, on the page of a category.
    fn clear_limit(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.limiting.is_due = true;
        self.try_limit(kind, written(kind, None), Ok(None), cx);
    }

    /// Gives up what is typed, on every page.
    fn drop_trial(&mut self, cx: &mut Context<Self>) {
        self.limiting.trial.clear();
        self.limiting.is_due = true;
        self.try_limits(cx);
    }

    /// Has what is typed written, unless some of it makes no sense.
    pub(super) fn save_limits(&mut self, cx: &mut Context<Self>) {
        let limiting = &self.limiting;
        if limiting.known().is_some() && !limiting.trial.is_empty() && !limiting.is_wrong() {
            cx.emit(OnLimits::Save(limiting.sets()));
        }
    }

    /// Back to what the page is over. What is typed goes with it, and can be had back.
    pub(super) fn close_limits(&mut self, cx: &mut Context<Self>) {
        let limiting = &mut self.limiting;
        if !mem::replace(&mut limiting.is_open, false) {
            return;
        }
        limiting._judging = None;
        let trial = mem::take(&mut limiting.trial);
        cx.emit(OnLimits::Count);
        cx.notify();
        if trial.is_empty() {
            return;
        }
        let (scope, view) = (limiting.scope.clone(), cx.weak_entity());
        let left = Toast::notice(format!("{} not saved", counted(trial.len())));
        let left = left.detail("What was typed is given up.");
        let left = left.action("Undo", move |window, cx: &mut App| {
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.limiting.trial = trial.clone();
                view.open_limits(scope.clone(), None, window, cx);
            });
        });
        toast(left.keyed(LEFT), cx);
    }

    /// Whether the key was for the page.
    pub(super) fn limits_key(
        &mut self,
        pressed: &Keystroke,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.limiting.is_open {
            return false;
        }
        if pressed.key == "escape" && !pressed.modifiers.modified() {
            self.close_limits(cx);
            return true;
        }
        // The others would act on what the page is over. What is typed is for the field.
        let is_on_page = self.limiting.focus.contains_focused(window, cx);
        is_on_page
            && !pressed.modifiers.modified()
            && pressed.key != "p"
            && !self.limiting.is_typed(window, cx)
    }

    /// Puts in the fields what they have to say. One that means it already stays as it was typed.
    fn fill_limits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let limiting = &self.limiting;
        for line in &limiting.lines {
            let kind = line.kind;
            let texts = line.inputs.iter().map(|input| input.read(cx).value());
            let texts: Vec<SharedString> = texts.collect();
            let wanted = match limiting.tried(kind) {
                Some(tried) => tried.texts.clone(),
                None => {
                    let saved = limiting.allowed(kind, true);
                    match read(kind, &texts) == Ok(saved) {
                        true => texts.clone(),
                        false => written(kind, saved),
                    }
                }
            };
            let grey = match (limiting.inherited(kind), kind.form()) {
                (None, Form::Most) => vec!["None".into()],
                (inherited, _) => written(kind, inherited),
            };
            let is_closed = limiting.known().is_none();
            let texts = texts.into_iter().zip(wanted).zip(grey);
            for (input, ((text, wanted), grey)) in line.inputs.iter().zip(texts) {
                input.update(cx, |input, cx| {
                    if text != wanted {
                        input.set_value(wanted, window, cx);
                    }
                    input.set_placeholder(grey, window, cx);
                    input.set_disabled(is_closed, cx);
                });
            }
        }
    }

    /// How much of the panel the page covers, and the page.
    pub(super) fn limits_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (f32, Option<AnyElement>) {
        let is_open = self.limiting.is_open;
        // The keyboard does not go away with it.
        if !is_open && self.limiting.has_keys(window, cx) {
            window.focus(&self.focus, cx);
        }
        let share = fade("limits-there", is_open, PANEL, window, cx);
        if share <= 0.0 {
            return (0.0, None);
        }
        if mem::take(&mut self.limiting.is_due) {
            self.fill_limits(window, cx);
        }
        let colors = palette(cx);
        let page = div()
            .id("limits-page")
            .role(Role::Group)
            .aria_label("Limits")
            .absolute()
            .top_0()
            .left(px((1.0 - share) * SLIDE))
            .size_full()
            .occlude()
            .track_focus(&self.limiting.focus)
            .flex()
            .flex_col()
            .bg(colors.side)
            .opacity(share)
            .ui_text()
            .text_color(colors.text)
            .child(self.limits_head(cx))
            .child(self.limits_body(window, cx))
            .child(self.limits_foot(window, cx))
            .test_support();
        (share, Some(page.into_any_element()))
    }

    fn limits_head(&self, cx: &mut Context<Self>) -> Div {
        let back = Button::icon("limits-back", Icon::Lucide("arrow-left"), "Back (Escape)")
            .on_click(cx.listener(|view, _, _, cx| view.close_limits(cx)));
        let scopes = self.limiting.scopes();
        let whole = SelectOption::new("whole", "Whole project");
        let options = scopes.iter().map(|name| {
            let name = shown(name);
            // No name is taken for the whole project.
            SelectOption::new(format!("of-{name}"), name)
        });
        let options: Vec<_> = [whole].into_iter().chain(options).collect();
        let scope = self.limiting.scope.as_deref().map(key);
        let at = scope.and_then(|scope| scopes.iter().position(|name| key(name) == scope));
        let view = cx.weak_entity();
        let select = Select::new("limits-of", options, at.map_or(0, |at| at + 1))
            .compact()
            .width(px(SCOPE))
            .on_choose(move |at, _, cx| {
                let category = at.checked_sub(1).and_then(|at| scopes.get(at).cloned());
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| view.look_at_limits_of(category, cx));
            });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(HEAD))
            .px(px(9.0))
            .border_b_1()
            .border_color(palette(cx).line)
            .child(back)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Limits"),
            )
            .child(select)
    }

    fn limits_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let refused = match &self.limiting.limits {
            Some(Err(refused)) => Some(refused.clone()),
            Some(Ok(_)) | None => None,
        };
        let is_refused = refused.is_some();
        // They are the children of what scrolls, for one to be brought into sight by its rank.
        let mut children = vec![Self::limits_refused(refused, cx).into_any_element()];
        let mut wanted = None;
        let is_beside = self.shown.is_some() && self.is_page_of_shown();
        for (form, is_least, heading) in [
            (Form::Most, false, "At most"),
            (Form::Most, true, "At least"),
            (Form::Between, false, "From, to"),
            (Form::Named, false, ""),
        ] {
            let is_of = |kind: &Kind| kind.form() == form && kind.is_least() == is_least;
            let kinds: Vec<Kind> = Kind::ALL.into_iter().filter(is_of).collect();
            if kinds.is_empty() {
                continue;
            }
            if !heading.is_empty() {
                let has = (form == Form::Most && is_beside).then_some("It has");
                let row = Self::limit_row(div(), div().child(heading), div().children(has));
                let row = row
                    .h(px(LINE - 4.0))
                    .text_size(px(11.5))
                    .text_color(colors.mute);
                children.push(row.into_any_element());
            }
            for kind in kinds {
                if self.limiting.wanted == Some(kind) {
                    wanted = Some(children.len());
                }
                children.push(self.limit_line(kind, is_beside, window, cx));
            }
        }
        let last = children.len();
        let counted = (!is_refused).then(|| self.limits_count(cx));
        children.extend(counted);
        // It moves as the list itself does.
        let is_listed = self.limiting.is_listed;
        let there = fade("limits-growing", is_listed, PANEL, window, cx);
        if self.limiting.is_growing {
            self.limiting.scroll.scroll_to_item(last);
            self.limiting.is_growing = is_listed && there < 1.0;
        }
        if let Some(at) = wanted {
            let scroll = &self.limiting.scroll;
            scroll.scroll_to_item(at);
            // It is not known where anything is before the first image.
            match scroll.bounds().size.height > px(0.0) {
                true => self.limiting.wanted = None,
                false => window.request_animation_frame(),
            }
        }
        div()
            .id("limits-lines")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.limiting.scroll)
            .px(px(10.0))
            .pt(px(4.0))
            .pb(px(12.0))
            .children(children)
            .test_support()
    }

    /// Whether what the page says is about the model beside.
    fn is_page_of_shown(&self) -> bool {
        let scope = self.limiting.scope.as_deref().and_then(key);
        scope.is_none() || scope == self.limiting.of
    }

    fn limits_refused(refused: Option<NoLimits>, cx: &App) -> impl IntoElement + use<> {
        let colors = palette(cx);
        // The two lines are one text for what folds it away.
        let said = refused.map(|NoLimits { title, why }| format!("{title}\n{why}").into());
        presence_of("limits-refused-there", said, move |said: SharedString| {
            let (title, why) = said.split_once('\n').unwrap_or((&*said, ""));
            let why = format!("{why} No limit counts until it is put right there.");
            div()
                .id("limits-refused")
                .role(Role::Alert)
                .aria_label(format!("{title}. {why}"))
                .my(px(8.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(radius::LIST_ROW)
                .bg(colors.fail_bg)
                .text_size(px(12.5))
                .line_height(px(18.0))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_owned()),
                )
                .child(why)
                .test_support()
                .into_any_element()
        })
    }

    fn limit_row(name: Div, field: Div, has: Div) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .max_w(px(WIDEST))
            .child(name.flex_none().w(px(NAME)))
            .child(field.flex_none().w(px(FIELD)))
            .child(
                has.flex_1()
                    .min_w_0()
                    .text_right()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis(),
            )
    }

    /// Its name, where it is typed, and what the model beside has.
    fn limit_line(
        &self,
        kind: Kind,
        is_beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = palette(cx);
        let limiting = &self.limiting;
        let line = limiting.lines.iter().find(|line| line.kind == kind);
        let Some(line) = line else {
            return div().into_any_element();
        };
        let id = format!("limit-{}", kind.name());
        let title = title(kind);
        let tried = limiting.tried(kind);
        let is_tried = tried.is_some();
        let now = limiting.now(kind);
        let wrong = tried.and_then(|tried| tried.allowed.err());
        let is_set = tried.map_or(now.is_some(), |tried| tried.allowed != Ok(None));
        let has = limiting.seen.has.get(&kind).filter(|_| is_beside).cloned();
        // The pieces of a model are measured apart only once the project asks it: a trial waits for
        // its save.
        let basis = self.knowing.basis();
        let is_of_before = limiting.seen.waits || basis.is_some_and(Basis::waits);
        let is_checked = has.is_some() && is_of_before && is_measured(kind);
        let is_unmeasured =
            kind == Kind::Apart && basis.is_some_and(|basis| !basis.is_measured_apart());
        let is_held = self.shown.is_some() && basis.is_none();
        let waits = is_beside && is_set && (is_unmeasured || is_held);
        // Once the project asks it, the model is read again for it.
        let mut saved = limiting
            .known()
            .into_iter()
            .flat_map(|limits| limits.iter());
        let is_saved = saved.any(|line| line.kind == Kind::Apart);
        let once = match is_held || is_saved {
            true => ONCE_STILL,
            false => ONCE_SAVED,
        };
        let has = has.or_else(|| waits.then(|| SharedString::from(once)));
        let is_over = is_beside && limiting.seen.over.contains(&kind);

        let texts = match tried {
            Some(tried) if is_set => tried.texts.clone(),
            _ => written(kind, now),
        };
        let texts = match (is_set, limiting.inherited(kind)) {
            (true, _) => texts.join(" to "),
            (false, Some(inherited)) => {
                let inherited = written(kind, Some(inherited)).join(" to ");
                format!("{inherited} by the project")
            }
            (false, None) => "no limit".to_owned(),
        };
        let mut said = format!("{title}: {texts}");
        if is_tried {
            said.push_str(", not saved");
        }
        match &has {
            Some(_) if waits => said.push_str(&format!(", judged {once}")),
            Some(has) => said.push_str(&format!(", it has {has}")),
            None => {}
        }
        if is_checked {
            said.push_str(CHECKED);
        }
        if is_over {
            said.push_str(", over");
        }

        let dot = fade(format!("{id}-dot"), is_tried, HOVER, window, cx);
        let lit = limiting.lit.contains(&kind);
        let lit = fade(format!("{id}-lit"), lit, PANEL, window, cx);
        let name = div()
            .relative()
            .flex()
            .items_center()
            .text_color(if is_set { colors.text } else { colors.mute })
            .child(
                // Beside the line, where the names of the others do not move for it.
                div()
                    .absolute()
                    .left(px(-8.0))
                    .size(px(5.0))
                    .rounded_full()
                    .bg(colors.text)
                    .opacity(dot),
            )
            // A long one takes two lines, which hold in the height of one.
            .child(div().w_full().line_height(px(15.0)).child(title.clone()));
        let field = match kind.form() {
            Form::Named => div().child(self.style_menu(line, now, cx)),
            Form::Most | Form::Between => {
                let names = match line.inputs.len() {
                    1 if kind.is_least() => vec![format!("{title}, at least")],
                    1 => vec![format!("{title}, at most")],
                    _ => vec![format!("{title}, from"), format!("{title}, to")],
                };
                let inputs = line.inputs.iter().zip(names);
                let field = UnitField {
                    id: id.clone().into(),
                    inputs: inputs.map(|(input, name)| (input, name.into())).collect(),
                    unit: kind.unit(),
                    clears: match limiting.scope {
                        Some(_) => "As the project",
                        None => "No limit",
                    },
                    is_set,
                    is_wrong: wrong.is_some(),
                    is_closed: limiting.known().is_none(),
                };
                let view = cx.weak_entity();
                let on_clear = move |_: &mut Window, cx: &mut App| {
                    // It is what is drawn: it is there.
                    let _ = view.update(cx, |view, cx| view.clear_limit(kind, cx));
                };
                field.element(on_clear, window, cx)
            }
        };
        let ink = if is_over { colors.fail } else { colors.mute };
        let has = has.map(|has| match is_checked {
            true => being_checked(&has, cx).into_any_element(),
            false => has.into_any_element(),
        });
        let has = div().mono(11.5).text_color(ink).children(has);
        let row = Self::limit_row(name, field, has).min_h(px(LINE));
        // One that is half typed is not wrong yet for who types it.
        let mut keys = line.inputs.iter().map(|input| input.focus_handle(cx));
        let is_half = tried.is_some_and(|it| it.texts.iter().any(|text| text.trim().is_empty()));
        let is_going_on = is_half && keys.any(|keys| keys.is_focused(window));
        let why = wrong.filter(|_| !is_going_on);
        let why = why.map(|what| SharedString::from(format!("It is {what}.")));
        let why_id = SharedString::from(format!("{id}-why"));
        let why = presence_of(format!("{id}-why-there"), why, move |why| {
            div()
                .id(why_id)
                .role(Role::Alert)
                .aria_label(why.clone())
                .pb(px(6.0))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.fail)
                .child(why)
                .test_support()
                .into_any_element()
        });
        div()
            .id(SharedString::from(id))
            .role(Role::Group)
            .aria_label(said)
            .rounded(radius::LIST_ROW)
            .bg(colors.wait_bg.opacity(lit))
            .text_size(px(12.5))
            .child(row)
            .child(why)
            .test_support()
            .into_any_element()
    }

    /// The styles of the names, and none of them, which says that of the project.
    fn style_menu(&self, line: &Line, now: Option<Allowed>, cx: &mut Context<Self>) -> Select {
        let kind = line.kind;
        let style = |allowed: Option<Allowed>| match allowed {
            Some(Allowed::Named(style)) => Some(style),
            _ => None,
        };
        let inherited = style(self.limiting.inherited(kind));
        let none = SelectOption::new("none", inherited.map_or("Any", Style::name));
        let none = match self.limiting.scope {
            Some(_) => none.line("As the project"),
            None => none,
        };
        let styles = Style::ALL.map(|style| {
            let name = style.name();
            SelectOption::new(name, name).tone(Tone::Quiet)
        });
        let at = style(now).and_then(|now| Style::ALL.iter().position(|style| *style == now));
        let view = cx.weak_entity();
        Select::new(
            format!("limit-{}-style", kind.name()),
            [none].into_iter().chain(styles),
            at.map_or(0, |at| at + 1),
        )
        .compact()
        .width(px(FIELD))
        .track_focus(&line.focus)
        .disabled(self.limiting.known().is_none())
        .on_choose(move |at, _, cx| {
            let style = at.checked_sub(1).and_then(|at| Style::ALL.get(at).copied());
            let allowed = style.map(Allowed::Named);
            // It is what is drawn: it is there.
            let _ = view.update(cx, |view, cx| {
                view.try_limit(kind, written(kind, allowed), Ok(allowed), cx);
            });
        })
    }

    /// How many of the models that are known would go over, which opens on them.
    fn limits_count(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        let limiting = &self.limiting;
        let limits = limiting.with_trial();
        let is_limited = limits.is_some_and(|limits| !limits.is_empty());
        let words = match &limiting.would {
            Some(would) => would.sentence(!limiting.trial.is_empty()),
            None if is_limited => "Counting the models".to_owned(),
            None => "With no limit, nothing is judged".to_owned(),
        };
        let words = SharedString::from(words);
        let over = limiting.would.as_ref().filter(|would| would.count > 0);
        let text = div()
            .text_size(px(12.5))
            .line_height(px(18.0))
            .text_color(if over.is_some() {
                colors.fail
            } else {
                colors.mute
            })
            .child(words.clone());
        let around = div()
            .mt(px(12.0))
            .pt(px(8.0))
            .max_w(px(WIDEST))
            .border_t_1()
            .border_color(colors.line);
        let Some(would) = over else {
            let line = div()
                .id("limits-over")
                .role(Role::Status)
                .aria_label(words)
                .p(px(6.0))
                .child(text)
                .test_support();
            return around.child(line).into_any_element();
        };
        let rows = would.over.iter().map(|Goes { path, name, what }| {
            let what = div()
                .text_size(px(11.5))
                .line_height(px(16.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(colors.mute)
                .child(what.clone());
            let id = SharedString::from(format!("limits-over-{}", path.display()));
            let path = path.clone();
            TreeRow::new(id, name.clone())
                .cut_middle()
                .second(what)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(OnLimits::LookAt(path.clone()));
                }))
        });
        let rows: Vec<TreeRow> = rows.collect();
        let more = would.count - would.over.len();
        let more = (more > 0).then(|| {
            div()
                .px(px(6.0))
                .py(px(4.0))
                .text_size(px(11.5))
                .text_color(colors.mute)
                .child(format!("and {} more", grouped(more as u64)))
        });
        let view = cx.weak_entity();
        let list = Unfolding::new("limits-over", limiting.is_listed)
            .label(words)
            .line(text)
            .body(div().children(rows).children(more))
            .on_toggle(move |is_listed, _, cx| {
                // It is what is drawn: it is there.
                let _ = view.update(cx, |view, cx| {
                    view.limiting.is_listed = is_listed;
                    view.limiting.is_growing = is_listed;
                    cx.notify();
                });
            });
        around.child(list).into_any_element()
    }

    fn limits_foot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let count = self.limiting.trial.len();
        let is_tried = count > 0;
        if is_tried {
            self.limiting.count = count;
        }
        let is_wrong = self.limiting.is_wrong();
        let can_save = is_tried && !is_wrong && self.limiting.known().is_some();
        let there = fade("limits-tried", is_tried, HOVER, window, cx);
        let how_many = counted(self.limiting.count);
        let not_saved = div()
            .id("limits-not-saved")
            .role(Role::Status)
            .aria_label(format!("Not saved, {how_many}"))
            .flex_1()
            .min_w_0()
            .pl(px(5.0))
            .line_height(px(15.0))
            .opacity(there)
            .child(div().text_size(px(12.0)).child("Not saved"))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(colors.mute)
                    .child(how_many),
            )
            .test_support();
        let leave = Button::secondary("limits-leave", "Leave")
            .tooltip("Give up what is typed")
            .disabled(!is_tried)
            .on_click(cx.listener(|view, _, _, cx| view.drop_trial(cx)));
        let save = Button::primary("limits-save", "Save")
            .tooltip(match is_wrong {
                true => "Something that is typed makes no sense",
                false => "Save (Ctrl S)",
            })
            .disabled(!can_save)
            .on_click(cx.listener(|view, _, _, cx| view.save_limits(cx)));
        let row = (there > 0.0).then(|| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(not_saved)
                .child(div().flex_none().opacity(there).child(leave))
                .child(div().flex_none().opacity(there).child(save))
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(FOOT))
            .px(px(9.0))
            .bg(colors.rail)
            .border_t_1()
            .border_color(colors.line)
            .children(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(all: &[&str]) -> Vec<SharedString> {
        all.iter().map(|text| (*text).to_owned().into()).collect()
    }

    #[test]
    fn a_number_is_read_as_it_is_typed() {
        let most = |kind, text| read(kind, &texts(&[text]));
        let right = |most| Ok(Some(Allowed::Most(most)));
        for text in ["20000", "20,000", " 20 000 "] {
            assert_eq!(most(Kind::Triangles, text), right(20_000.0), "{text}");
        }
        assert_eq!(most(Kind::MemoryMb, "1,5"), right(1.5));
        assert_eq!(most(Kind::Triangles, " "), Ok(None));
        for text in ["1.5", "1,5", "20,00", ",200", "2000,000", "-1", "many"] {
            assert!(most(Kind::Triangles, text).is_err(), "{text}");
        }
        let side = |from, to| read(Kind::Height, &texts(&[from, to]));
        assert_eq!(side("0,4", "1.4"), Ok(Some(Allowed::Between(0.4, 1.4))));
        assert_eq!(side("", ""), Ok(None));
        for (from, to) in [("", "1"), ("1", ""), ("2", "1"), ("a", "1")] {
            assert!(side(from, to).is_err(), "{from} {to}");
        }
    }

    #[test]
    fn what_is_saved_is_written_as_it_is_read() {
        for (kind, allowed) in [
            (Kind::Triangles, Allowed::Most(1_234_567.0)),
            (Kind::MemoryMb, Allowed::Most(0.25)),
            (Kind::Width, Allowed::Between(0.0, 1.25)),
        ] {
            assert_eq!(read(kind, &written(kind, Some(allowed))), Ok(Some(allowed)));
        }
        for kind in Kind::ALL.into_iter().filter(|it| it.form() != Form::Named) {
            assert_eq!(read(kind, &written(kind, None)), Ok(None));
        }
    }

    #[test]
    fn how_many_go_over_is_a_sentence() {
        let said = |of, count, is_tried| {
            let over = Vec::new();
            Would { of, count, over }.sentence(is_tried)
        };
        assert_eq!(said(0, 0, true), "No model is known yet");
        assert_eq!(
            said(1, 0, true),
            "The only model known so far would not go over"
        );
        assert_eq!(said(1, 1, false), "The only model known so far is over");
        assert_eq!(
            said(9, 0, false),
            "None of the 9 models known so far are over"
        );
        assert_eq!(said(9, 1, false), "1 of the 9 models known so far is over");
        assert_eq!(
            said(9, 2, true),
            "2 of the 9 models known so far would go over"
        );
    }

    #[test]
    fn what_a_model_has_from_and_to_holds_in_its_place() {
        let both = |least: f64, most: f64| said(&[least, most].into());
        assert_eq!(both(2130.1, 5210.4), "2130–5211");
        assert_eq!(both(399.9, 12_400.0), "399–13k");
        assert_eq!(both(0.55, 12.31), "0.5–12.4");
        assert_eq!(both(512.001, 512.002), "512.0");
    }

    #[test]
    fn a_stretch_that_is_typed_as_it_is_read_lets_the_model_through() {
        let said = |value: f64| said_of(Kind::Stretch, &value.into());
        for (value, expected) in [
            (3.0, "3.00"),
            (3.000_001, "3.00"),
            (3.004, "3.01"),
            (17.34, "17.4"),
        ] {
            assert_eq!(said(value), expected, "{value}");
        }
        assert_eq!(said_of(Kind::Width, &0.774.into()), "0.77");
        assert_eq!(said_of(Kind::Apart, &0.004_12.into()), "0.0042");
        assert_eq!(said_of(Kind::Apart, &0.5.into()), "0.5");
        assert_eq!(said_of(Kind::Apart, &0.0.into()), "0");
    }

    #[test]
    fn a_limit_has_a_name_that_is_read() {
        assert_eq!(title(Kind::UniqueTriangles), "Unique triangles");
        assert_eq!(title(Kind::TextureSize), "Texture size");
        assert_eq!(title(Kind::MemoryMb), "Memory");
        assert_eq!(title(Kind::Width), "Width");
        assert_eq!(title(Kind::Apart), "Apart");
    }
}
