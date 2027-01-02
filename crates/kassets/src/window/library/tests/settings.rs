//! The settings of a script, changed by a hand on the controls of the panel. The script is run for
//! real, and so the test waits for it in real time.

use std::cell::RefCell;

use gpui_design_system::seen::colour;
use gpui_kit::{Hsla, Modifiers, MouseButton};
use kassets_core::changes::{
    self, Choices, Given, LayerChange, Mask, Setting, Share, Target, Tint,
};
use kassets_core::solids::Detail;

use super::by_hand::of_view;
use super::scripts::{trusted, workshop};
use super::*;
use crate::window::pose::Act;
use crate::window::trials::{Change, Way};

/// A top as wide as it is said, and a foot that a setting takes away.
pub(super) const STOOL: &str = "return ka.model({ version = 1,\n\
    settings = {\n\
    ka.length('width', 1, { min = 0.5, max = 3 }),\n\
    ka.switch('foot', true),\n\
    ka.length('foot_height', 0.5, { min = 0.2, max = 1 }),\n\
    },\n\
    make = function(s)\n\
    local parts = { ka.part('top', { ka.box(s.width, 0.1, 1) }) }\n\
    if s.foot then\n\
    table.insert(parts, ka.part('foot', { ka.box(0.1, s.foot_height, 0.1) }))\n\
    end\n\
    return ka.part('stool', parts)\n\
    end })";

/// The same after some work, for a hand to go on meanwhile.
fn slow() -> String {
    let work = "make = function(s)\nlocal sum = 0\nfor i = 1, 20000000 do sum += i end\n";
    STOOL.replace("make = function(s)\n", work)
}

pub(super) fn stool(text: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("a.kasset", text), ("b.kasset", text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("p");
    (bench, folder)
}

/// A window with room for the settings and a part, one over the other. That of the tests is low.
const WIDE: f32 = 1280.0;
const HIGH: f32 = 800.0;

impl Bench {
    fn has_settings(&mut self) -> bool {
        self.sees("setting-width")
    }

    fn has_part(&mut self) -> bool {
        self.sees("part-metal-track")
    }

    /// The first one under the whole model, wherever the keyboard is.
    fn choose_a_part(&mut self) {
        self.cx
            .update(|window, cx| window.click(("part", 1_usize), cx));
        self.settle();
    }

    /// The top of the foot of the panel.
    fn over_the_foot(&mut self) -> Pixels {
        let view = self.read(|library| library.view.clone());
        self.cx
            .update(|window, cx| window.viewport_size().height - view.read(cx).foot(window))
    }

    fn along(&mut self, id: &str, share: f32) -> Point<Pixels> {
        let id = SharedString::from(id.to_owned());
        let bounds = self.cx.update(|window, _| window.find(id).bounds());
        let across = bounds.size.width * share;
        gpui_kit::point(bounds.left() + across, bounds.center().y)
    }

    /// A hand takes a slider at a share of its line. It is not let go.
    pub(super) fn takes(&mut self, setting: &str, share: f32) {
        let at = self.along(&format!("setting-{setting}-track"), share);
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub(super) fn moves(&mut self, setting: &str, share: f32) {
        let at = self.along(&format!("setting-{setting}-track"), share);
        self.cx
            .simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub(super) fn lets_go(&mut self, setting: &str, share: f32) {
        let at = self.along(&format!("setting-{setting}-track"), share);
        self.cx
            .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    pub(super) fn drags(&mut self, setting: &str, shares: &[f32]) {
        self.takes(setting, shares[0]);
        for share in shares {
            self.moves(setting, *share);
        }
        self.lets_go(setting, shares[shares.len() - 1]);
        self.rests();
    }

    /// Until nothing is made any more.
    pub(super) fn rests(&mut self) {
        self.wait("the last model", |bench| {
            bench.read(|library| !library.is_awaiting() && !library.loader.is_awaited())
        });
        self.settle();
    }

    pub(super) fn choices(&self) -> Choices {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).trials.choices()
        })
    }

    pub(super) fn number(&self, setting: &str) -> f64 {
        match self.choices().get(setting) {
            Some(Given::Number(number)) => *number,
            other => panic!("{other:?}"),
        }
    }

    fn detail(&self) -> Detail {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            view.shown().expect("a model").settings.with.detail
        })
    }

    /// From the numbers of the whole model, in a window that is high enough for them.
    pub(super) fn looks_in_detail(&mut self, detail: Detail) {
        self.resize(WIDE, HIGH);
        // A second click would let it go.
        if !self.sees("model-detail-light") {
            self.click_row(0);
        }
        self.click(match detail {
            Detail::Fine => "model-detail-fine",
            Detail::Light => "model-detail-light",
        });
        self.rests();
    }

    fn goes(&mut self, way: Way) -> bool {
        let done = self
            .library
            .update(&mut self.cx, |library, cx| library.travel(way, cx));
        self.cx.run_until_parked();
        self.rests();
        done
    }
}

#[gpui_kit::test]
fn a_setting_is_dragged_and_the_model_follows(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let (camera, before) = (bench.looks(), content(&folder));
    let first = bench.reading();
    bench.takes("width", 0.2);
    bench.moves("width", 0.4);
    bench.wait("a new shape", |bench| bench.reading() != first);
    assert!(bench.width() > 1.0, "{}", bench.width());
    // To the end of the line, far out of the picture: the eyes wait for the hand.
    bench.moves("width", 1.0);
    bench.wait("the widest", |bench| (bench.width() - 3.0).abs() < 1e-4);
    bench.settle();
    assert_eq!(bench.looks(), camera);
    assert_eq!(bench.number("width"), 3.0);
    bench.lets_go("width", 1.0);
    bench.rests();
    assert_ne!(bench.looks(), camera);
    assert_eq!((bench.told(), bench.wrong()), (None, None));

    // It is tried, and nothing more: the project is as it was.
    assert!(bench.is_dotted(&folder.join("a.kasset")));
    assert_eq!(content(&folder), before);

    // The foot counts it as it does the parts.
    let foot = bench.label("part-unkept");
    assert_eq!(foot, "Not kept, 1 setting changed: Width");

    // One that stays in the picture does not move the eyes at all.
    let camera = bench.looks();
    bench.drags("width", &[0.9, 0.8]);
    assert!(bench.width() < 2.9);
    assert_eq!(bench.looks(), camera);

    // It is still there when its model comes back, which is made once.
    let width = bench.width();
    bench.press("escape");
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(1, How::Alone, cx);
    });
    bench.wait("the other", |bench| bench.shown().as_deref() == Some("b"));
    assert_eq!(bench.width(), 1.0);
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(0, How::Alone, cx);
    });
    bench.wait("the first", |bench| bench.shown().as_deref() == Some("a"));
    assert_eq!(bench.width(), width);
}

