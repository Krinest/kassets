//! What a model breaks into, in the window: `Pieces` in the panel and in the bar. The script and the
//! breaking run for real.

use std::collections::BTreeSet;

use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput};
use kassets_core::Role;
use kassets_core::changes::{LayerChange, Said, Setting, Target, Worn};
use kassets_core::engine::breaks::{hardly_breaks, in_several};
use kassets_core::solids::grouped;
use kassets_core::watch::Changes;
use kassets_render::{Breaking, InPieces, Noting, Shards};

use super::again::paint;
use super::by_hand::{enters, pivot, reading};
use super::scripts::{a_box, trusted};
use super::*;
use crate::inspect;
use crate::window::choice::How;
use crate::window::pose::Act;
use crate::window::trials::{Change, Way};

pub(super) const ON: &str = "[modules]\ndestruction = true\n";

/// A wall whose pieces have the size that a setting gives, its coping of another matter, steps of which
/// one shape of two is open, and a lamp that is only named.
pub(super) const YARD: &str = "\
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
ka.part('steps', { ka.box(0.8, 0.2, 0.6):move(0, 0.1, 0.5),
ka.skin({ ka.ring(0.8, 0.3, 0), ka.ring(0.8, 0.3, 0.2) }, { open = 'end' }):move(0, 0.2, 0.4) },
{ matter = concrete }),
ka.part('lamp', { ka.box(0.1, s.high, 0.1):move(1.5, s.high / 2, 0.3) }, { matter = steel }) })
end })
";

/// The rows of the list, which are the parts too: under the whole model, in the order of the script.
const WALL: usize = 1;
const COPING: usize = 2;
const STEPS: usize = 3;
const LAMP: usize = 4;

