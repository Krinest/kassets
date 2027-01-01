//! `For the engine`, under the categories: what the project gives an engine, in the place of the list and
//! of the picture. The page shows the plan of `ka export --all --plan`. It is made away from the window,
//! once the page is seen, and again when a file changes while it is. A hand writes one of the three words,
//! or the build: nothing else is written.

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui_design_system::motion::HOVER;
use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, EmptyState, Icon, KeyList, ProgressRing, ScrollArea, Segmented, Skeleton, Toast,
    TreeRow, Type, changed, fade, icon, palette, presence, toast,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, Context, ElementId, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::engine::plan::{Plan, Wanted};
use kassets_core::solids::grouped;
use kassets_render::Untrusted;

use super::Library;
use super::column::Entry;
use crate::engine::Memory;
use crate::output::shown;
use crate::window::engine::{
    self, ALWAYS, About, Fold, Limit, Line, Link, NOBODY, Note, ON_DEMAND, On, Told, WORDS, Work,
};
use crate::window::item::ROW;
use crate::window::said::sentence;

/// The panel at the right, as in the mockup.
const SIDE: f32 = 300.0;
/// On each side of the lines.
const AROUND: f32 = 10.0;
/// What the state of an output takes, and the room between the columns.
const STATE: f32 = 84.0;
const GAP: f32 = 14.0;
/// The height of a line of what places an output.
const LINK: f32 = 28.0;
/// The most the messages take of the height of the window: the lines stay in sight under them.
const MOST_NOTES: f32 = 0.4;

/// What each word does, in their order.
const DOES: [&str; 3] = [
    "Made each time.",
    "Made when something that is made places it.",
    "Not made. What places it and is made is stopped.",
];

/// Beside the words that cannot be said.
const NO_WORD: &str = "It stays in the script of another model, which has no word for it.";
const NOT_ALWAYS: &str = "A file is not made by itself: an engine gets it with what places it.";

const EXPORT: &str = "engine-export";

pub struct ForEngine {
    /// Goes up with each folder that is opened.
    round: u64,
    plan: Option<Plan>,
    /// The root of the project, which the paths of the plan go from.
    root: PathBuf,
    /// Something changed since the plan was made, or there is none yet.
    is_due: bool,
    /// The one that goes on. Another one takes its place.
    work: Option<Work>,
    /// What the plans before made: it is let go with the page, and with the folder.
    memory: Arc<Mutex<Memory>>,
    locked: Option<Untrusted>,
    /// Why there is no plan: where, then what.
    failed: Option<(String, String)>,
    /// The word that a hand has just said, until the plan has it.
    said: Option<(On, usize)>,
    lines: Rc<Vec<Line>>,
    /// The last ones that were said, which stay while they go away.
    notes: Vec<Note>,
    has_notes: bool,
    about: Option<Rc<About>>,
    /// The output that the panel is about, by its identity.
    chosen: Option<SharedString>,
    /// Those that are the same are listed.
    is_open: bool,
    /// The outputs whose parts are all said, by their identities.
    unfolded: HashSet<String>,
    /// The models are listed although nobody asks for one.
    shows_all: bool,
    scroll: ScrollHandle,
    over: ScrollHandle,
    beside: ScrollHandle,
    /// The line that the keys are on, of what places the chosen one and of what it places.
    link: Option<usize>,
    /// The keyboard on each button, by its name.
    stops: HashMap<SharedString, FocusHandle>,
}

impl Default for ForEngine {
    fn default() -> Self {
        Self {
            round: 0,
            plan: None,
            root: PathBuf::new(),
            is_due: true,
            work: None,
            memory: Arc::default(),
            locked: None,
            failed: None,
            said: None,
            lines: Rc::default(),
            notes: Vec::new(),
            has_notes: false,
            about: None,
            chosen: None,
            is_open: false,
            unfolded: HashSet::new(),
            shows_all: false,
            scroll: ScrollHandle::new(),
            over: ScrollHandle::new(),
            beside: ScrollHandle::new(),
            link: None,
            stops: HashMap::new(),
        }
    }
}

impl ForEngine {
    /// Another folder is opened. A build that is being written goes on to its end, and nobody hears of it.
    pub fn leave(&mut self) {
        *self = Self {
            round: self.round + 1,
            stops: mem::take(&mut self.stops),
            ..Self::default()
        };
    }

    /// The page is left: what the plans made is let go.
    pub fn forget(&mut self) {
        self.memory = Arc::default();
    }

