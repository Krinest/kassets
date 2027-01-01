//! What a window keeps of a plan for the next one. The scripts run here, in a project of their own.

use std::fs::{self, File};
use std::thread;
use std::time::Duration;

use kassets_core::engine::plan::{self, Wanted};
use tempfile::TempDir;

use super::*;

/// A model that draws one box, `wide` metres wide.
fn boxed(name: &str, wide: u32) -> String {
    format!(
        "local paint = ka.material('{name}', {{ tint = '#30383f' }})\n\
         return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('{name}', {{ ka.box({wide}, 1, 1):paint(paint) }})\n\
         end }})\n"
    )
}

/// A yard that places the lamp, always made; a kiosk that nothing places.
fn project() -> (TempDir, Folder) {
    let project = TempDir::new().unwrap();
    let put = |name: &str, text: &str| fs::write(project.path().join(name), text).unwrap();
    put(
        "kassets.toml",
        "[engine.models]\n\"yard.kasset\" = \"always\"\n",
    );
    put("lamp.kasset", &boxed("lamp", 1));
    put("kiosk.kasset", &boxed("kiosk", 2));
    put(
        "yard.kasset",
        "local lamp = require(\"./lamp.kasset\")\n\
         return ka.model({ version = 1, make = function()\n\
         \treturn ka.part('yard', { lamp:make({}):named('lamp') })\n\
         end })\n",
    );
    settled();
    let folder = Folder::open(project.path()).unwrap();
    (project, folder)
}

/// A file that changed just before it was read is not kept: it may have changed after.
fn settled() {
    thread::sleep(Duration::from_millis(50));
}

fn kept(folder: &Folder, memory: &Mutex<Memory>) -> Made {
    let how = How {
        for_this_run: true,
        memory: Some(memory),
        stop: Stop::default(),
    };
    Made::of(folder, &how).unwrap()
}

fn from_nothing(folder: &Folder) -> Made {
    let how = How {
        for_this_run: true,
        ..How::default()
    };
    Made::of(folder, &how).unwrap()
}

fn ran(memory: &Mutex<Memory>) -> usize {
    memory.lock().unwrap().ran()
}

#[test]
fn a_word_that_changes_makes_only_what_it_adds() {
    let (_project, folder) = project();
    let memory = Mutex::new(Memory::default());
    kept(&folder, &memory);
    assert_eq!(ran(&memory), 1);
    plan::want(&folder, "kiosk.kasset", None, Wanted::Always).unwrap();
    let made = kept(&folder, &memory);
    assert_eq!(ran(&memory), 1, "only the kiosk runs");
    let ids: Vec<&str> = made.build.outputs.iter().map(|it| it.id.as_str()).collect();
    assert_eq!(ids, ["kiosk", "lamp", "yard"]);
    assert_eq!(made.plan, from_nothing(&folder).plan);
    assert_eq!(made.build.outputs, from_nothing(&folder).build.outputs);
}

#[test]
fn a_plan_made_again_is_the_same_as_the_first() {
    let (_project, folder) = project();
    let memory = Mutex::new(Memory::default());
    let first = kept(&folder, &memory);
    let again = kept(&folder, &memory);
    assert_eq!(ran(&memory), 0);
    assert_eq!(again.plan, first.plan);
    assert!(!again.write().unwrap().written.is_empty());
    // What a build made from nothing would write is there already, to the byte.
    let written = from_nothing(&folder).write().unwrap();
    assert_eq!(written.written, Vec::<String>::new());
    assert_eq!(written.removed, Vec::<String>::new());
}

#[test]
fn a_file_that_a_script_reads_makes_it_again() {
    let (project, folder) = project();
    let memory = Mutex::new(Memory::default());
    let before = kept(&folder, &memory).build.outputs;
    // Of the same size, and with the same date: what it holds tells it.
    let lamp = project.path().join("lamp.kasset");
    let date = fs::metadata(&lamp).unwrap().modified().unwrap();
    fs::write(&lamp, boxed("lamp", 3)).unwrap();
    File::options()
        .write(true)
        .open(&lamp)
        .unwrap()
        .set_modified(date)
        .unwrap();
    settled();
    let after = kept(&folder, &memory).build.outputs;
    assert_eq!(ran(&memory), 1);
    assert_ne!(after, before);
    assert_eq!(after, from_nothing(&folder).build.outputs);
}

/// The same yard and a wall that a matter breaks, in a project that says this of the modules.
fn broken_project(modules: &str) -> (TempDir, Folder) {
    let (project, folder) = project();
    let put = |name: &str, text: &str| fs::write(project.path().join(name), text).unwrap();
    put("kassets.toml", &with_the_wall(modules));
    put("concrete.luau", CONCRETE);
    put(
        "wall.kasset",
        "local concrete = require(\"./concrete.luau\")\n\
         return ka.model({ version = 1, make = function()\n\
         \treturn ka.part('wall', { ka.box(1, 1, 0.2) }, { matter = concrete })\n\
         end })\n",
    );
    settled();
    (project, folder)
}

const CONCRETE: &str = "return ka.matter('concrete', { pieces = 0.4 })\n";

fn with_the_wall(modules: &str) -> String {
    format!(
        "[modules]\n{modules}\n\n[engine.models]\n\"yard.kasset\" = \"always\"\n\"wall.kasset\" = \"always\"\n"
    )
}