/// The yard in its tab, in a window that has room for all of its panel. `modules` is what the project says.
pub(super) fn yard(modules: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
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

    /// The window takes each picture to be drawn in so long, as on a software driver.
    fn sees_pictures_take(&mut self, time: Duration) {
        let view = self
            .library
            .read_with(&self.cx, |library, _| library.view.clone());
        view.update(&mut self.cx, |view, _| view.pictures_take = time);
    }

    /// The maps of the light that each picture drew, and whether the last one has the exact light.
    fn lights(&self) -> (Vec<usize>, bool) {
        self.sees_in(|view| {
            let card = view.card().expect("a card");
            let last = card.pictures.last().map(|(id, _)| *id);
            let rests = last.and_then(|id| card.rests(id));
            (card.lights.clone(), rests.is_some_and(|[is_lit, _]| is_lit))
        })
    }

    pub(super) fn shards(&self) -> Option<Shards> {
        self.sees_in(ModelView::shards)
    }

    /// The pieces are asked for, made, and in the picture.
    pub(super) fn breaks(&mut self) {
        self.press("shift-b");
        self.waits_for_pieces();
    }

    fn waits_for_pieces(&mut self) {
        self.wait("its pieces", |bench| bench.pieces_drawn().is_some());
        self.settle();
    }

    /// The pieces of each break.
    pub(super) fn pieces_made(&self) -> Vec<Arc<InPieces>> {
        let told = self.shards().expect("they were asked for").told();
        assert!(matches!(told.end, Some(Ok(_))), "they are not there");
        let made = told.breaks.into_iter().flatten().map(Result::unwrap);
        made.collect()
    }

    /// The model in its pieces.
    pub(super) fn in_pieces(&self) -> Arc<Prepared> {
        let told = self.shards().expect("they were asked for").told();
        told.end.expect("they are there").expect("they are made")
    }

    /// Seen from the front with its pieces apart. Gives the pieces of the wall, the highest first: nothing is
    /// before them.
    fn is_apart(&mut self) -> Vec<u32> {
        self.press("2");
        self.breaks();
        self.slides("pieces-apart", &[0.2, 0.5]);
        let wall = self.pieces_made()[0].clone();
        let height = |piece: &u32| wall.broken.pieces[*piece as usize].centre[1];
        let mut all: Vec<u32> = (0..wall.broken.pieces.len() as u32).collect();
        all.sort_by(|one, other| height(other).total_cmp(&height(one)));
        all
    }

    /// Clicks in the picture on a place of the model, until the card has said what is there.
    fn clicks_at(&mut self, place: Vec3) {
        let at = self.on_model(place);
        self.cx.simulate_click(at, Modifiers::none());
        self.settle();
        self.wait("what is there", |bench| {
            bench.sees_in(|view| view.card().is_some_and(|card| !card.is_asked()))
        });
        self.settle();
    }

    /// Clicks on a piece of the wall, where it is.
    fn clicks_piece(&mut self, number: u32) {
        let centre = self.pieces_made()[0].broken.pieces[number as usize].centre;
        let apart = self.pieces_drawn().expect("the pieces").apart;
        let place = self.in_pieces().piece_apart(WALL, centre, apart);
        self.clicks_at(place.transform_point3(Vec3::from(centre.map(|it| it as f32))));
    }

    /// The part and the number of the piece that is chosen.
    fn piece(&self) -> Option<(usize, u32)> {
        let piece = self.sees_in(ModelView::piece_chosen);
        piece.map(|(part, number, _)| (part, number))
    }

    /// The lines over the picture: of the piece, of what touches it, and of its envelope.
    fn piece_lines(&mut self) -> [usize; 3] {
        let library = self.library.clone();
        self.cx.update(|window, cx| {
            let view = library.read(cx).view.clone();
            view.update(cx, |view, _| view.piece_lines_drawn(window))
        })
    }

    /// The parts of what is chosen.
    fn parts_of_choice(&self) -> Vec<usize> {
        let pieces = self.chosen_pieces();
        pieces.iter().map(|piece| piece.part).collect()
    }

    /// By the hand, a little.
    fn turns(&mut self) {
        self.library.update(&mut self.cx, |library, cx| {
            library
                .view
                .update(cx, |view, cx| view.act(Act::Turn(15.0, 5.0), cx));
        });
        self.settle();
    }

    /// Whether the camera is where this one was.
    fn is_back_at(&self, before: &Camera) -> bool {
        let now = self.looks().0;
        (now.distance - before.distance).abs() < 1e-3
            && (now.yaw - before.yaw).abs() < 1e-3
            && now.target.distance(before.target) < 1e-3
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

    /// Until what the pieces of two parts rest on is known, once they are made.
    fn waits_for_rests(&mut self) {
        self.wait("what rests on what", |bench| {
            bench.sees_in(ModelView::are_rests_known)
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
    // The key lets go of them.
    bench.press("shift-b");
    assert!(bench.pieces_drawn().is_none() && bench.is_whole_drawn());

    // Nothing is tried, nor written.
    assert!(bench.choices().is_empty() && !bench.can_undo());
    assert!(!bench.is_dotted(&folder.join("yard.kasset")));
    assert_eq!(content(&folder), before);
}

/// A step of a key is over before the next image when an image is slow, as without a card: no hand holds
/// the pieces then. Their light is of a few directions, and the exact one comes over the images after.
#[gpui_kit::test]
fn a_step_of_apart_does_not_draw_the_whole_light_again(cx: &mut TestAppContext) {
    // One direction of four: 32 of the 128 maps of what comes from around, 16 of the 64 of the main light.
    const COARSE_MAPS: usize = 48;
    let (mut bench, _) = yard(ON, cx);
    bench.breaks();
    bench.slides("pieces-apart", &[0.2, 0.5]);
    assert!(bench.lights().1);
    for _ in 0..2 {
        let before = bench.lights().0.len();
        let was = bench.pieces_drawn().expect("the pieces").apart;
        bench.tap("right");
        bench.pass(1000);
        let apart = bench.pieces_drawn().expect("the pieces").apart;
        assert!((apart - was - 0.01).abs() < 1e-4, "{was} {apart}");
        let (lights, is_exact) = bench.lights();
        let step = &lights[before..];
        let is_coarse = |maps: &usize| *maps <= COARSE_MAPS;
        assert!(!step.is_empty() && step.iter().all(is_coarse), "{step:?}");
        assert!(!is_exact);
    }
    bench.settle();
    assert!(bench.lights().1);
}

/// A window draws before it reads a key when something is to be drawn, and shows that image only once
/// no key waits: on a slow card, each of the keys that wait would give an image nobody sees.
#[gpui_kit::test]
fn steps_that_follow_each_other_are_drawn_once(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.breaks();
    bench.slides("pieces-apart", &[0.2, 0.5]);
    bench.sees_pictures_take(Duration::from_secs(1));
    bench.tap("right");
    bench.pass(16);
    bench.settle();
    let before = bench.lights().0.len();
    let was = bench.pieces_drawn().expect("the pieces").apart;
    let right = Keystroke::parse("right").unwrap();
    bench.cx.update(|window, cx| {
        for _ in 0..4 {
            let pressed = KeyDownEvent {
                keystroke: right.clone(),
                is_held: false,
                prefer_character_input: false,
            };
            window.dispatch_event(PlatformInput::KeyDown(pressed), cx);
            let released = KeyUpEvent {
                keystroke: right.clone(),
            };
            window.dispatch_event(PlatformInput::KeyUp(released), cx);
        }
    });
    bench.cx.run_until_parked();
    bench.pass(1000);
    let drawn = bench.lights().0.len() - before;
    let apart = bench.pieces_drawn().expect("the pieces").apart;
    assert_eq!(drawn, 1);
    assert!((apart - was - 0.04).abs() < 1e-4, "{was} {apart}");
}

#[gpui_kit::test]
fn the_key_of_the_pieces_works_from_the_panel(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    // The line that is clicked goes, as what is listed is of the steps from then on. Before anything is
    // broken, only what cannot be is listed.
    bench.click("pieces-0");
    assert_eq!(bench.parts_of_choice(), [STEPS]);
    assert!(!bench.sees("pieces-0"));
    bench.breaks();
    // Another key of the view, from a line that goes in the same way.
    bench.chooses_whole();
    bench.click("pieces-0");
    assert_eq!(bench.parts_of_choice(), [WALL]);
    let before = bench.looks().0;
    bench.press("2");
    assert_ne!(bench.looks().0, before);

    // From what stays: the title of a section, and the slider.
    bench.click("pieces");
    bench.press("shift-b");
    assert!(bench.pieces_drawn().is_none());
    bench.click("pieces");
    bench.breaks();
    bench.slides("pieces-apart", &[0.2, 0.5]);
    // A letter and a digit that are typed in its field are for the field.
    let before = bench.looks().0;
    bench.click("pieces-apart-value");
    bench.press("shift-b");
    bench.press("3");
    assert!(bench.pieces_drawn().is_some());
    assert_eq!(bench.looks().0, before);
    bench.press("escape");
    bench.press("shift-b");
    assert!(bench.pieces_drawn().is_none());
}

#[gpui_kit::test]
fn the_slider_of_the_pieces_is_there_when_they_are(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    for row in [None, Some(WALL)] {
        match row {
            Some(row) => bench.chooses_row(row),
            None => bench.chooses_whole(),
        }
        assert!(!bench.sees("pieces-apart-track"), "{row:?}");
        assert!(!bench.sees("pieces-show-colours"), "{row:?}");
        bench.breaks();
        assert!(bench.sees("pieces-apart-track") && bench.sees("pieces-show-colours"));
        bench.slides("pieces-apart", &[0.2, 0.6]);
        let said = bench.label("pieces");
        bench.press("shift-b");
        assert!(!bench.sees("pieces-apart-track") && !bench.sees("pieces-show-colours"));
        // How many there are is of the model.
        assert_eq!(bench.label("pieces"), said);
        // As far as they were.
        bench.breaks();
        let apart = bench.pieces_drawn().expect("the pieces").apart;
        assert!((apart - 0.6).abs() < 0.05, "{apart}");
        bench.press("shift-b");
    }
}

#[gpui_kit::test]
fn a_part_that_cannot_be_broken_says_why(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    // It is known before anything is broken.
    bench.chooses_row(STEPS);
    let why = "One of its 2 shapes is open, and has no inside. Close it, as ka.skin does without \"open\", or \
               give it its own part.";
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
fn a_large_building_shows_its_pieces_in_the_window(cx: &mut TestAppContext) {
    // Twelve blocks of 1,728 pieces with a cap on each, each a model of its own: too much together, and each
    // under the limit alone, as a build has them.
    let block = "\
local stone = ka.matter('stone', { pieces = 1 })
return ka.model({ version = 1,
settings = { ka.length('grow', 0, { min = 0, max = 1 }) },
make = function(s)
return ka.part('block', {
ka.part('stone', { ka.box(12 + s.grow, 12, 12):move(0, 6, 0) }),
ka.part('cap', { ka.box(2, 0.5, 2):move(0, 12.25, 0) }),
}, { matter = stone })
end })
";
    let yard = "\
local block = require('./yard_block.kasset')
return ka.model({ version = 1, make = function()
local blocks = {}
for at = 1, 12 do
blocks[at] = block:make({ grow = at / 100 }):move(at * 20, 0, 0):named('block_' .. at)
end
return ka.part('yard', blocks)
end })
";
    let files = [
        ("yard.kasset", yard),
        ("yard_block.kasset", block),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.press("shift-b");
    // Thirteen breaks, one after the other, take longer than a wait.
    let start = Instant::now();
    while !bench
        .shards()
        .is_some_and(|shards| shards.told().end.is_some())
    {
        assert!(start.elapsed() < Duration::from_secs(240), "the end");
        thread::sleep(Duration::from_millis(5));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.cx.run_until_parked();
    }
    bench.settle();
    let told = bench.shards().expect("they were asked for").told();
    if let Some(Err(why)) = &told.end {
        panic!("{why}");
    }
    let parts = told.parts.iter().flatten();
    let pieces = parts.map(|own| {
        let at = *own.as_ref().expect("each part is broken");
        let made = told.breaks[at].as_ref().expect("it is made");
        made.as_ref().expect("it fits").broken.pieces.len()
    });
    let pieces: Vec<usize> = pieces.collect();
    // The stone and the cap of each, and the caps have one break.
    assert_eq!(pieces.len(), 24);
    assert_eq!(told.breaks.len(), 13);
    let all = kassets_core::solids::grouped(pieces.iter().sum::<usize>() as u64);
    bench.waits_for_pieces();
    assert_eq!(bench.label("pieces"), format!("Pieces, {all} in all"));
    assert!(!bench.sees("pieces-wrong"));
}

#[gpui_kit::test]
fn the_window_says_a_part_in_several_that_touch_nowhere(cx: &mut TestAppContext) {
    const SEAT: usize = 1;
    // The seat of a bench: three slats 12 mm apart, then a board across them, 1 mm into each.
    let seat = |more: &str| {
        format!(
            "\
local timber = ka.matter('timber', {{ pieces = 3 }})
return ka.model({{ version = 1, make = function()
return ka.part('bench', {{ ka.part('seat', {{
ka.box(1.4, 0.022, 0.06):move(0, 0, -0.072),
ka.box(1.4, 0.022, 0.06),
ka.box(1.4, 0.022, 0.06):move(0, 0, 0.072),
{more}
}}, {{ matter = timber }}) }})
end }})
"
        )
    };
    let (mut bench, _) = of_script(&seat(""), ON, cx);
    bench.chooses_row(SEAT);
    // Nothing is broken to say it.
    assert!(!bench.sees("pieces-several"));
    bench.breaks();
    let made = bench.pieces_made()[0].clone();
    let core = in_several(&made.broken).expect("they touch nowhere");
    assert!(core.starts_with("in 3 that touch nowhere: "), "{core}");
    let said = format!("It is {core}.");
    assert_eq!(bench.label("pieces-several"), said);
    // On its line in the list of the whole model too.
    bench.chooses_whole();
    let line = bench.label("pieces-0");
    assert!(line.starts_with("seat, 3 pieces, "), "{line}");
    assert!(line.ends_with(&format!(" on average, {said}")), "{line}");

    let across = seat("ka.box(0.06, 0.022, 0.24):move(0, -0.021, 0),");
    let (mut bench, _) = of_script(&across, ON, cx);
    bench.breaks();
    let line = bench.label("pieces-0");
    assert!(line.ends_with(" on average"), "{line}");
    bench.chooses_row(SEAT);
    assert!(!bench.sees("pieces-several"));
}

#[gpui_kit::test]
fn the_window_says_a_part_that_hardly_breaks(cx: &mut TestAppContext) {
    const CRATE: usize = 1;
    // Five boards, each through three battens: they are one piece.
    let script = "\
local timber = ka.matter('timber', { pieces = 0.1, into = 'splinters' })
return ka.model({ version = 1, make = function()
local t = {}
for j = -2, 2 do table.insert(t, ka.box(0.96, 0.174, 0.8):move(0, 0.5 + j * 0.186, 0)) end
for i = -1, 1 do table.insert(t, ka.box(0.09, 0.984, 0.844):move(i * 0.413, 0.5, 0)) end
return ka.part('yard', { ka.part('crate', t, { matter = timber }) })
end })
";
    let (mut bench, _) = of_script(script, ON, cx);
    bench.chooses_row(CRATE);
    assert!(!bench.sees("pieces-hardly"));
    bench.breaks();
    let made = bench.pieces_made()[0].clone();
    let core = hardly_breaks(&made.broken).expect("one piece is most of it");
    assert!(
        core.ends_with(
            " of its shapes go through each other. Make them touch, or give each a part of its own"
        ),
        "{core}"
    );
    let said = format!("It {core}.");
    assert_eq!(bench.label("pieces-hardly"), said);
    bench.chooses_whole();
    let line = bench.label("pieces-0");
    assert!(line.starts_with("crate, "), "{line}");
    assert!(line.ends_with(&format!(" on average, {said}")), "{line}");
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

#[gpui_kit::test]
fn a_click_on_a_piece_that_is_apart_chooses_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(ON, cx);
    let before = content(&folder);
    let all = bench.is_apart();
    let (one, other) = (all[0], all[1]);
    bench.clicks_piece(one);
    assert_eq!(bench.parts_of_choice(), [WALL]);
    assert_eq!(bench.piece(), Some((WALL, one)));
    // What is said of it, and nothing that Kassets does not know.
    assert_eq!(bench.label("piece"), format!("Piece {one}"));
    let size = bench.label("piece-size");
    assert!(
        size.starts_with("Size: 0.") && size.ends_with(" × 0.20 m"),
        "{size}"
    );
    let volume = bench.label("piece-volume");
    assert!(
        volume.starts_with("Volume: 0.") && volume.ends_with(" m³"),
        "{volume}"
    );
    // Another one of the same part.
    bench.clicks_piece(other);
    assert_eq!(bench.parts_of_choice(), [WALL]);
    assert_eq!(bench.piece(), Some((WALL, other)));
    // Another part, which is not broken.
    let lamp = Vec3::new(1.5, 0.45, 0.3);
    let foot = bench.in_pieces().bounds.expect("a model");
    let foot = ((foot.min + foot.max) / 2.0).with_y(foot.min.y);
    let apart = bench.pieces_drawn().expect("the pieces").apart;
    bench.clicks_at(lamp + (lamp.with_y(0.0) - foot) * apart);
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![LAMP], None));

    // It goes with the look, and nothing is tried nor written.
    bench.clicks_piece(one);
    assert!(bench.piece().is_some());
    bench.press("shift-b");
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![WALL], None));
    assert!(!bench.sees("piece"));
    assert!(bench.choices().is_empty() && !bench.can_undo());
    assert_eq!(content(&folder), before);
}

#[gpui_kit::test]
fn the_pieces_that_a_piece_touches_are_seen(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    let one = bench.is_apart()[0];
    assert_eq!(bench.piece_lines(), [0; 3]);
    bench.clicks_piece(one);
    let wall = bench.pieces_made()[0].clone();
    let contacts = wall.broken.contacts.iter().map(|it| it.pieces);
    let contacts = contacts.filter(|pieces| pieces.contains(&one));
    let touching: BTreeSet<u32> = contacts.flatten().filter(|it| *it != one).collect();
    assert!(!touching.is_empty());
    let said = format!("Neighbours: {}", touching.len());
    assert_eq!(bench.label("piece-touching"), said);
    let lines_of = |number: &u32| {
        wall.broken.pieces[*number as usize]
            .outline(wall.inside)
            .len()
    };
    let [own, others, envelope] = bench.piece_lines();
    assert_eq!(own, lines_of(&one));
    assert_eq!(others, touching.iter().map(lines_of).sum::<usize>());

    // Its envelope is there with the points alone.
    assert_eq!(envelope, 0);
    bench.press("shift-p");
    assert!(bench.piece_lines()[2] >= 6);
    bench.press("shift-p");
    assert_eq!(bench.piece_lines(), [own, others, 0]);
}

#[gpui_kit::test]
fn escape_lets_go_of_the_piece_first(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    let one = bench.is_apart()[0];
    bench.clicks_piece(one);
    assert!(bench.piece().is_some());
    bench.press("escape");
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![WALL], None));
    assert_eq!(bench.piece_lines(), [0; 3]);
    assert!(bench.pieces_drawn().is_some());
    // The same one again: it was let go of.
    bench.clicks_piece(one);
    assert_eq!(bench.piece(), Some((WALL, one)));
    bench.press("escape");
    bench.press("escape");
    assert!(bench.parts_of_choice().is_empty());
    assert!(bench.pieces_drawn().is_some());
}

