//! The settings of a script are kept with the changes, in a variant: what is written, what comes back,
//! what the script does not have any more, and what the question of a closed tab says of them.

use kassets_core::changes::Given;
use kassets_core::trust::Trust;
use kassets_render::Scripts;

use super::keeping::{the_only, variants};
use super::kept::files;
use super::settings::{STOOL, stool};
use super::*;

const TOP: &str = "stool/top";

/// What the question says after how much is not kept.
const STAYS: &str = "Left as it is, it is there the next time.";

/// What a variant is on the disk.
fn text_of(folder: &Path, name: &str) -> String {
    let all = variants(&folder.join("a.kasset"));
    let variant = all.iter().find(|it| it.name == name).expect("it is kept");
    fs::read_to_string(folder.join(variant.path())).unwrap()
}

/// The same window at the next start.
fn starts(home: TempDir, folder: &Path, cx: &mut TestAppContext) -> Bench {
    let trust = Trust::of(
        Some(home.path().join("state").as_os_str()),
        Some(home.path().as_os_str()),
    );
    let scripts = Scripts::new(trust);
    let loader = Loader::with_scripts(Limits::default(), 1 << 30, scripts, || {}).unwrap();
    let mut bench = bench_at(home, loader, None, cx);
    bench.calm(true);
    bench.open(folder);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.rests();
    bench
}

impl Bench {
    /// Another file of the folder is looked at.
    fn looks_at(&mut self, index: usize, name: &str) {
        self.library.update(&mut self.cx, |library, cx| {
            library.show(index, How::Alone, cx);
        });
        self.wait(name, |bench| bench.shown().as_deref() == Some(name));
        self.rests();
    }

    /// Closes the only tab of a model, which may not be the one that is shown.
    fn closes_the_tab(&mut self) {
        let ids = self.read(|library| library.tabs.ids());
        let id = ids.last().expect("a tab").0;
        let at = self.on_tab(&format!("tabs-{id}"));
        let none = Modifiers::none();
        self.cx.simulate_mouse_down(at, MouseButton::Middle, none);
        self.cx.simulate_mouse_up(at, MouseButton::Middle, none);
        self.settle();
        assert!(self.is_asked(), "nothing is asked");
    }

    fn asks(&self) -> String {
        self.read(|library| library.closing.sentence())
    }

    /// The picture of the question, once it is drawn.
    fn asks_with(&mut self) -> Vec<u8> {
        let drawn = |library: &Library| {
            let picture = library.closing.picture()?;
            (picture.size(0).width.0 == 640).then(|| picture.as_bytes(0).unwrap().to_vec())
        };
        self.wait("the picture", |bench| bench.read(drawn).is_some());
        self.settle();
        self.read(drawn).unwrap()
    }
}

#[gpui_kit::test]
fn keep_writes_a_variant_and_not_the_script(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    let before = content(&folder);
    bench.drags("width", &[0.4]);
    bench.click("setting-foot");
    bench.rests();
    let (tried, width) = (bench.tried(), bench.width());
    assert_eq!(content(&folder), before);

    bench.keeps("part-keep", "Wide");
    let kept = the_only(&file);
    assert_eq!((kept.name.as_str(), &kept.changes), ("Wide", &tried));
    assert_eq!(kept.changes.choices().len(), 2);
    let number = bench.number("width");
    let settings = format!("[settings]\nwidth = {number}\nfoot = false\n");
    let text = text_of(&folder, "Wide");
    assert!(text.ends_with(&settings), "{text}");
    // The scripts are what they were, to the byte and to the date.
    let after = content(&folder);
    for script in ["a.kasset", "b.kasset"].map(|name| folder.join(name)) {
        assert_eq!(after.get(&script), before.get(&script));
        assert!(after.contains_key(&script));
    }
    // Nothing is left to keep, and the shape is still there.
    assert_eq!(bench.worn(), "Variant: Wide");
    assert!(!bench.sees("part-unkept") && !bench.sees("part-keep"));
    assert!(!bench.is_dotted(&file));
    assert_eq!(bench.width(), width);

    // The model is as its script says again.
    bench.wears(None);
    bench.rests();
    assert_eq!((bench.width(), bench.choices().len()), (1.0, 0));
    assert_eq!(bench.worn(), "Variant: As written");

    // Taken back, they are tried again.
    bench.press("ctrl-z");
    bench.rests();
    assert!(variants(&file).is_empty());
    assert_eq!((bench.width(), bench.tried()), (width, tried));
    assert!(bench.is_dotted(&file) && bench.sees("part-keep"));
}

