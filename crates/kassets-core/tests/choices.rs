//! The settings of a script, kept beside the changes: in a text, in a trial, in a variant.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kassets_core::Folder;
use kassets_core::changes::text::{self, At, MOST_BYTES, TextError, Unknown};
use kassets_core::changes::{
    Changes, Choices, Given, MOST_CHOICES, MOST_PLACED, PieceTried, Setting, Settings, Share,
    Target, Trial, TriedVariant,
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

const LAMP: &str = "yard/lamp_2";

/// The same changes, with these settings tried on a piece.
fn on_piece<const N: usize>(mut changes: Changes, key: &str, all: [(&str, Given); N]) -> Changes {
    changes.put_placed(key, choices(all).into());
    changes
}

/// The same with this variant tried on it too.
fn worn_by<const N: usize>(key: &str, variant: TriedVariant, all: [(&str, Given); N]) -> Changes {
    let mut changes = Changes::default();
    let settings = choices(all);
    changes.put_placed(key, PieceTried { settings, variant });
    changes
}

fn worn() -> TriedVariant {
    TriedVariant::Named("worn-2k4p".into())
}

fn read_trial(text: &str) -> text::Read {
    common::keep_as_seed(Path::new("seed.changes"), text.as_bytes());
    text::read_trial(text).unwrap()
}

#[test]
fn a_gesture_on_a_piece_is_one_step() {
    let mut trial = Trial::default();
    trial.choose("width", Some(number(2.0)), &ORDER);
    trial.begin();
    for step in 1..=10 {
        trial.choose_placed(LAMP, "height", Some(number(f64::from(step))), &ORDER);
    }
    trial.end();
    trial.choose_placed("yard/lamp_3", "arms", Some(Given::Switch(false)), &ORDER);
    let one = on_piece(
        with([("width", number(2.0))]),
        LAMP,
        [("height", number(10.0))],
    );
    let both = on_piece(one.clone(), "yard/lamp_3", [("arms", Given::Switch(false))]);
    assert_eq!(trial.changes(), &both);
    assert_ne!(one, both);
    assert_eq!(both.without_placed(), with([("width", number(2.0))]));

    // What changes nothing is no step.
    trial.choose_placed(LAMP, "height", Some(number(10.0)), &ORDER);
    assert!(trial.undo());
    assert_eq!(trial.changes(), &one);
    assert!(trial.undo() && trial.changes().placed().is_empty());
    assert!(trial.redo() && trial.redo() && !trial.can_redo());
    assert_eq!(trial.changes(), &both);

    // One that is given up, one piece that is let go of, and all that goes at once.
    trial.begin();
    trial.choose_placed(LAMP, "height", None, &ORDER);
    trial.give_up();
    assert_eq!(trial.changes(), &both);
    trial.leave_placed("yard/lamp_3");
    assert_eq!(trial.changes(), &one);
    trial.all_as_opened();
    assert!(trial.changes().is_empty() && trial.undo());
    assert_eq!(trial.changes(), &one);
    trial.all_as(&both);
    assert_eq!(trial.changes(), &both);
}

#[test]
fn the_text_of_a_trial_has_its_pieces() {
    let all = [("height", number(4.0)), ("arms", Given::Switch(false))];
    let tried = on_piece(rougher(with([("width", number(2.0))])), LAMP, all);
    let text = text::write(&tried, &Unknown::default()).unwrap();
    let expected = "\
version = 1

[settings]
width = 2

[[placed]]
key = \"yard/lamp_2\"
settings = { height = 4, arms = false }

[[change]]
on = \"model\"
roughness = 0.5
";
    assert_eq!(text, expected);
    let again = read_trial(&text);
    assert_eq!((&again.changes, again.wrong.len()), (&tried, 0));
    assert_eq!(text::write(&again.changes, &again.unknown).unwrap(), text);
    // Anywhere else it is not known: it is kept, and changes nothing.
    let other = read(&text);
    assert_eq!(other.changes, tried.without_placed());
    assert_eq!(text::write(&other.changes, &other.unknown).unwrap(), text);
}

#[test]
fn the_text_of_a_trial_has_the_variant_of_a_piece() {
    let mut tried = worn_by(LAMP, worn(), [("height", number(4.0))]);
    tried.put_placed("yard/lamp_3", TriedVariant::Without.into());
    let text = text::write(&tried, &Unknown::default()).unwrap();
    let expected = "\
version = 1

[[placed]]
key = \"yard/lamp_2\"
variant = \"worn-2k4p\"
settings = { height = 4 }

[[placed]]
key = \"yard/lamp_3\"
variant = false
";
    assert_eq!(text, expected);
    let again = read_trial(&text);
    assert_eq!((&again.changes, again.wrong.len()), (&tried, 0));
    assert_eq!(text::write(&again.changes, &again.unknown).unwrap(), text);

    // The one that the assembly gave says nothing, and the settings stay.
    let mut trial = Trial::new(again.changes.clone());
    trial.wear_placed(LAMP, TriedVariant::AsPlaced);
    trial.wear_placed("yard/lamp_3", TriedVariant::AsPlaced);
    let left = text::write(trial.changes(), &again.unknown).unwrap();
    let alone = on_piece(Changes::default(), LAMP, [("height", number(4.0))]);
    assert_eq!(left, text::write(&alone, &Unknown::default()).unwrap());

    // A variant called "false" is one, and what is no name is said and kept.
    let [longest, too_long] = [255, 256].map(|bytes| "n".repeat(bytes));
    let [as_long, longer] = [&longest, &too_long].map(|name| format!("\"{name}\""));
    for (written, variant, wrong) in [
        ("\"false\"", TriedVariant::Named("false".into()), 0),
        (&*as_long, TriedVariant::Named(longest), 0),
        // No file has such a name.
        (&*longer, TriedVariant::AsPlaced, 1),
        ("\"worn\\n2k4p\"", TriedVariant::AsPlaced, 1),
        ("true", TriedVariant::AsPlaced, 1),
        ("\"\"", TriedVariant::AsPlaced, 1),
        ("3", TriedVariant::AsPlaced, 1),
    ] {
        let text = expected.replace("\"worn-2k4p\"", written);
        let read = read_trial(&text);
        let piece = &read.changes.placed()[LAMP];
        assert_eq!(
            (&piece.variant, read.wrong.len()),
            (&variant, wrong),
            "{written}"
        );
        assert_eq!(piece.settings, choices([("height", number(4.0))]));
        assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);
    }
}

