//! `Checks`, over the categories: the check of the whole project, in the place of the models. It says
//! how far it is and is stopped at once; what it found leads to the model, in the picture beside.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_design_system::motion::PANEL;
use gpui_design_system::{
    Button, EmptyState, Icon, KeyList, Progress, SearchField, Toast, TreeRow, Type, fade, icon,
    palette, presence, quoted_title, toast,
};
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, ClipboardItem, Context, ElementId, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Task, TestSupportExt, Window, canvas, div, px,
};
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;

use super::Library;
use super::column::{Entry, HEAD};
use crate::output::shown;
use crate::window::checks::{
    Checker, Line, Lines, Locked, Record, Said, Told, Whole, count_changed, document,
};
use crate::window::choice::At;
use crate::window::item::{Item, ROW, picture_width};
use crate::window::said::sentence;
use crate::window::view::Sought;

/// On each side of the list.
const SIDE: f32 = 8.0;
/// How far what is said of a model is from its edge: under its name.
const UNDER: f32 = 34.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Never,
    Running,
    /// What was found by then stays.
    Stopped,
    Over,
}

/// The keyboard on each button.
struct Stops {
    first: FocusHandle,
    act: FocusHandle,
    run: FocusHandle,
    limits: FocusHandle,
    copy: FocusHandle,
}

/// What was checked is kept as long as the folder is open, and nothing of it is on the disk.
pub struct Checks {
    stops: Rc<Stops>,
    state: State,
    /// The one that goes on. Dropping it stops it.
    checker: Option<Checker>,
    records: BTreeMap<PathBuf, Arc<Record>>,
    /// Those that this check went through.
    reached: HashSet<PathBuf>,
    whole: Whole,
    locked: Option<Locked>,
    /// The last ones that were said, which stay while they go away.
    was_locked: Option<Locked>,
    /// The check goes on once the project is trusted.
    waits_for_trust: bool,
    total: usize,
    /// How many models were read by this check, and not only found as they were.
    read: usize,
    /// How many checks there were: each has its line of progress.
    round: u64,
    /// Every model was checked once already.
    was_over: bool,
    is_again: bool,
    /// How many models changed since.
    changed: usize,
    _looking: Option<Task<()>>,
    lines: Rc<Lines>,
    /// The lines are of before.
    is_due: bool,
    /// The words they were found with.
    words: String,
    chosen: Option<SharedString>,
    /// Its rank in the list.
    on: Option<usize>,
    scroll: ScrollHandle,
    /// The models that were drawn in this image, whose pictures are made first.
    sight: Vec<PathBuf>,
}

impl Checks {
    pub fn new(cx: &App) -> Self {
        let stop = || cx.focus_handle().tab_stop(true);
        Self::with(Rc::new(Stops {
            first: stop(),
            act: stop(),
            run: stop(),
            limits: stop(),
            copy: stop(),
        }))
    }

    fn with(stops: Rc<Stops>) -> Self {
        Self {
            stops,
            state: State::Never,
            checker: None,
            records: BTreeMap::new(),
            reached: HashSet::new(),
            whole: Whole::default(),
            locked: None,
            was_locked: None,
            waits_for_trust: false,
            total: 0,
            read: 0,
            round: 0,
            was_over: false,
            is_again: false,
            changed: 0,
            _looking: None,
            lines: Rc::default(),
            is_due: false,
            words: String::new(),
            chosen: None,
            on: None,
            scroll: ScrollHandle::new(),
            sight: Vec::new(),
        }
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        *self = Self::with(self.stops.clone());
    }

    /// How many models there is something to say of. None before the first check.
    pub fn count(&self) -> Option<usize> {
        let records = self.records.values();
        let count = records.filter(|record| record.worst.is_some()).count();
        (self.state != State::Never).then_some(count)
    }

    fn known(&self) -> HashMap<PathBuf, Arc<Record>> {
        let records = self.records.iter();
        records
            .map(|(path, record)| (path.clone(), record.clone()))
            .collect()
    }

