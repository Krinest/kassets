//! What holds two parts together, in the window: `Fixings` in the panel, its marks, and what it lights. The
//! script runs for real.

use gpui_kit::{ScrollDelta, ScrollEvent};
use kassets_core::fixings::{Near, work_on};
use kassets_core::watch::Changes;
use kassets_render::{Noting, Told};

use super::scripts::trusted;
use super::*;
use crate::window::pose::Act;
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

/// A hook on a beam, under the roof of a shed that is closed, in a yard.
const SHED: &str = "\
return ka.model({ version = 1, make = function()
local walls = ka.part('walls', {
ka.box(0.1, 2.2, 3):move(-2, 1.1, 0), ka.box(0.1, 2.2, 3):move(2, 1.1, 0),
ka.box(4.1, 2.2, 0.1):move(0, 1.1, -1.5), ka.box(4.1, 2.2, 0.1):move(0, 1.1, 1.5) })
local roof = ka.part('roof', { ka.box(4.2, 0.1, 3.2):move(0, 2.25, 0) })
local beam = ka.part('beam', { ka.box(3.8, 0.1, 0.1):move(0, 2, 0) })
local hook = ka.part('hook', { ka.box(0.05, 0.15, 0.05):move(0.5, 1.875, 0) })
local hold = ka.point('hold', { role = 'hinge' }):holds('beam', 'hook')
return ka.part('shed', { walls, roof, beam, hook, hold:move(0.5, 1.95, 0),
ka.part('yard', { ka.box(20, 0.05, 20):move(0, -0.025, 0) }) })
end })
";

/// The rows of the list, which are the parts too.
const POST: usize = 1;
const LEAF: usize = 2;
const TOP: usize = 3;
const FOOT: usize = 5;
const LAMP: usize = 6;

/// The lines of the list.
const TOP_LINE: &str = "fixing-gate/hinge_top";
/// What that of the top hinge says once it is looked at: it is 2.5 mm from each of its parts.
const TOP_SAID: &str = "hinge_top, hinge, post, 0.3 cm away, leaf, 0.3 cm away";
const FOOT_LINE: &str = "fixing-gate/foot";

/// A model in its tab, in a window that has room for all of its panel. `modules` is what the project says.
fn gate(text: &str, modules: &str, cx: &mut TestAppContext) -> Bench {
    gate_in(text, modules, cx).0
}

/// The same, with the folder that it is in.
fn gate_in(text: &str, modules: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("gate.kasset", text), ("kassets.toml", modules)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1500.0, 1200.0);
    (bench, folder)
}

/// One hinge more than a section comes open with.
fn with_hinges() -> String {
    with_more(11)
}

/// So many hinges more, one over the other.
fn with_more(count: u32) -> String {
    let hinge = "hinge:move(0.0625, 1.1, 0):named('hinge_top'),";
    let more = (0..count).map(|at| {
        let height = 0.35 + 0.7 * f64::from(at) / f64::from(count);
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

    /// Nothing more is found until what this gives is dropped.
    fn holds_fixings(&mut self) -> async_channel::Sender<()> {
        let (held, gate) = async_channel::unbounded();
        self.gates(Some(gate));
        held
    }

    fn gates(&mut self, gate: Option<async_channel::Receiver<()>>) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, _| view.hold_fixings(gate));
        });
    }

    /// What the line at this place of the list says.
    fn fixing_said(&mut self, at: usize) -> String {
        let listed = self.of_fixings(ModelView::fixings_listed);
        let path = listed.get(at).cloned().unwrap_or_default();
        self.label(&format!("fixing-{path}"))
    }

    /// The script is saved with another text, which gives the model that is there from now on.
    fn reads_again(&mut self, folder: &Path, text: &str) {
        let before = self.reading();
        self.save(&folder.join("gate.kasset"), text);
        self.wait_for_another(before);
    }

    /// The pieces are made, and in the picture.
    fn sees_pieces(&mut self) {
        self.wait("its pieces", |bench| {
            bench.of_fixings(|view| view.pieces_drawn().is_some())
        });
        self.settle();
    }

    /// The lines of the pieces that carry what is lit, and how many times they were laid.
    fn fixings_drawn(&mut self) -> (usize, usize) {
        let library = self.library.clone();
        self.cx.update(|window, cx| {
            let view = library.read(cx).view.clone();
            view.update(cx, |view, _| view.carrier_lines_drawn(window))
        })
    }

    /// The piece that carries each end of a fixing, by its place among those of the model, as `ka inspect` finds it: its
    /// number, how far its lines come to the end, and how many they are.
    fn carried(&self, fixing: usize) -> Vec<(u32, f32, usize)> {
        let told: Told = self
            .of_fixings(ModelView::shards)
            .expect("they were asked for")
            .told();
        let made_of = self.of_fixings(|view| {
            let read = view.shown().and_then(|shown| shown.read.clone());
            read.expect("it was read").script.made_of.clone()
        });
        let ends = made_of.fixings[fixing].ends.all().iter();
        let carried = ends.map(|end| {
            let at = *told.parts[end.part].as_ref().unwrap().as_ref().unwrap();
            let own = told.breaks[at].as_ref().unwrap().as_ref().unwrap();
            let near = Near::of_broken(&own.broken).unwrap();
            let mut work = work_on([&near].into_iter());
            let carrier = near.carrier(end, &mut work).expect("it is short");
            let piece = carrier.expect("a piece").piece;
            let outline = own.broken.pieces[piece as usize].outline(own.inside);
            let [x, y, z] = end.place.at().map(|it| it as f32);
            let corners = outline.iter().flatten();
            let far = corners.map(|corner| corner.distance(Vec3::new(x, y, z)));
            (piece, far.fold(f32::INFINITY, f32::min), outline.len())
        });
        carried.collect()
    }

    fn clicks_mark(&mut self, row: usize) {
        let marks = self.fixings_marked();
        let mark = marks.iter().find(|it| it.row == row).expect("its mark");
        self.cx.simulate_click(mark.at, Modifiers::none());
        self.settle();
    }

    /// The parts that are lit, and how many pieces are.
    fn fixing_lit(&self) -> (Vec<usize>, usize) {
        self.of_fixings(ModelView::fixing_lit)
    }

    /// The pointer goes there, and nothing is pressed.
    fn goes_over(&mut self, id: &str) {
        let id = SharedString::from(id.to_owned());
        let bounds = |window: &mut Window, _: &mut App| window.find(id).bounds();
        let at = self.cx.update(bounds).center();
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.settle();
    }

    /// Over the bar, which lights nothing.
    fn goes_away(&mut self) {
        self.goes_over("points");
    }

    /// Whether a line is said to be chosen. None when that is not said of it.
    fn selected(&mut self, id: &str) -> Option<bool> {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).selected())
    }
}

#[gpui_kit::test]
fn the_fixings_of_a_model_are_listed(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    assert_eq!(bench.fixing_said(0), TOP_SAID);
    assert_eq!(
        bench.fixing_said(1),
        "hinge_low, hinge, post, 0.3 cm away, leaf, 0.3 cm away"
    );
    assert_eq!(bench.fixing_said(2), "foot, footing, post, outside");
    assert!(!bench.sees("fixings-off"));
    // Of a part, those that it is in. Of a point, its own.
    bench.click_row(LEAF);
    assert_eq!(bench.label("fixings"), "Fixings, 2");
    bench.click_row(FOOT);
    assert_eq!(bench.fixing_said(0), "foot, footing, post, outside");
    assert!(!bench.sees(TOP_LINE));
    bench.click_row(LAMP);
    assert!(!bench.sees("section-fixings"));
}