#[test]
fn another_variant_on_a_piece_is_one_step_with_its_settings() {
    let mut trial = Trial::default();
    trial.choose_placed(LAMP, "height", Some(number(4.0)), &ORDER);
    trial.wear_placed(LAMP, worn());
    let both = worn_by(LAMP, worn(), [("height", number(4.0))]);
    assert_eq!(trial.changes(), &both);
    // The same one again is no step.
    trial.wear_placed(LAMP, worn());
    assert!(trial.undo());
    let alone = on_piece(Changes::default(), LAMP, [("height", number(4.0))]);
    assert_eq!(trial.changes(), &alone);
    assert!(trial.redo());
    trial.leave_placed(LAMP);
    assert!(trial.changes().is_empty() && trial.undo());
    assert_eq!(trial.changes(), &both);
    // No variant keeps it.
    assert!(both.without_placed().is_empty());
}

#[test]
fn what_is_not_understood_of_a_piece_stays_in_the_trial() {
    let text = "\
version = 1

# The one by the door.
[[placed]]
key = \"yard/lamp_2\"
variant = \"worn-2k4p\"
settings = { height = 4, \"no name\" = 1 }

[[placed]]
key = \"yard/lamp_4\"
variant = \"worn-2k4p\"

[[placed]]
settings = { height = 5 }

[[placed]]
key = \"yard/lamp_2\"
settings = { height = 6 }

[[placed]]
key = \"yard/lamp_5\"
settings = 3
";
    let read = read_trial(text);
    let mut expected = worn_by(LAMP, worn(), [("height", number(4.0))]);
    expected.put_placed("yard/lamp_4", worn().into());
    assert_eq!(read.changes, expected);
    let at: Vec<At> = read.wrong.iter().map(|wrong| wrong.at.clone()).collect();
    let name = At::Setting("no name".into());
    assert_eq!(at, [name, At::Piece(3), At::Piece(4), At::Piece(5)]);
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);

    // Another value is one word of the file, and one that is given back leaves what is not known.
    let mut higher = worn_by(LAMP, worn(), [("height", number(5.5))]);
    higher.put_placed("yard/lamp_4", worn().into());
    let written = text::write(&higher, &read.unknown).unwrap();
    assert_eq!(written, text.replace("{ height = 4,", "{ height = 5.5,"));
    let left = text::write(&Changes::default(), &read.unknown).unwrap();
    for kept in [
        "# The one by the door.",
        "\"no name\" = 1",
        "height = 5",
        "settings = 3",
    ] {
        assert!(left.contains(kept), "{kept}: {left}");
    }
    assert!(!left.contains("height = 4"), "{left}");
    assert!(!left.contains("worn-2k4p"), "{left}");

    // What is no list is not guessed: the file is set aside as it is.
    let no_list = text::read_trial("version = 1\nplaced = 3\n");
    assert!(matches!(no_list, Err(TextError::NotUnderstood(_))));
}

