//! The settings of a script, kept beside the changes: in a text, in a trial, in a variant.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::Folder;
use kassets_core::changes::text::{self, At, MOST_BYTES, TextError, Unknown};
use kassets_core::changes::{
    Changes, Choices, Given, MOST_CHOICES, Setting, Settings, Share, Target, Trial,
};
use kassets_core::trials::Trials;
use kassets_core::variants::{VARIANTS, Variant, Variants};

/// The settings of a script, in its order.
const ORDER: [&str; 5] = ["width", "height", "arms", "base", "boards"];

fn number(value: f64) -> Given {
    Given::Number(value)
}

fn word(value: &str) -> Given {
    Given::Word(value.into())
}

fn choices<const N: usize>(all: [(&str, Given); N]) -> Choices {
    let mut choices = Choices::default();
    for (name, value) in all {
        choices.put(name, Some(value), &ORDER);
    }
    choices
}

fn with<const N: usize>(all: [(&str, Given); N]) -> Changes {
    let mut changes = Changes::default();
    changes.put_choices(choices(all));
    changes
}

fn rougher(mut changes: Changes) -> Changes {
    let rough = Setting::Roughness(kassets_core::changes::Said::To(Share::new(0.5).unwrap()));
    changes.put(Target::Model, Settings::default().with(rough));
    changes
}

fn names(changes: &Changes) -> Vec<&str> {
    changes.choices().iter().map(|(name, _)| name).collect()
}

fn read(text: &str) -> text::Read {
    common::keep_as_seed(Path::new("seed.changes"), text.as_bytes());
    text::read(text).unwrap()
}

#[test]
fn the_settings_are_written_as_a_person_does() {
    let all = with([
        ("boards", number(5.0)),
        ("base", word("four legs")),
        ("width", number(0.45)),
        ("arms", Given::Switch(false)),
    ]);
    let text = text::write(&rougher(all.clone()), &Unknown::default()).unwrap();
    let wanted = "version = 1

[settings]
width = 0.45
arms = false
base = \"four legs\"
boards = 5

[[change]]
on = \"model\"
roughness = 0.5
";
    assert_eq!(text, wanted);
    let read = read(&text);
    assert_eq!((&read.changes, &read.wrong[..]), (&rougher(all), &[][..]));
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);

    // Without a setting, the text is the one of before.
    let text = text::write(&rougher(Changes::default()), &Unknown::default()).unwrap();
    assert!(!text.contains("settings"), "{text}");
}

#[test]
fn a_setting_that_changes_is_one_line() {
    // By hand: another order, digits nobody would write, comments, and things not known.
    let by_hand = "version = 1

# Seen with the client.
[settings]
boards   = 6 # not one less
later = { from = 1 }
colour = \"red\"
width = 0.450
day = 2026-12-24

[later]
x = 1
";
    let read = read(by_hand);
    assert_eq!(names(&read.changes), ["boards", "colour", "width"]);
    let at = |name: &str| At::Setting(name.into());
    let wrong: Vec<At> = read.wrong.iter().map(|it| it.at.clone()).collect();
    assert_eq!(wrong, [at("later"), at("day")]);
    assert_eq!(
        text::write(&read.changes, &read.unknown).unwrap(),
        by_hand,
        "nothing was changed"
    );

    let written = |name: &str, value: Option<Given>| {
        let mut trial = Trial::new(read.changes.clone());
        trial.choose(name, value, &ORDER);
        text::write(trial.changes(), &read.unknown).unwrap()
    };
    let six = "boards   = 6 # not one less\n";
    let of = |new: &str| by_hand.replace(six, new);
    assert_eq!(
        written("boards", Some(number(7.0))),
        of("boards   = 7 # not one less\n")
    );
    assert_eq!(written("boards", None), of(""));
    // A new one goes after the one it follows in the script, and the others do not move.
    assert_eq!(
        written("height", Some(number(1.25))),
        by_hand.replace("width = 0.450\n", "width = 0.450\nheight = 1.25\n")
    );
    // What was not understood is replaced once it is chosen.
    let day = written("day", Some(Given::Switch(true)));
    assert_eq!(day, by_hand.replace("2026-12-24", "true"));
}

#[test]
fn the_settings_are_read_however_they_are_written() {
    for (text, wanted) in [
        (
            "settings = { width = 1, arms = false }\n",
            "settings = { width = 1, height = 2, arms = false }\n",
        ),
        (
            "settings.width = 1\nsettings.arms = false\n",
            "settings.width = 1\nsettings.height = 2\nsettings.arms = false\n",
        ),
    ] {
        let read = read(text);
        assert_eq!(
            read.changes,
            with([("width", number(1.0)), ("arms", Given::Switch(false))]),
            "{text}"
        );
        let mut trial = Trial::new(read.changes.clone());
        trial.choose("height", Some(number(2.0)), &ORDER);
        let new = text::write(trial.changes(), &read.unknown).unwrap();
        assert_eq!(new, format!("version = 1\n{wanted}"));
        trial.all_as_opened();
        let new = text::write(trial.changes(), &read.unknown).unwrap();
        assert_eq!(new, "version = 1\n");
    }
}

