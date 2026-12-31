//! What a model breaks into, in the window: `Pieces` in the panel and in the bar. The script and the
//! breaking run for real.

use kassets_core::watch::Changes;
use kassets_render::{Breaking, InPieces, Noting, Shards};

use super::scripts::trusted;
use super::*;
use crate::window::choice::How;

const ON: &str = "[modules]\ndestruction = true\n";

/// A wall whose pieces have the size that a setting gives, its coping of another matter, steps of two
/// shapes, and a lamp that is only named.
const YARD: &str = "\
local raw = ka.material('raw', { tint = '#c01010', roughness = 1 })
local plaster = ka.material('plaster', { tint = '#b0b0b0', roughness = 1 })
local stone = ka.matter('stone', { pieces = 0.5 })
local steel = ka.matter('steel')
return ka.model({ version = 1,
settings = { ka.length('piece', 0.5, { min = 0.4, max = 1 }), ka.length('high', 0.6, { min = 0.5, max = 1 }) },
make = function(s)
local concrete = ka.matter('concrete', { pieces = s.piece, inside = raw })
return ka.part('yard', {
ka.part('wall', { ka.box(2, 1.5, 0.2):move(0, 0.75, 0):paint(plaster) }, { matter = concrete }),
ka.part('coping', { ka.box(2.1, 0.1, 0.3):move(0, 1.55, 0):paint(plaster) }, { matter = stone }),
ka.part('steps', { ka.box(0.8, 0.2, 0.6):move(0, 0.1, 0.5), ka.box(0.8, 0.2, 0.3):move(0, 0.3, 0.4) },
{ matter = concrete }),
ka.part('lamp', { ka.box(0.1, s.high, 0.1):move(1.5, s.high / 2, 0.3) }, { matter = steel }) })
end })
";

/// The rows of the list: under the whole model, in the order of the script.
const WALL: usize = 1;
const STEPS: usize = 3;
const LAMP: usize = 4;

/// The yard in its tab, in a window that has room for all of its panel. `modules` is what the project says.
fn yard(modules: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    of_script(YARD, modules, cx)
}

fn of_script(text: &str, modules: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("yard.kasset", text), ("kassets.toml", modules)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    bench.resize(1500.0, 1200.0);
    (bench, folder)
}

impl Bench {
    fn sees_in<R>(&self, read: impl FnOnce(&ModelView) -> R) -> R {
        self.library
            .read_with(&self.cx, |library, cx| read(library.view.read(cx)))
    }

    /// How the pieces are in the last picture. None for one of the whole model.
    fn pieces_drawn(&self) -> Option<Breaking> {
        self.sees_in(ModelView::pieces_drawn)
    }

    /// Whether the last picture is of the model itself.
    fn is_whole_drawn(&self) -> bool {
        self.sees_in(|view| {
            let last = view.card().and_then(|card| card.pictures.last().copied());
            last.map(|(id, _)| id) == view.shown().map(|shown| shown.id())
        })
    }

    fn shards(&self) -> Option<Shards> {
        self.sees_in(ModelView::shards)
    }

    /// The pieces are asked for, made, and in the picture.
    fn breaks(&mut self) {
        self.press("shift-b");
        self.waits_for_pieces();
    }

    fn waits_for_pieces(&mut self) {
        self.wait("its pieces", |bench| bench.pieces_drawn().is_some());
        self.settle();
    }

    /// The pieces of each break.
    fn pieces_made(&self) -> Vec<Arc<InPieces>> {
        let told = self.shards().expect("they were asked for").told();
        assert!(matches!(told.end, Some(Ok(_))), "they are not there");
        let made = told.breaks.into_iter().flatten().map(Result::unwrap);
        made.collect()
    }

    fn chooses_whole(&mut self) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                view.parts.clear();
                cx.notify();
            });
        });
        self.settle();
    }

    fn chooses_row(&mut self, row: usize) {
        self.library.update(&mut self.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                view.parts.choose(row, How::Alone);
                cx.notify();
            });
        });
        self.settle();
    }
}