#[gpui_kit::test]
fn a_fixing_line_says_how_far_its_part_is(cx: &mut TestAppContext) {
    // The top hinge 0.4 mm from the post and 4.6 mm from the leaf, the low one 6 mm from the post and in the leaf.
    let text = GATE.replace("hinge:move(0.0625, 1.1, 0)", "hinge:move(0.0604, 1.1, 0)");
    let text = text.replace("hinge:move(0.0625, 0.3, 0)", "hinge:move(0.066, 0.3, 0)");
    let mut bench = gate(&text, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    // Under half a millimetre, as `ka inspect` writes it, it is none.
    assert_eq!(
        bench.fixing_said(0),
        "hinge_top, hinge, post, leaf, 0.5 cm away"
    );
    assert_eq!(
        bench.fixing_said(1),
        "hinge_low, hinge, post, 0.6 cm away, leaf"
    );
    assert_eq!(bench.fixing_said(2), "foot, footing, post, outside");
}

#[gpui_kit::test]
fn a_fixing_that_holds_nothing_is_said_first(cx: &mut TestAppContext) {
    let away = GATE.replace("hinge:move(0.0625, 0.3, 0)", "hinge:move(0.1, 0.3, 0)");
    let mut bench = gate(&away, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 3, 1 holds nothing");
    let why = "The fixing \"hinge_low\" is 0.04 m from the part \"post\": 0.01 m at most. Move the point, \
               or name the part that it is on.";
    let said = format!("hinge_low, hinge, post, 4 cm away, leaf, {why}");
    assert_eq!(bench.fixing_said(0), said);
    assert_eq!(bench.fixing_said(1), TOP_SAID);

    // A part that is hidden takes its fixings away, and says it.
    bench.click_row(LEAF);
    bench.press("h");
    bench.press("escape");
    assert_eq!(bench.label("fixings"), "Fixings, 3, 2 left out");
    let why = "The fixing \"hinge_top\" is left out: the part \"leaf\" is hidden.";
    let said = format!("hinge_top, hinge, post, 0.3 cm away, leaf, {why}");
    assert_eq!(bench.fixing_said(0), said);
}

#[gpui_kit::test]
fn a_line_lights_both_its_parts_and_is_gone_to(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());
    bench.goes_over(TOP_LINE);
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
    bench.goes_over(FOOT_LINE);
    assert_eq!(bench.fixing_lit(), (vec![POST], 0));
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());

    // A click goes near what it holds, and chooses no part.
    let before = bench.looks().0;
    bench.click(TOP_LINE);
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
    assert_eq!(bench.fixing_said(0), TOP_SAID);
    bench.press("shift-b");
    bench.wait("its pieces", |bench| {
        bench.of_fixings(|view| view.pieces_drawn().is_some())
    });
    bench.settle();
    let pieces = bench.carried(0);
    let said = format!(
        "hinge_top, hinge, post, 0.3 cm away, piece {}, leaf, 0.3 cm away, piece {}",
        pieces[0].0, pieces[1].0
    );
    assert_eq!(bench.fixing_said(0), said);
    // The pieces, in the place of their parts.
    bench.goes_over(TOP_LINE);
    assert_eq!(bench.fixing_lit(), (Vec::new(), 2));
    // All of their lines, laid once while nothing moves.
    let (lines, times) = bench.fixings_drawn();
    assert_eq!(lines, pieces[0].2 + pieces[1].2);
    bench.settle();
    assert_eq!(bench.fixings_drawn(), (lines, times));
    // A click goes near them: they are elsewhere in the picture.
    bench.click(TOP_LINE);
    assert!(bench.fixings_drawn().1 > times);
    bench.press("escape");
    bench.goes_over(FOOT_LINE);
    assert_eq!(bench.fixing_lit(), (Vec::new(), 1));

    // Let go of, the parts again.
    bench.press("shift-b");
    assert_eq!(bench.fixing_said(0), TOP_SAID);
    bench.goes_over(TOP_LINE);
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
}

#[gpui_kit::test]
fn without_destruction_what_a_build_leaves_out_is_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, OFF, cx);
    let off =
        "3 fixings, \"hinge_top\" first, are left out, as kassets.toml says destruction = false.";
    assert_eq!(bench.label("fixings-off"), off);
    assert_eq!(bench.fixing_said(0), TOP_SAID);
    assert!(!bench.sees("section-pieces"));
    bench.click_row(FOOT);
    let off = "The anchor \"foot\" is left out, as kassets.toml says destruction = false.";
    assert_eq!(bench.label("fixings-off"), off);

    // Turned on, it is said no more.
    fs::write(folder.join("kassets.toml"), ON).unwrap();
    bench.changed(&Changes {
        rules: true,
        ..Changes::default()
    });
    bench.wait("the module", |bench| {
        bench.of_fixings(|view| {
            let read = view.shown().and_then(|shown| shown.read.as_ref());
            read.is_some_and(|read| read.modules().as_ref().unwrap().destruction == Some(true))
        })
    });
    bench.settle();
    assert!(!bench.sees("fixings-off") && bench.sees(FOOT_LINE));

    // Where the project says nothing, the lines to write are there once.
    let whole = GATE.replace(", { matter = timber }", "");
    let mut bench = gate(&whole, "", cx);
    assert!(!bench.sees("section-pieces"));
    assert!(bench.sees("pieces-unsaid") && bench.sees(TOP_LINE));
}

#[gpui_kit::test]
fn nothing_is_sought_before_the_section_is_open(cx: &mut TestAppContext) {
    let mut bench = gate(&with_hinges(), ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 14");
    assert!(!bench.sees(TOP_LINE) && bench.fixings_marked().is_empty());
    assert!(!bench.of_fixings(ModelView::has_sought_fixings));
    bench.click("fixings");
    assert!(bench.of_fixings(ModelView::has_sought_fixings));
    assert!(bench.sees(TOP_LINE));
    // More than there is room for names: that of the one that is lit is read.
    assert_eq!(bench.fixings_marked().len(), 14);
    bench.goes_over(TOP_LINE);
    assert_eq!(lit_read(&bench).as_deref(), Some("hinge_top"));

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
    bench.click("fixing-gate/foot~line");
    bench.settle();
    let line = GATE.lines().position(|line| line.contains(":anchors"));
    assert_eq!(Some(bench.place().0), line.map(|line| line + 1));
}

/// The gate with a sill that comes before its other parts: each has one place more.
fn with_sill() -> String {
    let sill =
        "ka.part('sill', { ka.box(1, 0.1, 0.2):move(0.5, -0.05, 0) }),\npost:move(0, 0.7, 0),";
    GATE.replace("post:move(0, 0.7, 0),", sill)
}

#[gpui_kit::test]
fn a_line_that_is_chosen_lights_the_parts_of_the_model_that_is_there(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, ON, cx);
    bench.click(TOP_LINE);
    bench.goes_away();
    assert_eq!(bench.fixing_lit(), (vec![POST, LEAF], 0));
    // As many fixings, whose parts have other places. How far they are is not known yet.
    let _held = bench.holds_fixings();
    bench.reads_again(&folder, &with_sill());
    assert_eq!(bench.fixing_lit(), (vec![POST + 1, LEAF + 1], 0));
    assert_eq!(bench.fixing_said(0), "hinge_top, hinge, post, leaf");
    // Another number of them: the line is still there.
    let low = "hinge:move(0.0625, 0.3, 0):named('hinge_low'),";
    let text = with_sill().replace(low, "");
    bench.reads_again(&folder, &text);
    assert_eq!(bench.label("fixings"), "Fixings, 2");
    assert!(bench.sees(TOP_LINE));
    assert_eq!(bench.fixing_lit(), (vec![POST + 1, LEAF + 1], 0));
    // Its line in the script is that of now.
    bench.click("fixing-gate/foot~line");
    bench.settle();
    let line = text.lines().position(|line| line.contains(":anchors"));
    assert_eq!(Some(bench.place().0), line.map(|line| line + 1));
}

#[gpui_kit::test]
fn a_mark_chooses_its_own_line_when_the_order_is_another(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, ON, cx);
    let _held = bench.holds_fixings();
    let foot = "ka.point('foot', { role = 'footing' }):anchors('post'),\n";
    let first = format!("leaf:move(0.065, 0.7, 0),\n{foot}");
    let text = GATE.replace(foot, "");
    let text = text.replace("leaf:move(0.065, 0.7, 0),\n", &first);
    bench.reads_again(&folder, &text);
    // It has the row that the hinge at the top had. Nothing was found of it yet.
    bench.clicks_mark(TOP);
    bench.goes_away();
    assert_eq!(bench.fixing_lit(), (vec![POST], 0));
    assert!(bench.chosen_pieces().is_empty());
}

#[gpui_kit::test]
fn a_line_that_goes_from_under_the_pointer_is_not_lit_any_more(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, ON, cx);
    bench.goes_over(TOP_LINE);
    assert_eq!(bench.fixing_lit().0, [POST, LEAF]);
    // The other hinge holds nothing any more, and takes its place.
    let away = GATE.replace("hinge:move(0.0625, 0.3, 0)", "hinge:move(0.1, 0.3, 0)");
    bench.reads_again(&folder, &away);
    let listed = bench.of_fixings(ModelView::fixings_listed);
    assert_eq!(listed[0], "gate/hinge_low");
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());
}

/// The name of the mark that is lit, when it is read.
fn lit_read(bench: &Bench) -> Option<String> {
    let mut marks = bench.fixings_marked().into_iter();
    marks.find(|mark| mark.is_lit).and_then(|mark| mark.name)
}

/// The wheel, on this line, to the last of what the panel says.
fn scrolls_from(bench: &mut Bench, id: &'static str) {
    let at = |window: &mut Window, _: &mut App| window.find(id).bounds();
    let position = bench.cx.update(at).center();
    bench.cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-10_000.0))),
        ..ScrollEvent::default()
    });
    bench.settle();
}

