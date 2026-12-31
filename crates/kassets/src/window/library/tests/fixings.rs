//! What holds two parts together, in the window: `Fixings` in the panel, its marks, and what it lights. The
//! script runs for real.

use kassets_core::fixings::Near;
use kassets_render::Told;

use super::scripts::trusted;
use super::*;
use crate::window::view::DrawnPoint;

const ON: &str = "[modules]\ndestruction = true\n";
const OFF: &str = "[modules]\ndestruction = false\n";

/// A leaf on two hinges, 5 mm from its post, which stands in the ground, and a lamp that nothing holds.
const GATE: &str = "\
local timber = ka.matter('timber', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
local post = ka.part('post', { ka.box(0.12, 1.4, 0.12) }, { matter = timber })
local leaf = ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }, { matter = timber })
local hinge = ka.point('hinge', { role = 'hinge' }):holds('post', 'leaf')
return ka.part('gate', {
post:move(0, 0.7, 0),
leaf:move(0.065, 0.7, 0),
hinge:move(0.0625, 1.1, 0):named('hinge_top'),
hinge:move(0.0625, 0.3, 0):named('hinge_low'),
ka.point('foot', { role = 'footing' }):anchors('post'),
ka.part('lamp', { ka.box(0.1, 0.5, 0.1):move(5, 0.25, 0) }) })
end })
";

/// The rows of the list, which are the parts too.
const POST: usize = 1;
const LEAF: usize = 2;
const TOP: usize = 3;
const FOOT: usize = 5;
const LAMP: usize = 6;

/// A model in its tab, in a window that has room for all of its panel. `modules` is what the project says.
fn gate(text: &str, modules: &str, cx: &mut TestAppContext) -> Bench {
    let (mut bench, _) = trusted(&[("gate.kasset", text), ("kassets.toml", modules)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1500.0, 1200.0);
    bench
}

/// One hinge more than a section comes open with.
fn with_hinges() -> String {
    let hinge = "hinge:move(0.0625, 1.1, 0):named('hinge_top'),";
    let more = (0..11).map(|at| {
        let height = 0.35 + 0.05 * f64::from(at);
        format!("hinge:move(0.0625, {height}, 0):named('hinge_{at}'),\n")
    });
    GATE.replace(hinge, &format!("{hinge}\n{}", more.collect::<String>()))
}

impl Bench {
    fn of_fixings<R>(&self, read: impl FnOnce(&ModelView) -> R) -> R {
        self.library
            .read_with(&self.cx, |library, cx| read(library.view.read(cx)))
    }

    /// The marks of the points that hold something.
    fn fixings_marked(&self) -> Vec<DrawnPoint> {
        let points = self.of_fixings(|view| view.marks().points.clone());
        points.into_iter().filter(|point| point.is_held).collect()
    }

    /// The parts that are lit, and how many pieces are.
    fn fixing_lit(&self) -> (Vec<usize>, usize) {
        self.of_fixings(ModelView::fixing_lit)
    }

    /// The pointer goes there, and nothing is pressed.
    fn goes_over(&mut self, id: &'static str) {
        let bounds = |window: &mut Window, _: &mut App| window.find(id).bounds();
        let at = self.cx.update(bounds).center();
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.settle();
    }

    /// Over the bar, which lights nothing.
    fn goes_away(&mut self) {
        self.goes_over("points");
    }
}

#[gpui_kit::test]
fn the_fixings_of_a_model_are_listed(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    assert_eq!(bench.label("fixing-0"), "hinge_top, hinge, post, leaf");
    assert_eq!(bench.label("fixing-1"), "hinge_low, hinge, post, leaf");
    assert_eq!(bench.label("fixing-2"), "foot, footing, post, outside");
    assert!(!bench.sees("fixing-3") && !bench.sees("fixings-off"));
    // Of a part, those that it is in. Of a point, its own.
    bench.click_row(LEAF);
    assert_eq!(bench.label("fixings"), "Fixings, 2");
    bench.click_row(FOOT);
    assert_eq!(bench.label("fixing-0"), "foot, footing, post, outside");
    assert!(!bench.sees("fixing-1"));
    bench.click_row(LAMP);
    assert!(!bench.sees("section-fixings"));
}

#[gpui_kit::test]
fn a_fixing_that_holds_nothing_is_said_first(cx: &mut TestAppContext) {
    let away = GATE.replace("hinge:move(0.0625, 0.3, 0)", "hinge:move(0.1, 0.3, 0)");
    let mut bench = gate(&away, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 3, 1 holds nothing");
    let why = "The fixing \"hinge_low\" is 0.04 m from the part \"post\": 0.01 m at most. Move the point, \
               or name the part that it is on.";
    let said = format!("hinge_low, hinge, post, leaf, {why}");
    assert_eq!(bench.label("fixing-0"), said);
    assert_eq!(bench.label("fixing-1"), "hinge_top, hinge, post, leaf");

    // A part that is hidden takes its fixings away, and says it.
    bench.click_row(LEAF);
    bench.press("h");
    bench.press("escape");
    assert_eq!(bench.label("fixings"), "Fixings, 3, 2 hold nothing");
    let why = "The fixing \"hinge_top\" is left out: a variant hides the part \"leaf\".";
    let said = format!("hinge_top, hinge, post, leaf, {why}");
    assert_eq!(bench.label("fixing-0"), said);
}

#[gpui_kit::test]
fn a_line_lights_both_its_parts_and_is_gone_to(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());
    bench.goes_over("fixing-0");
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
    bench.goes_over("fixing-2");
    assert_eq!(bench.fixing_lit(), (vec![POST], 0));
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());

    // A click goes near what it holds, and chooses no part.
    let before = bench.looks().0;
    bench.click("fixing-0");
    assert!(bench.looks().0.distance < before.distance);
    bench.goes_away();
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
    assert!(bench.chosen_pieces().is_empty());
    bench.press("escape");
    assert!(bench.fixing_lit().0.is_empty());
    // The keyboard is still on its line.
    bench.press("enter");
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
    // Another choice lets go of it.
    bench.click_row(POST);
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());
}

