//! What a variant and a trial keep of the settings of a script, and what becomes of it when the
//! script or its settings change.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::slice;

use common::Project;
use kassets_core::changes::{
    Changes, Choices, Giving, Lost, Places, Setting, Settings, Share, Target, Trial, lost_but,
};
use kassets_core::trials::Trials;
use kassets_core::variants::{VARIANTS, Variant, Variants};
use kassets_script::{Asked, Given, Made, Sleeping, Stop, choose, choose_placed};

const BENCH: &str = "bench.kasset";

const SCRIPT: &str = r##"
local wood = ka.material("wood", { tint = "#cdb48a" })
local leather = ka.material("leather", { tint = "#553322" })

return ka.model({
	version = 1,
	settings = {
		ka.length("width", 1.20, { min = 0.60, max = 2.00 }),
		ka.whole("boards", 4, { min = 2, max = 8 }),
		ka.angle("lean", 5, { min = 0, max = 20 }),
		ka.switch("arms", true),
		ka.switch("lamp", false),
		ka.choice("base", "legs", { "legs", "block" }),
	},
	make = function(s)
		local things = { ka.part("seat", { ka.box(s.width, 0.04, 0.4):paint(wood) }) }
		if s.arms then
			table.insert(things, ka.part("arm", { ka.box(0.05, 0.2, 0.4):paint(leather) }))
		end
		if s.lamp then
			table.insert(things, ka.part("lamp", { ka.box(0.1, 0.1, 0.1):paint(wood) }))
		end
		table.insert(things, ka.part(s.base, { ka.box(0.1, 0.4, 0.1):paint(wood) }))
		return ka.part("bench", things)
	end,
})
"##;

fn bench() -> Project {
    Project::new(&[(BENCH, SCRIPT)])
}

fn make(project: &Project, changes: &Changes) -> Made {
    let asked = Asked {
        kept: changes.choices().clone(),
        ..Asked::default()
    };
    let (made, _) = project.model_with(BENCH, &asked);
    made.unwrap_or_else(|error| panic!("{error}"))
}

fn value(made: &Made, name: &str) -> Given {
    let mut all = made.settings.iter();
    let chosen = all.find(|it| it.setting.name == name).unwrap();
    chosen.value.clone()
}

/// A trial of the bench with these settings, given as a window does.
fn tried<const N: usize>(made: &Made, all: [(&str, Given); N]) -> Trial {
    let mut trial = Trial::default();
    for (name, value) in all {
        assert!(choose(&mut trial, &made.settings, name, value), "{name}");
    }
    trial
}

fn object(path: &str) -> Target {
    Target::Object(path.into())
}

fn rough() -> Setting {
    Setting::Roughness(kassets_core::changes::Said::To(Share::new(0.25).unwrap()))
}

/// These changes, with something on the parts too.
fn worn(changes: &Changes, parts: &[&str]) -> Changes {
    let mut changes = changes.clone();
    for part in parts {
        changes.put(object(part), Settings::default().with(rough()));
    }
    changes
}

fn on(variants: &Variants, project: &Project, name: &str, changes: &Changes) -> Variant {
    let model = project.folder().root().join(BENCH);
    variants.keep(&model, name, changes).unwrap()
}

fn file_of(project: &Project, variant: &Variant) -> PathBuf {
    let file = format!("{VARIANTS}/{}.toml", variant.file);
    project.folder().root().join(file)
}

fn settings_in(file: &Path) -> String {
    let text = fs::read_to_string(file).unwrap();
    let (_, settings) = text.split_once("[settings]\n").unwrap_or_default();
    settings.to_owned()
}

/// What is told to be gone, for the model that is shown.
fn gone(sleeping: &mut Sleeping, project: &Project, shown: &Made, all: &[Changes]) -> Vec<Lost> {
    let places = Places::of(&shown.reading.model);
    let script = project.script(BENCH).unwrap();
    let stop = Stop::default();
    let known = sleeping.known_for(&script, &places, all, &project.limits, &stop);
    lost_but(&places, &known, &all.iter().collect::<Vec<_>>())
}