#[gpui_kit::test]
fn a_line_that_is_scrolled_away_from_the_pointer_is_not_lit(cx: &mut TestAppContext) {
    let mut bench = gate(&with_more(60), ON, cx);
    bench.click("fixings");
    bench.goes_over(TOP_LINE);
    assert_eq!(lit_read(&bench).as_deref(), Some("hinge_top"));
    scrolls_from(&mut bench, TOP_LINE);
    // Another line may be under the pointer.
    assert_ne!(lit_read(&bench).as_deref(), Some("hinge_top"));
}

#[gpui_kit::test]
fn a_line_that_is_scrolled_away_keeps_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = gate(&with_more(60), ON, cx);
    bench.click("fixings");
    bench.click(TOP_LINE);
    scrolls_from(&mut bench, TOP_LINE);
    bench.goes_away();
    assert_eq!(lit_read(&bench).as_deref(), Some("hinge_top"));
    bench.press("escape");
    assert_eq!(lit_read(&bench), None);
}

#[gpui_kit::test]
fn a_setting_that_gives_more_fixings_folds_nothing(cx: &mut TestAppContext) {
    let text = GATE
        .replace(
            "make = function()",
            "settings = { ka.switch('more', false) }, make = function(s)",
        )
        .replace("return ka.part('gate', {", "local all = {")
        .replace(
            "move(5, 0.25, 0) }) })\n",
            "move(5, 0.25, 0) }) }\nif s.more then\nfor at = 1, 11 do\n\
             table.insert(all, hinge:move(0.0625, 0.3 + at * 0.05, 0):named('hinge_' .. at))\n\
             end\nend\nreturn ka.part('gate', all)\n",
        );
    let mut bench = gate(&text, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    bench.click("setting-more");
    bench.rests();
    assert_eq!(bench.label("fixings"), "Fixings, 14");
    assert!(bench.sees(TOP_LINE) && bench.fixings_marked().len() == 14);
}

#[gpui_kit::test]
fn what_is_not_found_yet_is_named_and_said_to_be_looked_for(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(&with_hinges(), ON, cx);
    let held = bench.holds_fixings();
    bench.click("fixings");
    assert!(bench.sees("fixings-sought"));
    assert_eq!(bench.fixing_said(0), "hinge_top, hinge, post, leaf");
    assert_eq!(bench.fixings_marked().len(), 14);

    // Another model does not wait for the one that was left.
    let away = GATE.replace("hinge:move(0.0625, 0.3, 0)", "hinge:move(0.1, 0.3, 0)");
    bench.gates(None);
    bench.reads_again(&folder, &away);
    assert!(!bench.sees("fixings-sought"));
    assert_eq!(bench.label("fixings"), "Fixings, 3, 1 holds nothing");
    assert_eq!(bench.of_fixings(ModelView::fixings_found)[0], 1);
    // Nobody waits for what was held any more.
    assert!(held.is_closed());
}

#[gpui_kit::test]
fn what_is_shown_again_is_not_said_to_be_hidden(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    let heard = |bench: &Bench| bench.of_fixings(ModelView::fixings_found)[0];
    let first = heard(&bench);
    let held = bench.holds_fixings();
    bench.click_row(LEAF);
    bench.press("h");
    assert!(bench.sees("fixings-sought"));
    // Before it is known what that hides.
    bench.press("h");
    bench.press("escape");
    assert!(!bench.sees("fixings-sought"));
    bench.gates(None);
    assert!(held.is_closed(), "it is still looked for");
    drop(held);
    bench.settle();
    assert_eq!(heard(&bench), first);
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    assert_eq!(bench.fixing_said(0), TOP_SAID);
}

#[gpui_kit::test]
fn fixings_that_take_too_long_are_listed_and_it_is_said(cx: &mut TestAppContext) {
    // Each point is in a thousand boxes, one in the other: no tree spares a ray any of them.
    let text = "\
return ka.model({ version = 1, make = function()
local boxes = {}
for i = 1, 1000 do
local side = 1 + i / 500
boxes[i] = ka.box(side, side, side)
end
local things = { ka.part('stack', boxes) }
for i = 1, 4000 do
table.insert(things, ka.point('pin_' .. i):anchors('stack'))
end
return ka.part('yard', things)
end })
";
    let (mut bench, folder) = gate_in(text, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 4,000");
    bench.click("fixings");
    let why = "Its 4,000 fixings are not looked at, as that takes too long, and a build that has them is \
               refused: hold parts of fewer triangles, or say fewer fixings on them. The heaviest is \
               \"stack\", of 12,000 triangles.";
    assert_eq!(bench.label("fixings-unseen"), why);
    assert_eq!(bench.fixing_said(0), "pin_1, stack, outside, not looked at");

    // Read again with a few of them, the count is not that of this model, whose answer is on its way.
    let held = bench.holds_fixings();
    bench.reads_again(&folder, &text.replace("4000", "3"));
    assert!(bench.sees("fixings-sought") && !bench.sees("fixings-unseen"));
    drop(held);
    bench.settle();
    assert!(!bench.sees("fixings-sought") && !bench.sees("fixings-unseen"));
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    assert_eq!(bench.fixing_said(0), "pin_1, stack, outside");
}

/// A drive with the gate twice, turned and in a mirror. Its leaf has a latch at its far end, which is on the other side of
/// the leaf in a mirror.
const DRIVE: &str = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function()
return ka.part('drive', {
gate:make():turn('y', 90):move(0, 0, -3):named('turned'),
gate:make():mirror('x'):move(-2, 0, 0):named('mirrored') })
end })
";

#[gpui_kit::test]
fn an_occurrence_that_is_turned_or_mirrored_lights_its_own_parts(cx: &mut TestAppContext) {
    let low = "hinge:move(0.0625, 0.3, 0):named('hinge_low'),";
    let latch = "ka.point('latch'):anchors('leaf'):move(1.06, 1.1, 0),";
    let gate = GATE.replace(low, latch);
    // The first one of the list is opened.
    let files = [
        ("drive.kasset", DRIVE),
        ("gate.kasset", gate.as_str()),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the drive", |bench| {
        bench.shown().as_deref() == Some("drive")
    });
    bench.settle();
    bench.press("enter");
    bench.resize(1500.0, 1200.0);
    assert_eq!(bench.label("fixings"), "Fixings, 6");
    // Each has a root of its own, then the parts of a gate.
    let roots = [("turned", 1), ("mirrored", 2 + LAMP)];
    let line = |name: &str, point: &str| format!("fixing-drive/{name}/{point}");
    for (name, root) in roots {
        let [hinge, latch] = ["hinge_top", "latch"].map(|point| line(name, point));
        let said =
            format!("{name}/hinge_top, hinge, {name}/post, 0.3 cm away, {name}/leaf, 0.3 cm away");
        assert_eq!(bench.label(&hinge), said);
        bench.goes_over(&hinge);
        assert_eq!(bench.fixing_lit(), (vec![root + POST, root + LEAF], 0));
        bench.goes_over(&latch);
        assert_eq!(bench.fixing_lit(), (vec![root + LEAF], 0));
    }

    bench.press("shift-b");
    bench.sees_pieces();
    // By their places in the script.
    for (first, (name, _)) in [0, 3].into_iter().zip(roots) {
        let [hinge, latch] = ["hinge_top", "latch"].map(|point| line(name, point));
        let ends = bench.carried(first);
        // A hair may decide one, which is then said after it.
        let said = format!(
            "{name}/hinge_top, hinge, {name}/post, 0.3 cm away, piece {}, {name}/leaf, 0.3 cm away, piece {}",
            ends[0].0, ends[1].0
        );
        let label = bench.label(&hinge);
        assert!(label.starts_with(&said), "{label}, not {said}");
        bench.goes_over(&hinge);
        assert_eq!(bench.fixing_lit(), (Vec::new(), 2));
        // On the side of the leaf that its point is on, and not a metre from it.
        let ends = bench.carried(first + 1);
        assert!(ends[0].1 < 0.3, "{name}: {ends:?}");
        let said = format!("{name}/latch, {name}/leaf, piece {}, outside", ends[0].0);
        let label = bench.label(&latch);
        assert!(label.starts_with(&said), "{label}, not {said}");
    }
}

#[gpui_kit::test]
fn the_mark_that_is_lit_is_painted_last(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    // The first one of the script.
    bench.goes_over(TOP_LINE);
    let frames = bench.of_fixings(|view| view.marks().frames.clone());
    assert_eq!(frames, [false, false, true]);
}

