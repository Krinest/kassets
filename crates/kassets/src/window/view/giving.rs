//! What a model lost, over its picture: the parts that something is said of and that it does not have any
//! more, each with the one that may be it, or the model itself. A click gives it to something else, which
//! is written by who has the files: see [`Give`].

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_design_system::motion::HOVER;
use gpui_design_system::{
    Button, CutText, Icon, PointedList, PointedRow, Pointing, Type, enter, fade, icon, palette,
    presence, space,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, Div, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, RenderImage, Role, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, TestSupportExt, Window, div, img, px,
};
use kassets_core::changes::{Changes, Lost, PieceTried, Target, TriedVariant};
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_render::PieceKey;
use kassets_script::{Again, Untried};

use super::ModelView;
use crate::output::shown;
use crate::window::said::{self, MOST_LINES};

/// The letters of a name that a button holds.
const LONGEST: usize = 18;
/// The width of the parts that are gone: a name, and what gives it.
const WIDTH: f32 = 380.0;
/// The most the lines take of the height of the picture, and what is left over and under them.
const TALLEST: f32 = 260.0;
const AROUND: f32 = 110.0;
/// A lower picture has no room for the one of a variant over the words.
const LOWEST: f32 = 340.0;
/// The picture of a variant whose model is gone.
const PICTURE: (f32, f32) = (200.0, 150.0);

/// What is asked of who has the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Give {
    /// What is said of a part that is gone goes to this one, in every variant of the model.
    Part { from: Target, to: Target },
    /// The variants of the model that is gone go to this one, all together.
    Model(PathBuf),
    /// The list of the models that may take them is opened.
    List,
}

impl EventEmitter<Give> for ModelView {}

/// A model that is not there any more, and that has variants.
#[derive(Clone)]
pub struct Adrift {
    /// From the opened folder.
    pub file: SharedString,
    pub name: SharedString,
    /// How many variants wait for it.
    pub variants: usize,
    /// Those that hold the same content.
    pub found: Vec<Taker>,
    /// It is being looked for.
    pub is_looking: bool,
    /// Some models were not looked at.
    pub is_cut: bool,
    /// The one of its variant that is chosen.
    pub picture: Option<Arc<RenderImage>>,
}

/// A model that may take its variants.
#[derive(Clone)]
pub struct Taker {
    pub path: PathBuf,
    pub name: SharedString,
    pub file: SharedString,
    pub picture: Option<Arc<RenderImage>>,
}

/// A part that is gone, as it is said.
#[derive(Clone)]
struct Line {
    part: Target,
    /// All that comes back with it.
    places: Vec<Target>,
    name: SharedString,
    settings: SharedString,
    /// The keys of the pieces whose settings are tried, among what comes back.
    pieces: Vec<String>,
    likely: Likely,
}

#[derive(Clone)]
enum Likely {
    /// This one, and no other is as likely.
    One(Target),
    /// The names of several that nothing tells apart, or of one that another part may be too.
    Several(SharedString),
    None,
}

#[derive(Default)]
pub struct Giving {
    /// What a file lost, when it was last looked for.
    lost: Option<(SharedString, Rc<[Line]>)>,
    /// What is said of it, still drawn while it goes away: its title, and the rows.
    said: Option<(SharedString, Rc<[Line]>, Vec<usize>)>,
    /// The zones that are not all there, and why.
    unfound: Vec<(Target, SharedString)>,
    is_unfolded: bool,
    /// The part that is to be given to the next one that is clicked.
    taken: Option<Target>,
    /// The pieces of the part that a button would give to, while it is pointed at.
    hot: Vec<PieceKey>,
    adrift: Option<Adrift>,
    /// What the list that is open offers.
    takers: Vec<Taker>,
}

impl Giving {
    /// Whether the next part that is clicked takes what one that is gone had.
    pub fn is_taking(&self) -> bool {
        self.taken.is_some()
    }

    /// The pieces to be outlined, if a button is pointed at.
    pub fn hot(&self) -> &[PieceKey] {
        &self.hot
    }

    /// Another model is there, or none.
    pub fn leave(&mut self) {
        self.taken = None;
        self.hot.clear();
        self.is_unfolded = false;
    }
}

/// The name of a place, without what holds it.
pub fn last_of(target: &Target) -> SharedString {
    let last = match target {
        Target::Object(object) => Target::Object(last_step(object).to_owned()),
        target => target.clone(),
    };
    place(&last).into()
}

