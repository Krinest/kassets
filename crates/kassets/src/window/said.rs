//! What is said of a model over its picture, or in its place: that it comes, what is missing from
//! it, and why it cannot be shown.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, EmptyState, Icon, ProgressRing, Type, Unfolding, hoverable, icon, palette, space,
    text_region,
};
use gpui_kit::base::SelectableText;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use kassets_core::changes::{Places, Target};
use kassets_core::facts::Facts;
use kassets_core::limits::Measures;
use kassets_core::sizes::Correction;
use kassets_core::{Model as Geometry, ReadError, ReadErrorKind};
use kassets_render::{self as render, Error, Loaded, Unread, Untrusted};
use kassets_script::{Lines, ScriptError, ScriptErrorKind};

use super::card::Ready;
use super::parts::{Tree, last_step};
use super::rows::name_of;
use super::settings::Settings;
use super::trials::Opened;
use super::view::{ModelView, Retry, RunScripts};
use super::zoned::{Apart, Wanted, Zones};
use crate::output::shown;

/// The lines of a notice.
pub const MOST_LINES: usize = 40;

/// The width of a notice: a path is rarely longer.
pub const NOTICE: Pixels = px(320.0);

/// The width of what is wrong in a script, whose sentences are longer.
const WRONG: Pixels = px(420.0);

/// The letters of the name of a folder that a button holds.
const LONGEST_NAME: usize = 40;

const OF_A_SCRIPT: &str = "A script makes its model by running. It reads the files of this folder and \
                           nothing else, writes none, and has no network.";

const LAST: &str = "This is the last model it gave";

const BY_HAND: &str = "It was stopped by hand.";

/// Under what is wrong in a script, while the window is of the program before an update.
pub const BEHIND: &str = "Kassets was updated since this window opened.";

/// A model that was read, and how it is named to the user.
#[derive(Clone)]
pub struct Model {
    pub name: SharedString,
    /// From the opened folder.
    pub file: SharedString,
    pub ready: Ready,
    pub parts: Arc<Tree>,
    pub opened: Arc<Opened>,
    /// Those of its script. None of them for a file.
    pub settings: Arc<Settings>,
    /// The lines of its script that led to each part.
    pub lines: Arc<Lines>,
    pub facts: Arc<Facts>,
    pub measures: Arc<Measures>,
    /// What gave it its size, when it is not the one its file says.
    pub correction: Option<Correction>,
    /// What was read, to give it its zones. None for one that a test made.
    pub read: Option<Loaded>,
    /// Those it has. None as it was read.
    pub zones: Option<Arc<Zones>>,
}

/// What takes the place of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub title: SharedString,
    pub file: SharedString,
    pub why: SharedString,
    pub act: Act,
    /// It is what a script says: it may ask for what a newer Kassets has.
    pub of_script: bool,
}

/// What can be done about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// To read the model again.
    Again,
    /// To say that the scripts of the project may run: which ones it is about, in words too.
    Trust(Untrusted, SharedString),
}

/// What the panel needs of a model, whatever is chosen or looked for in it. The loader makes it in the
/// thread that reads the model: a hand on a setting has the window take one for each value.
#[derive(Clone)]
struct ForPanel {
    parts: Arc<Tree>,
    opened: Arc<Opened>,
    settings: Arc<Settings>,
}

impl ForPanel {
    fn of(name: &SharedString, ready: &render::Ready) -> Self {
        let parts = Tree::of(name, &ready.facts).with_all_found();
        let opened = Opened::of(ready.places.clone(), &ready.facts, &parts);
        Self {
            parts: Arc::new(parts),
            opened: Arc::new(opened),
            settings: Arc::new(Settings::of(&ready.script)),
        }
    }
}

