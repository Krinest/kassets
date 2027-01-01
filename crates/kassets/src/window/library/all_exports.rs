//! `Exports`, under `Checks`: the exports of the whole project as `ka export --all --check` finds them, in
//! the place of the models. `Export the 3` makes those that are late as `ka export --all` does, with
//! `Stop` and `Undo` as the list of a script has. A line shows its model in the picture beside.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use gpui_design_system::motion::PANEL;
use gpui_design_system::{
    Button, Icon, KeyList, Progress, TreeRow, Type, fade, icon, palette, presence,
};
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::exports::Numbers;
use kassets_core::solids::grouped;

use super::Library;
use super::column::Entry;
use crate::output::shown;
use crate::window::exporting::{self, All, Order, Row, State};
use crate::window::item::ROW;
use crate::window::said::sentence;

/// On each side of the list.
const SIDE: f32 = 8.0;

const LATE: &str = "Out of date";
const LOOK: &str = "To look at";
const CURRENT: &str = "Up to date";

/// The keyboard on each button that is always there.
struct Stops {
    act: FocusHandle,
    run: FocusHandle,
    fold: FocusHandle,
}

/// What was read of the records is kept as long as the folder is open.
pub struct AllExports {
    stops: Rc<Stops>,
    pub(super) known: All,
    /// Of the files that were read, so that one that did not change is not read again. Away while they
    /// are read.
    numbers: Numbers,
    /// `known` was read once at least.
    is_counted: bool,
    is_counting: bool,
    /// They have to be read once more.
    is_due: bool,
    /// Goes up with each folder that is opened.
    round: u64,
    /// Those that are up to date are listed.
    is_unfolded: bool,
    /// The key of the chosen line.
    pub(super) chosen: Option<SharedString>,
    /// The key that moved the line is held: the picture waits for it to be let go.
    is_held: bool,
    /// The script whose picture waits for the key to be let go.
    waiting: Option<PathBuf>,
    scroll: ScrollHandle,
    /// The buttons that take a record away, by record.
    away: HashMap<String, FocusHandle>,
}

/// A line of the list.
#[derive(Clone, Copy)]
enum Line {
    Heading(&'static str, usize),
    /// By its rank among the rows that were read.
    Row(usize),
}

impl AllExports {
    pub fn new(cx: &App) -> Self {
        let stop = || cx.focus_handle().tab_stop(true);
        Self::with(Rc::new(Stops {
            act: stop(),
            run: stop(),
            fold: stop(),
        }))
    }

    fn with(stops: Rc<Stops>) -> Self {
        Self {
            stops,
            known: All::default(),
            numbers: Numbers::default(),
            is_counted: false,
            is_counting: false,
            is_due: false,
            round: 0,
            is_unfolded: false,
            chosen: None,
            is_held: false,
            waiting: None,
            scroll: ScrollHandle::new(),
            away: HashMap::new(),
        }
    }

    /// Another folder is opened.
    pub fn leave(&mut self) {
        let round = self.round + 1;
        *self = Self::with(self.stops.clone());
        self.round = round;
    }

    /// Whether the project has a record: the column has the entry then.
    pub fn has_records(&self) -> bool {
        self.known.has_records
    }

    /// How many a click makes again. None as long as the records were not read.
    pub fn count(&self) -> Option<usize> {
        self.is_counted.then(|| self.known.late().count())
    }

    /// Late first, in the order they are made, then those to look at, then those up to date, folded.
    fn lines(&self) -> Vec<Line> {
        let rows = self.known.rows.iter().enumerate();
        let of = |is_it: &dyn Fn(&State) -> bool| -> Vec<usize> {
            let rows = rows.clone().filter(|(_, row)| is_it(&row.state));
            rows.map(|(at, _)| at).collect()
        };
        let late = of(&|state| *state == State::Late);
        let look = of(&|state| matches!(state, State::Untold(_)));
        let current = of(&|state| *state == State::Current);
        let mut lines = Vec::new();
        for (name, rows, is_listed) in [
            (LATE, late, true),
            (LOOK, look, true),
            (CURRENT, current, self.is_unfolded),
        ] {
            if rows.is_empty() {
                continue;
            }
            lines.push(Line::Heading(name, rows.len()));
            if is_listed {
                lines.extend(rows.into_iter().map(Line::Row));
            }
        }
        lines
    }

