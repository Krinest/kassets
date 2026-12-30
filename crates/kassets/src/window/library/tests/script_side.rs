//! The script of a model beside it, in the panel of its parts.

use gpui_kit::Bounds;

use super::column::model;
use super::scripts::{a_box, scripts, trusted};
use super::*;

impl Bench {
    /// Whether the panel is there, and shows the script.
    pub(super) fn is_on_script(&mut self) -> bool {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).is_script_side()
        }) && self.sees("parts-panel")
    }

    /// The names of the tabs of the scripts, and which one is shown.
    pub(super) fn script_tabs(&self) -> (Vec<String>, usize) {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).script_tabs())
    }

    /// The text that is shown.
    fn script(&self) -> Option<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let editor = library.view.read(cx).script_editor()?.read(cx);
            Some(editor.text(cx).to_string())
        })
    }

    /// The line of the caret, and the first one in sight.
    pub(super) fn place(&self) -> (usize, usize) {
        self.library.read_with(&self.cx, |library, cx| {
            let editor = library.view.read(cx).script_editor().expect("a text");
            let editor = editor.read(cx);
            (editor.line(cx), editor.view(cx).expect("it is drawn").0)
        })
    }

    pub(super) fn go_to_line(&mut self, line: usize) {
        let view = self.read(|library| library.view.clone());
        self.cx.update(|_, cx| {
            let editor = view.read(cx).script_editor().expect("a text").clone();
            editor.update(cx, |editor, cx| editor.go_to_line(line, cx));
        });
        self.settle();
    }

    /// Whether the keyboard is on a text or a field of the view.
    pub(super) fn is_typed(&mut self) -> bool {
        let view = self.read(|library| library.view.clone());
        self.cx
            .update(|window, cx| view.read(cx).is_typed(window, cx))
    }

    fn unread(&self) -> Option<String> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).script_unread()
        })
    }

    pub(super) fn panel(&mut self) -> Bounds<Pixels> {
        self.cx
            .update(|window, _| window.find("parts-panel").bounds())
    }

    pub(super) fn resize(&mut self, width: f32, height: f32) {
        self.cx.simulate_resize(size(px(width), px(height)));
        self.settle();
    }

    /// The two sides of the box of the model, in the picture.
    pub(super) fn sides(&self) -> (f32, f32) {
        self.library.read_with(&self.cx, |library, cx| {
            let view = library.view.read(cx);
            let (camera, aside) = view.pose.seen(cx.background_executor().now());
            let picture = view.picture();
            let bounds = view.pose.bounds();
            let [right, _, back] = camera.axes();
            let seen = 2.0 * (camera.field_of_view.to_radians() / 2.0).tan();
            let across = (0..8).map(|corner| {
                let pick = |axis: usize| [bounds.min, bounds.max][corner >> axis & 1][axis];
                let away = Vec3::new(pick(0), pick(1), pick(2)) - camera.eye();
                let across = away.dot(right) / (-away.dot(back) * seen) + aside;
                f32::from(picture.center().x) + across * f32::from(picture.size.height)
            });
            across.fold((f32::INFINITY, f32::NEG_INFINITY), |(least, most), at| {
                (least.min(at), most.max(at))
            })
        })
    }
}