/// The same for the loader, under the name that the list gives to the file.
pub fn lay_out(ready: &render::Ready, path: &Path) -> render::LaidOut {
    let laid = ForPanel::of(&name_of(path).into(), ready);
    render::LaidOut {
        // The settings are few beside the parts.
        bytes: (laid.parts.bytes() + laid.opened.bytes()) as u64,
        what: Arc::new(laid),
    }
}

impl Model {
    pub fn of(name: SharedString, file: SharedString, loaded: Loaded) -> Self {
        let laid = loaded.laid_out.clone();
        let laid = laid.and_then(|laid| laid.what.downcast::<ForPanel>().ok());
        // Under another name, or from a loader that was not told how, it is made here.
        let laid = match laid.filter(|laid| laid.parts.is_called(&name)) {
            Some(laid) => ForPanel::clone(&laid),
            None => ForPanel::of(&name, &loaded),
        };
        // One that comes back was judged already.
        let judged = loaded.judged();
        let (facts, measures) =
            judged.unwrap_or_else(|| (loaded.facts.clone(), loaded.measures.clone()));
        Self {
            name,
            file,
            facts,
            measures,
            correction: loaded.correction.clone(),
            settings: laid.settings,
            lines: loaded.script.lines.clone(),
            read: Some(loaded.clone()),
            zones: None,
            ready: Arc::new(loaded),
            parts: laid.parts,
            opened: laid.opened,
        }
    }

    /// So many times the size its file says.
    pub fn factor(&self) -> f64 {
        let correction = self.correction.as_ref();
        correction.map_or(1.0, |correction| correction.factor)
    }

    /// The same number is the same model, already sent.
    pub fn id(&self) -> u64 {
        (*self.ready).as_ref().id
    }

    /// The project asks how far its pieces are from each other, and that is not measured yet: it was
    /// left for when nothing moves.
    pub fn waits_for_gaps(&self) -> bool {
        let read = self.read.as_ref();
        // Those of a model that is judged come with the rest.
        let waits = read.is_some_and(|read| read.gaps_wait && read.judging.is_none());
        waits && !self.measures.is_measured_apart()
    }

    /// Only what its picture needs was counted of it: what is checked of it, its measures and its gaps come
    /// once nothing moves.
    pub fn waits_for_facts(&self) -> bool {
        let read = self.read.as_ref();
        read.is_some_and(|read| read.judging.is_some() && Arc::ptr_eq(&read.facts, &self.facts))
    }

    /// The same number is the same reading, whatever zones it has.
    pub fn read_id(&self) -> u64 {
        let zones = self.zones.as_ref();
        zones.map_or_else(|| self.id(), |zones| zones.read)
    }

    /// The zones it was given.
    pub fn wanted(&self) -> Wanted {
        let zones = self.zones.as_ref();
        zones.map(|zones| zones.wanted.clone()).unwrap_or_default()
    }

    /// Without any zone.
    pub fn as_read(&self) -> Option<Self> {
        let loaded = self.read.clone()?;
        Some(Self::of(self.name.clone(), self.file.clone(), loaded))
    }

    /// With the zones that `zoned` has, which were `looked` for.
    pub fn with_zones(
        &self,
        zoned: &Geometry,
        prepared: Apart,
        (zones, looked): (Zones, Vec<Target>),
    ) -> Self {
        let places = Arc::new(Places::of(zoned));
        let parts = Tree::with_zones(&self.name, &self.facts, zoned).with_all_found();
        let opened = Opened::of(places, &self.facts, &parts).with_zones(looked);
        Self {
            ready: Arc::new(prepared),
            parts: Arc::new(parts),
            opened: Arc::new(opened),
            zones: Some(Arc::new(zones)),
            ..self.clone()
        }
    }
}

/// The textures of a model that are not there.
pub fn missing(facts: &Facts) -> impl Iterator<Item = &str> {
    let missing = facts.textures.iter().filter(|it| it.source == "missing");
    missing.map(|texture| texture.named.as_deref().unwrap_or(&texture.name))
}

