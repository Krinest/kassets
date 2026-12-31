//! What is chosen, under the list of the parts: its sections, one under the other, in one scroll. The
//! title of each stays in sight: at the foot of the panel while what it holds is further down, at the
//! top while that is scrolled through. A click on a title goes there, or folds what is under it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::{FollowFocus, Icon, ScrollArea, fade, hoverable, icon, palette, presence};
use gpui_kit::{
    AnyElement, App, Bounds, Context, Div, ElementId, FocusHandle, FontWeight, InteractiveElement,
    ParentElement, Pixels, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement,
    Styled, TestSupportExt, Transformation, Window, canvas, div, point, px, radians,
};

use super::{ModelView, moment, setting};

/// The height of a title.
pub const TITLE: f32 = 36.0;
/// A title that unfolds this near the foot is brought up, with what it holds.
const NEAR_FOOT: f32 = 120.0;

/// What there is to say of what is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    /// Where the piece that is chosen is, by hand.
    Place,
    /// More of it, in a line.
    Repeat,
    /// Those of the script, for the whole model.
    Settings,
    /// Those that the occurrences that are chosen were made with. Those of one alone are tried there.
    Placed,
    /// The same for an occurrence without any, whose variant alone is tried.
    PlacedVariant,
    /// The movements that the script declares.
    Animations,
    /// What its parts break into.
    Pieces,
    /// What its points hold together.
    Fixings,
    /// The length of a part that only pulls, and what it is tied to.
    Rope,
    /// What paints it.
    Look,
    /// The pieces that a hand placed, for the whole model.
    ByHand,
    /// Those of `ka inspect`, for the whole model.
    Numbers,
    /// Its sources, and the models that place it.
    MadeOf,
}

impl Section {
    /// The key of its title, and of what it holds.
    pub fn key(self) -> &'static str {
        match self {
            Section::Place => "place",
            Section::Repeat => "repeat",
            Section::Settings => "settings",
            Section::Placed | Section::PlacedVariant => "placed",
            Section::Animations => "animations",
            Section::Pieces => "pieces",
            Section::Fixings => "fixings",
            Section::Rope => "rope",
            Section::Look => "look",
            Section::ByHand => "by-hand",
            Section::Numbers => "numbers",
            Section::MadeOf => "made-of",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Section::Place => "Place",
            Section::Repeat => "Repeat",
            Section::Settings | Section::Placed => "Settings",
            Section::PlacedVariant => "Variant",
            Section::Animations => "Animations",
            Section::Pieces => "Pieces",
            Section::Fixings => "Fixings",
            Section::Rope => "Rope",
            Section::Look => "Look",
            Section::ByHand => "Placed by hand",
            Section::Numbers => "Numbers",
            Section::MadeOf => "Made of",
        }
    }

    /// The look of the whole model comes folded: its settings are what it is chosen for.
    fn is_open_at_first(self, is_whole: bool) -> bool {
        !(is_whole && self == Section::Look)
    }
}

/// A section as it is drawn this time.
pub struct Drawn {
    pub section: Section,
    /// Said faintly at the end of its title, and how much of it is there.
    pub note: Option<(SharedString, f32)>,
    /// What its title says to those who do not see it, when it is more than its name.
    pub label: Option<SharedString>,
    /// How much of the dot of what is not kept is on its title.
    pub dot: f32,
    /// After its title: a menu.
    pub beside: Option<AnyElement>,
    /// Its title is a stop of the Tab key.
    pub focus: FocusHandle,
    pub body: AnyElement,
}

/// Where the sections were laid out at the last image, in what is scrolled.
#[derive(Clone, Debug, Default)]
struct Laid {
    /// The top of all of them, in the window.
    origin: f32,
    /// The top of each, in the window.
    tops: HashMap<Section, f32>,
    /// The height of all of them.
    all: f32,
    /// The height they are seen in.
    room: f32,
}

impl Laid {
    /// Where the title of a section is in what is scrolled.
    fn top(&self, section: Section) -> Option<f32> {
        Some(self.tops.get(&section)? - self.origin)
    }
}

pub struct Sections {
    scroll: ScrollHandle,
    laid: Rc<RefCell<Laid>>,
    /// Folded or unfolded by hand, for the whole model or for a part, as long as the model is there.
    by_hand: HashMap<(Section, bool), bool>,
    /// Whether each holds too much to come unfolded, in the same way, with the path of the part that it was said of.
    long: HashMap<(Section, bool), (String, bool)>,
    /// Those of the titles that are not those of the settings.
    titles: HashMap<Section, FocusHandle>,
    /// The scroll on its way to a title.
    glide: Option<Motion>,
    /// What they were of: the scroll starts at the top for something else.
    of: Option<(bool, Vec<usize>)>,
}

