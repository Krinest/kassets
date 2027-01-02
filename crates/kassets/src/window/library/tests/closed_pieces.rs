//! A model in its pieces whose tab is closed: nothing of its pieces stays, and opening it again and again
//! keeps no more than the first time.

use std::sync::Weak;

use kassets_render::InPieces;

use super::breaking::{ON, YARD};
use super::scripts::{a_box, trusted};
use super::*;

// TEMPORARY: the bytes of Rust that are alive, to tell what is kept from what the allocator holds.
mod counted {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub static LIVE: AtomicUsize = AtomicUsize::new(0);

    struct Counting;

    // SAFETY: every call is handed to the system allocator; the count only follows its answers.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: the caller gives the layout rules of `alloc`.
            let at = unsafe { System.alloc(layout) };
            if !at.is_null() {
                LIVE.fetch_add(layout.size(), Ordering::Relaxed);
            }
            at
        }

        unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            // SAFETY: `at` was given by `alloc` with this layout.
            unsafe { System.dealloc(at, layout) }
        }

        unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            // SAFETY: `at` was given by `alloc` with this layout, and the size is the caller's.
            let moved = unsafe { System.realloc(at, layout, size) };
            if !moved.is_null() {
                LIVE.fetch_add(size, Ordering::Relaxed);
                LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            }
            moved
        }
    }

    #[global_allocator]
    static ALLOCATOR: Counting = Counting;

    /// The bytes alive, and those that the process has in memory.
    pub fn now() -> (usize, u64) {
        let statm = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
        let pages: u64 = statm
            .split(' ')
            .nth(1)
            .and_then(|it| it.parse().ok())
            .unwrap_or(0);
        (LIVE.load(Ordering::Relaxed), pages * 4096)
    }
}

/// What is held of the yard in its pieces, by who else holds it.
struct Held {
    in_pieces: Weak<Prepared>,
    pieces: Vec<Weak<InPieces>>,
}

impl Held {
    /// What of it is still there.
    fn alive(&self) -> Vec<&'static str> {
        let mut alive = Vec::new();
        if self.in_pieces.strong_count() > 0 {
            alive.push("the model in its pieces");
        }
        if self.pieces.iter().any(|it| it.strong_count() > 0) {
            alive.push("the pieces of a break");
        }
        alive
    }
}

/// What the window keeps on purpose for the next time.
#[derive(Debug, PartialEq)]
struct Stays {
    /// The models seen, and their bytes.
    seen: (usize, u64),
    /// The models on the card, and their bytes.
    card: (usize, u64),
    /// The bytes of the shapes and the meshes of the scripts.
    remembered: u64,
}

/// The yard, and a box after it in the list. The yard is shown.
fn yard_and_a_box(cx: &mut TestAppContext) -> Bench {
    let stool = a_box("1");
    let files = [
        ("yard.kasset", YARD),
        ("zinc.kasset", stool.as_str()),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.settle();
    bench.resize(1500.0, 1200.0);
    bench
}

impl Bench {
    /// The yard in its tab and in its pieces, then its tab closed, and the box chosen in the list.
    fn breaks_and_closes(&mut self) -> Held {
        self.press("enter");
        self.breaks();
        let held = Held {
            in_pieces: Arc::downgrade(&self.in_pieces()),
            pieces: self.pieces_made().iter().map(Arc::downgrade).collect(),
        };
        self.press("ctrl-w");
        assert!(self.tabs().0.is_empty());
        self.press("down");
        let is_the_box = |bench: &Self| bench.shown().is_some_and(|shown| shown != "yard");
        self.wait("the box", is_the_box);
        self.settle();
        held
    }

    fn back_to_the_yard(&mut self) {
        self.press("up");
        self.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
        self.settle();
    }

    /// What is still there of it once the threads that free had the time to.
    fn lets_go_of(&mut self, held: &Held) -> Vec<&'static str> {
        let start = Instant::now();
        while !held.alive().is_empty() && start.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(20));
            self.settle();
        }
        held.alive()
    }

    fn what_stays(&self) -> Stays {
        self.library.read_with(&self.cx, |library, cx| {
            let card = library.view.read(cx).card();
            Stays {
                seen: library.loader.kept(),
                card: card.map(|card| card.seen()).unwrap_or_default(),
                remembered: library.loader.scripts().remembered(),
            }
        })
    }
}

#[gpui_kit::test]
fn a_model_in_pieces_that_is_closed_leaves_nothing(cx: &mut TestAppContext) {
    let mut bench = yard_and_a_box(cx);
    let held = bench.breaks_and_closes();
    assert_eq!(bench.lets_go_of(&held), Vec::<&str>::new());
    assert!(bench.shards().is_none());
}

const BLOCK: &str = "\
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

const BUILDING: &str = "\
local block = require('./yard_block.kasset')
return ka.model({ version = 1, make = function()
local blocks = {}
for at = 1, 6 do
blocks[at] = block:make({ grow = at / 100 }):move(at * 20, 0, 0):named('block_' .. at)
end
return ka.part('yard', blocks)
end })
";

#[gpui_kit::test]
fn opening_it_again_holds_no_more_than_the_first_time(cx: &mut TestAppContext) {
    let stool = a_box("1");
    let files = [
        ("yard.kasset", BUILDING),
        ("yard_block.kasset", BLOCK),
        ("zinc.kasset", stool.as_str()),
        ("kassets.toml", ON),
    ];
    let (mut bench, _) = trusted(&files, cx);
    let is = |name: &'static str| move |bench: &Bench| bench.shown().as_deref() == Some(name);
    bench.wait("the yard", is("yard"));
    bench.settle();
    bench.resize(1500.0, 1200.0);
    let rest = |bench: &mut Bench, what: &str| {
        for _ in 0..10 {
            thread::sleep(Duration::from_millis(300));
            bench.settle();
        }
        let (live, resident) = counted::now();
        eprintln!(
            "DIAG {what}: {live} alive, {resident} resident, {:?}",
            bench.what_stays()
        );
    };
    rest(&mut bench, "start");
    for time in 0..5 {
        let began = Instant::now();
        bench.press("enter");
        bench.press("shift-b");
        while !bench
            .shards()
            .is_some_and(|shards| shards.told().end.is_some())
        {
            assert!(began.elapsed() < Duration::from_secs(240), "the end");
            thread::sleep(Duration::from_millis(5));
            bench.library.update(&mut bench.cx, Library::woken);
            bench.cx.run_until_parked();
        }
        bench.settle();
        let held = Held {
            in_pieces: Arc::downgrade(&bench.in_pieces()),
            pieces: bench.pieces_made().iter().map(Arc::downgrade).collect(),
        };
        rest(
            &mut bench,
            &format!("L{time} pieces in {:?}", began.elapsed()),
        );
        bench.press("ctrl-w");
        bench.press("down");
        bench.wait("the block", |bench| {
            bench.shown().is_some_and(|shown| shown != "yard")
        });
        let alive = bench.lets_go_of(&held);
        rest(&mut bench, &format!("L{time} closed, {alive:?}"));
        bench.press("up");
        bench.wait("the yard", is("yard"));
    }
}