    fn hear(&mut self, told: Told) {
        self.is_due = true;
        match told {
            Told::Begun {
                whole,
                locked,
                total,
            } => {
                if locked.is_some() {
                    self.records.retain(|path, _| !is_script(path));
                    self.was_locked.clone_from(&locked);
                }
                (self.whole, self.locked, self.total) = (whole, locked, total);
            }
            Told::Model(record, is_read) => {
                self.read += usize::from(is_read);
                self.reached.insert(record.path.clone());
                self.records.insert(record.path.clone(), record);
            }
            Told::Locked(path, name, project) => {
                self.records.remove(&path);
                self.reached.insert(path);
                let locked = self.locked.get_or_insert_with(|| Locked {
                    scripts: Vec::new(),
                    project,
                });
                locked.scripts.push(name);
                self.was_locked.clone_from(&self.locked);
            }
            Told::Over => {
                let reached = &self.reached;
                self.records.retain(|path, _| reached.contains(path));
                self.state = State::Over;
                self.was_over = true;
                self.checker = None;
            }
            // Whoever hears it says why.
            Told::Failed(_) => self.stop(),
        }
    }

    fn stop(&mut self) {
        self.state = State::Stopped;
        self.checker = None;
    }

    /// What is said of the check, and what more.
    fn said(&self) -> (String, String) {
        let count = |count: usize| grouped(count as u64);
        let models = |many: usize| match many {
            1 => "1 model".to_owned(),
            many => format!("{} models", count(many)),
        };
        let found = self.count().unwrap_or_default();
        let known = format!("{} with something to know", count(found));
        let done = count(self.reached.len());
        match self.state {
            State::Never => (String::new(), String::new()),
            State::Running if self.total == 0 => ("Looking for the models".to_owned(), known),
            State::Running => (format!("{done} of {}", models(self.total)), known),
            State::Stopped => {
                let title = format!("Stopped at {done} of {}", count(self.total));
                (title, format!("{known} so far"))
            }
            State::Over => {
                let title = match found {
                    0 => models(self.total),
                    found => format!("{} of {}", count(found), models(self.total)),
                };
                let more = match (self.changed, self.read) {
                    (0, _) if !self.is_again => "Each of them was read".to_owned(),
                    (0, 0) => "Nothing changed".to_owned(),
                    (0, read) => format!("{} read again", count(read)),
                    (changed, _) => format!("{} changed since the check", count(changed)),
                };
                (title, more)
            }
        }
    }
}

impl Library {
    /// Whether the list of the checks is in the place of the models.
    pub(super) fn is_checking(&self) -> bool {
        self.column_entry() == Entry::Checks
    }

    /// Checks the project, away from the window. What did not change since it was checked is not read.
    fn check(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.folder().map(|folder| folder.root().to_owned()) else {
            return;
        };
        let (scripts, wake) = (self.loader.scripts().clone(), self.again.wake.clone());
        let checks = &mut self.checks;
        let known = checks.known();
        // The one before ends first.
        checks.checker = None;
        checks.checker = Some(Checker::new(root, scripts, known, wake));
        checks.state = State::Running;
        checks.is_again = checks.was_over;
        checks.round += 1;
        checks.reached.clear();
        (checks.total, checks.read, checks.changed) = (0, 0, 0);
        checks._looking = None;
        // It may not even have begun.
        self.hear_checks(cx);
        cx.notify();
    }

    fn stop_check(&mut self, cx: &mut Context<Self>) {
        self.checks.stop();
        cx.notify();
    }

    /// What the check says since the last time.
    pub(super) fn hear_checks(&mut self, cx: &mut Context<Self>) {
        let checker = self.checks.checker.as_ref();
        let all = checker.map(Checker::take).unwrap_or_default();
        for told in all {
            if let Told::Failed(why) = &told {
                let toast = Toast::failure("The project is not checked").detail(sentence(why));
                self.toasts.update(cx, |toasts, cx| toasts.push(toast, cx));
            }
            self.checks.hear(told);
            cx.notify();
        }
        if self.checks.state == State::Over && self.checks._looking.is_none() {
            // Some may have changed after they were read.
            self.count_changed(cx);
        }
    }