impl Sections {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            laid: Rc::default(),
            by_hand: HashMap::new(),
            long: HashMap::new(),
            titles: HashMap::new(),
            glide: None,
            of: None,
        }
    }

    /// Another model is there: nothing was folded by hand in it.
    pub fn let_go(&mut self) {
        self.by_hand.clear();
        self.long.clear();
        self.glide = None;
        self.of = None;
    }

    /// The focus of the title of a section.
    pub fn title(&mut self, section: Section, cx: &mut App) -> FocusHandle {
        let title = self.titles.entry(section);
        title
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    pub fn is_open(&self, section: Section, is_whole: bool) -> bool {
        let by_hand = self.by_hand.get(&(section, is_whole)).copied();
        let long = self.long.get(&(section, is_whole));
        let is_long = long.is_some_and(|(_, is_long)| *is_long);
        by_hand.unwrap_or(!is_long && section.is_open_at_first(is_whole))
    }

    /// Says whether a section holds too much to come unfolded. Only the first time for a part, by its path, or for
    /// the whole model: a setting under a hand may give more, and nothing folds then.
    pub fn holds_many(&mut self, of: (Section, bool), path: &str, is_long: bool) {
        let said = self.long.get(&of);
        if said.is_none_or(|(known, _)| known != path) {
            self.long.insert(of, (path.to_owned(), is_long));
        }
    }

    /// Unfolds a section, as a hand would.
    pub fn unfold(&mut self, section: Section, is_whole: bool) {
        self.by_hand.insert((section, is_whole), true);
    }

    /// What of a section is in sight, from the top of what it holds: the rest need not be drawn.
    pub fn seen(&self, section: Section) -> Option<(f32, f32)> {
        let laid = self.laid.borrow();
        let top = laid.top(section)? + TITLE;
        let scrolled = -f32::from(self.scroll.offset().y);
        Some((scrolled - top, scrolled - top + laid.room))
    }

    /// Scrolls to a line of a section, by its top and its bottom from the top of what that holds, unless it is
    /// in sight between the titles.
    pub fn bring(&mut self, section: Section, (top, bottom): (f32, f32), cx: &App) {
        let place = self.laid.borrow().top(section);
        let (Some(place), Some((from, to))) = (place, self.seen(section)) else {
            return;
        };
        if top < from + TITLE || bottom > to - NEAR_FOOT {
            let middle = place + TITLE + (top + bottom) / 2.0;
            self.glide_to(middle - (to - from) / 2.0, cx);
        }
    }

    /// How high all of them are, as they were last laid out.
    pub fn height(&self) -> f32 {
        self.laid.borrow().all
    }

    /// Where the title of a section is drawn: where it is, held at the top, and at the foot under
    /// those that come before the ones after it.
    fn place(&self, at: usize, count: usize, top: f32) -> f32 {
        let room = self.laid.borrow().room;
        let scrolled = -f32::from(self.scroll.offset().y);
        let lowest = room - (count - at) as f32 * TITLE;
        (top - scrolled).min(lowest).max(0.0)
    }

    /// Scrolls to a place over the panel's time.
    fn glide_to(&mut self, to: f32, cx: &App) {
        let laid = self.laid.borrow().clone();
        let to = to.min(laid.all - laid.room).max(0.0);
        let from = -f32::from(self.scroll.offset().y);
        let at = moment(cx);
        let mut glide = Motion::settled(from);
        glide.animate(to, PANEL, at.now, at.is_calm);
        self.glide = Some(glide);
    }
}

impl ModelView {
    /// A title is clicked: what it holds comes in sight when it is further down, else it folds or
    /// unfolds.
    fn turn_section(&mut self, section: Section, is_whole: bool, cx: &mut Context<Self>) {
        let sections = &mut self.sections;
        let is_open = sections.is_open(section, is_whole);
        let laid = sections.laid.borrow().clone();
        let scrolled = -f32::from(sections.scroll.offset().y);
        let top = laid.top(section);
        let below = top.map(|top| top - scrolled);
        // Its title is held at the foot: what it holds is not in sight.
        let is_under = below.is_some_and(|below| below > laid.room - TITLE);
        match (is_open, top) {
            (true, Some(top)) if is_under => sections.glide_to(top, cx),
            _ => {
                sections.by_hand.insert((section, is_whole), !is_open);
                let is_low = below.is_some_and(|below| below > laid.room - NEAR_FOOT);
                if let Some(top) = top.filter(|_| !is_open && is_low) {
                    sections.glide_to(top, cx);
                }
            }
        }
        cx.notify();
    }