    /// What is beside the name of the page. Nothing as long as it is not known, or not any more.
    pub fn count(&self) -> SharedString {
        let known = self.plan.as_ref().filter(|_| !self.is_due);
        known.map(engine::count).unwrap_or_default()
    }

    fn put(&mut self, plan: Plan) {
        self.plan = Some(plan);
        self.follow();
    }

    /// The lines, the messages and the panel are those of the plan.
    fn follow(&mut self) {
        let Some(plan) = &self.plan else {
            self.lines = Rc::default();
            (self.has_notes, self.about) = (false, None);
            return;
        };
        self.lines = Rc::new(engine::lines(plan, self.is_open, &self.unfolded));
        let notes = engine::notes(plan);
        self.has_notes = !notes.is_empty();
        if self.has_notes {
            self.notes = notes;
        }
        let about = self
            .chosen
            .as_ref()
            .and_then(|chosen| engine::about(plan, chosen));
        self.about = about.map(Rc::new);
    }

    fn is_building(&self) -> bool {
        self.work.as_ref().is_some_and(|work| work.is_build)
    }

    /// Whether the plan that is there, if there is one, is not the one to go by.
    fn is_planning(&self) -> bool {
        let is_told = self.locked.is_some() || self.failed.is_some();
        let is_made = self.is_due || self.work.is_some() || self.said.is_some();
        is_made || (self.plan.is_none() && !is_told)
    }

    /// Why nothing can be exported now.
    fn holds_back(&self) -> Option<&'static str> {
        if self.is_building() {
            return Some("It is being exported");
        }
        if self.is_planning() {
            return Some("The plan is being made");
        }
        match &self.plan {
            None if self.locked.is_some() => Some("The scripts of this project do not run"),
            None => Some("The plan cannot be made"),
            Some(plan) if !plan.stopped.is_empty() => {
                Some("A model that is never made is needed: one of the two has to change")
            }
            Some(plan) if plan.is_unasked() => {
                Some("No model is asked for: the build of before stays")
            }
            Some(plan) if plan.is_same() => Some("All is as it was written"),
            Some(_) => None,
        }
    }

    /// The plan in a sentence, or what is being done.
    fn summary(&self) -> String {
        if self.is_building() {
            return "Exporting".to_owned();
        }
        match (&self.plan, self.is_planning()) {
            (None, true) => "Making the plan".to_owned(),
            (Some(_), true) => "Making the plan again".to_owned(),
            (Some(plan), false) => engine::summary(plan),
            (None, false) => String::new(),
        }
    }

    fn stop(&mut self, id: &SharedString, cx: &App) -> FocusHandle {
        let stop = self.stops.entry(id.clone());
        let stop = stop.or_insert_with(|| cx.focus_handle().tab_stop(true));
        stop.clone()
    }
}

impl Library {
    /// Whether the page is what is seen.
    pub(super) fn is_for_engine(&self) -> bool {
        self.column_entry() == Entry::Engine && self.tabs.is_library()
    }

    /// What is asked for is beside the models, which come back in the place of the page.
    pub(super) fn leave_engine(&mut self, cx: &mut Context<Self>) {
        if self.is_for_engine() {
            self.look_in(Entry::All, cx);
        }
    }

    /// The plan is not the one of the project any more. It is made again once its page is seen.
    pub(super) fn plan_again(&mut self, cx: &mut Context<Self>) {
        self.engine.is_due = true;
        cx.notify();
    }

    /// The page is seen: a plan that is due is made. One at a time, or a tool that saves again and again
    /// would run all the scripts as many times at once.
    fn see_plan(&mut self) {
        if self.engine.is_due && self.engine.work.is_none() && !self.following.is_gone() {
            self.engine.is_due = false;
            self.begin_for_engine(false);
        }
    }

    fn begin_for_engine(&mut self, is_build: bool) {
        let Some(folder) = self.folder().cloned() else {
            // It is asked for again once the folder is there.
            self.engine.is_due = true;
            return;
        };
        let (scripts, wake) = (self.loader.scripts().clone(), self.again.wake.clone());
        let memory = Arc::clone(&self.engine.memory);
        self.engine.work = Some(Work::new(folder, (scripts, memory), is_build, wake));
    }