    fn key(&self, line: Line) -> SharedString {
        match line {
            Line::Heading(name, _) => format!("exports-heading-{name}").into(),
            Line::Row(at) => format!("exports-line-{}", self.known.rows[at].export.record).into(),
        }
    }
}

/// The last part of a path from the root of the project.
fn name_of(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

impl Library {
    /// Whether the list of the exports of the project is in the place of the models.
    pub(super) fn is_exporting_all(&self) -> bool {
        self.column_entry() == Entry::Exports
    }

    /// Reads the records of the project again, away from the window. No script is run. Not while
    /// exports are written, each of which the watch tells: what they wrote is counted, and all is read
    /// once they end.
    pub(super) fn count_all_exports(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.exporting.work.is_some() {
            return;
        }
        let all = &mut self.all_exports;
        if all.is_counting {
            all.is_due = true;
            return;
        }
        all.is_counting = true;
        let (scripts, round) = (self.loader.scripts().clone(), all.round);
        let mut numbers = std::mem::take(&mut all.numbers);
        cx.spawn(async move |library, cx| {
            let known = cx.background_spawn(async move {
                let known = All::read(&folder, &scripts, &mut numbers);
                (known, numbers)
            });
            let (known, numbers) = known.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let all = &mut library.all_exports;
                if all.round != round {
                    return;
                }
                all.numbers = numbers;
                all.is_counting = false;
                if std::mem::take(&mut all.is_due) {
                    return library.count_all_exports(cx);
                }
                all.known = known;
                all.is_counted = true;
                let orphans = &all.known.orphans;
                all.away.retain(|record, _| orphans.contains(record));
                cx.notify();
            });
        })
        .detach();
    }

    /// Makes again all those that are late, as `ka export --all` does: one at a time, in its order.
    pub(super) fn export_all(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let known = &self.all_exports.known;
        if known.locked.is_some() {
            return;
        }
        let orders = known.late().map(|row| Order::Again {
            folder: folder.clone(),
            script: known.root.join(&row.export.script),
            row: Box::new(row.clone()),
        });
        let orders: Vec<Order> = orders.collect();
        // The button goes away with what it did: the keys stay on the one that takes its place.
        self.work(orders, None, cx);
    }

    /// The keys, or a click, are on a line. Over a heading, they go to the next line on their way.
    fn go_to_export(&mut self, at: usize, cx: &mut Context<Self>) {
        // The list is on its way out.
        if !self.tabs.is_library() {
            return;
        }
        let all = &self.all_exports;
        let lines = all.lines();
        let on =
            (all.chosen.as_ref()).and_then(|key| lines.iter().position(|it| all.key(*it) == *key));
        // `End` gives the last line, which is the heading of those up to date when they are folded.
        let is_back = on.is_some_and(|on| at < on) || at + 1 == lines.len();
        let at = match lines.get(at) {
            Some(Line::Heading(..)) if is_back => at.checked_sub(1).unwrap_or(at + 1),
            Some(Line::Heading(..)) => at + 1,
            _ => at,
        };
        let Some(line) = lines.get(at).copied() else {
            return;
        };
        self.all_exports.chosen = Some(self.all_exports.key(line));
        self.all_exports.waiting = None;
        cx.notify();
        let Line::Row(row) = line else {
            return;
        };
        let known = &self.all_exports.known;
        let script = known.root.join(&known.rows[row].export.script);
        self.is_used = true;
        // Each line of a held key would ask for a picture that the next one takes away.
        if self.all_exports.is_held {
            self.all_exports.waiting = Some(script);
            return;
        }
        self.show_export(&script, cx);
    }

    /// The key that moved the line is let go: the picture of the line it stopped on comes.
    pub(super) fn show_held_export(&mut self, cx: &mut Context<Self>) {
        self.all_exports.is_held = false;
        if let Some(script) = self.all_exports.waiting.take() {
            self.show_export(&script, cx);
        }
    }

