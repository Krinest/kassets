//! What the points of a script hold together, under `Fixings` in the panel: a line for each, with its two
//! ends, and a mark at its point as long as the section is open. A line that is pointed at, or chosen,
//! lights what it holds: the two parts, or the pieces that carry them once they are broken. See
//! `docs/fixings.md`.
//!
//! How far each is from its parts is measured away from the window, and only while somebody looks.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{Button, CutText, Icon, Tooltip, fade, hoverable, palette};
use gpui_kit::{
    App, AppContext, Bounds, Context, Div, ElementId, InteractiveElement, IntoElement,
    ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt,
    Window, canvas, div, px,
};
use kassets_core::Model as Geometry;
use kassets_core::changes::Looks;
use kassets_core::fixings::{self, Near, Reason, turned_off};
use kassets_core::made_of::End as Held;
use kassets_core::project;
use kassets_render::{Loaded, PieceKey, Prepared, Told};

use super::breaking::{Drawing, says, to_write, wrong};
use super::sections::{Drawn, Section};
use super::{Model, ModelView, moment};
use crate::output::shown;
use crate::window::parts::Tree;
use crate::window::said::sentence;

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
const MANY: usize = 12;

/// A fixing, for the panel and for what it lights.
struct Line {
    /// The path of its point, which tells it from the others when the model is read again.
    path: SharedString,
    /// The same without the root of the model, for who reads.
    name: SharedString,
    /// What a build holds it by.
    id: String,
    /// Its point, among the parts of the model.
    point: usize,
    role: Option<SharedString>,
    ends: Vec<End>,
    is_anchor: bool,
    /// Why it does not hold, and whether that is an error.
    why: Option<(SharedString, bool)>,
    /// The script and the line that said it.
    from: Option<(Arc<Path>, u32)>,
}

struct End {
    name: SharedString,
    /// What is drawn of its part.
    keys: Vec<PieceKey>,
    /// The piece that carries it, by its number in the part, and its lines.
    carrier: Option<(u32, Arc<Drawing>)>,
}

/// What is known of the fixings of a model, in the order of its script.
struct Found {
    /// The model, and what its parts looked like.
    model: u64,
    looks: Arc<Looks>,
    /// The model in its pieces that they were found on, by its number.
    pieces: Option<u64>,
    lines: Vec<Line>,
}

/// Those that are listed: of a model, of a part or of all of it, and by what was known then.
type Of = (u64, Option<usize>, usize);

#[derive(Clone)]
struct Listed {
    /// By their places among those of the model. Those that hold nothing come first.
    rows: Rc<[usize]>,
    /// How many hold nothing.
    wrong: usize,
}

#[derive(Default)]
pub struct Fixings {
    /// That of the model before stays until there is something newer to say.
    found: Option<Found>,
    /// How many times something was found.
    heard: usize,
    is_finding: bool,
    listed: Option<(Of, Listed)>,
    /// The section was drawn open for this image, and for the one before.
    is_drawn: bool,
    is_open: bool,
    /// The line under the pointer, and the one that is chosen, by their paths.
    over: Option<SharedString>,
    chosen: Option<SharedString>,
    /// The height of what is said over the lines.
    head: Rc<Cell<f32>>,
    /// The pieces that carry the one that is lit, or was, with the model in its pieces that they are of.
    carriers: Option<(u64, Vec<Arc<Drawing>>)>,
    /// How much of their lines is there.
    carriers_shown: f32,
}

impl Listed {
    /// Where a line is, from the first one: its top and its bottom.
    fn place(&self, at: usize) -> (f32, f32) {
        let wrong = at.min(self.wrong);
        let top = at as f32 * LINE + wrong as f32 * WHY;
        let why = if at < self.wrong { WHY } else { 0.0 };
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
        self.listed = None;
        self.over = None;
        self.chosen = None;
        self.carriers = None;
    }

    /// None is chosen any more. Whether one was.
    pub fn let_go(&mut self) -> bool {
        self.chosen.take().is_some()
    }

    /// Those of this model, when what is known is of as many: from a pose to the next, the words are the same.
    fn lines(&self, read: &Loaded) -> Option<&[Line]> {
        let lines = &self.found.as_ref()?.lines;
        (lines.len() == read.script.made_of.fixings.len()).then_some(lines)
    }

    fn at(&self, path: &SharedString) -> Option<&Line> {
        let lines = &self.found.as_ref()?.lines;
        lines.iter().find(|line| line.path == *path)
    }