    /// The plan, or the build, once it is there.
    pub(super) fn hear_engine(&mut self, cx: &mut Context<Self>) {
        let Some(work) = &self.engine.work else {
            return;
        };
        let (Some(told), is_build) = (work.take(), work.is_build) else {
            return;
        };
        let engine = &mut self.engine;
        engine.work = None;
        (engine.locked, engine.failed) = (None, None);
        let toast = match told {
            Told::Planned(plan, root) => {
                engine.said = None;
                engine.root = root;
                engine.put(plan);
                None
            }
            Told::Built(plan) => {
                let title = match engine::to_write(&plan) {
                    0 => "The build is written".to_owned(),
                    count => format!("{} written", engine::outputs(count)),
                };
                let toast = Toast::success(title).detail(shown(&plan.folder));
                engine.put(engine::written(plan));
                Some(toast)
            }
            Told::Locked(project) => {
                (engine.said, engine.plan) = (None, None);
                engine.locked = Some(project);
                engine.follow();
                None
            }
            Told::Failed { place, why } if is_build => {
                // Some of it may be there.
                engine.is_due = true;
                let why = match place.is_empty() {
                    true => why,
                    false => format!("{place}: {why}"),
                };
                Some(Toast::failure("Not exported").detail(why))
            }
            Told::Failed { place, why } => {
                (engine.said, engine.plan) = (None, None);
                engine.failed = Some((place, why));
                engine.follow();
                None
            }
        };
        if let Some(toast) = toast {
            self.toasts.update(cx, |toasts, cx| toasts.push(toast, cx));
        }
        cx.notify();
    }

    fn export_for_engine(&mut self, cx: &mut Context<Self>) {
        if self.engine.holds_back().is_none() {
            self.begin_for_engine(true);
            cx.notify();
        }
    }