#[gpui_kit::test]
fn a_variant_brings_its_settings_back(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    // One of settings, one of changes, and one of both.
    bench.drags("width", &[0.4]);
    let wide = bench.width();
    bench.keeps("part-keep", "Wide");
    bench.wears(None);
    bench.rests();
    bench.tries(TOP, 0.5);
    let metal = bench.tried();
    bench.keeps("part-keep", "Metal");
    bench.drags("width", &[0.8]);
    let widest = bench.width();
    assert!(1.0 < wide && wide < widest);
    let both = bench.tried();
    bench.keeps("part-as-new", "Both");
    let all = variants(&file);
    let [of_both, of_metal, of_wide] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!((&of_both.changes, &of_metal.changes), (&both, &metal));

    for (variant, width) in [
        (Some(of_metal), 1.0),
        (Some(of_wide), wide),
        (Some(of_both), widest),
        (None, 1.0),
    ] {
        bench.wears(variant);
        bench.rests();
        assert_eq!(bench.width(), width, "{variant:?}");
        let changes = variant.map(|it| it.changes.clone()).unwrap_or_default();
        assert_eq!(bench.tried(), changes);
        assert!(!bench.is_dotted(&file) && !bench.sees("part-unkept"));
    }

    // Pointed at, it is seen with them, and leaves nothing.
    bench.click("variant-pill");
    let row = SharedString::from(format!("variant-{}", of_wide.file));
    bench.cx.update(|window, cx| window.hover(row, cx));
    bench.rests();
    assert_eq!(bench.width(), wide);
    assert_eq!(bench.worn(), "Variant: As written");
    bench.press("escape");
    bench.rests();
    assert_eq!(bench.width(), 1.0);
    assert!(!bench.is_dotted(&file));

    let home = bench.close();
    let mut bench = starts(home, &folder, cx);
    assert_eq!(bench.width(), 1.0);
    bench.wears(Some(of_both));
    bench.rests();
    assert_eq!((bench.width(), bench.tried()), (widest, both));
}

#[gpui_kit::test]
fn a_setting_that_is_given_back_leaves_the_variant(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.tries(TOP, 0.5);
    bench.drags("width", &[0.4]);
    let width = bench.width();
    bench.keeps("part-keep", "Wide");
    let first = text_of(&folder, "Wide");
    let (from, to) = (first.find("[settings]"), first.find("[[change]]"));
    let settings = &first[from.unwrap()..to.unwrap()];

    bench.click("setting-width-back");
    bench.rests();
    assert_eq!(bench.worn(), "Variant: Wide, changed");
    let foot = bench.label("part-unkept");
    assert_eq!(foot, "Not kept, 1 setting changed: Width");
    assert_eq!(text_of(&folder, "Wide"), first);
    bench.click("part-keep");
    assert_eq!(text_of(&folder, "Wide"), first.replace(settings, ""));
    assert_eq!(bench.worn(), "Variant: Wide");

    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(text_of(&folder, "Wide"), first);
    assert_eq!(bench.worn(), "Variant: Wide, changed");
    // The round arrow gives what is kept.
    bench.click("part-all");
    bench.rests();
    assert_eq!(bench.worn(), "Variant: Wide");
    assert_eq!(bench.width(), width);
}

#[gpui_kit::test]
fn a_setting_that_the_script_lost_stays_in_the_variant(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    bench.drags("width", &[0.4]);
    bench.drags("foot_height", &[0.9]);
    let height = bench.number("foot_height");
    bench.keeps("part-keep", "Tall");
    let line = format!("foot_height = {height}\n");
    assert!(text_of(&folder, "Tall").contains(&line));

    let first = bench.reading();
    bench.save(&file, &STOOL.replace("foot_height", "leg"));
    bench.wait_for_another(first);
    bench.rests();
    // It is said over the picture, and counted with none of those that have a line.
    assert!(bench.sees("unmet"));
    assert_eq!(bench.label("settings"), "Settings, 1 changed");
    assert!(!bench.is_dotted(&file));

    // Neither another value nor all of them as written takes it away.
    bench.drags("width", &[0.8]);
    bench.click("part-keep");
    assert!(text_of(&folder, "Tall").contains(&line));
    bench.click("settings-menu");
    bench.click("settings-as-written");
    bench.rests();
    assert_eq!(bench.label("settings"), "Settings");
    bench.click("part-keep");
    let text = text_of(&folder, "Tall");
    assert!(text.contains(&line) && !text.contains("width"), "{text}");

    // The script has it again.
    let second = bench.reading();
    bench.save(&file, STOOL);
    bench.wait_for_another(second);
    bench.rests();
    assert!(!bench.sees("unmet"));
    assert_eq!(bench.number("foot_height"), height);
    assert_eq!(bench.label("settings"), "Settings, 1 changed");
}