#[gpui_kit::test]
fn a_mark_chooses_the_line_of_its_fixing(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    let rows = |bench: &Bench| {
        let mut rows: Vec<usize> = bench.fixings_marked().iter().map(|it| it.row).collect();
        rows.sort_unstable();
        rows
    };
    // Nobody asked for the points: those that hold something come with their list.
    assert_eq!(rows(&bench), [TOP, TOP + 1, FOOT]);
    let looks = bench.looks();
    let marks = bench.fixings_marked();
    let foot = marks.iter().find(|it| it.row == FOOT).expect("its mark");
    assert_eq!(foot.name.as_deref(), Some("foot"));
    bench.cx.simulate_click(foot.at, Modifiers::none());
    bench.settle();
    bench.goes_away();
    assert_eq!(bench.fixing_lit(), (vec![POST], 0));
    assert!(bench.chosen_pieces().is_empty());
    assert_eq!(bench.looks(), looks);

    // Of a part, those of its list. Folded, there is none, and a point is chosen as any other.
    bench.click_row(LEAF);
    assert_eq!(rows(&bench), [TOP, TOP + 1]);
    bench.press("escape");
    bench.click("fixings");
    assert!(bench.fixings_marked().is_empty());
    bench.press("shift-p");
    bench.cx.simulate_click(foot.at, Modifiers::none());
    bench.settle();
    let chosen = bench.of_fixings(|view| view.parts.chosen().to_vec());
    assert_eq!(chosen, [FOOT]);
}