#[gpui_kit::test]
fn only_the_last_value_is_awaited(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(&slow(), cx);
    let seen = RefCell::new(vec![bench.width()]);
    bench.takes("width", 0.3);
    for share in [0.4, 0.5, 0.6, 0.7, 0.8] {
        bench.moves("width", share);
        assert!(!bench.sees("coming"));
    }
    bench.wait("the last", |bench| {
        let width = bench.width();
        let mut seen = seen.borrow_mut();
        if seen.last() != Some(&width) {
            seen.push(width);
        }
        bench.read(|library| !library.is_awaiting() && !library.loader.is_awaited())
            && (f64::from(width) - bench.number("width")).abs() < 1e-4
    });
    // Those between are not all made. Which ones are is a matter of how fast the machine is: the
    // first may be given up before it is started, and one more be made between two moves.
    let seen: Vec<f64> = seen.into_inner().into_iter().map(f64::from).collect();
    let last = bench.number("width");
    assert!((2..5).contains(&seen.len()), "{seen:?}");
    assert!((seen[seen.len() - 1] - last).abs() < 1e-4, "{seen:?}");
    // The hand is still there.
    assert!(!bench.sees("running"));
    bench.lets_go("width", 0.8);
    bench.rests();
}

/// What each kind of control says to a screen reader is longer then, and the row keeps its height.
#[gpui_kit::test]
fn a_setting_that_changes_nothing_stays_in_its_row(cx: &mut TestAppContext) {
    let settings = "ka.length('width', 1, { min = 0.5, max = 3 }),\n\
        ka.whole('boards', 4, { min = 2, max = 8 }),\n\
        ka.whole('screws', 4),\n\
        ka.switch('tied', false),\n\
        ka.choice('leg', 'a_foot', { 'a_foot', 'legs_4' }),\n\
        ka.choice('wood', 'oak', { 'pine', 'oak', 'walnut', 'ash', 'beech' }),\n";
    let text = STOOL.replace("ka.length('width', 1, { min = 0.5, max = 3 }),\n", settings);
    let (mut bench, _) = stool(&text, cx);
    bench.resize(WIDE, HIGH);
    for name in ["boards", "screws", "tied", "leg", "wood"] {
        let control = format!("setting-{name}");
        let row = bench.bounds(&format!("{control}-line"));
        let control = bench.bounds(&control);
        // The field of a number is a little higher than its row, read or not.
        let over = px(2.0);
        assert!(
            control.top() >= row.top() - over && control.bottom() <= row.bottom() + over,
            "{name}: {control:?} is out of {row:?}"
        );
    }
    assert_eq!(bench.label("setting-tied"), "Tied, changes nothing for now");
}

#[gpui_kit::test]
fn a_setting_that_was_not_read_is_grey(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let height = "setting-foot_height-track";
    assert_eq!(bench.label(height), "Foot height");
    bench.click("setting-foot");
    bench.rests();
    assert_eq!(bench.label(height), "Foot height, changes nothing for now");
    // It still works, for when it is read again.
    bench.drags("foot_height", &[0.9]);
    let tall = bench.number("foot_height");
    assert!(tall > 0.8, "{tall}");
    bench.click("setting-foot");
    bench.rests();
    assert_eq!(bench.label(height), "Foot height");
    assert_eq!(bench.number("foot_height"), tall);
    assert_eq!(bench.choices().len(), 1);
}

#[gpui_kit::test]
fn a_setting_goes_back_as_written(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    assert!(!bench.sees("setting-width-back") && !bench.sees("settings-menu"));
    bench.drags("width", &[0.4]);
    assert!(bench.sees("setting-width-back") && bench.sees("setting-width-dot"));
    bench.click("setting-width-back");
    bench.rests();
    assert_eq!((bench.width(), bench.choices().len()), (1.0, 0));
    assert!(!bench.sees("setting-width-back") && !bench.sees("setting-width-dot"));
    assert!(!bench.is_dotted(&file));

    // By the keys, on the slider that was just moved.
    bench.drags("width", &[0.4]);
    bench.press("delete");
    bench.rests();
    assert_eq!((bench.width(), bench.choices().len()), (1.0, 0));

    // All of them, in one step.
    bench.drags("width", &[0.4]);
    let width = bench.width();
    bench.click("setting-foot");
    bench.rests();
    assert_eq!(bench.choices().len(), 2);
    bench.click("settings-menu");
    bench.click("settings-as-written");
    bench.rests();
    assert_eq!((bench.width(), bench.choices().len()), (1.0, 0));
    assert!(bench.goes(Way::Undo));
    assert_eq!((bench.width(), bench.choices().len()), (width, 2));
}

#[gpui_kit::test]
fn one_gesture_is_one_undo(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.drags("width", &[0.3, 0.4, 0.5, 0.6]);
    let first = bench.width();
    bench.drags("width", &[0.7, 0.75, 0.8]);
    let second = bench.width();
    assert!(1.0 < first && first < second);
    let camera = bench.looks();
    assert!(bench.goes(Way::Undo));
    assert_eq!(bench.width(), first);
    assert!(bench.goes(Way::Undo));
    assert_eq!((bench.width(), bench.choices().len()), (1.0, 0));
    assert!(bench.goes(Way::Redo) && bench.goes(Way::Redo));
    assert_eq!((bench.width(), bench.looks()), (second, camera));
}

#[gpui_kit::test]
fn the_settings_are_those_of_the_whole_model(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.resize(WIDE, HIGH);
    // Nothing is chosen: the panel is of the whole model, whose look is folded.
    assert!(bench.has_settings() && !bench.has_part());
    assert!(bench.chosen_pieces().is_empty());
    bench.drags("width", &[0.4]);
    assert!(bench.width() > 1.0);
    assert!(bench.has_settings());

    // The script and back: they are as they were.
    bench.press("ctrl-e");
    assert!(!bench.has_settings());
    bench.press("ctrl-e");
    assert!(bench.has_settings());

    // A part has none, and they are back at once without it.
    bench.choose_a_part();
    assert!(!bench.has_settings() && bench.has_part());
    bench.calm(false);
    bench.tap("escape");
    for _ in 0..40 {
        assert!(bench.has_settings());
        bench.pass(16);
    }
}

