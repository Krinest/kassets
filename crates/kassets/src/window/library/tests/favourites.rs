//! The favourites: the star of the line, its key, their entry in the column, and what is kept of
//! them.

use super::again::{came, left};
use super::column::model;
use super::line::kept as rules;
use super::*;

const FILES: [&str; 3] = ["beds/a.glb", "chairs/b.glb", "chairs/c.glb"];

impl Bench {
    /// How many the column says. None without an entry for them.
    pub(super) fn favourites(&mut self) -> Option<usize> {
        let count = self.read(|library| library.rows.counts().favourites);
        self.sees("column-favourites").then_some(count)
    }

    /// What the disk says.
    pub(super) fn stars(&self, folder: &Path) -> Vec<String> {
        let kept = super::back::kept(&self.home, folder).unwrap_or_default();
        let paths = kept.favourites.iter();
        paths.map(|path| path.display().to_string()).collect()
    }

    /// The window is closed, then opened again on the folder.
    fn again(self, folder: &Path, cx: &mut TestAppContext) -> Self {
        let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
        let mut bench = bench_at(self.close(), loader, None, cx);
        bench.open(folder);
        bench
    }
}

#[gpui_kit::test]
fn a_favourite_is_found_again_at_the_next_start(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &FILES);
    bench.open(&folder);
    assert_eq!(bench.favourites(), None);
    bench.press("end");
    // It is written at once: a crash does not lose it.
    bench.tap("f");
    assert_eq!(bench.stars(&folder), ["chairs/c.glb"]);
    bench.settle();
    assert_eq!(bench.favourites(), Some(1));

    let mut bench = bench.again(&folder, cx);
    assert_eq!(bench.favourites(), Some(1));
    bench.click("column-favourites");
    assert_eq!(
        (bench.names(), bench.count()),
        (vec!["c".into()], "1".into())
    );
    // What is kept of the folder leaves them as they are.
    let mut bench = bench.again(&folder, cx);
    assert_eq!(bench.favourites(), Some(1));

    // It is taken back by the same gesture, in the tab of the model too.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    bench.click("favourite");
    assert!(bench.stars(&folder).is_empty());
    let mut bench = bench.again(&folder, cx);
    bench.press("ctrl-tab");
    assert_eq!(bench.favourites(), None);
}

#[gpui_kit::test]
fn favourites_write_nothing_in_the_folder(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &FILES);
    let before = content(&folder);
    bench.open(&folder);
    bench.press("ctrl-a");
    bench.click("favourite");
    assert_eq!(bench.stars(&folder), FILES);
    let home = bench.close();
    assert_eq!(content(&folder), before);
    drop(home);
}

#[gpui_kit::test]
fn a_favourite_that_is_gone_is_not_shown_and_not_forgotten(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &FILES);
    let file = folder.join(FILES[2]);
    bench.open(&folder);
    bench.press("end");
    bench.press("f");
    bench.press("home");
    bench.click("column-favourites");
    assert_eq!(bench.names(), ["c"]);

    // It leaves while the window is open: there is none any more, until it is back.
    bench.changed(&left(&file));
    bench.wait_for_the_absent();
    assert_eq!((bench.favourites(), bench.names().len()), (None, 2));
    bench.changed(&came(&file));
    bench.settle();
    assert_eq!((bench.favourites(), bench.names().len()), (Some(1), 3));

    // It is not there at the next start, and another one is chosen meanwhile.
    fs::remove_file(&file).unwrap();
    let mut bench = bench.again(&folder, cx);
    assert_eq!(bench.favourites(), None);
    bench.press("home");
    bench.press("f");
    assert_eq!(bench.favourites(), Some(1));
    assert_eq!(bench.stars(&folder), [FILES[0], FILES[2]]);
    fs::write(&file, "not a model").unwrap();
    bench.changed(&came(&file));
    bench.settle();
    assert_eq!(bench.favourites(), Some(2));
}

#[gpui_kit::test]
fn favourites_are_changed_by_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.cx.update(|window, _| window.activate_window());
    let folder = bench.folder("opened", &FILES);
    bench.open(&folder);
    bench.press("f");
    assert_eq!(bench.stars(&folder), [FILES[0]]);
    // In the field, it is a letter.
    bench.press("ctrl-f");
    bench.write("f");
    assert_eq!(bench.typed(), "f");
    assert_eq!(bench.stars(&folder), [FILES[0]]);
    bench.press("escape");
    bench.press("escape");
    assert!(bench.is_in_list());

    // The column goes from `All` to them, then to the categories.
    let library = bench.library.clone();
    bench.cx.update(|window, cx| {
        let focus = library.read(cx).column.focus.clone();
        window.focus(&focus, cx);
    });
    bench.press("down");
    assert_eq!(bench.names(), ["a"]);
    // The last one is taken out: every model is there, and it is still the chosen one.
    bench.press("f");
    assert_eq!((bench.favourites(), bench.names().len()), (None, 3));
    assert_eq!(bench.chosen(), Some(folder.join(FILES[0])));
    bench.press("f");
    assert_eq!(bench.favourites(), Some(1));
}

#[gpui_kit::test]
fn several_models_are_favourites_at_once(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &FILES);
    bench.open(&folder);
    bench.press("f");
    // One of them is one already: all are, then none.
    bench.press("ctrl-a");
    bench.click("favourite");
    assert_eq!(bench.stars(&folder), FILES);
    bench.click("favourite");
    assert!(bench.stars(&folder).is_empty());
    bench.click("favourite");

    // By category, as every model is.
    bench.click("column-favourites");
    assert_eq!(bench.names(), ["a", "b", "c"]);
    let groups = bench.read(|library| library.rows.groups().to_vec());
    assert_eq!(groups, [(0, 1), (1, 2)]);

    // Those that leave the list by it stay chosen, for the same gesture to bring them back.
    bench.click_with(&folder.join(FILES[0]), Modifiers::none());
    bench.click_with(&folder.join(FILES[1]), Modifiers::shift());
    bench.click("favourite");
    assert_eq!(bench.names(), ["c"]);
    assert_eq!(bench.label("line-name"), "2 models");
    assert_eq!(bench.stars(&folder), [FILES[2]]);
    // Nothing else is changed of them there.
    assert!(bench.read(|library| library.changeable().is_empty()));
    bench.click("favourite");
    assert_eq!(bench.names(), ["a", "b", "c"]);

    // Only those that are found are counted, and are in the list.
    bench.press("ctrl-f");
    bench.write("beds");
    assert_eq!(
        (bench.favourites(), bench.names()),
        (Some(1), vec!["a".into()])
    );
}

#[gpui_kit::test]
fn models_dropped_on_the_favourites_are_some(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &FILES);
    bench.open(&folder);
    bench.press("f");
    bench.lift(&model(&folder.join(FILES[2])));
    bench.drop_on("column-favourites");
    assert_eq!(bench.stars(&folder), [FILES[0], FILES[2]]);
    // They are there already: they stay.
    bench.lift(&model(&folder.join(FILES[2])));
    bench.drop_on("column-favourites");
    assert_eq!(bench.favourites(), Some(2));
    assert_eq!(rules(&folder), None);
}