#[gpui_kit::test]
fn a_piece_is_let_go_of_when_its_part_breaks_otherwise(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(ON, cx);
    let one = bench.is_apart()[0];
    bench.clicks_piece(one);
    assert!(bench.piece().is_some());
    let first = bench.pieces_made()[0].clone();
    let larger = YARD.replace("ka.length('piece', 0.5,", "ka.length('piece', 0.9,");
    bench.save(&folder.join("yard.kasset"), &larger);
    bench.wait("other pieces", |bench| {
        let told = bench.shards().map(|shards| shards.told());
        let made = told.filter(|told| matches!(told.end, Some(Ok(_))));
        let wall = made.and_then(|told| told.breaks.into_iter().next()??.ok());
        wall.is_some_and(|wall| !Arc::ptr_eq(&wall, &first))
    });
    bench.waits_for_pieces();
    // Its number is that of another piece now, or of none.
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![WALL], None));
    assert_eq!(bench.piece_lines(), [0; 3]);
    assert_eq!(bench.label("piece"), "No piece chosen");
}

#[gpui_kit::test]
fn a_hand_that_places_a_wall_sees_it_whole_then_in_its_pieces_there(cx: &mut TestAppContext) {
    let wall = "\
local concrete = ka.matter('concrete', { pieces = 0.5 })
return ka.model({ version = 1, make = function()
return ka.part('wall', { ka.box(2, 1.5, 0.2):move(0, 0.75, 0) }, { matter = concrete })
end })
";
    let yard = "\
local wall = require('./yard_wall.kasset')
return ka.model({
version = 1,
make = function()
return ka.part('yard', {
wall:make():named('wall_1'),
wall:make():move(3, 0, 0):named('wall_2'),
})
end,
})
";
    let files = [
        ("yard.kasset", yard),
        ("yard_wall.kasset", wall),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    bench.breaks();
    let ran = reading(&bench);

    // In the mode, what moves is what is in the picture.
    bench.chooses_row(WALL);
    enters(&mut bench);
    assert!(bench.is_whole_drawn());
    bench.press("right");
    let there = pivot(&bench, "wall_1");
    assert!((there.length() - 0.1).abs() < 1e-3, "{there}");
    assert!(bench.is_whole_drawn() && reading(&bench) == ran);

    // Out of it the pieces are back, where the wall is now, though nothing is saved.
    bench.press("g");
    bench.wait("the run", |bench| reading(bench) != ran);
    bench.waits_for_pieces();
    let seen = bench.in_pieces().piece_apart(WALL, [0.0; 3], 0.0);
    assert!(seen.w_axis.truncate().distance(there) < 1e-4);

    // To see them leaves the mode.
    bench.press("shift-b");
    enters(&mut bench);
    bench.press("shift-b");
    bench.waits_for_pieces();
    assert!(!bench.sees_in(ModelView::is_ready_to_place));
}

/// A yard of two walls of another script, placed by it.
const WALLS: &str = "\
local wall = require('./yard_wall.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', { wall:make():named('wall_1'), wall:make():move(3, 0, 0):named('wall_2') })
end })
";