/// The file of the pieces of the wall, and what tells its output from what it was.
fn wall_of(made: &Made) -> (Option<String>, String) {
    let mut outputs = made.build.outputs.iter();
    let wall = outputs.find(|it| it.id == "wall").unwrap();
    (wall.pieces.clone(), wall.content.clone())
}

/// Asserts that what is kept is what a build made from nothing gives, to the byte.
fn is_as_from_nothing(made: &Made, folder: &Folder) {
    let other = from_nothing(folder);
    assert_eq!(made.plan, other.plan);
    made.write().unwrap();
    assert_eq!(other.write().unwrap(), Written::default());
}

#[test]
fn a_module_that_is_turned_on_or_off_keeps_nothing_of_before() {
    let (project, folder) = broken_project("destruction = true");
    let memory = Mutex::new(Memory::default());
    let on = kept(&folder, &memory);
    assert_eq!(wall_of(&on).0.as_deref(), Some("pieces/wall.pieces"));
    // Nothing changed: the pieces are not made again.
    assert_eq!(wall_of(&kept(&folder, &memory)), wall_of(&on));
    assert_eq!(ran(&memory), 0);

    let says = |modules: &str| {
        fs::write(project.path().join("kassets.toml"), with_the_wall(modules)).unwrap();
    };
    says("destruction = false");
    let off = kept(&folder, &memory);
    assert_eq!(ran(&memory), 2);
    assert_eq!(wall_of(&off).0, None);
    assert_ne!(wall_of(&off).1, wall_of(&on).1);
    is_as_from_nothing(&off, &folder);

    says("destruction = true");
    let again = kept(&folder, &memory);
    assert_eq!(wall_of(&again), wall_of(&on));
    is_as_from_nothing(&again, &folder);

    // With no line, what was kept does not hide that nobody chose.
    says("");
    let how = How {
        for_this_run: true,
        memory: Some(&memory),
        stop: Stop::default(),
    };
    assert!(Made::of(&folder, &how).is_err());
}

#[test]
fn a_matter_that_changes_makes_its_pieces_again() {
    let (project, folder) = broken_project("destruction = true");
    let memory = Mutex::new(Memory::default());
    let before = wall_of(&kept(&folder, &memory));
    // Neither the script of the wall nor its shape changes.
    let concrete = project.path().join("concrete.luau");
    fs::write(&concrete, CONCRETE.replace("0.4", "0.3")).unwrap();
    settled();
    let after = kept(&folder, &memory);
    assert_eq!(ran(&memory), 1);
    assert_ne!(wall_of(&after).1, before.1);
    is_as_from_nothing(&after, &folder);
}

#[test]
fn a_project_that_says_something_else_keeps_no_pieces() {
    let (project, folder) = broken_project("destruction = true");
    let memory = Mutex::new(Memory::default());
    let before = wall_of(&kept(&folder, &memory));
    let says = with_the_wall("destruction = true") + "\n[render]\ntextures = \"sharp\"\n";
    fs::write(project.path().join("kassets.toml"), says).unwrap();
    let after = kept(&folder, &memory);
    assert_eq!(ran(&memory), 2);
    assert_eq!(wall_of(&after), before);
    is_as_from_nothing(&after, &folder);
}

#[test]
fn the_file_of_a_variant_makes_it_again() {
    let (project, folder) = project();
    let red = |tint: &str| {
        format!(
            "version = 1\nname = \"Red\"\nmodel = \"kiosk.kasset\"\nengine = \"always\"\n\n\
             [[change]]\non = \"model\"\ntint = \"{tint}\"\n"
        )
    };
    let variants = project.path().join("kassets/variants");
    fs::create_dir_all(&variants).unwrap();
    fs::write(variants.join("red.toml"), red("#aa3322")).unwrap();
    settled();
    let memory = Mutex::new(Memory::default());
    kept(&folder, &memory).write().unwrap();
    assert_eq!(ran(&memory), 2, "the yard, and the kiosk in red");
    fs::write(variants.join("red.toml"), red("#cc3322")).unwrap();
    settled();
    let again = kept(&folder, &memory);
    assert_eq!(ran(&memory), 1, "the yard is kept");
    assert!(
        !again.write().unwrap().written.is_empty(),
        "the tint is not the same"
    );
    // What a build made from nothing would write is there already.
    let written = from_nothing(&folder).write().unwrap().written;
    assert_eq!(written, Vec::<String>::new());
}

#[test]
fn a_plan_that_is_stopped_keeps_nothing() {
    let (_project, folder) = project();
    let memory = Mutex::new(Memory::default());
    let stop = Stop::default();
    stop.stop();
    assert!(plan_kept(&folder, &memory, stop).is_err());
    kept(&folder, &memory);
    assert_eq!(ran(&memory), 1);
}

#[test]
fn a_window_breaks_the_parts_of_a_build_on_its_threads_alone() {
    let (_project, folder) = project();
    let opened = project::open(&folder).unwrap();
    let place = Place::of(&opened).unwrap();
    let window = Making::new(&opened, &place, true, threads(true)).unwrap();
    assert!(window.breaking <= 2, "{}", window.breaking);
    let command = Making::new(&opened, &place, false, 1).unwrap();
    assert_eq!(command.breaking, cores());
}