fn last_step(object: &str) -> &str {
    object.rsplit('/').next().unwrap_or(object)
}

/// As the list of the parts names it.
fn place(target: &Target) -> String {
    let named = |key: &str| {
        let name = key.replace("~1", "/").replace("~2", "#");
        match key {
            "" => "No material".to_owned(),
            _ => shown(&name.replace("~0", "~")),
        }
    };
    match target {
        Target::Model => "The whole model".to_owned(),
        Target::Material(material) => named(material),
        Target::Object(object) => named(object),
        Target::MaterialOf { object, material } => {
            format!("{} · {}", named(object), named(material))
        }
        Target::Zone { object, zone } => format!("{} · {}", named(object), shown(zone)),
    }
}

/// What was set on some places, each word once.
fn settings(changes: &Changes) -> String {
    let all = || changes.iter();
    let has = |is: fn(&kassets_core::changes::Settings) -> bool| all().any(|(_, it)| is(it));
    let on_pieces = |is: fn(&PieceTried) -> bool| changes.placed().values().any(is);
    let words = [
        ("texture", has(|it| it.texture.is_some())),
        ("pattern", has(|it| it.pattern.is_some())),
        ("tint", has(|it| it.tint.is_some())),
        ("roughness", has(|it| it.roughness.is_some())),
        ("metal", has(|it| it.metallic.is_some())),
        ("hidden", has(|it| it.hidden)),
        ("layers", changes.layered().next().is_some()),
        ("its settings", on_pieces(|it| !it.settings.is_empty())),
        (
            "its variant",
            on_pieces(|it| it.variant != TriedVariant::AsPlaced),
        ),
    ];
    let said = words.into_iter().filter(|(_, is_said)| *is_said);
    let said: Vec<&str> = said.map(|(word, _)| word).collect();
    said.join(", ")
}

impl Line {
    /// `lost` is of what is seen first.
    fn of(lost: &Lost) -> Option<Self> {
        let set = lost.set.get(&0)?;
        let pieces: Vec<String> = set.placed().keys().cloned().collect();
        let places = set.iter().map(|(place, _)| place.clone());
        Some(Self {
            part: lost.part.clone(),
            places: places
                .chain(pieces.iter().cloned().map(Target::Object))
                .collect(),
            pieces,
            name: last_of(&lost.part),
            settings: settings(set).into(),
            likely: Likely::of(lost),
        })
    }

    /// A part that is there, and that `:make` does not give any more: it has no setting.
    fn of_no_piece(key: &str, tried: &PieceTried) -> Self {
        let mut changes = Changes::default();
        changes.put_placed(key, tried.clone());
        let what = settings(&changes);
        Self {
            part: Target::Object(key.to_owned()),
            places: Vec::new(),
            name: last_step(key).to_owned().into(),
            settings: format!("{what}: it is no model of a script any more").into(),
            pieces: vec![key.to_owned()],
            likely: Likely::None,
        }
    }
}

impl Likely {
    fn of(lost: &Lost) -> Self {
        let Some(best) = lost.likely.first() else {
            return Self::None;
        };
        let alike = lost.likely.iter().filter(|it| it.reason == best.reason);
        let alike: Vec<&Target> = alike.map(|it| &it.part).collect();
        if alike.len() == 1 && !best.is_shared {
            return Self::One(best.part.clone());
        }
        let short: Vec<SharedString> = alike.iter().map(|it| last_of(it)).collect();
        let is_told = |at: usize| !short[..at].contains(&short[at]);
        let names: Vec<String> = match (0..short.len()).all(is_told) {
            true => short.iter().map(ToString::to_string).collect(),
            false => alike.iter().map(|it| place(it)).collect(),
        };
        Self::Several(names.join(" or ").into())
    }
}

/// What takes what `from` had, when `clicked` is a part of the model or a row of its list.
fn taker_of(from: &Target, clicked: &Target) -> Option<Target> {
    match (from, clicked) {
        (Target::Object(_), Target::Object(object) | Target::MaterialOf { object, .. }) => {
            Some(Target::Object(object.clone()))
        }
        (Target::Material(_), Target::MaterialOf { material, .. }) => {
            Some(Target::Material(material.clone()))
        }
        (Target::MaterialOf { .. }, Target::MaterialOf { .. }) => Some(clicked.clone()),
        _ => None,
    }
}

