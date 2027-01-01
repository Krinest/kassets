//! What the keys do, found with the mouse: a button says what it does, and a menu has what a key does.

use gpui_kit::test::TestQueryExt;
use gpui_kit::{ElementId, Role, SharedString};

use super::breaking::{ON, yard};
use super::objects::{TROLLEY, id, opened, trolley};
use super::scripts::{a_box, trusted};
use super::*;

/// The widths of the window that the buttons are walked at.
const WIDTHS: [f32; 3] = [1600.0, 1280.0, 900.0];

/// A button that is drawn: the last id of its path, and what it says, by its word or else its tip.
type Drawn = (Option<ElementId>, String);

impl Bench {
    fn drawn_buttons(&mut self) -> Vec<Drawn> {
        self.cx.update(|window, _| {
            let buttons = window.find_all_by_role(Role::Button);
            let drawn = buttons.into_iter().filter(|it| it.visible());
            let said = drawn.map(|it| {
                let said = it.label().unwrap_or_default().trim().to_owned();
                (it.path().last().cloned(), said)
            });
            said.collect()
        })
    }

    /// The buttons drawn at each width. Those that say nothing fail the test.
    fn walks(&mut self, what: &str) -> Vec<Drawn> {
        let mut all = Vec::new();
        for width in WIDTHS {
            self.resize(width, 900.0);
            let buttons = self.drawn_buttons();
            let mute: Vec<&Drawn> = buttons.iter().filter(|(_, said)| said.is_empty()).collect();
            assert!(mute.is_empty(), "{what}, {width}: {mute:?}");
            all.extend(buttons);
        }
        all
    }

    /// Each entry of the menu that is open, as it reads, from the top. Each one is there.
    fn entries(&mut self, ids: &[&str]) -> Vec<String> {
        let mut top: Option<Pixels> = None;
        let mut said = Vec::new();
        for id in ids {
            let at = self.bounds(id).origin.y;
            assert!(
                top.is_none_or(|top| at > top),
                "{id} is over the one before"
            );
            top = Some(at);
            said.push(self.label(id));
        }
        said
    }
}

#[gpui_kit::test]
fn every_button_that_is_drawn_has_a_word_or_a_tip(cx: &mut TestAppContext) {
    let (mut bench, folder) = opened(&trolley(), None, cx);
    let buttons = bench.walks("the objects");
    // The chevron of an object was drawn as no button, with nothing to say what it does.
    let chevron = ElementId::from(SharedString::from(format!("{}-fold", id(&folder, TROLLEY))));
    let said = buttons.iter().find(|(id, _)| id.as_ref() == Some(&chevron));
    assert_eq!(said.map(|(_, said)| said.as_str()), Some("Unfold"));

    // A model in its tab, with its bar and its panel, then in the library.
    let (mut bench, _) = yard(ON, cx);
    assert!(!bench.walks("the tab of a model").is_empty());
    bench.press("ctrl-tab");
    assert!(!bench.walks("the library").is_empty());
}

#[gpui_kit::test]
fn a_model_is_opened_in_a_tab_from_its_menu(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["desk.glb", "lamp.glb"]);
    bench.open(&folder);
    bench.right_click(&format!("model-{}", folder.join("lamp.glb").display()));
    bench.click("model-open");
    assert_eq!(bench.tabs(), (vec!["lamp".to_owned()], 1));
}

#[gpui_kit::test]
fn all_the_models_are_chosen_from_the_menu_of_one(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["desk.glb", "lamp.glb", "stool.glb"]);
    bench.open(&folder);
    bench.right_click(&format!("model-{}", folder.join("lamp.glb").display()));
    bench.click("model-all");
    assert_eq!(bench.read(|library| library.rows.count_chosen()), 3);
}

#[gpui_kit::test]
fn the_menu_of_a_model_says_its_keys(cx: &mut TestAppContext) {
    let (a, b) = (a_box("1"), a_box("2"));
    let (mut bench, folder) = trusted(&[("a.kasset", &a), ("b.kasset", &b)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let model = |name: &str| format!("model-{}", folder.join(name).display());
    bench.right_click(&model("a.kasset"));
    let ids = [
        "model-open",
        "model-favourite",
        "model-category",
        "model-export",
        "model-all",
        "model-size",
    ];
    let said = bench.entries(&ids);
    let words = [
        ("Open in a tab", "Enter"),
        ("Favourite", "F"),
        ("Category…", "C"),
        ("Export…", ""),
        ("Choose all", "Ctrl A"),
        ("Size…", ""),
    ];
    for (said, (words, key)) in said.iter().zip(words) {
        assert!(said.starts_with(words) && said.contains(key), "{said}");
    }
    // Two are not compared with one.
    assert!(!bench.sees("model-compare"));

    bench.press("escape");
    bench.click_with(&folder.join("b.kasset"), Modifiers::control());
    bench.right_click(&model("b.kasset"));
    let ids = ["model-open", "model-compare", "model-favourite"];
    let said = bench.entries(&ids);
    assert!(said[1].starts_with("Compare the two") && said[1].contains('X'));
    // One export is for one script.
    assert!(!bench.sees("model-export"));
}