    /// The sections of what is chosen, each under its title. The scroll goes back to the top for
    /// something else, unless what is drawn is held.
    pub(super) fn sections(
        &mut self,
        drawn: Vec<Drawn>,
        (is_whole, is_held): (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let of = (is_whole, self.parts.chosen().to_vec());
        let sections = &mut self.sections;
        if !is_held && sections.of.as_ref() != Some(&of) {
            if sections.of.is_some() {
                sections.scroll.set_offset(point(px(0.0), px(0.0)));
            }
            sections.glide = None;
            sections.of = Some(of);
        }
        if let Some(glide) = &mut sections.glide {
            let now = moment(cx).now;
            let to = glide.value(now);
            sections.scroll.set_offset(point(px(0.0), px(-to)));
            match glide.is_running(now) {
                true => window.request_animation_frame(),
                false => sections.glide = None,
            }
        }
        let colors = palette(cx);
        let count = drawn.len();
        let laid = sections.laid.clone();
        let mut titles = Vec::new();
        let mut column = div().flex().flex_col();
        for (
            at,
            Drawn {
                section,
                note,
                label,
                dot,
                beside,
                focus,
                body,
            },
        ) in drawn.into_iter().enumerate()
        {
            let is_open = self.sections.is_open(section, is_whole);
            let key = section.key();
            let measured = laid.clone();
            let measure = canvas(
                move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                    let top = f32::from(bounds.top());
                    let mut laid = measured.borrow_mut();
                    if laid.tops.insert(section, top) != Some(top) {
                        window.request_animation_frame();
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full();
            let id = SharedString::from(format!("section-{key}"));
            let body = presence(SharedString::from(format!("{key}-body")), is_open, body);
            column = column.child(
                div()
                    .id(id)
                    .relative()
                    .flex()
                    .flex_col()
                    .child(measure)
                    // The place of its title, which is drawn over.
                    .child(div().flex_none().h(px(TITLE)))
                    .child(body)
                    .test_support(),
            );
            let top = laid.borrow().top(section).unwrap_or(at as f32 * TITLE);
            let place = self.sections.place(at, count, top);
            let title = self.section_title(
                section,
                (is_open, is_whole),
                (note, label, dot),
                (beside, &focus),
                window,
                cx,
            );
            titles.push(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(place))
                    .h(px(TITLE))
                    .bg(colors.side)
                    .border_t_1()
                    .border_color(colors.line)
                    .child(title),
            );
        }
        let (all, origin) = (laid.clone(), laid.clone());
        let measure_all = canvas(
            move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                let (top, height) = (f32::from(bounds.top()), f32::from(bounds.size.height));
                let mut laid = all.borrow_mut();
                if laid.origin != top || laid.all != height {
                    (laid.origin, laid.all) = (top, height);
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let measure_room = canvas(
            move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                let room = f32::from(bounds.size.height);
                let mut laid = origin.borrow_mut();
                if laid.room != room {
                    laid.room = room;
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        let room = px(laid.borrow().room.max(TITLE));
        let column = div().relative().child(measure_all).child(column);
        let scroll = &self.sections.scroll;
        let area = ScrollArea::new("sections", scroll, room).fading(colors.side);
        let area = FollowFocus::new("sections", scroll, area.child(column));
        div()
            .id("sections-around")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            // The titles follow what is scrolled.
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(measure_room)
            .child(area)
            .children(titles)
    }

    /// The line of a title: what it holds, and whether it is folded.
    fn section_title(
        &mut self,
        section: Section,
        (is_open, is_whole): (bool, bool),
        (note, label, dot): (Option<(SharedString, f32)>, Option<SharedString>, f32),
        (beside, focus): (Option<AnyElement>, &FocusHandle),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = palette(cx);
        let key = section.key();
        let part = |name: &str| ElementId::Name(format!("{key}-{name}").into());
        let turned = fade(part("turned"), is_open, PANEL, window, cx);
        let chevron = icon(Icon::Chevron)
            .size(px(12.0))
            .text_color(colors.faint)
            .with_transformation(Transformation::rotate(radians(
                -std::f32::consts::FRAC_PI_2 * (1.0 - turned),
            )));
        let title = section.title();
        let line = div()
            .id(key)
            .role(Role::Button)
            .aria_label(label.unwrap_or_else(|| title.into()))
            .aria_expanded(is_open)
            .track_focus(focus)
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(5.0))
            .h(px(28.0))
            .px(px(6.0))
            .rounded(px(7.0))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                view.turn_section(section, is_whole, cx);
            }))
            .child(chevron)
            .child(div().flex_1().min_w_0().child(title))
            .children((dot > 0.0).then(|| setting::dot(part("dot"), dot, cx)))
            .children(note.filter(|(_, there)| *there > 0.0).map(|(note, there)| {
                div()
                    .flex_none()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(colors.faint)
                    .opacity(there)
                    .child(note)
            }));
        let has_keys = focus.is_focused(window) && window.last_input_was_keyboard();
        let ring = fade(part("ring"), has_keys, HOVER, window, cx);
        let line = hoverable(line, move |line, hover| {
            line.bg(colors.hover.opacity(hover))
                .children((ring > 0.0).then(|| {
                    let frame = div().absolute().inset_0().rounded(px(7.0));
                    frame.border_2().border_color(colors.text.opacity(ring))
                }))
        });
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(TITLE - 1.0))
            .pl(px(5.0))
            .pr(px(9.0))
            .child(line)
            .children(beside)
    }
}