#[gpui_kit::test]
fn escape_stops_a_movement_before_a_fixing_is_let_go_of(cx: &mut TestAppContext) {
    let text = GATE
        .replace(
            "make = function()",
            "settings = { ka.length('high', 0, { min = 0, max = 1 }) },\n\
             motions = { ka.motion('rise', 'high', 0, 1, { seconds = 1 }) },\n\
             make = function(s)",
        )
        .replace(
            "move(5, 0.25, 0) }) })",
            "move(5, 0.25, 0) }):move(0, s.high, 0) })",
        );
    let mut bench = gate(&text, ON, cx);
    bench.pass(1000);
    bench.wait("its movement noted", |bench| {
        let noting = bench.of_fixings(|view| view.noting("rise"));
        matches!(noting, Some(Noting::Noted(_)))
    });
    bench.settle();
    bench.click(TOP_LINE);
    bench.calm(false);
    bench.click("motion-rise-play");
    let is_moved = |bench: &Bench| bench.of_fixings(|view| view.moved_by().is_some());
    bench.goes_away();
    assert!(is_moved(&bench));
    bench.press("escape");
    assert!(!is_moved(&bench));
    assert_eq!(bench.fixing_lit().0, [POST, LEAF]);
    bench.press("escape");
    assert!(bench.fixing_lit().0.is_empty());
}

#[gpui_kit::test]
fn escape_gives_up_a_place_before_a_fixing_is_let_go_of(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, ON, cx);
    bench.tries("gate/lamp", 0.5);
    bench.reads_again(&folder, &GATE.replace("'lamp'", "'light'"));
    // A script is asked which of its settings give the part, away from the window.
    bench.wait_to_see("waits");
    bench.settle();
    bench.click(TOP_LINE);
    bench.click("waits");
    // The target waits for a part.
    bench.click("waits-aim-0");
    bench.goes_away();
    bench.press("escape");
    assert_eq!(bench.fixing_lit().0, [POST, LEAF]);
    bench.press("escape");
    assert!(bench.fixing_lit().0.is_empty());
}

#[gpui_kit::test]
fn escape_lets_go_of_a_piece_before_a_fixing(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    bench.click_row(POST);
    bench.press("shift-b");
    bench.sees_pieces();
    bench.click("piece");
    bench.press("down");
    let has_piece = |bench: &Bench| bench.of_fixings(|view| view.piece_chosen().is_some());
    bench.click(FOOT_LINE);
    bench.goes_away();
    assert!(has_piece(&bench));
    bench.press("escape");
    assert!(!has_piece(&bench));
    assert_eq!(bench.fixing_lit(), (Vec::new(), 1));
    bench.press("escape");
    assert_eq!(bench.fixing_lit(), (Vec::new(), 0));
}

#[gpui_kit::test]
fn a_piece_that_a_hair_decides_is_said_on_its_line(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, ON, cx);
    bench.press("shift-b");
    bench.sees_pieces();
    let told = bench.of_fixings(ModelView::shards).expect("asked").told();
    let at = *told.parts[POST].as_ref().unwrap().as_ref().unwrap();
    let post = told.breaks[at].as_ref().unwrap().as_ref().unwrap();
    // The middle of the longest crack is a point of both its pieces, and far from a third one.
    let contacts = post.broken.contacts.iter();
    let cracks = contacts.flat_map(|it| it.cracks.iter().map(move |ends| (it.pieces, *ends)));
    let long = |[from, to]: [Vec3; 2]| from.distance(to);
    let longest = cracks.max_by(|a, b| long(a.1).total_cmp(&long(b.1)));
    let ([one, other], [from, to]) = longest.expect("a crack");
    let [from, to] = [from, to].map(|end| end.to_array().map(f64::from));
    let [x, y, z] = [0, 1, 2].map(|axis| (from[axis] + to[axis]) / 2.0);
    let y = y + 0.7;
    let foot = format!(":anchors('post'):move({x:?}, {y:?}, {z:?}),");
    bench.reads_again(&folder, &GATE.replace(":anchors('post'),", &foot));
    bench.sees_pieces();
    let what = format!(
        "The anchor \"foot\" is between the pieces {one} and {other} of the part \"post\", and goes with {one}: \
         move the point, or give the matter another seed."
    );
    // It holds: the title says nothing of it.
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    let said = format!("foot, footing, post, piece {one}, outside, {what}");
    assert_eq!(bench.fixing_said(0), said);
}

#[gpui_kit::test]
fn a_part_that_is_hidden_takes_the_pieces_of_its_fixings(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    bench.press("shift-b");
    bench.sees_pieces();
    bench.click_row(LEAF);
    bench.press("h");
    bench.press("escape");
    // They are made again without it: the foot alone has one.
    bench.wait("the other pieces", |bench| {
        bench.of_fixings(ModelView::fixings_found)[1] == 1
    });
    bench.settle();
    assert_eq!(bench.label("fixings"), "Fixings, 3, 2 left out");
    let said = bench.fixing_said(0);
    assert!(
        said.starts_with("hinge_top, hinge, post, 0.3 cm away, leaf, The fixing"),
        "{said}"
    );
    let said = bench.fixing_said(2);
    assert!(said.starts_with("foot, footing, post, piece "), "{said}");
}

#[gpui_kit::test]
fn a_look_that_hides_nothing_asks_for_nothing_again(cx: &mut TestAppContext) {
    let mut bench = gate(GATE, ON, cx);
    let heard = |bench: &Bench| bench.of_fixings(ModelView::fixings_found)[0];
    let first = heard(&bench);
    assert!(first > 0);
    bench.tries("gate/post", 0.5);
    bench.settle();
    assert_eq!(heard(&bench), first);
    // Nothing holds the lamp.
    for (row, more) in [(LAMP, 0), (LEAF, 1)] {
        bench.click_row(row);
        bench.press("h");
        bench.press("escape");
        assert_eq!(heard(&bench), first + more);
    }
}

#[gpui_kit::test]
fn a_piece_that_carries_many_fixings_has_one_outline(cx: &mut TestAppContext) {
    let mut bench = gate(&with_hinges(), ON, cx);
    bench.click("fixings");
    bench.press("shift-b");
    bench.sees_pieces();
    let [_, ends, outlines] = bench.of_fixings(ModelView::fixings_found);
    assert_eq!(ends, 27);
    // Fourteen are on the post, in pieces of about 0.2 m along 1.1 m.
    assert!(outlines < ends, "{outlines}");
}

/// A mast, and a stay that goes down to the ground from near its top.
const MAST: &str = "\
return ka.model({ version = 1, make = function()
local top = ka.point('stay_top', { role = 'shackle' }):move(0.06, 5.8, 0)
local foot = ka.point('stay_foot', { role = 'stake' }):move(3, 0, 0)
return ka.part('mast', {
ka.part('pole', { ka.turned({ { 0, 0 }, { 0.06, 0 }, { 0.06, 6 }, { 0, 6 } }) }),
ka.part('stay', { ka.rope({ top:xyz(), foot:xyz() }, { width = 0.012 }) }),
top:holds('pole', 'stay'),
foot:anchors('stay') })
end })
";

/// The rows of the list, which are the parts too.
const POLE: usize = 1;
const STAY: usize = 2;

/// A cord that hangs between two posts, and a lamp in its middle, which the script says first.
const STREET: &str = "\
return ka.model({ version = 1, make = function()
local left = ka.point('cord_left'):move(-3, 4, 0)
local middle = ka.point('cord_middle'):move(0, 3.6, 0)
local right = ka.point('cord_right'):move(3, 4, 0)
local post = ka.part('post', { ka.box(0.1, 4, 0.1):move(0, 2, 0) })
return ka.part('street', {
post:move(-3.05, 0, 0):named('post_left'),
post:move(3.05, 0, 0):named('post_right'),
ka.part('cord', { ka.rope({ left:xyz(), middle:xyz(), right:xyz() }, { width = 0.012, length = 6.1 }) }),
ka.part('lamp', { ka.box(0.2, 0.3, 0.2):move(0, 3.45, 0) }),
middle:holds('lamp', 'cord'),
left:holds('post_left', 'cord'),
right:holds('post_right', 'cord') })
end })
";
const CORD: usize = 3;
const LAMP_OF_CORD: usize = 4;

