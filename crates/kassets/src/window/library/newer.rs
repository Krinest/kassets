//! The version of Kassets, at the end of the row of the tabs, and a newer one of its channel: what
//! changed, and what installs it, by the code of `ka update`. It is looked for as the window starts,
//! once a day at most and in the background; what fails then is not said, as nobody asked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_design_system::motion::{HOVER, PANEL};
use gpui_design_system::popover::Toggle;
use gpui_design_system::{
    Button, FollowFocus, Icon, Popover, Progress, ProgressRing, ScrollArea, Switch, Toast, Type,
    changed, enter, fade, growing, icon, look, palette, presence, pressable, toast,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, ElementId, Entity, FocusHandle, Hsla,
    InteractiveElement, IntoElement, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Transformation, Window, div, px, radians,
};
use kassets_core::settings::Channel;
use kassets_core::solids::grouped;
use kassets_core::state::VersionFound;

use super::Library;
use super::back::Day;
use super::unsaved::name_of;
use crate::output::{Error, shown};
use crate::update::{Action, Here, Update, Watch};
use crate::window::said::sentence;
use crate::window::variants::Of;

/// Between two looks at start.
const DAY: u64 = 24 * 60 * 60;
/// How many lines of what changed the card says: then how many more.
const MOST_CHANGES: usize = 6;
/// How many of what is not kept the card names.
const MOST_KEPT: usize = 4;
/// The width of what the card holds.
const WIDTH: f32 = 324.0;
/// What is under the card and above it in the window: the row of the tabs, the gap and a margin. The
/// card is never taller than what is left.
const AROUND: f32 = 72.0;
/// What stays in sight whatever the room: the head, the buttons and the line of the channels.
const FIXED: f32 = 152.0;
/// The least that each of the two parts that scroll keeps, and how tall the channels are when whole.
const LEAST: f32 = 72.0;
const CHANNELS_WHOLE: f32 = 176.0;
/// How often a download is looked at.
const BEAT: Duration = Duration::from_millis(100);
/// How long a window that closes waits for a download it stops: curl is ended within a beat of it.
const ENDING: Duration = Duration::from_secs(1);

const CHANNELS: [(Channel, &str, &str); 3] = [
    (
        Channel::Stable,
        "Stable",
        "The versions that were tried and accepted. The fewest changes.",
    ),
    (
        Channel::Beta,
        "Beta",
        "Each change as soon as it is merged, before it is accepted.",
    ),
    (
        Channel::Next,
        "Next",
        "The version after the one being tried, while it is made.",
    ),
];

/// The stops of the Tab key in the card, by the ids of their buttons.
const STOPS: [&str; 10] = [
    "version-install",
    "version-stop",
    "version-again",
    "version-retry",
    "version-look",
    "version-notes",
    "version-channels",
    "version-channel-stable",
    "version-channel-beta",
    "version-channel-next",
];

pub struct Newer {
    /// None until the window is told what it runs: nothing is drawn then.
    here: Option<Here>,
    popover: Entity<Popover>,
    stage: Stage,
    /// The one that is looked at. None for a build that was not published.
    channel: Option<Channel>,
    /// The one that `ka update` looks at: another one chosen here is kept once it installed.
    kept: Option<Channel>,
    looks_at_start: bool,
    /// The channels and the switch are in sight.
    is_unfolded: bool,
    is_looking: bool,
    /// Goes up with each question: the answer to one before is dropped.
    aim: u64,
    stops: HashMap<&'static str, FocusHandle>,
    /// Closed once the install that runs has ended, whatever it did.
    installing: Option<mpsc::Receiver<()>>,
    /// What each channel gave when it was last answered, by its name: one that cannot be asked says
    /// it again until an answer takes it away. Never said for another channel.
    found: HashMap<&'static str, Update>,
    /// That the look of the channel in use failed, while what was found for it is said.
    unreached: Option<Why>,
    /// What lies between the head and the buttons, and what lies under the line of the channels.
    scroll: (ScrollHandle, ScrollHandle),
}

enum Stage {
    /// Nothing newer is known, and why when it is said.
    Quiet(Option<Why>),
    Out(Update),
    Fetching(Update, Arc<Watch>),
    Installed(Update),
    Failed(Update, Why),
}

/// The card in three: the head and the buttons stay in sight, what lies between them scrolls.
struct Inside {
    head: Div,
    middle: Option<Div>,
    acts: Option<Div>,
}

impl Inside {
    fn of(head: Div, middle: impl IntoElement, acts: Div) -> Self {
        Self {
            head,
            middle: Some(div().child(middle)),
            acts: Some(acts),
        }
    }

    fn head(head: Div) -> Self {
        Self {
            head,
            middle: None,
            acts: None,
        }
    }
}

/// What went wrong, in plain words, and what the tool said of it.
#[derive(Clone)]
struct Why {
    said: String,
    detail: Option<String>,
}

impl Why {
    fn of(error: &Error) -> Self {
        Self {
            said: sentence(error.message()),
            detail: error.detail().map(str::to_owned),
        }
    }

    fn plain(said: String) -> Self {
        Self { said, detail: None }
    }
}

