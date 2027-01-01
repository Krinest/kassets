//! Kassets updated under the window: it says so, and opens again on the same folder. The program is
//! one the test replaces: the real one is never replaced, nor started.

use super::scripts::{a_box, trusted};
use super::typing::{kept_texts, typing, wide};
use super::*;
use crate::window::program::{Identity, Program};
use crate::window::said::BEHIND;

/// What this window says of its version.
const LINE: &str = "kassets 1.1.0 (stable, aaaaaaaaaaaa)";

const STARTED: Identity = Identity {
    device: 1,
    inode: 1,
};

/// The file of a program that the test replaces, what the one there says, and what is opened.
pub(super) struct Swapped {
    state: PathBuf,
    inside: Mutex<Inside>,
}

#[derive(Default)]
struct Inside {
    there: Option<Identity>,
    says: Option<String>,
    /// How many times its version was asked.
    asked: usize,
    opened: Option<Opened>,
}

/// What was opened again, and what the disk held as it was.
#[derive(Debug)]
pub(super) struct Opened {
    pub(super) folder: Option<PathBuf>,
    pub(super) tabs: Vec<PathBuf>,
    texts: usize,
}

impl Swapped {
    /// Another file in its place, which says this of its version.
    fn replace(&self, says: Option<&str>) {
        let mut inside = self.inside.lock().unwrap();
        let inode = inside.there.map_or(2, |there| there.inode + 1);
        inside.there = Some(Identity { device: 1, inode });
        inside.says = says.map(str::to_owned);
    }

    fn remove(&self) {
        self.inside.lock().unwrap().there = None;
    }

    fn asked(&self) -> usize {
        self.inside.lock().unwrap().asked
    }

    pub(super) fn opened(&self) -> Option<Opened> {
        self.inside.lock().unwrap().opened.take()
    }
}

impl Program for Swapped {
    fn there(&self) -> Option<Identity> {
        self.inside.lock().unwrap().there
    }

    fn version(&self) -> Option<String> {
        let mut inside = self.inside.lock().unwrap();
        inside.asked += 1;
        inside.says.clone()
    }

    fn open_again(&self, folder: Option<PathBuf>) {
        let kept = folder.as_ref().and_then(|folder| {
            let root = fs::canonicalize(folder).ok()?;
            state::folder(&self.state, &root).unwrap()
        });
        let tabs = kept.into_iter().flat_map(|kept| kept.tabs);
        let opened = Opened {
            folder,
            tabs: tabs.map(|tab| tab.path).collect(),
            texts: kept_texts(&self.state).len(),
        };
        self.inside.lock().unwrap().opened = Some(opened);
    }
}

impl Bench {
    /// The window follows a program that the test replaces.
    pub(super) fn follows(&mut self) -> Arc<Swapped> {
        let program = Arc::new(Swapped {
            state: state_in(&self.home),
            inside: Mutex::new(Inside {
                there: Some(STARTED),
                ..Inside::default()
            }),
        });
        let follows = program.clone();
        self.library.update(&mut self.cx, |library, _| {
            library.follow_program(follows, STARTED, LINE.to_owned());
        });
        program
    }

    /// The window is left for another one, then is in front again.
    fn returns(&mut self) {
        self.cx.deactivate_window();
        self.settle();
        self.cx.update(|window, _| window.activate_window());
        self.settle();
    }

    /// Whether the view knows that the window is of the program before.
    fn is_behind(&self) -> bool {
        let view = |library: &Library, cx: &App| library.view.read(cx).is_behind;
        self.library.read_with(&self.cx, view)
    }

    /// What is said of the update.
    fn updated(&self) -> Vec<String> {
        let said = self.toasts().into_iter();
        said.filter(|toast| toast.starts_with("Kassets")).collect()
    }

    /// The button of the last toast that has one.
    fn last_button(&mut self) -> String {
        let mut all = (1..64).rev().map(|number| format!("toast-{number}-action"));
        all.find(|id| self.sees(id)).expect("a toast with a button")
    }

    /// The same, pressed, as the window may close: no time of the window goes by once it has.
    fn press_last_button(&mut self) {
        let id = SharedString::from(self.last_button());
        self.cx.update(|window, cx| window.click(id, cx));
        self.cx.run_until_parked();
    }

    /// The home, once what the window left as it closed is written.
    fn home_left(self) -> TempDir {
        let Self { keeper, home, .. } = self;
        keeper.end();
        home
    }
}

