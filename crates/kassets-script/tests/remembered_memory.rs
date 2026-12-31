//! What the shapes and the meshes that the runs leave for the next ones hold: never more than they may.
//! Alone in its file: it counts the bytes of the whole process.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::Project;
use kassets_script::{Asked, Files, Given, Remembered, Stop, model_after};

/// The bytes that are allocated now.
static LIVE: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every call is handed to the system allocator, which is what a global allocator must do;
// the counts only follow its answers.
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

/// Sharp boxes, whose points are drawn three times, a round one, a skin that is given all its points, and one that
/// has an edge at each of them: each is then drawn six times.
const CRATE: &str = "return ka.model({ version = 1,
    settings = { ka.length('width', 1, { min = 1, max = 100 }) },
    make = function(s)
        local all = { ka.box(s.width, 1, 1, { round = 0.1 }) }
        for at = 1, 50 do table.insert(all, ka.box(s.width, at, 1):move(0, at, 0)) end
        local rings = {}
        for at = 1, 20 do table.insert(rings, ka.ring(s.width, 1, at)) end
        table.insert(all, ka.skin(rings))
        local rough = {}
        for at = 1, 30 do
            local ring = {}
            for turn = 1, 24 do
                local far = s.width * (if (at + turn) % 2 == 0 then 1 else 0.6)
                local angle = turn * math.pi / 12
                table.insert(ring, { far * math.cos(angle), at * 0.1, -far * math.sin(angle) })
            end
            table.insert(rough, ring)
        end
        table.insert(all, ka.skin(rough))
        return ka.part('crate', all)
    end })";

#[test]
fn the_memory_of_shapes_is_bounded() {
    // Four fifths of it are for the shapes.
    const MOST: u64 = 10 << 20;
    let project = Project::new(&[("crate.kasset", CRATE)]);
    let script = project.script("crate.kasset").unwrap();
    let run = |width: f64, remembered: &Remembered| {
        let asked = Asked {
            settings: [("width".to_owned(), Given::Number(width))].into(),
            ..Asked::default()
        };
        let (limits, stop) = (&project.limits, Stop::default());
        let mut files = Files::default();
        model_after(&script, &asked, limits, &stop, &mut files, remembered).unwrap();
    };
    // What a first run leaves for all the others is not counted.
    run(1.0, &Remembered::default());

    let before = LIVE.load(Ordering::Relaxed);
    let remembered = Remembered::within(MOST);
    let mut most = 0;
    for at in 0..60 {
        let width = 2.0 + f64::from(at);
        run(width, &remembered);
        let weight = remembered.weight();
        assert!(weight <= MOST, "{weight} bytes are counted");
        most = most.max(weight);
        // Those of the last run are there, whatever left for them.
        let made = (remembered.made(), remembered.laid());
        run(width, &remembered);
        let after = (remembered.made(), remembered.laid());
        assert_eq!(after, made, "at {width}");
    }
    let held = LIVE.load(Ordering::Relaxed).saturating_sub(before) as u64;
    println!("{held} bytes are held, and {most} were counted at most");
    assert!(most > MOST / 2, "it is never full: {most} bytes");
    assert!(held <= MOST, "{held} bytes are held");
}