    /// The one under the pointer in the list, or else the one that is chosen, while the section is open.
    fn lit(&self) -> Option<&Line> {
        let path = self.over.as_ref().or(self.chosen.as_ref());
        self.at(path.filter(|_| self.is_open)?)
    }

    /// The point of the one that is lit.
    pub fn lit_point(&self) -> Option<usize> {
        self.lit().map(|line| line.point)
    }

    /// How many are listed.
    pub fn count(&self) -> usize {
        let listed = self.listed.as_ref();
        listed.map_or(0, |(_, listed)| listed.rows.len())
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
        self.sections
            .holds_many(Section::Fixings, is_whole, count > MANY);
        self.fixings.is_drawn = self.sections.is_open(Section::Fixings, is_whole);
        let note = match listed.wrong {
            0 => count.to_string(),
            1 => format!("{count}, 1 holds nothing"),
            many => format!("{count}, {many} hold nothing"),
        };
        let off = self.fixings_off(&read, &listed.rows, is_whole, cx);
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
            .child(canvas(measure, |_, (), _, _| {}).absolute().size_full());
        let body = div().flex().flex_col().pb(px(8.0)).child(head).child(lines);
        Some(Drawn {
            section: Section::Fixings,
            label: Some(format!("Fixings, {note}").into()),
            note: Some((note.into(), 1.0)),
            dot: 0.0,
            beside: None,
            focus: self.sections.title(Section::Fixings, cx),
            body: body.into_any_element(),
        })
    }

    /// Those that a part is in, or that its point is, or all of them: found once for the same ones.
    fn listed_fixings(&mut self, read: &Loaded, part: Option<usize>) -> Option<Listed> {
        let of = (self.shown.as_ref()?.id(), part, self.fixings.heard);
        if let Some((_, listed)) = self.fixings.listed.as_ref().filter(|(it, _)| *it == of) {
            return Some(listed.clone());
        }
        let all = read.script.made_of.fixings.iter().enumerate();
        let own = all.filter(|(_, fixing)| {
            let ends = fixing.ends.all();
            part.is_none_or(|part| fixing.point == part || ends.iter().any(|end| end.part == part))
        });
        let mut rows: Vec<usize> = own.map(|(at, _)| at).collect();
        let mut wrong = 0;
        if let Some(lines) = self.fixings.lines(read) {
            rows.sort_by_key(|at| lines[*at].why.is_none());
            wrong = rows.partition_point(|at| lines[*at].why.is_some());
            // What is not listed any more is neither pointed at nor chosen.
            let is_there = |path: &SharedString| rows.iter().any(|at| lines[*at].path == *path);
            let [over, chosen] = [&self.fixings.over, &self.fixings.chosen]
                .map(|path| path.clone().filter(|path| is_there(path)));
            (self.fixings.over, self.fixings.chosen) = (over, chosen);
        }
        let listed = Listed {
            rows: rows.into(),
            wrong,
        };
        self.fixings.listed = Some((of, listed.clone()));
        Some(listed)
    }