/// The wall, in pieces of this size: of a tenth, they take seconds to be made.
fn wall(pieces: f32) -> String {
    format!(
        "\
local concrete = ka.matter('concrete', {{ pieces = {pieces} }})
return ka.model({{ version = 1, make = function()
return ka.part('wall', {{ ka.box(2, 1.5, 0.2):move(0, 0.75, 0) }}, {{ matter = concrete }})
end }})
"
    )
}

/// The yard with its pieces all the way apart: the camera stepped back for them.
fn walls_apart(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    walls_apart_beside(&[], cx)
}

/// The same, with other files in the folder.
fn walls_apart_beside(others: &[(&str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let wall = wall(0.5);
    let mut files = vec![
        ("yard.kasset", WALLS),
        ("yard_wall.kasset", &*wall),
        ("kassets.toml", ON),
    ];
    files.extend_from_slice(others);
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.rests();
    let whole = bench.looks().0;
    bench.breaks();
    bench.slides("pieces-apart", &[0.5, 1.0]);
    assert!(bench.looks().0.distance > whole.distance);
    (bench, folder)
}

impl Bench {
    /// The wall is saved with smaller pieces: the images of the window until its new pieces are in the picture,
    /// and for a second after: see [`Self::image`].
    fn breaks_again(&mut self, folder: &std::path::Path) -> Vec<(Option<Breaking>, Camera, bool)> {
        let old = self.in_pieces().id;
        self.save(&folder.join("yard_wall.kasset"), &wall(0.1));
        let mut images = Vec::new();
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(120), "the new pieces");
            thread::sleep(Duration::from_millis(5));
            self.library.update(&mut self.cx, Library::woken);
            self.pass(16);
            images.push(self.image());
            let new = self.shards().and_then(|shards| match shards.told().end {
                Some(Ok(made)) => Some(made.id).filter(|id| *id != old),
                _ => None,
            });
            let drawn = self.sees_in(|view| {
                let card = view.card().and_then(|card| card.pictures.last().copied());
                card.map(|(id, _)| id)
            });
            if new.is_some() && drawn == new {
                break;
            }
        }
        // What moves once they are there.
        for _ in 0..60 {
            self.pass(16);
            images.push(self.image());
        }
        images
    }

    /// How far apart the pieces of the last image were, where the camera was, and whether they were dimmed.
    fn image(&self) -> (Option<Breaking>, Camera, bool) {
        let is_dimmed = self.library.read_with(&self.cx, |library, cx| {
            let now = cx.background_executor().now();
            library.view.read(cx).are_pieces_old(now)
        });
        (self.pieces_drawn(), self.looks().0, is_dimmed)
    }
}