    fn show_export(&mut self, script: &Path, cx: &mut Context<Self>) {
        let chosen = self.rows.chosen();
        let is_there = chosen.is_some_and(|it| it.path == *script && it.variant.is_none());
        // A script that is gone has no model to show.
        if (!is_there || self.rows.count_chosen() > 1) && self.rows.choose_path(script) {
            self.show_chosen(cx);
        }
    }

    /// How many, the one button, how far it is, and what keeps it from being pressed; then the lines.
    pub(super) fn all_exports_pane(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = palette(cx);
        let head = self.all_exports_head(window, cx);
        let locked = self.all_exports_locked(cx);
        let list = self.all_exports_list(cx);
        div()
            .id("exports")
            .flex_none()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .bg(colors.side)
            .child(head)
            .child(locked)
            .child(div().relative().flex_1().min_h_0().child(list))
            .into_any_element()
    }

    fn all_exports_head(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let all = &self.all_exports;
        let known = &all.known;
        let count = |state: &dyn Fn(&State) -> bool| {
            known.rows.iter().filter(|it| state(&it.state)).count()
        };
        let late = count(&|state| *state == State::Late);
        let look = count(&|state| matches!(state, State::Untold(_)));
        let current = known.rows.len() - late - look;
        let count = |count: usize| grouped(count as u64);
        let title = match (late, look, known.rows.len()) {
            _ if !all.is_counted => "Reading the records".to_owned(),
            (0, 0, 1) => "The export is up to date.".to_owned(),
            (0, 0, total) => format!("The {} exports are up to date.", count(total)),
            _ => {
                let said = [
                    (late, format!("{} out of date", count(late))),
                    (look, format!("{} to look at", count(look))),
                    (current, format!("{} up to date", count(current))),
                ];
                let said = said.into_iter().filter(|(many, _)| *many > 0);
                let said: Vec<String> = said.map(|(_, words)| words).collect();
                said.join(" · ")
            }
        };
        let work = self.exporting.work.as_ref();
        let act = "exports-act";
        let button = match work {
            Some(work) => {
                let is_stopped = work.is_stopped.load(Ordering::Relaxed);
                let stop = Button::secondary(act, "Stop").disabled(is_stopped);
                Some(stop.on_click(cx.listener(|this, _, _, cx| this.stop_exports(cx))))
            }
            None if late > 0 && known.locked.is_none() => {
                let words = match late {
                    1 => "Export it".to_owned(),
                    late => format!("Export the {}", count(late)),
                };
                let go = Button::primary(act, words)
                    .tooltip("Writes again those that are out of date, as ka export --all does");
                Some(go.on_click(cx.listener(|this, _, _, cx| this.export_all(cx))))
            }
            None => None,
        };
        let button = button.map(|button| button.track_focus(&all.stops.act));
        let progress = work.map(|work| {
            let is_stopped = work.is_stopped.load(Ordering::Relaxed);
            let name = work.now.as_ref().and_then(|record| {
                let row = known.rows.iter().find(|row| row.export.record == *record)?;
                Some(shown(name_of(&row.file)))
            });
            let mut said = match is_stopped {
                true => "Stopping".to_owned(),
                false => format!(
                    "Exporting {} of {}",
                    count(work.done + 1),
                    count(work.total)
                ),
            };
            if let Some(name) = name.filter(|_| !is_stopped) {
                said.push_str(&format!(" · {name}"));
            }
            let share = (work.done as f32 + 0.5) / work.total.max(1) as f32;
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(px(8.0))
                .child(
                    div()
                        .id("exports-progress")
                        .role(Role::Status)
                        .aria_label(said.clone())
                        .text_size(px(11.5))
                        .text_color(colors.mute)
                        .child(said)
                        .test_support(),
                )
                .child(Progress::new("exports-bar", share).label("Exporting"))
        });
        let is_working = work.is_some();
        let working = fade("exports-working", is_working, PANEL, window, cx);
        let said = div()
            .id("exports-said")
            .role(Role::Status)
            .aria_label(title.clone())
            .flex_1()
            .min_w_0()
            .text_size(px(13.0))
            .line_height(px(18.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child(title)
            .test_support();
        let note = "The files exported from scripts, each where it was written. The folder that an \
                    engine reads is in For the engine.";
        let trouble = known.trouble.clone().map(|why| {
            div()
                .id("exports-trouble")
                .role(Role::Label)
                .aria_label(why.clone())
                .text_size(px(11.5))
                .line_height(px(15.0))
                .text_color(colors.wait)
                .child(why)
                .test_support()
        });
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .py(px(10.0))
            .pl(px(16.0))
            .pr(px(10.0))
            .border_b_1()
            .border_color(colors.line)
            .ui_text()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_h(px(30.0))
                    .child(said)
                    .children(button.map(|button| div().flex_none().child(button))),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(15.0))
                    .text_color(colors.faint)
                    .child(note),
            )
            .children(trouble)
            .child(div().opacity(working).children(progress))
    }