#[gpui_kit::test]
fn the_panel_of_a_rope_says_its_length_and_what_holds_it(cx: &mut TestAppContext) {
    let mut bench = gate(MAST, ON, cx);
    assert!(!bench.sees("section-rope"));
    // The pole has the stay that is tied to it.
    bench.click_row(POLE);
    assert!(bench.sees("section-rope"));
    bench.click_row(STAY);
    assert_eq!(bench.label("rope-length"), "Length: 6.503 m");
    assert_eq!(bench.label("rope-width"), "Width: 1.2 cm");
    // It is taut.
    assert!(!bench.sees("rope-hangs"));
    assert_eq!(bench.label("rope-tie-0"), "Tied to pole, at 0 cm");
    let foot = "Tied to what is outside, at 6.503 m";
    assert_eq!(bench.label("rope-tie-1"), foot);
    assert!(!bench.sees("rope-free-start") && !bench.sees("rope-free-end"));

    // By the metres, and not in the order of the script.
    let mut bench = gate(STREET, ON, cx);
    bench.click_row(CORD);
    assert_eq!(bench.label("rope-length"), "Length: 6.1 m");
    let hangs = bench.label("rope-hangs");
    assert!(hangs.starts_with("Hangs: 42"), "{hangs}");
    assert!(hangs.ends_with(" cm from a straight line"), "{hangs}");
    let ties = [
        "Tied to post_left, at 0 cm",
        "Tied to lamp, at 3.05 m",
        "Tied to post_right, at 6.1 m",
    ];
    for (at, tie) in ties.into_iter().enumerate() {
        assert_eq!(bench.label(&format!("rope-tie-{at}")), tie);
    }
}

#[gpui_kit::test]
fn a_rope_is_said_in_the_units_of_inspect(cx: &mut TestAppContext) {
    // Centimetres under a metre and metres from there, to the millimetre: 12 mm wide, 6.1 m long.
    let mut bench = gate(STREET, ON, cx);
    bench.click_row(CORD);
    assert_eq!(bench.label("rope-width"), "Width: 1.2 cm");
    assert_eq!(bench.label("rope-length"), "Length: 6.1 m");
    let hangs = bench.label("rope-hangs");
    assert!(hangs.ends_with(" cm from a straight line"), "{hangs}");
    assert_eq!(bench.label("rope-tie-0"), "Tied to post_left, at 0 cm");
    assert_eq!(bench.label("rope-tie-2"), "Tied to post_right, at 6.1 m");
}

#[gpui_kit::test]
fn a_free_end_is_said_and_is_no_fault(cx: &mut TestAppContext) {
    let loose = MAST.replace("foot:anchors('stay')", "foot");
    let mut bench = gate(&loose, ON, cx);
    assert_eq!(bench.label("fixings"), "Fixings, 1");
    bench.click_row(STAY);
    assert_eq!(bench.label("rope-free-end"), "Free at its end.");
    assert!(!bench.sees("rope-free-start") && bench.sees("rope-tie-0"));

    // One that holds nothing leaves its end free too, and it is that one that is wrong.
    let far = MAST.replace("move(0.06, 5.8, 0)", "move(0.11, 5.8, 0)");
    let mut bench = gate(&far, ON, cx);
    bench.click_row(STAY);
    assert_eq!(bench.label("fixings"), "Fixings, 2, 1 holds nothing");
    assert_eq!(bench.label("rope-free-start"), "Free at its start.");
    assert!(!bench.sees("rope-free-end"));

    // Without a fixing in the model.
    let bare = loose.replace("top:holds('pole', 'stay')", "top");
    let mut bench = gate(&bare, ON, cx);
    bench.click_row(STAY);
    assert!(!bench.sees("section-fixings") && !bench.sees("rope-tie-0"));
    assert!(bench.sees("rope-free-start") && bench.sees("rope-free-end"));
}

#[gpui_kit::test]
fn an_end_is_not_said_to_be_free_before_it_is_known(cx: &mut TestAppContext) {
    let (mut bench, folder) = gate_in(GATE, ON, cx);
    let held = bench.holds_fixings();
    bench.reads_again(&folder, &MAST.replace("foot:anchors('stay')", "foot"));
    bench.click_row(STAY);
    assert_eq!(bench.label("rope-length"), "Length: 6.503 m");
    assert!(!bench.sees("rope-free-start") && !bench.sees("rope-free-end"));
    drop(held);
    bench.settle();
    assert!(bench.sees("rope-tie-0") && bench.sees("rope-free-end"));
}

#[gpui_kit::test]
fn a_tie_that_is_pressed_leads_to_its_part(cx: &mut TestAppContext) {
    let mut bench = gate(STREET, ON, cx);
    bench.click_row(CORD);
    bench.goes_over("rope-tie-1");
    assert_eq!(bench.fixing_lit(), (vec![CORD, LAMP_OF_CORD], 0));
    bench.goes_away();
    assert!(bench.fixing_lit().0.is_empty());
    // Its line in the list goes near the smaller of what it holds, the lamp: the cord is as long as the street.
    bench.click("fixing-street/cord_middle");
    let line = bench.looks().0.distance;
    bench.click("rope-tie-1");
    let lamp = bench.looks().0.distance;
    assert!((lamp - line).abs() < line * 0.01, "{lamp} and not {line}");
    bench.goes_away();
    assert_eq!(bench.fixing_lit().0, [CORD, LAMP_OF_CORD]);
    // The rope is still what is chosen.
    let chosen = |bench: &Bench| bench.of_fixings(|view| view.parts.chosen().to_vec());
    assert_eq!(chosen(&bench), [CORD]);
    bench.press("escape");
    assert!(bench.fixing_lit().0.is_empty());
    assert_eq!(chosen(&bench), [CORD]);

    // The list is folded: the ties do as much without it.
    bench.click("fixings");
    assert!(!bench.sees("fixing-street/cord_middle"));
    bench.goes_over("rope-tie-0");
    assert_eq!(bench.fixing_lit().0, [1, CORD]);
    // Those that are in the picture, which is near the lamp.
    assert!(!bench.fixings_marked().is_empty());
}

#[gpui_kit::test]
fn a_rope_is_said_where_the_module_is_off(cx: &mut TestAppContext) {
    let base = "foot:anchors('stay'),\nka.point('base'):anchors('pole')";
    let standing = MAST.replace("foot:anchors('stay')", base);
    for says in [OFF, ""] {
        // All of them are on the rope: the module is nothing to them.
        let mut bench = gate(MAST, says, cx);
        assert_eq!(bench.label("fixings"), "Fixings, 2");
        assert!(!bench.sees("fixings-off") && !bench.sees("pieces-unsaid"));
        bench.click_row(STAY);
        assert!(!bench.sees("fixings-off"));
        assert_eq!(bench.label("rope-tie-0"), "Tied to pole, at 0 cm");

        // What is said is of the others.
        let mut bench = gate(&standing, says, cx);
        assert_eq!(bench.label("fixings"), "Fixings, 3");
        assert_eq!(bench.sees("pieces-unsaid"), says.is_empty());
        if says == OFF {
            let off = "The anchor \"base\" is left out, as kassets.toml says destruction = false.";
            assert_eq!(bench.label("fixings-off"), off);
        }
    }
}

#[gpui_kit::test]
fn a_place_on_two_bits_of_a_rope_is_said_in_the_window(cx: &mut TestAppContext) {
    // A cord that goes, turns and comes back beside itself, 3 cm away, with a ring between the two ways.
    let line = "\
return ka.model({ version = 1, make = function()
return ka.part('line', {
ka.part('cord', { ka.rope({ { 0, 0, 0 }, { 4, 0, 0 }, { 4, 0, 0.03 }, { 0, 0, 0.03 } }, { width = 0.02 }) }),
ka.part('ring', { ka.box(0.004, 0.004, 0.004):move(2, 0, 0.015) }),
ka.point('corner'):move(4.004, 0, -0.004):anchors('cord'),
ka.point('tie'):move(2, 0, 0.015):holds('ring', 'cord') })
end })
";
    let mut bench = gate(line, OFF, cx);
    // It holds, and comes first with what is to be said of it, before any piece is asked for.
    assert_eq!(bench.label("fixings"), "Fixings, 2");
    let why = "The fixing \"tie\" is as near to the rope \"cord\" at 2 m and at 6.03 m, and takes 2 m: move the point \
               to one of them.";
    // The cord is 5 mm away on each side, as near as its faces are.
    let said = bench.fixing_said(0);
    assert!(said.starts_with("tie, ring, cord, 0."), "{said}");
    assert!(said.ends_with(&format!(" cm away, {why}")), "{said}");
    assert_eq!(bench.fixing_said(1), "corner, cord, outside");
    bench.click_row(1);
    let tie = "Tied to ring, at 2 m or 6.03 m";
    assert_eq!(bench.label("rope-tie-0"), tie);
}