fn parts(lost: &[Lost]) -> Vec<&Target> {
    lost.iter().map(|it| &it.part).collect()
}

#[test]
fn a_variant_keeps_only_the_settings_that_differ() {
    let project = bench();
    let made = make(&project, &Changes::default());
    // From a slider, in another order than the script, and one that goes back to where it was.
    let mut trial = tried(
        &made,
        [
            ("base", Given::Word("block".into())),
            ("lean", Given::Number(12.5)),
            ("width", Given::Number(f64::from(0.95_f32))),
            ("boards", Given::Number(6.0)),
            ("arms", Given::Switch(true)),
            ("lean", Given::Number(5.0)),
        ],
    );
    let variants = Variants::of(&project.folder()).unwrap();
    let kept = on(&variants, &project, "Block", trial.changes());
    let file = file_of(&project, &kept);
    let text = "width = 0.95\nboards = 6\nbase = \"block\"\n";
    assert_eq!(settings_in(&file), text);

    // The model is made with them, and with the script for the rest.
    let read = variants.open(&kept.file).unwrap();
    let made = make(&project, &read.changes);
    assert_eq!(value(&made, "width"), Given::Number(0.95));
    assert_eq!(value(&made, "lean"), Given::Number(5.0));
    assert_eq!(made.unmet, []);

    // Beyond a limit by hand, it is the limit that is kept. A name the script does not have is not.
    assert!(choose(
        &mut trial,
        &made.settings,
        "width",
        Given::Number(9.0)
    ));
    assert!(!choose(
        &mut trial,
        &made.settings,
        "wdith",
        Given::Number(1.0)
    ));
    let width = trial.changes().choices().get("width");
    assert_eq!(width, Some(&Given::Number(2.0)));

    // The script changes its mind: what was not said follows it, and what was said stays, also when
    // the script comes to say the same.
    let script = SCRIPT.replace("\"lean\", 5", "\"lean\", 8");
    let script = script.replace("\"width\", 1.20", "\"width\", 0.95");
    project.write(BENCH, script.as_bytes());
    let made = make(&project, &read.changes);
    assert_eq!(value(&made, "lean"), Given::Number(8.0));
    assert_eq!(value(&made, "width"), Given::Number(0.95));
    let over = worn(&read.changes, &["bench/seat"]);
    variants.keep_over(&read, &over).unwrap();
    assert!(settings_in(&file).starts_with(text));
    // Until it is given that value by hand.
    let mut trial = Trial::new(over);
    choose(&mut trial, &made.settings, "width", Given::Number(0.95));
    assert_eq!(trial.changes().choices().get("width"), None);
}

#[test]
fn a_setting_the_script_lost_is_said_and_stays_in_the_file() {
    let project = bench();
    let variants = Variants::of(&project.folder()).unwrap();
    let kept = on(&variants, &project, "Red", &Changes::default());
    let file = file_of(&project, &kept);
    let by_hand = "colour = \"red\" # as the client asked\nwidht = 1.50\narms = false\n";
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{text}\n[settings]\n{by_hand}")).unwrap();

    let read = variants.open(&kept.file).unwrap();
    assert!(read.wrong.is_empty());
    let made = make(&project, &read.changes);
    let said: Vec<String> = made.unmet.iter().map(ToString::to_string).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with("there is no setting \"colour\""),
        "{said:?}"
    );
    assert_eq!(said[1], "there is no setting \"widht\": \"width\"?");
    assert!(made.unmet.iter().all(|it| it.used.is_none()));
    assert_eq!(value(&made, "arms"), Given::Switch(false));

    // Another setting is tried, and all is kept over: they are where they were, to the byte.
    let mut trial = Trial::new(read.changes.clone());
    choose(&mut trial, &made.settings, "boards", Given::Number(3.0));
    variants.keep_over(&read, trial.changes()).unwrap();
    let wanted = by_hand.replace("arms", "boards = 3\narms");
    assert_eq!(settings_in(&file), wanted);

    // On the command line, the same name is an error.
    let asked = Asked {
        settings: [("colour".to_owned(), Given::Word("red".into()))].into(),
        ..Asked::default()
    };
    assert!(project.model_with(BENCH, &asked).0.is_err());
}

