//! What is tried on the settings of a script, written in its text and in no file.

use super::keeping::the_only;
use super::settings::{STOOL, stool};
use super::*;

/// The height of the foot is computed.
fn computed() -> String {
    let text = STOOL.replace("'foot_height', 0.5,", "'foot_height', HIGH / 2,");
    format!("local HIGH = 1\n{text}")
}

impl Bench {
    /// `Write them in the script`, until it is done.
    fn writes_them(&mut self) {
        self.click("settings-menu");
        self.click("settings-write");
        self.wait("the text", |bench| {
            bench.read(|library| !library.making.is_inscribing)
        });
        self.rests();
    }

    /// What the controls show, wherever the text is. None once they are not there.
    fn shows(&mut self) -> Option<(f64, bool)> {
        self.cx.update(|window, _| {
            let width = window.try_find("setting-width-track")?;
            let foot = window.try_find("setting-foot")?;
            Some((width.numeric_value()?, foot.checked()?))
        })
    }

    fn last_toast(&self) -> String {
        self.toasts().pop().expect("something is said")
    }

    /// Takes the foot away and makes the top wider. How wide it is then said to be.
    fn tries_two(&mut self) -> f64 {
        self.drags("width", &[0.4]);
        self.click("setting-foot");
        self.rests();
        assert_eq!(self.choices().len(), 2);
        self.number("width")
    }
}

/// The stool that says itself what was tried.
fn said(width: f64) -> String {
    let text = STOOL.replace("'width', 1,", &format!("'width', {width},"));
    text.replace("'foot', true", "'foot', false")
}

#[gpui_kit::test]
fn the_settings_are_written_in_the_text(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let number = bench.tries_two();
    let width = bench.width();
    // The side of the script leaves less room, and the view that is chosen is framed for it.
    bench.press("ctrl-e");
    bench.rests();
    let looks = bench.looks();
    bench.press("ctrl-e");
    bench.rests();
    bench.writes_them();

    // The text says them, at its side, and nothing is tried any more.
    assert!(bench.is_on_script());
    assert_eq!(bench.text(), said(number));
    assert_eq!(bench.choices().len(), 0);
    let toast = "2 settings written in a.kasset | Not saved yet.";
    assert_eq!(bench.last_toast(), toast);
    // It is the same model, looked at in the same way.
    assert_eq!((bench.width(), bench.wrong()), (width, None));
    assert_eq!(bench.looks(), looks);

    // One undo of the text takes all of them back.
    bench.press("ctrl-z");
    assert_eq!(bench.text(), STOOL);
    bench.wait_for_width_of_typed(1.0);
    assert!(!bench.is_unsaved(&folder.join("a.kasset")));
}

#[gpui_kit::test]
fn the_settings_that_leave_keep_what_was_tried(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(STOOL, cx);
    let tried = Some((bench.tries_two(), false));
    // In its tab, where the panel is the same one from one side to the other.
    for _ in 0..2 {
        bench.press("ctrl-e");
        bench.rests();
    }
    assert_eq!(bench.shows(), tried);
    bench.calm(false);
    bench.click("settings-menu");
    let write = SharedString::from("settings-write");
    bench.cx.update(|window, cx| window.click(write, cx));
    // The new model is not taken before it is waited for.
    bench.wait("the text", |bench| {
        bench.read(|library| !library.making.is_inscribing)
    });
    assert_eq!(bench.choices().len(), 0);
    let mut images = 0;
    while let Some(shown) = bench.shows() {
        assert!(images < 60, "the settings do not leave");
        assert_eq!(Some(shown), tried, "image {images}");
        assert!(bench.sees("setting-width-back"), "image {images}");
        images += 1;
        bench.pass(16);
    }
    assert!(images > 3, "the settings fade out: {images}");
    assert!(bench.is_on_script());

    // Nor is the old value there for who comes back before the model.
    bench.press("ctrl-e");
    assert_eq!(bench.shows(), tried);
    // The model says the same: nothing is tried any more.
    bench.rests();
    assert_eq!(bench.shows(), tried);
    assert!(!bench.sees("setting-width-back"));
}