#[gpui_kit::test]
fn the_mark_of_a_fixing_on_a_rope_is_on_its_line(cx: &mut TestAppContext) {
    // Of a thick one: a ring on its skin, 15 cm over its line, then a ring on that.
    let [skin, line] = [1.15, 1.0].map(|height| {
        let text = format!(
            "return ka.model({{ version = 1, make = function()\n\
             return ka.part('quay', {{\n\
             ka.part('line', {{ ka.rope({{ {{ 0, 1, 0 }}, {{ 4, 1, 0 }} }}, {{ width = 0.3 }}) }}),\n\
             ka.point('ring'):move(2, {height}, 0):anchors('line') }})\n\
             end }})\n"
        );
        let mut bench = gate(&text, OFF, cx);
        bench.settle();
        let marks = bench.fixings_marked();
        assert_eq!(marks.len(), 1);
        marks[0].at
    });
    let away = skin - line;
    let away = f32::from(away.x).hypot(f32::from(away.y));
    assert!(away < 0.5, "{away} px from its line");
}

#[gpui_kit::test]
fn an_end_is_not_said_to_be_free_of_the_model_before(cx: &mut TestAppContext) {
    let loose = MAST.replace("foot:anchors('stay')", "foot");
    let (mut bench, folder) = gate_in(&loose, ON, cx);
    assert!(bench.of_fixings(ModelView::fixings_found)[0] > 0);
    // Its foot is tied in the model that is read again, and nothing is known of it yet.
    let held = bench.holds_fixings();
    bench.reads_again(&folder, MAST);
    bench.click_row(STAY);
    assert_eq!(bench.label("rope-length"), "Length: 6.503 m");
    assert!(!bench.sees("rope-free-start") && !bench.sees("rope-free-end"));
    drop(held);
    bench.settle();
    assert!(bench.sees("rope-tie-1") && !bench.sees("rope-free-end"));
}

#[gpui_kit::test]
fn with_points_the_dot_of_a_fixing_beside_its_rope_takes_a_click(cx: &mut TestAppContext) {
    // A ring on the skin of a thick rope, 15 cm over its line.
    let quay = "\
return ka.model({ version = 1, make = function()
return ka.part('quay', {
ka.part('line', { ka.rope({ { 0, 1, 0 }, { 4, 1, 0 } }, { width = 0.3 }) }),
ka.point('ring'):move(2, 1.15, 0):anchors('line') })
end })
";
    let mut bench = gate(quay, OFF, cx);
    bench.click("points");
    bench.settle();
    let marks = bench.fixings_marked();
    let [ring] = &marks[..] else {
        panic!("{} marks", marks.len())
    };
    let away = ring.dot - ring.at;
    let away = f32::from(away.x).hypot(f32::from(away.y));
    assert!(away > 12.0, "its dot is {away} px from its frame");
    bench.cx.simulate_click(ring.dot, Modifiers::none());
    bench.settle();
    bench.goes_away();
    // Its fixing is chosen, and not the rope behind the dot.
    assert_eq!(bench.fixing_lit().0, [1]);
    let chosen = bench.of_fixings(|view| view.parts.chosen().to_vec());
    assert!(chosen.is_empty(), "{chosen:?}");
}

#[gpui_kit::test]
fn a_rope_that_is_shown_again_is_said_to_be_free(cx: &mut TestAppContext) {
    // A cord that nothing holds, beside the gate.
    let lamp = "ka.part('lamp', { ka.box(0.1, 0.5, 0.1):move(5, 0.25, 0) }) })";
    let cord = "ka.part('lamp', { ka.box(0.1, 0.5, 0.1):move(5, 0.25, 0) }),\n\
                ka.part('cord', { ka.rope({ { 2, 1, 0 }, { 4, 1, 0 } }, { width = 0.012, length = 2.2 }) }) })";
    let text = GATE.replace(lamp, cord);
    assert_ne!(text, GATE);
    const LOOSE: usize = 7;
    let mut bench = gate(&text, ON, cx);
    let hidden = |bench: &Bench| bench.of_fixings(|view| view.trials.hidden_count());
    // Hidden, then the leaf, which asks again without the cord, then shown again.
    for (row, count) in [(LOOSE, 1), (LEAF, 2), (LOOSE, 1)] {
        bench.click_row(row);
        bench.press("h");
        bench.press("escape");
        bench.settle();
        assert_eq!(hidden(&bench), count, "after row {row}");
    }
    bench.click_row(LOOSE);
    bench.settle();
    assert_eq!(bench.label("rope-length"), "Length: 2.2 m");
    assert!(bench.sees("rope-free-start") && bench.sees("rope-free-end"));
}

#[gpui_kit::test]
fn the_mark_of_a_fixing_between_two_ropes_is_on_the_one_that_is_chosen(cx: &mut TestAppContext) {
    // Two thick ropes that touch, a knot between them, and a ring on the line of each.
    let quay = "\
return ka.model({ version = 1, make = function()
return ka.part('quay', {
ka.part('lower', { ka.rope({ { 0, 1, 0 }, { 4, 1, 0 } }, { width = 0.3 }) }),
ka.part('upper', { ka.rope({ { 0, 1.3, 0 }, { 4, 1.3, 0 } }, { width = 0.3 }) }),
ka.point('knot'):move(2, 1.15, 0):holds('lower', 'upper'),
ka.point('low'):move(2, 1, 0):anchors('lower'),
ka.point('high'):move(2, 1.3, 0):anchors('upper') })
end })
";
    const KNOT: usize = 3;
    let mut bench = gate(quay, OFF, cx);
    // The rope that is chosen, and the ring on its line.
    for (rope, ring) in [(2, 5), (1, 4)] {
        bench.click_row(rope);
        bench.settle();
        let marks = bench.fixings_marked();
        let at = |row: usize| {
            let mark = marks.iter().find(|it| it.row == row);
            mark.unwrap_or_else(|| panic!("no mark of {row}")).at
        };
        let away = at(KNOT) - at(ring);
        let away = f32::from(away.x).hypot(f32::from(away.y));
        assert!(away < 0.5, "{away} px from the line of {rope}");
    }
}

#[gpui_kit::test]
fn the_tie_that_is_pressed_is_said_to_be_chosen(cx: &mut TestAppContext) {
    let mut bench = gate(STREET, ON, cx);
    bench.click_row(CORD);
    assert_eq!(bench.selected("rope-tie-1"), Some(false));
    bench.click("rope-tie-1");
    assert_eq!(bench.selected("rope-tie-1"), Some(true));
    assert_eq!(bench.selected("rope-tie-0"), Some(false));
    bench.press("escape");
    assert_eq!(bench.selected("rope-tie-1"), Some(false));
}

/// An assembly in its tab, beside the models that it places, in a window that has room for all of its panel. Its name
/// comes first in the folder, which opens it.
fn assembly(files: &[(&str, &str)], name: &str, cx: &mut TestAppContext) -> Bench {
    let mut files = files.to_vec();
    files.push(("kassets.toml", ON));
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the assembly", |bench| {
        bench.shown().as_deref() == Some(name)
    });
    bench.settle();
    bench.press("enter");
    bench.resize(1500.0, 1200.0);
    bench
}

/// Chooses a row inside an occurrence, which the list shows folded: as the list does once a hand unfolded it.
fn chooses_inside(bench: &mut Bench, row: usize) {
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            view.parts.choose_all(&[row]);
            cx.notify();
        });
    });
    bench.settle();
}

/// The rows of the points that have the mark of what holds something.
fn marked_rows(bench: &Bench) -> Vec<usize> {
    let mut rows: Vec<usize> = bench.fixings_marked().iter().map(|it| it.row).collect();
    rows.sort_unstable();
    rows
}

const CASTER: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('caster', { ka.part('wheel', { ka.box(0.2, 0.2, 0.05):move(0, 0.1, 0) }) })
end })
";

/// A deck bolted to the wheel of a caster that it places.
const TROLLEY: &str = "\
local caster = require('./trolley_caster.kasset')
return ka.model({ version = 1, make = function()
return ka.part('trolley', {
ka.part('deck', { ka.box(1, 0.05, 0.6):move(0, 0.225, 0) }),
caster:make():move(0.3, 0, 0):named('caster_left'),
ka.point('bolt_left', { role = 'bolt' }):holds('deck', 'caster_left/wheel'):move(0.3, 0.2, 0) })
end })
";

/// The rows of the list, which are the parts too.
const DECK: usize = 1;
const CASTER_LEFT: usize = 2;
const WHEEL: usize = 3;
const BOLT_LEFT: usize = 4;

#[gpui_kit::test]
fn an_occurrence_that_is_chosen_has_the_fixings_of_what_it_holds(cx: &mut TestAppContext) {
    let files = [
        ("trolley.kasset", TROLLEY),
        ("trolley_caster.kasset", CASTER),
    ];
    let mut bench = assembly(&files, "trolley", cx);
    bench.click_row(CASTER_LEFT);
    assert_eq!(bench.label("fixings"), "Fixings, 1");
    assert_eq!(
        bench.fixing_said(0),
        "bolt_left, bolt, deck, caster_left/wheel"
    );
    // Its mark is in the picture with its line.
    assert_eq!(marked_rows(&bench), [BOLT_LEFT]);
    // Its line lights both its parts.
    bench.goes_over("fixing-trolley/bolt_left");
    assert_eq!(bench.fixing_lit(), (vec![DECK, WHEEL], 0));
    // The wheel has it as before.
    chooses_inside(&mut bench, WHEEL);
    assert_eq!(bench.label("fixings"), "Fixings, 1");
}