#[test]
fn a_setting_out_of_its_limits_takes_the_nearest() {
    let project = bench();
    let number = Given::Number;
    let word = |word: &str| Given::Word(word.into());
    for (name, given, used) in [
        ("width", number(9.0), number(2.0)),
        ("width", number(-1.0), number(0.6)),
        ("boards", number(100.0), number(8.0)),
        ("boards", number(2.7), number(3.0)),
        // Nothing is near: the script says it.
        ("width", word("large"), number(1.2)),
        ("arms", number(0.0), Given::Switch(true)),
        ("base", word("wheels"), word("legs")),
    ] {
        let mut choices = Choices::default();
        choices.put(name, Some(given.clone()), &[]);
        let mut changes = Changes::default();
        changes.put_choices(choices);
        let made = make(&project, &changes);
        assert_eq!(value(&made, name), used, "{name} {given:?}");
        let [unmet] = &made.unmet[..] else {
            panic!("{name} {given:?}: {:?}", made.unmet);
        };
        assert_eq!((&unmet.value, &unmet.used), (&given, &Some(used)));
        assert!(unmet.what.contains(name), "{unmet}");
    }

    // The file keeps what it says, and the model is another one once the script allows it.
    let variants = Variants::of(&project.folder()).unwrap();
    let mut choices = Choices::default();
    choices.put("width", Some(number(2.5)), &[]);
    let mut wide = Changes::default();
    wide.put_choices(choices);
    let kept = on(&variants, &project, "Wide", &wide);
    let made = make(&project, &kept.changes);
    let limits = "the setting \"width\" is 2.5: from 0.6 to 2 metres. 2 is used";
    assert_eq!(made.unmet[0].to_string(), limits);
    variants
        .keep_over(&kept, &worn(&kept.changes, &["bench/seat"]))
        .unwrap();
    assert!(settings_in(&file_of(&project, &kept)).starts_with("width = 2.5\n"));
    let script = SCRIPT.replace("max = 2.00", "max = 3");
    project.write(BENCH, script.as_bytes());
    let made = make(&project, &kept.changes);
    assert_eq!((value(&made, "width"), made.unmet), (number(2.5), vec![]));
}

#[test]
fn a_part_the_settings_take_away_is_not_a_part_that_is_gone() {
    let project = bench();
    let written = make(&project, &Changes::default());
    let bare = tried(&written, [("arms", Given::Switch(false))]);
    let shown = make(&project, bare.changes());
    let leather = worn(bare.changes(), &["bench/arm"]);
    // Without the script, nothing tells it from a part that is gone.
    let places = Places::of(&shown.reading.model);
    assert_eq!(kassets_core::changes::lost(&places, &[&leather]).len(), 1);
    let mut sleeping = Sleeping::default();
    assert_eq!(
        gone(&mut sleeping, &project, &shown, slice::from_ref(&leather)),
        []
    );

    // A name the script never gives is gone, and what may be it is proposed as before.
    let renamed = worn(bare.changes(), &["bench/arm", "bench/seat_01"]);
    let lost = gone(&mut sleeping, &project, &shown, &[renamed]);
    assert_eq!(parts(&lost), [&object("bench/seat_01")]);
    assert_eq!(lost[0].likely[0].part, object("bench/seat"));

    // Each variant has its own settings: what one shows is not gone in the other.
    let lit = tried(&written, [("lamp", Given::Switch(true))]);
    let lit = worn(lit.changes(), &["bench/lamp"]);
    let all = [leather.clone(), lit.clone()];
    assert_eq!(gone(&mut Sleeping::default(), &project, &shown, &all), []);
    // A trial on that one that puts the lamp out: the variant tells it.
    let out = worn(&Changes::default(), &["bench/lamp"]);
    let all = [lit, out.clone()];
    assert_eq!(gone(&mut Sleeping::default(), &project, &written, &all), []);
    // Alone, nothing says that there was one, unless it was shown.
    let all = [out];
    let alone = gone(&mut Sleeping::default(), &project, &written, &all);
    assert_eq!(parts(&alone), [&object("bench/lamp")]);
    let lamp = tried(&written, [("lamp", Given::Switch(true))]);
    let with_lamp = make(&project, lamp.changes());
    let mut sleeping = Sleeping::default();
    let places = Places::of(&with_lamp.reading.model);
    sleeping.saw(lamp.changes().choices(), &BTreeMap::new(), &places);
    assert_eq!(gone(&mut sleeping, &project, &written, &all), []);

    // By the files: the variant and its trial are both looked at.
    let variants = Variants::of(&project.folder()).unwrap();
    let kept = on(&variants, &project, "Bare", &leather);
    let trials = Trials::beside(&project.around.path().join("state/state.toml"));
    let opened = trials.open_on(&project.folder(), &kept).unwrap();
    opened.file.give(worn(&leather, &["bench/block"]));
    opened.file.write().unwrap();
    let model = project.folder().root().join(BENCH);
    let all = variants.all_changes(&trials, &model).unwrap();
    assert_eq!((all.changes.len(), all.unread.len()), (2, 0));
    let places = Places::of(&shown.reading.model);
    let script = project.script(BENCH).unwrap();
    let mut sleeping = Sleeping::default();
    let known = sleeping.known_for(
        &script,
        &places,
        &all.changes,
        &project.limits,
        &Stop::default(),
    );
    let losses = all.lost(&places, &known);
    // Nothing gives the block but a setting that no one keeps: this is the limit of it.
    assert_eq!(parts(&losses.parts), [&object("bench/block")]);
}