/// What is said under a name.
fn small(words: SharedString, cx: &App) -> Div {
    div()
        .text_size(px(11.5))
        .line_height(px(15.0))
        .text_color(palette(cx).mute)
        .child(words)
}

/// A name that a button holds, its end left out.
fn cut(name: &str) -> String {
    match name.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", name[..at].trim_end()),
        None => name.to_owned(),
    }
}

impl ModelView {
    /// Says which of the parts that what is seen of a model changes are gone, each with what was set on it
    /// and those that may be it. One that the settings of a script take away waits in silence, and so do
    /// those that nothing is known of yet.
    pub fn say_lost(&mut self, file: SharedString, lost: &[Lost], cx: &mut Context<Self>) {
        self.giving.lost = Some((file, lost.iter().filter_map(Line::of).collect()));
        cx.notify();
    }

    /// The model that is looked at is not there any more, or is.
    pub fn tell_adrift(&mut self, adrift: Option<Adrift>) {
        let before = self.giving.adrift.as_ref().map(|it| &it.file);
        if before != adrift.as_ref().map(|it| &it.file) {
            self.giving.takers.clear();
        }
        self.giving.adrift = adrift;
    }

    /// The models that may take the variants of the one that is gone.
    pub fn offer(&mut self, takers: Vec<Taker>, cx: &mut Context<Self>) {
        self.giving.takers = takers;
        cx.notify();
    }

    /// The next part that is clicked takes what this one had, or nothing does any more.
    fn take(&mut self, part: Option<Target>, cx: &mut Context<Self>) {
        self.giving.hot.clear();
        if part.is_some() {
            // What is chosen from now on is what takes it.
            self.parts.clear();
            self.knowing.let_go();
        }
        self.giving.taken = part;
        cx.notify();
    }

    /// Escape: nothing is given.
    pub(super) fn take_nothing(&mut self, cx: &mut Context<Self>) {
        self.take(None, cx);
    }

    /// A piece of the picture is clicked while a part is to be given.
    pub(super) fn give_to_piece(&mut self, piece: PieceKey, cx: &mut Context<Self>) {
        let target = self.parts.tree().target_of(piece).cloned();
        self.give_to(target, cx);
    }

