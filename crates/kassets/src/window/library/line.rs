//! The line over the view: the name, the folder and the category of what is chosen, or how many
//! are. It is where the category and the star are changed, and the panel of the view opened and closed,
//! in the library and in the tab of a model.

use std::path::Path;

use gpui_design_system::color::mix;
use gpui_design_system::{
    Badge, Button, CutText, Icon, Select, Toast, Type, changed, enter, palette, presence_of,
    pressable, toast,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    div, px,
};
use kassets_core::solids::{Detail, grouped};

use super::{Library, text};
use crate::window::rows::Row;
use crate::window::widths;

/// Its height, the line under it being its last pixel.
const HEIGHT: f32 = 46.0;

/// The same for every category: nothing moves when another model is chosen.
const CATEGORY: f32 = 170.0;

impl Library {
    /// Those the line is about, by their numbers.
    fn on_line(&self) -> Vec<usize> {
        let models = match self.tabs.model() {
            // None as long as the list is not there.
            Some(row) => self.rows.number_of(&row.place).into_iter().collect(),
            None => self.rows.chosen_numbers(),
        };
        // None when its file is gone, or is an export.
        self.rows.there(models)
    }

    /// The same, but for those that the search hides: nothing is changed out of sight.
    pub(super) fn changeable(&self) -> Vec<usize> {
        match self.tabs.is_library() && self.rows.chosen_index().is_none() {
            true => Vec::new(),
            false => self.on_line(),
        }
    }

    /// All of them become favourites, or no longer are when they all were. Also those that the list
    /// does not show: it is said here what they are. Whether there is one.
    pub(super) fn turn_star(&mut self, cx: &mut Context<Self>) -> bool {
        let models = self.on_line();
        let is_there = !models.is_empty();
        let are_favourites = !self.rows.are_favourites(&models);
        self.favour(models, are_favourites, cx);
        is_there
    }