#[gpui_kit::test]
fn a_setting_that_the_script_lost_can_be_forgotten(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    bench.drags("width", &[0.4]);
    bench.drags("foot_height", &[0.9]);
    let (width, height) = (bench.number("width"), bench.number("foot_height"));
    bench.keeps("part-keep", "Tall");
    let line = format!("foot_height = {height}\n");
    let first = bench.reading();
    bench.save(&file, &STOOL.replace("foot_height", "leg"));
    bench.wait_for_another(first);
    bench.rests();

    // What can be done is seen at once.
    bench.click("unmet-forget-foot_height");
    bench.rests();
    assert!(!bench.sees("unmet"));
    assert_eq!(bench.choices().get("foot_height"), None);
    assert_eq!(bench.number("width"), width);
    // It is only tried.
    assert!(bench.is_dotted(&file));
    assert!(text_of(&folder, "Tall").contains(&line));

    bench.press("ctrl-z");
    bench.rests();
    assert!(bench.sees("unmet") && !bench.is_dotted(&file));
    assert_eq!(bench.number("foot_height"), height);

    bench.click("unmet-forget-foot_height");
    bench.rests();
    bench.click("part-keep");
    let text = text_of(&folder, "Tall");
    assert!(
        !text.contains("foot_height") && text.contains("width"),
        "{text}"
    );
}

#[gpui_kit::test]
fn what_is_tried_on_a_lost_setting_can_be_forgotten(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    bench.drags("foot_height", &[0.9]);
    let first = bench.reading();
    bench.save(&file, &STOOL.replace("foot_height", "leg"));
    bench.wait_for_another(first);
    bench.rests();
    assert!(bench.sees("unmet") && bench.is_dotted(&file));
    bench.click("unmet-forget-foot_height");
    bench.rests();
    assert!(!bench.sees("unmet") && !bench.is_dotted(&file));
    assert!(bench.choices().is_empty());
}

#[gpui_kit::test]
fn a_tab_closed_asks_for_its_settings(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    bench.tries(TOP, 0.5);
    bench.closes_the_tab();
    assert_eq!(bench.asks(), format!("Not kept: 1 part. {STAYS}"));
    let plain = bench.asks_with();
    bench.press("escape");

    // As the foot counts them, and in the shape that they give.
    bench.drags("width", &[0.9]);
    bench.click("setting-foot");
    bench.rests();
    let foot = bench.label("part-unkept");
    assert!(foot.starts_with("Not kept, 1 part, 2 settings changed: "));
    bench.closes_the_tab();
    let asked = format!("Not kept: 1 part, 2 settings. {STAYS}");
    assert_eq!(bench.asks(), asked);
    let wide = bench.asks_with();
    assert!(wide != plain, "the settings are not in the picture");
    bench.press("escape");
    let width = bench.width();

    // From another model, whose parts are other ones.
    bench.looks_at(1, "b");
    bench.closes_the_tab();
    let asked = format!("Not kept: some parts, 2 settings. {STAYS}");
    assert_eq!(bench.asks(), asked);
    assert!(bench.asks_with() != plain);
    bench.click("leave-stay");
    assert!(bench.tabs().0.is_empty() && bench.is_dotted(&file));
    bench.looks_at(0, "a");
    assert_eq!((bench.width(), bench.choices().len()), (width, 2));

    // On a variant, what it holds is kept.
    bench.keeps("part-keep", "Wide");
    bench.click("setting-foot");
    bench.rests();
    assert_eq!(bench.choices().get("foot"), None::<&Given>);
    bench.closes_the_tab();
    assert_eq!(bench.asks(), format!("Not kept: 1 setting. {STAYS}"));
    bench.click("leave-danger");
    bench.rests();
    assert_eq!((bench.width(), bench.choices().len()), (width, 2));
    assert!(!bench.is_dotted(&file));
    bench.pass(250);
    assert_eq!(files(&bench.home), 0);
}