    /// The scripts of the project are not trusted: what is late is counted all the same, and one button
    /// lets them run, as in `Checks`.
    fn all_exports_locked(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let all = &self.all_exports;
        let late = all.known.late().count();
        let locked = all.known.locked.clone().filter(|_| late > 0);
        let is_locked = locked.is_some();
        let line = locked.map(|project| {
            let can_be = project.can_be_trusted();
            let why = project.why.as_deref().filter(|_| !can_be);
            let title = why.map_or("A script runs only once somebody says so".to_owned(), sentence);
            let name = project.root.file_name().unwrap_or_default().to_string_lossy();
            let more = match late {
                1 => format!(
                    "It is counted without running anything. To make it again, the scripts of {} run.",
                    shown(&name)
                ),
                late => format!(
                    "The {} are counted without running anything. To make them again, the scripts \
                     of {} run.",
                    grouped(late as u64),
                    shown(&name)
                ),
            };
            // The project may be above the folder that is opened.
            let tip = format!(
                "Run the scripts of {}",
                shown(&project.root.to_string_lossy())
            );
            let run = Button::primary("exports-run-scripts", "Run them")
                .tooltip(tip)
                .track_focus(&all.stops.run)
                .on_click(cx.listener(move |this, _, _, cx| this.trust(&project, cx)));
            let said = div()
                .id("exports-not-run")
                .role(Role::Status)
                .aria_label(format!("{title}. {more}"))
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
                        .child(more),
                )
                .test_support();
            let glyph = icon(Icon::Lucide("lock")).flex_none().size(px(14.0));
            div()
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
        presence("exports-locked", is_locked, div().children(line))
    }

    fn all_exports_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let all = &mut self.all_exports;
        let lines = all.lines();
        // A button for each record that may be taken away, which the Tab key reaches.
        for record in &all.known.orphans {
            if !all.away.contains_key(record) {
                let focus = cx.focus_handle().tab_stop(true);
                all.away.insert(record.clone(), focus);
            }
        }
        let keys: Vec<SharedString> = lines.iter().map(|line| all.key(*line)).collect();
        let on = (all.chosen.as_ref()).and_then(|chosen| keys.iter().position(|key| key == chosen));
        // A reason is read whole, on as many lines as it takes: the rows are not all as high, and
        // only those that are not folded are built.
        let rows = lines.iter().enumerate();
        let rows: Vec<AnyElement> = rows
            .map(|(at, line)| self.export_line(at, *line, cx))
            .collect();
        let [goes, opens] = [(); 2].map(|()| cx.weak_entity());
        let list = KeyList::new(
            "exports-list",
            "The exports of the project",
            &self.all_exports.scroll,
            None,
        )
        // The keyboard is where it is among the models.
        .track_focus(&self.list.focus)
        .moved_by(&self.list.keys)
        .chosen(on)
        .on_choose(move |at, _, cx| {
            let _ = goes.update(cx, |this, cx| this.go_to_export(at, cx));
        })
        .on_open(move |at, window, cx| {
            let _ = opens.update(cx, |this, cx| {
                this.go_to_export(at, cx);
                this.open_chosen(window, cx);
            });
        })
        .children(rows);
        div()
            .size_full()
            .px(px(SIDE))
            // Before the list, which acts on the key: whether it is held is known when it moves the line.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, _| {
                this.all_exports.is_held = event.is_held;
            }))
            // A key let go while another window had the keyboard was not heard: a click does not wait for it.
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.show_held_export(cx)))
            .child(list)
    }

    fn export_line(&mut self, at: usize, line: Line, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        let all = &self.all_exports;
        let id = all.key(line);
        let is_on = all.chosen.as_ref() == Some(&id);
        let row = match line {
            Line::Heading(name, count) => {
                let count = grouped(count as u64);
                let fold = (name == CURRENT).then(|| {
                    let words = match all.is_unfolded {
                        true => "Hide",
                        false => "Show",
                    };
                    Button::quiet("exports-fold", words)
                        .track_focus(&all.stops.fold)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.all_exports.is_unfolded = !this.all_exports.is_unfolded;
                            cx.notify();
                        }))
                });
                return div()
                    .id(id)
                    .role(Role::Heading)
                    .aria_label(format!("{name}, {count}"))
                    .h(px(ROW))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .pt(px(8.0))
                    .ui_text()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(name)
                    .child(div().mono(11.0).text_color(colors.mute).child(count))
                    .child(div().flex_1())
                    .children(fold)
                    .into_any_element();
            }
            Line::Row(row) => &all.known.rows[row],
        };
        let record = row.export.record.clone();
        let work = self.exporting.work.as_ref();
        let is_now = work.is_some_and(|work| work.now.as_ref() == Some(&record));
        let failed = self.exporting.failed.get(&record);
        let (glyph, why, ink) = match (&row.state, failed) {
            _ if is_now => ("refresh-cw", Some("Exporting".to_owned()), colors.mute),
            (State::Late, Some(why)) => {
                let said = format!("Not exported: {why}");
                ("triangle-alert", Some(said), colors.fail)
            }
            (State::Late, None) => ("refresh-cw", None, colors.wait),
            (State::Untold(why), _) => ("triangle-alert", Some(why.clone()), colors.mute),
            (State::Current, _) => ("check", None, colors.faint),
        };
        let away = all.known.orphans.contains(&record).then(|| {
            let row = row.clone();
            Button::secondary(format!("exports-away-{record}"), "Take it away")
                .tooltip("Takes its record away. The file stays where it is")
                .track_focus(&all.away[&record])
                .on_click(cx.listener(move |this, _, _, cx| this.take_record_away(&row, cx)))
        });
        // Each line says where it is, with what, and when, whatever its state.
        let said = current_words(row);
        let said = div()
            .id(SharedString::from(format!("exports-said-{record}")))
            .role(Role::Label)
            .aria_label(said.clone())
            .text_size(px(11.5))
            .line_height(px(16.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(colors.faint)
            .child(said)
            .test_support();
        let why = why.map(|why| {
            div()
                .id(SharedString::from(format!("exports-why-{record}")))
                .role(Role::Label)
                .aria_label(why.clone())
                .pl(px(34.0))
                .pr(px(10.0))
                .pb(px(6.0))
                .text_size(px(11.5))
                .line_height(px(16.0))
                .text_color(ink)
                .child(why)
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.go_to_export(at, cx);
                    if event.click_count() == 2 {
                        this.open_chosen(window, cx);
                    }
                }))
                .test_support()
        });
        let glyph = icon(Icon::Lucide(glyph)).flex_none().size(px(14.0));
        let mut line = TreeRow::new(id, shown(name_of(&row.file)))
            .selected(is_on)
            .leading(glyph.text_color(ink))
            .second(said)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.go_to_export(at, cx);
                if event.click_count() == 2 {
                    this.open_chosen(window, cx);
                }
            }));
        if let Some(away) = away {
            line = line.trailing(away);
        }
        let place = div().w_full().flex().flex_col().py(px(3.0));
        place.child(line).children(why).into_any_element()
    }
}

/// Where it is, with what, and when it was written.
fn current_words(row: &Row) -> String {
    let folder = row.file.rsplit_once('/').map(|(folder, _)| folder);
    let mut said = shown(folder.unwrap_or(&row.export.script));
    if let Some(variant) = &row.export.variant {
        said.push_str(&format!(" · {}", shown(variant)));
    }
    let detail = match row.export.detail {
        kassets_core::solids::Detail::Fine => "Fine",
        kassets_core::solids::Detail::Light => "Light",
    };
    said.push_str(&format!(" · {detail}"));
    if let Some(when) = row.when {
        said.push_str(&format!(" · {}", exporting::ago(when, SystemTime::now())));
    }
    said
}