#[gpui_kit::test]
fn the_pieces_that_carry_a_fixing_are_lit_with_it(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    // Before they are made, the parts are said alone.
    assert_eq!(bench.label("fixing-0"), "hinge_top, hinge, post, leaf");
    bench.press("shift-b");
    bench.wait("its pieces", |bench| {
        bench.of_fixings(|view| view.pieces_drawn().is_some())
    });
    bench.settle();
    let told: Told = bench
        .of_fixings(ModelView::shards)
        .expect("they were asked for")
        .told();
    let made_of = bench.of_fixings(|view| {
        let read = view.shown().and_then(|shown| shown.read.clone());
        read.expect("it was read").script.made_of.clone()
    });
    // As the pieces of `ka inspect` are found.
    let pieces: Vec<u32> = made_of.fixings[0]
        .ends
        .all()
        .iter()
        .map(|end| {
            let at = *told.parts[end.part].as_ref().unwrap().as_ref().unwrap();
            let own = told.breaks[at].as_ref().unwrap().as_ref().unwrap();
            let near = Near::of_broken(&own.broken).unwrap();
            near.carrier(end).expect("a piece").piece
        })
        .collect();
    let said = format!(
        "hinge_top, hinge, post, piece {}, leaf, piece {}",
        pieces[0], pieces[1]
    );
    assert_eq!(bench.label("fixing-0"), said);
    // The pieces, in the place of their parts.
    bench.goes_over("fixing-0");
    assert_eq!(bench.fixing_lit(), (Vec::new(), 2));
    bench.goes_over("fixing-2");
    assert_eq!(bench.fixing_lit(), (Vec::new(), 1));

    // Let go of, the parts again.
    bench.press("shift-b");
    assert_eq!(bench.label("fixing-0"), "hinge_top, hinge, post, leaf");
    bench.goes_over("fixing-0");
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
}

#[gpui_kit::test]
fn without_destruction_what_a_build_leaves_out_is_said(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, OFF, cx);
    let off =
        "3 fixings, \"hinge_top\" first, are left out, as kassets.toml says destruction = false.";
    assert_eq!(bench.label("fixings-off"), off);
    assert_eq!(bench.label("fixing-0"), "hinge_top, hinge, post, leaf");
    assert!(!bench.sees("section-pieces"));
    bench.click_row(FOOT);
    let off = "The anchor \"foot\" is left out, as kassets.toml says destruction = false.";
    assert_eq!(bench.label("fixings-off"), off);

    // Where the project says nothing, the lines to write are there once.
    let whole = GATE.replace(", { matter = timber }", "");
    let mut bench = gate(&whole, "", cx);
    assert!(!bench.sees("section-pieces"));
    assert!(bench.sees("pieces-unsaid") && bench.sees("fixing-0"));
}

#[gpui_kit::test]
fn nothing_is_sought_before_the_section_is_open(cx: &mut TestAppContext) {
    let mut bench = gate(&with_hinges(), ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 14");
    assert!(!bench.sees("fixing-0") && bench.fixings_marked().is_empty());
    assert!(!bench.of_fixings(ModelView::has_sought_fixings));
    bench.click("fixings");
    assert!(bench.of_fixings(ModelView::has_sought_fixings));
    assert!(bench.sees("fixing-0"));
    // More than there is room for names, but for the one that is lit.
    assert_eq!(bench.fixings_marked().len(), 14);
    bench.goes_over("fixing-0");
    let marks = bench.fixings_marked().into_iter();
    let names: Vec<String> = marks.filter_map(|mark| mark.name).collect();
    assert_eq!(names, ["hinge_top"]);

    // A script that says none has nothing of it.
    let bare = GATE
        .replace(":holds('post', 'leaf')", "")
        .replace(":anchors('post')", "");
    let mut bench = gate(&bare, ON, cx);
    assert!(!bench.sees("section-fixings"));
    assert!(!bench.of_fixings(ModelView::has_sought_fixings));
}

#[gpui_kit::test]
fn the_line_of_a_fixing_in_the_script_is_gone_to(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    bench.click("fixing-2-line");
    bench.settle();
    let line = GATE.lines().position(|line| line.contains(":anchors"));
    assert_eq!(Some(bench.place().0), line.map(|line| line + 1));
}