const DOOR: &str = "\
return ka.model({ version = 1, make = function()
local hinge = ka.point('hinge', { role = 'hinge' }):holds('frame', 'leaf')
return ka.part('door', {
ka.part('frame', { ka.box(0.1, 2, 0.1):move(0, 1, 0) }),
ka.part('leaf', { ka.box(0.8, 2, 0.04):move(0.45, 1, 0) }),
hinge:move(0.05, 1.8, 0):named('hinge_top'),
hinge:move(0.05, 0.2, 0):named('hinge_low') })
end })
";

/// A door on its own hinges, screwed twice to a wall.
const HOUSE: &str = "\
local door = require('./house_door.kasset')
return ka.model({ version = 1, make = function()
return ka.part('house', {
ka.part('wall', { ka.box(0.2, 2.5, 3):move(-0.15, 1.25, 0) }),
door:make():named('door_1'),
ka.point('screw_top', { role = 'screw' }):holds('wall', 'door_1/frame'):move(-0.05, 1.8, 0),
ka.point('screw_low', { role = 'screw' }):holds('wall', 'door_1/frame'):move(-0.05, 0.2, 0) })
end })
";

const DOOR_1: usize = 2;
const LEAF_OF_DOOR: usize = 4;

#[gpui_kit::test]
fn what_holds_a_door_to_its_wall_comes_before_its_own_hinges(cx: &mut TestAppContext) {
    let files = [("house.kasset", HOUSE), ("house_door.kasset", DOOR)];
    let mut bench = assembly(&files, "house", cx);
    bench.click_row(DOOR_1);
    assert_eq!(bench.label("fixings"), "Fixings, 4");
    let listed = bench.of_fixings(ModelView::fixings_listed);
    let wanted = [
        "house/screw_top",
        "house/screw_low",
        "house/door_1/hinge_top",
        "house/door_1/hinge_low",
    ];
    assert_eq!(listed, wanted);
    assert_eq!(marked_rows(&bench).len(), 4);
    // Its leaf is held to the frame alone.
    chooses_inside(&mut bench, LEAF_OF_DOOR);
    let listed = bench.of_fixings(ModelView::fixings_listed);
    assert_eq!(listed, ["house/door_1/hinge_top", "house/door_1/hinge_low"]);
}

#[gpui_kit::test]
fn an_occurrence_in_a_mirror_has_its_own_fixings(cx: &mut TestAppContext) {
    let files = [("drive.kasset", DRIVE), ("gate.kasset", GATE)];
    let mut bench = assembly(&files, "drive", cx);
    let mirrored = 2 + LAMP;
    bench.click_row(mirrored);
    assert_eq!(bench.label("fixings"), "Fixings, 3");
    // The foot holds it to what is outside: it comes first.
    let listed = bench.of_fixings(ModelView::fixings_listed);
    let wanted = [
        "drive/mirrored/foot",
        "drive/mirrored/hinge_top",
        "drive/mirrored/hinge_low",
    ];
    assert_eq!(listed, wanted);
    let points = [TOP, TOP + 1, FOOT].map(|row| mirrored + row);
    assert_eq!(marked_rows(&bench), points);
}

/// A post and a leaf in a fence that draws nothing itself, and a foot that anchors the post.
const FENCE: &str = "\
return ka.model({ version = 1, make = function()
local post = ka.part('post', { ka.box(0.12, 1.4, 0.12) })
local leaf = ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) })
return ka.part('yard', {
ka.part('fence', {
post:move(0, 0.7, 0),
leaf:move(0.065, 0.7, 0),
ka.point('hinge', { role = 'hinge' }):holds('post', 'leaf'):move(0.0625, 1.1, 0) }),
ka.point('foot', { role = 'footing' }):anchors('fence/post') })
end })
";

const FENCE_ROW: usize = 1;

#[gpui_kit::test]
fn a_group_that_is_chosen_has_the_fixings_of_what_it_holds(cx: &mut TestAppContext) {
    let mut bench = gate(FENCE, ON, cx);
    bench.click_row(FENCE_ROW);
    assert_eq!(bench.label("fixings"), "Fixings, 2");
    assert_eq!(bench.fixing_said(0), "foot, footing, fence/post, outside");
    assert_eq!(
        bench.fixing_said(1),
        "fence/hinge, hinge, fence/post, 0.3 cm away, fence/leaf, 0.3 cm away"
    );
    assert_eq!(marked_rows(&bench), [4, 5]);
    bench.goes_over("fixing-yard/fence/hinge");
    assert_eq!(bench.fixing_lit(), (vec![2, 3], 0));
}

const HANGING: &str = "\
return ka.model({ version = 1, make = function()
local top, tie = ka.point('top'):move(0, 1, 0), ka.point('tie'):move(0, 0.3, 0)
return ka.part('lamp', {
ka.part('cord', { ka.rope({ top:xyz(), tie:xyz() }, { width = 0.01 }) }),
ka.part('shade', { ka.box(0.3, 0.3, 0.3):move(0, 0.15, 0) }),
tie:holds('shade', 'cord') })
end })
";

/// A lamp whose cord hangs from a beam.
const PORCH: &str = "\
local lamp = require('./porch_lamp.kasset')
return ka.model({ version = 1, make = function()
return ka.part('porch', {
ka.part('beam', { ka.box(1, 0.1, 0.1):move(0, 2.05, 0) }),
lamp:make():move(0, 1, 0):named('lamp_1'),
ka.point('hook'):move(0, 2, 0):holds('beam', 'lamp_1/cord') })
end })
";

const BEAM: usize = 1;
const LAMP_1: usize = 2;

#[gpui_kit::test]
fn a_part_has_the_ropes_that_are_tied_to_what_it_holds(cx: &mut TestAppContext) {
    let files = [("porch.kasset", PORCH), ("porch_lamp.kasset", HANGING)];
    let mut bench = assembly(&files, "porch", cx);
    for row in [LAMP_1, BEAM] {
        bench.click_row(row);
        // What holds the cord is looked for once the sections are open.
        let start = Instant::now();
        while !bench.sees("rope-tie-1") {
            assert!(start.elapsed() < Duration::from_secs(60), "the ties");
            thread::sleep(Duration::from_millis(5));
            bench.settle();
        }
        assert_eq!(bench.label("rope-name"), "Rope: lamp_1/cord");
        assert_eq!(bench.label("rope-tie-0"), "Tied to beam, at 0 cm");
        let tie = bench.label("rope-tie-1");
        assert!(tie.starts_with("Tied to lamp_1/shade, at 70"), "{tie}");
    }
    // The lamp: what holds it to the beam first.
    bench.click_row(LAMP_1);
    let listed = bench.of_fixings(ModelView::fixings_listed);
    assert_eq!(listed, ["porch/hook", "porch/lamp_1/tie"]);
    // A rope alone says no name.
    chooses_inside(&mut bench, LAMP_1 + 1);
    assert!(bench.sees("rope-length") && !bench.sees("rope-name"));
}

/// Thirty-two cords from a beam, each tied three times: to the beam, to a bead and to a weight.
const CORDS: &str = "\
return ka.model({ version = 1, make = function()
local things = { ka.part('beam', { ka.box(40, 0.1, 0.1):move(0, 2.05, 0) }) }
for i = 1, 32 do
	local x, cord = i - 16, 'cord_' .. i
	table.insert(things, ka.part(cord, { ka.rope({ { x, 2, 0 }, { x, 1, 0 } }, { width = 0.01 }) }))
	table.insert(things, ka.part('bead_' .. i, { ka.box(0.05, 0.05, 0.05):move(x, 1.5, 0) }))
	table.insert(things, ka.part('weight_' .. i, { ka.box(0.1, 0.1, 0.1):move(x, 0.95, 0) }))
	table.insert(things, ka.point('top_' .. i):move(x, 2, 0):holds('beam', cord))
	table.insert(things, ka.point('knot_' .. i):move(x, 1.5, 0):holds('bead_' .. i, cord))
	table.insert(things, ka.point('end_' .. i):move(x, 1, 0):holds('weight_' .. i, cord))
end
return ka.part('yard', things)
end })
";