/// Of a building whose placed model is saved while it is apart, what is in the picture stays until the new pieces
/// take its place.
#[gpui_kit::test]
fn a_placed_model_that_changes_keeps_the_pieces_apart_until_the_new_ones_are_there(
    cx: &mut TestAppContext,
) {
    let (mut bench, folder) = walls_apart(cx);
    let apart = bench.pieces_drawn().expect("the pieces").apart;
    let images = bench.breaks_again(&folder);
    let is_apart = |(drawn, _, _): &(Option<Breaking>, Camera, bool)| {
        drawn.is_some_and(|drawn| (drawn.apart - apart).abs() < 1e-4)
    };
    let whole = images.iter().position(|image| !is_apart(image));
    assert!(whole.is_none(), "{whole:?} of {}: {images:?}", images.len());
    // The new ones take seconds: those of before are dimmed meanwhile.
    assert!(
        images.iter().any(|(_, _, is_dimmed)| *is_dimmed),
        "{images:?}"
    );
    bench.settle();
    let drawn = bench.pieces_drawn().expect("the new pieces");
    assert!((drawn.apart - apart).abs() < 1e-4, "{drawn:?}");
}

/// A building that is chosen away from while it breaks again goes as it is seen: in the pieces of before, until
/// the other model is there.
#[gpui_kit::test]
fn a_building_that_is_left_is_not_seen_whole(cx: &mut TestAppContext) {
    let stool = a_box("1");
    let (mut bench, folder) = walls_apart_beside(&[("zinc.kasset", &stool)], cx);
    let apart = bench.pieces_drawn().expect("the pieces").apart;
    let is_apart =
        |drawn: &Option<Breaking>| drawn.is_some_and(|drawn| (drawn.apart - apart).abs() < 1e-4);
    let yard = |bench: &Bench| bench.sees_in(|view| view.shown().map(Model::id));
    let before = yard(&bench);
    bench.save(&folder.join("yard_wall.kasset"), &wall(0.1));
    let start = Instant::now();
    while yard(&bench) == before {
        assert!(start.elapsed() < Duration::from_secs(60), "the yard again");
        thread::sleep(Duration::from_millis(5));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.pass(16);
    }
    assert!(is_apart(&bench.pieces_drawn()));
    let at = bench
        .names()
        .iter()
        .position(|name| name == "zinc")
        .unwrap();
    bench.library.update(&mut bench.cx, |library, cx| {
        library.show(at, How::Alone, cx);
    });
    let mut images = Vec::new();
    // Until the box is read, the window has time to show what it left.
    for _ in 0..10 {
        bench.pass(100);
        images.push((bench.shown(), bench.pieces_drawn()));
    }
    let start = Instant::now();
    while bench.shown().as_deref() != Some("zinc") {
        assert!(start.elapsed() < Duration::from_secs(60), "the box");
        thread::sleep(Duration::from_millis(5));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.pass(16);
        images.push((bench.shown(), bench.pieces_drawn()));
    }
    let whole = images
        .iter()
        .position(|(shown, drawn)| shown.as_deref() == Some("yard") && !is_apart(drawn));
    assert!(whole.is_none(), "{whole:?} of {}: {images:?}", images.len());
}

#[gpui_kit::test]
fn the_camera_stays_while_a_building_is_broken_again(cx: &mut TestAppContext) {
    let (mut bench, folder) = walls_apart(cx);
    let camera = bench.looks().0;
    let images = bench.breaks_again(&folder);
    let moved = images.iter().position(|(_, at, _)| {
        (at.distance - camera.distance).abs() > 1e-3 || at.target.distance(camera.target) > 1e-3
    });
    assert!(
        moved.is_none(),
        "{moved:?} of {}: {camera:?} {images:?}",
        images.len()
    );
    bench.settle();
    assert!(
        bench.is_back_at(&camera),
        "{camera:?} {:?}",
        bench.looks().0
    );
}

#[gpui_kit::test]
fn a_click_on_a_whole_model_is_as_before(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.press("2");
    let on_the_wall = Vec3::new(0.5, 1.2, 0.1);
    bench.clicks_at(on_the_wall);
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![WALL], None));
    assert!(!bench.sees("piece"));
    assert!(bench.shards().is_none());
    // The same once its pieces were seen and let go of.
    bench.chooses_whole();
    bench.breaks();
    bench.press("shift-b");
    bench.clicks_at(on_the_wall);
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![WALL], None));
}

#[gpui_kit::test]
fn the_keys_go_from_a_piece_to_another(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.chooses_row(WALL);
    assert!(!bench.sees("piece"));
    bench.breaks();
    assert_eq!(bench.label("piece"), "No piece chosen");
    // A click on its line gives it the keys, as Tab does.
    bench.click("piece");
    let last = bench.pieces_made()[0].broken.pieces.len() as u32 - 1;
    for (key, number) in [("down", 0), ("down", 1), ("up", 0), ("up", 0)] {
        bench.press(key);
        assert_eq!(bench.piece(), Some((WALL, number)), "{key}");
    }
    bench.press("escape");
    assert_eq!((bench.parts_of_choice(), bench.piece()), (vec![WALL], None));
    bench.press("up");
    assert_eq!(bench.piece(), Some((WALL, last)));
}

#[gpui_kit::test]
fn a_click_on_a_face_inside_chooses_its_piece(cx: &mut TestAppContext) {
    // One piece after the other: nothing is before the faces that are cut.
    let beam = "\
local raw = ka.material('raw', { tint = '#c01010', roughness = 1 })
local concrete = ka.matter('concrete', { pieces = 0.5, inside = raw })
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('beam', { ka.box(2, 0.2, 0.2):move(0, 0.1, 0) }, { matter = concrete }) })
end })
";
    let (mut bench, _) = of_script(beam, ON, cx);
    bench.breaks();
    bench.slides("pieces-apart", &[0.5, 0.95]);
    let (made, model) = (bench.pieces_made()[0].clone(), bench.in_pieces());
    let (eye, apart) = (bench.looks().0.eye(), bench.pieces_drawn().unwrap().apart);
    let vector = |it: [f64; 3]| Vec3::from(it.map(|it| it as f32));
    // Each of the two sides of a cut, with how much it is turned to the eye.
    let sides = made.broken.contacts.iter().flat_map(|contact| {
        let [one, other] = contact.pieces;
        [(one, 1.0), (other, -1.0)].map(|(number, way)| {
            let piece = &made.broken.pieces[number as usize];
            let place = model.piece_apart(WALL, piece.centre, apart);
            let at = place.transform_point3(vector(contact.centre));
            let facing = (vector(contact.way) * way).dot((eye - at).normalize());
            (number, at, facing)
        })
    });
    let (number, at, _) = sides
        .max_by(|one, other| one.2.total_cmp(&other.2))
        .expect("the beam is in several pieces");
    // They are narrow, seen from there: with all the pixels of the screen.
    bench.draw_whole();
    bench.clicks_at(at);
    // No row has the material that is only inside.
    assert_eq!(bench.parts_of_choice(), [WALL]);
    assert_eq!(bench.piece(), Some((WALL, number)));
}