#[test]
fn settings_made_for_harm_are_bounded_and_said() {
    let million = format!("[settings]\n{}", "a=1\n".repeat(3_000_000));
    assert_eq!(text::read(&million).unwrap_err(), TextError::TooLarge);
    let mut many = "[settings]\n".to_owned();
    for index in 0..500_000 {
        writeln!(many, "s{index}=1").unwrap();
    }
    assert!(many.len() < MOST_BYTES);
    let read_many = text::read(&many).unwrap();
    assert_eq!(read_many.changes.choices().len(), MOST_CHOICES);
    assert_eq!(read_many.wrong.len(), 1);
    assert_eq!(read_many.wrong[0].at, At::Settings);
    // Those that are not looked at stay.
    let mut trial = Trial::new(read_many.changes);
    trial.choose("s7", None, &[]);
    let written = text::write(trial.changes(), &read_many.unknown).unwrap();
    assert_eq!(
        written,
        format!("version = 1\n{many}").replace("s7=1\n", "")
    );

    // Twice the same key, and what is no table: the text is refused, as any that is no TOML.
    for text in [
        "[settings]\nwidth = 1\nwidth = 2\n",
        "settings = 5\n",
        "[[settings]]\nwidth = 1\n",
    ] {
        let error = text::read(text).unwrap_err();
        assert!(matches!(error, TextError::NotUnderstood(_)), "{error}");
    }

    let long = "w".repeat(1_000);
    for line in [
        "width = nan",
        "width = -inf",
        "width = [1, 2]",
        "width = { x = 1 }",
        "width = \"\"",
        "width = \"two\\nlines\"",
        "\"two\\nlines\" = 1",
        "\"\\u001b[31m\" = 1",
        "\"\" = 1",
        "2nd = 1",
        "\"back height\" = 1",
        &format!("width = '{long}'"),
        &format!("{long} = 1"),
    ] {
        let text = format!("version = 1\n\n[settings]\n{line}\n");
        let read = read(&text);
        assert!(read.changes.is_empty(), "{line}");
        let [wrong] = &read.wrong[..] else {
            panic!("{line}: {:?}", read.wrong);
        };
        let said = wrong.to_string();
        assert!(
            said.len() < 300 && !said.contains(char::is_control),
            "{said}"
        );
        assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);
    }

    // Nothing of that comes from here either.
    let mut none = Choices::default();
    for (name, value) in [
        ("back height", number(1.0)),
        ("width", number(f64::NAN)),
        ("width", word("two\nlines")),
    ] {
        none.put(name, Some(value), &ORDER);
    }
    assert!(none.is_empty());
}

#[test]
fn a_gesture_on_a_setting_is_one_step() {
    let mut trial = Trial::default();
    trial.begin();
    for step in 1..=10 {
        trial.choose("width", Some(number(f64::from(step) / 10.0)), &ORDER);
    }
    trial.end();
    trial.choose("arms", Some(Given::Switch(false)), &ORDER);
    let both = with([("width", number(1.0)), ("arms", Given::Switch(false))]);
    assert_eq!(trial.changes(), &both);

    // What changes nothing is no step.
    trial.choose("arms", Some(Given::Switch(false)), &ORDER);
    trial.begin();
    trial.choose("arms", None, &ORDER);
    trial.choose("arms", Some(Given::Switch(false)), &ORDER);
    trial.end();
    assert!(trial.undo());
    assert_eq!(trial.changes(), &with([("width", number(1.0))]));
    assert!(trial.undo());
    assert!(trial.changes().is_empty() && !trial.can_undo());
    assert!(trial.redo() && trial.redo() && !trial.can_redo());
    assert_eq!(trial.changes(), &both);

    // One that is given up, and all that goes at once.
    trial.begin();
    trial.choose("base", Some(word("legs")), &ORDER);
    trial.give_up();
    assert_eq!(trial.changes(), &both);
    trial.all_as_opened();
    assert!(trial.changes().is_empty() && trial.undo());
    assert_eq!(names(trial.changes()), ["width", "arms"]);
    let kept = with([("boards", number(3.0))]);
    trial.all_as(&kept);
    assert_eq!(trial.changes(), &kept);
    assert!(trial.undo());
    assert_eq!(trial.changes(), &both);
}