#[gpui_kit::test]
fn a_window_that_was_updated_says_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let program = bench.follows();
    let folder = bench.folder("opened", &["lamp.glb"]);
    bench.open(&folder);
    bench.returns();
    assert!(bench.updated().is_empty());
    assert_eq!(program.asked(), 0);

    // Gone, and nothing in its place: there is nothing to open.
    program.remove();
    bench.returns();
    assert!(bench.updated().is_empty());

    program.replace(Some("kassets 1.2.0 (stable, 0123456789ab)"));
    bench.returns();
    assert_eq!(
        bench.updated(),
        ["Kassets was updated to 1.2.0 | Open it again to use it."]
    );
    assert_eq!(program.asked(), 1);
    // It goes on working: nothing is closed, and the same file is not asked again.
    bench.returns();
    assert_eq!(program.asked(), 1);
    assert_eq!(bench.updated().len(), 1);
    assert!(bench.sees("models") && program.opened().is_none());

    // One that does not answer in time is said too, without a version.
    program.replace(None);
    bench.returns();
    assert_eq!(
        bench.updated(),
        ["Kassets was updated | Open it again to use it."]
    );
}

#[gpui_kit::test]
fn the_error_of_a_script_says_that_the_window_is_behind(cx: &mut TestAppContext) {
    let model = a_box("1");
    let wrong = "local high = = 2\nreturn ka.model({})";
    let (mut bench, folder) = trusted(&[("a.kasset", &model), ("b.kasset", wrong)], cx);
    let program = bench.follows();
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let file = folder.join("a.kasset");
    bench.save(&file, wrong);
    bench.wait("the error", |bench| bench.wrong().is_some());
    bench.settle();
    assert!(bench.sees("wrong") && !bench.sees("wrong-behind"));

    // The script that fails is where it is looked at: no return to the window is needed.
    program.replace(Some("kassets 1.2.0 (stable, 0123456789ab)"));
    bench.save(&file, "local high = = 3\nreturn ka.model({})");
    bench.wait("the update", Bench::is_behind);
    bench.settle();
    assert_eq!(bench.label("wrong-behind"), BEHIND);
    assert_eq!(bench.updated().len(), 1);

    // Under the page of one that never gave a model too.
    bench.press("down");
    bench.wait("the page", |bench| bench.told().is_some());
    bench.settle();
    let why = bench.label("not-shown-line-1");
    assert!(why.ends_with(&format!("\n{BEHIND}")), "{why}");
}

#[gpui_kit::test]
fn it_opens_again_on_the_same_tabs(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let program = bench.follows();
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    bench.open(&folder);
    bench.press("enter");
    bench.rest();
    let state = state_in(&bench.home).parent().unwrap().join("folders");
    let allow = |mode| fs::set_permissions(&state, fs::Permissions::from_mode(mode)).unwrap();

    // What cannot be written closes nothing, and is said.
    allow(0o555);
    bench.press("ctrl-tab");
    bench.press("down");
    bench.press("enter");
    let tabs = bench.tabs();
    assert_eq!(tabs.0, ["a", "b"]);
    program.replace(Some("kassets 1.2.0 (stable, 0123456789ab)"));
    bench.returns();
    bench.press_last_button();
    bench.settle();
    assert!(program.opened().is_none());
    let said = bench.updated();
    assert!(
        said.iter()
            .any(|said| said.starts_with("Kassets is not opened again | ")),
        "{said:?}"
    );
    assert_eq!(bench.tabs(), tabs);

    // The disk takes it: the window closes, and the new program finds it all written.
    allow(0o755);
    bench.press_last_button();
    let opened = program.opened().expect("it is opened again");
    let root = fs::canonicalize(&folder).unwrap();
    assert_eq!(opened.folder.as_deref(), Some(root.as_path()));
    assert_eq!(opened.tabs, [PathBuf::from("a.glb"), "b.glb".into()]);

    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut again = bench_at(bench.home_left(), loader, None, cx);
    again.open(&root);
    assert_eq!(again.tabs(), tabs);
}

#[gpui_kit::test]
fn what_is_not_saved_comes_back_with_it(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1"), cx);
    let program = bench.follows();
    // The hand does not rest.
    bench.types_at(1, "4");
    program.replace(Some("kassets 1.2.0 (stable, 0123456789ab)"));
    bench.returns();
    bench.press_last_button();
    let opened = program.opened().expect("it is opened again");
    assert_eq!(opened.texts, 1);

    let folder = file.parent().unwrap();
    let mut again = Bench::starts_scripts(bench.home_left(), folder, cx);
    again.wait("the model", |bench| bench.shown().is_some());
    again.wait_for_width_of_typed(4.0);
    assert_eq!(fs::read_to_string(&file).unwrap(), wide("1"));
}

#[gpui_kit::test]
fn the_same_program_says_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let program = bench.follows();
    let folder = bench.folder("opened", &["lamp.glb"]);
    bench.open(&folder);

    // Built or installed again: another file, the very same version.
    program.replace(Some(LINE));
    bench.returns();
    assert!(bench.updated().is_empty());
    assert!(!bench.is_behind());
    bench.returns();
    assert_eq!(program.asked(), 1);

    // The same number of another commit is another program.
    program.replace(Some("kassets 1.1.0 (stable, bbbbbbbbbbbb)"));
    bench.returns();
    assert_eq!(
        bench.updated(),
        ["Kassets was updated to 1.1.0 | Open it again to use it."]
    );
}