impl Newer {
    pub fn new(cx: &mut Context<Library>) -> Self {
        let (pill, card) = (cx.weak_entity(), cx.weak_entity());
        let popover = cx.new(|cx| {
            Popover::new(
                "version-card",
                move |is_open, toggle, window, cx| {
                    // The library draws it: it is there.
                    let drawn = pill.update(cx, |library, cx| {
                        library.pill_of_version(is_open, toggle, window, cx)
                    });
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                move |window, cx| {
                    let drawn = card.update(cx, |library, cx| library.card_of_version(window, cx));
                    drawn.unwrap_or_else(|_| div().into_any_element())
                },
                cx,
            )
            .label("Version of Kassets")
        });
        let stops = STOPS.map(|id| (id, cx.focus_handle().tab_stop(true)));
        Self {
            here: None,
            popover,
            stage: Stage::Quiet(None),
            channel: None,
            kept: None,
            looks_at_start: true,
            is_unfolded: false,
            is_looking: false,
            aim: 0,
            stops: stops.into_iter().collect(),
            installing: None,
            found: HashMap::new(),
            unreached: None,
            scroll: (ScrollHandle::new(), ScrollHandle::new()),
        }
    }

    fn version(&self) -> String {
        let here = self.here.as_ref().and_then(Here::version);
        here.unwrap_or_else(|| crate::version().to_owned())
    }

    /// Whether it is looked for at all: a build of a package is updated with the other packages, and
    /// one that was not published is not updated.
    fn is_updated_here(&self) -> bool {
        let here = self.here.as_ref();
        here.is_some_and(|here| here.version().is_some() && !here.is_of_a_package())
    }
}

/// Whether a day went by since it was looked for. A clock that went back looks again.
fn is_due(then: Option<u64>, now: u64) -> bool {
    match then {
        Some(then) => now < then || now - then >= DAY,
        None => true,
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn title_of(channel: Channel) -> &'static str {
    let found = CHANNELS.iter().find(|(it, ..)| *it == channel);
    found.map_or("", |(_, title, _)| title)
}

impl Library {
    /// Says the version of this build at the end of the tabs, and looks for a newer one when the
    /// window starts: once a day at most, as the state keeps it, and unless it was turned off.
    pub fn follow_versions(&mut self, here: Here, is_started: bool, cx: &mut Context<Self>) {
        self.newer.channel = here.channel();
        self.newer.kept = self.newer.channel;
        self.newer.looks_at_start = here.looks_at_start();
        self.newer.here = Some(here.clone());
        // What was known of another build is of no use.
        self.newer.stage = Stage::Quiet(None);
        self.newer.found.clear();
        self.newer.unreached = None;
        self.newer.aim += 1;
        self.newer.is_looking = false;
        cx.notify();
        let Some(keeper) = self.back.keeper().filter(|_| is_started) else {
            return;
        };
        if !self.newer.is_updated_here() || !self.newer.looks_at_start {
            return;
        }
        let (channel, aim) = (self.newer.channel, self.newer.aim);
        self.newer.is_looking = true;
        cx.spawn(async move |library, cx| {
            let day = cx.background_spawn(async move {
                let look = || {
                    let found = here.look(channel);
                    let kept = found.as_ref().ok().and_then(kept_of);
                    (
                        found.map_err(|failure| Why::of(&failure.into_error())),
                        kept,
                    )
                };
                keeper.look_once_a_day(now, is_due, look)
            });
            let day = day.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                let found = match day {
                    Day::Looked(found) => Some(found),
                    Day::Known(found) => found.and_then(|found| library.said_again(found)).map(Ok),
                };
                match found {
                    Some(found) => library.versions_looked(aim, false, found, cx),
                    None if library.newer.aim == aim => {
                        library.newer.is_looking = false;
                        cx.notify();
                    }
                    None => {}
                }
            });
        })
        .detach();
    }

    /// What another window found that day, when it is of this version and of this channel.
    fn said_again(&self, found: VersionFound) -> Option<Update> {
        let channel = self.newer.channel?;
        let is_same = found.from == self.newer.version() && found.channel == channel.name();
        is_same.then(|| Update {
            from: found.from,
            to: Some(found.to),
            channel: channel.name(),
            action: Action::Available,
            older: found.older,
            changes: found.changes,
            more: usize::try_from(found.more).unwrap_or(usize::MAX),
            size: found.size,
        })
    }

    /// What `ka update --check` says, in the background. What fails is said only when it was asked.
    fn look_for_versions(&mut self, is_asked: bool, cx: &mut Context<Self>) {
        let Some(here) = self.newer.here.clone() else {
            return;
        };
        self.newer.aim += 1;
        let aim = self.newer.aim;
        self.newer.is_looking = true;
        cx.notify();
        let channel = self.newer.channel;
        // Only of the channel that is kept: it is the one another window reads.
        let keeper = self.back.keeper().filter(|_| channel == self.newer.kept);
        cx.spawn(async move |library, cx| {
            let found = cx.background_spawn(async move {
                let found = here.look(channel);
                // What fails says nothing of what is out: what was found before stays.
                if let (Some(keeper), Ok(found)) = (keeper, &found) {
                    keeper.keep_found(now, kept_of(found).as_ref());
                }
                found
            });
            let found = found.await;
            let found = found.map_err(|failure| Why::of(&failure.into_error()));
            // The window may be closed.
            let _ = library.update(cx, |library, cx| {
                library.versions_looked(aim, is_asked, found, cx);
            });
        })
        .detach();
    }