#[gpui_kit::test]
fn the_lines_of_a_piece_are_laid_once_while_nothing_moves(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    let one = bench.is_apart()[0];
    bench.clicks_piece(one);
    let laid = |bench: &Bench| bench.sees_in(|view| view.counts_of_pieces()[2]);
    let before = laid(&bench);
    assert!(before > 0);
    for _ in 0..3 {
        bench.library.update(&mut bench.cx, |library, cx| {
            library.view.update(cx, |_, cx| cx.notify());
        });
        bench.settle();
    }
    assert_eq!(laid(&bench), before);
    bench.turns();
    assert!(laid(&bench) > before);
}

#[gpui_kit::test]
fn a_model_of_many_parts_is_gone_through_once(cx: &mut TestAppContext) {
    let text = "\
local stone = ka.matter('stone', { pieces = 0.5 })
local steel = ka.matter('steel')
return ka.model({ version = 1, make = function()
local all = { ka.part('wall', { ka.box(2, 1.5, 0.2):move(0, 0.75, 0) }, { matter = stone }) }
for at = 1, 300 do
table.insert(all, ka.part('post_' .. at, { ka.box(0.05, 1, 0.05):move(at * 0.1, 0.5, 0.5) }, { matter = steel }))
end
return ka.part('yard', all)
end })
";
    let (mut bench, _) = of_script(text, ON, cx);
    let counts = |bench: &Bench| bench.sees_in(ModelView::counts_of_pieces);
    // All of them, with the one that holds them.
    assert_eq!(counts(&bench)[0], 302);
    bench.breaks();
    bench.slides("pieces-apart", &[0.2, 0.5]);
    assert_eq!(bench.label("pieces-whole-fold"), "Not to be broken, 300");
    let [at_rest, heard, _] = counts(&bench);
    // Then the wall alone, each time that more is known of it.
    assert_eq!(at_rest, 302);
    assert!((1..10).contains(&heard), "{heard}");
}

#[gpui_kit::test]
fn what_was_said_of_the_pieces_goes_with_the_parts_that_change(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(ON, cx);
    paint(&folder.join("red.png"), [250, 20, 20]);
    let view = bench.read(|library| library.view.clone());
    let texture = |bench: &mut Bench| {
        let files = BTreeMap::from([(Role::Colour, PathBuf::from("red.png"))]);
        let texture = Setting::Texture(Said::To(Worn::inside(&files).unwrap()));
        view.update(&mut bench.cx, |view, cx| {
            let change = Change::Done(LayerChange::Setting(texture));
            view.trials.change(change, None, || vec![Target::Model]);
            cx.notify();
        });
        bench.settle();
    };
    let undo = |bench: &mut Bench| {
        view.update(&mut bench.cx, |view, cx| {
            assert!(view.trials.travel(Way::Undo).is_some());
            cx.notify();
        });
        bench.settle();
    };
    bench.breaks();
    bench.press("shift-b");
    // They are as they were: what was said of them is still so.
    assert!(bench.label("pieces").ends_with(" in all"));
    texture(&mut bench);
    assert_eq!(bench.label("pieces"), "Pieces, 2 parts to break");

    // The other way.
    bench.press("shift-b");
    bench.wait("why there is none", |bench| {
        let told = bench.shards().map(|shards| shards.told());
        matches!(told.and_then(|told| told.end), Some(Err(_)))
    });
    bench.settle();
    bench.chooses_row(WALL);
    assert_eq!(bench.label("pieces"), "Pieces, Cannot be broken");
    bench.press("shift-b");
    undo(&mut bench);
    assert!(!bench.sees("pieces-why"));
    // They are the same as at first, and may be seen.
    bench.breaks();
    assert!(bench.pieces_drawn().is_some());
}

#[gpui_kit::test]
fn a_part_that_is_hidden_is_not_to_be_broken(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.click_row(COPING);
    bench.press("h");
    bench.chooses_whole();
    assert_eq!(bench.label("pieces"), "Pieces, 1 part to break");
    bench.click_row(WALL);
    bench.press("h");
    bench.chooses_whole();
    bench.click("see-pieces");
    bench.wait("why there is none", |bench| {
        let told = bench.shards().map(|shards| shards.told());
        told.is_some_and(|told| told.end.is_some())
    });
    bench.settle();
    // The steps are seen.
    let why = "None of the parts that are seen can be broken.";
    assert_eq!(bench.label("pieces-wrong"), why);
}

#[gpui_kit::test]
fn a_tab_left_with_its_pieces_apart_is_found_as_it_was(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.turns();
    let before = bench.looks().0;
    bench.breaks();
    bench.slides("pieces-apart", &[0.3, 0.7]);
    assert!(bench.looks().0.distance > before.distance + 0.1);
    for tab in ["tabs-library", "tabs-1"] {
        bench.click_tab(tab);
        bench.rests();
    }
    assert!(bench.pieces_drawn().is_none() && bench.is_whole_drawn());
    assert!(bench.is_back_at(&before), "{:?}", bench.looks().0);
}

#[gpui_kit::test]
fn the_camera_comes_back_out_of_alone(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.turns();
    let before = bench.looks().0;
    bench.breaks();
    bench.slides("pieces-apart", &[0.3, 0.7]);
    bench.click_row(WALL);
    bench.press("o");
    // The look is let go of while the wall is alone.
    bench.click("see-pieces");
    assert!(bench.pieces_drawn().is_none());
    bench.click("alone-back");
    assert!(bench.is_back_at(&before), "{:?}", bench.looks().0);
}

#[gpui_kit::test]
fn the_pieces_are_shown_from_their_section(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    assert_eq!(bench.label("pieces-turn"), "Show the pieces");
    bench.click("pieces-turn");
    bench.waits_for_pieces();
    assert_eq!(bench.label("pieces-turn"), "Show the model");
    // One state, whatever turns it: the key lets go of them, and the section says so.
    bench.press("shift-b");
    assert!(bench.pieces_drawn().is_none());
    assert_eq!(bench.label("pieces-turn"), "Show the pieces");
    bench.breaks();
    bench.click("pieces-turn");
    assert!(bench.pieces_drawn().is_none() && bench.is_whole_drawn());
}