/// Why a script does not give its model any more, over the last one it gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    pub title: SharedString,
    /// The script that is wrong, from the root of the project.
    pub file: PathBuf,
    pub line: Option<u32>,
    /// The two, as they are read.
    pub place: SharedString,
    pub what: SharedString,
    /// The key of the piece that does not take what is tried on it.
    pub piece: Option<SharedString>,
}

impl Wrong {
    /// `path` is the script that was run: the mistake may be in another one, which it asked for.
    pub fn of(path: &Path, error: &ScriptError) -> Self {
        let file = shown(&error.file.to_string_lossy());
        let own = path.ends_with(&error.file);
        let piece = error.placed.as_deref();
        let piece = piece.filter(|_| error.kind != ScriptErrorKind::Stopped);
        let stops = match (error.kind, error.line, piece) {
            (ScriptErrorKind::Stopped, ..) => "Stopped".to_owned(),
            (_, _, Some(piece)) => format!("{} is not made with this", last_step(piece)),
            (_, Some(line), None) if own => format!("Line {line} stops the script"),
            (_, Some(line), None) => {
                let name = error.file.file_name().unwrap_or_default();
                let name = shown(&name.to_string_lossy());
                format!("Line {line} of {name} stops the script")
            }
            (_, None, None) => "The script does not give its model".to_owned(),
        };
        Self {
            title: format!("{stops}: this is the last model it gave").into(),
            file: error.file.clone(),
            line: error.line,
            place: match error.line {
                Some(line) => format!("{file}:{line}").into(),
                None => file.into(),
            },
            what: match error.kind {
                ScriptErrorKind::Stopped => BY_HAND.into(),
                _ => sentence(&error.what).into(),
            },
            piece: piece.map(|piece| piece.to_owned().into()),
        }
    }
}

impl Page {
    /// Why there is no model of a file, `file` from the opened folder.
    pub fn of_error(name: &str, path: &Path, file: SharedString, error: &Unread) -> Self {
        match error {
            Unread::File(error) => Self::unreadable(name, file, error),
            Unread::Script(error) => Self::of_script(name, path, file, error),
            Unread::Untrusted(project) => Self::untrusted(path, file, project),
        }
    }

    fn of_script(name: &str, path: &Path, file: SharedString, error: &ScriptError) -> Self {
        let what = sentence(&error.what);
        Self {
            title: format!("{name} cannot be read").into(),
            file: match path.ends_with(&error.file) {
                true => file,
                false => shown(&error.file.to_string_lossy()).into(),
            },
            why: match (error.kind, error.line) {
                (ScriptErrorKind::Stopped, _) => BY_HAND.into(),
                (_, Some(line)) => format!("Line {line}: {what}").into(),
                (_, None) => what.into(),
            },
            act: Act::Again,
            of_script: true,
        }
    }

    /// Asks before a script runs, or says why it cannot be asked.
    fn untrusted(path: &Path, file: SharedString, project: &Untrusted) -> Self {
        let name = shown(&path.file_name().unwrap_or_default().to_string_lossy());
        let why = project.why.as_deref().map(sentence);
        if !project.can_be_trusted() {
            return Self {
                title: format!("{name} is not run").into(),
                file,
                why: why.unwrap_or_default().into(),
                act: Act::Again,
                of_script: false,
            };
        }
        // The project may be above the folder that is opened.
        let root = &project.root;
        let all = match root.join(&*file) == path {
            true => "And all those of this folder".to_owned(),
            false => format!("And all those of {}", shown(&root.to_string_lossy())),
        };
        Self {
            title: format!("Run {name}?").into(),
            file,
            why: match why {
                None => OF_A_SCRIPT.into(),
                Some(why) => format!("{OF_A_SCRIPT} {why} A yes begins a new one.").into(),
            },
            act: Act::Trust(project.clone(), all.into()),
            of_script: false,
        }
    }