#[test]
fn no_variant_keeps_what_is_tried_on_a_piece() {
    let home = Home::new();
    let variants = home.variants();
    let low = with([("height", number(0.6))]);
    let tried = on_piece(low.clone(), LAMP, [("height", number(4.0))]);
    let text = |variant: &Variant| fs::read_to_string(home.file(variant)).unwrap();

    let kept = variants.keep(&home.model(), "Low", &tried).unwrap();
    assert_eq!(kept.changes, low);
    assert!(!text(&kept).contains("placed"), "{}", text(&kept));
    // The same variant with a piece that is tried is the same: nothing is written.
    assert!(variants.keep_over(&kept, &tried).unwrap().is_as(&kept));
    let number_before = kept.number.clone();

    // Written by hand, it is kept to the letter and changes nothing, in a copy too.
    let by_hand = "\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { height = 9 } # Mine.\n";
    fs::write(home.file(&kept), format!("{}{by_hand}", text(&kept))).unwrap();
    let read = variants.open(&kept.file).unwrap();
    assert_eq!((&read.changes, read.wrong.len()), (&low, 0));
    assert_eq!(read.number, number_before);
    let lower = on_piece(
        with([("height", number(0.5))]),
        LAMP,
        [("height", number(4.0))],
    );
    let over = variants.keep_over(&read, &lower).unwrap();
    let new = variants.keep_as_new(&over, "New", &lower).unwrap();
    for kept in [&over, &new] {
        assert!(text(kept).contains(by_hand), "{}", text(kept));
        assert_eq!(kept.changes, lower.without_placed());
    }
}

#[test]
fn a_trial_goes_on_with_its_pieces() {
    let home = Home::new();
    let (folder, trials, variants) = (home.folder(), home.trials(), home.variants());
    let low = with([("height", number(0.6))]);
    let kept = variants.keep(&home.model(), "Low", &low).unwrap();
    let tried = on_piece(low.clone(), LAMP, [("height", number(4.0))]);
    let opened = trials.open_on(&folder, &kept).unwrap();
    opened.file.give(tried.clone());
    opened.file.write().unwrap();
    let again = trials.open_on(&folder, &kept).unwrap();
    assert_eq!((&again.changes, again.has_moved), (&tried, false));

    // The rest is kept over: the piece is still tried, on what the variant says now.
    let lower = on_piece(
        with([("height", number(0.5))]),
        LAMP,
        [("height", number(4.0))],
    );
    let kept = variants.keep_over(&kept, &lower).unwrap();
    again.file.stands_on(&kept);
    again.file.give(lower.clone());
    again.file.write().unwrap();
    let after = trials.open_on(&folder, &kept).unwrap();
    assert_eq!((&after.changes, after.has_moved), (&lower, false));
    // Let go of, nothing is left to try.
    after.file.give(kept.changes.clone());
    after.file.write().unwrap();
    assert!(home.tried().is_empty());
}