#[gpui_kit::test]
fn the_pieces_of_a_wall_are_seen_apart_and_back_together(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(ON, cx);
    let before = content(&folder);
    let camera = bench.looks().0;
    bench.breaks();
    // The model, with its cracks.
    assert!(!bench.is_whole_drawn());
    assert_eq!(bench.pieces_drawn(), Some(Breaking::default()));
    assert_eq!(bench.looks().0, camera);

    // By hand, and the camera steps back once the hand rests.
    bench.slides("pieces-apart", &[0.2, 0.6]);
    let drawn = bench.pieces_drawn().expect("the pieces");
    assert!((drawn.apart - 0.6).abs() < 0.05, "{drawn:?}");
    assert_eq!((drawn.colours, drawn.faint), (0.0, 0.0));
    assert!(bench.looks().0.distance > camera.distance);
    // Told apart too.
    bench.click("pieces-show-colours");
    assert_eq!(bench.pieces_drawn().map(|it| it.colours), Some(1.0));
    bench.click("pieces-show-materials");

    // Back together, as it was looked at.
    bench.slides("pieces-apart", &[0.3, 0.0]);
    assert_eq!(bench.pieces_drawn(), Some(Breaking::default()));
    assert!((bench.looks().0.distance - camera.distance).abs() < 1e-3);
    // The slider sees them too, and the key lets go of them.
    bench.press("shift-b");
    assert!(bench.pieces_drawn().is_none() && bench.is_whole_drawn());
    bench.slides("pieces-apart", &[0.4]);
    assert!(bench.pieces_drawn().is_some_and(|it| it.apart > 0.3));
    bench.press("shift-b");
    assert!(bench.is_whole_drawn());

    // Nothing is tried, nor written.
    assert!(bench.choices().is_empty() && !bench.can_undo());
    assert!(!bench.is_dotted(&folder.join("yard.kasset")));
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn a_part_that_cannot_be_broken_says_why(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    // It is known before anything is broken.
    bench.chooses_row(STEPS);
    let why = "It holds 2 shapes, and one is broken at a time. Give each its own part.";
    assert_eq!(bench.label("pieces-why"), why);
    assert_eq!(bench.label("pieces"), "Pieces, Cannot be broken");
    assert!(!bench.sees("pieces-apart-track"));
    assert!(bench.shards().is_none());
    // One that nothing asks to break says so.
    bench.chooses_row(LAMP);
    assert_eq!(bench.label("pieces"), "Pieces, Not to be broken");
    assert_eq!(bench.label("pieces-matter"), "Matter: steel");
    // One that is broken says in how many.
    bench.chooses_row(WALL);
    assert_eq!(bench.label("pieces-inside"), "Inside: raw");
    bench.breaks();
    let count = bench.pieces_made()[0].broken.pieces.len();
    let said = bench.label("pieces");
    assert!(said.starts_with(&format!("Pieces, {count}, 0.")), "{said}");

    // In the list of the whole model, after what is broken.
    bench.press("escape");
    let said = bench.label("pieces-0");
    assert!(said.starts_with(&format!("wall, {count} pieces")), "{said}");
    assert!(bench.label("pieces-1").starts_with("coping, "));
    assert_eq!(bench.label("pieces-2"), format!("steps, {why}"));
}

#[gpui_kit::test]
fn a_project_without_destruction_shows_nothing_of_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard("[modules]\ndestruction = false\n", cx);
    assert!(!bench.sees("section-pieces") && !bench.sees("see-pieces"));
    for row in [WALL, STEPS] {
        bench.chooses_row(row);
        assert!(!bench.sees("section-pieces"), "{row}");
    }
    bench.press("shift-b");
    bench.settle();
    assert!(bench.shards().is_none() && bench.is_whole_drawn());

    // Without a line, the whole model says which one to write, and nothing else does.
    fs::write(folder.join("kassets.toml"), "").unwrap();
    bench.changed(&Changes {
        rules: true,
        ..Changes::default()
    });
    bench.chooses_whole();
    bench.wait("the line to write", |bench| {
        bench.sees_in(|view| {
            let read = view.shown().and_then(|shown| shown.read.as_ref());
            read.is_some_and(|read| read.modules().as_ref().unwrap().destruction.is_none())
        })
    });
    bench.settle();
    assert!(bench.sees("pieces-unsaid") && !bench.sees("pieces-apart-track"));
    bench.click("pieces-copy");
    let copied = bench.cx.update(|_, cx| cx.read_from_clipboard());
    assert_eq!(copied.and_then(|item| item.text()).as_deref(), Some(ON));
    bench.press("shift-b");
    assert!(bench.shards().is_none());
    bench.chooses_row(WALL);
    assert!(!bench.sees("section-pieces"));
}

