//! What the model that is shown is made of: the sign of an occurrence in the list of the parts, what the
//! one that is chosen came from, and each source under the numbers of the whole model. Under them, the
//! models of the folder that place it.

use std::path::PathBuf;

use gpui_design_system::{
    Button, CutText, Icon, Tooltip, Type, hoverable, icon, palette, presence,
};
use gpui_kit::{
    App, Context, Div, EventEmitter, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};
use kassets_core::solids::grouped;

use super::ModelView;
use crate::window::parts::Source;

/// The height of the line of a source, with its buttons.
const LINE: f32 = 26.0;
/// What the two lines of an occurrence take, with the room over them.
pub const OCCURRENCE: f32 = 2.0 + LINE + 17.0;
/// The height of the line of the occurrence that a part is in.
const AROUND_LINE: f32 = 20.0;
/// What that line takes, with the room over it.
pub const AROUND: f32 = 2.0 + AROUND_LINE;
/// How many sources are listed, at most: the others are counted.
const LISTED: usize = 12;

/// The model that a script gives is asked for, in its own tab.
pub struct OpenSource(pub PathBuf);

/// The models of the folder that place the one that is shown, by name with their paths, as the window
/// knows them, and how many it does not know yet: they may be among them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsedBy {
    pub users: Vec<(SharedString, PathBuf)>,
    pub unknown: usize,
}

impl EventEmitter<OpenSource> for ModelView {}

impl ModelView {
    /// What the occurrence that is chosen came from, under its name.
    pub(super) fn occurrence_lines(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let said = self.panel.said().occurrence;
        let is_there = said.is_some();
        if is_there {
            self.occurrence = said;
        }
        let colors = palette(cx);
        let lines = self.occurrence.clone().map(|it| {
            let what = match it.is_line {
                true => "Its line in the script",
                false => "Its model, in its own tab",
            };
            let alone = Button::quiet("part-source-alone", "Alone")
                .tooltip("Only it in the picture, as it is here (O)")
                .on_click(cx.listener(|view, _, _, cx| view.see_alone(cx)));
            let open = Button::quiet("part-source-open", "Open")
                .tooltip(what)
                .on_click(cx.listener(|view, _, window, cx| view.open_source(window, cx)));
            let all = (it.count > 1).then(|| {
                Button::quiet("part-source-all", format!("All {} of them", it.count))
                    .tooltip("Those of the same source, with the same settings")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.choose_source(window, cx);
                    }))
            });
            // It was given none: they are those that its script says.
            let settings = it.settings.unwrap_or("As written".into());
            div()
                .pt(px(2.0))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.mute)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .h(px(LINE))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(CutText::new("part-source-name", it.name)),
                        )
                        .child(alone)
                        .child(open)
                        .children(all),
                )
                .child(CutText::new("part-source-settings", settings))
        });
        let block = div().children(lines);
        // The head leaves 2 px over each of its lines, which would stay under a part that has none of this.
        let there = presence("part-source-there", is_there, block);
        div().mt(px(-2.0)).child(there)
    }

    /// The occurrence that what is chosen is in, under its name, as its row says it: it chooses that one.
    pub(super) fn around_line(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let said = self.panel.said().around;
        let is_there = said.is_some();
        if is_there {
            self.around = said;
        }
        let colors = palette(cx);
        let line = self.around.clone().map(|it| {
            let what = SharedString::from(format!("Choose {}, made by {}", it.name, it.made_by));
            // The source is the last thing that is cut.
            let kept = format!(" · {}", it.source);
            let words = CutText::new("part-around-name", format!("{}{kept}", it.name)).keep(kept);
            let sign = icon(Icon::Lucide("component"))
                .flex_none()
                .size(px(13.0))
                .text_color(colors.faint);
            let line = div()
                .id("part-around")
                .role(Role::Button)
                .aria_label(what.clone())
                .tab_index(0)
                .tooltip(move |_, cx| Tooltip::view(what.clone(), cx))
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(5.0))
                .h(px(AROUND_LINE))
                .px(px(4.0))
                .ml(px(-4.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .focus_visible(|line| line.bg(colors.hover))
                .on_click(cx.listener(|view, _, window, cx| view.choose_around(window, cx)))
                .child(sign)
                .child(div().flex_1().min_w_0().child(words));
            let line = hoverable(line, move |line, hover| {
                line.bg(colors.hover.opacity(hover))
            });
            div()
                .flex()
                .pt(px(2.0))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(colors.mute)
                .child(line)
        });
        let block = div().children(line);
        // As under the lines of an occurrence.
        let there = presence("part-around-there", is_there, block);
        div().mt(px(-2.0)).child(there)
    }

    fn choose_around(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.parts.choose_around();
        // The line goes away, and the keys would go with it.
        self.panel.focus(window, cx);
        self.chose_by_hand(cx);
    }

    /// Opens the model of the source, or goes to its line when it stays in a script.
    fn open_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(source), Some(folder)) = (self.parts.source(), &self.folder) else {
            return;
        };
        let script = folder.root().join(&source.script);
        let Some(line) = source.line else {
            return cx.emit(OpenSource(script));
        };
        self.scripting.seek_line(script, line as usize);
        let by_keys = window.last_input_was_keyboard();
        self.turn_side(true, by_keys, window, cx);
    }

    fn choose_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.parts.choose_source();
        // The button goes away, and the keys would go with it.
        self.panel.focus(window, cx);
        self.chose_by_hand(cx);
    }

    /// `Made of`, under the numbers of the whole model. None for a part, and for a model that is made of
    /// itself alone.
    pub(super) fn made_of(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.panel.said().of?;
        let sources = self.parts.tree().sources();
        if sources.is_empty() {
            return None;
        }
        let colors = palette(cx);
        let title = div()
            .id("made-of")
            .role(Role::Label)
            .aria_label("Made of")
            .pb(px(2.0))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child("Made of")
            .test_support();
        let listed = sources.iter().take(LISTED).enumerate();
        let listed = listed.map(|(at, source)| line_of(at, source, cx));
        let more = sources.get(LISTED..).filter(|more| !more.is_empty());
        let more = more.map(|more| {
            let triangles: usize = more.iter().map(|source| source.in_all).sum();
            let triangles = grouped(triangles as u64);
            let said = format!("And {} more, {triangles} triangles in all", more.len());
            div()
                .id("made-of-more")
                .role(Role::Label)
                .aria_label(said.clone())
                .pt(px(4.0))
                .text_size(px(11.5))
                .text_color(colors.faint)
                .child(said)
                .test_support()
        });
        let block = div()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(14.0))
            .pb(px(10.0));
        Some(block.ui_text().child(title).children(listed).children(more))
    }
}