    /// Why a model cannot be read, in the words of its reader, and what to do about it.
    pub fn unreadable(name: &str, file: SharedString, error: &ReadError) -> Self {
        let what = match error.place.as_str() {
            "" => sentence(&error.what),
            place => format!("{}: {}.", shown(place), shown(&error.what)),
        };
        let advice = if error.is_not_downloaded() {
            "What is here only says where it is: download it, then try again."
        } else {
            match error.kind {
                ReadErrorKind::Unreadable => {
                    "Check that it is there and that you may read it, then try again."
                }
                ReadErrorKind::Damaged => "Copy it again, or export it again.",
                ReadErrorKind::NotRead => "Export it again, as GLB or FBX.",
                ReadErrorKind::Outside => "Open a folder that holds all the files of the model.",
                ReadErrorKind::TooLarge => "Make it simpler, or cut it in several models.",
            }
        };
        Self {
            title: format!("{name} cannot be read").into(),
            file,
            why: format!("{what} {advice}").into(),
            act: Act::Again,
            of_script: false,
        }
    }

    /// There is no triangle in it.
    pub fn nothing(model: &Model) -> Self {
        Self {
            title: format!("{} shows nothing", model.name).into(),
            file: model.file.clone(),
            why: "There is no surface in this file. Export it again with its meshes.".into(),
            act: Act::Again,
            of_script: false,
        }
    }

    /// The model is good, but the graphics card does not show it.
    pub fn not_drawn(model: &Model, reason: &str, is_memory: bool) -> Self {
        let advice = match is_memory {
            true => " Close what else uses the graphics card, then try again.",
            false => "",
        };
        Self {
            title: format!("{} cannot be drawn", model.name).into(),
            file: model.file.clone(),
            why: format!("{}{advice}", sentence(reason)).into(),
            act: Act::Again,
            of_script: false,
        }
    }

    pub fn of_device(model: &Model, error: &Error) -> Self {
        let is_memory = matches!(error, Error::Memory(_));
        if let Some(whole) = error.whole() {
            // Too long for the window. With nowhere to say it, the page still says the cause.
            let _ = writeln!(io::stderr(), "{whole}");
        }
        Self::not_drawn(model, &error.to_string(), is_memory)
    }
}

/// A message, with its capital.
pub fn headed(what: &str) -> String {
    let what = shown(what);
    let mut letters = what.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// The same, with its full stop.
pub fn sentence(what: &str) -> String {
    let mut whole = headed(what);
    if !whole.ends_with(['.', '!', '?', '…']) {
        whole.push('.');
    }
    whole
}

/// The page, over the whole of the picture. `can_read` when it is about a script whose text is not
/// beside, `is_told` when what is wrong is said at the foot of that text, and `is_behind` when
/// Kassets was updated under the window.
pub fn page(
    page: &Page,
    (can_read, is_told, is_behind): (bool, bool, bool),
    cx: &mut Context<ModelView>,
) -> impl IntoElement + use<> {
    let (glyph, button) = match &page.act {
        Act::Again => {
            let again = Button::secondary("read-again", "Try again");
            let again = again.on_click(cx.listener(|_, _, _, cx| cx.emit(Retry)));
            (Icon::Warning, again)
        }
        Act::Trust(project, all) => {
            let name = project.root.file_name().unwrap_or_default();
            let mut name = shown(&name.to_string_lossy());
            if let Some((at, _)) = name.char_indices().nth(LONGEST_NAME) {
                name.truncate(at);
                name.push('…');
            }
            let project = project.clone();
            let run = Button::primary("run-scripts", format!("Run the scripts of {name}"))
                .tooltip(all.clone())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(RunScripts(project.clone()))));
            (Icon::Lucide("code"), run)
        }
    };
    let said = EmptyState::new("not-shown", glyph, page.title.clone())
        .line(page.file.clone())
        .action(button);
    // Under its sentence, in the same line: a page has two at most.
    let said = match (is_told, is_behind && page.of_script) {
        (true, _) => said,
        (false, true) => said.line(format!("{}\n{BEHIND}", page.why)),
        (false, false) => said.line(page.why.clone()),
    };
    let said = match can_read {
        true => said.action(
            Button::secondary("read-it", "Read it")
                .tooltip("Its text, without running it (Ctrl E)")
                .on_click(cx.listener(|view, _, window, cx| view.turn_over(window, cx))),
        ),
        false => said,
    };
    let said = match page.act {
        // What is wrong is passed on, or looked up.
        Act::Again => said.selectable(),
        Act::Trust(..) => said,
    };
    let place = div().absolute().inset_0();
    place.bg(palette(cx).bg).child(said)
}

