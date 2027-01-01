//! One model in the list: a row, or a tile of the grid. It is told what to show and knows nothing of
//! the others.

use std::f32::consts::FRAC_PI_2;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_design_system::color::mix;
use gpui_design_system::motion::{ENTER, HOVER, Motion, PANEL};
use gpui_design_system::theme::radius;
use gpui_design_system::{
    CutText, Icon, ProgressRing, Tie, TieAt, TreeTile, Type, changed, fade, icon, meta, palette,
    pressable, selectable, tint, tipped, tipped_when_cut, tree_tie_at, turning,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, HighlightStyle, Hsla,
    InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, Role, SharedString, Size,
    StatefulInteractiveElement, Styled, StyledImage, StyledText, TestSupportExt, Transformation,
    Window, div, img, px, radians, relative, size,
};
use kassets_core::made_of::Placed;
use kassets_core::search::Query;
use kassets_core::solids::grouped;
use kassets_render::thumbnails::Reason;

use super::pictures::Shown;
use super::rows::{Mark, Row};
use crate::output::shown;

/// The height of a row, and the picture in it.
pub const ROW: f32 = 46.0;
const ROW_PICTURE: (f32, f32) = (48.0, 36.0);
/// The same under an object.
const PIECE_PICTURE: (f32, f32) = (40.0, 30.0);

/// The place of a chevron, which every row of a tree keeps, and what is before it.
const CHEVRON: f32 = 18.0;
const BEFORE: f32 = 4.0;
/// Where the line that goes down from an object is, under its chevron, and where it turns into a piece.
const LINE: f32 = BEFORE + CHEVRON / 2.0;
const TURN: f32 = 46.0;

/// Between two tiles.
pub const GAP: f32 = 2.0;
/// Between what stands at the end of a row, and the side of the star there.
const END: f32 = 8.0;
const STAR: f32 = 14.0;
/// Around the picture of a tile.
const PAD: f32 = 5.0;
/// Of a tile under its picture: two lines of a name, or one and what tells it from the same name.
const UNDER: f32 = 48.0;
/// The least width of a tile in the band of an object, and what the band keeps on each side of them.
const LEAST_PIECE: f32 = 112.0;
const BAND: f32 = 8.0;

/// How many of the models that a model places are named under it, before the count of the others.
const NAMED: usize = 2;

/// A name goes to its second line after one of these.
const SEPARATORS: [char; 5] = ['_', '-', '.', '/', ' '];
/// Lets a line end there, and is not seen.
const BREAK: char = '\u{200b}';

/// The tiles of a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tiles {
    /// The least width of one, from which the list finds how many a line has.
    pub least: f32,
    /// The size of the picture in one.
    picture: (f32, f32),
}

impl Tiles {
    /// Those of a grid as wide.
    pub fn of(width: f32) -> Self {
        Self::fit(width, (104.0 + 0.058 * width).clamp(130.0, 182.0))
    }

    /// Those of the pieces of an object, in the band under it.
    pub fn of_pieces(width: f32) -> Self {
        Self::fit(width - 2.0 * BAND, LEAST_PIECE)
    }

    fn fit(width: f32, least: f32) -> Self {
        let columns = ((width + GAP) / (least + GAP)).floor().max(1.0);
        let wide = (width - GAP * (columns - 1.0)) / columns - 2.0 * PAD;
        // By steps: the tiles do not move at each pixel when the grid is made wider.
        let high = (wide * 0.75 / 8.0).round() * 8.0;
        Self {
            least,
            picture: (wide, high),
        }
    }

    pub fn height(&self) -> f32 {
        self.picture.1 + UNDER
    }
}

/// How wide the picture of a model is.
pub fn picture_width(tiles: Option<Tiles>) -> f32 {
    tiles.map_or(ROW_PICTURE.0, |tiles| tiles.picture.0)
}

/// What a row is in a list whose rows hold others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    /// Of the first level: how many models it holds, and whether they are unfolded.
    Object { pieces: usize, is_unfolded: bool },
    /// Under an object, which places it so many times.
    Piece { times: u32, is_last: bool },
}