impl ModelView {
    /// The models that place the one that is shown are these now.
    pub fn is_used_by(&mut self, used_by: UsedBy, cx: &mut Context<Self>) {
        if self.used_by != used_by {
            self.used_by = used_by;
            cx.notify();
        }
    }

    /// `Used by`, under `Made of`: each model that places this one, which it opens. None for a part, and
    /// for a model that nothing that is known places.
    pub(super) fn used_by(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.panel.said().of?;
        let UsedBy { users, unknown } = &self.used_by;
        if users.is_empty() && *unknown == 0 {
            return None;
        }
        let colors = palette(cx);
        let title = div()
            .id("used-by")
            .role(Role::Label)
            .aria_label("Used by")
            .pb(px(2.0))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child("Used by")
            .test_support();
        let lines = users.iter().enumerate().map(|(at, (name, path))| {
            let id = SharedString::from(format!("used-by-{at}"));
            let path = path.clone();
            let line = div()
                .id(id.clone())
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Open {name}")))
                .tab_index(0)
                .flex()
                .items_center()
                .h(px(LINE))
                .px(px(4.0))
                .ml(px(-4.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .text_size(px(12.0))
                .text_color(colors.text)
                .focus_visible(|line| line.bg(colors.hover))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenSource(path.clone()))))
                .child(div().flex_1().min_w_0().child(CutText::new(
                    SharedString::from(format!("{id}-name")),
                    name.clone(),
                )));
            hoverable(line, move |line, hover| {
                line.bg(colors.hover.opacity(hover))
            })
        });
        let lines: Vec<_> = lines.collect();
        let unknown = (*unknown > 0).then(|| {
            let said = match unknown {
                1 => "1 model is not read yet".to_owned(),
                many => format!("{many} models are not read yet"),
            };
            div()
                .id("used-by-unknown")
                .role(Role::Label)
                .aria_label(said.clone())
                .pt(px(4.0))
                .text_size(px(11.5))
                .text_color(colors.faint)
                .child(said)
                .test_support()
        });
        let block = div()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(14.0))
            .pb(px(10.0));
        Some(
            block
                .ui_text()
                .child(title)
                .children(lines)
                .children(unknown),
        )
    }
}

/// A source: its name and how many times it is there, its triangles, then its settings. The keyboard stops
/// on each, or it could not bring them in sight.
fn line_of(at: usize, source: &Source, cx: &App) -> impl IntoElement + use<> {
    let colors = palette(cx);
    let times = match source.times {
        1 => "once".to_owned(),
        times => format!("{times} times"),
    };
    let (once, in_all) = (grouped(source.once as u64), grouped(source.in_all as u64));
    let triangles = match (&source.given_by, source.times) {
        (Some(by), _) => format!("given back by {by}"),
        (None, 1) => format!("{in_all} triangles"),
        (None, _) => format!("{once} triangles, {in_all} in all"),
    };
    let mut whole = format!("{}, {times}, {triangles}", source.name);
    if let Some(settings) = &source.settings {
        whole = format!("{whole}, {settings}");
    }
    let id = |what: &str| SharedString::from(format!("made-of-{at}-{what}"));
    let settings = source.settings.clone();
    let settings = settings.map(|it| CutText::new(id("settings"), it));
    let name = CutText::new(id("name"), source.name.clone());
    div()
        .id(SharedString::from(format!("made-of-{at}")))
        .role(Role::Label)
        .aria_label(whole)
        .tab_index(0)
        .focus_visible(|line| line.bg(colors.hover))
        .py(px(3.0))
        .text_size(px(12.0))
        .line_height(px(17.0))
        .text_color(colors.mute)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().flex_1().min_w_0().text_color(colors.text).child(name))
                .child(div().flex_none().child(times)),
        )
        .child(div().mono(11.5).child(triangles))
        .children(settings)
        .test_support()
}

/// The sign of an occurrence, before its key in the list of the parts.
pub fn sign_of_source(part: usize, source: &Source, cx: &App) -> impl IntoElement + use<> {
    let what = SharedString::from(format!("Made by {}", source.name));
    div()
        .id(("part-source", part))
        .role(Role::Image)
        .aria_label(what.clone())
        .tooltip(move |_, cx| Tooltip::view(what.clone(), cx))
        .flex_none()
        .child(
            icon(Icon::Lucide("component"))
                .size(px(13.0))
                .text_color(palette(cx).faint),
        )
        .test_support()
}