#[gpui_kit::test]
fn what_paints_is_in_the_look_of_what_is_chosen(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.resize(WIDE, HIGH);
    let bounds =
        |bench: &mut Bench, id: &'static str| bench.cx.update(|window, _| window.find(id).bounds());
    // The whole model: the list, then its settings, then its look. Nothing of it is over the list.
    assert!(bench.has_settings());
    let list = bench
        .cx
        .update(|window, _| window.find(("part", 0_usize)).bounds());
    let (settings, look) = (bounds(&mut bench, "settings"), bounds(&mut bench, "look"));
    assert!(list.bottom() <= settings.top(), "{list:?} {settings:?}");
    assert!(settings.bottom() <= look.top(), "{settings:?} {look:?}");

    // A part has its look alone, and all that paints is in it.
    bench.choose_a_part();
    assert!(!bench.has_settings() && bench.has_part());
    let look = bounds(&mut bench, "section-look");
    for id in [
        "layer-add",
        "part-texture",
        "part-tint",
        "part-roughness-track",
        "part-metal-track",
    ] {
        let it = bounds(&mut bench, id);
        assert!(
            look.top() <= it.top() && it.bottom() <= look.bottom(),
            "{id}"
        );
    }

    // The settings are a click away: on the first line of the list.
    bench.click_row(0);
    assert!(bench.has_settings());
}

#[gpui_kit::test]
fn a_low_window_keeps_every_title_in_sight(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let bounds =
        |bench: &mut Bench, id: &'static str| bench.cx.update(|window, _| window.find(id).bounds());
    for height in [600.0, 700.0, 900.0] {
        bench.press("escape");
        bench.resize(WIDE, height);
        let foot = bench.over_the_foot();
        // Each title is over the foot, whole.
        for id in ["settings", "look", "numbers"] {
            let title = bounds(&mut bench, id);
            assert!(title.bottom() <= foot, "{id} at {height}: {title:?}");
        }
        bench.choose_a_part();
        // The list keeps its three rows, and the look of a part has all its controls in sight where the window has
        // room for both: in a lower one it scrolls under the list.
        let list = bounds(&mut bench, "parts");
        assert!(list.size.height >= px(84.0), "at {height}: {list:?}");
        if height >= 700.0 {
            let metal = bounds(&mut bench, "part-metal-track");
            assert!(metal.bottom() <= foot, "at {height}: {metal:?}");
        }
    }
}

#[gpui_kit::test]
fn settings_folded_by_hand_stay_folded(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.resize(WIDE, HIGH);
    bench.click("settings");
    assert!(!bench.has_settings());
    bench.choose_a_part();
    assert!(!bench.has_settings() && bench.has_part());
    bench.press("escape");
    assert!(!bench.has_settings() && !bench.has_part());

    // Unfolded by hand, they stay so too.
    bench.click("settings");
    assert!(bench.has_settings());
    bench.choose_a_part();
    bench.press("escape");
    assert!(bench.has_settings());
    bench.click("settings");
    assert!(!bench.has_settings());

    // Another model has its own.
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(1, How::Alone, cx);
    });
    bench.wait("the other", |bench| bench.shown().as_deref() == Some("b"));
    bench.settle();
    assert!(bench.has_settings());
}

#[gpui_kit::test]
fn the_detail_is_never_kept(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let before = content(&folder);
    bench.looks_in_detail(Detail::Light);
    assert_eq!(bench.detail(), Detail::Light);
    // It is no trial: nothing is marked, nothing can be undone.
    assert!(bench.choices().is_empty() && !bench.is_dotted(&folder.join("a.kasset")));
    assert!(!bench.goes(Way::Undo));
    assert_eq!(content(&folder), before);
    // Another value is seen in the same detail, and says nothing of it.
    bench.drags("width", &[0.4]);
    assert_eq!((bench.detail(), bench.choices().len()), (Detail::Light, 1));
    for index in [1, 0] {
        bench.library.update(&mut bench.cx, |library, cx| {
            library.show(index, How::Alone, cx);
        });
        bench.rests();
        assert_eq!(bench.detail(), Detail::Fine);
    }
    assert_eq!(bench.choices().len(), 1);
}

/// A script without settings, whose tube has fewer triangles when it is light.
const TUBE: &str = "return ka.model({ version = 1, make = function()\n\
    return ka.part('tube', { ka.turned({ { 0.01, 0 }, { 0.2, 0 }, { 0.2, 1 }, { 0.01, 1 } }) })\n\
    end })";

#[gpui_kit::test]
fn the_words_of_a_choice_are_read_as_a_name(cx: &mut TestAppContext) {
    let choices = "ka.choice('leg', 'a_foot', { 'a_foot', 'legs_4' }),\n\
        ka.choice('wood', 'oiled_oak', { 'raw_pine', 'oiled_oak', 'smoked_oak', 'walnut', 'black_ash' }),\n";
    let text = STOOL.replace("settings = {\n", &format!("settings = {{\n{choices}"));
    assert_ne!(text, STOOL);
    let (mut bench, _) = stool(&text, cx);
    bench.resize(WIDE, HIGH);
    assert_eq!(bench.label("setting-leg-legs_4"), "Legs 4");
    assert_eq!(bench.label("setting-wood"), "Oiled oak");
    // The word of the script is what is tried.
    bench.click("setting-leg-legs_4");
    bench.rests();
    let said = Given::Word("legs_4".to_owned());
    assert_eq!(bench.choices().get("leg"), Some(&said));
}