    fn versions_looked(
        &mut self,
        aim: u64,
        is_asked: bool,
        found: Result<Update, Why>,
        cx: &mut Context<Self>,
    ) {
        let newer = &mut self.newer;
        if aim != newer.aim {
            return;
        }
        newer.is_looking = false;
        cx.notify();
        // What is being installed, or is, stays.
        if !matches!(newer.stage, Stage::Quiet(_) | Stage::Out(_)) {
            return;
        }
        let channel = newer.channel.map_or("", Channel::name);
        newer.unreached = None;
        newer.stage = match found {
            Ok(found) if found.action == Action::Available => {
                newer.found.insert(channel, found.clone());
                Stage::Out(found)
            }
            // Nothing newer is an answer: what was found before is gone.
            Ok(found) => {
                newer.found.remove(channel);
                Stage::Quiet(Some(Why::plain(match found.action {
                    Action::NoVersion => {
                        format!("No version in the {} channel yet.", found.channel)
                    }
                    _ => format!("The latest {}.", found.channel),
                })))
            }
            // What is said of the channel stays, and that it could not be asked is said beside.
            Err(why) if is_asked && matches!(newer.stage, Stage::Out(_)) => {
                newer.unreached = Some(why);
                return;
            }
            Err(why) if is_asked => Stage::Quiet(Some(why)),
            Err(_) => return,
        };
    }

