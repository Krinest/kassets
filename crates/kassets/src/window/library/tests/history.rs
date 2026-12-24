//! The keys of the history: those of the model that is in reach, then those of the categories.

use std::fs;

use super::*;

impl Bench {
    fn is_changed(&self) -> bool {
        self.library.read_with(&self.cx, |library, cx| {
            !library.view.read(cx).trials.changes().is_empty()
        })
    }
}

#[gpui_kit::test]
fn ctrl_z_is_for_the_field_it_is_typed_in(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &[]);
    fs::copy(demo().join("chair.glb"), folder.join("chair.glb")).unwrap();
    bench.calm(true);
    bench.open(&folder);
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.settle();

    bench.press("p");
    bench.press("down");
    bench.press("down");
    bench.click("part-metal-track");
    assert!(bench.is_changed());
    bench.press("ctrl-z");
    assert!(!bench.is_changed());
    bench.press("ctrl-shift-z");
    assert!(bench.is_changed());
    bench.press("ctrl-z");
    bench.press("ctrl-y");
    assert!(bench.is_changed());

    // In a number that is typed, they are for its text.
    bench.click("part-metal-value");
    bench.press("ctrl-z");
    assert!(bench.is_changed());
}