    pub(super) fn line(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let models = self.on_line();
        let row = self.wanted().cloned();
        let row = row.as_ref();
        // The picture and the panel are of the one before until the next one is made: so is its name.
        let before = self.view.read(cx).name_before().cloned();
        let title = row.map(|row| match models.len() {
            0 | 1 => before.unwrap_or_else(|| row.name.clone()),
            many => format!("{} models", grouped(many as u64)).into(),
        });
        let title = title.unwrap_or_default();
        let one = row.filter(|_| models.len() < 2);
        let shown = changed(&ElementId::from("line-name"), &title, window, cx);
        let is_lost = one.is_some_and(|row| self.moving.has(&row.place.path) && self.is_lost(row));
        let name = div()
            .when(is_lost, Styled::line_through)
            .opacity(shown)
            .text_size(px(13.5))
            .line_height(px(18.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(CutText::new("line-name", title));
        let variants = one.and_then(|row| self.variant_pill(&row.place.path, window, cx));
        let size = one.and_then(|row| self.size_pill(row, window, cx));
        let category = match models.is_empty() {
            true => None,
            false => self.category(&models, cx),
        };
        let star = (!models.is_empty()).then(|| {
            let is_on = self.rows.are_favourites(&models);
            let glyph = if is_on { "star-fill" } else { "star" };
            Button::choice("favourite", "Favourite", is_on)
                .ghost()
                .icon_only(true)
                .leading(Icon::Lucide(glyph))
                .tooltip("Favourite (F)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.turn_star(cx);
                }))
        });
        let path = one.map(|row| row.place.path.clone());
        let export = path.and_then(|path| self.export_pill(&path));
        let view = self.view.read(cx);
        // The control is with the numbers of the model, which are not always there.
        let is_light = one.is_some() && view.detail() == Detail::Light;
        let light = presence_of(
            "line-light-there",
            is_light.then(|| "Light detail".into()),
            move |words: SharedString| {
                let line = div().id("line-light").role(Role::Label);
                line.aria_label(words.clone())
                    .flex_none()
                    .whitespace_nowrap()
                    .text_size(px(11.5))
                    .line_height(px(15.0))
                    .text_color(colors.wait)
                    .child(words)
                    .test_support()
                    .into_any_element()
            },
        );
        let (has_panel, can_turn) = (view.has_panel(), view.can_turn_panel());
        // The panel says it once it is there.
        let to_know = if has_panel { 0 } else { view.to_know() };
        let label = match to_know {
            0 => "Show the panel".to_owned(),
            1 => "Show the panel, 1 thing to know".to_owned(),
            many => format!("Show the panel, {} things to know", grouped(many as u64)),
        };
        // Right over the corner of the panel: the hand that closed it finds it again.
        let panel = Button::choice("panel-button", label, has_panel)
            .ghost()
            .icon_only(true)
            .leading(Icon::Lucide("panel-right"))
            .tooltip("Panel (P)")
            .disabled(!can_turn)
            .on_click(cx.listener(|this, _, _, cx| {
                this.view.update(cx, |view, cx| {
                    let is_there = view.has_panel();
                    view.turn_panel(!is_there, cx);
                });
            }));
        let panel = match to_know {
            0 => panel,
            many => panel.badge(Badge::count(many)),
        };
        div()
            .flex_none()
            .h(px(HEIGHT))
            // Messages are over the picture, not over what acts on the model.
            .child(toast::uncovered("line-uncovered"))
            .flex()
            .items_center()
            .gap(px(12.0))
            .pl(px(16.0))
            .pr(px(9.0))
            .bg(colors.bg)
            .border_b_1()
            .border_color(colors.line)
            .ui_text()
            .text_color(colors.text)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(name)
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(div().min_w_0().child(self.folder_line(one, cx)))
                            .child(light),
                    ),
            )
            .children(variants)
            .children(size)
            .children(category)
            .children(star)
            .children(export)
            .child(panel)
    }

    /// How wide the line is.
    pub(super) fn line_width(&self, window: &Window) -> f32 {
        let whole = f32::from(window.viewport_size().width);
        if !self.tabs.is_library() {
            return whole;
        }
        let room = whole - widths::column(whole);
        room - self.widths.in_window(room)
    }

    /// The folder of a model. A click copies its path.
    fn folder_line(&self, row: Option<&Row>, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        if row.is_some_and(|row| self.is_lost(row)) {
            let said = div()
                .id("line-lost")
                .ui_text()
                .text_size(px(12.0))
                .line_height(px(15.0))
                .text_color(colors.wait)
                .child("Not in the folder any more")
                .test_support();
            return enter("line-lost-said", 0, said).into_any_element();
        }
        let path = row.and_then(|row| row.place.path.parent());
        let path = path.map(|path| path.to_string_lossy().into_owned());
        let folder = row.map(|row| {
            // Directly in the opened folder: that one has a name too.
            let root = || row.place.path.parent().unwrap_or(Path::new(""));
            let root = || text(root().file_name().map_or(root(), Path::new));
            row.folder.clone().unwrap_or_else(root)
        });
        presence_of("line-folder-there", folder, move |folder: SharedString| {
            let button = div()
                .id("line-folder")
                .role(Role::Button)
                .aria_label(format!("Copy the path of {folder}"))
                .min_w_0()
                .cursor_pointer()
                .mono(11.0)
                .line_height(px(15.0))
                .on_click(move |_, _, cx| {
                    // It is on its way out when there is none.
                    if let Some(path) = &path {
                        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                        let copied = Toast::success("Path of the folder copied");
                        toast(copied.keyed("copied"), cx);
                    }
                });
            let button = pressable(button, move |button, hover, pressed| {
                button
                    .text_color(mix(colors.faint, colors.text, hover.max(pressed)))
                    .child(CutText::new("line-folder-name", folder))
            });
            // No wider than what it says.
            div().flex().child(button).into_any_element()
        })
        .into_any_element()
    }

    /// None as long as the categories are not known.
    fn category(&self, models: &[usize], cx: &mut Context<Self>) -> Option<AnyElement> {
        let said = self.filing.say(models)?;
        let (library, adding) = (cx.weak_entity(), cx.weak_entity());
        let select = Select::new("category", said.options, said.at.unwrap_or_default())
            .compact()
            .width(px(CATEGORY))
            .searchable("Find or add a category")
            .opened_by(&self.filing.opener)
            .disabled(self.changeable().is_empty())
            .on_choose(move |index, window, cx| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |this, cx| this.move_to_offered(index, window, cx));
            })
            .on_add(move |name, window, cx| {
                let _ = adding.update(cx, |this, cx| this.move_to(name.to_string(), window, cx));
                Ok(())
            });
        let select = match said.at {
            Some(_) => select,
            None => select.mixed(said.word),
        };
        let select = div().flex_none().child(select);
        Some(enter("category-known", 0, select).into_any_element())
    }
}