    /// Installs what was found, as `ka update` does. Nothing else moves meanwhile.
    pub(super) fn install_version(&mut self, cx: &mut Context<Self>) {
        let found = match &self.newer.stage {
            Stage::Out(found) | Stage::Failed(found, _) => found.clone(),
            _ => return,
        };
        let (Some(here), Some(to)) = (self.newer.here.clone(), found.to.clone()) else {
            return;
        };
        // As `ka update --channel` keeps it: only once it installed.
        let newer = &self.newer;
        let channel = newer.channel.filter(|channel| Some(*channel) != newer.kept);
        let watch = Arc::new(Watch::default());
        self.newer.stage = Stage::Fetching(found, watch.clone());
        self.newer.aim += 1;
        self.newer.is_looking = false;
        cx.notify();
        let watched = watch.clone();
        let (ends, ended) = mpsc::channel::<()>();
        self.newer.installing = Some(ended);
        cx.spawn(async move |library, cx| {
            let installing = cx.background_spawn(async move {
                let _ends = ends;
                here.install(&to, channel, &watched)
            });
            let done = installing.await;
            let done = done.map_err(|failure| {
                let error = failure.into_error();
                let is_stopped = error.kind() == Some("stopped");
                (is_stopped, Why::of(&error))
            });
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.version_installed(done, cx));
        })
        .detach();
        self.follow_fetching(cx);
    }

    /// A download of the test, which goes on as long as it is not stopped.
    #[cfg(test)]
    pub(super) fn fetch_as_told(&mut self, watch: Arc<Watch>, cx: &mut Context<Self>) {
        if let Stage::Out(found) = &self.newer.stage {
            self.newer.stage = Stage::Fetching(found.clone(), watch);
            self.follow_fetching(cx);
        }
    }

    /// How far it is, while it is.
    fn follow_fetching(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |library, cx| {
            loop {
                cx.background_executor().timer(BEAT).await;
                let is_fetching = library.update(cx, |library, cx| {
                    cx.notify();
                    matches!(library.newer.stage, Stage::Fetching(..))
                });
                if !is_fetching.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// `done` fails with whether it was stopped: a failure that comes after a stop is said.
    fn version_installed(&mut self, done: Result<Update, (bool, Why)>, cx: &mut Context<Self>) {
        let Stage::Fetching(found, _) = &self.newer.stage else {
            return;
        };
        let found = found.clone();
        self.newer.stage = match done {
            Ok(_) => {
                // The one it was given is kept now.
                self.newer.kept = self.newer.channel;
                Stage::Installed(found)
            }
            // As it was before the click.
            Err((true, _)) => Stage::Out(found),
            Err((false, why)) => Stage::Failed(found, why),
        };
        cx.notify();
    }

    pub(super) fn stop_fetching(&mut self, cx: &mut Context<Self>) {
        if let Stage::Fetching(_, watch) = &self.newer.stage {
            watch.stop.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    /// The window closes: what is fetched is stopped, and waited for a moment. The process that ends
    /// would leave curl downloading, and its folder beside the program.
    pub(super) fn end_versions(&mut self) {
        if let Stage::Fetching(_, watch) = &self.newer.stage {
            watch.stop.store(true, Ordering::Relaxed);
        }
        if let Some(installing) = self.newer.installing.take() {
            let _ = installing.recv_timeout(ENDING);
        }
    }

    /// Looked at, and kept only once a version of it is installed, as `ka update --channel` keeps it:
    /// a card that is closed leaves `ka update` as it was.
    fn choose_channel(&mut self, channel: Channel, cx: &mut Context<Self>) {
        if self.newer.here.is_none() {
            return;
        }
        self.newer.channel = Some(channel);
        if matches!(self.newer.stage, Stage::Quiet(_) | Stage::Out(_)) {
            // What was found for this channel, and nothing of what was found for another.
            self.newer.unreached = None;
            self.newer.stage = match self.newer.found.get(channel.name()) {
                Some(found) => Stage::Out(found.clone()),
                None => Stage::Quiet(None),
            };
            self.look_for_versions(true, cx);
        }
        cx.notify();
    }

    fn switch_looking(&mut self, cx: &mut Context<Self>) {
        let Some(here) = &self.newer.here else {
            return;
        };
        let looks = !self.newer.looks_at_start;
        match here.look_at_start(looks) {
            Ok(()) => self.newer.looks_at_start = looks,
            // What is out, being installed or installed stays.
            Err(failure) => {
                let why = Why::of(&failure.into_error());
                if matches!(self.newer.stage, Stage::Quiet(_) | Stage::Out(_)) {
                    self.newer.stage = Stage::Quiet(Some(why));
                } else {
                    toast(
                        Toast::failure("The setting is not kept").detail(why.said),
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    /// At the end of the row of the tabs. Nothing until the window knows what it runs.
    pub(super) fn version_at_the_end(&self) -> Option<AnyElement> {
        self.newer.here.as_ref()?;
        let popover = div()
            .flex_none()
            .px(px(6.0))
            .child(self.newer.popover.clone());
        Some(popover.into_any_element())
    }

    /// What the pill says, whether it failed, and whether it waits for an answer.
    fn said_of_version(&self) -> (SharedString, bool, bool) {
        let version = self.newer.version();
        let to = |found: &Update| found.to.clone().unwrap_or_default();
        match &self.newer.stage {
            Stage::Quiet(_) => (version.into(), false, false),
            // It is not pushed: the card alone offers it.
            Stage::Out(found) if found.older => (version.into(), false, false),
            Stage::Out(found) => (format!("{} is out", to(found)).into(), false, true),
            Stage::Fetching(found, _) => (format!("Fetching {}", to(found)).into(), false, false),
            Stage::Installed(found) => {
                (format!("Open again for {}", to(found)).into(), false, true)
            }
            Stage::Failed(found, _) => (format!("{} not installed", to(found)).into(), true, true),
        }
    }

    fn pill_of_version(
        &mut self,
        is_open: bool,
        toggle: Toggle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (colors, sizes) = (palette(cx), look().sizes);
        let (words, is_failed, has_dot) = self.said_of_version();
        let is_quiet = match &self.newer.stage {
            Stage::Quiet(_) => true,
            Stage::Out(found) => found.older,
            _ => false,
        };
        let has_keys = toggle.focus().is_focused(window) && window.last_input_was_keyboard();
        let lit = fade("version-lit", is_open || has_keys, HOVER, window, cx);
        let read = changed(&ElementId::from("version-words"), &words, window, cx);
        let ink = match (is_failed, is_quiet) {
            (true, _) => colors.fail,
            (_, true) => colors.faint,
            _ => colors.text,
        };
        let dot = has_dot.then(|| {
            let (kind, dot_ink) = match is_failed {
                true => ("fail", colors.fail),
                false => ("new", colors.acc),
            };
            let dot = div().flex_none().size(px(6.0)).rounded_full().bg(dot_ink);
            enter(SharedString::from(format!("version-dot-{kind}")), 0, dot)
        });
        let share = match &self.newer.stage {
            Stage::Fetching(found, watch) => Some(share_of(found, watch)),
            _ => None,
        };
        let meter = share.map(|share| match share {
            Some(share) => div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(Progress::new("version-meter", share).w(px(34.0)))
                .child(
                    div()
                        .mono(11.0)
                        .child(format!("{}%", (share * 100.0) as u32)),
                )
                .into_any_element(),
            None => ProgressRing::unknown("version-ring").into_any_element(),
        });
        let said = match share {
            Some(Some(share)) => format!("{words}, {}%", (share * 100.0) as u32),
            _ => words.to_string(),
        };
        // The number alone is in figures of the same width.
        let text = match is_quiet {
            true => div().mono(11.5),
            false => div(),
        };
        // The meter says it, with its number.
        let is_measured = matches!(share, Some(Some(_)));
        let words = (!is_measured).then(|| text.opacity(read).child(words));
        let pill = div()
            .id("version-pill")
            .flex_none()
            .h(sizes.pill)
            .px(px(9.0))
            .flex()
            .items_center()
            .gap(px(7.0))
            .ui_text()
            .text_size(px(12.0))
            .text_color(ink)
            .cursor_pointer();
        let pill = pressable(pill, move |pill, hover, pressed| {
            let on = lit.max(hover).max(pressed);
            pill.rounded(px(7.0))
                .bg(colors.hover.opacity(on))
                .children(dot)
                .children(meter)
                .children(words)
        });
        // The popover gives its trigger a focus that the Tab key passes by.
        let focus = toggle.focus().clone().tab_stop(true);
        // The focus is given around what is drawn, after `test_support`: the kit wraps what it draws
        // in its own, which would tell a test nothing of a focus given before.
        div()
            .id("version")
            .role(Role::Button)
            .aria_label(said)
            .aria_expanded(is_open)
            .flex_none()
            .flex()
            .on_click(move |_, window, cx| toggle.call(window, cx))
            .child(pill)
            .test_support()
            .track_focus(&focus)
            .into_any_element()
    }

    fn card_of_version(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette(cx);
        let mut drawn = Vec::new();
        let inside = self.inside_of_card(&mut drawn, cx);
        // A window that is low: the head, the buttons and the line of the channels stay, and what is
        // between them and the channels scroll, each in the room that is left.
        let room = f32::from(window.viewport_size().height) - AROUND - FIXED;
        let room = room.max(2.0 * LEAST);
        // The same whether it is unfolded or folding: the channels do not jump while they fold.
        let channels = CHANNELS_WHOLE.min(room - LEAST);
        let foot = self.foot_of_card(&mut drawn, channels, window, cx);
        let channels = if self.newer.is_unfolded {
            channels
        } else {
            0.0
        };
        self.keep_keys_in_card(&drawn, window, cx);
        let middle = inside.middle.map(|middle| {
            let scroll = &self.newer.scroll.0;
            let area = ScrollArea::new("version-middle", scroll, px(room - channels));
            let area = area.fading(colors.card).child(middle);
            FollowFocus::new("version-middle", scroll, area)
        });
        let column = div()
            .px(px(14.0))
            .pt(px(13.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .child(inside.head)
            .children(middle)
            .children(inside.acts);
        div()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .ui_text()
            .text_color(colors.text)
            .child(growing("version-card-size", column))
            .children(foot)
            .into_any_element()
    }

    /// The keyboard never stays on a button that went away with what it did: Escape would close
    /// nothing.
    fn keep_keys_in_card(
        &self,
        drawn: &[&'static str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stops = &self.newer.stops;
        let is_lost = stops
            .iter()
            .any(|(id, focus)| !drawn.contains(id) && focus.is_focused(window));
        let first = drawn.first().and_then(|id| stops.get(id)).cloned();
        if let (true, Some(first)) = (is_lost, first) {
            window.defer(cx, move |window, cx| window.focus(&first, cx));
        }
    }

    fn button(&self, id: &'static str, button: Button, drawn: &mut Vec<&'static str>) -> Button {
        drawn.push(id);
        button.track_focus(&self.newer.stops[id])
    }

    fn inside_of_card(&self, drawn: &mut Vec<&'static str>, cx: &mut Context<Self>) -> Inside {
        let colors = palette(cx);
        let version = self.newer.version();
        let channel = self.newer.channel.map_or("", Channel::name);
        let have = format!("You have {version}, on the {channel} channel");
        let card = div().flex().flex_col();
        let to = |found: &Update| found.to.clone().unwrap_or_default();
        match &self.newer.stage {
            Stage::Quiet(why) => {
                let here = self.newer.here.as_ref();
                let is_package = here.is_some_and(Here::is_of_a_package);
                let sub = match why {
                    _ if is_package => {
                        "From a package of the system: it is updated with the other packages, not from here.".to_owned()
                    }
                    _ if !self.newer.is_updated_here() => {
                        "This build was not published, so it is not updated.".to_owned()
                    }
                    Some(why) => why.said.clone(),
                    None if self.newer.looks_at_start => {
                        "Looked for at start, once a day at most.".to_owned()
                    }
                    None => "Not looked for: it is off below.".to_owned(),
                };
                let detail = why.as_ref().and_then(|why| why.detail.clone());
                let head = card
                    .child(title("version-title", format!("Kassets {version}"), None))
                    .child(line("version-sub", sub, colors.faint, 12.0, 0.0))
                    .children(detail.map(|detail| said_by_the_tool(detail, cx)));
                if !self.newer.is_updated_here() {
                    return Inside::head(head);
                }
                let looking = presence(
                    "version-looking",
                    self.newer.is_looking,
                    div()
                        .pt(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(12.5))
                        .text_color(colors.mute)
                        .child(ProgressRing::unknown("version-looking-ring"))
                        .child(format!("Looking at the {channel} channel")),
                );
                let look = self.button(
                    "version-look",
                    Button::secondary("version-look", "Look now").disabled(self.newer.is_looking),
                    drawn,
                );
                let look = look.on_click(cx.listener(|library, _, _, cx| {
                    library.look_for_versions(true, cx);
                }));
                let acts = acts(look.into_any_element(), Some("ka update --check"), cx);
                Inside::of(head, looking, acts)
            }
            Stage::Out(found) => {
                let to = to(found);
                // What a channel gives that is older than what runs is not out: it is the last one.
                let said = match found.older {
                    true => format!("{to} is the last {channel} version"),
                    false => format!("Kassets {to} is out"),
                };
                let sub = line("version-sub", have, colors.faint, 12.0, 0.0);
                let head = card.child(title("version-title", said, None)).child(sub);
                let mut middle = div().flex().flex_col();
                if found.older {
                    let asked = format!("{to} is older than {version}. Install it?");
                    middle = middle.child(line("version-older", asked, colors.wait, 12.5, 8.0));
                }
                // What could not be asked is said again, as the last look said it.
                if let Some(why) = &self.newer.unreached {
                    let said = line(
                        "version-unreached",
                        why.said.clone(),
                        colors.fail,
                        12.5,
                        8.0,
                    );
                    middle = middle.child(said).children(
                        why.detail
                            .clone()
                            .map(|detail| said_by_the_tool(detail, cx)),
                    );
                }
                let install = Button::primary("version-install", format!("Install {to}"))
                    .leading(Icon::Lucide("download"));
                let install = self.button("version-install", install, drawn);
                let install = install.on_click(cx.listener(|library, _, _, cx| {
                    library.install_version(cx);
                }));
                let middle = middle.child(self.changes(found, drawn, cx));
                let acts = acts(install.into_any_element(), Some("ka update"), cx);
                Inside::of(head, middle, acts)
            }
            Stage::Fetching(found, watch) => {
                let to = to(found);
                let share = share_of(found, watch);
                let bar = match share {
                    Some(share) => Progress::new("version-progress", share),
                    None => Progress::indeterminate("version-progress"),
                };
                let bar = bar.label(format!("Fetching {to}"));
                let megabytes = |bytes: u64| format!("{:.1}", bytes as f64 / 1e6);
                let fetched = watch.fetched.load(Ordering::Relaxed);
                let how_far = match found.size {
                    Some(size) => format!("{} of {} MB. ", megabytes(fetched), megabytes(size)),
                    None => String::new(),
                };
                let said = format!(
                    "{how_far}The window goes on meanwhile; nothing changes until it is all there and checked."
                );
                let is_stopped = watch.stop.load(Ordering::Relaxed);
                let stop = Button::secondary("version-stop", "Stop fetching").disabled(is_stopped);
                let stop = self.button("version-stop", stop, drawn);
                let stop =
                    stop.on_click(cx.listener(|library, _, _, cx| library.stop_fetching(cx)));
                let head = card
                    .child(title("version-title", format!("Fetching {to}"), None))
                    .child(line("version-sub", have, colors.faint, 12.0, 0.0));
                let middle = div().child(div().pt(px(12.0)).child(bar)).child(line(
                    "version-how-far",
                    said,
                    colors.mute,
                    12.5,
                    8.0,
                ));
                Inside::of(head, middle, acts(stop.into_any_element(), None, cx))
            }
            Stage::Installed(found) => {
                let to = to(found);
                let glyph = icon(Icon::Lucide("circle-check"))
                    .size(px(14.0))
                    .text_color(colors.faint);
                let again = self.button(
                    "version-again",
                    Button::primary("version-again", "Open again"),
                    drawn,
                );
                let again = again.on_click(cx.listener(|library, _, window, cx| {
                    library.open_again(window, cx);
                }));
                let sub = format!("This window goes on with {version} until it opens again.");
                let head = card
                    .child(title(
                        "version-title",
                        format!("Kassets {to} is installed"),
                        Some(glyph.into_any_element()),
                    ))
                    .child(line("version-sub", sub, colors.faint, 12.0, 0.0));
                let acts = acts(again.into_any_element(), None, cx);
                Inside::of(head, self.what_comes_back(cx), acts)
            }
            Stage::Failed(found, why) => {
                let to = to(found);
                let glyph = icon(Icon::Warning).size(px(14.0)).text_color(colors.fail);
                let retry = self.button(
                    "version-retry",
                    Button::primary("version-retry", "Try again"),
                    drawn,
                );
                let retry = retry.on_click(cx.listener(|library, _, _, cx| {
                    library.install_version(cx);
                }));
                let before =
                    format!("{version} is as it was. `ka update`, in a terminal, says the same.");
                let head = card
                    .child(title(
                        "version-title",
                        format!("{to} is not installed"),
                        Some(glyph.into_any_element()),
                    ))
                    .child(line("version-sub", have, colors.faint, 12.0, 0.0));
                let middle = div()
                    .child(line(
                        "version-why",
                        why.said.clone(),
                        colors.fail,
                        12.5,
                        8.0,
                    ))
                    .children(
                        why.detail
                            .clone()
                            .map(|detail| said_by_the_tool(detail, cx)),
                    )
                    .child(line("version-before", before, colors.mute, 12.5, 8.0));
                let acts = acts(retry.into_any_element(), None, cx);
                Inside::of(head, middle, acts)
            }
        }
    }

    /// What changed, as `ka update` says it, six lines at most, then how many more and all the notes.
    fn changes(
        &self,
        found: &Update,
        drawn: &mut Vec<&'static str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = palette(cx);
        let shown_here = found.changes.iter().take(MOST_CHANGES);
        let lines = shown_here.enumerate().map(|(at, change)| {
            let id = SharedString::from(format!("version-change-{at}"));
            line(id, format!("• {}", shown(change)), colors.mute, 12.5, 0.0)
        });
        let more = found.changes.len().saturating_sub(MOST_CHANGES) + found.more;
        let to = found.to.clone().unwrap_or_default();
        let notes = self.button(
            "version-notes",
            Button::quiet("version-notes", format!("All the notes of {to}"))
                .leading(Icon::Lucide("external-link")),
            drawn,
        );
        let page = format!("https://github.com/Krinest/kassets/releases/tag/v{to}");
        let notes = notes.on_click(move |_, _, cx| cx.open_url(&page));
        let more = (more > 0).then(|| {
            line(
                "version-more",
                format!("and {} more", grouped(more as u64)),
                colors.faint,
                12.0,
                0.0,
            )
        });
        let foot = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(more)
            .child(notes);
        div()
            .pt(px(9.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(lines)
            .child(foot)
    }

    /// Where the window opens again, and what is not kept and comes back with it.
    fn what_comes_back(&self, cx: &mut Context<Self>) -> Div {
        let colors = palette(cx);
        let folder = self.opened_folder();
        let name = folder.as_deref().and_then(|folder| folder.file_name());
        let name = name.map(|name| shown(&name.to_string_lossy()));
        let mut models: Vec<PathBuf> = self
            .tabs
            .models()
            .map(|(_, row)| row.place.path.to_path_buf())
            .collect();
        for tried in self.kept.every_tried() {
            if !models.iter().any(|model| model == tried) {
                models.push(tried.to_owned());
            }
        }
        let waiting: Vec<(SharedString, String)> = models
            .iter()
            .filter_map(|model| Some((name_of(model), self.waits_on(model, cx)?)))
            .collect();
        let opens = match (&name, waiting.is_empty()) {
            (Some(name), true) => format!("It opens again on {name}, with its tabs."),
            (Some(name), false) => {
                format!("It opens again on {name}, as it is now. Nothing of this is lost:")
            }
            (None, _) => "It opens again as it is now.".to_owned(),
        };
        let rows = waiting
            .iter()
            .take(MOST_KEPT)
            .enumerate()
            .map(|(at, (model, words))| {
                let id = SharedString::from(format!("version-kept-{at}"));
                div()
                    .id(id)
                    .role(Role::ListItem)
                    .aria_label(format!("{model}, {words}"))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(3.0))
                    .text_size(px(12.5))
                    .child(
                        div()
                            .flex_none()
                            .size(px(6.0))
                            .rounded_full()
                            .bg(colors.mute),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(model.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.0))
                            .text_color(colors.faint)
                            .child(words.clone()),
                    )
                    .test_support()
            });
        let more = waiting.len().saturating_sub(MOST_KEPT);
        let more = (more > 0).then(|| {
            let words = format!("and {} more", grouped(more as u64));
            div()
                .px(px(10.0))
                .child(line("version-kept-more", words, colors.faint, 12.0, 0.0))
        });
        let list = (!waiting.is_empty()).then(|| {
            div()
                .id("version-kept")
                .mt(px(8.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(colors.line)
                .role(Role::List)
                .children(rows)
                .children(more)
        });
        div()
            .child(line("version-opens", opens, colors.mute, 12.5, 8.0))
            .children(list)
    }

    /// What waits on a model, as its tab says it. What is tried is counted, on the model and on each of
    /// its variants added up: nothing of it is lost.
    fn waits_on(&self, model: &Path, cx: &App) -> Option<String> {
        let said = self.kept.unkept(model)?;
        if !self.kept.is_tried(model) || self.kept.unsaved.contains(model) {
            return Some(said.to_owned());
        }
        let trials = &self.view.read(cx).trials;
        let counted = self.file_of(model).and_then(|file| {
            let tried = |of: &Of| {
                let changes = trials.of(of).filter(|_| trials.is_unkept(of));
                changes.map(|changes| (of.clone(), changes))
            };
            let variants = trials.variants.list(&file);
            let all = std::iter::once(Of::opened(&file))
                .chain(variants.iter().map(|variant| Of::on(&file, variant)))
                .filter_map(|of| tried(&of))
                .collect::<Vec<_>>();
            let all: Vec<_> = all.iter().map(|(of, changes)| (of, *changes)).collect();
            trials.counted_all(&all)
        });
        Some(match counted {
            Some(counted) => format!("{counted} tried"),
            None => "Something tried".to_owned(),
        })
    }

    /// The channel and the switch, folded at the foot, `room` tall at most once unfolded. Not while it is
    /// fetched, nor where nothing is looked for.
    fn foot_of_card(
        &self,
        drawn: &mut Vec<&'static str>,
        room: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let colors = palette(cx);
        let channel = self
            .newer
            .channel
            .filter(|_| self.newer.is_updated_here())?;
        if matches!(self.newer.stage, Stage::Fetching(..)) {
            return None;
        }
        let looks = match self.newer.looks_at_start {
            true => "looks once a day",
            false => "does not look",
        };
        let is_unfolded = self.newer.is_unfolded;
        let line_of = Button::quiet(
            "version-channels",
            format!("{} channel · {looks}", title_of(channel)),
        )
        .expanded(is_unfolded)
        .full_width();
        let line_of = self.button("version-channels", line_of, drawn);
        let unfold = |library: &mut Self, cx: &mut Context<Self>| {
            library.newer.is_unfolded = !library.newer.is_unfolded;
            cx.notify();
        };
        let line_of = line_of.on_click(cx.listener(move |library, _, _, cx| unfold(library, cx)));
        // The kit's own chevron is drawn by its lines only: this one is drawn over the end of the
        // button, in the ink of the faint text, and turns as the channels unfold.
        let turned = fade("version-channels-turned", is_unfolded, PANEL, window, cx);
        let turn = Transformation::rotate(radians(std::f32::consts::PI * turned));
        let chevron = icon(Icon::Chevron)
            .size(px(12.0))
            .text_color(colors.faint)
            .with_transformation(turn);
        let chevron = div()
            .id("version-channels-chevron")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(12.0))
            .flex()
            .items_center()
            .on_click(cx.listener(move |library, _, _, cx| unfold(library, cx)))
            .child(chevron)
            .test_support();
        let line_of = div().relative().w_full().child(line_of).child(chevron);
        let choices: Vec<Button> = CHANNELS
            .iter()
            .map(|(it, name, _)| {
                let id = match it {
                    Channel::Stable => "version-channel-stable",
                    Channel::Beta => "version-channel-beta",
                    Channel::Next => "version-channel-next",
                };
                let it = *it;
                let choice = Button::choice(id, *name, it == channel);
                let choice = if is_unfolded {
                    self.button(id, choice, drawn)
                } else {
                    choice
                };
                choice.on_click(cx.listener(move |library, _, _, cx| {
                    if library.newer.channel != Some(it) {
                        library.choose_channel(it, cx);
                    }
                }))
            })
            .collect();
        let sentence_of = CHANNELS.iter().find(|(it, ..)| *it == channel);
        let sentence_of = sentence_of.map_or("", |(_, _, sentence)| sentence);
        let is_unkept = self.newer.kept != Some(channel);
        let unkept = is_unkept.then(|| {
            let said = "Looked at here. Kept once a version of it is installed, as ka update --channel keeps it.";
            line("version-channel-kept", said.to_owned(), colors.mute, 12.0, 0.0)
        });
        let switch = Switch::new(
            "version-looks",
            self.newer.looks_at_start,
            "Look for a new version at start",
        )
        .hint("Once a day at most, in the background. GitHub is asked which versions exist; nothing is sent, nothing is installed without a click.")
        .tab_stop()
        .on_click(cx.listener(|library, _, _, cx| library.switch_looking(cx)));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .id("version-channel")
                    .flex()
                    .gap(px(6.0))
                    .role(Role::RadioGroup)
                    .aria_label("Channel")
                    .children(choices),
            )
            .child(line(
                "version-channel-said",
                sentence_of.to_owned(),
                colors.faint,
                12.0,
                0.0,
            ))
            .children(unkept)
            .child(
                div()
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(colors.line)
                    .child(switch),
            );
        let scroll = &self.newer.scroll.1;
        let area = ScrollArea::new("version-channels-body", scroll, px(room.max(LEAST)));
        let area = area.fading(colors.card).child(body);
        let area = FollowFocus::new("version-channels-body", scroll, area);
        let body = div().px(px(14.0)).pb(px(12.0)).child(area);
        Some(
            div()
                .border_t_1()
                .border_color(colors.line)
                .flex()
                .flex_col()
                .child(div().px(px(4.0)).py(px(4.0)).child(line_of))
                .child(presence("version-foot", is_unfolded, body)),
        )
    }
}

/// The share of the archive that is there: None when its size is not known.
fn share_of(found: &Update, watch: &Watch) -> Option<f32> {
    let size = found.size.filter(|size| *size > 0)?;
    let fetched = watch.fetched.load(Ordering::Relaxed);
    Some((fetched as f64 / size as f64).clamp(0.0, 1.0) as f32)
}

fn title(id: &'static str, words: String, glyph: Option<AnyElement>) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_label(words.clone())
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(14.0))
        .line_height(px(20.0))
        .semibold()
        .children(glyph)
        .child(words)
        .test_support()
}

/// A line of text of the card, `top` under what is before it.
fn line(
    id: impl Into<ElementId>,
    words: String,
    ink: Hsla,
    size: f32,
    top: f32,
) -> impl IntoElement {
    div()
        .id(id)
        .pt(px(top))
        .role(Role::Label)
        .aria_label(words.clone())
        .text_size(px(size))
        .line_height(px(size + 6.5))
        .text_color(ink)
        .child(words)
        .test_support()
}

/// Under a sentence in plain words, smaller: what the tool said.
fn said_by_the_tool(detail: String, cx: &mut Context<Library>) -> impl IntoElement + use<> {
    line("version-detail", detail, palette(cx).faint, 11.5, 3.0)
}

/// What is kept for another window to say it that day: what is out, not that nothing is.
fn kept_of(found: &Update) -> Option<VersionFound> {
    let is_out = found.action == Action::Available;
    Some(VersionFound {
        from: found.from.clone(),
        channel: found.channel.to_owned(),
        to: found.to.clone().filter(|_| is_out)?,
        older: found.older,
        changes: found.changes.clone(),
        more: found.more as u64,
        size: found.size,
    })
}

/// The button of the card, and the command that does the same beside it.
fn acts(button: AnyElement, command: Option<&'static str>, cx: &mut Context<Library>) -> Div {
    let colors = palette(cx);
    let command = command.map(|command| {
        div()
            .ml_auto()
            .mono(11.0)
            .text_color(colors.faint)
            .child(command)
    });
    div()
        .pt(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(button)
        .children(command)
}
