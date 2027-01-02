//! The line over the view: the name, the folder and the category of what is chosen, or how many
//! are. It is where the category and the star are changed, and the panel of the view opened and closed,
//! in the library and in the tab of a model.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_design_system::color::mix;
use gpui_design_system::motion::PANEL;
use gpui_design_system::typography::MONO;
use gpui_design_system::{
    Badge, Button, CutText, Icon, ListAnchor, Select, Toast, Type, changed, enter, fade, look,
    palette, presence_of, pressable, toast,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, AppContext, ClipboardItem, Context, ElementId, Entity, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement,
    Styled, TestSupportExt, TextRun, Window, black, div, font, px,
};
use kassets_core::sizes::Correction;
use kassets_core::solids::{Detail, grouped};

use super::filing::Said;
use super::variants::LONGEST;
use super::{Library, text};
use crate::window::bar::Does;
use crate::window::rows::Row;
use crate::window::view::{Line, More};
use crate::window::widths;

/// Its height, the line under it being its last pixel.
const HEIGHT: f32 = 46.0;

/// The same for every category: nothing moves when another model is chosen.
const CATEGORY: f32 = 170.0;

/// The button of its menu. A line of it is this and what it stands for.
const MORE: &str = "line-more";
/// What the name keeps before anything goes into the menu.
const NAME: f32 = 120.0;
/// Before the name and after the last button.
const PADDING: f32 = 16.0 + 9.0;
const GAP: f32 = 12.0;
/// Under this width the buttons at its end are closer.
const TIGHT: f32 = 300.0;
const TIGHT_GAP: f32 = 2.0;
/// Beside the words of a pill: the dot of a variant that is changed, the chevron, the icon of `Export`,
/// each with its gap.
const DOT: f32 = 6.0 + 6.0;
const CHEVRON: f32 = 6.0 + 10.0;
const UPLOAD: f32 = 12.0 + 6.0;
/// The size of the words of the pills.
const PILL_TEXT: f32 = 11.5;
const NOT_IN_LIST: &str = "Not in the list";

/// What goes into the menu when the line has no room for it, first to last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goes {
    Category,
    Size,
    Variant,
}

const FOLDS: [Goes; 3] = [Goes::Category, Goes::Size, Goes::Variant];

impl Goes {
    /// What it slides by.
    fn fade(self) -> &'static str {
        match self {
            Self::Category => "line-fold-category",
            Self::Size => "line-fold-size",
            Self::Variant => "line-fold-variant",
        }
    }
}

/// What the line has, as wide as each is drawn there, whether it is there or in the menu: what is
/// counted never depends on what went, so that a width at the limit does not fold and unfold.
#[derive(Clone, Copy, Debug, Default)]
struct Has {
    variant: Option<f32>,
    /// The name of the variant is typed in the place of its pill, which stays.
    is_named: bool,
    size: Option<f32>,
    category: bool,
    star: bool,
    /// With its word, which it has no more in a narrow line.
    export: Option<f32>,
    /// An icon button.
    button: f32,
}

impl Has {
    fn can_go(&self, goes: Goes) -> bool {
        match goes {
            Goes::Category => self.category,
            Goes::Size => self.size.is_some(),
            Goes::Variant => self.variant.is_some() && !self.is_named,
        }
    }

    /// How wide the line is with all but what is `gone`.
    fn need(&self, gone: &[Goes], gap: f32) -> f32 {
        let stays = |goes| !gone.contains(&goes);
        let mut need = PADDING + NAME;
        need += self
            .variant
            .filter(|_| stays(Goes::Variant))
            .map_or(0.0, |it| GAP + it);
        need += self
            .size
            .filter(|_| stays(Goes::Size))
            .map_or(0.0, |it| GAP + it);
        if self.category && stays(Goes::Category) {
            need += GAP + CATEGORY;
        }
        if self.star {
            need += GAP + self.button;
        }
        need += self.export.map_or(0.0, |it| gap + it);
        if !gone.is_empty() {
            need += gap + self.button;
        }
        need + gap + self.button
    }

    /// What goes into the menu in a line of this width.
    fn folded(&self, line: f32) -> Vec<Goes> {
        let gap = if line < TIGHT { TIGHT_GAP } else { GAP };
        let mut gone = Vec::new();
        for goes in FOLDS {
            if self.need(&gone, gap) <= line {
                break;
            }
            if self.can_go(goes) {
                gone.push(goes);
            }
        }
        gone
    }
}

/// The menu at the end of the line, and what is in it.
pub struct Lined {
    more: Entity<More>,
    /// The model the line is about: another one has what it has at once, and nothing of it slides.
    of: Option<PathBuf>,
    round: usize,
}