#[test]
fn a_piece_that_is_let_go_of_does_not_come_back_from_another_table() {
    let text = "\
version = 1

[[placed]]
key = \"yard/lamp_2\"
settings = { height = 4 }

[[placed]]
key = \"yard/lamp_2\"
settings = { height = 6 }

[[placed]]
key = \"yard/lamp_3\"
settings = { height = 5 }
";
    let read = read_trial(text);
    assert_eq!(read.wrong.len(), 1);
    // As long as the first is tried, the second is kept, and changes nothing.
    let written = text::write(&read.changes, &read.unknown).unwrap();
    assert!(written.contains("height = 6"), "{written}");
    let mut trial = Trial::new(read.changes.clone());
    trial.leave_placed(LAMP);
    let left = text::write(trial.changes(), &read.unknown).unwrap();
    assert!(!left.contains("lamp_2"), "{left}");
    let again = read_trial(&left);
    assert_eq!((&again.changes, again.wrong.len()), (trial.changes(), 0));

    // One whose first table says nothing that is known was never tried: nobody let go of it.
    let text = text.replacen("settings = { height = 4 }", "note = \"by the door\"", 1);
    let read = read_trial(&text);
    assert!(read.changes.placed().get(LAMP).is_none());
    let written = text::write(&read.changes, &read.unknown).unwrap();
    assert!(written.contains("height = 6"), "{written}");
}

#[test]
fn past_the_most_pieces_a_new_one_is_refused_and_none_is_lost() {
    let key = |rank: usize| format!("yard/lamp_{rank:04}");
    let mut text = "version = 1\n".to_owned();
    for rank in 0..=MOST_PLACED {
        write!(
            text,
            "\n[[placed]]\nkey = \"{}\"\nsettings = {{ height = 4 }}\n",
            key(rank)
        )
        .unwrap();
    }
    // In the text: the last one is said, and stays.
    let read = text::read_trial(&text).unwrap();
    assert_eq!(read.changes.placed().len(), MOST_PLACED);
    let at: Vec<&At> = read.wrong.iter().map(|wrong| &wrong.at).collect();
    assert_eq!(at, [&At::Piece(MOST_PLACED + 1)]);
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);

    // By hand: one more changes nothing, and is no step. Those that are there still change.
    let mut trial = Trial::new(read.changes.clone());
    let more = key(MOST_PLACED);
    assert!(!trial.changes().has_room_for(&more) && trial.changes().has_room_for(&key(7)));
    trial.choose_placed(&more, "height", Some(number(5.0)), &ORDER);
    assert!(!trial.can_undo());
    trial.choose_placed(&key(7), "height", Some(number(5.0)), &ORDER);
    assert!(trial.undo());

    // What takes the place of another one comes back whole, whichever is first by its key.
    trial.begin();
    trial.leave_placed(&key(0));
    trial.choose_placed(&more, "height", Some(number(5.0)), &ORDER);
    trial.end();
    let after = trial.changes().clone();
    assert!(after.placed().contains_key(&more));
    assert!(trial.undo());
    assert_eq!(trial.changes(), &read.changes);
    assert!(trial.redo());
    assert_eq!(trial.changes(), &after);
    trial.begin();
    trial.leave_placed(&more);
    trial.choose_placed(&key(0), "height", Some(number(5.0)), &ORDER);
    trial.give_up();
    assert_eq!(trial.changes(), &after);
}

#[test]
fn a_piece_goes_from_one_trial_to_another_without_a_step() {
    let mut trial = Trial::default();
    trial.choose("width", Some(number(2.0)), &ORDER);
    trial.choose_placed(LAMP, "height", Some(number(4.0)), &ORDER);
    trial.bring_placed("yard/lamp_3", choices([("height", number(5.0))]).into());
    trial.bring_placed(LAMP, PieceTried::default());
    let wide = with([("width", number(2.0))]);
    let tried = on_piece(wide, "yard/lamp_3", [("height", number(5.0))]);
    assert_eq!(trial.changes(), &tried);
    // Only the width was a gesture here.
    assert!(trial.undo() && !trial.can_undo());
    let left = on_piece(Changes::default(), "yard/lamp_3", [("height", number(5.0))]);
    assert_eq!(trial.changes(), &left);
}

#[test]
fn a_variant_that_is_taken_is_not_asked_again_for_a_piece() {
    let home = Home::new();
    let (folder, trials, variants) = (home.folder(), home.trials(), home.variants());
    let on_lamp = |height: f64| {
        let changes = with([("height", number(height))]);
        on_piece(changes, LAMP, [("height", number(4.0))])
    };
    let kept = variants.keep(&home.model(), "Low", &on_lamp(0.6)).unwrap();
    let opened = trials.open_on(&folder, &kept).unwrap();
    opened.file.give(on_lamp(0.7));
    opened.file.write().unwrap();
    let theirs = variants.keep_over(&kept, &on_lamp(0.5)).unwrap();
    let opened = trials.open_on(&folder, &theirs).unwrap();
    assert!(opened.has_moved);

    // Taken, with the piece; then something else is tried on it.
    for tried in [on_lamp(0.5), on_lamp(0.4)] {
        opened.file.stands_on(&theirs);
        opened.file.give(tried.clone());
        opened.file.write().unwrap();
        let again = trials.open_on(&folder, &theirs).unwrap();
        assert_eq!((&again.changes, again.has_moved), (&tried, false));
    }
}