    /// That a build leaves them out, when the project does not turn `destruction` on. Where it says nothing of
    /// it, `Pieces` has the lines to write already when a part asks for some.
    fn fixings_off(
        &self,
        read: &Loaded,
        rows: &[usize],
        is_whole: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let is_said_here = is_whole && !read.script.asks_for_destruction;
        match read.modules() {
            Ok(modules) => match modules.destruction {
                Some(true) => None,
                Some(false) => {
                    let first = *rows.iter().min()?;
                    let fixing = read.script.made_of.fixings.get(first)?;
                    let id = &self.fixings.lines(read)?[first].id;
                    let what = turned_off(fixing, id, rows.len());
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

    /// The lines in sight. Before anything is known of them, there is only their place.
    fn fixing_lines(
        &self,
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
        let lines = self.fixings.lines(read).unwrap_or_default();
        let mut rows = Vec::new();
        for (at, row) in listed.rows.iter().enumerate() {
            let (top, bottom) = listed.place(at);
            if let Some(line) = lines.get(*row).filter(|_| bottom > from && top < to) {
                let line = self.fixing_line(at, line, window, cx);
                let line = line.absolute().top(px(top)).h(px(bottom - top));
                rows.push(line.left_0().right_0());
            }
        }
        let all = div().relative().flex_none().h(px(listed.height()));
        all.children(rows)
    }

    fn fixing_line(
        &self,
        at: usize,
        line: &Line,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = palette(cx);
        let id = |part: &str| ElementId::Name(format!("fixing-{at}{part}").into());
        let words_of = |part: &str| SharedString::from(format!("fixing-{at}-{part}"));
        // The numbers are of the pieces that are looked at.
        let are_broken = self.fixings_carried().is_some();
        let ends = line.ends.iter().map(|end| match &end.carrier {
            Some((piece, _)) if are_broken => format!("{}, piece {piece}", end.name),
            _ => end.name.to_string(),
        });
        let mut ends: Vec<String> = ends.collect();
        if line.is_anchor {
            ends.push("outside".to_owned());
        }
        let mut words = vec![line.name.to_string()];
        words.extend(line.role.as_ref().map(ToString::to_string));
        words.extend(ends.iter().cloned());
        words.extend(line.why.as_ref().map(|(why, _)| why.to_string()));
        let is_chosen = self.fixings.chosen.as_ref() == Some(&line.path);
        let chosen = ElementId::Name(format!("fixing-on-{}", line.path).into());
        let chosen = fade(chosen, is_chosen, HOVER, window, cx);
        let name = CutText::new(words_of("name"), line.name.clone());
        let first = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(20.0))
            .text_size(px(12.5))
            .text_color(colors.text)
            .child(div().flex_1().min_w_0().child(name))
            .children(line.role.clone().map(|role| {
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
        let why = line.why.as_ref().map(|(why, is_error)| {
            let whole = why.clone();
            div()
                .id(id("-why"))
                .text_size(px(11.5))
                .line_height(px(WHY_ROW))
                .line_clamp(WHY_ROWS)
                .text_ellipsis()
                .text_color(if *is_error { colors.fail } else { colors.wait })
                .tooltip(move |_, cx| Tooltip::view(whole.clone(), cx))
                .child(why.clone())
        });
        let path = line.path.clone();
        let own = div()
            .id(id(""))
            .role(Role::Button)
            .aria_label(words.join(", "))
            .aria_selected(is_chosen)
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .pt(px(3.0))
            .pl(px(SIDE))
            .pr(px(6.0))
            .cursor_pointer()
            .focus_visible(|line| line.bg(colors.hover))
            .on_click(cx.listener(move |view, _, _, cx| view.go_to_fixing(&path, cx)))
            .child(first)
            .child(second)
            .children(why);
        let own = hoverable(own, move |line, hover| line.bg(colors.hover.opacity(hover)));
        let from = line.from.clone().filter(|_| self.scripting.has_script());
        let button = from.map(|(script, number)| {
            let button = Button::icon(id("-line"), Icon::Lucide("code"), "Its line in the script");
            let button = button.on_click(cx.listener(move |view, _, window, cx| {
                view.scripting
                    .seek_line(script.to_path_buf(), number as usize);
                let by_keys = window.last_input_was_keyboard();
                view.turn_side(true, by_keys, window, cx);
            }));
            div().flex_none().pt(px(6.0)).pr(px(9.0)).child(button)
        });
        let path = line.path.clone();
        let around = div()
            .id(id("-around"))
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

    /// A click on its line: the camera goes near what it holds, on the parts where the picture shows them.
    fn go_to_fixing(&mut self, path: &SharedString, cx: &mut Context<Self>) {
        let Some(line) = self.fixings.at(path) else {
            return;
        };
        let keys = line.ends.iter().flat_map(|end| end.keys.iter().copied());
        let keys: HashSet<PieceKey> = keys.collect();
        let around = match self.pieces_framed() {
            Some((prepared, apart)) => prepared.bounds_apart_of(&keys, apart),
            None => {
                let shown = self.shown.as_ref();
                shown.and_then(|shown| (*shown.ready).as_ref().bounds_of(&keys))
            }
        };
        self.fixings.chosen = Some(path.clone());
        if let Some(around) = around {
            self.pose.come_near(&around, moment(cx));
        }
        cx.notify();
    }

    /// A click on the mark of a point, by its row: chooses the line of what it holds, which comes in sight.
    /// Whether it has one.
    pub(super) fn choose_fixing(&mut self, row: usize, cx: &mut Context<Self>) -> bool {
        let point = self.parts.tree().object_of(row);
        let at = point.filter(|_| self.fixings.is_open);
        let Some(at) = at.and_then(|point| self.fixing_marked(point)) else {
            return false;
        };
        let read = self.shown.as_ref().and_then(|shown| shown.read.as_ref());
        let line = read.and_then(|read| self.fixings.lines(read)?.get(at));
        let Some(path) = line.map(|line| line.path.clone()) else {
            return false;
        };
        self.fixings.chosen = Some(path);
        let place = self.fixings.listed.as_ref().and_then(|(_, listed)| {
            let at = listed.rows.iter().position(|row| *row == at)?;
            Some(listed.place(at))
        });
        if let Some((top, bottom)) = place {
            let head = self.fixings.head.get();
            let place = (head + top, head + bottom);
            self.sections.bring(Section::Fixings, place, cx);
        }
        cx.notify();
        true
    }

    /// What a point of the model holds, by its place among the fixings, when that is listed.
    pub(super) fn fixing_marked(&self, point: usize) -> Option<usize> {
        let read = self.shown.as_ref()?.read.as_ref()?;
        let all = &read.script.made_of.fixings;
        // They are in the order of their points.
        let at = all.binary_search_by_key(&point, |it| it.point).ok()?;
        let ((_, part, _), _) = self.fixings.listed.as_ref()?;
        let ends = all[at].ends.all();
        let is_listed = part.is_none_or(|part| {
            let mut ends = ends.iter();
            point == part || ends.any(|end| end.part == part)
        });
        is_listed.then_some(at)
    }

    /// The model in its pieces, by its number, when it is looked at and the pieces that carry the fixings are
    /// known.
    fn fixings_carried(&self) -> Option<u64> {
        let (prepared, _) = self.pieces_framed()?;
        let known = self.fixings.found.as_ref()?.pieces;
        known.filter(|id| *id == prepared.id)
    }

    /// Escape: whether there was one to let go of, in the list.
    pub(super) fn let_go_of_fixing(&mut self, cx: &mut Context<Self>) -> bool {
        let was_there = self.fixings.is_open && self.fixings.let_go();
        if was_there {
            cx.notify();
        }
        was_there
    }

    /// Finds the parts that the one that is lit holds. A piece that carries it has its own lines. Whether
    /// there is one.
    pub(super) fn point_fixing(&mut self) -> bool {
        let are_broken = self.fixings_carried().is_some();
        let Some(line) = self.fixings.lit() else {
            return false;
        };
        let ends = line.ends.iter();
        let whole = ends.filter(|end| !are_broken || end.carrier.is_none());
        let keys: Vec<PieceKey> = whole.flat_map(|end| end.keys.iter().copied()).collect();
        if keys.is_empty() {
            return false;
        }
        self.pointed.0 = keys;
        true
    }

    /// Once the panel is laid out: whether it has the section open, what is to be found of it, and how much
    /// of its marks and of the pieces that carry the one that is lit is there.
    pub(super) fn settle_fixings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = mem::take(&mut self.fixings.is_drawn);
        if mem::replace(&mut self.fixings.is_open, is_open) != is_open {
            // What is lit was looked for before.
            window.request_animation_frame();
        }
        match is_open {
            true => self.find_fixings(cx),
            false => self.fixings.over = None,
        }
        let is_marked = is_open && self.can_be_marked(cx);
        self.marking.held = fade("fixings-marked", is_marked, HOVER, window, cx);

        // Nothing is around what is compared.
        let pieces = self.fixings_carried().filter(|_| !self.comparing.is_on());
        let carriers = pieces.zip(self.fixings.lit()).map(|(id, line)| {
            let carriers = line.ends.iter().filter_map(|end| end.carrier.as_ref());
            let carriers = carriers.map(|(_, drawing)| drawing.clone());
            (id, carriers.collect::<Vec<_>>())
        });
        let carriers = carriers.filter(|(_, carriers)| !carriers.is_empty());
        let has_carriers = carriers.is_some();
        if has_carriers {
            self.fixings.carriers = carriers;
        }
        let shown = fade("fixing-carriers", has_carriers, HOVER, window, cx);
        self.fixings.carriers_shown = shown;
        if shown <= 0.0 {
            self.fixings.carriers = None;
        }
    }

    /// Asks for what is not known of the fixings, away from the window. One at a time, and none while a hand
    /// changes something: each step of it would ask again.
    fn find_fixings(&mut self, cx: &mut Context<Self>) {
        if self.fixings.is_finding || self.trials.is_held() || self.is_setting_moved() {
            return;
        }
        let (Some(shown), Some(looks)) = (&self.shown, self.trials.looks().cloned()) else {
            return;
        };
        let Some(read) = shown.read.clone() else {
            return;
        };
        let (model, tree) = (shown.id(), shown.parts.clone());
        let prepared = self.pieces_framed().map(|(prepared, _)| prepared.clone());
        let pieces = prepared.as_ref().map(|prepared| prepared.id);
        let is_known = self.fixings.found.as_ref().is_some_and(|found| {
            let is_so = found.model == model && Arc::ptr_eq(&found.looks, &looks);
            // Without their pieces, there is nothing more to say.
            is_so && (pieces.is_none() || found.pieces == pieces)
        });
        if is_known {
            return;
        }
        let made = prepared.zip(self.shards().map(|shards| shards.told()));
        self.fixings.is_finding = true;
        let worn = looks.clone();
        let found =
            cx.background_spawn(async move { lines_of(&read, &worn, &tree, made.as_ref()) });
        cx.spawn(async move |view, cx| {
            let lines = found.await;
            // The view may be closed.
            let _ = view.update(cx, |view, cx| {
                view.fixings.is_finding = false;
                // Of another one, it is asked for again.
                if view.shown.as_ref().map(Model::id) == Some(model) {
                    view.fixings.heard += 1;
                    view.fixings.found = Some(Found {
                        model,
                        looks,
                        pieces,
                        lines,
                    });
                }
                cx.notify();
            });
        })
        .detach();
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

    /// Whether something was looked for of the fixings.
    #[cfg(test)]
    pub fn has_sought_fixings(&self) -> bool {
        self.fixings.is_finding || self.fixings.found.is_some()
    }
}

/// A part, or a point, under the root of its model: the name of the root says nothing there.
fn under_root(model: &Geometry, part: usize) -> SharedString {
    let mut root = part;
    while let Some(up) = model.parts[root].parent {
        root = up;
    }
    let (path, root) = (model.part_path(part), model.part_path(root));
    let under = path.strip_prefix(&root);
    let under = under.and_then(|under| under.strip_prefix('/'));
    shown(under.unwrap_or(&path)).into()
}

/// Looks at the fixings of a model, with the pieces that carry them when it is `made` in its pieces. It takes
/// the time to measure each to its parts.
fn lines_of(
    read: &Loaded,
    looks: &Looks,
    tree: &Tree,
    made: Option<&(Arc<Prepared>, Told)>,
) -> Vec<Line> {
    let (model, made_of) = (&*read.model, &*read.script.made_of);
    let facts = fixings::facts(model, made_of, looks);
    let ends = made_of.fixings.iter().flat_map(|it| it.ends.all());
    let mut keys: HashMap<usize, Vec<PieceKey>> = ends.map(|end| (end.part, Vec::new())).collect();
    for key in tree.pieces(0) {
        if let Some(own) = keys.get_mut(&key.part) {
            own.push(key);
        }
    }
    // Of each break that carries one.
    let mut near: HashMap<usize, Option<Near>> = HashMap::new();
    let mut carrier = |end: &Held| -> Option<(u32, Arc<Drawing>)> {
        let (prepared, told) = made?;
        let at = *told.parts.get(end.part)?.as_ref()?.as_ref().ok()?;
        let own = told.breaks.get(at)?.as_ref()?.as_ref().ok()?;
        let near = near.entry(at);
        let near = near.or_insert_with(|| Near::of_broken(&own.broken).ok());
        let piece = near.as_ref()?.carrier(end)?.piece;
        let of = own.broken.pieces.get(piece as usize)?;
        let drawing = Drawing::of(prepared, end.part, of, own.inside);
        Some((piece, Arc::new(drawing)))
    };
    let all = made_of.fixings.iter().zip(facts);
    let lines = all.map(|(fixing, facts)| {
        // What does not hold is carried by nothing.
        let holds = facts.left_out.is_none();
        let ends = fixing.ends.all().iter().map(|end| End {
            name: under_root(model, end.part),
            keys: keys.get(&end.part).cloned().unwrap_or_default(),
            carrier: if holds { carrier(end) } else { None },
        });
        Line {
            name: under_root(model, fixing.point),
            point: fixing.point,
            ends: ends.collect(),
            is_anchor: facts.outside,
            why: facts.left_out.zip(facts.what).map(|(reason, what)| {
                let what = SharedString::from(sentence(&what));
                (what, reason == Reason::TooFar)
            }),
            from: fixing.line.clone(),
            path: facts.path.into(),
            id: facts.id,
            role: facts.role.map(|role| shown(&role).into()),
        }
    });
    lines.collect()
}