pub struct Item<'a> {
    /// What tells its element from the others: a model may have several rows.
    pub id: String,
    pub row: &'a Row,
    /// None in a flat list.
    pub branch: Option<Branch>,
    /// The other models it is a piece of, in the words of the row.
    pub within: Option<SharedString>,
    /// Said when the list does not say it.
    pub category: Option<SharedString>,
    /// What is looked for: its letters stand out in the name.
    pub query: Option<&'a Query>,
    pub mark: Option<Mark>,
    /// None when there are no pictures at all.
    pub picture: Option<Shown>,
    /// It is among those chosen.
    pub is_chosen: bool,
    /// Something is tried on it.
    pub is_tried: bool,
    /// It is the one that is shown, where the keys are.
    pub is_current: bool,
    /// What it places itself, when it places something and that is known.
    pub placed: Option<Arc<[Placed]>>,
    /// The field in place of its name, while that is typed.
    pub naming: Option<AnyElement>,
    /// A click on how many variants it has.
    pub on_count: OnClick,
    /// A click on what unfolds it.
    pub on_fold: OnClick,
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The words for a model that has no picture.
fn words(reason: Reason) -> Option<&'static str> {
    match reason {
        Reason::AnimationOnly => Some("Animation only"),
        Reason::NothingShown => Some("No shape"),
        Reason::NotRun => Some("Not run"),
        // Its mark says it.
        Reason::Unreadable => None,
    }
}