/// A project with a script, and a state folder beside it.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        fs::create_dir(home.0.path().join("project")).unwrap();
        fs::write(home.model(), "return ka.model({})").unwrap();
        home
    }

    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn model(&self) -> PathBuf {
        self.path("project/shelf.kasset")
    }

    fn folder(&self) -> Folder {
        Folder::open(&self.path("project")).unwrap()
    }

    fn variants(&self) -> Variants {
        Variants::of(&self.folder()).unwrap()
    }

    fn file(&self, variant: &Variant) -> PathBuf {
        self.path(&format!("project/{VARIANTS}/{}.toml", variant.file))
    }

    fn trials(&self) -> Trials {
        Trials::beside(&self.path("state/kassets/state.toml"))
    }

    /// The files of the trials.
    fn tried(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.path("state/kassets/trials")) else {
            return Vec::new();
        };
        let paths = entries.map(|entry| entry.unwrap().path());
        paths
            .filter(|path| path.extension().is_some_and(|it| it == "toml"))
            .collect()
    }
}

#[test]
fn a_variant_keeps_the_settings_and_takes_them_back() {
    let home = Home::new();
    let variants = home.variants();
    let low = with([("height", number(0.6)), ("boards", number(3.0))]);
    let kept = variants.keep(&home.model(), "Low", &low).unwrap();
    let text = fs::read_to_string(home.file(&kept)).unwrap();
    assert!(
        text.ends_with("\n\n[settings]\nheight = 0.6\nboards = 3\n"),
        "{text}"
    );
    assert_eq!(variants.open(&kept.file).unwrap().changes, low);
    let listed = variants.list().unwrap();
    assert_eq!((listed.variants.len(), listed.unread.len()), (1, 0));

    // The same settings in another order are no change, and nothing is written.
    let same = variants.keep_over(&kept, &{
        let mut other = Choices::default();
        other.put("boards", Some(number(3.0)), &[]);
        other.put("height", Some(number(0.6)), &[]);
        let mut changes = Changes::default();
        changes.put_choices(other);
        changes
    });
    assert!(same.unwrap().is_as(&kept));

    // One setting is another version of the file, and the first comes back to the byte.
    let lower = with([("height", number(0.5)), ("boards", number(3.0))]);
    let over = variants.keep_over(&kept, &lower).unwrap();
    let new = fs::read_to_string(home.file(&kept)).unwrap();
    assert_eq!(new, text.replace("0.6", "0.5"));
    let undone = variants.take_back_kept(&over, Some(&kept), &[]);
    undone.unwrap();
    assert_eq!(fs::read_to_string(home.file(&kept)).unwrap(), text);

    // What is not understood goes with it in a new one.
    fs::write(home.file(&kept), format!("{text}later = [1, 2]\n")).unwrap();
    let read = variants.open(&kept.file).unwrap();
    let new = variants.keep_as_new(&read, "New", &lower).unwrap();
    let text = fs::read_to_string(home.file(&new)).unwrap();
    assert!(text.ends_with("boards = 3\nlater = [1, 2]\n"), "{text}");
}

#[test]
fn a_trial_keeps_the_settings_that_are_tried() {
    let home = Home::new();
    let (folder, trials) = (home.folder(), home.trials());
    let low = with([("height", number(0.6))]);
    let opened = trials.open(&folder, &home.model()).unwrap();
    opened.file.give(low.clone());
    opened.file.write().unwrap();
    let again = trials.open(&folder, &home.model()).unwrap();
    assert_eq!((&again.changes, again.wrong.len()), (&low, 0));
    // As the script says: nothing is tried.
    again.file.give(Changes::default());
    again.file.write().unwrap();
    assert!(home.tried().is_empty());

    // On a variant: a setting that somebody else changes in it is a change of it, but its place is
    // not.
    let variants = home.variants();
    let all = [("height", number(0.6)), ("boards", number(3.0))];
    let kept = variants.keep(&home.model(), "Low", &with(all)).unwrap();
    let opened = trials.open_on(&folder, &kept).unwrap();
    opened.file.give(low.clone());
    opened.file.write().unwrap();
    let text = fs::read_to_string(home.file(&kept)).unwrap();
    let (height, boards) = ("height = 0.6\n", "boards = 3\n");
    let turned = text.replace(&format!("{height}{boards}"), &format!("{boards}{height}"));
    assert_ne!(turned, text);
    for (text, has_moved) in [
        (turned, false),
        (text.replace(boards, "boards = 4\n"), true),
    ] {
        fs::write(home.file(&kept), text).unwrap();
        let variant = variants.open(&kept.file).unwrap();
        let opened = trials.open_on(&folder, &variant).unwrap();
        assert_eq!((&opened.changes, opened.has_moved), (&low, has_moved));
    }

    // Kept over: the trial says what the variant does, and goes.
    let variant = variants.open(&kept.file).unwrap();
    let opened = trials.open_on(&folder, &variant).unwrap();
    let kept = variants.keep_over(&variant, &low).unwrap();
    opened.file.stands_on(&kept);
    opened.file.give(low);
    opened.file.write().unwrap();
    assert!(home.tried().is_empty());
}