#[gpui_kit::test]
fn the_colours_of_a_choice_are_in_the_field_and_the_menu(cx: &mut TestAppContext) {
    let [oak, walnut] = [0xb98f5d, 0x5a3e2b].map(|it| Some(Hsla::from(gpui_kit::rgb(it))));
    let choice = "ka.choice('wood', 'oak', { 'oak', 'walnut', 'bare' },\n\
        { colours = { oak = '#b98f5d', walnut = '#5a3e2b' } }),\n";
    let text = STOOL.replace("settings = {\n", &format!("settings = {{\n{choice}"));
    assert_ne!(text, STOOL);
    let (mut bench, _) = stool(&text, cx);
    bench.resize(WIDE, HIGH);
    assert_eq!(colour("setting-wood-leading"), oak);
    bench.click("setting-wood");
    bench.settle();
    let marks = ["0", "1", "2"].map(|at| colour(format!("setting-wood-{at}-leading")));
    assert_eq!(marks, [oak, walnut, None]);

    bench.press("down");
    bench.press("enter");
    bench.rests();
    let said = Given::Word("walnut".to_owned());
    assert_eq!(bench.choices().get("wood"), Some(&said));
    assert_eq!(colour("setting-wood-leading"), walnut);
}

#[gpui_kit::test]
fn the_detail_is_with_the_triangles(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(TUBE, cx);
    bench.resize(WIDE, HIGH);
    // It is of the whole model, which the panel is of as the model opens.
    assert!(bench.sees("model-detail-light"));
    bench.click_row(0);
    let fine = bench.label("model-triangles");
    assert!(!bench.sees("line-light"));

    bench.looks_in_detail(Detail::Light);
    let light = bench.label("model-triangles");
    assert_ne!(light, fine);
    // It stays said without the numbers, and without the panel.
    assert_eq!(bench.label("line-light"), "Light detail");
    bench.press("escape");
    bench.press("p");
    assert!(!bench.sees("model-detail-light"));
    assert_eq!(bench.label("line-light"), "Light detail");
    bench.press("p");

    bench.looks_in_detail(Detail::Fine);
    assert_eq!(bench.label("model-triangles"), fine);
    assert!(!bench.sees("line-light"));
}

#[gpui_kit::test]
fn the_settings_of_a_script_have_no_detail(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.resize(WIDE, HIGH);
    assert!(bench.has_settings());
    // It is not one of them: it is with the numbers, under the last of them.
    assert!(!bench.sees("setting-detail-line"));
    let last = bench.bounds("setting-foot_height-line").bottom();
    let numbers = bench.bounds("numbers").top();
    assert!(last <= numbers, "{last:?} {numbers:?}");
    assert!(bench.sees("model-detail-light"));
}

#[gpui_kit::test]
fn a_part_that_a_setting_takes_away_is_not_said_to_be_gone(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.tries("stool/foot", 1.0);
    bench.click("setting-foot");
    bench.rests();
    assert_eq!(bench.waiting().len(), 1);
    let is_known = |bench: &Bench| bench.read(|library| library.making.is_at_rest());
    bench.wait("the parts", is_known);
    bench.settle();
    assert!(!bench.sees("waits"));
    // The script gives it with no settings any more.
    let text = STOOL.replace("ka.part('foot'", "ka.part('leg'");
    bench.save(&folder.join("a.kasset"), &text);
    bench.rests();
    bench.wait("the parts", is_known);
    bench.settle();
    assert!(bench.sees("waits"));
}

#[gpui_kit::test]
fn a_value_that_breaks_the_script_can_be_taken_back(cx: &mut TestAppContext) {
    let text = STOOL.replace(
        "make = function(s)\n",
        "make = function(s)\nassert(s.width < 2, 'too wide')\n",
    );
    let (mut bench, folder) = stool(&text, cx);
    bench.drags("width", &[0.3]);
    let width = bench.width();
    bench.drags("width", &[0.9]);
    let (_, what) = bench.wrong().expect("an error");
    assert!(what.contains("Too wide"), "{what}");
    // The last good model stays, and the control keeps what was said.
    assert_eq!((bench.width(), bench.told()), (width, None));
    assert!(bench.number("width") > 2.0);
    // As if it was opened again: there is still something to go back from.
    bench.save(&folder.join("a.kasset"), &format!("{text}\n"));
    bench.rests();
    assert!(bench.wrong().is_some() && bench.sees("setting-width"));
    assert!(bench.goes(Way::Undo));
    assert_eq!((bench.width(), bench.wrong()), (width, None));
}

/// With one that was never opened here: its trial comes from the disk.
#[gpui_kit::test]
fn a_model_whose_trial_breaks_it_is_shown_as_written(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.drags("width", &[0.9]);
    let text = STOOL.replace(
        "make = function(s)\n",
        "make = function(s)\nassert(s.width < 2, 'too wide')\n",
    );
    fs::write(folder.join("a.kasset"), text).unwrap();
    // The model that was kept in memory is of another text and other settings: it is forgotten.
    let refused = bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            let page = view.shown().map(Said::nothing);
            view.tell(page.expect("a model"), cx);
        });
        library.loader = Loader::with_scripts(
            Limits::default(),
            1 << 30,
            library.loader.scripts().clone(),
            || {},
        )
        .unwrap();
        library.ask(cx);
        library.is_awaiting()
    });
    assert!(refused);
    bench.rests();
    assert_eq!(bench.told(), None);
    assert_eq!(bench.width(), 1.0);
    assert!(
        bench
            .wrong()
            .is_some_and(|(_, what)| what.contains("Too wide"))
    );
    assert!(bench.number("width") > 2.0);
}

impl Bench {
    /// Whether the model that is shown has its exact light, and whether its masks were looked for.
    pub(super) fn is_whole(&self) -> [bool; 2] {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let id = view.shown().expect("a model").id();
            view.card()
                .and_then(|card| card.rests(id))
                .expect("a model")
        })
    }

    /// Lets a hand show another width, and stay where it is. The slider is held.
    fn stays(&mut self, share: f32) {
        let before = self.reading();
        self.takes("width", 0.2);
        self.moves("width", share);
        self.wait("a new shape", |bench| {
            let is_made = bench.read(|library| !library.loader.is_awaited());
            is_made && bench.reading() != before
        });
        self.settle();
    }
}