#[gpui_kit::test]
fn the_script_is_shown_beside_the_same_view(cx: &mut TestAppContext) {
    let text = format!("{}{}", "-- A line.\n".repeat(200), a_box("1"));
    let (mut bench, _) = trusted(&[("a.kasset", &text)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    for key in ["4", "right", "+", "p", "down", "right", "down"] {
        bench.press(key);
    }
    let first = (bench.reading(), bench.looks(), bench.chosen_pieces());
    assert!(!first.2.is_empty());
    assert!(bench.sees("panel-side-script") && !bench.is_on_script());

    // There is no room for the three beside each other in this window: the model has its tab.
    bench.press("ctrl-e");
    assert_eq!(bench.tabs(), (vec!["a".to_owned()], 1));
    assert!(bench.is_on_script());
    assert_eq!(bench.script(), Some(text));
    let now = (bench.reading(), bench.looks(), bench.chosen_pieces());
    assert_eq!(now, first);

    // The keys are for the text, and none of them for the view.
    assert!(bench.is_typed());
    for key in ["h", "m", "t", "n", "p", "1", "/", "g"] {
        bench.press(key);
    }
    let now = (bench.reading(), bench.looks(), bench.chosen_pieces());
    assert_eq!(now, first);
    assert!(bench.is_on_script() && bench.is_typed());
    for _ in 0..8 {
        bench.press("ctrl-z");
    }

    // Each side is found as it was left.
    bench.go_to_line(150);
    let place = bench.place();
    assert!(place.0 == 150 && place.1 > 100, "{place:?}");
    bench.press("ctrl-e");
    assert!(!bench.is_on_script() && !bench.is_typed());
    assert!(bench.sees("parts-panel"));
    assert_eq!(bench.chosen_pieces(), first.2);
    bench.click("panel-side-script");
    assert!(bench.is_on_script());
    assert_eq!(bench.place(), place);

    // Escape gives the keyboard back to the view and closes nothing. The next one is for the view.
    bench.press("ctrl-e");
    bench.press("ctrl-e");
    assert!(bench.is_typed());
    bench.press("escape");
    assert!(bench.is_on_script() && !bench.is_typed());
    assert_eq!(bench.chosen_pieces(), first.2);
    bench.press("p");
    assert!(!bench.sees("parts-panel"));
    bench.press("ctrl-e");
    assert!(bench.is_on_script());
    // The panel comes back on the side it was left.
    bench.press("escape");
    bench.press("p");
    bench.press("p");
    assert!(bench.is_on_script());
}

#[gpui_kit::test]
fn a_script_that_is_used_has_its_tab(cx: &mut TestAppContext) {
    let model = a_box("require('./wide') * require('./sub/wide')");
    let files = [
        ("a.kasset", &*model),
        ("sub/wide.luau", "return 1"),
        ("wide.luau", "return 2"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("ctrl-e");
    let names = |names: &[&str]| Vec::from_iter(names.iter().map(ToString::to_string));
    let all = names(&["a.kasset", "opened/wide.luau", "sub/wide.luau"]);
    assert_eq!(bench.script_tabs(), (all.clone(), 0));
    bench.click("script-tabs-sub/wide.luau");
    assert_eq!(bench.script_tabs().1, 2);
    assert_eq!(bench.script().as_deref(), Some("return 1"));
    assert!(bench.is_typed());

    // The tab is found again, and the text follows the disk.
    bench.press("ctrl-e");
    bench.press("ctrl-e");
    assert_eq!(bench.script_tabs().1, 2);
    bench.save(&folder.join("sub/wide.luau"), "-- Wider.\nreturn 2");
    bench.wait_for_width(4.0);
    assert_eq!(bench.script().as_deref(), Some("-- Wider.\nreturn 2"));

    // One that is wrong keeps those it names, and those of the last good run.
    let file = folder.join("a.kasset");
    bench.save(&file, "local wide = require('./sub/wide')\nlocal a = = 1");
    bench.wait("the error", |bench| bench.wrong().is_some());
    bench.settle();
    let (tabs, at) = bench.script_tabs();
    assert_eq!((tabs.len(), &*tabs[at]), (3, "sub/wide.luau"));

    // The one that is shown goes away: the first one takes its place.
    bench.save(&file, &a_box("require('./wide')"));
    bench.wait_for_width(2.0);
    assert_eq!(bench.script_tabs(), (names(&["a.kasset", "wide.luau"]), 0));
    assert!(bench.is_typed());
}

#[gpui_kit::test]
fn a_script_is_read_without_being_run(cx: &mut TestAppContext) {
    let model = a_box("require('./wide') + require('./large') + require('./absent')");
    let large = "-".repeat((1 << 20) + 1);
    let files = [
        ("a.kasset", &*model),
        ("large.luau", &*large),
        ("wide.luau", "return 1"),
    ];
    let (mut bench, folder) = scripts(&files, cx);
    let before = content(&folder);
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("read-it");
    assert!(bench.is_on_script() && bench.is_typed());
    assert_eq!(bench.script(), Some(model));
    let tabs = ["a.kasset", "wide.luau", "large.luau"];
    assert_eq!(bench.script_tabs(), (tabs.map(str::to_owned).to_vec(), 0));

    // Why one is not shown is said in its place.
    bench.click("script-tabs-large.kasset");
    let why = bench.unread().unwrap();
    assert!(why.contains("more than the 1048576 allowed"), "{why}");
    assert!(bench.sees("script-unread"));
    bench.click("script-tabs-wide.kasset");
    assert_eq!(bench.script().as_deref(), Some("return 1"));

    // Nothing ran, nothing is trusted, and it is still asked.
    let list = bench.home.path().join("state/kassets/trusted.toml");
    assert!(!list.exists());
    assert_eq!((bench.shown(), content(&folder)), (None, before));
    assert!(bench.is_asked_to_run());
    assert!(bench.sees("run-scripts") && !bench.sees("read-it"));

    // Without a model, there are no parts behind it.
    bench.press("escape");
    bench.press("escape");
    assert!(!bench.sees("parts-panel") && bench.sees("read-it"));
    bench.press("ctrl-e");
    assert!(bench.is_on_script());
    bench.press("ctrl-e");
    assert!(!bench.sees("parts-panel"));
}

#[gpui_kit::test]
fn a_file_without_a_script_has_no_switch(cx: &mut TestAppContext) {
    let (mut bench, folder) = scripts(&[("a.kasset", &a_box("1"))], cx);
    let file = "chair_simple.glb";
    fs::copy(demo().join(file), folder.join(file)).unwrap();
    bench.open(&folder);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("ctrl-e");
    assert!(bench.is_on_script());

    bench.click_tab("tabs-library");
    bench.click("column-files");
    bench.click(&model(&folder.join(file)));
    bench.wait("the file", |bench| {
        bench.shown().as_deref() == Some("chair_simple")
    });
    bench.settle();
    // There is no room beside the list for the panel to come by itself.
    assert!(!bench.sees("parts-panel"));
    bench.press("ctrl-e");
    assert!(!bench.is_on_script());
    assert_eq!(bench.tabs().1, 0);
    // In its tab, where there is room, there is none either.
    bench.press("enter");
    assert!(bench.sees("parts-panel") && !bench.sees("panel-side-script"));
    bench.press("ctrl-e");
    assert!(bench.sees("parts-panel") && !bench.is_on_script());
}

#[gpui_kit::test]
fn the_panel_leaves_room_for_the_model_at_1100_pixels(cx: &mut TestAppContext) {
    let (mut bench, _) = trusted(&[("a.kasset", &a_box("3"))], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.resize(1100.0, 700.0);
    bench.press("enter");
    assert_eq!(bench.panel().size.width, px(300.0));
    let looks = bench.looks();
    bench.press("ctrl-e");
    let panel = bench.panel();
    assert!((panel.size.width - px(462.0)).abs() < px(0.5), "{panel:?}");
    assert!((panel.right() - px(1100.0)).abs() < px(0.5), "{panel:?}");
    // It is whole, in what is left.
    let (left, right) = bench.sides();
    assert!(
        left >= 0.0 && right <= f32::from(panel.left()),
        "{left} {right}"
    );
    assert_eq!(bench.looks(), looks);
    // Neither less than is of use, nor more.
    for (window, width) in [(900.0, 400.0), (1280.0, 537.6), (1600.0, 600.0)] {
        bench.resize(window, 700.0);
        let panel = bench.panel();
        let is_near = (f32::from(panel.size.width) - width).abs() < 1.0;
        assert!(is_near, "{window}: {panel:?}");
        let (left, right) = bench.sides();
        assert!(left >= 0.0 && right <= f32::from(panel.left()) + 1.0);
    }

    // It slides, and the model with it.
    bench.calm(false);
    bench.cx.update(|window, cx| window.press("ctrl-e", cx));
    bench.pass(16);
    bench.pass(60);
    let on_the_way = f32::from(bench.panel().size.width);
    assert!(on_the_way > 300.0 && on_the_way < 600.0, "{on_the_way}");
    bench.calm(true);
    bench.settle();
    assert_eq!(bench.panel().size.width, px(300.0));
}

#[gpui_kit::test]
fn the_line_that_is_wrong_is_gone_to(cx: &mut TestAppContext) {
    let lines = "-- A line.\n".repeat(200);
    let (mut bench, folder) = trusted(&[("a.kasset", &format!("{lines}{}", a_box("1")))], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("ctrl-e");
    assert_eq!(bench.place(), (1, 1));
    let file = folder.join("a.kasset");
    let wrong = format!("{lines}local a = = 1\n");
    bench.save(&file, &wrong);
    bench.wait("the error", |bench| bench.wrong().is_some());
    bench.settle();
    assert_eq!(bench.script(), Some(wrong));
    let place = bench.place();
    assert!(place.0 == 201 && place.1 > 100, "{place:?}");
}

#[gpui_kit::test]
fn an_editor_that_does_not_open_is_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = trusted(&[("a.kasset", &a_box("1"))], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let opener = {
        let asked = asked.clone();
        move |path: &Path| {
            asked.lock().unwrap().push(path.to_owned());
            Err("no program opens it".to_owned())
        }
    };
    let view = bench.read(|library| library.view.clone());
    view.update(&mut bench.cx, |view, _| {
        view.open_scripts_with(Arc::new(opener));
    });
    bench.press("ctrl-e");
    bench.click("script-out");
    assert_eq!(*asked.lock().unwrap(), [folder.join("a.kasset")]);
    let said = bench.toasts();
    assert_eq!(said, ["a.kasset does not open | No program opens it."]);
}
