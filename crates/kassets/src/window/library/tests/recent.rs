//! The window started without a folder.

use kassets_core::state::FolderState;

use super::super::recent::row_id;
use super::*;

/// A window whose user opened these folders, the last one at the end.
fn started(names: &[&str], cx: &mut TestAppContext) -> (Bench, Vec<PathBuf>) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let state = state_in(&home);
    let folders = names.iter().map(|name| {
        let folder = home.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        let folder = fs::canonicalize(folder).unwrap();
        state::keep_folder(&state, &folder, &FolderState::default()).unwrap();
        state::keep_last_folder(&state, &folder).unwrap();
        folder
    });
    let folders = folders.collect();
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut bench = bench_at(home, loader, None, cx);
    bench.cx.update(|window, _| window.activate_window());
    bench.calm(true);
    (bench, folders)
}

impl Bench {
    fn list_recent(&mut self) {
        self.library.update(&mut self.cx, Library::list_recent);
        self.settle();
    }

    fn opened(&self) -> Option<PathBuf> {
        self.read(|library| match &library.page {
            Page::Open(open) => Some(open.path.clone()),
            _ => None,
        })
    }
}

#[gpui_kit::test]
fn without_a_folder_the_recent_ones_are_listed(cx: &mut TestAppContext) {
    let (mut bench, folders) = started(&["one/chairs", "two/chairs", "lamps"], cx);
    bench.list_recent();
    assert!(!bench.sees("no-folder"));
    for folder in &folders {
        assert!(bench.sees(&row_id(folder)), "{}", folder.display());
    }
    // Any other one still opens, and nothing is read before that.
    assert!(bench.sees("open-first"));
    assert_eq!(bench.opened(), None);
}

#[gpui_kit::test]
fn without_a_recent_folder_none_is_opened(cx: &mut TestAppContext) {
    let (mut bench, _) = started(&[], cx);
    bench.list_recent();
    assert!(bench.sees("no-folder") && bench.sees("open-first"));
}

#[gpui_kit::test]
fn the_last_folder_is_the_first_of_the_list(cx: &mut TestAppContext) {
    let (mut bench, folders) = started(&["chairs", "lamps", "tables"], cx);
    // It was opened again, and closed before anything of it was kept.
    state::keep_last_folder(&state_in(&bench.home), &folders[0]).unwrap();
    bench.list_recent();
    let top = |bench: &mut Bench, folder: &PathBuf| {
        let id = SharedString::from(row_id(folder));
        bench.cx.update(|window, _| window.find(id).bounds().top())
    };
    let first = top(&mut bench, &folders[0]);
    for folder in &folders[1..] {
        assert!(first < top(&mut bench, folder), "{}", folder.display());
    }
    bench.press("enter");
    assert_eq!(bench.opened().as_ref(), Some(&folders[0]));
}

#[gpui_kit::test]
fn a_recent_folder_is_opened_by_a_key_or_a_click(cx: &mut TestAppContext) {
    let (mut bench, folders) = started(&["chairs", "lamps"], cx);
    bench.list_recent();
    bench.press("down");
    assert_eq!(bench.opened(), None);
    bench.press("enter");
    assert_eq!(bench.opened().as_ref(), Some(&folders[0]));
}

#[gpui_kit::test]
fn a_recent_folder_is_opened_by_a_click(cx: &mut TestAppContext) {
    let (mut bench, folders) = started(&["chairs", "lamps"], cx);
    bench.list_recent();
    bench.click(&row_id(&folders[0]));
    assert_eq!(bench.opened().as_ref(), Some(&folders[0]));
}

#[gpui_kit::test]
fn a_folder_that_is_gone_is_not_in_the_list(cx: &mut TestAppContext) {
    let (mut bench, folders) = started(&["chairs", "lamps"], cx);
    fs::remove_dir(&folders[1]).unwrap();
    bench.list_recent();
    assert!(bench.sees(&row_id(&folders[0])));
    assert!(!bench.sees(&row_id(&folders[1])));
    // What was kept of it is still there, for when it comes back.
    let kept = state::folder(&state_in(&bench.home), &folders[1]).unwrap();
    assert!(kept.is_some());
}
