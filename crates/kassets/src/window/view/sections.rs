//! What is chosen, under the list of the parts: its sections, one under the other, in one scroll. The
//! title of each stays in sight: at the foot of the panel while what it holds is further down, at the
//! top while that is scrolled through. A click on a title goes there, or folds what is under it. One that a hand
//! unfolds comes into sight.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_design_system::motion::{HOVER, Motion, PANEL};
use gpui_design_system::{
    FollowFocus, Icon, ScrollArea, fade, hoverable, icon, palette, presence, space,
};
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Pixels, Role, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement, Styled, TestSupportExt, Transformation, Window, canvas,
    div, point, px, radians,
};

use super::{ModelView, moment, setting};

/// The height of a title.
pub const TITLE: f32 = 36.0;
/// A title that unfolds this near the foot is brought up, with what it holds.
const NEAR_FOOT: f32 = 120.0;

thread_local! {
    /// Where the stop that has the keyboard is, once it is laid out, when it is one of Kassets' own: the kit's
    /// `FollowFocus` follows only its own stops, and knows nothing of the titles held over them.
    static AT: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// Says where the element it is a child of is, while `focused`, to the sections around it: drawn as nothing.
pub fn stop(focused: bool) -> Option<AnyElement> {
    focused.then(|| {
        canvas(move |bounds, _, _| AT.set(Some(bounds)), |_, (), _, _| {})
            .absolute()
            .inset_0()
            .into_any_element()
    })
}

/// `element`, whose id is `id`, as a stop of the Tab key of Kassets' own: while the keyboard is on it, a ring stands in
/// it as the kit draws one in a row of its lists, and the sections bring it into sight between their titles.
pub fn keyed(element: Stateful<Div>, id: &str, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let focus = stop_of(id, window, cx);
    let is_focused = focus.is_focused(window);
    let ring_id = SharedString::from(format!("{id}-focus-ring"));
    // A focus the pointer gave shows none.
    let has_keys = is_focused && window.last_input_was_keyboard();
    let ring = fade(ring_id.clone(), has_keys, HOVER, window, cx);
    let ink = palette(cx).ring_ink().opacity(ring);
    let ring = (ring > 0.0).then(|| {
        let ring = div().id(ring_id).absolute().inset_0().rounded(px(8.0));
        ring.border_1().border_color(ink).test_support()
    });
    element
        .relative()
        .track_focus(&focus)
        .children(ring)
        .children(stop(is_focused))
}

/// `element` in a line whose id is `id`, that says where it is while the keyboard is in it: the stops of the kit in it
/// are brought between the titles as Kassets' own are, and draw their own ring.
pub fn holds(
    id: &str,
    element: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = SharedString::from(format!("{id}-within"));
    let focus = window.use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle());
    let focus = focus.read(cx).clone();
    let has_keys = focus.contains_focused(window, cx);
    div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .child(element)
        .children(stop(has_keys))
}

/// The stop of the Tab key of what `id` is, kept as long as it is drawn: the kit makes one only of a button that is
/// given its focus.
pub fn stop_of(id: &str, window: &mut Window, cx: &mut App) -> FocusHandle {
    let key = SharedString::from(format!("{id}-focus"));
    let focus = window.use_keyed_state(key, cx, |_, cx| cx.focus_handle());
    focus.read(cx).clone().tab_stop(true)
}

/// What had the keyboard at the last image, and where the stop of Kassets' own that it went to is, to be brought into
/// sight.
#[derive(Default)]
struct Followed {
    focus: Option<FocusHandle>,
    to: Option<(f32, f32)>,
}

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
    /// The top of each, in the window, and its height with what it shows of its body.
    tops: HashMap<Section, f32>,
    heights: HashMap<Section, f32>,
    /// The whole height of the body of each that is open, however much of it is unfolded yet.
    bodies: HashMap<Section, f32>,
    /// Those that are drawn, in their order.
    order: Vec<Section>,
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

    /// How many titles are held at the foot under that of a section and with it, and whether it is drawn.
    fn at_foot(&self, section: Section) -> Option<usize> {
        let at = self.order.iter().position(|it| *it == section)?;
        Some(self.order.len() - at)
    }

    /// Where the first of `under` titles held at the foot is, in the room: they leave room under the one held at the
    /// top for what has the keyboard, and those that have none go out of sight.
    fn lowest(&self, under: usize) -> f32 {
        (self.room - under as f32 * TITLE).max(TITLE + NEAR_FOOT)
    }
}