#[gpui_kit::test]
fn a_part_shows_its_pieces_from_its_section(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.chooses_row(WALL);
    // The bar has no room for its button then; the panel is there for the part.
    bench.resize(500.0, 1200.0);
    assert!(!bench.sees("see-pieces"));
    assert_eq!(bench.label("pieces-turn"), "Show the pieces");
    bench.click("pieces-turn");
    bench.waits_for_pieces();
    assert_eq!(bench.label("pieces-turn"), "Show the model");
    assert!(bench.sees("pieces-apart-track"));
    // One that cannot be broken has it too: it is about the whole model.
    bench.chooses_row(STEPS);
    assert_eq!(bench.label("pieces-turn"), "Show the model");
    bench.click("pieces-turn");
    assert!(bench.pieces_drawn().is_none());
    assert_eq!(bench.label("pieces-turn"), "Show the pieces");
}

/// What `ka inspect --pieces` says of a script, on its line that begins with this word, without it.
fn inspected(file: &std::path::Path, word: &str) -> Option<String> {
    let said = inspect::said_in_pieces(file);
    let line = said
        .lines()
        .find(|line| line.starts_with(&format!("{word} ")));
    line.map(|line| line[word.len()..].trim().to_owned())
}

#[gpui_kit::test]
fn the_pieces_section_says_what_rests_as_inspect(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard(ON, cx);
    // Nothing is said of it before the pieces are made.
    assert!(!bench.sees("pieces-rests"));
    bench.breaks();
    bench.waits_for_rests();
    // The coping on the wall.
    let file = folder.join("yard.kasset");
    let said = inspected(&file, "rests").expect("the coping rests on the wall");
    assert!(
        said.ends_with(", between the pieces of 1 two parts"),
        "{said}"
    );
    assert_eq!(bench.label("pieces-rests"), format!("Rests: {said}"));
    assert_eq!(inspected(&file, "sunk"), None);
    assert!(!bench.sees("pieces-sunk") && !bench.sees("pieces-near"));
    assert!(!bench.sees("pieces-rests-unread"));
}

#[gpui_kit::test]
fn a_part_says_the_parts_its_pieces_rest_on(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.chooses_row(COPING);
    bench.breaks();
    bench.waits_for_rests();
    let said = bench.label("pieces-rest-0");
    assert!(said.starts_with("yard/wall, under it, "), "{said}");
    assert!(
        said.ends_with(" pieces") || said.ends_with(" piece"),
        "{said}"
    );
    assert!(!bench.sees("pieces-rest-1"));
    // A click chooses it, which says the other way round.
    bench.click("pieces-rest-0");
    let parts = bench.parts_of_choice();
    assert!(
        !parts.is_empty() && parts.iter().all(|part| *part == WALL),
        "{parts:?}"
    );
    let said = bench.label("pieces-rest-0");
    assert!(said.starts_with("yard/coping, on it, "), "{said}");
    // One that cannot be broken says nothing of it.
    bench.chooses_row(STEPS);
    assert!(!bench.sees("pieces-rest-0"));
}

#[gpui_kit::test]
fn sunk_parts_are_said_with_the_deepest(cx: &mut TestAppContext) {
    // A beam 100 mm into a wall, as `ka inspect` has it.
    let house = "\
local concrete = ka.matter('concrete', { pieces = 0.3 })
return ka.model({ version = 1, make = function()
return ka.part('house', {
ka.part('wall', { ka.box(0.5, 2, 2):move(-0.25, 1, 0) }, { matter = concrete }),
ka.part('beam', { ka.box(1, 0.2, 0.2):move(0.4, 1.5, 0) }, { matter = concrete }) })
end })
";
    let (mut bench, folder) = of_script(house, ON, cx);
    assert!(!bench.sees("pieces-sunk"));
    bench.breaks();
    bench.waits_for_rests();
    let said = inspected(&folder.join("yard.kasset"), "sunk").expect("the beam is too deep");
    assert!(
        said.contains("the deepest house/wall and house/beam, "),
        "{said}"
    );
    assert!(said.ends_with(" mm in"), "{said}");
    assert_eq!(bench.label("pieces-sunk"), format!("{said}."));
}

#[gpui_kit::test]
fn parts_that_nearly_touch_are_said_with_the_nearest(cx: &mut TestAppContext) {
    // A block 2 mm over the one below, and a leaf 3 mm from its post, which a hinge holds.
    let wall = "\
local concrete = ka.matter('concrete', { pieces = 0.3 })
return ka.model({ version = 1, make = function()
return ka.part('wall', {
ka.part('low', { ka.box(1, 0.5, 0.5):move(0, 0.25, 0) }, { matter = concrete }),
ka.part('high', { ka.box(1, 0.5, 0.5):move(0, 0.752, 0) }, { matter = concrete }),
ka.part('leaf', { ka.box(1, 0.5, 0.5):move(1.003, 0.25, 0) }, { matter = concrete }),
ka.point('hinge'):holds('low', 'leaf'):move(0.5, 0.25, 0) })
end })
";
    let (mut bench, folder) = of_script(wall, ON, cx);
    bench.breaks();
    bench.waits_for_rests();
    let said = inspected(&folder.join("yard.kasset"), "near").expect("the block is too high");
    assert!(said.starts_with("1 two parts nearly touch"), "{said}");
    assert!(said.ends_with(", 2 mm apart"), "{said}");
    assert_eq!(bench.label("pieces-near"), format!("{said}."));
}

#[gpui_kit::test]
fn rests_that_take_too_long_are_not_read(cx: &mut TestAppContext) {
    // A thousand boxes at one place, as in the test of the build that they stop.
    let heap = "\
local pine = ka.matter('pine', { pieces = 0.1 })
return ka.model({ version = 1, make = function()
local boxes = {}
for at = 1, 1000 do
boxes[at] = ka.part('box_' .. at, { ka.box(0.1, 0.1, 0.2) }, { matter = pine })
end
return ka.part('heap', boxes)
end })
";
    let (mut bench, folder) = of_script(heap, ON, cx);
    bench.breaks();
    bench.waits_for_rests();
    let said = bench.label("pieces-rests-unread");
    assert!(said.starts_with("The pieces of \"heap/box_"), "{said}");
    let wanted = " are too many at one place to find what rests on what: put the parts apart, or give them larger \
                  pieces.";
    assert!(said.ends_with(wanted), "{said}");
    // In the words of the command, which has it among its warnings.
    let inspected = inspect::said_in_pieces(&folder.join("yard.kasset"));
    assert!(inspected.contains(&said[1..said.len() - 1]), "{inspected}");
    assert!(!bench.sees("pieces-rests") && !bench.sees("pieces-sunk"));
}