    /// The same for a row of the list.
    pub(super) fn give_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let target = self.parts.tree().get(row).map(|part| part.target.clone());
        self.give_to(target, cx);
    }

    fn give_to(&mut self, clicked: Option<Target>, cx: &mut Context<Self>) {
        let from = self.giving.taken.clone();
        let to = from.as_ref().zip(clicked.as_ref());
        let to = to.and_then(|(from, clicked)| taker_of(from, clicked));
        // It waits for another click when that one cannot take it.
        if let Some((from, to)) = from.zip(to) {
            self.gives(from, to, cx);
        }
    }

    fn gives(&mut self, from: Target, to: Target, cx: &mut Context<Self>) {
        self.take(None, cx);
        cx.emit(Give::Part { from, to });
    }

    /// The part that a button gives to is outlined while the button is pointed at.
    fn point_at_taker(&mut self, to: &Target, is_there: bool, cx: &mut Context<Self>) {
        self.giving.hot.clear();
        if is_there {
            let tree = self.parts.tree().clone();
            let rows = tree.inside(to, tree.places());
            let pieces = rows.into_iter().filter_map(|row| tree.get(row)?.piece);
            self.giving.hot = pieces.collect();
        }
        cx.notify();
    }

    /// The changed parts that are not in the model any more, in the corner of the picture.
    pub(super) fn lost_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let file = self.shown.as_ref().map(|shown| shown.file.clone());
        let lost = self.giving.lost.as_ref();
        let lost = lost.filter(|(of, _)| Some(of) == file.as_ref());
        let tried = self.trials.placed();
        let now = lost.map(|(of, lines)| {
            // What is seen may have changed since they were looked for.
            let waiting = self.trials.waiting();
            let is_there = |line: &Line| line.places.iter().any(|it| waiting.contains(it));
            let there = (0..lines.len()).filter(|at| is_there(&lines[*at]));
            (of.clone(), lines.clone(), there.collect::<Vec<usize>>())
        });
        // Those that the script gives otherwise now: its run says it.
        let settings = self.shown.as_ref().map(|shown| shown.settings.clone());
        let of_run = settings.iter().flat_map(|settings| &settings.tried);
        let is_gone = |came: &Result<Again, Untried>| {
            matches!(came, Err(Untried::NotGiven | Untried::Itself))
        };
        let of_run = of_run.filter(|(key, came)| is_gone(came) && tried.contains_key(*key));
        let of_run = of_run.map(|(key, _)| Line::of_no_piece(key, &tried[key]));
        let of_run: Vec<Line> = of_run.collect();
        let now = match (now, file.filter(|_| !of_run.is_empty())) {
            (now, None) => now,
            (now, Some(file)) => {
                let before = now
                    .iter()
                    .flat_map(|(_, lines, there)| there.iter().map(move |at| lines[*at].clone()));
                let all: Rc<[Line]> = before.chain(of_run).collect();
                let there = (0..all.len()).collect();
                Some((file, all, there))
            }
        };
        let now = now.map(|(of, lines, there)| (title(there.len(), &of), lines, there));
        let unfound: Vec<(Target, SharedString)> = self
            .unfound()
            .iter()
            .map(|it| (it.zone.clone(), said::sentence(&it.what).into()))
            .collect();
        let none = || {
            let nothing = (title(0, ""), Rc::default(), Vec::new());
            (!unfound.is_empty()).then_some(nothing)
        };
        let now = now.filter(|(_, _, there)| !there.is_empty()).or_else(none);
        let now = now.map(|(own, lines, there)| {
            // Alone, they are what the card is about.
            let own = match (there.len(), unfound.len()) {
                (0, 1) => "1 zone is not all there".into(),
                (0, many) => format!("{} zones are not all there", grouped(many as u64)).into(),
                _ => own,
            };
            (own, lines, there)
        });
        let is_there = now.is_some();
        self.giving.said = now.or(self.giving.said.take());
        let there = fade("waits-there", is_there, HOVER, window, cx);
        if there <= 0.0 {
            self.giving.said = None;
            self.giving.leave();
            return None;
        }
        let (title, lines, rows) = self.giving.said.as_ref()?;
        let (title, lines, rows) = (title.clone(), lines.clone(), rows.clone());
        let is_said = |part: &Target| rows.iter().any(|at| lines[*at].part == *part);
        if is_there {
            self.giving.unfound = unfound;
        }
        if self.giving.taken.as_ref().is_some_and(|it| !is_said(it)) {
            self.giving.taken = None;
        }
        let is_taking = self.giving.is_taking();
        let colors = palette(cx);
        let sentence = |what: SharedString| {
            div()
                .px(space::SM)
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.mute)
                .child(what)
        };
        let more = rows.len().saturating_sub(MOST_LINES);
        let more =
            (more > 0).then(|| sentence(format!("And {} more.", grouped(more as u64)).into()));
        let how =
            "Click on the part that takes it, in the picture or in the list. Escape gives up.";
        let how = sentence(how.into()).pt(space::XS);
        let how = how.text_color(colors.text);
        let after = sentence("What is set on them is kept, and comes back with them.".into());
        let most = f32::from(self.hand.picture.size.height) - AROUND;
        let shown = rows.iter().take(MOST_LINES);
        let shown = shown.map(|at| self.lost_line(*at, &lines[*at], cx));
        let shown: Vec<Div> = shown.collect();
        // Those that are gone as a whole have a line already.
        let has_line = |zone: &Target| rows.iter().any(|at| lines[*at].part == *zone);
        let unfound = self.giving.unfound.iter();
        let unfound = unfound.filter(|(zone, _)| !has_line(zone)).take(MOST_LINES);
        let unfound = unfound.map(|(zone, why)| {
            div()
                .px(space::SM)
                .py(px(4.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .child(place(zone)),
                )
                .child(small(why.clone(), cx))
        });
        let unfound: Vec<Div> = unfound.collect();
        let body = div()
            .id("waits-lines")
            .flex()
            .flex_col()
            .gap(space::XS)
            .max_h(px(most.clamp(LINE, TALLEST)))
            .overflow_y_scroll()
            .children(shown)
            .children(unfound)
            .children(more)
            .child(after);
        let body = div()
            .flex()
            .flex_col()
            .child(presence("waits-how", is_taking, how))
            .child(body);
        let is_open = self.giving.is_unfolded;
        let card = said::unfolding(
            "waits",
            px(WIDTH),
            title,
            body,
            is_open,
            Self::unfold_lost,
            cx,
        );
        Some(div().opacity(there).child(card).into_any_element())
    }

    fn unfold_lost(&mut self, is_unfolded: bool, cx: &mut Context<Self>) {
        self.giving.is_unfolded = is_unfolded;
        if !is_unfolded {
            self.giving.taken = None;
        }
        cx.notify();
    }

    /// One part that is gone: its name, struck, what was set on it, and what gives it.
    fn lost_line(&self, at: usize, line: &Line, cx: &mut Context<Self>) -> Div {
        let mut unfound = self.giving.unfound.iter();
        let why = unfound.find(|(zone, _)| *zone == line.part);
        let why = why.map(|(_, why)| small(why.clone(), cx));
        let name = CutText::new(
            SharedString::from(format!("waits-name-{at}")),
            line.name.clone(),
        );
        let maybe = match &line.likely {
            Likely::Several(names) => Some(small(format!("Maybe {names}").into(), cx)),
            Likely::One(_) | Likely::None => None,
        };
        let words = div()
            .flex_1()
            // Under it, the buttons go to a line of their own.
            .min_w(px(110.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .line_through()
                    .child(name),
            )
            .child(small(line.settings.clone(), cx))
            .children(maybe)
            .children(why);
        let give = match &line.likely {
            Likely::One(to) => {
                let (from, given, pointed) = (line.part.clone(), to.clone(), to.clone());
                let id = SharedString::from(format!("waits-give-{at}"));
                let button = Button::secondary(id, format!("Give to {}", cut(&last_of(to))))
                    .tooltip(format!("Give to {}, in every variant", place(to)))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.gives(from.clone(), given.clone(), cx);
                    }));
                let around = div().id(SharedString::from(format!("waits-give-around-{at}")));
                Some(around.flex_none().child(button).on_hover(cx.listener(
                    move |view, is_there: &bool, _, cx| {
                        view.point_at_taker(&pointed, *is_there, cx);
                    },
                )))
            }
            Likely::Several(_) | Likely::None => None,
        };
        let let_go = (!line.pieces.is_empty()).then(|| {
            let id = SharedString::from(format!("waits-let-go-{at}"));
            let pieces = line.pieces.clone();
            let button = Button::quiet(id, "Let go")
                .tooltip("Its settings are not tried any more. Ctrl Z brings them back")
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.trials.leave_pieces(&pieces);
                    cx.notify();
                }));
            div().flex_none().child(button)
        });
        // One that is there takes nothing from itself.
        let can_be_given = !line.places.is_empty();
        let is_taken = self.giving.taken.as_ref() == Some(&line.part);
        let part = line.part.clone();
        let id = SharedString::from(format!("waits-aim-{at}"));
        let aim = Button::choice(id, "Give to another part", is_taken)
            .icon_only(true)
            .leading(Icon::Lucide("target"))
            .tooltip("Give to another part")
            .on_click(cx.listener(move |view, _, _, cx| {
                view.take((!is_taken).then(|| part.clone()), cx);
            }));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .px(space::SM)
            .py(px(4.0))
            .child(words)
            .children(give)
            .children(let_go)
            // Nothing else can be a zone.
            .children(
                (can_be_given && !matches!(line.part, Target::Zone { .. }))
                    .then(|| div().flex_none().child(aim)),
            )
    }

    /// The model that is looked at, when it is not there any more and has variants.
    fn adrift(&self, file: &str) -> Option<Adrift> {
        let adrift = self.giving.adrift.as_ref();
        adrift.filter(|it| *it.file == *file).cloned()
    }

    /// In place of the page that says why there is no picture. None for any other reason than a model
    /// that is gone and has variants.
    pub(super) fn adrift_page(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let adrift = self.adrift(&self.page.as_ref()?.file)?;
        let colors = palette(cx);
        let has_room = f32::from(self.hand.picture.size.height) >= LOWEST;
        let picture = adrift.picture.clone().map(|picture| {
            img(picture)
                .w(px(PICTURE.0))
                .h(px(PICTURE.1))
                .object_fit(ObjectFit::Fill)
                .rounded(px(9.0))
        });
        let mark = match (picture.filter(|_| has_room), has_room) {
            (Some(picture), _) => Some(picture.into_any_element()),
            (None, true) => {
                let mark = icon(Icon::Lucide("unlink")).size(px(32.0));
                Some(mark.text_color(colors.faint).into_any_element())
            }
            (None, false) => None,
        };
        let column = div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            // They give way when there is no room: its top is never cut.
            .my_auto()
            .mx_auto()
            .w_full()
            .max_w(px(460.0))
            .p(px(24.0))
            .gap(px(8.0))
            .text_center()
            .children(mark)
            .child(enter(
                "adrift-said",
                0,
                self.adrift_words(&adrift, true, cx),
            ))
            .child(self.adrift_buttons(&adrift, cx).justify_center());
        let page = div()
            .id("adrift")
            .role(Role::Status)
            .aria_label(format!("{} is not there any more", adrift.name))
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .bg(colors.bg)
            .ui_text()
            .text_color(colors.text)
            .child(column);
        Some(page.test_support().into_any_element())
    }

    /// The same over the last picture of the model. None when it has no variant.
    pub(super) fn adrift_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let adrift = self.adrift(&self.shown.as_ref()?.file)?;
        let card = said::floating(cx)
            .id("adrift")
            .role(Role::Status)
            .aria_label(format!("{} is not there any more", adrift.name))
            .flex_col()
            .max_w_full()
            .w(px(420.0))
            .p(px(13.0))
            // What is done on it is not done on the picture.
            .occlude()
            .child(self.adrift_words(&adrift, false, cx))
            .child(self.adrift_buttons(&adrift, cx));
        let place = div()
            .absolute()
            .inset_0()
            .p(space::LG)
            .flex()
            .justify_center()
            .items_end();
        Some(place.child(card.test_support()).into_any_element())
    }

    fn adrift_words(&self, adrift: &Adrift, is_page: bool, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let stay = match adrift.variants {
            1 => "Its variant stays".to_owned(),
            many => format!("Its {} variants stay", grouped(many as u64)),
        };
        let files: Vec<&str> = adrift.found.iter().map(|it| it.file.as_ref()).collect();
        let found = match &files[..] {
            [] if adrift.is_looking => "It is looked for in the project.".to_owned(),
            [] if adrift.is_cut => {
                "No model of the project is the same, of those that were looked at.".to_owned()
            }
            [] => "No model of the project is the same.".to_owned(),
            [one] => format!("The same model is now {one}."),
            [first, second] => format!("Two models are the same: {first} and {second}."),
            [first, rest @ ..] => {
                format!(
                    "{first} and {} other models are the same.",
                    grouped(rest.len() as u64)
                )
            }
        };
        let title = div()
            .flex()
            .flex_wrap()
            .gap(px(5.0))
            .when(is_page, Styled::justify_center)
            .text_size(px(if is_page { 15.0 } else { 13.0 }))
            .font_weight(FontWeight::MEDIUM)
            .child(div().min_w_0().line_through().child(adrift.name.clone()))
            .child("is not there any more");
        let words = div()
            .text_size(px(if is_page { 13.0 } else { 12.0 }))
            .text_color(colors.mute)
            .child(format!("{stay}. {found}"));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(title)
            .child(
                div()
                    .mono(11.5)
                    .text_color(colors.mute)
                    .child(adrift.file.clone()),
            )
            .child(words)
    }

    /// What gives its variants: to the one that is the same, or to another one.
    fn adrift_buttons(&self, adrift: &Adrift, cx: &mut Context<Self>) -> Div {
        let same = match &adrift.found[..] {
            [one] => {
                let to = one.path.clone();
                let button = Button::primary("adrift-give", format!("Give to {}", cut(&one.name)));
                let button = button.tooltip(format!("Give to {}", one.file));
                Some(button.on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(Give::Model(to.clone()));
                })))
            }
            _ => None,
        };
        let label = match same.is_some() {
            true => "Another model",
            false => "Choose a model",
        };
        let rows = self.giving.takers.iter().map(|taker| {
            PointedRow::new(taker.file.clone(), taker.name.clone())
                .line(taker.file.clone())
                .picture(taker.picture.clone())
        });
        let rows: Vec<PointedRow> = rows.collect();
        let paths: Vec<PathBuf> = self
            .giving
            .takers
            .iter()
            .map(|it| it.path.clone())
            .collect();
        let (view, asked) = (cx.weak_entity(), cx.weak_entity());
        let list = PointedList::new(
            "adrift-models",
            "Models",
            rows,
            move |open, toggle, _, _| {
                // The list gives its trigger a focus that the Tab key passes by.
                let focus = toggle.focus().clone().tab_stop(true);
                let button = Button::secondary("adrift-other", label);
                let button = button.expanded(open).track_focus(&focus);
                let button = button.on_click(move |_, window, cx| {
                    // It is what is drawn: it is there.
                    let _ = asked.update(cx, |_, cx| cx.emit(Give::List));
                    toggle.call(window, cx);
                });
                button.into_any_element()
            },
        );
        let list = list
            .search("Search the models")
            .on_change(move |pointing, _, cx| {
                if let Pointing::Chosen(at) = pointing
                    && let Some(path) = paths.get(at)
                {
                    // The list may outlive the window.
                    let _ = view.update(cx, |_, cx| cx.emit(Give::Model(path.clone())));
                }
            });
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .pt(px(6.0))
            .children(same)
            .child(list)
    }
}