#[gpui_kit::test]
fn a_yard_of_many_ropes_lists_forty_ties_and_twenty_ropes(cx: &mut TestAppContext) {
    let mut bench = assembly(&[("yard.kasset", CORDS)], "yard", cx);
    // The beam, which all of them are tied to: the whole model has no section of ropes.
    bench.click_row(1);
    let start = Instant::now();
    while !bench.sees("rope-tie-39") {
        assert!(start.elapsed() < Duration::from_secs(60), "the ties");
        thread::sleep(Duration::from_millis(5));
        bench.settle();
    }
    // Thirteen ropes have their three ties, the fourteenth one, and the others none.
    assert!(!bench.sees("rope-tie-40"));
    assert_eq!(bench.label("rope-13-more"), "And 2 more, under Fixings.");
    assert_eq!(bench.label("rope-19-more"), "And 3 more, under Fixings.");
    assert!(!bench.sees("rope-20-length"));
    assert_eq!(bench.label("ropes-more"), "And 12 more ropes.");
}

/// What the window does of it: the camera goes as from outside until the model is known well enough, then
/// under the roof.
#[gpui_kit::test]
fn a_fixing_under_a_roof_is_seen_from_under_it(cx: &mut TestAppContext) {
    let mut bench = gate(SHED, ON, cx);
    let under =
        |bench: &Bench| bench.of_fixings(|view| (view.pose.is_under(), view.pose.is_inside()));
    bench.click("fixing-shed/hold");
    bench.wait("the camera under the roof", |bench| under(bench).0);
    bench.settle();
    assert!(under(&bench).1);
    let eye = bench.looks().0.eye();
    assert!(
        eye.x.abs() < 1.95 && eye.y < 2.2 && eye.z.abs() < 1.45,
        "{eye}"
    );
    assert_eq!(bench.label("under-said"), "Under roof");
    let centre = |library: &mut Library, cx: &mut Context<Library>| {
        library
            .view
            .update(cx, |view, cx| view.act(Act::Centre, cx));
    };
    bench.library.update(&mut bench.cx, centre);
    assert_eq!(under(&bench), (false, false));
}

/// Whether the camera is under what covers the part it went near, in the light of the inside.
fn is_under(bench: &Bench) -> (bool, bool) {
    bench.of_fixings(|view| (view.pose.is_under(), view.pose.is_inside()))
}

/// The same shed, and a lamp held to its roof.
fn with_lamp() -> String {
    let hold = "hold:move(0.5, 1.95, 0),";
    let lamp = "ka.part('lamp', { ka.box(0.1, 0.2, 0.1):move(-0.5, 2.1, 0.5) }),\n\
        ka.point('lamp_hold'):holds('lamp', 'roof'):move(-0.5, 2.2, 0.5),";
    SHED.replace(hold, &format!("{hold}\n{lamp}"))
}

#[gpui_kit::test]
fn a_lamp_held_to_the_roof_is_seen_from_under_it(cx: &mut TestAppContext) {
    let mut bench = gate(&with_lamp(), ON, cx);
    bench.click("fixing-shed/lamp_hold");
    bench.wait("the camera under the roof", |bench| is_under(bench).0);
    bench.settle();
    assert!(is_under(&bench).1);
    let camera = bench.looks().0;
    let eye = camera.eye();
    assert!(
        eye.x.abs() < 1.95 && eye.y < 2.2 && eye.z.abs() < 1.45,
        "{eye}"
    );
    let lamp = Vec3::new(-0.5, 2.1, 0.5);
    assert!(camera.target.distance(lamp) < 0.1, "{camera:?}");
    assert_eq!(bench.label("under-said"), "Under roof");
    // What is lit is what it holds together.
    assert_eq!(bench.fixing_lit().0.len(), 2);
}

/// A hall, a roof on eight posts and open between them, and a beam held to the roof.
const HALL: &str = "\
return ka.model({ version = 1, make = function()
local posts = {}
for i = 0, 3 do for j = 0, 1 do
table.insert(posts, ka.box(0.4, 8, 0.4):move(-9 + 6 * i, 4, 4 + 8 * j))
end end
return ka.part('hall', { ka.part('posts', posts),
ka.part('roof', { ka.box(20, 0.4, 10):move(0, 8.2, 8) }),
ka.part('beam', { ka.box(18, 0.3, 0.3):move(0, 7.85, 8) }),
ka.point('beam_hold'):holds('beam', 'roof'):move(-7.5, 8, 8),
ka.part('ground', { ka.box(40, 0.1, 24):move(0, -0.05, 8) }) })
end })
";

#[gpui_kit::test]
fn a_beam_under_an_open_hall_is_seen_from_its_free_side(cx: &mut TestAppContext) {
    let mut bench = gate(HALL, ON, cx);
    bench.click("fixing-hall/beam_hold");
    // Out of the roof, nothing is over the eye, and it is not said under.
    bench.wait("the camera at the height of the beam", |bench| {
        bench.of_fixings(|view| view.pose.near().is_some() && !view.is_near_unseen())
    });
    bench.settle();
    let camera = bench.looks().0;
    let eye = camera.eye();
    // At the height of the beam, from where nothing is over it, near the point of the fixing.
    assert!(eye.y > 7.0 && eye.y < 8.0, "{eye}");
    assert!(
        camera.target.distance(Vec3::new(-7.5, 7.85, 8.0)) < 1.0,
        "{camera:?}"
    );
}

/// A closed crate, and a bolt held to its sides, inside.
const CRATE: &str = "\
return ka.model({ version = 1, make = function()
local t = 0.03
local sides = ka.part('sides', {
ka.box(0.8, t, 0.6):move(0, t / 2, 0), ka.box(0.8, t, 0.6):move(0, 0.6 - t / 2, 0),
ka.box(t, 0.6 - 2 * t, 0.6):move(-0.4 + t / 2, 0.3, 0),
ka.box(t, 0.6 - 2 * t, 0.6):move(0.4 - t / 2, 0.3, 0),
ka.box(0.8 - 2 * t, 0.6 - 2 * t, t):move(0, 0.3, -0.3 + t / 2),
ka.box(0.8 - 2 * t, 0.6 - 2 * t, t):move(0, 0.3, 0.3 - t / 2) })
local bolt = ka.part('bolt', { ka.box(0.04, 0.12, 0.04):move(0.1, t + 0.06, 0) })
return ka.part('crate', { sides, bolt, ka.point('bolt_hold'):holds('bolt', 'sides'):move(0.1, t, 0) })
end })
";

#[gpui_kit::test]
fn a_bolt_of_a_closed_crate_is_seen(cx: &mut TestAppContext) {
    let mut bench = gate(CRATE, ON, cx);
    bench.click("fixing-crate/bolt_hold");
    // So small a crate has no room under its lid to look across: the camera is in it, from a little above.
    let is_in =
        |eye: Vec3| eye.x.abs() < 0.37 && eye.y > 0.03 && eye.y < 0.57 && eye.z.abs() < 0.27;
    bench.wait("the camera in the crate", |bench| {
        is_in(bench.looks().0.eye())
    });
    bench.settle();
    let eye = bench.looks().0.eye();
    assert!(is_in(eye), "{eye}");
}

/// A heap of stones, which nothing covers.
const HEAP: &str = "\
return ka.model({ version = 1, make = function()
local stones = {}
for i = 0, 5 do table.insert(stones, ka.box(0.3, 0.3, 0.3):move(i * 0.5, 0.15, 0)) end
return ka.part('heap', stones)
end })
";

impl Bench {
    /// Shows a model of the library, in it.
    fn shows_alone(&mut self, name: &str) {
        let at = self.names().iter().position(|it| it == name);
        let at = at.expect("the model in the library");
        let show = |library: &mut Library, cx: &mut Context<Library>| {
            library.show(at, How::Alone, cx);
        };
        self.library.update(&mut self.cx, show);
        self.wait(name, |bench| bench.shown().as_deref() == Some(name));
        self.settle();
    }
}

#[gpui_kit::test]
fn another_model_is_framed_after_a_camera_under_a_roof(cx: &mut TestAppContext) {
    let files = [
        ("heap.kasset", HEAP),
        ("shed.kasset", SHED),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1500.0, 1200.0);
    bench.shows_alone("heap");
    let framed = bench.looks().0;
    bench.shows_alone("shed");
    bench.click("fixing-shed/hold");
    bench.wait("the camera under the roof", |bench| is_under(bench).0);
    bench.settle();
    bench.shows_alone("heap");
    let camera = bench.looks().0;
    assert!(!is_under(&bench).0);
    let is_same = (camera.yaw - framed.yaw).abs() < 0.5
        && (camera.pitch - framed.pitch).abs() < 0.5
        && camera.target.distance(framed.target) < 0.01
        && (camera.distance / framed.distance - 1.0).abs() < 0.01;
    assert!(is_same, "{camera:?}, and not {framed:?}");
}