#[gpui_kit::test]
fn masks_are_not_made_while_a_setting_moves(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let wear = |library: &mut Library, cx: &mut Context<Library>| {
        library.view.update(cx, |view, cx| {
            let targets = vec![Target::Object("stool/top".to_owned())];
            let layer = view.trials.add_layer(&targets, &[]).unwrap();
            let tint = Setting::Tint(changes::Said::To(Tint([200, 30, 30])));
            for change in [
                LayerChange::Setting(tint),
                LayerChange::Strength(Share::new(1.0).unwrap()),
                LayerChange::Mask(Mask::Edges),
            ] {
                let change = Change::Done(change);
                view.trials.change(change, Some(layer), || targets.clone());
            }
            cx.notify();
        });
    };
    bench.library.update(&mut bench.cx, wear);
    bench.settle();
    assert!(bench.is_whole()[1], "the masks of the model that is still");
    bench.stays(0.5);
    assert!(!bench.is_whole()[1], "masks under the hand");
    bench.moves("width", 0.6);
    bench.rests();
    assert!(!bench.is_whole()[1], "masks under the hand");
    bench.lets_go("width", 0.6);
    bench.rests();
    assert!(bench.is_whole()[1], "no masks at rest");
}

#[gpui_kit::test]
fn the_exact_light_comes_at_rest(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    assert!(bench.is_whole()[0]);
    bench.stays(0.5);
    assert!(!bench.is_whole()[0], "the exact light under the hand");
    // A hand that does not move draws nothing more.
    let draws = bench.draws();
    bench.settle();
    assert_eq!(bench.draws(), draws);
    bench.lets_go("width", 0.5);
    bench.rests();
    assert!(bench.is_whole()[0], "no exact light at rest");
    let draws = bench.draws();
    bench.settle();
    assert_eq!(bench.draws(), draws);
}

/// Crates that are all different: their exact light is more draws than an image may ask for.
const YARD: &str = "return ka.model({ version = 1, make = function()
    local all = {}
    for i = 1, 130 do
        local crate = ka.part('crate_' .. i, { ka.box(0.1 + i * 0.001, 0.1, 0.1) })
        all[i] = crate:move(i % 12 * 0.3, 0, i // 12 * 0.3)
    end
    return ka.part('yard', all)
end })";

#[gpui_kit::test]
fn a_large_model_is_opened_before_its_light_is_exact(cx: &mut TestAppContext) {
    let (mut bench, _) = trusted(&[("yard.kasset", YARD)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    assert!(!bench.is_whole()[0], "it waited for its exact light");
    bench.settle();
    assert!(bench.is_whole()[0], "no exact light at rest");
}

#[gpui_kit::test]
fn the_same_picture_is_not_drawn_again_while_the_light_comes(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.calm(true);
    // Narrower than it was: the camera has not to step back once it is let go, over several images.
    bench.stays(0.1);
    bench.lets_go("width", 0.1);
    let draws = bench.draws();
    // One image alone: the light of a stool takes two or three.
    bench.pass(16);
    assert!(!bench.is_whole()[0], "it came at once");
    assert_eq!(bench.draws(), draws, "the same picture");
    bench.settle();
    assert!(bench.is_whole()[0], "no exact light at rest");

    // What changes meanwhile is drawn: here, the outline of what is chosen. The images of a click are
    // enough for the light of a stool to end among them.
    bench.stays(0.05);
    bench.lets_go("width", 0.05);
    let draws = bench.draws();
    bench
        .cx
        .update(|window, cx| window.click(("part", 1_usize), cx));
    assert!(bench.draws() > draws, "the outline waits for the light");
    bench.settle();
    assert!(bench.is_whole()[0], "no exact light at rest");
}

/// Of the chair of the project: a move, then the picture of its shape.
#[gpui_kit::test]
fn the_chair_follows_a_hand(cx: &mut TestAppContext) {
    let mut bench = workshop(cx);
    bench.wait("the chair", |bench| {
        bench.shown().as_deref() == Some("chair")
    });
    bench.settle();
    bench.press("p");
    // Away from the mark, which holds the slider.
    bench.takes("width", 0.5);
    bench.rests();
    let mut all = Vec::new();
    for share in [0.55, 0.65, 0.75, 0.85, 0.95] {
        let (first, draws) = (bench.reading(), bench.draws());
        let start = Instant::now();
        bench.moves("width", share);
        // Its pictures are sent over several images.
        while bench.reading() == first || bench.draws() == draws {
            assert!(start.elapsed() < Duration::from_secs(60), "the next shape");
            bench.library.update(&mut bench.cx, Library::woken);
            bench.cx.executor().advance_clock(Duration::from_millis(16));
            bench.cx.run_until_parked();
            bench.cx.update(|window, cx| window.simulate_next_frame(cx));
            bench.cx.run_until_parked();
        }
        all.push(start.elapsed());
        bench.rests();
    }
    all.sort();
    println!("a move -> its picture, of the chair: {all:?}");
    bench.lets_go("width", 0.95);
    bench.rests();
    assert_eq!((bench.told(), bench.wrong()), (None, None));
}

/// A stool that is as wide as a hall: its ends are written without millimetres.
fn hall() -> String {
    STOOL.replace("1, { min = 0.5, max = 3 }", "12, { min = 3, max = 24 }")
}

#[gpui_kit::test]
fn a_slider_keeps_its_line_from_one_value_to_the_next(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(&hall(), cx);
    let track = bench.bounds("setting-width-track");
    for typed in ["23.141", "24", "9.999", "10", "9.999", "24", "23.141"] {
        bench.click("setting-width-value");
        bench.press("ctrl-a");
        bench.write(typed);
        bench.press("enter");
        bench.rests();
        assert_eq!(bench.number("width"), typed.parse::<f64>().unwrap());
        assert_eq!(bench.bounds("setting-width-track"), track, "{typed}");
    }
    // Under the hand too, wherever it goes.
    for share in [0.1, 0.33, 0.77, 1.0, 0.5] {
        bench.drags("width", &[share]);
        assert_eq!(bench.bounds("setting-width-track"), track, "{share}");
    }
}

#[gpui_kit::test]
fn what_comes_at_the_end_of_a_line_moves_nothing(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(&hall(), cx);
    let track = bench.bounds("setting-width-track");
    assert!(!bench.sees("setting-width-back"));
    // The arrow that puts it back.
    bench.drags("width", &[0.6]);
    assert!(bench.sees("setting-width-back"));
    assert_eq!(bench.bounds("setting-width-track"), track);
    // The square that stops it.
    bench.tap("space");
    bench.settle();
    assert!(bench.sees("setting-width-play"));
    assert_eq!(bench.bounds("setting-width-track"), track);
    bench.tap("space");
    bench.rests();
    assert!(!bench.sees("setting-width-play"));
    bench.press("delete");
    bench.settle();
    assert!(!bench.sees("setting-width-back"));
    assert_eq!(bench.bounds("setting-width-track"), track);
}

impl Bench {
    /// Whether the times are written, as `KASSETS_TIMES` asks: the environment is shared by the tests.
    fn times_asked(&mut self, is_on: bool) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, _| view.timing.is_on = is_on);
        });
    }

    /// The lines that the times wrote.
    fn times(&self) -> Vec<String> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).timing.lines.clone()
        })
    }

    /// A hand takes the width, moves it, and lets it go once a new shape was seen.
    fn widens(&mut self) {
        let first = self.reading();
        self.takes("width", 0.2);
        self.moves("width", 0.6);
        self.wait("a new shape", |bench| bench.reading() != first);
        self.lets_go("width", 0.6);
        self.rests();
    }
}

