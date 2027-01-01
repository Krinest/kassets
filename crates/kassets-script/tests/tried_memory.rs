//! What a run that makes an occurrence again leaves behind: nothing, whatever way it ends. It keeps
//! functions of Luau for that, which would keep their machine. Alone in its file: it counts the bytes of
//! the whole process.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use common::Project;
use kassets_script::{Asked, Files, Instead, ScriptErrorKind, Stop, model};

/// The bytes that are allocated now, and the most there were.
static LIVE: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn more(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    MOST.fetch_max(live, Ordering::Relaxed);
}

// SAFETY: every call is handed to the system allocator, which is what a global allocator must do;
// the counts only follow its answers.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller gives the layout rules of `alloc`.
        let at = unsafe { System.alloc(layout) };
        if !at.is_null() {
            more(layout.size());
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
            more(size);
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A machine is that large at least, by what the function of the lamp holds.
const HELD: usize = 16 << 20;

const LAMP: &str = "\
local held = table.create(1048576, 1)
return ka.model({
	version = 1,
	settings = { ka.whole('way', 0, { min = 0, max = 3 }) },
	make = function(s)
		if s.way == 1 then error('it breaks') end
		if s.way == 2 then while true do end end
		if s.way == 3 then
			local all = {}
			while true do table.insert(all, table.create(1048576, 1)) end
		end
		return ka.part('lamp', { ka.box(0.1, #held / 1048576, 0.1) })
	end,
})
";

const YARD: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', { lamp:make():named('lamp_1'), lamp:make():move(2, 0, 0):named('lamp_2') })
end })
";

#[test]
fn the_machine_of_a_run_that_tries_something_is_freed() {
    // So does a yard whose lamp has settings that a hand kept.
    let kept = YARD.replace(
        "version = 1,",
        "version = 1, placed = './kept.placed.toml',",
    );
    let places = "[[placed]]\nkey = 'yard/lamp_2'\nsettings = { way = 0 }\n";
    let mut project = Project::new(&[
        ("yard.kasset", YARD),
        ("lamp.kasset", LAMP),
        ("kept.kasset", &kept),
        ("kept.placed.toml", places),
    ]);
    project.limits.memory = 96 << 20;
    let script = project.script("yard.kasset").unwrap();
    let run = |way: &str, time: Duration, stop: &Stop| {
        let mut instead = Instead::default();
        instead.typed.insert("way".to_owned(), way.to_owned());
        let asked = Asked {
            placed: [("yard/lamp_2".to_owned(), instead)].into(),
            ..Asked::default()
        };
        let mut limits = project.limits.clone();
        limits.time = time;
        let made = model(&script, &asked, &limits, stop, &mut Files::default());
        made.map(|_| ()).map_err(|error| error.kind)
    };
    let (long, short) = (Duration::from_secs(30), Duration::from_millis(500));
    let stopped = || {
        let stop = Stop::default();
        let asks = stop.clone();
        let thread = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            asks.stop();
        });
        let made = run("2", long, &stop);
        thread.join().unwrap();
        made
    };
    let kept = project.script("kept.kasset").unwrap();
    let run_kept = || {
        let mut limits = project.limits.clone();
        limits.time = long;
        let (asked, stop) = (Asked::default(), Stop::default());
        let made = model(&kept, &asked, &limits, &stop, &mut Files::default());
        made.map(|_| ()).map_err(|error| error.kind)
    };
    // What a first run leaves for all the others is not counted.
    run("0", long, &Stop::default()).unwrap();
    for _ in 0..2 {
        let ways: [(&dyn Fn() -> Result<(), ScriptErrorKind>, _); 7] = [
            (&run_kept, Ok(())),
            (&|| run("0", long, &Stop::default()), Ok(())),
            (
                &|| run("9", long, &Stop::default()),
                Err(ScriptErrorKind::Refused),
            ),
            (
                &|| run("1", long, &Stop::default()),
                Err(ScriptErrorKind::Failed),
            ),
            (
                &|| run("2", short, &Stop::default()),
                Err(ScriptErrorKind::TooLong),
            ),
            (
                &|| run("3", long, &Stop::default()),
                Err(ScriptErrorKind::TooMuchMemory),
            ),
            (&stopped, Err(ScriptErrorKind::Stopped)),
        ];
        for (run, ends) in ways {
            let before = LIVE.load(Ordering::Relaxed);
            MOST.store(before, Ordering::Relaxed);
            assert_eq!(run(), ends);
            let most = MOST.load(Ordering::Relaxed).saturating_sub(before);
            assert!(
                most > HELD,
                "{ends:?}: {most} bytes: the machine is not counted"
            );
            let left = LIVE.load(Ordering::Relaxed).saturating_sub(before);
            assert!(left < HELD / 4, "{ends:?}: {left} bytes are left");
        }
    }
}