#[gpui_kit::test]
fn a_model_at_rest_breaks_nothing(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.pass(1000);
    bench.settle();
    // What there is to break is said without breaking it.
    assert_eq!(bench.label("pieces"), "Pieces, 2 parts to break");
    assert!(bench.shards().is_none() && bench.is_whole_drawn());
    let kept = bench.sees_in(|view| {
        let read = view.shown().and_then(|shown| shown.read.clone());
        let read = read.expect("it was read");
        read.script.made_of.breakable.iter().flatten().count()
    });
    assert_eq!(kept, 0, "the shapes of what breaks are kept for nobody");
    let sent = bench.sees_in(|view| view.card().map(|card| card.counts[0]));
    assert_eq!(sent, Some(1));
}

#[gpui_kit::test]
fn a_setting_under_the_hand_breaks_only_what_it_changes(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.breaks();
    bench.slides("pieces-apart", &[0.5]);
    let first = bench.pieces_made();
    assert_eq!(first.len(), 2);

    // Under the hand the model is whole, and nothing is broken.
    bench.takes("piece", 0.5);
    bench.moves("piece", 0.9);
    bench.settle();
    assert!(bench.pieces_drawn().is_none());
    bench.lets_go("piece", 0.9);
    bench.rests();
    bench.waits_for_pieces();
    let second = bench.pieces_made();
    assert!(!Arc::ptr_eq(&first[0], &second[0]), "the wall is as it was");
    assert!(second[0].broken.pieces.len() < first[0].broken.pieces.len());
    assert!(
        Arc::ptr_eq(&first[1], &second[1]),
        "the coping was broken again"
    );
    // They come back as far as they were.
    assert!(bench.pieces_drawn().is_some_and(|it| it.apart > 0.4));

    // The height of the lamp breaks nothing again.
    bench.drags("high", &[0.2, 0.8]);
    bench.waits_for_pieces();
    let third = bench.pieces_made();
    let mut all = second.iter().zip(&third);
    assert!(all.all(|(one, other)| Arc::ptr_eq(one, other)));
}

#[gpui_kit::test]
fn closing_the_tab_stops_the_breaking(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.press("shift-b");
    let work = bench.shards().expect("they are asked for");
    assert!(!work.is_stopped());
    bench.press("ctrl-w");
    assert!(work.is_stopped());
    // What was seen of the tab is let go of with it.
    bench.settle();
    assert!(bench.pieces_drawn().is_none());
}

#[gpui_kit::test]
fn a_movement_puts_the_pieces_together_first(cx: &mut TestAppContext) {
    let text = YARD.replace(
        "make = function(s)",
        "motions = { ka.motion('rise', 'high', 0.5, 1, { seconds = 1 }) },\nmake = function(s)",
    );
    let text = text.replace(
        "ka.box(0.1, s.high, 0.1):move(1.5, s.high / 2, 0.3) }",
        "ka.box(0.1, 0.5, 0.1):move(1.5, 0.25, 0.3) }",
    );
    let text = text.replace(
        "{ matter = steel }) })",
        "{ matter = steel }):move(0, s.high, 0) })",
    );
    let (mut bench, _) = of_script(&text, ON, cx);
    bench.pass(1000);
    bench.wait("its movement noted", |bench| {
        let noting = bench.sees_in(|view| view.noting("rise"));
        matches!(noting, Some(Noting::Noted(_)))
    });
    bench.settle();
    bench.calm(false);
    bench.breaks();
    bench.slides("pieces-apart", &[0.5]);
    // They come back before the first moment.
    bench
        .cx
        .update(|window, cx| window.click("motion-rise-play", cx));
    bench.cx.run_until_parked();
    bench.pass(16);
    assert!(bench.pieces_drawn().is_some());
    let moments = || bench.sees_in(|view| view.card().map(|card| card.pictures.clone()));
    let last = moments().and_then(|all| all.last().copied());
    assert_eq!(last.map(|(_, moment)| moment), Some(None));
    bench.settle();
    assert!(bench.pieces_drawn().is_none() && bench.is_whole_drawn());
    let moved = bench.sees_in(|view| view.moved_by().map(str::to_owned));
    assert_eq!(moved.as_deref(), Some("rise"));
}