#[gpui_kit::test]
fn the_numbers_are_those_of_the_pieces_that_are_drawn(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    let whole = bench.label("model-triangles");
    bench.breaks();
    let drawn = bench.in_pieces().triangles_drawn();
    let made = bench.pieces_made();
    let pieces: usize = made.iter().map(|made| made.broken.pieces.len()).sum();
    let [drawn, pieces] = [drawn, pieces].map(|count| grouped(count as u64));
    let said = format!("Triangles: {drawn} drawn, {pieces} pieces");
    assert_eq!(bench.label("model-triangles"), said);
    assert_ne!(said, whole);
    // Those of the model again, once it is there.
    bench.press("shift-b");
    bench.wait("the model", Bench::is_whole_drawn);
    bench.settle();
    assert_eq!(bench.label("model-triangles"), whole);
}

/// The yard with as many more settings as hold the title of its pieces at the foot of a window of 1400 x 900.
fn yard_under_settings(cx: &mut TestAppContext) -> Bench {
    let more =
        (1..=20).map(|at| format!("ka.length('length_{at}', 1, {{ min = 0.5, max = 3 }}), "));
    let text = YARD.replace(
        "settings = { ",
        &format!("settings = {{ {}", more.collect::<String>()),
    );
    let (mut bench, _) = of_script(&text, ON, cx);
    bench.resize(1400.0, 900.0);
    bench.settle();
    bench
}

#[gpui_kit::test]
fn a_section_that_opens_shows_its_last_line(cx: &mut TestAppContext) {
    let mut bench = yard_under_settings(cx);
    let (title, place) = (bench.bounds("pieces"), bench.bounds("section-pieces"));
    assert!(
        title.top() < place.top(),
        "not held at the foot: {title:?} {place:?}"
    );
    bench.breaks();
    // What the pieces open in it is in sight, to its last line, between its title and those held under it.
    let (title, last) = (
        bench.bounds("pieces"),
        bench.bounds("pieces-show-materials"),
    );
    let under = bench.bounds("look");
    assert!(title.bottom() <= last.top(), "{title:?} {last:?}");
    assert!(last.bottom() <= under.top(), "{last:?} {under:?}");
}

/// Parts that cannot be broken by some of their shapes. The third one of `rods` has too many sides for an engine,
/// inside the first box; the last two of `pair` go through each other, and are one piece of too many corners.
const RODS: &str = "\
local stone = ka.matter('stone', { pieces = 5 })
local concrete = ka.matter('concrete', { pieces = 0.5 })
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('rods', {
ka.box(1, 1, 1),
ka.box(1, 1, 1):move(5, 0, 0),
ka.turned({ { 0.1, 0 }, { 0.1, 1 } }, { sides = 200 }),
}, { matter = stone }),
ka.part('pair', {
ka.box(1, 1, 1):move(0, 0, -5),
ka.turned({ { 0.1, 0 }, { 0.1, 1 } }, { sides = 120 }):move(0, 0, 5),
ka.turned({ { 0.09, 0 }, { 0.09, 2 } }, { sides = 120 }):move(0, 0, 5),
}, { matter = stone }),
ka.part('wall', { ka.box(2, 1.5, 0.2):move(0, 0.75, -3) }, { matter = concrete }) })
end })
";
const RODS_ROW: usize = 1;
const PAIR: usize = 2;
/// Where the third shape of `rods` is made.
const ROD_LINE: usize = 8;

/// The rods, once their pieces were asked for: what refuses them is known then.
fn rods(cx: &mut TestAppContext) -> Bench {
    let (mut bench, _) = of_script(RODS, ON, cx);
    bench.breaks();
    bench
}

impl Bench {
    fn shapes_outlined(&self) -> Vec<u32> {
        self.sees_in(ModelView::shapes_outlined)
    }

    /// The lines over the picture: of the shapes, and of those beside them.
    fn shape_lines(&mut self) -> [usize; 2] {
        let library = self.library.clone();
        self.cx.update(|window, cx| {
            let view = library.read(cx).view.clone();
            view.update(cx, |view, _| view.shape_lines_drawn(window))
        })
    }

    /// Goes with the Tab key until this has the keyboard: its ring is there.
    fn tabs_to(&mut self, id: &str) {
        let ring = format!("{id}-focus-ring");
        for _ in 0..200 {
            if self.sees(&ring) {
                return;
            }
            self.tap("tab");
            self.settle();
        }
        panic!("the Tab key does not go to {id}");
    }
}

#[gpui_kit::test]
fn the_shape_of_a_refusal_is_a_link_that_shows_it(cx: &mut TestAppContext) {
    let mut bench = rods(cx);
    bench.chooses_row(RODS_ROW);
    let why = bench.label("pieces-why");
    assert!(
        why.starts_with("In its shape 3, the envelope of a piece has "),
        "{why}"
    );
    assert_eq!(
        bench.label("pieces-why-shape-0"),
        "Shape 3: go near it, and outline it"
    );
    assert!(bench.shapes_outlined().is_empty());
    assert_eq!(bench.shape_lines(), [0; 2]);
    let before = bench.looks().0;
    bench.click("pieces-why-shape-0");
    assert_eq!(bench.parts_of_choice(), [RODS_ROW]);
    assert_eq!(bench.shapes_outlined(), [2]);
    // Near the rod, which is inside the first box.
    let rod = Vec3::new(0.0, 0.5, 0.0);
    let now = bench.looks().0;
    assert!(now.distance < before.distance, "{now:?} {before:?}");
    assert!(
        now.target.distance(rod) < before.target.distance(rod),
        "{now:?} {before:?}"
    );
    // The box it is in is beside it, thinly; the other one is away.
    let [own, beside] = bench.shape_lines();
    assert!(own > beside && beside > 0, "{own} {beside}");
}

#[gpui_kit::test]
fn the_lines_of_a_refused_shape_are_one_click_away(cx: &mut TestAppContext) {
    let mut bench = rods(cx);
    bench.chooses_row(RODS_ROW);
    bench.click("pieces-why-lines");
    assert!(bench.is_on_script());
    assert_eq!(bench.place().0, ROD_LINE);
    assert_eq!(bench.parts_of_choice(), [RODS_ROW]);
    assert_eq!(bench.shapes_outlined(), [2]);
}

#[gpui_kit::test]
fn two_refused_shapes_are_two_links(cx: &mut TestAppContext) {
    let mut bench = rods(cx);
    bench.chooses_row(PAIR);
    let why = bench.label("pieces-why");
    assert!(
        why.starts_with("In its shapes 2 and 3, the envelope of a piece has "),
        "{why}"
    );
    for (at, shape) in [(0, 2), (1, 3)] {
        let said = format!("Shape {shape}: go near it, and outline it");
        assert_eq!(bench.label(&format!("pieces-why-shape-{at}")), said);
    }
    bench.click("pieces-why-shape-0");
    assert_eq!(bench.shapes_outlined(), [1]);
    // By the keys, and each is beside the other.
    bench.tabs_to("pieces-why-shape-1");
    bench.press("enter");
    assert_eq!(bench.shapes_outlined(), [2]);
    let [own, beside] = bench.shape_lines();
    assert!(own > 0 && beside > 0, "{own} {beside}");
}