impl Lined {
    pub fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        let more = cx.new(|cx| More::new(MORE, window, cx));
        // What it shows is drawn with the library.
        cx.observe(&more, |_, _, cx| cx.notify()).detach();
        Self {
            more,
            of: None,
            round: 0,
        }
    }
}

/// How wide a text is in a face.
fn words(text: &str, face: SharedString, window: &Window) -> f32 {
    let text = SharedString::from(text.to_owned());
    let run = TextRun {
        len: text.len(),
        font: font(face),
        color: black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, px(PILL_TEXT), &[run], None);
    f32::from(line.width).ceil()
}

/// Where something that may go is drawn: in the line, sliding as it goes or comes back, or out of it
/// with its state, its list then opening under the menu.
fn place(
    element: AnyElement,
    width: f32,
    (share, is_in_line): (f32, bool),
    tucked: &mut Vec<AnyElement>,
) -> Option<AnyElement> {
    if !is_in_line {
        tucked.push(element);
        return None;
    }
    if share >= 1.0 {
        return Some(element);
    }
    // The gap before it goes with it: the name takes the room it leaves.
    let sliding = div()
        .flex_none()
        .w(px(width * share))
        .ml(px(-GAP * (1.0 - share)))
        .overflow_hidden()
        .opacity(share)
        .child(element);
    Some(sliding.into_any_element())
}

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

    /// The line, `width` wide in this image.
    pub(super) fn line(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
        let path = one.map(|row| row.place.path.clone());
        if self.lined.of != path {
            self.lined.of = path.clone();
            self.lined.round += 1;
        }
        let worn = path.as_deref().and_then(|path| self.worn_word(path, cx));
        let corrected = one.and_then(|row| self.corrected(row, cx));
        let said = match models.is_empty() {
            true => None,
            false => self.filing.say(&models),
        };
        let sizes = look().sizes;
        let pill = f32::from(sizes.pill_padding) * 2.0 + 2.0;
        let ui = look().fonts.ui.clone();
        let variant = worn.as_ref().map(|(word, is_unkept, is_named)| {
            let dot = if *is_unkept { DOT } else { 0.0 };
            let drawn = pill + dot + words(word, ui.clone(), window) + CHEVRON;
            if *is_named {
                LONGEST
            } else {
                drawn.min(LONGEST)
            }
        });
        let mono = SharedString::new_static(MONO);
        let export = path.as_deref().filter(|path| self.can_export(path));
        let has = Has {
            variant,
            is_named: worn.as_ref().is_some_and(|it| it.2),
            size: corrected
                .as_ref()
                .map(|it| pill + words(&it.0, mono.clone(), window)),
            category: said.is_some(),
            star: !models.is_empty(),
            export: export.map(|_| pill + UPLOAD + words("Export", ui.clone(), window)),
            button: f32::from(sizes.icon_button),
        };
        let gone = has.folded(width);
        let round = self.lined.round;
        let mut at = |goes: Goes| {
            let is_gone = gone.contains(&goes);
            let share = fade((goes.fade(), round), !is_gone, PANEL, window, cx);
            (share, !is_gone || share > 0.0)
        };
        let (variant_at, size_at, category_at) =
            (at(Goes::Variant), at(Goes::Size), at(Goes::Category));
        let anchor = self.lined.more.read(cx).anchor().clone();
        let under = |(_, is_in_line): (f32, bool)| (!is_in_line).then_some(&anchor);
        let mut tucked = Vec::new();
        let variants = match path.as_deref() {
            Some(path) => self.variant_pill(path, under(variant_at), window, cx),
            None => None,
        };
        let variants = variants
            .and_then(|it| place(it, has.variant.unwrap_or_default(), variant_at, &mut tucked));
        let size = match size_at.1 {
            true => one.and_then(|row| self.size_pill(row, window, cx)),
            false => {
                tucked.push(div().children(self.sizing.menu.clone()).into_any_element());
                None
            }
        };
        let size =
            size.and_then(|it| place(it, has.size.unwrap_or_default(), size_at, &mut tucked));
        if size_at.1 && self.sizing.is_under {
            // Its pill is back: the menu does not stay under another button.
            self.sizing.is_under = false;
            if let Some(menu) = &self.sizing.menu {
                menu.update(cx, |menu, cx| menu.close(cx));
            }
        }
        let category_name = said.as_ref().map(|said| said.name.clone());
        let category = said.map(|said| self.category(said, under(category_at), cx));
        let category = category.and_then(|it| place(it, CATEGORY, category_at, &mut tucked));
        let lines = self.line_menu(
            &gone,
            (worn.map(|it| it.0), corrected),
            category_name,
            one,
            cx,
        );
        self.lined
            .more
            .update(cx, |more, cx| more.keep(lines, window, cx));
        let more = (!gone.is_empty()).then(|| {
            let button = self.lined.more.read(cx).in_bar();
            div()
                .flex_none()
                .flex()
                .items_center()
                .children(tucked)
                .child(button)
        });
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
            .gap(px(GAP))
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
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(if width < TIGHT { TIGHT_GAP } else { GAP }))
                    .children(star)
                    .children(export)
                    .children(more)
                    .child(panel),
            )
    }

    /// The lines of the menu for what went into it, in the order they had in the line.
    fn line_menu(
        &self,
        gone: &[Goes],
        (worn, corrected): (Option<SharedString>, Option<(SharedString, Correction)>),
        category: Option<SharedString>,
        row: Option<&Row>,
        cx: &mut Context<Self>,
    ) -> Vec<Line> {
        let line = |id, word: SharedString, detail, act: Does| Line {
            id,
            word,
            detail,
            key: None,
            is_on: None,
            why_not: None,
            act,
        };
        let mut lines = Vec::new();
        if let Some(worn) = worn.filter(|_| gone.contains(&Goes::Variant)) {
            let (toggle, library) = (self.varying.toggle.clone(), cx.weak_entity());
            let act: Does = Rc::new(move |window: &mut Window, cx: &mut App| {
                let toggle = toggle.borrow().clone();
                if let Some((false, toggle)) = toggle {
                    // The window may be closed.
                    let _ = library.update(cx, |library, cx| library.draw_variants(cx));
                    toggle.call(window, cx);
                }
            });
            lines.push(line("variant", "Variants…".into(), Some(worn), act));
        }
        let corrected = corrected.filter(|_| gone.contains(&Goes::Size));
        if let Some(((factor, _), row)) = corrected.zip(row) {
            let (library, row) = (cx.weak_entity(), row.clone());
            let act: Does = Rc::new(move |window: &mut Window, cx: &mut App| {
                // The window may be closed.
                let _ = library.update(cx, |library, cx| {
                    let anchor = library.lined.more.read(cx).anchor().clone();
                    if let Some((_, correction)) = library.corrected(&row, cx) {
                        library.open_size_menu(&row, &correction, Some(&anchor), window, cx);
                    }
                });
            });
            let word = format!("Size corrected {factor}").into();
            lines.push(line("size", word, None, act));
        }
        if let Some(category) = category.filter(|_| gone.contains(&Goes::Category)) {
            let opener = self.filing.opener.clone();
            let act: Does =
                Rc::new(move |window: &mut Window, cx: &mut App| opener.open(window, cx));
            let mut category = line("category", "Category…".into(), Some(category), act);
            category.key = Some("C".into());
            category.why_not = self.changeable().is_empty().then(|| NOT_IN_LIST.into());
            lines.push(category);
        }
        lines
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

    /// Its list opens `under` the menu of the line when it has no room there.
    fn category(
        &self,
        said: Said,
        under: Option<&ListAnchor>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (library, adding) = (cx.weak_entity(), cx.weak_entity());
        let select = Select::new("category", said.options, said.at.unwrap_or_default())
            .compact()
            .width(px(CATEGORY))
            .searchable("Find or add a category")
            .opened_by(&self.filing.opener)
            .under(under)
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
        enter("category-known", 0, select).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the mockup counts them.
    const LAMP: Has = Has {
        variant: Some(90.0),
        is_named: false,
        size: None,
        category: true,
        star: true,
        export: Some(76.0),
        button: 28.0,
    };

    #[test]
    fn the_line_folds_what_it_has_in_its_order() {
        use Goes::{Category, Size, Variant};
        let chair = Has {
            variant: None,
            size: Some(52.0),
            export: None,
            ..LAMP
        };
        let all = Has {
            size: Some(52.0),
            ..LAMP
        };
        let folds = [
            (LAMP, 597.0, vec![]),
            (LAMP, 596.0, vec![Category]),
            (LAMP, 455.0, vec![Category]),
            (LAMP, 454.0, vec![Category, Variant]),
            (chair, 471.0, vec![]),
            (chair, 470.0, vec![Category]),
            (chair, 328.0, vec![Category, Size]),
            (all, 661.0, vec![]),
            (all, 519.0, vec![Category]),
            (all, 518.0, vec![Category, Size]),
            (all, 454.0, vec![Category, Size, Variant]),
            (all, 232.0, vec![Category, Size, Variant]),
        ];
        for (has, line, gone) in folds {
            assert_eq!(has.folded(line), gone, "{line}: {has:?}");
        }
        // Its name is typed in the place of the pill, which stays.
        let named = Has {
            is_named: true,
            ..all
        };
        assert_eq!(named.folded(232.0), vec![Category, Size]);
    }
}