impl Item<'_> {
    /// A tile when there are `tiles`, else a row.
    pub fn draw(
        mut self,
        tiles: Option<Tiles>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let colors = palette(cx);
        let id = std::mem::take(&mut self.id);
        let naming = self.naming.take();
        let on_count = std::mem::replace(&mut self.on_count, Box::new(|_, _, _| {}));
        let on_fold = std::mem::replace(&mut self.on_fold, Box::new(|_, _, _| {}));
        let count = self.count(&id, on_count, window, cx);
        // What unfolds an object says already that it places others.
        let sign = match self.branch {
            None => self.sign(&id, window, cx),
            Some(_) => None,
        };
        // The two pills stand together.
        let count = match (count, sign) {
            (None, None) => None,
            (count, sign) => {
                let both = div().flex().items_center().gap(px(4.0));
                Some(both.children(count).children(sign).into_any_element())
            }
        };
        let inside = match tiles {
            Some(tiles) => self.tile(&id, tiles, naming, (count, on_fold), window, cx),
            None => self.line(&id, naming, (count, on_fold), window, cx),
        };
        let is_tile = tiles.is_some();
        let current = SharedString::from(format!("{id}-current"));
        let current = fade(current, self.is_current && is_tile, PANEL, window, cx);
        let mut said = self.row.name.to_string();
        if let Some(apart) = &self.row.apart {
            said.push_str(", ");
            said.push_str(apart);
        }
        if let Some(model) = self.row.folder.as_ref().filter(|_| self.is_variant()) {
            said.push_str(", variant of ");
            said.push_str(model);
        }
        if self.row.is_lost {
            said.push_str(match self.is_variant() {
                true => ", which is not in the folder any more",
                false => ", not in the folder any more",
            });
        }
        if let Some(Branch::Piece { times, .. }) = self.branch
            && times > 1
        {
            said.push_str(&format!(", {} times", grouped(times.into())));
        }
        if let Some(within) = &self.within {
            said.push_str(", ");
            said.push_str(within);
        }
        if let Some(placed) = &self.placed {
            said.push_str(", places ");
            said.push_str(&times(placed));
        }
        if self.row.is_favourite {
            said.push_str(", favourite");
        }
        if self.is_tried {
            said.push_str(", changes not kept");
        }
        let height = px(tiles.map_or(ROW, |tiles| tiles.height()));
        let said = SharedString::from(said);
        let in_tree = self.branch.map(|_| {
            // It says what the element would: its level and whether it is unfolded too.
            let around = SharedString::from(format!("tree-{id}"));
            let around = TreeTile::new(around, said.clone()).selected(self.is_chosen);
            around.w_full().h(height)
        });
        let element = div()
            .id(SharedString::from(id))
            .when(in_tree.is_none(), |element| {
                let element = element.role(Role::ListItem).aria_label(said);
                element.aria_selected(self.is_chosen)
            })
            .relative()
            .w_full()
            .h(height)
            .rounded(radius::LIST_ROW)
            .cursor_pointer()
            .on_click(on_click)
            .child(inside);
        let frame = |width: f32, color: Hsla| {
            let frame = div().absolute().inset_0().rounded(radius::LIST_ROW);
            frame.border(px(width)).border_color(color)
        };
        let element = selectable(element, self.is_chosen, move |element, hover, chosen| {
            element
                .bg(mix(colors.hover.opacity(hover), colors.sel, chosen))
                .when(is_tile && chosen > 0.0, |element| {
                    element.child(frame(1.5, colors.focus_line.opacity(chosen)))
                })
                .when(current > 0.0, |element| {
                    element.child(frame(2.0, colors.text.opacity(current)))
                })
        });
        match in_tree {
            Some(around) => around.child(element).into_any_element(),
            None => element.into_any_element(),
        }
    }

    /// The place of what unfolds a row, and the chevron there when it holds others.
    fn chevron(&self, id: &str, on_fold: OnClick, window: &mut Window, cx: &mut App) -> AnyElement {
        let slot = div().flex_none().w(px(CHEVRON)).h(px(24.0));
        let Some(Branch::Object {
            pieces: 1..,
            is_unfolded,
        }) = self.branch
        else {
            return slot.into_any_element();
        };
        let colors = palette(cx);
        let turn = turn(id, is_unfolded, window, cx);
        // A chevron alone does not say that it is not a click on the row.
        let (said, tip) = match is_unfolded {
            true => ("Fold", "Fold (←)"),
            false => ("Unfold", "Unfold (→)"),
        };
        let button = div()
            .id(SharedString::from(format!("{id}-fold")))
            .role(Role::Button)
            .aria_label(said)
            .aria_expanded(is_unfolded)
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.0))
            .cursor_pointer()
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                on_fold(event, window, cx);
            });
        let button = pressable(button, move |button, hover, pressed| {
            let shown = hover.max(pressed);
            let chevron = icon(Icon::Chevron).size(px(12.0));
            let chevron = chevron.text_color(mix(colors.faint, colors.text, shown));
            button
                .bg(colors.line2.opacity(shown))
                .child(chevron.with_transformation(turn))
        });
        let around = div().id(SharedString::from(format!("{id}-fold-around")));
        let around = around.size_full().child(button);
        slot.child(tipped(around, tip, 24.0, window, cx))
            .into_any_element()
    }

    /// How many models an object holds, on its tile, which unfolds them.
    fn fold(
        &self,
        id: &str,
        on_fold: OnClick,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let Some(Branch::Object {
            pieces: pieces @ 1..,
            is_unfolded,
        }) = self.branch
        else {
            return None;
        };
        let colors = palette(cx);
        let turn = turn(id, is_unfolded, window, cx);
        let button = div()
            .id(SharedString::from(format!("{id}-fold")))
            .flex_none()
            .h(px(20.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .rounded_full()
            .cursor_pointer()
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                on_fold(event, window, cx);
            });
        let button = pressable(button, move |button, hover, pressed| {
            let shown = hover.max(pressed);
            let ink = mix(colors.mute, colors.text, shown);
            let sign = icon(Icon::Lucide("component")).size(px(11.0));
            let chevron = icon(Icon::Chevron).size(px(11.0)).text_color(ink);
            button
                .bg(mix(colors.card, colors.card2, shown))
                .text_color(ink)
                .child(sign.text_color(ink))
                .child(div().mono(11.0).child(pieces.to_string()))
                .child(chevron.with_transformation(turn))
        });
        let tip = self.placed.as_deref().map(times).unwrap_or_default();
        let around = div().id(SharedString::from(format!("{id}-fold-around")));
        let around = around.flex_none().child(button);
        Some(tipped(around, tip, 20.0, window, cx).into_any_element())
    }

    fn is_variant(&self) -> bool {
        self.row.place.variant.is_some()
    }

    /// How many variants a model has, which leads to them. None when it has none.
    fn count(
        &self,
        id: &str,
        on_count: OnClick,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let colors = palette(cx);
        let there = SharedString::from(format!("{id}-count-there"));
        let there = fade(there, self.row.variants > 0, HOVER, window, cx);
        if there <= 0.0 {
            return None;
        }
        // The last one goes as it was read.
        let many = self.row.variants.max(1);
        let said = match many {
            1 => "1 variant".to_owned(),
            many => format!("{} variants", grouped(many as u64)),
        };
        let id = SharedString::from(format!("{id}-count"));
        let many = SharedString::from(grouped(many as u64));
        let read = changed(&ElementId::from(id.clone()), &many, window, cx);
        let count = div()
            .id(id)
            .role(Role::Button)
            .aria_label(said)
            .flex_none()
            .h(px(20.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .rounded_full()
            .cursor_pointer()
            .opacity(there)
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                on_count(event, window, cx);
            });
        let count = pressable(count, move |count, hover, pressed| {
            let ink = mix(colors.mute, colors.text, hover.max(pressed));
            let many = div().mono(11.0).text_color(ink).opacity(read).child(many);
            count
                .bg(mix(colors.card, colors.card2, hover.max(pressed)))
                .child(
                    icon(Icon::Lucide("bookmark"))
                        .size(px(11.0))
                        .text_color(ink),
                )
                .child(many)
        });
        Some(count.into_any_element())
    }

    /// The sign of a model that places others, as an occurrence has it in the list of the parts. Its
    /// tooltip says how many times each one is placed, and the folder when the row does not say it.
    fn sign(&self, id: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let colors = palette(cx);
        let there = SharedString::from(format!("{id}-placed-there"));
        let there = fade(there, self.placed.is_some(), HOVER, window, cx);
        let placed = self.placed.as_ref().filter(|_| there > 0.0)?;
        let mut tip = times(placed);
        if let Some(folder) = self.row.folder.as_ref().filter(|_| !self.says_folder()) {
            tip.push('\n');
            tip.push_str(folder);
        }
        let sign = div()
            .id(SharedString::from(format!("{id}-placed")))
            .role(Role::Image)
            .aria_label(SharedString::from(format!("Places {}", times(placed))))
            .flex_none()
            .h(px(20.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .rounded_full()
            .opacity(there)
            .bg(colors.card)
            .child(
                icon(Icon::Lucide("component"))
                    .size(px(11.0))
                    .text_color(colors.mute),
            );
        Some(tipped(sign, tip, 20.0, window, cx).into_any_element())
    }

    /// Whether the folder is said under the name: what a model places, or what it is a piece of, takes its
    /// place, unless another model has the same name.
    fn says_folder(&self) -> bool {
        self.placed.is_none() && self.within.is_none() || self.row.apart.is_some()
    }

    /// What a model places, under its name: the first ones, then how many others. The names are cut from
    /// their end, and the count stays.
    fn placed_line(&self, id: &str) -> Option<Div> {
        let placed = self.placed.as_ref().filter(|_| self.within.is_none())?;
        let names = placed.iter().take(NAMED).map(|one| shown(&one.name));
        let names: Vec<String> = names.collect();
        let names = SharedString::from(names.join(" · "));
        let others = placed.len().saturating_sub(NAMED);
        let line = match others {
            0 => names.to_string(),
            others => format!("{names} · +{}", grouped(others as u64)),
        };
        let others = (others > 0).then(|| {
            div()
                .flex_none()
                .child(format!("· +{}", grouped(others as u64)))
        });
        let names = div()
            .id(SharedString::from(format!("{id}-placed-names")))
            .role(Role::Label)
            .aria_label(line)
            .flex_initial()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(names)
            .test_support();
        Some(
            div()
                .flex()
                .gap(px(4.0))
                .min_w_0()
                .child(names)
                .children(others),
        )
    }

    /// How much of its star is there.
    fn starred(&self, id: &str, window: &mut Window, cx: &mut App) -> f32 {
        let id = SharedString::from(format!("{id}-star"));
        fade(id, self.row.is_favourite, HOVER, window, cx)
    }

    /// The dot of a model something is tried on, as its tab has it, and how much of it is there.
    fn dot(&self, id: &str, window: &mut Window, cx: &mut App) -> Option<Div> {
        let id = SharedString::from(format!("{id}-tried"));
        let there = fade(id, self.is_tried, HOVER, window, cx);
        (there > 0.0).then(|| {
            div()
                .flex_none()
                .size(px(6.0))
                .rounded_full()
                .bg(palette(cx).text)
                .opacity(there)
        })
    }

    fn line(
        &self,
        id: &str,
        naming: Option<AnyElement>,
        (count, on_fold): (Option<AnyElement>, OnClick),
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let colors = palette(cx);
        let is_piece = matches!(self.branch, Some(Branch::Piece { .. }));
        let picture = if is_piece { PIECE_PICTURE } else { ROW_PICTURE };
        let size = size(px(picture.0), px(picture.1));
        let why = match &self.picture {
            Some(Shown::Unshown(reason, _)) => words(*reason),
            _ => None,
        };
        let said = why.map(SharedString::from).into_iter();
        let place = self.within.clone().or_else(|| self.category.clone());
        let said: Vec<_> = said.chain(place).collect();
        let under = self.under(id, said);
        let is_marked = self.picture.is_none()
            || self.mark != Some(Mark::Unreadable)
            || matches!(self.picture, Some(Shown::Picture(..)));
        let mark = self.mark.filter(|_| is_marked).map(|mark| {
            let color = match mark {
                Mark::Unreadable => colors.fail,
                Mark::Incomplete => colors.wait,
            };
            let mark = icon(Icon::Warning).flex_none().size(px(14.0));
            mark.text_color(color)
        });
        let picture = self.place(id, size, px(5.0), false, window, cx);
        let left = match self.branch {
            Some(Branch::Object { .. }) => BEFORE,
            Some(Branch::Piece { .. }) => TURN + 10.0,
            None if picture.is_some() => 6.0,
            None => 10.0,
        };
        let before = match self.branch {
            Some(Branch::Object { .. }) => Some(self.chevron(id, on_fold, window, cx)),
            Some(Branch::Piece { is_last, .. }) => {
                let tie = Tie {
                    through: Vec::new(),
                    last: is_last,
                };
                let at = TieAt {
                    indent: TURN,
                    line: LINE,
                    into: 0.0,
                    ink: Some(colors.line2),
                    ..TieAt::default()
                };
                let id = SharedString::from(id.to_owned());
                Some(tree_tie_at(id, &tie, ROW / 2.0, 1.0, &at, cx))
            }
            None => None,
        };
        let times = match self.branch {
            Some(Branch::Piece { times, .. }) if times > 1 => {
                Some(meta(format!("\u{d7}{}", grouped(times.into())), cx).into_any_element())
            }
            _ => None,
        };
        let dot = self.dot(id, window, cx);
        // The star takes the place of the format.
        let starred = self.starred(id, window, cx);
        let star = (starred > 0.0).then(|| {
            let star = icon(Icon::Lucide("star-fill")).text_color(colors.text);
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_end()
                .opacity(starred)
                .child(star)
        });
        let format = div().opacity(1.0 - starred);
        let format = if self.is_variant() {
            let glyph = icon(Icon::Lucide("bookmark")).size(px(12.0));
            Some(format.child(glyph.text_color(colors.faint)))
        } else if self.row.is_script() {
            // A model has only one. The star makes its own place.
            (starred > 0.0).then(|| div().w(px(STAR * starred)).h(px(STAR)))
        } else {
            Some(format.child(meta(self.row.format, cx)))
        };
        let gap = if self.row.is_script() && !self.is_variant() {
            END * (1.0 - starred)
        } else {
            0.0
        };
        let format = format.map(|format| {
            let end = div().relative().ml(px(-gap));
            end.child(format).children(star)
        });
        let words = match naming {
            Some(field) => field,
            None => {
                let name = div()
                    .text_size(px(if is_piece { 12.5 } else { 13.0 }))
                    .line_height(px(18.0))
                    .child(self.name(id, false, window, cx));
                let under = under.map(|under| {
                    under
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(colors.mute)
                });
                div().child(name).children(under).into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(left))
            .pr(px(10.0))
            .children(before)
            .children(picture)
            .child(div().flex_1().min_w_0().ui_text().child(words))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(END))
                    .children(times)
                    .children(count)
                    .children(mark)
                    .children(dot)
                    .children(format),
            )
            .into_any_element()
    }

    /// What a row says under the name: what is `said` of it, then its folder, which is cut in its
    /// middle when it has no room: two folders may differ at their end only. Then what it places, which
    /// takes the place of the folder unless another model has the same name: the folder keeps half of
    /// the line then.
    fn under(&self, id: &str, said: Vec<SharedString>) -> Option<Div> {
        // The model of a variant is over it, but when it is looked for. One that is gone is said to be.
        let is_gone = self.is_variant() && self.row.is_lost;
        let is_over = self.is_variant() && self.query.is_none() && !is_gone;
        let folder = self
            .row
            .folder
            .clone()
            .filter(|_| !is_over && self.says_folder());
        let said = (!said.is_empty()).then(|| SharedString::from(said.join(" · ")));
        let placed = self.placed_line(id);
        if said.is_none() && folder.is_none() && placed.is_none() {
            return None;
        }
        let has_placed = placed.is_some();
        let has_folder = folder.is_some();
        let said = said.map(|said| {
            div()
                // The folder keeps half of the line, at least.
                .when(has_folder, |said| said.flex_none().max_w(relative(0.5)))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(said)
        });
        let between = (said.is_some() && has_folder).then(|| div().flex_none().child("·"));
        let folder = folder.map(|folder| {
            let cut = CutText::new(SharedString::from(format!("{id}-folder")), folder);
            let place = div().min_w_0().when(is_gone, Styled::line_through);
            // Beside what the model places, it takes no more than it needs.
            let place = match has_placed {
                true => place.flex_initial().max_w(relative(0.5)),
                false => place.flex_1(),
            };
            place.child(cut)
        });
        let before = said.is_some() || has_folder;
        let after = (before && has_placed).then(|| div().flex_none().child("·"));
        let placed = placed.map(|placed| placed.flex_1());
        let under = div().flex().gap(px(4.0)).children(said);
        Some(
            under
                .children(between)
                .children(folder)
                .children(after)
                .children(placed),
        )
    }

    fn tile(
        &self,
        id: &str,
        tiles: Tiles,
        naming: Option<AnyElement>,
        (count, on_fold): (Option<AnyElement>, OnClick),
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (width, height) = tiles.picture;
        let picture = self.place(id, size(px(width), px(height)), px(6.0), true, window, cx);
        // Which model a variant is of, when it is looked for.
        let model = self.row.folder.clone();
        let is_gone = self.is_variant() && self.row.is_lost;
        let model = model.filter(|_| self.is_variant() && self.query.is_some() || is_gone);
        let within = match self.branch {
            // In its band, a piece says how many times it is placed, then where else it is.
            Some(Branch::Piece { times, .. }) => {
                let times = (times > 1)
                    .then(|| SharedString::from(format!("\u{d7}{}", grouped(times.into()))));
                let place = self.within.clone().or_else(|| self.row.folder.clone());
                let said: Vec<_> = times.into_iter().chain(place).collect();
                (!said.is_empty()).then(|| SharedString::from(said.join(" · ")))
            }
            _ => self.within.clone(),
        };
        let apart = within.or_else(|| self.row.apart.clone()).or(model);
        // What an object places is in its band.
        let is_said = !self.is_variant() && self.branch.is_none();
        let placed = self.placed_line(id).filter(|_| is_said);
        let has_apart = apart.is_some() || placed.is_some();
        let id_apart = SharedString::from(format!("{id}-apart"));
        let share = fade(id_apart.clone(), has_apart, HOVER, window, cx);
        // Cut in its middle: where the folders differ is at its start, and the format at its end. What
        // the model places comes after it, and is cut first.
        let has_placed = placed.is_some();
        let apart = apart.map(|apart| {
            div()
                .min_w_0()
                .when(has_placed, |apart| apart.flex_none().max_w(relative(0.5)))
                .when(is_gone, Styled::line_through)
                .child(CutText::new(id_apart, apart))
        });
        let between = (apart.is_some() && has_placed).then(|| div().flex_none().child("·"));
        let apart = has_apart.then(|| {
            div()
                .flex()
                .gap(px(4.0))
                .text_color(palette(cx).mute)
                .opacity(share)
                .children(apart)
                .children(between)
                .children(placed.map(|placed| placed.flex_1()))
        });
        let words = match naming {
            Some(field) => field,
            None => div()
                .child(self.name(id, !has_apart, window, cx))
                .children(apart)
                .into_any_element(),
        };
        let words = match self.fold(id, on_fold, window, cx) {
            Some(fold) => {
                let line = div().flex().items_start().gap(px(6.0));
                line.child(div().flex_1().min_w_0().child(words))
                    .child(fold)
                    .into_any_element()
            }
            None => words,
        };
        // At the other end of the picture than what else is said of it.
        let count = count.map(|count| {
            let corner = div().absolute().top(px(PAD + 5.0)).left(px(PAD + 5.0));
            corner.child(count)
        });
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(picture)
            .child(
                div()
                    .px(px(3.0))
                    .ui_text()
                    .text_size(px(12.0))
                    .line_height(px(16.5))
                    .child(words),
            )
            .children(count)
            .into_any_element()
    }

    /// The name, cut before its end when it has no room, and then whole in its tooltip. A tile has
    /// two lines for it, unless another model has the same name.
    fn name(&self, id: &str, is_two: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let colors = palette(cx);
        let name = &self.row.name;
        // A variant stays when its model is gone.
        let is_struck = self.row.is_lost && !self.is_variant();
        // The letters that are found stand out from the rest of the name.
        let ink = match self.query {
            None if !is_struck => colors.text,
            _ => colors.mute,
        };
        let ink = tint("name-ink", ink, HOVER, window, cx);
        let id = SharedString::from(format!("{id}-name"));
        let named = div()
            .text_color(ink)
            .font_weight(FontWeight::MEDIUM)
            .when(is_struck, Styled::line_through);
        let Some(query) = self.query else {
            let cut = CutText::new(id, name.clone());
            let cut = if is_two { cut.two_lines() } else { cut };
            return named.child(cut).into_any_element();
        };
        let found = HighlightStyle {
            color: Some(colors.acc),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let marks = query.marks(name);
        let (text, marks) = match is_two {
            true => breakable(name, &marks),
            false => (name.to_string(), marks),
        };
        let marks = marks.into_iter().map(|mark| (mark, found));
        let text = StyledText::new(text).with_highlights(marks);
        // The kit cuts a plain text only.
        let line = div().id(id).overflow_hidden();
        let line = match is_two {
            true => line.line_clamp(2).text_ellipsis(),
            false => line.whitespace_nowrap().text_ellipsis_middle(),
        };
        let line = tipped_when_cut(line.child(text), name.clone(), window, cx);
        named.child(line).into_any_element()
    }

    /// The place of the picture, and what is in it. None when there are no pictures.
    fn place(
        &self,
        id: &str,
        size: Size<Pixels>,
        corner: Pixels,
        is_tile: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let colors = palette(cx);
        let shown = self.picture.as_ref()?;
        let is_being_made = matches!(
            shown,
            Shown::Awaited {
                is_being_made: true
            }
        );
        let ring = SharedString::from(format!("{id}-making"));
        let making = fade(ring.clone(), is_being_made, HOVER, window, cx);
        let (image, share) = match shown {
            Shown::Picture(image, came) => {
                let (share, is_coming) = since(*came, ENTER, cx);
                if is_coming {
                    window.request_animation_frame();
                }
                (Some(image.clone()), share)
            }
            _ => (None, 0.0),
        };
        let (reason, what) = match shown {
            Shown::Unshown(reason, what) => (Some(*reason), Some(what.clone())),
            _ => (None, None),
        };
        let is_unreadable =
            reason == Some(Reason::Unreadable) || self.mark == Some(Mark::Unreadable);
        let (glyph, color) = match reason {
            _ if is_unreadable => (Icon::Warning, colors.fail),
            Some(Reason::AnimationOnly) => (Icon::Lucide("clapperboard"), colors.faint),
            _ if self.row.format == "KASSET" => (Icon::Lucide("code"), colors.faint),
            _ => (Icon::Lucide("box"), colors.faint),
        };
        let side = if is_tile { 22.0 } else { 15.0 };
        // What is under the picture until it is whole.
        let empty = (share < 1.0).then(|| {
            div()
                .size_full()
                .rounded(corner)
                .bg(colors.card2)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(
                    icon(glyph)
                        .flex_none()
                        .size(px(side))
                        .text_color(color.opacity(1.0 - making)),
                )
                .children(reason.and_then(words).filter(|_| is_tile).map(|words| {
                    div()
                        .ui_text()
                        .text_size(px(11.0))
                        .text_color(colors.mute)
                        .child(words)
                }))
        });
        let ring = (making > 0.0).then(|| {
            let ring = ProgressRing::unknown(ring).size(px(if is_tile { 20.0 } else { 16.0 }));
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(making)
                .child(ring.label("Making the picture"))
        });
        let image = image.map(|image| {
            img(image)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                // It is as good as in the shape of its place.
                .object_fit(ObjectFit::Fill)
                .rounded(corner)
                .opacity(share)
        });
        // A row says them at its end.
        let badge = |glyph: Icon, color: Hsla| {
            div()
                .size(px(20.0))
                .rounded_full()
                .bg(colors.card)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph).size(px(12.0)).text_color(color))
        };
        let badges = is_tile.then(|| {
            let dot = self.dot(id, window, cx).map(|dot| {
                let around = div().size(px(20.0)).rounded_full().bg(colors.card);
                around.flex().items_center().justify_center().child(dot)
            });
            let is_incomplete = self.mark == Some(Mark::Incomplete);
            let mark = is_incomplete.then(|| badge(Icon::Warning, colors.wait));
            let starred = self.starred(id, window, cx);
            let star = badge(Icon::Lucide("star-fill"), colors.text).opacity(starred);
            div()
                .absolute()
                .top(px(5.0))
                .right(px(5.0))
                .flex()
                .gap(px(4.0))
                .children(dot)
                .children(mark)
                .children((starred > 0.0).then_some(star))
        });
        let place = div()
            .id(SharedString::from(format!("{id}-picture")))
            .relative()
            .flex_none()
            .w(size.width)
            .h(size.height)
            .children(empty)
            .children(image)
            .children(ring)
            .children(badges);
        Some(match what {
            Some(what) => {
                let height = f32::from(size.height);
                tipped(place, what, height, window, cx).into_any_element()
            }
            None => place.into_any_element(),
        })
    }
}

