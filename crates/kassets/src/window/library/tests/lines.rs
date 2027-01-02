//! From a part to the lines that made it, and from a line to the parts it makes.

use gpui_design_system::seen::seen;
use gpui_kit::{ScrollDelta, ScrollEvent};

use super::scripts::trusted;
use super::*;

/// What is over the script that follows: lines enough for the text to scroll.
const OVER: usize = 100;

/// A stool of four parts, whose legs are one part under two names, made by another script. None of them
/// hides another one from the front.
const STOOL: &str = "\
local leg = require('./leg')
local function top()
return ka.box(1, 0.1, 1):move(0, 1, 0)
end
return ka.model({ version = 1, make = function()
return ka.part('stool', {
ka.part('top', { top() }),
ka.part('shelf', { ka.box(0.8, 0.2, 0.8):move(0, 0.5, 0) }),
leg(),
leg():named('other'):move(1, 0, 0) })
end })
";
const LEG: &str = "\
return function()
return ka.part('leg', { ka.box(0.1, 0.8, 0.1):move(-0.8, 0.2, 0) })
end
";

/// The rows of the list, and the parts of the model: the stool itself is the whole model.
const TOP: usize = 1;
const SHELF: usize = 2;
const LEG_ONE: usize = 3;
const OTHER: usize = 4;

/// In the first script.
fn line(at: usize) -> usize {
    OVER + at
}

fn stool(cx: &mut TestAppContext) -> Bench {
    let text = format!("{}{STOOL}", "-- A line.\n".repeat(OVER));
    let (mut bench, _) = trusted(&[("a.kasset", &text), ("leg.luau", LEG)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    // In its tab, where there is room for its text.
    bench.press("enter");
    bench
}

impl Bench {
    /// A click on a row of the list of the parts.
    pub(super) fn click_row(&mut self, row: usize) {
        self.cx.update(|window, cx| window.click(("part", row), cx));
        self.settle();
    }

    /// The parts of what is outlined for the line of the caret.
    fn outlined(&self) -> Vec<usize> {
        let pieces = self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).outlined_from_text()
        });
        pieces.iter().map(|piece| piece.part).collect()
    }

    fn led(&self) -> Vec<usize> {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).led())
    }

    /// The parts of what is chosen.
    fn chosen_parts(&self) -> Vec<usize> {
        let pieces = self.chosen_pieces();
        pieces.iter().map(|piece| piece.part).collect()
    }

    /// Where a place of the model is in the window.
    pub(super) fn on_model(&self, place: Vec3) -> Point<Pixels> {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let (camera, aside) = view.pose.seen(cx.background_executor().now());
            let picture = view.picture();
            let [right, up, back] = camera.axes();
            let seen = 2.0 * (camera.field_of_view.to_radians() / 2.0).tan();
            let away = place - camera.eye();
            let far = -away.dot(back) * seen;
            let height = f32::from(picture.size.height);
            let across = (away.dot(right) / far + aside) * height;
            let down = -away.dot(up) / far * height;
            picture.center() + point(px(across), px(down))
        })
    }

    /// Clicks in the picture, on this place of the model, until that part is chosen.
    fn click_model(&mut self, place: Vec3, part: usize) {
        let at = self.on_model(place);
        self.cx.simulate_click(at, Modifiers::none());
        // The card answers in its own time.
        for _ in 0..200 {
            self.settle();
            if self.chosen_parts() == [part] {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!(
            "the part {part} is not chosen, but {:?}",
            self.chosen_parts()
        );
    }

    /// The model of the text that is shown, after a key.
    fn runs(&mut self, before: Option<u64>) {
        self.wait("the next model", |bench| bench.reading() != before);
        self.settle();
    }
}

#[gpui_kit::test]
fn a_part_shows_the_lines_that_made_it(cx: &mut TestAppContext) {
    let mut bench = stool(cx);
    bench.press("2");
    // The whole model is all the script: it leads nowhere.
    bench.click_row(0);
    assert!(!bench.sees("part-lines"));
    bench.click_row(TOP);
    bench.click("part-lines");
    assert!(bench.is_on_script());
    // Where the part is made, then what its shape was made by.
    assert_eq!(bench.led(), [line(7), line(3)]);
    let (caret, first) = bench.place();
    assert!(caret == line(7) && first > 50, "{caret} {first}");
    let mark = |line| seen(SharedString::from(format!("script-0-mark-{line}")));
    assert_eq!((mark(line(7)), mark(line(3))), (Some(1.0), Some(1.0)));
    assert_eq!(bench.chosen_parts(), [TOP]);

    // One that is chosen in the picture, while the script is there.
    bench.click_model(Vec3::new(0.0, 0.5, 0.4), SHELF);
    assert!(bench.is_on_script());
    assert_eq!((bench.led(), bench.place().0), (vec![line(8)], line(8)));

    // The text is typed in: nothing points at a line that may be another one, and nobody is moved.
    // The keyboard is in it once it comes back.
    bench.press("ctrl-e");
    bench.press("ctrl-e");
    assert!(bench.is_typed());
    assert_eq!(bench.led(), [line(8)]);
    let before = bench.reading();
    bench.types_at(1, "x");
    bench.tap("enter");
    bench.pass(16);
    assert!(bench.led().is_empty());
    bench.settle();
    bench.runs(before);
    assert_eq!(bench.led(), [line(9)]);
    assert!(bench.is_typed());
    assert_eq!(bench.place().0, 2);

    // Nothing is chosen, and nothing is marked.
    bench.press("escape");
    bench.press("escape");
    assert!(bench.chosen_parts().is_empty() && bench.led().is_empty());

    // From the parts, the text is found as it was left. The list of the whole model has its share of
    // the panel, which cuts its last row: the wheel brings it in sight.
    bench.press("ctrl-e");
    let top = bench
        .cx
        .update(|window, _| window.find(("part", TOP)).bounds().center());
    bench.cx.simulate_event(ScrollEvent {
        position: top,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-10_000.0))),
        ..ScrollEvent::default()
    });
    bench.settle();
    bench.click_row(OTHER);
    bench.press("ctrl-e");
    assert_eq!(bench.led(), [line(11)]);
    assert_eq!(bench.place().0, 2);
}