/// What a line of the times says, in its order, each before its number.
const TIMES: [&str; 9] = [
    "script", "shapes", "meshes", "pictures", "facts", "measures", "gaps", "sent", "in all",
];

#[gpui_kit::test]
fn the_times_of_a_pose_are_said_when_asked(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.times_asked(true);
    bench.widens();
    let lines = bench.times();
    assert!(!lines.is_empty());
    let root = folder.to_string_lossy();
    for line in &lines {
        assert!(!line.contains(&*root), "{line}");
        let said = line
            .strip_prefix("a.kasset: ")
            .and_then(|it| it.strip_suffix(" ms"));
        let said = said.unwrap_or_else(|| panic!("{line}"));
        let said: Vec<(&str, f64)> = said
            .split(", ")
            .map(|it| {
                let (word, number) = it.rsplit_once(' ').unwrap_or_else(|| panic!("{line}"));
                (word, number.parse().unwrap_or_else(|_| panic!("{line}")))
            })
            .collect();
        let words: Vec<&str> = said.iter().map(|(word, _)| *word).collect();
        assert_eq!(words, TIMES, "{line}");
        assert!(said.iter().all(|(_, number)| *number >= 0.0), "{line}");
        // Each is rounded to a tenth.
        let counted: f64 = said[..8].iter().map(|(_, number)| number).sum();
        assert!(counted <= said[8].1 + 0.5, "{line}");
    }
    // One line for each pose that is shown, and none while nothing moves.
    bench.settle();
    assert_eq!(bench.times(), lines);
}

#[gpui_kit::test]
fn nothing_is_said_of_the_times_unless_asked(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.times_asked(false);
    bench.widens();
    assert_eq!(bench.times(), Vec::<String>::new());
    let holds = |library: &Library, cx: &App| library.view.read(cx).timing.holds_nothing();
    assert!(bench.library.read_with(&bench.cx, holds));
}

impl Bench {
    /// Whether how far the pieces of the model that is shown are from each other is measured.
    fn is_measured_apart(&self) -> bool {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            view.shown().expect("a model").measures.is_measured_apart()
        })
    }

    /// Whether the model that is shown was read without its gaps.
    fn was_read_without_gaps(&self) -> bool {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let read = view.shown().expect("a model").read.as_ref();
            read.is_some_and(|read| read.gaps_wait)
        })
    }

    fn to_know(&self) -> usize {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).to_know())
    }
}

#[gpui_kit::test]
fn what_is_judged_waits_for_the_hand(cx: &mut TestAppContext) {
    // A tag far from the stool, in a project that asks how far each piece may be from the others.
    let tag = "table.insert(parts, ka.part('tag', { ka.box(0.1, 0.1, 0.1):move(5, 0, 0) }))\n\
               return ka.part('stool', parts)";
    let tagged = STOOL.replace("return ka.part('stool', parts)", tag);
    let files = [
        ("a.kasset", &*tagged),
        ("b.kasset", &*tagged),
        ("kassets.toml", "[limits]\napart = 0.002\n"),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("p");
    bench.wait("the tag", |bench| bench.to_know() > 0);
    assert!(bench.is_measured_apart());
    let known = bench.to_know();

    // Under the hand, what was said stays as it was.
    bench.stays(0.5);
    assert!(!bench.is_measured_apart(), "measured under the hand");
    assert_eq!(bench.to_know(), known);
    bench.moves("width", 0.6);
    bench.rests();
    assert!(!bench.is_measured_apart(), "measured under the hand");
    assert_eq!(bench.to_know(), known);

    // At rest, the model that is there is measured: it is not read again for it.
    bench.lets_go("width", 0.6);
    bench.wait("the gaps", Bench::is_measured_apart);
    bench.rests();
    assert!(bench.was_read_without_gaps());
    assert_eq!(bench.to_know(), known);
}

impl Bench {
    /// What is said of the model that is shown, in its facts.
    fn findings(&self) -> Vec<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let facts = &view.shown().expect("a model").facts;
            facts.findings.iter().map(|it| it.what.clone()).collect()
        })
    }
}

/// Two legs of one name: what is checked of the stool says it.
fn legged() -> String {
    let legs = "table.insert(parts, ka.part('leg', { ka.box(0.1, 0.4, 0.1):move(-0.3, -0.2, 0) }))\n\
                table.insert(parts, ka.part('leg', { ka.box(0.1, 0.4, 0.1):move(0.3, -0.2, 0) }))\n\
                return ka.part('stool', parts)";
    STOOL.replace("return ka.part('stool', parts)", legs)
}

#[gpui_kit::test]
fn what_is_said_of_a_model_waits_for_the_hand_to_rest(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(&legged(), cx);
    bench.wait("the legs", |bench| bench.to_know() > 0);
    let (known, said) = (bench.to_know(), bench.findings());
    assert!(!said.is_empty());
    let words = bench.label("findings");

    // Under the hand, nothing is checked: what was said stays in its place, and says it waits.
    bench.stays(0.5);
    assert_eq!(
        bench.findings(),
        Vec::<String>::new(),
        "checked under the hand"
    );
    assert_eq!(bench.to_know(), known);
    let waiting = bench.label("findings");
    assert_ne!(waiting, words);
    bench.moves("width", 0.6);
    bench.rests();
    assert_eq!(
        bench.findings(),
        Vec::<String>::new(),
        "checked under the hand"
    );
    assert_eq!(bench.label("findings"), waiting);

    // At rest, the model that is there is checked, without being made again.
    bench.lets_go("width", 0.6);
    bench.wait("the findings", |bench| !bench.findings().is_empty());
    bench.rests();
    assert_eq!(bench.findings(), said);
    assert_eq!(bench.to_know(), known);
    assert_eq!(bench.label("findings"), words);
}