#[test]
fn a_variant_changed_under_single_pieces_is_seen_as_it_is() {
    let home = Home::new();
    let (folder, trials, variants) = (home.folder(), home.trials(), home.variants());
    let low = with([("height", number(0.6))]);
    let kept = variants.keep(&home.model(), "Low", &low).unwrap();
    let lamp = |changes: &Changes| on_piece(changes.clone(), LAMP, [("height", number(4.0))]);
    let opened = trials.open_on(&folder, &kept).unwrap();
    opened.file.give(lamp(&low));
    opened.file.write().unwrap();
    let text = || fs::read_to_string(&home.tried()[0]).unwrap();
    let before = text();

    // Nobody tried the old height: only the piece is still tried, and nothing is asked.
    let theirs = with([("height", number(0.5)), ("boards", number(3.0))]);
    let kept = variants.keep_over(&kept, &theirs).unwrap();
    let opened = trials.open_on(&folder, &kept).unwrap();
    assert_eq!((&opened.changes, opened.has_moved), (&lamp(&theirs), false));
    // To read it writes nothing.
    assert_eq!(text(), before);

    // With something else that is tried, it is asked, and all of it is there.
    let tried = lamp(&rougher(theirs.clone()));
    opened.file.stands_on(&kept);
    opened.file.give(tried.clone());
    opened.file.write().unwrap();
    let other = variants.keep_over(&kept, &low).unwrap();
    let opened = trials.open_on(&folder, &other).unwrap();
    assert_eq!((&opened.changes, opened.has_moved), (&tried, true));

    // The same on both sides, but for the piece: nothing is left to ask.
    let same = variants.keep_over(&other, &rougher(theirs)).unwrap();
    let opened = trials.open_on(&folder, &same).unwrap();
    assert_eq!((&opened.changes, opened.has_moved), (&tried, false));
}

#[test]
fn a_text_of_places_is_a_step_among_the_others() {
    let texts = ["a", "b", "c", "d"].map(Arc::<str>::from);
    let [a, b, c, d] = &texts;
    let mut trial = Trial::default();
    trial.place(a, b, false);
    trial.choose("width", Some(Given::Number(0.5)), &["width"]);
    trial.place(b, c, false);
    // A key that is held goes on.
    trial.place(c, d, true);
    // Nothing is no step.
    trial.place(d, d, false);
    assert_eq!(trial.text_after(true), Some(b));
    assert!(trial.undo());
    assert_eq!(trial.text_after(false), Some(d));
    // The setting comes between the two, and holds no text.
    assert_eq!(trial.text_after(true), None);
    assert!(trial.undo() && trial.changes().is_empty());
    assert_eq!(trial.text_after(true), Some(a));
    assert!(trial.redo() && trial.redo());
    assert_eq!(trial.text_after(true), Some(b));

    // The text is the one that they lead to: all stay.
    trial.follow_text(d);
    assert_eq!(trial.text_after(true), Some(b));
    // Something else wrote it: what they would bring back is not there any more.
    trial.follow_text(&Arc::from("e"));
    assert_eq!(trial.text_after(true), None);
    assert!(trial.undo() && !trial.can_undo());
}

#[test]
fn a_move_after_a_keep_is_a_step_of_its_own() {
    let texts = ["a", "b", "c", "d"].map(Arc::<str>::from);
    let [a, b, c, d] = &texts;
    let mut trial = Trial::default();
    let high = Some(Given::Number(4.0));
    trial.choose_placed("yard/lamp_2", "high", high, &["high"]);
    let tried = trial.changes().clone();
    trial.keep_placed("yard/lamp_2", a, b);
    // The key was held before it: what it does now is after.
    trial.place(b, c, true);
    trial.place(c, d, true);
    assert_eq!(trial.text_after(true), Some(b));
    assert!(trial.undo() && trial.changes().is_empty());
    assert_eq!(trial.text_after(true), Some(a));
    assert!(trial.undo());
    assert_eq!(trial.changes(), &tried);
}

