//! What is said of a model over its picture, or in its place: that it comes, what is missing from
//! it, and why it cannot be shown.

use std::sync::Arc;

use gpui_design_system::theme::radius;
use gpui_design_system::{
    Button, EmptyState, Icon, ProgressRing, Type, Unfolding, icon, palette, space,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use kassets_core::facts::Facts;
use kassets_core::{Finding, FindingKind, ReadError, ReadErrorKind};
use kassets_render::{Error, Loaded, Unread};

use super::card::Ready;
use super::parts::Tree;
use super::trials::Opened;
use super::view::{ModelView, Retry};
use crate::output::shown;

/// The lines of a notice. `ka inspect` lists everything.
pub const MOST_LINES: usize = 40;

/// The width of a notice: a path is rarely longer.
const NOTICE: Pixels = px(320.0);

/// A model that was read, and how it is named to the user.
#[derive(Clone)]
pub struct Model {
    pub name: SharedString,
    /// From the opened folder.
    pub file: SharedString,
    pub ready: Ready,
    pub parts: Arc<Tree>,
    pub opened: Arc<Opened>,
    pub notice: Option<Arc<Notice>>,
}

/// What there is to know of a model that is shown anyway.
#[derive(Debug, PartialEq)]
pub struct Notice {
    pub title: SharedString,
    /// The textures that are not there, as the model names them.
    pub paths: Vec<SharedString>,
    /// Whole sentences.
    pub sentences: Vec<SharedString>,
}

/// What takes the place of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub title: SharedString,
    pub file: SharedString,
    pub why: SharedString,
}

impl Model {
    pub fn of(name: SharedString, file: SharedString, loaded: Loaded) -> Self {
        let notice = Notice::of(&loaded.facts, &loaded.prepared.findings);
        let parts = Tree::of(&name, &loaded.facts);
        let opened = Opened::of(loaded.places.clone(), &loaded.facts);
        Self {
            name,
            file,
            notice: notice.map(Arc::new),
            ready: Arc::new(loaded),
            parts: Arc::new(parts),
            opened: Arc::new(opened),
        }
    }

    /// The same number is the same model, already sent.
    pub fn id(&self) -> u64 {
        (*self.ready).as_ref().id
    }
}

/// The textures of a model that are not there.
pub fn missing(facts: &Facts) -> impl Iterator<Item = &str> {
    let missing = facts.textures.iter().filter(|it| it.source == "missing");
    missing.map(|texture| texture.named.as_deref().unwrap_or(&texture.name))
}

impl Notice {
    /// None when there is nothing to say.
    fn of(facts: &Facts, prepared: &[Finding]) -> Option<Self> {
        let lost = missing(facts).count();
        // Its path is there already. One that Git LFS left out has something to do about it.
        let is_listed = |finding: &Finding| {
            let is_lost = finding.kind == FindingKind::NotFound;
            is_lost && lost > 0 && !finding.is_not_downloaded()
        };
        let findings = facts.findings.iter().chain(prepared);
        let findings: Vec<_> = findings.filter(|finding| !is_listed(finding)).collect();
        let title = match (lost, findings.len()) {
            (0, 0) => return None,
            (0, 1) => "1 warning".to_owned(),
            (0, many) => format!("{many} warnings"),
            (1, _) => "1 texture not found".to_owned(),
            (many, _) => format!("{many} textures not found"),
        };
        // There may be a hundred thousand of them, and this is the thread of the interface.
        let paths = missing(facts).take(MOST_LINES);
        let paths: Vec<SharedString> = paths.map(|path| shown(path).into()).collect();
        let few = findings.iter().take(MOST_LINES - paths.len());
        let mut sentences: Vec<SharedString> = few
            .map(|finding| {
                let what = sentence(&finding.what);
                match finding.count {
                    1 => what.into(),
                    many => format!("{what} ({many} times)").into(),
                }
            })
            .collect();
        let more = lost + findings.len() - paths.len() - sentences.len();
        if more > 0 {
            sentences.push(format!("And {more} more, which `ka inspect` lists.").into());
        }
        Some(Self {
            title: title.into(),
            paths,
            sentences,
        })
    }
}

/// Why a script does not give its model any more, over the last one it gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    pub title: SharedString,
    pub what: SharedString,
}

impl Page {
    pub fn of_error(name: &str, file: SharedString, error: &Unread) -> Self {
        match error {
            Unread::File(error) => Self::unreadable(name, file, error),
            other => Self {
                title: format!("{name} cannot be read").into(),
                file,
                why: sentence(&other.to_string()).into(),
            },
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
        }
    }

    /// There is no triangle in it.
    pub fn nothing(model: &Model) -> Self {
        Self {
            title: format!("{} shows nothing", model.name).into(),
            file: model.file.clone(),
            why: "There is no surface in this file. Export it again with its meshes.".into(),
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
        }
    }

    pub fn of_device(model: &Model, error: &Error) -> Self {
        let is_memory = matches!(error, Error::Memory(_));
        Self::not_drawn(model, &error.to_string(), is_memory)
    }
}

/// A message, with its capital and its full stop.
pub fn sentence(what: &str) -> String {
    let what = shown(what);
    let mut letters = what.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let mut whole: String = first.chain(letters).collect();
    if !whole.ends_with(['.', '!', '?', '…']) {
        whole.push('.');
    }
    whole
}

/// The page, over the whole of the picture.
pub fn page(page: &Page, cx: &mut Context<ModelView>) -> impl IntoElement {
    let again = Button::secondary("read-again", "Try again");
    div().absolute().inset_0().bg(palette(cx).bg).child(
        EmptyState::new("not-shown", Icon::Warning, page.title.clone())
            .line(page.file.clone())
            .line(page.why.clone())
            .action(again.on_click(cx.listener(|_, _, _, cx| cx.emit(Retry)))),
    )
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

/// A notice, folded or not. `id` names it, and its lines are `<id>-lines`.
pub fn notice(
    id: &'static str,
    notice: &Notice,
    is_open: bool,
    on_unfold: fn(&mut ModelView, bool, &mut Context<ModelView>),
    cx: &mut Context<ModelView>,
) -> impl IntoElement + use<> {
    let colors = palette(cx);
    let view = cx.entity();
    let paths = notice
        .paths
        .iter()
        .map(|path| div().mono(11.5).text_color(colors.text).child(path.clone()));
    let sentences = notice.sentences.iter().map(|what| {
        div()
            .text_size(px(12.0))
            .line_height(px(17.0))
            .text_color(colors.mute)
            .child(what.clone())
    });
    let body = div()
        .id(SharedString::from(format!("{id}-lines")))
        .flex()
        .flex_col()
        .gap(space::XS)
        .max_h(px(240.0))
        .overflow_y_scroll()
        .children(paths)
        .children(sentences);
    let title = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            icon(Icon::Warning)
                .flex_none()
                .size(px(13.0))
                .text_color(colors.wait),
        )
        .child(notice.title.clone());
    let lines = Unfolding::new(id, is_open)
        .label(notice.title.clone())
        .line(title)
        .body(body.pr(space::SM))
        .on_toggle(move |is_open, _, cx| view.update(cx, |view, cx| on_unfold(view, is_open, cx)));
    floating(cx)
        .w(NOTICE)
        .p(px(3.0))
        // What is done on it is not done on the picture.
        .occlude()
        .child(lines)
}

#[cfg(test)]
mod tests;