    /// Writes one of the three words. The plan follows it.
    fn want_for_engine(&mut self, on: On, to: usize, cx: &mut Context<Self>) {
        let Some(folder) = self
            .folder()
            .cloned()
            .filter(|_| !self.engine.is_building())
        else {
            return;
        };
        let round = self.engine.round;
        self.engine.said = Some((on.clone(), to));
        let write = cx.background_spawn(async move { engine::want(&folder, &on, to) });
        cx.spawn(async move |library, cx| {
            let written = write.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                if library.engine.round != round {
                    return;
                }
                match written {
                    Ok(()) => {
                        // A plan that is being made is of before.
                        library.engine.work = None;
                        library.plan_again(cx);
                    }
                    Err(why) => {
                        library.engine.said = None;
                        let toast = Toast::failure("Not changed").detail(sentence(&why));
                        library
                            .toasts
                            .update(cx, |toasts, cx| toasts.push(toast, cx));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The button that was clicked goes away: the keys would go with it.
    fn want_from_a_button(&mut self, on: On, to: usize, cx: &mut Context<Self>) {
        self.takes_focus = true;
        self.want_for_engine(on, to, cx);
    }

    fn choose_output(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let engine = &mut self.engine;
        let its: &str = &id;
        let is_made = |plan: &Plan| plan.outputs.iter().any(|it| it.id == its);
        // What a line leads to may be in what is folded.
        let is_listed = engine.lines.iter().any(|line| line.is(its));
        if engine.plan.as_ref().is_some_and(is_made) && !is_listed {
            engine.is_open = true;
        }
        if engine.chosen.as_ref() != Some(&id) {
            engine.link = None;
            engine.beside = ScrollHandle::new();
        }
        engine.chosen = Some(id);
        engine.follow();
        cx.notify();
    }

    fn go_to_output(&mut self, at: usize, cx: &mut Context<Self>) {
        let lines = self.engine.lines.clone();
        let is_line = |at: usize| matches!(lines.get(at), Some(Line::Output { .. }));
        let to = past_headings(at, self.line_of_chosen(), lines.len(), is_line);
        if let Some(Line::Output { id, .. }) = to.and_then(|at| lines.get(at)) {
            self.choose_output(id.clone(), cx);
        }
    }

    fn go_to_link(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(about) = self.engine.about.clone() else {
            return;
        };
        let links = &about.links;
        let is_line = |at: usize| matches!(links.get(at), Some(Link::To { .. }));
        self.engine.link = past_headings(at, self.engine.link, links.len(), is_line);
        cx.notify();
    }

    fn follow_link(&mut self, at: usize, cx: &mut Context<Self>) {
        let about = self.engine.about.clone();
        let link = about.as_ref().and_then(|about| about.links.get(at));
        if let Some(Link::To { id, .. }) = link {
            self.choose_output(id.clone(), cx);
        }
    }

    fn line_of_chosen(&self) -> Option<usize> {
        let chosen = self.engine.chosen.as_ref()?;
        self.engine.lines.iter().position(|line| line.is(chosen))
    }

    /// The page, in the place of the list and of the picture.
    pub(super) fn engine_page(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.see_plan();
        let head = self.engine_head(window, cx);
        let engine = &self.engine;
        let is_unasked = engine.plan.as_ref().is_some_and(Plan::is_unasked);
        let said = if let Some(project) = engine.locked.clone() {
            Some(self.engine_locked(project, cx))
        } else if engine.failed.is_some() {
            Some(self.engine_failed(cx))
        } else if engine.plan.is_none() {
            Some(coming().into_any_element())
        } else if is_unasked && !engine.shows_all {
            Some(self.engine_unasked(cx))
        } else {
            None
        };
        let rest = match said {
            // The keyboard is where it is in the list.
            Some(said) => div().size_full().track_focus(&self.list.focus).child(said),
            None => {
                let room = (width - SIDE).max(0.0);
                let height = f32::from(window.viewport_size().height);
                let notes = self.engine_notes(height * MOST_NOTES, cx);
                let list = self.engine_list(room, cx);
                let list = div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(presence("engine-notes", self.engine.has_notes, notes))
                    .child(div().flex_1().min_h_0().px(px(AROUND)).child(list));
                let side = self.engine_side(cx);
                div().size_full().flex().child(list).child(side)
            }
        };
        div()
            .id("engine-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(palette(cx).bg)
            .ui_text()
            .child(head)
            .child(div().flex_1().min_h_0().child(rest))
            .test_support()
            .into_any_element()
    }

    /// Its name, the plan in a sentence, and the button that writes it.
    fn engine_head(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let go = self.engine.stop(&EXPORT.into(), cx);
        let engine = &self.engine;
        let summary = SharedString::from(engine.summary());
        let holds_back = engine.holds_back();
        let waits = engine.plan.as_ref().map_or(0, engine::to_write);
        let label = match waits {
            0 => "Export".to_owned(),
            waits => format!("Export {}", grouped(waits as u64)),
        };
        let export = Button::primary(EXPORT, label)
            .track_focus(&go)
            .disabled(holds_back.is_some())
            .when_some(holds_back, Button::tooltip)
            .on_click(cx.listener(|this, _, _, cx| this.export_for_engine(cx)));
        let is_working = engine.is_building() || engine.is_planning();
        let working = fade("engine-working", is_working, HOVER, window, cx);
        let ring = (working > 0.0).then(|| {
            let ring = ProgressRing::unknown("engine-ring").label(summary.clone());
            div().flex_none().opacity(working).child(ring)
        });
        let said = "engine-said";
        let shown_now = changed(&said.into(), &summary, window, cx);
        let folder = engine.plan.as_ref().map(|plan| shown(&plan.folder));
        let folder = folder.map(|folder| {
            div()
                .min_w_0()
                .flex()
                .gap(px(5.0))
                .child("·")
                .child(div().mono(11.5).child(folder))
        });
        let line = div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .text_size(px(12.5))
            .line_height(px(19.0))
            .text_color(colors.faint)
            .children(ring)
            .child(
                div()
                    .id(said)
                    .role(Role::Status)
                    .aria_label(summary.clone())
                    .opacity(shown_now)
                    .child(summary)
                    .test_support(),
            )
            .children(folder);
        let title = div()
            .text_size(px(15.0))
            .line_height(px(22.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child("For the engine");
        div()
            .flex_none()
            .child(toast::uncovered("engine-uncovered"))
            .flex()
            .items_center()
            .gap(px(12.0))
            .py(px(12.0))
            .px(px(18.0))
            .border_b_1()
            .border_color(colors.line)
            .child(div().flex_1().min_w_0().child(title).child(line))
            .child(div().flex_none().child(export))
    }

    /// Asks before the scripts of the project run, or says why it cannot be asked.
    fn engine_locked(&mut self, project: Untrusted, cx: &mut Context<Self>) -> AnyElement {
        let id = SharedString::from("engine-run-scripts");
        let stop = self.engine.stop(&id, cx);
        let name = project.root.file_name().unwrap_or_default();
        let name = shown(&name.to_string_lossy());
        let root = shown(&project.root.to_string_lossy());
        let why = project.why.as_deref().map(sentence);
        let glyph = Icon::Lucide("code");
        if !project.can_be_trusted() {
            let title = format!("The scripts of {name} are not run");
            let again = self.engine_again(cx);
            let page = EmptyState::new("engine-locked", glyph, title);
            return page
                .line(why.unwrap_or_default())
                .action(again)
                .into_any_element();
        }
        let run = Button::primary(id, "Run them")
            .tooltip(format!("Run the scripts of {root}"))
            .track_focus(&stop)
            .on_click(cx.listener(move |this, _, _, cx| this.trust(&project, cx)));
        EmptyState::new(
            "engine-locked",
            glyph,
            format!("Run the scripts of {name}?"),
        )
        .line("The plan is made by running them. They write nothing, and have no network.")
        .when_some(why, EmptyState::line)
        .action(run)
        .into_any_element()
    }

    fn engine_failed(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let again = self.engine_again(cx);
        let (place, why) = self.engine.failed.clone().unwrap_or_default();
        EmptyState::new("engine-failed", Icon::Warning, "The plan cannot be made")
            .when(!place.is_empty(), |page| page.line(place))
            .line(why)
            .selectable()
            .action(again)
            .into_any_element()
    }

    fn engine_again(&mut self, cx: &mut Context<Self>) -> Button {
        let id = SharedString::from("engine-again");
        let stop = self.engine.stop(&id, cx);
        Button::secondary(id, "Try again")
            .track_focus(&stop)
            .on_click(cx.listener(|this, _, _, cx| {
                this.takes_focus = true;
                (this.engine.locked, this.engine.failed) = (None, None);
                this.plan_again(cx);
            }))
    }

    /// The first time: the models that place others and that nothing places are offered. None is chosen by
    /// itself.
    fn engine_unasked(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let engine = &self.engine;
        let left = engine.plan.iter().flat_map(|plan| &plan.left);
        let offered = left.filter(|left| {
            let path = engine.root.join(&left.source);
            let places_others = || {
                let placing = self.rows.placed_of(&path);
                placing.is_some_and(|it| !it.placed.is_empty())
            };
            let is_free = left.variant.is_none() && left.wanted == Wanted::OnDemand;
            is_free && places_others() && self.rows.users_of(&path).is_empty()
        });
        let offered = offered.take(2).map(|left| {
            let on = On {
                source: left.source.clone(),
                variant: None,
            };
            (shown(&left.name), on)
        });
        let offered: Vec<(String, On)> = offered.collect();
        let has_models = engine.plan.as_ref().is_some_and(|it| !it.left.is_empty());
        let mut page = EmptyState::new("engine-unasked", Icon::Lucide("box"), NOBODY).line(
            "Say Always for the models that your engine needs, a yard or a room. What they place \
             comes with them.",
        );
        for (at, (name, on)) in offered.into_iter().enumerate() {
            let id = SharedString::from(format!("engine-always-{at}"));
            let label = format!("Always make {name}");
            let button = match at {
                0 => Button::primary(id.clone(), label),
                _ => Button::secondary(id.clone(), label),
            };
            let button = button.track_focus(&self.engine.stop(&id, cx));
            page = page.action(button.on_click(cx.listener(move |this, _, _, cx| {
                this.want_from_a_button(on.clone(), ALWAYS, cx);
            })));
        }
        let id = SharedString::from("engine-show-models");
        let stop = self.engine.stop(&id, cx);
        // The kit takes two buttons there at most.
        let all_models = Button::quiet(id, "Choose among all the models")
            .track_focus(&stop)
            .on_click(cx.listener(|this, _, _, cx| {
                this.takes_focus = true;
                this.engine.shows_all = true;
                cx.notify();
            }));
        let models = div().flex_none().flex().justify_center().pb(px(24.0));
        let models = has_models.then(|| models.child(all_models));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(page))
            .children(models)
            .into_any_element()
    }

    /// What stops the build, and what parts or becomes one, over the lines.
    fn engine_notes(&mut self, most: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let notes = mem::take(&mut self.engine.notes);
        let mut drawn = Vec::with_capacity(notes.len());
        for (at, note) in notes.iter().enumerate() {
            let title = div()
                .id(SharedString::from(format!("engine-note-{at}")))
                .role(Role::Status)
                .aria_label(note.title.clone())
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(13.5))
                .line_height(px(20.0))
                .text_color(match note.stop {
                    Some(_) => colors.fail,
                    None => colors.text,
                })
                .child(note.title.clone())
                .test_support();
            let rows = note.rows.iter().map(|(who, goes)| {
                div()
                    .flex()
                    .gap(px(12.0))
                    .py(px(3.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(120.0))
                            .text_color(colors.text)
                            .child(who.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(goes.clone()))
            });
            let words = div()
                .mt(px(2.0))
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(colors.mute)
                .children(note.text.clone().map(|text| div().child(text)))
                .children(rows);
            let ways = note.stop.as_ref().map(|stop| {
                let id = SharedString::from(format!("engine-on-demand-{at}"));
                let keys = self.engine.stop(&id, cx);
                let on = stop.on.clone();
                let on_demand = Button::secondary(id, format!("Make {} on demand", stop.name))
                    .track_focus(&keys)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.want_from_a_button(on.clone(), ON_DEMAND, cx);
                    }));
                let open = stop.needer.clone().map(|(name, source)| {
                    let id = SharedString::from(format!("engine-open-{at}"));
                    let keys = self.engine.stop(&id, cx);
                    Button::secondary(id, format!("Open {name}"))
                        .track_focus(&keys)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let path = this.engine.root.join(&source);
                            this.open_source(&path, window, cx);
                        }))
                });
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .mt(px(9.0))
                    .child(on_demand)
                    .children(open)
            });
            drawn.push(
                div()
                    .mt(px(12.0))
                    .py(px(11.0))
                    .px(px(13.0))
                    .rounded(radius::CARD)
                    .border_1()
                    .border_color(colors.line2)
                    .bg(colors.card)
                    .child(title)
                    .child(words)
                    .children(ways),
            );
        }
        self.engine.notes = notes;
        let area = ScrollArea::new("engine-over", &self.engine.over, px(most)).fading(colors.bg);
        div().px(px(18.0)).child(area.children(drawn))
    }

    fn engine_list(&mut self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let lines = self.engine.lines.clone();
        let [drawn, goes] = [(); 2].map(|()| cx.weak_entity());
        let row = move |at: usize, _: &mut Window, cx: &mut App| {
            // It is what is drawn: it is there.
            let row = drawn.update(cx, |this, cx| this.engine_line(at, width, cx));
            row.ok()
                .flatten()
                .unwrap_or_else(|| div().into_any_element())
        };
        let count = lines.len();
        let key = move |at: usize| {
            let key = match lines.get(at) {
                Some(Line::Heading { name, .. }) => format!("engine-heading-{name}"),
                Some(Line::Output { id, .. }) => format!("output-{id}"),
                Some(Line::Parts { output, at, .. }) => format!("engine-parts-{output}-{at}"),
                None => String::new(),
            };
            ElementId::Name(key.into())
        };
        KeyList::new(
            "engine-list",
            "What is made for the engine",
            &self.engine.scroll,
            None,
        )
        .track_focus(&self.list.focus)
        .chosen(self.line_of_chosen())
        .on_choose(move |at, _, cx| {
            let _ = goes.update(cx, |this, cx| this.go_to_output(at, cx));
        })
        .uniform_rows(count, px(ROW), key, row)
    }

    fn engine_line(&mut self, at: usize, width: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        #[cfg(test)]
        {
            self.built += 1;
        }
        let colors = palette(cx);
        let lines = self.engine.lines.clone();
        let place = div().size_full().flex().items_center();
        match lines.get(at)? {
            Line::Heading {
                name,
                count,
                is_open,
            } => {
                let fold = is_open.map(|is_open| {
                    let id = SharedString::from("engine-same");
                    let keys = self.engine.stop(&id, cx);
                    let label = if is_open { "Hide" } else { "Show" };
                    Button::quiet(id, label)
                        .expanded(is_open)
                        .track_focus(&keys)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.engine.is_open = !this.engine.is_open;
                            this.engine.follow();
                            cx.notify();
                        }))
                });
                let heading = place
                    .id(SharedString::from(format!("engine-heading-{name}")))
                    .role(Role::Heading)
                    .aria_label(format!("{name}, {}", grouped(*count as u64)))
                    .gap(px(8.0))
                    .px(px(8.0))
                    .pt(px(10.0))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(*name)
                    .child(
                        div()
                            .mono(11.5)
                            .font_weight(FontWeight::NORMAL)
                            .text_color(colors.faint)
                            .child(grouped(*count as u64)),
                    )
                    .children(fold);
                Some(heading.test_support().into_any_element())
            }
            Line::Output {
                id,
                name,
                why,
                state,
            } => {
                let is_on = self.engine.chosen.as_ref() == Some(id);
                // As the mockup shares the width between the name and the reason.
                let shared = width - 2.0 * AROUND - STATE - 2.0 * GAP - 2.0 * 8.0;
                let reason = div()
                    .id(SharedString::from(format!("engine-why-{id}")))
                    .role(Role::Label)
                    .aria_label(why.clone())
                    .flex_none()
                    .w(px((shared / 2.1).max(0.0)))
                    .text_size(px(12.5))
                    .line_height(px(17.0))
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(colors.mute)
                    .child(why.clone())
                    .test_support();
                let is_quiet = !matches!(*state, "New" | "Changed");
                let state = div()
                    .id(SharedString::from(format!("engine-state-{id}")))
                    .role(Role::Label)
                    .aria_label(*state)
                    .flex_none()
                    .w(px(STATE))
                    .flex()
                    .justify_end()
                    .text_size(px(12.0))
                    .text_color(if is_quiet { colors.mute } else { colors.text })
                    .child(*state)
                    .test_support();
                // The kit has what is at the end of a row on the line of its name: here it is in the
                // middle of the two.
                let trailing = div()
                    .relative()
                    .top(px(11.0))
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .child(reason)
                    .child(state);
                let under = div()
                    .mono(11.5)
                    .line_height(px(16.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(colors.faint)
                    .child(SharedString::from(shown(id)));
                let to = id.clone();
                let row = TreeRow::new(SharedString::from(format!("output-{id}")), name.clone())
                    .selected(is_on)
                    .second(under)
                    .trailing(trailing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_output(to.clone(), cx);
                    }));
                Some(place.child(row).into_any_element())
            }
            Line::Parts {
                output,
                at,
                said,
                is_lost,
                fold,
            } => {
                let fold = fold.map(|Fold { is_open, more }| {
                    let id = SharedString::from(format!("engine-parts-of-{output}"));
                    let keys = self.engine.stop(&id, cx);
                    let label = match is_open {
                        true => "Hide".to_owned(),
                        false => format!("Show {} more", grouped(more as u64)),
                    };
                    let of = output.clone();
                    let fold = Button::quiet(id, label)
                        .expanded(is_open)
                        .track_focus(&keys)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let unfolded = &mut this.engine.unfolded;
                            if !unfolded.remove(&*of) {
                                unfolded.insert(of.to_string());
                            }
                            this.engine.follow();
                            cx.notify();
                        }));
                    div().flex_none().child(fold)
                });
                // What only came has the room of the mark, for all to begin at one place.
                let mark = div().flex_none().size(px(13.0));
                let mark = mark.when(*is_lost, |mark| {
                    let warning = icon(Icon::Warning).size(px(13.0));
                    mark.child(warning.text_color(colors.wait))
                });
                let words = div()
                    .id(SharedString::from(format!("engine-parts-{output}-{at}")))
                    .role(Role::Label)
                    .aria_label(said.clone())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.5))
                    .line_height(px(17.0))
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(if *is_lost { colors.text } else { colors.mute })
                    .child(said.clone())
                    .test_support();
                let line = place.gap(px(8.0)).pl(px(24.0)).pr(px(8.0));
                Some(
                    line.child(mark)
                        .child(words)
                        .children(fold)
                        .into_any_element(),
                )
            }
        }
    }

    /// The panel: the three words for the line that is chosen, and what places it.
    fn engine_side(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let side = div()
            .id("engine-side")
            .flex_none()
            .w(px(SIDE))
            .h_full()
            .flex()
            .flex_col()
            .pt(px(14.0))
            .border_l_1()
            .border_color(colors.line)
            .bg(colors.side)
            .text_size(px(12.5))
            .line_height(px(19.0))
            .text_color(colors.mute);
        let part = || div().flex_none().px(px(16.0));
        let Some(about) = self.engine.about.clone() else {
            let said = part().child("Choose a line to see why it is there.");
            return side.child(said);
        };
        let title = |title: SharedString| {
            div()
                .mt(px(18.0))
                .mb(px(6.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text)
                .child(title)
        };
        let name = part()
            .child(
                div()
                    .id("engine-chosen")
                    .role(Role::Heading)
                    .aria_label(about.name.clone())
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(about.name.clone())
                    .test_support(),
            )
            .child(
                div()
                    .mono(11.5)
                    .text_color(colors.faint)
                    .child(about.id.clone()),
            );
        let word = about.said.as_ref().map(|said| {
            let just = self.engine.said.as_ref().filter(|(on, _)| *on == said.on);
            let word = just.map_or(said.word, |(_, word)| *word);
            let is_building = self.engine.is_building();
            let heading = match &said.whole {
                None => "For the engine".into(),
                Some(whole) => format!("{whole}, for the engine").into(),
            };
            let does = DOES[word];
            let whole = said.whole.as_ref();
            let of = whole.map(|whole| format!("It is said for {whole}, whatever its settings."));
            let does = match said.limit {
                _ if is_building => "It can be changed once the export is over.".to_owned(),
                Some(Limit::NoWord) => NO_WORD.to_owned(),
                Some(Limit::NotAlways) => format!("{does} {NOT_ALWAYS}"),
                None => match of {
                    Some(of) => format!("{does} {of}"),
                    None => does.to_owned(),
                },
            };
            let does = SharedString::from(does);
            let (library, on) = (cx.weak_entity(), said.on.clone());
            let words = Segmented::new("engine-word", "For the engine", WORDS, word)
                .disabled(is_building || said.limit == Some(Limit::NoWord))
                .when(said.limit == Some(Limit::NotAlways), |words| {
                    words.unavailable(ALWAYS)
                })
                .on_choose(move |to, _, cx| {
                    // It is what is drawn: it is there.
                    let _ = library.update(cx, |this, cx| {
                        this.want_for_engine(on.clone(), to, cx);
                    });
                });
            part()
                .child(title(heading))
                .child(div().flex().child(words))
                .child(
                    div()
                        .id("engine-does")
                        .role(Role::Label)
                        .aria_label(does.clone())
                        .mt(px(7.0))
                        .child(does)
                        .test_support(),
                )
        });
        let becomes = about.in_the_engine.map(|said| {
            let said = div()
                .id("engine-becomes")
                .role(Role::Label)
                .aria_label(said)
                .child(said)
                .test_support();
            part().child(title("In the engine".into())).child(said)
        });
        let links = (!about.links.is_empty()).then(|| {
            let keys = self.engine.stop(&"engine-links".into(), cx);
            let links = self.engine_links(about.clone(), &keys, cx);
            div()
                .flex_1()
                .min_h_0()
                .mt(px(12.0))
                .px(px(8.0))
                .child(links)
        });
        side.child(name)
            .children(word)
            .children(becomes)
            .children(links)
    }

    /// What places the chosen one, and what it places: a line leads to each. There may be a thousand.
    fn engine_links(
        &self,
        about: Rc<About>,
        keys: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let count = about.links.len();
        let [library, goes] = [(); 2].map(|()| cx.weak_entity());
        let on = self.engine.link;
        let row = move |at: usize, _: &mut Window, cx: &mut App| {
            let place = div().size_full().flex().items_center();
            match about.links.get(at) {
                None => place,
                Some(Link::Heading(name)) => place
                    .px(px(8.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette(cx).text)
                    .child(*name),
                Some(Link::To { name, .. }) => {
                    let row_id = SharedString::from(format!("engine-link-{at}"));
                    let row = TreeRow::new(row_id, name.clone()).selected(on == Some(at));
                    let library = library.clone();
                    place.child(row.on_click(move |_, _, cx| {
                        // It is what is drawn: it is there.
                        let _ = library.update(cx, |this, cx| this.follow_link(at, cx));
                    }))
                }
            }
        };
        let list = KeyList::new(
            "engine-links",
            "What places it, and what it places",
            &self.engine.beside,
            None,
        );
        let list = list
            .track_focus(keys)
            .chosen(on)
            .on_choose(move |at, _, cx| {
                let _ = goes.update(cx, |this, cx| this.go_to_link(at, cx));
            })
            .uniform_rows(count, px(LINK), |at| at.into(), row);
        div()
            .size_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter"
                    && let Some(at) = this.engine.link
                {
                    cx.stop_propagation();
                    this.follow_link(at, cx);
                }
            }))
            .child(list)
    }
}