#[test]
fn a_script_that_does_not_run_tells_nothing_of_a_part() {
    let project = bench();
    let shown = make(&project, &Changes::default());
    let changes = [worn(&Changes::default(), &["bench/lamp"])];
    project.write(BENCH, b"error('no')");
    let mut sleeping = Sleeping::default();
    assert_eq!(gone(&mut sleeping, &project, &shown, &changes), []);
    // Stopped, it says nothing either, and it is asked again the next time.
    let project = bench();
    let (stop, places) = (Stop::default(), Places::of(&shown.reading.model));
    stop.stop();
    let script = project.script(BENCH).unwrap();
    let mut sleeping = Sleeping::default();
    let known = sleeping.known_for(&script, &places, &changes, &project.limits, &stop);
    assert_eq!(lost_but(&places, &known, &[&changes[0]]), []);
    let lost = gone(&mut sleeping, &project, &shown, &changes);
    assert_eq!(parts(&lost), [&object("bench/lamp")]);
}

#[test]
fn the_changes_of_that_part_come_back_with_it() {
    let project = bench();
    let written = make(&project, &Changes::default());
    let places = Places::of(&written.reading.model);
    let mut trial = Trial::default();
    trial.set(&places, &[object("bench/arm")], rough());
    let of_arm = trial.changes().get(&object("bench/arm"));
    assert!(!of_arm.is_empty());

    // Away, kept, and tried again: they wait in silence.
    choose(&mut trial, &written.settings, "arms", Given::Switch(false));
    let bare = make(&project, trial.changes());
    let without = Places::of(&bare.reading.model);
    let looks = without.looks(trial.changes());
    assert_eq!(looks.waiting(), [object("bench/arm")]);
    trial.set(&without, &[object("bench/seat")], rough());
    let variants = Variants::of(&project.folder()).unwrap();
    let kept = on(&variants, &project, "Bare", trial.changes());
    let read = variants.open(&kept.file).unwrap();
    let mut trial = Trial::new(read.changes.clone());

    choose(&mut trial, &bare.settings, "arms", Given::Switch(true));
    assert!(trial.changes().choices().is_empty());
    let back = make(&project, trial.changes());
    let places = Places::of(&back.reading.model);
    let looks = places.looks(trial.changes());
    assert_eq!(looks.waiting(), []);
    assert_eq!(trial.changes().get(&object("bench/arm")), of_arm);
    let arm = back.reading.model.part_at("bench/arm").unwrap();
    let piece = places.pieces().find(|piece| piece.part == arm).unwrap();
    assert_eq!(looks.of(piece).roughness, Share::new(0.25));

    // It is one step, as any other.
    assert!(trial.undo());
    assert_eq!(trial.changes(), &read.changes);

    // A part that is really gone can still be given.
    let gone = worn(&Changes::default(), &["bench/seat_01"]);
    let (from, to) = (object("bench/seat_01"), object("bench/seat"));
    let giving = Giving::new(&places, &from, &to).unwrap();
    assert_eq!(
        gone.given(&giving),
        worn(&Changes::default(), &["bench/seat"])
    );
}