#[test]
fn a_gesture_that_ends_where_it_began_is_no_step() {
    let texts = ["a", "b", "c"].map(Arc::<str>::from);
    let [a, b, c] = &texts;
    let mut trial = Trial::default();
    trial.place(a, b, false);
    // A key that is held goes all the way round.
    trial.place(b, c, false);
    trial.place(c, b, true);
    assert_eq!(trial.text_after(true), Some(a));
    // It is held still: that is one more gesture, and none of the one before.
    trial.place(b, c, true);
    trial.place(c, a, true);
    assert_eq!(trial.text_after(true), Some(b));
    assert!(trial.undo() && trial.undo() && !trial.can_undo());

    // Pressed again, it is one step from its first time on.
    trial.place(a, b, false);
    trial.place(b, a, true);
    trial.place(a, b, false);
    trial.place(b, c, true);
    assert_eq!(trial.text_after(true), Some(a));
}

/// A text of places, with these turns of pieces by their keys.
fn places(turns: &[(&str, u32)]) -> Arc<str> {
    let mut text = "version = 1\n".to_owned();
    for (key, turn) in turns {
        write!(text, "\n[[placed]]\nkey = \"yard/{key}\"\nturn = {turn}\n").unwrap();
    }
    text.into()
}

#[test]
fn an_undo_after_a_join_has_what_the_other_tool_wrote() {
    let base = places(&[]);
    let (one, two) = (places(&[("a", 1)]), places(&[("a", 1), ("b", 1)]));
    let disk = places(&[("z", 1)]);
    let both = places(&[("a", 1), ("b", 1), ("z", 1)]);
    let mut trial = Trial::default();
    trial.place(&base, &one, false);
    trial.place(&one, &two, false);
    trial.join([&two, &both], [&base, &disk], &[]);
    assert_eq!(trial.text(), Some(&both));

    // One undo is one gesture of the hand.
    assert!(trial.undo());
    assert_eq!(trial.text(), Some(&places(&[("a", 1), ("z", 1)])));
    assert!(trial.undo() && !trial.can_undo());
    assert_eq!((trial.text(), trial.over()), (Some(&disk), None));
    assert!(trial.redo() && trial.redo());
    assert_eq!(trial.text(), Some(&both));

    // A gesture that goes on is another one since, and another file is joined too.
    let more = places(&[("a", 1), ("b", 2), ("z", 1)]);
    trial.place(&both, &more, true);
    let later = places(&[("y", 1), ("z", 1)]);
    let all = places(&[("a", 1), ("b", 2), ("y", 1), ("z", 1)]);
    trial.join([&more, &all], [&disk, &later], &[]);
    assert!(trial.undo());
    let before = places(&[("a", 1), ("b", 1), ("y", 1), ("z", 1)]);
    assert_eq!(trial.text(), Some(&before));
    assert!(trial.undo() && trial.undo() && !trial.can_undo());
    assert_eq!(trial.text(), Some(&later));

    // Something else has the text: nothing of before is given back.
    trial.follow_text(&base);
    assert!(!trial.can_undo() && !trial.can_redo());
}

#[test]
fn an_undo_that_leads_to_a_piece_that_both_changed_is_over_the_older_file() {
    let base = places(&[("a", 1)]);
    let turned = places(&[("a", 2)]);
    let disk = places(&[("a", 3), ("z", 1)]);
    let start = |kept: &[String]| {
        let mut trial = Trial::default();
        trial.place(&base, &turned, false);
        // It is back where it was, by another gesture: nothing is asked then.
        trial.place(&turned, &base, false);
        trial.join([&base, &disk], [&base, &disk], kept);
        assert!(trial.undo());
        trial
    };
    let mut trial = start(&[]);
    assert_eq!((trial.text(), trial.over()), (Some(&turned), Some(&base)));
    // The other way, it is joined anew by whoever has the files.
    assert!(trial.redo());
    assert_eq!((trial.text(), trial.over()), (Some(&base), None));

    // What a person chose is not asked again.
    let trial = start(&["yard/a".to_owned()]);
    let mine = places(&[("a", 2), ("z", 1)]);
    assert_eq!((trial.text(), trial.over()), (Some(&mine), None));
}