impl Bench {
    /// What was read of the model that is shown.
    fn read_of_it(&self) -> Loaded {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let read = view.shown().and_then(|shown| shown.read.clone());
            read.expect("a model that was read")
        })
    }

    /// Waits for what is checked of the model that is shown, which did not come with it.
    fn is_judged_after(&mut self) -> Vec<String> {
        let read = self.read_of_it();
        assert!(read.judging.is_some() && read.facts.findings.is_empty());
        self.wait("the findings", |bench| !bench.findings().is_empty());
        self.settle();
        assert_eq!(self.read_of_it().prepared.id, read.prepared.id);
        self.findings()
    }
}

#[gpui_kit::test]
fn a_letter_is_seen_before_what_takes_time_is_judged(cx: &mut TestAppContext) {
    let wide = legged().replace("s.width", "s.width * wide");
    let (mut bench, _) = super::typing::typing(&format!("local wide = 1\n{wide}"), cx);
    // The one that is opened, then the one of the letter.
    let said = bench.is_judged_after();
    let known = bench.to_know();
    let mut first = None;
    for (letter, width) in [("2", 2.0), ("3", 3.0)] {
        bench.types(letter);
        bench.wait_for_width_of_typed(width);
        assert_eq!(bench.is_judged_after(), said);
        assert_eq!(bench.to_know(), known);
        first.get_or_insert_with(|| bench.read_of_it().prepared.id);
    }

    // One that comes back was judged.
    bench.types("2");
    bench.wait_for_width_of_typed(2.0);
    let back = bench.read_of_it();
    assert_eq!(Some(back.prepared.id), first);
    assert!(back.judged().is_some());
    assert_eq!((bench.findings(), bench.to_know()), (said, known));

    // What is refused does not wait.
    bench.types("=");
    bench.wait("the error", |bench| bench.wrong().is_some());
}