/// A yard whose lamps have the arms that they are asked for.
const YARD: &str = "\
local lamp = ka.model({ version = 1, settings = { ka.whole('arms', 1, { min = 1, max = 3 }) }, make = function(s)
	local things = { ka.box(0.1, 1, 0.1) }
	for i = 1, s.arms do
		table.insert(things, ka.part('arm_' .. i, { ka.box(0.1, 0.1, 0.1) }))
	end
	return ka.part('lamp', things)
end })
return ka.model({ version = 1, settings = { ka.whole('lamps', 2, { min = 0, max = 4 }) }, make = function(s)
	local things = { ka.box(1, 0.1, 1) }
	for i = 1, s.lamps do
		table.insert(things, lamp:make():move(i, 0, 0):named('lamp_' .. i))
	end
	return ka.part('yard', things)
end })
";

#[test]
fn a_part_that_only_a_tried_piece_has_is_not_gone() {
    let project = Project::new(&[(BENCH, YARD)]);
    let shown = make(&project, &Changes::default());
    let arms = |key: &str| {
        let mut arms = Choices::default();
        arms.put("arms", Some(Given::Number(3.0)), &[]);
        let mut changes = Changes::default();
        changes.put_placed(key, arms.into());
        changes
    };
    // The trial that asks for the arm tells it: its script is run with what it tries.
    let tint = ["yard/lamp_2/arm_3"];
    let tried = worn(&arms("yard/lamp_2"), &tint);
    assert_eq!(
        gone(&mut Sleeping::default(), &project, &shown, &[tried]),
        []
    );
    // Once the piece is let go of, nothing has it.
    let alone = worn(&Changes::default(), &tint);
    let all = gone(&mut Sleeping::default(), &project, &shown, &[alone]);
    assert_eq!(parts(&all), [&object(tint[0])]);

    // A piece that a setting takes away sleeps with what is tried on it. One that nothing gives is gone.
    let mut lamps = arms("yard/lamp_4");
    let mut four = Choices::default();
    four.put("lamps", Some(Given::Number(4.0)), &[]);
    lamps.put_choices(four);
    assert_eq!(
        gone(&mut Sleeping::default(), &project, &shown, &[lamps]),
        []
    );
    let nowhere = [arms("yard/lamp_9")];
    let all = gone(&mut Sleeping::default(), &project, &shown, &nowhere);
    assert_eq!(parts(&all), [&object("yard/lamp_9")]);
}

#[test]
fn the_value_that_the_assembly_gave_leaves_nothing_on_a_piece() {
    let project = Project::new(&[(BENCH, YARD)]);
    let shown = make(&project, &Changes::default());
    let of_lamp = shown.made_of.sources.iter();
    let mut of_lamp =
        of_lamp.filter(|source| source.made_with.settings.iter().any(|it| it.name == "arms"));
    let given = &of_lamp.next().expect("a lamp").made_with;
    let mut trial = Trial::default();
    let mut put = |name: &str, value: f64| {
        let value = Given::Number(value);
        choose_placed(&mut trial, "yard/lamp_1", given, name, value)
    };
    // The nearest one that it can have.
    assert!(put("arms", 9.0) && !put("lamps", 3.0));
    let arms = trial.changes().placed()["yard/lamp_1"].settings.get("arms");
    assert_eq!(arms, Some(&Given::Number(3.0)));
    let given_back = Given::Number(1.0);
    assert!(choose_placed(
        &mut trial,
        "yard/lamp_1",
        given,
        "arms",
        given_back
    ));
    assert!(trial.changes().is_empty());
}