/// The line that the keys go to when they ask for `at`: the headings are passed over, on their way
/// first.
fn past_headings(
    at: usize,
    on: Option<usize>,
    count: usize,
    is_line: impl Fn(usize) -> bool,
) -> Option<usize> {
    let before = || (0..=at).rev().find(|at| is_line(*at));
    let after = || (at..count).find(|at| is_line(*at));
    match on.is_some_and(|on| at < on) {
        true => before().or_else(after),
        false => after().or_else(before),
    }
}

/// The lines while the first plan is made.
fn coming() -> impl IntoElement {
    let line =
        |id: &'static str, at: usize, width| Skeleton::new((id, at)).w(px(width)).h(px(10.0));
    let ghosts = (0..4).map(|at| {
        div()
            .h(px(ROW))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(7.0))
            .child(line("engine-ghost-name", at, 130.0))
            .child(line("engine-ghost-id", at, 90.0))
    });
    div().px(px(18.0)).pt(px(12.0)).children(ghosts)
}

#[cfg(test)]
impl ForEngine {
    /// A work that is over already.
    pub fn told(&mut self, told: Told, is_build: bool) {
        self.work = Some(Work::over(told, is_build));
    }

    /// A plan that no script made.
    pub fn given(&mut self, plan: Plan, root: PathBuf) {
        (self.is_due, self.root) = (false, root);
        self.put(plan);
    }

    pub fn is_at_work(&self) -> bool {
        self.work.is_some()
    }
}
