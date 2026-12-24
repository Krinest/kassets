//! The folder under a name, in a row.

use gpui_design_system::motion::{HOVER, TOOLTIP};

use super::*;

/// Far longer than a row is wide.
fn long(end: &str) -> String {
    format!("{}{end}", "a_folder_of_the_pack/".repeat(6))
}

impl Bench {
    /// The id of the folder in the row of a model.
    fn folder_of(folder: &Path, file: &str) -> String {
        format!("model-{}-folder", folder.join(file).display())
    }
}

#[gpui_kit::test]
fn a_long_folder_is_cut_in_its_middle(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let at = long("chairs");
    let file = format!("{at}/stool.glb");
    let folder = bench.folder("opened", &[&file]);
    bench.open(&folder);

    let id = Bench::folder_of(&folder, &file);
    assert_eq!(bench.label(&id), at);
    let shown = bench.label(&format!("{id}-shown"));
    assert!(
        shown.starts_with("a_fold") && shown.contains('…') && shown.ends_with("chairs"),
        "{shown}"
    );

    // Whole in its tooltip.
    let hovered = SharedString::from(id.clone());
    bench.cx.update(|window, cx| window.hover(hovered, cx));
    bench.pass((TOOLTIP + HOVER * 2).as_millis() as u64);
    bench.settle();
    assert_eq!(bench.label(&format!("{id}-tooltip")), at);
}

#[gpui_kit::test]
fn two_long_folders_are_told_apart_in_the_list(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = ["summer", "winter"].map(|end| format!("{}/chair.glb", long(end)));
    let folder = bench.folder("opened", &[&files[0], &files[1]]);
    bench.open(&folder);

    let [summer, winter] = files.map(|file| {
        let id = Bench::folder_of(&folder, &file);
        bench.label(&format!("{id}-shown"))
    });
    assert!(summer.ends_with("summer"), "{summer}");
    assert!(winter.ends_with("winter"), "{winter}");
}

#[gpui_kit::test]
fn during_a_search_the_letters_found_stay_marked(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let file = format!("{}/chair.glb", long("summer"));
    let folder = bench.folder("opened", &[&file]);
    bench.open(&folder);
    bench.press("ctrl-f");
    bench.write("chair summer");

    let row = format!("model-{}", folder.join(&file).display());
    // The name is still the one that is drawn with its marks, which a `CutText` cannot carry.
    assert!(bench.sees(&format!("{row}-name")));
    assert!(!bench.sees(&format!("{row}-name-shown")));
    let shown = bench.label(&format!("{row}-folder-shown"));
    assert!(shown.ends_with("summer"), "{shown}");
}