/// The card of the mockup that floats over a picture.
pub fn floating(cx: &App) -> gpui_kit::Div {
    let colors = palette(cx);
    div()
        .flex()
        .gap(px(9.0))
        .rounded(radius::CARD)
        .border_1()
        .border_color(colors.line2)
        .bg(colors.card)
        .ui_text()
        .text_size(px(12.5))
        .text_color(colors.text)
}

/// Says that a model comes: at the bottom of the picture that is there, or in the middle of
/// nothing.
pub fn coming(name: &SharedString, is_over_a_picture: bool, cx: &App) -> impl IntoElement {
    div()
        .id("coming")
        .absolute()
        .inset_0()
        .p(space::LG)
        .flex()
        .justify_center()
        .map(|around| match is_over_a_picture {
            true => around.items_end(),
            false => around.items_center(),
        })
        .child(
            floating(cx)
                .items_center()
                .max_w_full()
                .h(px(34.0))
                .pl(px(10.0))
                .pr(px(13.0))
                .child(ProgressRing::unknown("coming-ring").label(format!("Opening {name}")))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(name.clone()),
                ),
        )
        .test_support()
}

/// Says over its picture that the file of a model is not there any more.
pub fn gone(name: &SharedString, cx: &App) -> impl IntoElement {
    let said = format!("{name} is not there any more. It is shown again when it comes back.");
    let mark = icon(Icon::Warning)
        .flex_none()
        .size(px(13.0))
        .text_color(palette(cx).wait);
    div()
        .id("gone")
        .absolute()
        .inset_0()
        .p(space::LG)
        .flex()
        .justify_center()
        .items_end()
        .child(
            floating(cx)
                .items_center()
                .max_w_full()
                .h(px(34.0))
                .px(px(13.0))
                .child(mark)
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(said),
                ),
        )
        .test_support()
}

/// A card over the picture whose title unfolds what is under it.
pub fn unfolding<B: IntoElement>(
    id: &'static str,
    width: Pixels,
    title: SharedString,
    body: B,
    is_open: bool,
    on_unfold: fn(&mut ModelView, bool, &mut Context<ModelView>),
    cx: &mut Context<ModelView>,
) -> impl IntoElement + use<B> {
    let colors = palette(cx);
    let view = cx.entity();
    let line = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            icon(Icon::Warning)
                .flex_none()
                .size(px(13.0))
                .text_color(colors.wait),
        )
        .child(title.clone());
    let lines = Unfolding::new(id, is_open)
        .label(title)
        .line(line)
        .body(body)
        .on_toggle(move |is_open, _, cx| view.update(cx, |view, cx| on_unfold(view, is_open, cx)));
    floating(cx)
        .w(width)
        .max_w_full()
        .p(px(3.0))
        // What is done on it is not done on the picture.
        .occlude()
        .child(lines)
}