#[gpui_kit::test]
fn what_was_said_stays_until_the_next_judgement(cx: &mut TestAppContext) {
    // As many boxes in the top as the first line says, and one more part from 4 on.
    let top = "local parts = { ka.part('top', { ka.box(s.width, 0.1, 1) }) }\n";
    let boxes = "local boxes = {}\n\
                 for i = 1, many do table.insert(boxes, ka.box(s.width, 0.1, 1):move(0, i, 0)) end\n\
                 local parts = { ka.part('top', boxes) }\n\
                 if many > 3 then\n\
                 table.insert(parts, ka.part('pad', { ka.box(0.1, 0.1, 0.1):move(2, 0, 0) }))\n\
                 end\n";
    let legged = legged();
    assert!(legged.contains(top));
    let text = format!("local many = 1\n{}", legged.replace(top, boxes));
    let limits = "[limits]\ntriangles = 20\n";
    let (mut bench, _) = trusted(&[("a.kasset", &*text), ("kassets.toml", limits)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("ctrl-e");
    bench.wait("the legs and the limit", |bench| bench.to_know() == 2);
    let (marked, red, judged) = of_view(&bench, ModelView::says);
    let first = judged.expect("it is judged").0.triangles;
    assert!(marked > 0);
    assert_eq!(red, 1);
    let words = bench.label("findings");

    // What is said each time that a model waits to be judged.
    let meanwhile = std::rc::Rc::new(RefCell::new(Vec::new()));
    let seen = meanwhile.clone();
    bench.library.update(&mut bench.cx, |library, cx| {
        let look = move |_: &mut Library, view: Entity<ModelView>, cx: &mut Context<Library>| {
            let view = view.read(cx);
            if view.shown().is_some_and(|shown| shown.waits_for_facts()) {
                seen.borrow_mut().push(view.says());
            }
        };
        cx.observe(&library.view, look).detach();
    });
    let types = |bench: &mut Bench, letter: &str| {
        let before = bench.reading();
        bench.types(letter);
        bench.wait("another model", |bench| bench.reading() != before);
        bench.is_done();
        bench.wait("the findings", |bench| !bench.findings().is_empty());
        bench.settle();
    };

    // The same parts: it all stays, with the number that is counted at once.
    types(&mut bench, "2");
    let said = meanwhile.take();
    assert!(!said.is_empty());
    for (still_marked, still_red, judged) in said {
        assert_eq!((still_marked, still_red), (marked, 1));
        let (facts, _) = judged.expect("something is said");
        assert_eq!(facts.triangles, first + 12);
        assert!(!facts.findings.is_empty());
    }
    assert_eq!(bench.label("findings"), words);

    // Another part: nothing of the model before is said of this one.
    types(&mut bench, "4");
    let said = meanwhile.take();
    assert!(!said.is_empty());
    for (marked, red, judged) in said {
        assert_eq!((marked, red), (0, 0));
        assert!(judged.is_none());
    }
    assert_eq!(bench.label("findings"), words);
}

#[gpui_kit::test]
fn what_was_said_says_that_it_waits_once_it_is_long(cx: &mut TestAppContext) {
    let wide = legged().replace("s.width", "s.width * wide");
    let (mut bench, _) = super::typing::typing(&format!("local wide = 1\n{wide}"), cx);
    bench.wait("the legs", |bench| bench.to_know() > 0);
    bench.settle();
    let words = bench.label("findings");
    assert!(!words.is_empty());

    bench.holds_judgement(true);
    let types = |bench: &mut Bench, letter: &str| {
        let before = bench.reading();
        bench.types(letter);
        bench.wait("another model", |bench| bench.reading() != before);
        bench.pass(16);
    };
    types(&mut bench, "2");
    assert_eq!(bench.label("findings"), words);
    bench.pass(1000);
    let waiting = format!("{words}, being checked");
    assert_eq!(bench.label("findings"), waiting);
    // Another letter does not begin it again.
    types(&mut bench, "3");
    assert_eq!(bench.label("findings"), waiting);

    bench.holds_judgement(false);
    bench.wait("the findings", |bench| !bench.findings().is_empty());
    bench.settle();
    assert_eq!(bench.label("findings"), words);
}

#[gpui_kit::test]
fn what_is_judged_comes_once_nothing_moves(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(&legged(), cx);
    let said = bench.is_judged_after();
    // Under the hand, however long it stays there.
    bench.stays(0.5);
    let left = bench.read_of_it();
    assert!(left.judged().is_none(), "judged under the hand");
    bench.moves("width", 0.6);
    bench.rests();
    let last = bench.read_of_it();
    assert!(last.prepared.id != left.prepared.id);
    assert!(last.judged().is_none(), "judged under the hand");

    // Then the model that is there, and not the one that was left.
    bench.lets_go("width", 0.6);
    bench.wait("the findings", |bench| !bench.findings().is_empty());
    bench.rests();
    assert_eq!(bench.findings(), said);
    assert!(last.judged().is_some());
    assert!(left.judged().is_none(), "judged for nobody");
}

/// The thread of a test is that of its window.
#[gpui_kit::test]
fn a_model_that_comes_is_laid_out_away_from_the_window(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let found_in = |bench: &Bench| {
        let found_in = of_view(bench, |view| view.shown()?.parts.found_in());
        found_in.expect("all is found with the model")
    };
    assert_ne!(found_in(&bench), thread::current().id());
    // The loader counts what it holds.
    let laid_out = bench.read_of_it().laid_out.clone();
    assert!(laid_out.expect("it is laid out").bytes > 0);
    let before = bench.reading();
    bench.drags("width", &[0.4, 0.9]);
    assert_ne!(bench.reading(), before);
    assert_ne!(found_in(&bench), thread::current().id());
}

#[gpui_kit::test]
fn a_slider_does_not_find_the_looks_again(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let wear = |library: &mut Library, cx: &mut Context<Library>| {
        library.view.update(cx, |view, cx| {
            let tint = Setting::Tint(changes::Said::To(Tint([200, 30, 30])));
            let change = Change::Done(LayerChange::Setting(tint));
            let targets = || vec![Target::Object("stool/top".to_owned())];
            view.trials.change(change, None, targets);
            cx.notify();
        });
    };
    bench.library.update(&mut bench.cx, wear);
    bench.settle();
    let found = |bench: &Bench| of_view(bench, |view| view.trials.found());
    let (before, reading) = (found(&bench), bench.reading());
    assert!(before > 0);
    bench.drags("width", &[0.4, 0.7, 0.9]);
    assert_ne!(bench.reading(), reading);
    assert_eq!(found(&bench), before);
    let unkept = of_view(&bench, |view| view.trials.unkept());
    let settings: Vec<&str> = unkept.settings.iter().map(|it| it.as_ref()).collect();
    assert_eq!((unkept.count, settings), (1, vec!["width"]));

    // A setting that takes a part away gives a model with looks of its own.
    bench.click("setting-foot");
    bench.rests();
    assert!(found(&bench) > before);
}

#[gpui_kit::test]
fn the_rows_are_found_once_while_the_camera_turns(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.resize(WIDE, HIGH);
    bench.choose_a_part();
    // Until those that are the same are counted.
    bench.settle();
    let made = |bench: &Bench| of_view(bench, |view| view.parts.made());
    let (before, draws) = (made(&bench), bench.draws());
    assert!(before.iter().all(|made| *made > 0));
    for _ in 0..4 {
        let turn = |library: &mut Library, cx: &mut Context<Library>| {
            let act = Act::Turn(12.0, 0.0);
            library.view.update(cx, |view, cx| view.act(act, cx));
        };
        bench.library.update(&mut bench.cx, turn);
        bench.settle();
    }
    assert!(bench.draws() >= draws + 4);
    assert_eq!(made(&bench), before);
}

#[gpui_kit::test]
fn the_look_of_the_whole_model_is_found_once_while_nothing_changes(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    bench.resize(WIDE, HIGH);
    // Folded, its layers are looked for all the same: the page of the textures may be about one.
    bench.settle();
    let found = |bench: &Bench| of_view(bench, |view| (view.look_found(), view.parts.made()));
    let folded = found(&bench);
    bench.click("look");
    bench.settle();
    let (before, draws) = (found(&bench), bench.draws());
    assert!(before.0 > folded.0, "nothing is said of the look");
    for _ in 0..4 {
        let turn = |library: &mut Library, cx: &mut Context<Library>| {
            let act = Act::Turn(12.0, 0.0);
            library.view.update(cx, |view, cx| view.act(act, cx));
        };
        bench.library.update(&mut bench.cx, turn);
        bench.settle();
    }
    assert!(bench.draws() >= draws + 4);
    assert_eq!(found(&bench), before);

    // Another look of a part is found, without a word to say so.
    let tint = |library: &mut Library, cx: &mut Context<Library>| {
        library.view.update(cx, |view, cx| {
            let tint = Setting::Tint(changes::Said::To(Tint([200, 30, 30])));
            let change = Change::Done(LayerChange::Setting(tint));
            let targets = || vec![Target::Object("stool/top".to_owned())];
            view.trials.change(change, None, targets);
            cx.notify();
        });
    };
    bench.library.update(&mut bench.cx, tint);
    bench.settle();
    assert!(found(&bench).0 > before.0);
}

#[gpui_kit::test]
fn what_is_said_of_the_model_before_chooses_no_part_of_this_one(cx: &mut TestAppContext) {
    // A narrow stool has one more part, before those that are said.
    let pad = "if s.width < 0.9 then\n\
               table.insert(parts, 1, ka.part('pad', { ka.box(0.1, 0.1, 0.1) }))\n\
               end\n\
               if s.foot then";
    let (mut bench, _) = stool(&legged().replace("if s.foot then", pad), cx);
    bench.wait("the legs", |bench| bench.to_know() > 0);
    bench.click("findings");
    // Under the hand, this one is not judged.
    bench.stays(0.05);
    assert!(bench.findings().is_empty());
    bench.click("finding-SameName");
    let chosen: Vec<String> = of_view(&bench, |view| {
        let tree = view.parts.tree();
        let names = view.parts.chosen().iter().filter_map(|row| tree.get(*row));
        names.map(|part| part.name.to_string()).collect()
    });
    assert!(
        chosen.iter().all(|name| name.starts_with("leg")),
        "{chosen:?}"
    );
}