    /// Somebody said whether the scripts of the project may run. The check only goes on when it was
    /// asked from its list.
    pub(super) fn trust_answered(&mut self, is_trusted: bool, cx: &mut Context<Self>) {
        if mem::take(&mut self.checks.waits_for_trust) && is_trusted {
            self.check(cx);
        }
    }

    /// Counts the models that another check would read again, while its list is looked at.
    pub(super) fn count_changed(&mut self, cx: &mut Context<Self>) {
        if !self.is_checking() || self.checks.state != State::Over {
            return;
        }
        let Some(root) = self.folder().map(|folder| folder.root().to_owned()) else {
            return;
        };
        let (scripts, known) = (self.loader.scripts().clone(), self.checks.known());
        let count = cx.background_spawn(async move { count_changed(&root, scripts, &known) });
        self.checks._looking = Some(cx.spawn(async move |library, cx| {
            let count = count.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                // A folder that is not there has its own words.
                library.checks.changed = count.unwrap_or_default();
                cx.notify();
            });
        }));
    }

    fn copy_checks(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.folder().map(|folder| folder.root().to_owned()) else {
            return;
        };
        let checks = &self.checks;
        let records: Vec<Arc<Record>> = checks.records.values().cloned().collect();
        let (whole, locked) = (checks.whole.clone(), checks.locked.clone());
        let is_over = checks.state == State::Over;
        let text = cx.background_spawn(async move {
            document(&records, &whole, locked.as_ref(), &root, is_over)
        });
        cx.spawn(async move |library, cx| {
            let text = text.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let toast = match text {
                    Ok(text) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        Toast::success("Copied").detail(match is_over {
                            true => "As ka validate --json writes it",
                            false => "The check is not over: only what it found so far",
                        })
                    }
                    Err(error) => Toast::failure("Not copied").detail(error.to_string()),
                };
                library
                    .toasts
                    .update(cx, |toasts, cx| toasts.push(toast, cx));
            });
        })
        .detach();
    }

    /// The keys, or a click, are on a line. Over a heading, they go to the next line on their way.
    pub(super) fn go_to_check(&mut self, at: usize, cx: &mut Context<Self>) {
        // The list is on its way out.
        if !self.tabs.is_library() {
            return;
        }
        let lines = self.checks.lines.clone();
        let is_back = self.checks.on.is_some_and(|on| at < on);
        let at = match lines.get(at) {
            Some(Line::Heading(_)) if is_back => at.checked_sub(1).unwrap_or(at + 1),
            Some(Line::Heading(_)) => at + 1,
            _ => at,
        };
        let Some(line) = lines.get(at) else { return };
        self.checks.chosen = Some(lines.key(line));
        self.checks.on = Some(at);
        cx.notify();
        let (record, said) = match line {
            Line::Heading(_) | Line::Note(_) => return,
            Line::Model(model) => (lines.model(model), None),
            Line::Said(model, one) => (lines.model(model), lines.model(model).said.get(one)),
        };
        self.is_used = true;
        let chosen = self.rows.chosen();
        let is_there = chosen.is_some_and(|it| it.path == record.path && it.variant.is_none());
        if !is_there || self.rows.count_chosen() > 1 {
            // It may have left the folder since.
            if !self.rows.choose_path(&record.path) {
                return;
            }
            self.show_chosen(cx);
        }
        let (Some(said), Some(file)) = (said, self.file_of(&record.path)) else {
            return;
        };
        let sought = match &said.line {
            Some((script, line)) => Sought::Line {
                of: record.path.clone(),
                script: script.clone(),
                line: *line as usize,
            },
            None => Sought::Finding(file, said.key.clone()),
        };
        self.view.update(cx, |view, cx| view.seek(sought, cx));
    }

    /// From the search: opens the model of the chosen line in its tab, or else the first one.
    pub(super) fn open_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.checks.lines.len() > 0 {
            self.go_to_check(self.checks.on.unwrap_or_default(), cx);
            self.open_chosen(window, cx);
        }
    }

    /// Finds the lines again when something was found, or something else is looked for.
    fn settle_checks(&mut self) {
        let words = self.rows.text();
        let checks = &mut self.checks;
        if !checks.is_due && checks.words == words {
            return;
        }
        checks.is_due = false;
        words.clone_into(&mut checks.words);
        let records = checks.records.values();
        let lines = Lines::of(records, &checks.whole, self.rows.query());
        checks.on = (checks.chosen.as_ref()).and_then(|chosen| lines.position(chosen));
        checks.lines = Rc::new(lines);
    }

    /// The search, how far the check is, what it found, and what copies it.
    pub(super) fn checks_pane(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.settle_checks();
        let colors = palette(cx);
        let label = "Search the findings";
        let field = SearchField::new("search", &self.finding.input, label);
        let field = field.placeholder(label).moves(&self.list.keys);
        let search = div().flex_none().flex().items_center().h(px(HEAD));
        let search = search.px(px(SIDE)).child(div().flex_1().child(field));
        let is_never = self.checks.state == State::Never;
        let head = self.check_head(window, cx);
        let is_locked = self.checks.locked.is_some() && !is_never;
        let locked = self.not_run(cx);
        let list = self.checks_list(cx);
        let nothing = self.nothing_checked(cx);
        let copy = Button::quiet("checks-copy", "Copy as JSON")
            .leading(Icon::Copy)
            .track_focus(&self.checks.stops.copy)
            .disabled(is_never)
            .on_click(cx.listener(|this, _, _, cx| this.copy_checks(cx)));
        let limits = Button::quiet("checks-limits", "Limits…")
            .leading(Icon::Lucide("ruler"))
            .track_focus(&self.checks.stops.limits)
            .on_click(cx.listener(|this, _, window, cx| this.open_limits(None, window, cx)));
        let foot = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .h(px(HEAD))
            .px(px(SIDE))
            .bg(colors.rail)
            .border_t_1()
            .border_color(colors.line)
            .child(limits)
            .child(copy);
        div()
            .id("checks")
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors.side)
            .child(search)
            .child(presence("checks-head", !is_never, head))
            .child(presence("checks-locked", is_locked, locked))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(nothing),
            )
            .child(foot)
            .into_any_element()
    }

    fn check_head(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let checks = &self.checks;
        let (title, more) = checks.said();
        let act = "checks-act";
        let button = match checks.state {
            State::Running => Button::secondary(act, "Stop")
                .on_click(cx.listener(|this, _, _, cx| this.stop_check(cx))),
            state => {
                let button = match (state, checks.changed) {
                    (State::Stopped, _) => Button::primary(act, "Go on"),
                    (_, 0) => Button::secondary(act, "Check again"),
                    _ => Button::primary(act, "Check again"),
                };
                button.on_click(cx.listener(|this, _, _, cx| this.check(cx)))
            }
        };
        let button = button.track_focus(&checks.stops.act);
        let is_running = checks.state == State::Running;
        let running = fade("checks-running", is_running, PANEL, window, cx);
        let share = checks.reached.len() as f32 / checks.total.max(1) as f32;
        let progress = Progress::new(("checks-progress", checks.round), share);
        // The bar of the kit is higher than a line at the foot of a head.
        let progress = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(2.0))
            .overflow_hidden()
            .opacity(running)
            .child(progress.label("Checking the project"));
        let said = div()
            .id("checks-said")
            .role(Role::Status)
            .aria_label(format!("{title}. {more}"))
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(15.0))
                    .text_color(colors.mute)
                    .child(more),
            )
            .test_support();
        div()
            .relative()
            // What is done with what was found is often followed by another look, while it is said.
            .child(toast::uncovered("checks-uncovered"))
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_h(px(52.0))
            .py(px(8.0))
            .pl(px(16.0))
            .pr(px(10.0))
            .border_b_1()
            .border_color(colors.line)
            .ui_text()
            .child(said)
            .child(div().flex_none().child(button))
            .child(progress)
    }

    /// The scripts that nobody allowed: nothing is wrong with them, and one button lets them run.
    fn not_run(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let line = self.checks.was_locked.as_ref().map(|locked| {
            let title = match locked.scripts.len() {
                1 => "1 script not run".to_owned(),
                many => format!("{} scripts not run", grouped(many as u64)),
            };
            let can_be = locked.project.can_be_trusted();
            let why = locked.project.why.as_deref().filter(|_| !can_be);
            let why = why.map_or(
                "A script runs only once somebody says so".to_owned(),
                sentence,
            );
            let project = locked.project.clone();
            // The project may be above the folder that is opened.
            let tip = format!(
                "Run the scripts of {}",
                shown(&project.root.to_string_lossy())
            );
            let run = Button::secondary("checks-run-scripts", "Run them").tooltip(tip);
            let run = run.track_focus(&self.checks.stops.run);
            let run = run.on_click(cx.listener(move |this, _, _, cx| {
                this.checks.waits_for_trust = true;
                this.trust(&project, cx);
            }));
            let said = div()
                .id("checks-not-run")
                .role(Role::Status)
                .aria_label(format!("{title}. {why}"))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(15.0))
                        .text_color(colors.mute)
                        .child(why),
                )
                .test_support();
            let glyph = icon(Icon::Lucide("code")).flex_none().size(px(14.0));
            div()
                .child(toast::uncovered("checks-run-uncovered"))
                .flex()
                .items_center()
                .gap(px(9.0))
                .py(px(9.0))
                .pl(px(16.0))
                .pr(px(10.0))
                .border_b_1()
                .border_color(colors.line)
                .ui_text()
                .child(glyph.text_color(colors.faint))
                .child(said)
                .children(can_be.then(|| div().flex_none().child(run)))
        });
        div().children(line)
    }

    fn checks_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let lines = self.checks.lines.clone();
        let [drawn, goes, sighted] = [(); 3].map(|()| cx.weak_entity());
        let row = move |at: usize, window: &mut Window, cx: &mut App| {
            // It is what is drawn: it is there.
            let row = drawn.update(cx, |this, cx| this.check_line(at, window, cx));
            row.ok()
                .flatten()
                .unwrap_or_else(|| div().into_any_element())
        };
        let count = lines.len();
        let key = move |at: usize| {
            let key = lines.get(at).map(|line| lines.key(line));
            ElementId::Name(key.unwrap_or_default())
        };
        let list = KeyList::new("checks-list", "What was found", &self.checks.scroll, None)
            // The keyboard is where it is among the models.
            .track_focus(&self.list.focus)
            .moved_by(&self.list.keys)
            .chosen(self.checks.on)
            .on_choose(move |at, _, cx| {
                let _ = goes.update(cx, |this, cx| this.go_to_check(at, cx));
            })
            .uniform_rows(count, px(ROW), key, row);
        // After the list, which has then drawn its lines.
        let sighted = canvas(
            move |_, window, cx| {
                let _ = sighted.update(cx, |this, _| this.checks_sighted(window));
            },
            |_, (), _, _| {},
        );
        div()
            .size_full()
            .px(px(SIDE))
            .child(list)
            .child(sighted.absolute().size_0())
    }

    /// The small pictures of the models in sight are the first ones made.
    fn checks_sighted(&mut self, window: &mut Window) {
        let paths = mem::take(&mut self.checks.sight);
        self.varying.shots.in_sight(Vec::new(), false);
        if let Some(pictures) = &mut self.pictures {
            pictures.in_sight(paths);
            if pictures.end(window) {
                window.request_animation_frame();
            }
        }
    }

    fn check_line(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        #[cfg(test)]
        {
            self.built += 1;
        }
        let colors = palette(cx);
        let lines = self.checks.lines.clone();
        let line = lines.get(at)?;
        let id = lines.key(line);
        let on_click = cx.listener(move |this, event: &ClickEvent, window, cx| {
            this.go_to_check(at, cx);
            // A line about the project leads to no model.
            if event.click_count() == 2 && !matches!(line, Line::Heading(_) | Line::Note(_)) {
                this.open_chosen(window, cx);
            }
        });
        let is_on = self.checks.on == Some(at);
        let said = |id: SharedString, said: &Said| {
            let ink = if said.is_error {
                colors.fail
            } else {
                colors.wait
            };
            let sign = div().flex_none().size(px(6.0)).rounded_full().bg(ink);
            let more = div()
                .text_size(px(11.5))
                .line_height(px(16.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(colors.mute)
                .child(said.more.clone());
            TreeRow::new(id, said.title.clone())
                .selected(is_on)
                .leading(sign)
                .second(more)
        };
        let place = div().size_full().flex().items_center();
        Some(match line {
            Line::Heading(at) => {
                let (name, count) = lines.heading(at);
                let count = grouped(*count as u64);
                place
                    .id(id)
                    .role(Role::Heading)
                    .aria_label(format!("{name}, {count}"))
                    .gap(px(8.0))
                    .px(px(10.0))
                    .pt(px(8.0))
                    .ui_text()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(name.clone())
                    .child(div().mono(11.0).text_color(colors.mute).child(count))
                    .into_any_element()
            }
            Line::Note(at) => {
                let row = said(id, lines.note(at)).on_click(on_click);
                place.child(row).into_any_element()
            }
            Line::Said(model, one) => {
                let row = said(id, lines.model(model).said.get(one)?).on_click(on_click);
                let under = div().flex_1().min_w_0().pl(px(UNDER)).child(row);
                place.child(under).into_any_element()
            }
            Line::Model(model) => {
                let path = &lines.model(model).path;
                self.check_model(path, is_on, on_click, window, cx)?
            }
        })
    }

    /// The model over what is said of it, as it is in the list of the models. None when it is not there
    /// any more.
    fn check_model(
        &mut self,
        path: &Path,
        is_on: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row = self.rows.find(path)?;
        self.checks.sight.push(path.to_owned());
        let now = cx.background_executor().now();
        let width = picture_width(None) * window.scale_factor();
        let pictures = self.pictures.as_mut();
        let shelf = &self.filing.shelf;
        let category = shelf.of().get(row.number).copied().flatten();
        let model = At::top(row.number);
        let item = Item {
            id: row.id(),
            row,
            branch: None,
            within: None,
            category: category.map(|at| shown(&shelf.list()[at].name).into()),
            query: self.rows.query(),
            mark: self.rows.mark(&row.place),
            picture: pictures.map(|pictures| pictures.look(path, width, now)),
            is_tried: self.kept.unkept(path).is_some(),
            is_chosen: is_on,
            is_current: is_on,
            placed: None,
            naming: None,
            on_count: Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.list_variants_of(model, cx);
            })),
            on_fold: Box::new(|_, _, _| {}),
        };
        Some(item.draw(None, on_click, window, cx))
    }

    /// What is there when there is nothing to list.
    fn nothing_checked(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let checks = &self.checks;
        if checks.lines.len() > 0 {
            return None;
        }
        let state = |glyph, title: SharedString| EmptyState::new("checks-none", glyph, title);
        let page = match checks.state {
            State::Never => {
                let many = match self.rows.total() {
                    1 => "The model of this folder is read beside your work.".to_owned(),
                    many => format!(
                        "The {} models are read beside your work.",
                        grouped(many as u64)
                    ),
                };
                let check = Button::primary("check-project", "Check the project")
                    .track_focus(&checks.stops.first)
                    .on_click(cx.listener(|this, _, _, cx| {
                        // The button goes away: the keys would go with it.
                        this.takes_focus = true;
                        this.check(cx);
                    }));
                state(Icon::Lucide("list-checks"), "Not checked yet".into())
                    .line(many)
                    .line("What is wrong is listed here, the worst first.")
                    .action(check)
            }
            _ if self.rows.query().is_some() => {
                let words = quoted_title(self.rows.text());
                let title = format!("“{words}” is not in the checks");
                state(Icon::Search, title.into())
            }
            State::Over => {
                let what = match checks.total {
                    0 => "No model was checked.".to_owned(),
                    1 => "Nothing is wrong with the model.".to_owned(),
                    many => format!("Nothing is wrong with the {} models.", grouped(many as u64)),
                };
                state(Icon::Check, "Nothing to know".into()).line(what)
            }
            State::Running | State::Stopped => return None,
        };
        Some(div().absolute().inset_0().child(page).into_any_element())
    }
}