/// How far the chevron of a row has turned: it points down when what the row holds is unfolded.
fn turn(id: &str, is_unfolded: bool, window: &mut Window, cx: &mut App) -> Transformation {
    let turned = turning(SharedString::from(id.to_owned()), is_unfolded, window, cx);
    Transformation::rotate(radians(-FRAC_PI_2 * turned))
}

/// What a model places, with how many times each one is when it is more than once: `wheel ×4, handle`.
fn times(placed: &[Placed]) -> String {
    let each = placed.iter().map(|one| match one.times {
        1 => shown(&one.name),
        times => format!("{} ×{}", shown(&one.name), grouped(times.into())),
    });
    each.collect::<Vec<_>>().join(", ")
}

/// How much is there of what came then, and whether it is still coming.
pub fn since(came: Option<Instant>, duration: Duration, cx: &App) -> (f32, bool) {
    let Some(came) = came else {
        return (1.0, false);
    };
    let mut motion = Motion::settled(0.0);
    motion.play(0.0, 1.0, Duration::ZERO, duration, came, cx.reduce_motion());
    let now = cx.background_executor().now();
    (motion.value(now), motion.is_running(now))
}

/// A name that may go to a second line after a separator, and where its marks are then.
fn breakable(name: &str, marks: &[Range<usize>]) -> (String, Vec<Range<usize>>) {
    let mut text = String::with_capacity(name.len());
    // Where each byte that begins a letter went.
    let mut places = vec![0; name.len() + 1];
    for (at, letter) in name.char_indices() {
        places[at] = text.len();
        text.push(letter);
        if SEPARATORS.contains(&letter) {
            text.push(BREAK);
        }
    }
    places[name.len()] = text.len();
    let marks = marks
        .iter()
        .map(|mark| places[mark.start]..places[mark.end]);
    let marks = marks.collect();
    (text, marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_broken_where_its_letters_are_still_marked() {
        let name = "Old_Chaise_Été-02";
        let marks = Query::new("chaise 02").unwrap().marks(name);
        let (text, marks) = breakable(name, &marks);
        assert_eq!(text.replace(BREAK, ""), name);
        assert_eq!(text.matches(BREAK).count(), 3);
        let marked: Vec<&str> = marks.into_iter().map(|mark| &text[mark]).collect();
        let marked = marked.join("|").replace(BREAK, "");
        assert!(marked.contains("Chaise") && marked.ends_with("02"));
    }

    #[test]
    fn a_grid_has_tiles_of_a_size_that_is_seen() {
        for (width, columns) in [(400.0, 3), (640.0, 4), (900.0, 5), (1500.0, 8)] {
            let tiles = Tiles::of(width);
            let (wide, high) = tiles.picture;
            let line = (wide + 2.0 * PAD + GAP) * columns as f32 - GAP;
            assert!((line - width).abs() < 0.1, "{width}: {line}");
            assert!(wide + 2.0 * PAD >= tiles.least);
            // Within the rounding, the shape of a thumbnail.
            assert!((high - wide * 0.75).abs() <= 4.0);
        }
    }
}