/// Says that the model is the last one its script gave, beside the text that says why.
pub fn last_model(cx: &mut Context<ModelView>) -> impl IntoElement + use<> {
    let colors = palette(cx);
    let mark = icon(Icon::Warning).flex_none().size(px(13.0));
    let next = icon(Icon::Next).flex_none().size(px(12.0));
    let line = div()
        .id("last-model")
        .role(Role::Button)
        .aria_label(format!("{LAST}. Go to what is wrong"))
        .tab_index(0)
        .flex()
        .items_center()
        .gap(space::SM)
        .h(px(30.0))
        .px(space::SM)
        .rounded(radius::LIST_ROW)
        .cursor_pointer()
        .focus_visible(|line| line.bg(colors.hover))
        .on_click(cx.listener(|view, _, window, cx| view.go_to_wrong(window, cx)))
        .child(mark.text_color(colors.wait))
        .child(div().min_w_0().child(LAST))
        .child(next.text_color(colors.faint));
    let line = hoverable(line, move |line, hover| {
        line.bg(colors.hover.opacity(hover))
    });
    floating(cx)
        .p(px(1.0))
        // What is done on it is not done on the picture.
        .occlude()
        .child(line)
}

/// The script that is wrong and its line, which are gone to.
fn place(wrong: &Wrong, cx: &mut Context<ModelView>) -> impl IntoElement + use<> {
    let colors = palette(cx);
    let place = div()
        .id("wrong-place")
        .role(Role::Button)
        .aria_label(format!("Go to {}", wrong.place))
        .tab_index(0)
        .px(px(5.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .focus_visible(|place| place.bg(colors.hover))
        .on_click(cx.listener(|view, _, window, cx| view.go_to_wrong(window, cx)))
        .mono(11.5)
        .child(wrong.place.clone());
    let place = hoverable(place, move |place, hover| {
        place.bg(colors.hover.opacity(hover))
    });
    // As wide as its words, which begin where those under them do.
    div().flex().ml(px(-5.0)).child(place)
}

/// The sentence under what is wrong in a script, once Kassets was updated under the window.
pub fn behind(id: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(BEHIND)
        .text_size(px(12.0))
        .line_height(px(17.0))
        .text_color(palette(cx).faint)
        .child(BEHIND)
        .test_support()
}

/// Why a script gives no model any more, over the last one: its line, then what is wrong there, to be
/// copied.
pub fn wrong(
    wrong: &Wrong,
    (is_open, is_behind): (bool, bool),
    on_unfold: fn(&mut ModelView, bool, &mut Context<ModelView>),
    cx: &mut Context<ModelView>,
) -> impl IntoElement + use<> {
    let colors = palette(cx);
    let view = cx.entity();
    let text = SelectableText::new("wrong-text", wrong.what.clone()).selection_color(colors.sel);
    let body = div()
        .id("wrong-lines")
        .flex()
        .flex_col()
        .gap(space::XS)
        .pr(space::SM)
        .max_h(px(240.0))
        .overflow_y_scroll()
        .child(place(wrong, cx))
        .child(
            text_region("wrong-what")
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.mute)
                .child(text),
        )
        .children(is_behind.then(|| behind("wrong-behind", cx)))
        .children(wrong.piece.clone().map(|piece| {
            let button = Button::secondary("wrong-as-placed", "As placed")
                .tooltip("Nothing is tried on it any more. Ctrl Z brings it back")
                .on_click(cx.listener(move |view, _, _, cx| view.as_placed(&piece, cx)));
            div().flex().child(button)
        }));
    let mark = icon(Icon::Warning).flex_none().size(px(13.0));
    let title = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(mark.text_color(colors.wait))
        .child(div().min_w_0().child(wrong.title.clone()));
    let lines = Unfolding::new("wrong", is_open)
        .label(wrong.title.clone())
        .line(title)
        .body(body)
        .on_toggle(move |is_open, _, cx| view.update(cx, |view, cx| on_unfold(view, is_open, cx)));
    floating(cx)
        .w(WRONG)
        .max_w_full()
        .p(px(3.0))
        // What is done on it is not done on the picture.
        .occlude()
        .child(lines)
}

#[cfg(test)]
mod tests;