#[gpui_kit::test]
fn a_line_outlines_the_parts_it_makes(cx: &mut TestAppContext) {
    let mut bench = stool(cx);
    bench.press("ctrl-e");
    assert!(bench.is_typed());
    assert!(bench.outlined().is_empty());
    let goes = |bench: &mut Bench, line: usize| {
        bench.go_to_line(line - 1);
        bench.press("down");
        assert_eq!(bench.place().0, line);
        bench.outlined()
    };
    assert_eq!(goes(&mut bench, line(3)), [TOP]);
    assert!(goes(&mut bench, line(4)).is_empty());
    assert_eq!(goes(&mut bench, line(8)), [SHELF]);
    assert_eq!(goes(&mut bench, line(9)), [LEG_ONE]);
    assert_eq!(goes(&mut bench, line(10)), [OTHER]);
    // The line that makes the part that holds them all.
    let all = [TOP, SHELF, LEG_ONE, OTHER];
    assert_eq!(goes(&mut bench, line(6)), all);
    // It chooses nothing, and marks nothing.
    assert_eq!((bench.chosen_parts(), bench.led()), (vec![], vec![]));

    // One line may make several parts.
    bench.click("script-tabs-leg.luau");
    assert_eq!(goes(&mut bench, 2), [LEG_ONE, OTHER]);

    // It goes as soon as the text is another one, and comes back with its model.
    let before = bench.reading();
    bench.press("end");
    bench.cx.update(|window, cx| window.input(" ", cx));
    bench.pass(16);
    assert!(bench.outlined().is_empty());
    bench.settle();
    bench.runs(before);
    assert_eq!(bench.outlined(), [LEG_ONE, OTHER]);

    // It is the keyboard's: it leaves with it.
    bench.press("escape");
    assert!(bench.outlined().is_empty() && bench.is_on_script());
}

#[gpui_kit::test]
fn a_part_of_another_script_opens_its_tab(cx: &mut TestAppContext) {
    let mut bench = stool(cx);
    bench.press("2");
    bench.press("ctrl-e");
    bench.click("script-tabs-leg.luau");
    assert_eq!(bench.script_tabs().1, 1);
    // The leg has its line in the script that is shown.
    bench.click_model(Vec3::new(-0.8, 0.0, 0.05), LEG_ONE);
    assert_eq!(bench.script_tabs().1, 1);
    assert_eq!((bench.led(), bench.place().0), (vec![2], 2));
    // The shelf has none there.
    bench.click_model(Vec3::new(0.0, 0.5, 0.4), SHELF);
    assert_eq!(bench.script_tabs().1, 0);
    assert_eq!((bench.led(), bench.place().0), (vec![line(8)], line(8)));

    // Another tab is chosen by hand: it has the lines of the same part, and does not leave.
    bench.click_model(Vec3::new(0.2, 0.0, 0.05), OTHER);
    assert_eq!((bench.script_tabs().1, bench.led()), (0, vec![line(10)]));
    bench.click("script-tabs-leg.luau");
    assert_eq!((bench.script_tabs().1, bench.led()), (1, vec![2]));
}

#[gpui_kit::test]
fn the_same_parts_go_to_their_lines(cx: &mut TestAppContext) {
    let mut bench = stool(cx);
    bench.press("2");
    bench.click_row(LEG_ONE);
    bench.click("part-same");
    assert_eq!(bench.chosen_parts(), [OTHER, LEG_ONE]);
    // The lines of them all, from the one that was chosen first.
    bench.click("part-lines");
    assert_eq!(bench.led(), [line(9), line(10)]);
    assert_eq!(bench.place().0, line(9));
}