#[gpui_kit::test]
fn the_first_line_shown_is_in_the_middle(cx: &mut TestAppContext) {
    let around = "-- Nothing.\n".repeat(200);
    let (mut bench, _) = stool(&format!("{around}{STOOL}\n{around}"), cx);
    bench.tries_two();
    // The text was never shown before.
    bench.writes_them();
    assert!(bench.is_on_script());
    let (line, first) = bench.place();
    assert_eq!(line, 203, "the one of the width");
    // Where a text that is there already shows it, coming from out of sight.
    bench.go_to_line(1);
    bench.go_to_line(line);
    assert_eq!(bench.place(), (line, first));
}

#[gpui_kit::test]
fn a_value_that_is_computed_is_left_and_said(cx: &mut TestAppContext) {
    let text = computed();
    let (mut bench, _) = stool(&text, cx);
    bench.drags("width", &[0.4]);
    bench.drags("foot_height", &[0.9]);
    let (wide, high) = (bench.number("width"), bench.number("foot_height"));
    bench.writes_them();
    let now = text.replace("'width', 1,", &format!("'width', {wide},"));
    assert_eq!(bench.text(), now);
    assert_eq!(bench.choices().len(), 1);
    assert_eq!(bench.number("foot_height"), high);
    let left = "Foot height is not a plain value there, and stays tried.";
    let toast = format!("1 setting written in a.kasset | Not saved yet. {left}");
    assert_eq!(bench.last_toast(), toast);

    // There is nothing else to write: nothing changes.
    bench.press("ctrl-e");
    bench.writes_them();
    assert_eq!(
        bench.last_toast(),
        format!("No setting is written in a.kasset | {left}")
    );
    assert!(!bench.is_on_script());
    assert_eq!(bench.number("foot_height"), high);
    bench.press("ctrl-e");
    assert_eq!(bench.text(), now);
}

#[gpui_kit::test]
fn writing_the_settings_does_not_save(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    let file = folder.join("a.kasset");
    let before = content(&folder);
    let number = bench.tries_two();
    let width = bench.width();
    bench.writes_them();
    assert_eq!(content(&folder), before);
    assert!(bench.is_unsaved(&file) && !bench.is_dotted(&file));

    // It is saved as any other text.
    bench.press("ctrl-s");
    bench.rests();
    assert_eq!(fs::read_to_string(&file).unwrap(), said(number));
    assert!(!bench.is_unsaved(&file) && !bench.is_dotted(&file));
    assert_eq!((bench.width(), bench.choices().len()), (width, 0));
}

#[gpui_kit::test]
fn the_message_takes_the_settings_out_of_the_text(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.tries_two();
    let (tried, width) = (bench.choices(), bench.width());
    bench.writes_them();
    bench.click("toast-1-action");
    bench.rests();
    assert_eq!(bench.text(), STOOL);
    assert_eq!((bench.choices(), bench.width()), (tried, width));
    assert!(!bench.sees("script-save"));
    assert!(bench.is_dotted(&folder.join("a.kasset")));
}

#[gpui_kit::test]
fn the_settings_of_a_variant_are_not_written(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(STOOL, cx);
    bench.drags("width", &[0.4]);
    bench.keeps("part-keep", "Wide");
    let kept = the_only(&folder.join("a.kasset"));
    bench.click("setting-foot");
    bench.rests();
    let tried = bench.choices();
    assert_eq!(tried.len(), 2);
    bench.writes_them();
    assert_eq!(bench.choices(), tried);
    let toasts = bench.toasts();
    assert!(
        !toasts.iter().any(|it| it.contains("written")),
        "{toasts:?}"
    );
    assert!(!bench.is_on_script() && !bench.sees("script-save"));
    assert_eq!(the_only(&folder.join("a.kasset")).changes, kept.changes);
}