/// A line that a hand asked to see: which it is, and where it was drawn last, from the top of the sections.
#[derive(Default)]
struct Line {
    id: Option<SharedString>,
    at: Option<(f32, f32)>,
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
    /// A section that a hand unfolded, to bring into sight once what it holds is laid out.
    opening: Option<Section>,
    /// A line that is not drawn yet, or not where it is seen, that a hand asked for: it comes into sight once.
    line: Rc<RefCell<Line>>,
    /// What they were of: the scroll starts at the top for something else.
    of: Option<(bool, Vec<usize>)>,
    followed: Rc<RefCell<Followed>>,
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
            opening: None,
            line: Rc::default(),
            of: None,
            followed: Rc::default(),
        }
    }

    /// Another model is there: nothing was folded by hand in it.
    pub fn let_go(&mut self) {
        self.by_hand.clear();
        self.long.clear();
        self.glide = None;
        self.opening = None;
        *self.line.borrow_mut() = Line::default();
        self.of = None;
    }

    /// A hand scrolls: what was on its way to be seen is not any more.
    fn let_hand_win(&mut self) {
        self.glide = None;
        *self.line.borrow_mut() = Line::default();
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

    /// A hand asked for more of a section that is open: it comes into sight as one that a hand unfolds.
    pub fn bring_up(&mut self, section: Section, is_whole: bool) {
        if self.is_open(section, is_whole) {
            self.laid.borrow_mut().bodies.remove(&section);
            self.opening = Some(section);
        }
    }

    /// A hand asked for a line that may not be drawn yet, as a movement is played whose slider comes under its line: it
    /// comes into sight once it is, and not again.
    pub fn bring_line(&mut self, id: &str) {
        *self.line.borrow_mut() = Line {
            id: Some(id.to_owned().into()),
            at: None,
        };
    }

    /// What says where the line `id` is drawn, for as long as it is the one that a hand asked for.
    pub fn measuring(&self, id: &str) -> Option<AnyElement> {
        if self.line.borrow().id.as_deref() != Some(id) {
            return None;
        }
        let (line, laid) = (self.line.clone(), self.laid.clone());
        let measure = canvas(
            move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                let top = f32::from(bounds.top()) - laid.borrow().origin;
                let at = Some((top, top + f32::from(bounds.size.height)));
                let mut line = line.borrow_mut();
                if line.at != at {
                    line.at = at;
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| {},
        );
        Some(measure.absolute().size_full().into_any_element())
    }

    /// What of a section is in sight, from the top of what it holds: the rest need not be drawn.
    pub fn seen(&self, section: Section) -> Option<(f32, f32)> {
        let laid = self.laid.borrow();
        let top = laid.top(section)? + TITLE;
        let scrolled = -f32::from(self.scroll.offset().y);
        Some((scrolled - top, scrolled - top + laid.room))
    }

    /// Scrolls to a line of a section, by its top and its bottom from the top of what that holds, as the keyboard
    /// is followed.
    pub fn bring(&mut self, section: Section, (top, bottom): (f32, f32), cx: &App) {
        let Some(place) = self.laid.borrow().top(section) else {
            return;
        };
        let start = place + TITLE;
        self.follow((start + top, start + bottom), cx);
    }

    /// Brings the stop that the keyboard went to into sight, by its top and its bottom in what is scrolled: a title
    /// at its place, anything else under the title held at the top and over those held at the foot after its section.
    /// One that is in sight does not move.
    fn follow(&mut self, (top, bottom): (f32, f32), cx: &App) {
        let laid = self.laid.borrow().clone();
        let tops: Vec<Option<f32>> = laid.order.iter().map(|it| laid.top(*it)).collect();
        // The section it is in: the last one that starts over it.
        let within = tops
            .iter()
            .rposition(|it| it.is_some_and(|it| it <= top + 0.5));
        let Some((at, start)) = within.and_then(|at| Some((at, tops[at]?))) else {
            return;
        };
        let scrolled = -f32::from(self.scroll.offset().y);
        let lowest = laid.lowest(laid.order.len() - 1 - at);
        let foot = scrolled + lowest;
        // Many titles leave little room between them: the air gives way before what is brought does.
        let between = foot - scrolled - TITLE;
        let air = f32::from(space::LG).min((between - (bottom - top)) / 2.0);
        let air = air.max(0.0);
        let to = match top - start < 0.5 {
            // A title starts its section.
            true if scrolled <= start && start + TITLE <= foot => return,
            true => start,
            false if bottom - top > between => top - TITLE,
            false if top < scrolled + TITLE + air => top - TITLE - air,
            false if bottom > foot - air => bottom + air - lowest,
            false => return,
        };
        self.glide_to(to, cx);
    }

    /// How high all of them are, as they were last laid out.
    pub fn height(&self) -> f32 {
        self.laid.borrow().all
    }

    /// Where the title of a section is drawn: where it is, held at the top, and at the foot under
    /// those that come before the ones after it.
    fn place(&self, at: usize, count: usize, top: f32) -> f32 {
        let laid = self.laid.borrow();
        let scrolled = -f32::from(self.scroll.offset().y);
        let below = |at: usize| {
            let top = laid.order.get(at).and_then(|it| laid.top(*it));
            top.unwrap_or(at as f32 * TITLE) - scrolled
        };
        // The first that is held at the foot: those after it are held under it.
        let first = (0..count).find(|it| below(*it) > laid.lowest(count - it));
        let held = first.filter(|first| at >= *first);
        let held = held.map(|first| laid.lowest(count - first) + (at - first) as f32 * TITLE);
        let place = top - scrolled;
        held.map_or(place, |held| place.min(held)).max(0.0)
    }

    /// Scrolls to a place over the panel's time.
    fn glide_to(&mut self, to: f32, cx: &App) {
        let laid = self.laid.borrow().clone();
        self.glide_within(to, laid.all - laid.room, cx);
    }

    /// The same, as far as `most` at the most.
    fn glide_within(&mut self, to: f32, most: f32, cx: &App) {
        let to = to.min(most).max(0.0);
        let from = -f32::from(self.scroll.offset().y);
        let at = moment(cx);
        let mut glide = Motion::settled(from);
        glide.animate(to, PANEL, at.now, at.is_calm);
        self.glide = Some(glide);
    }

    /// Brings the section that a hand unfolded into sight, once its body is laid out: its title at its place, and as
    /// much of what it holds as there is room for, over the titles held at the foot. One that shows enough of it already
    /// does not move.
    fn bring_in(&mut self, cx: &App) {
        let Some(section) = self.opening else { return };
        let laid = self.laid.borrow().clone();
        let (Some(top), Some(under)) = (laid.top(section), laid.at_foot(section)) else {
            // It is not drawn any more.
            self.opening = None;
            return;
        };
        let (Some(&body), Some(&height)) = (laid.bodies.get(&section), laid.heights.get(&section))
        else {
            return;
        };
        self.opening = None;
        let scrolled = -f32::from(self.scroll.offset().y);
        let lowest = laid.lowest(under - 1);
        let seen = lowest - (top - scrolled + TITLE);
        let to = match top < scrolled {
            true => top,
            false if seen < body.min(NEAR_FOOT) => (top + TITLE + body - lowest).min(top),
            false => return,
        };
        // It may be unfolding still: the scroll goes as far as it will go once it is open.
        let all = laid.all - height + TITLE + body;
        self.glide_within(to, all - laid.room, cx);
    }
}

impl ModelView {
    /// A title is clicked: what it holds comes in sight when it is further down, else it folds or
    /// unfolds. What a hand unfolds comes in sight.
    fn turn_section(&mut self, section: Section, is_whole: bool, cx: &mut Context<Self>) {
        let sections = &mut self.sections;
        let is_open = sections.is_open(section, is_whole);
        let laid = sections.laid.borrow().clone();
        let scrolled = -f32::from(sections.scroll.offset().y);
        let top = laid.top(section);
        let below = top.map(|top| top - scrolled);
        // Its title is held at the foot: what it holds is not in sight.
        let lowest = laid.at_foot(section).map(|under| laid.lowest(under));
        let is_under = below
            .zip(lowest)
            .is_some_and(|(below, lowest)| below > lowest);
        match (is_open, top) {
            (true, Some(top)) if is_under => sections.glide_to(top, cx),
            _ => {
                sections.by_hand.insert((section, is_whole), !is_open);
                sections.glide.take_if(|_| is_open);
                // It comes in sight once what it holds is laid out, and is measured again for it.
                sections.laid.borrow_mut().bodies.remove(&section);
                sections.opening = (!is_open).then_some(section);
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
            sections.opening = None;
            sections.of = Some(of);
        }
        sections.opening = Option::filter(sections.opening, |it| sections.is_open(*it, is_whole));
        sections.bring_in(cx);
        let asked = sections.line.borrow().at;
        if let Some(at) = asked {
            *sections.line.borrow_mut() = Line::default();
            sections.follow(at, cx);
        }
        let followed = sections.followed.borrow_mut().to.take();
        if let Some(stop) = followed {
            sections.follow(stop, cx);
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
        laid.borrow_mut().order = drawn.iter().map(|it| it.section).collect();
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
                    let (top, height) = (f32::from(bounds.top()), f32::from(bounds.size.height));
                    let mut laid = measured.borrow_mut();
                    let is_moved = laid.tops.insert(section, top) != Some(top);
                    if laid.heights.insert(section, height) != Some(height) || is_moved {
                        window.request_animation_frame();
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full();
            // The whole of it, which is laid out while it unfolds.
            let whole = laid.clone();
            let measure_body = canvas(
                move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                    let height = f32::from(bounds.size.height);
                    let mut laid = whole.borrow_mut();
                    if laid.bodies.insert(section, height) != Some(height) {
                        window.request_animation_frame();
                    }
                },
                |_, (), _, _| {},
            )
            .absolute()
            .size_full();
            let body = div().relative().child(body).child(measure_body);
            let id = SharedString::from(format!("section-{key}"));
            let body = presence(SharedString::from(format!("{key}-body")), is_open, body);
            let said = label.clone().unwrap_or_else(|| section.title().into());
            // The place of its title, which is drawn over, is its stop: the Tab key goes in the order things are
            // drawn, and the titles are drawn after all that they hold. Enter and Space press it; the pointer has the
            // title.
            let place = div()
                .id(SharedString::from(format!("{key}-stop")))
                .role(Role::Button)
                .aria_label(said)
                .aria_expanded(is_open)
                .flex_none()
                .h(px(TITLE))
                .on_any_mouse_down(|_, window, _| window.prevent_default())
                .on_click(cx.listener(move |view, event: &ClickEvent, _, cx| {
                    if event.mouse_position().is_none() {
                        view.turn_section(section, is_whole, cx);
                    }
                }))
                .test_support()
                .track_focus(&focus)
                .children(stop(focus.is_focused(window)));
            column = column.child(
                div()
                    .id(id)
                    .relative()
                    .flex()
                    .flex_col()
                    .child(measure)
                    .child(place)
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
                    // It is drawn over what is scrolled: a press on it is for it alone.
                    .occlude()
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
        // What the stops of Kassets' own say of themselves is read once all of them are laid out.
        let forget = canvas(|_, _, _| AT.set(None), |_, (), _, _| {});
        let (followed, origin_of) = (self.sections.followed.clone(), laid.clone());
        let follow = canvas(
            move |_, window: &mut Window, cx: &mut App| {
                let at = AT.take();
                let focus = window.focused(cx);
                let mut followed = followed.borrow_mut();
                // Once each time the keyboard moves: what has it may move by itself, or under a hand.
                if followed.focus == focus {
                    return;
                }
                followed.focus = focus;
                let Some(at) = at.filter(|_| window.last_input_was_keyboard()) else {
                    return;
                };
                let top = f32::from(at.top()) - origin_of.borrow().origin;
                followed.to = Some((top, top + f32::from(at.size.height)));
                window.request_animation_frame();
            },
            |_, (), _, _| {},
        );
        let column = div()
            .relative()
            .child(measure_all)
            .child(forget.absolute().size_full())
            .child(column)
            .child(follow.absolute().size_full());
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
            .on_scroll(cx.listener(|view, _, _, cx| {
                view.sections.let_hand_win();
                cx.notify();
            }))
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
            .id(part("line"))
            .relative()
            .w_full()
            .flex()
            .items_center()
            .gap(px(5.0))
            .h(px(28.0))
            .px(px(6.0))
            .rounded(px(7.0))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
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
        // Its stop is at its place, in what is scrolled: the title says when the keyboard is there.
        let has_keys = focus.is_focused(window) && window.last_input_was_keyboard();
        let ring = fade(part("ring"), has_keys, HOVER, window, cx);
        let ink = colors.ring_ink().opacity(ring);
        let ring_id = ElementId::Name(format!("{key}-focus-ring").into());
        let line = hoverable(line, move |line, hover| {
            line.bg(colors.hover.opacity(hover))
                .children((ring > 0.0).then(|| {
                    let frame = div().id(ring_id).absolute().inset_0().rounded(px(8.0));
                    frame.border_1().border_color(ink).test_support()
                }))
        });
        let focus = focus.clone();
        let button = div()
            .id(key)
            .role(Role::Button)
            .aria_label(label.unwrap_or_else(|| title.into()))
            .aria_expanded(is_open)
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, window, cx| {
                // The Tab key goes on from it, as from a button that is pressed.
                focus.focus(window, cx);
                view.turn_section(section, is_whole, cx);
            }))
            .child(line)
            .test_support();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(TITLE - 1.0))
            .pl(px(5.0))
            .pr(px(9.0))
            .child(button)
            .children(beside)
    }
}