/// The least height of a line.
const LINE: f32 = 42.0;

/// How many parts are gone, in the words of what makes the model.
fn title(count: usize, file: &str) -> SharedString {
    match (is_script(Path::new(file)), count) {
        (true, 1) => "1 changed part not in the script".into(),
        (true, many) => format!("{} changed parts not in the script", grouped(many as u64)).into(),
        (false, 1) => "1 changed part not in the file any more".into(),
        (false, many) => format!(
            "{} changed parts not in the file any more",
            grouped(many as u64)
        )
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use kassets_core::changes::{Likely as May, Reason, Settings};

    use super::*;

    fn object(path: &str) -> Target {
        Target::Object(path.to_owned())
    }

    /// The seat of a stool is gone, and may be one of these.
    fn lost(likely: &[(&str, Reason, bool)]) -> Lost {
        let mut changes = Changes::default();
        let hidden = Settings {
            hidden: true,
            ..Settings::default()
        };
        changes.put(object("stool/seat"), hidden);
        let likely = likely.iter().map(|(path, reason, is_shared)| May {
            part: object(path),
            reason: *reason,
            is_shared: *is_shared,
        });
        Lost {
            part: object("stool/seat"),
            set: BTreeMap::from([(0, changes)]),
            likely: likely.collect(),
        }
    }

    fn said(likely: &[(&str, Reason, bool)]) -> String {
        match Line::of(&lost(likely)).unwrap().likely {
            Likely::One(to) => format!("= {}", place(&to)),
            Likely::Several(names) => names.to_string(),
            Likely::None => String::new(),
        }
    }

    #[test]
    fn several_that_are_as_likely_are_only_named() {
        let line = Line::of(&lost(&[])).unwrap();
        assert_eq!((&*line.name, &*line.settings), ("seat", "hidden"));
        assert_eq!(said(&[]), "");
        let one = ("stool/seat_1", Reason::AlikeName, false);
        assert_eq!(said(&[one]), "= stool/seat_1");
        // A weaker reason takes nothing from a better one.
        let weaker = ("stool/seat_left", Reason::LongerName, false);
        assert_eq!(said(&[one, weaker]), "= stool/seat_1");
        let other = ("stool/Seat", Reason::AlikeName, false);
        assert_eq!(said(&[one, other]), "seat_1 or Seat");
        // Another part that is gone may be this one.
        assert_eq!(said(&[("stool/seat_1", Reason::AlikeName, true)]), "seat_1");
        let far = |path| (path, Reason::SameName, false);
        assert_eq!(said(&[far("a/seat"), far("b/seat")]), "a/seat or b/seat");
    }

    #[test]
    fn a_part_takes_what_is_of_its_kind() {
        let piece = Target::MaterialOf {
            object: "stool/top".to_owned(),
            material: "Oak".to_owned(),
        };
        let taken = |from: &Target| taker_of(from, &piece);
        assert_eq!(taken(&object("stool/seat")), Some(object("stool/top")));
        let oak = Target::Material("Oak".to_owned());
        assert_eq!(taken(&Target::Material("Pine".to_owned())), Some(oak));
        assert_eq!(taken(&piece), Some(piece.clone()));
        assert_eq!(taker_of(&object("stool/seat"), &Target::Model), None);
    }
}
