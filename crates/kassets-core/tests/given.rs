//! What the variants and the trials of a model lost, given back in all their files or in none.

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use kassets_core::changes::{
    Changes, Choices, Given as Value, Giving, PieceTried, Places, Reason, Said, Setting, Settings,
    Share, Target, TriedVariant,
};
use kassets_core::exports::Numbers;
use kassets_core::folder::FolderError;
use kassets_core::glam::Mat4;
use kassets_core::model::Part;
use kassets_core::trials::{Opened, Trials};
use kassets_core::variants::{
    Found, GiveError, Given, Holder, Staying, VARIANTS, Variant, VariantError, Variants,
};
use kassets_core::{Folder, Model};

/// A project with some models, and the state folder of the user beside it.
struct Home(tempfile::TempDir);

const CHAIR: &str = "project/seats/chair.glb";
const STOOL: &str = "project/seats/stool.glb";
const LAMP: &str = "project/lamp.glb";

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        for (file, content) in [(CHAIR, "a chair"), (STOOL, "a small stool"), (LAMP, "lamp")] {
            home.place(file, content);
        }
        home
    }

    /// The real path, as the core gives it.
    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn place(&self, path: &str, content: &str) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn folder(&self) -> Folder {
        Folder::open(&self.path("project")).unwrap()
    }

    fn variants(&self) -> Variants {
        Variants::of(&self.folder()).unwrap()
    }

    fn trials(&self) -> Trials {
        Trials::beside(&self.path("state/kassets/state.toml"))
    }

    fn keep(&self, model: &str, name: &str, changes: &Changes) -> Variant {
        let kept = self.variants().keep(&self.path(model), name, changes);
        kept.unwrap()
    }

    fn read(&self, variant: &Variant) -> Variant {
        self.variants().open(&variant.file).unwrap()
    }

    fn file(&self, variant: &Variant) -> PathBuf {
        let name = format!("project/{VARIANTS}/{}.toml", variant.file);
        self.path(&name)
    }

    fn text(&self, variant: &Variant) -> String {
        fs::read_to_string(self.file(variant)).unwrap()
    }

    /// The trial of the model as opened.
    fn open(&self, model: &str) -> Opened {
        let opened = self.trials().open(&self.folder(), &self.path(model));
        opened.unwrap()
    }

    /// The one of a variant, as it is on the disk now.
    fn open_on(&self, variant: &Variant) -> Opened {
        let opened = self.trials().open_on(&self.folder(), &self.read(variant));
        opened.unwrap()
    }

    /// Every file of the project and of the state, and what it holds.
    fn all(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut all = BTreeMap::new();
        let mut folders = vec![self.path("")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if !path.ends_with(".lock") {
                    let content = fs::read(&path).unwrap();
                    all.insert(path, content);
                }
            }
        }
        all
    }

    fn give(&self, from: &str, to: &str) -> Result<Given, GiveError> {
        let places = chair();
        let (from, to) = (object(from), object(to));
        let giving = Giving::new(&places, &from, &to).unwrap();
        let (variants, trials) = (self.variants(), self.trials());
        variants.give_part(&trials, &self.path(CHAIR), &giving)
    }

    fn give_seat(&self) -> Result<Given, GiveError> {
        self.give("chair/seat", "chair/seat_01")
    }

    fn give_model(&self, from: &str, to: &str) -> Result<Given, GiveError> {
        self.give_model_but(from, to, &Staying::new())
    }

    fn give_model_but(&self, from: &str, to: &str, left: &Staying) -> Result<Given, GiveError> {
        let (variants, trials) = (self.variants(), self.trials());
        variants.give_model(&trials, &self.path(from), &self.path(to), left)
    }

    fn take_back(&self, given: &Given) -> Result<(), GiveError> {
        self.variants().take_back(&self.trials(), given)
    }

    /// The models that are found, and how many times something was read before the end.
    fn find_moved(&self) -> (Vec<Found>, usize) {
        let variants = self.variants();
        let (mut found, mut steps) = (Vec::new(), 0);
        let mut numbers = Numbers::default();
        let is_cut = variants.find_moved(&variants.list().unwrap(), &mut numbers, |it| {
            steps += usize::from(it.is_none());
            found.extend(it);
            ControlFlow::Continue(())
        });
        assert!(!is_cut);
        (found, steps)
    }
}

fn write(opened: &Opened, changes: &Changes) {
    opened.file.give(changes.clone());
    opened.file.write().unwrap();
}

/// The chair as it was exported again: its seat has another name.
fn chair() -> Places {
    let part = |name: &str, parent| Part {
        name: name.to_owned(),
        rank: 1,
        parent,
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh: None,
        volume: None,
    };
    Places::of(&Model {
        parts: vec![
            part("chair", None),
            part("frame", Some(0)),
            part("seat_01", Some(0)),
            part("back", Some(0)),
        ],
        ..Model::default()
    })
}

fn object(path: &str) -> Target {
    Target::Object(path.to_owned())
}

fn on(targets: &[&str], roughness: f32) -> Changes {
    let share = Share::new(roughness).unwrap();
    let settings = Settings::default().with(Setting::Roughness(Said::To(share)));
    let mut changes = Changes::default();
    for target in targets {
        changes.put(object(target), settings.clone());
    }
    changes
}

#[test]
fn a_part_that_is_gone_is_told_with_what_was_set_on_it() {
    let home = Home::new();
    let blue = home.keep(CHAIR, "Blue", &on(&["chair/seat", "chair/frame"], 0.1));
    let green = home.keep(CHAIR, "Green", &on(&["chair/frame"], 0.2));
    // Of another model, with the same names.
    home.keep(STOOL, "Red", &on(&["chair/seat"], 0.3));
    write(&home.open_on(&blue), &on(&["chair/seat"], 0.4));
    write(&home.open(CHAIR), &on(&["chair/seat"], 0.5));
    home.place(&format!("project/{VARIANTS}/broken.toml"), "name = [");

    let before = home.all();
    let (variants, trials) = (home.variants(), home.trials());
    let model = home.path(CHAIR);
    let losses = variants.lost(&trials, &model, &chair()).unwrap();
    let [lost] = losses.parts.as_slice() else {
        panic!("{losses:?}");
    };
    assert_eq!(lost.part, object("chair/seat"));
    let likely = &lost.likely[0];
    assert_eq!(likely.part, object("chair/seat_01"));
    assert_eq!(
        (likely.reason, likely.is_shared),
        (Reason::LongerName, false)
    );

    let set = lost.set.iter();
    let set: Vec<_> = set.map(|(rank, it)| (&losses.holders[*rank], it)).collect();
    let expected = [
        (
            &Holder::Variant(blue.file.clone()),
            &on(&["chair/seat"], 0.1),
        ),
        (&Holder::Trial(None), &on(&["chair/seat"], 0.5)),
        (&Holder::Trial(Some(blue.file)), &on(&["chair/seat"], 0.4)),
    ];
    assert_eq!(set, expected);
    assert!(losses.holders.contains(&Holder::Variant(green.file)));
    // One that cannot be read is said: it may have lost it too.
    assert!(losses.unread[0].0.ends_with("broken.toml"));
    // To look writes nothing.
    assert_eq!(home.all(), before);
}

#[test]
fn a_part_given_is_in_every_variant_that_lost_it() {
    let home = Home::new();
    let lost = ["chair/seat", "chair/frame"];
    let now = ["chair/seat_01", "chair/frame"];
    let blue = home.keep(CHAIR, "Blue", &on(&lost, 0.1));
    let red = home.keep(CHAIR, "Red", &on(&lost, 0.2));
    let green = home.keep(CHAIR, "Green", &on(&["chair/frame"], 0.3));
    let stool = home.keep(STOOL, "Red", &on(&lost, 0.4));
    write(&home.open_on(&blue), &on(&lost, 0.5));
    // This one took away what the variant says of the seat.
    write(&home.open_on(&red), &on(&["chair/frame"], 0.6));
    write(&home.open(CHAIR), &on(&lost, 0.7));
    let before = home.all();

    // One of them cannot be written: none is.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = home.file(&red);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
        let refused = home.give_seat();
        let Err(GiveError::File(path, VariantError::Io(_))) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(path, file);
        assert_eq!(home.all(), before);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    }

    let given = home.give_seat().unwrap();
    let mut holders = given.holders.clone();
    holders.retain(|it| matches!(it, Holder::Variant(_)));
    assert_eq!((given.holders.len(), holders.len()), (5, 2));
    assert!(given.unread.is_empty() && given.wrong.is_empty());
    assert_eq!(home.read(&blue).changes, on(&now, 0.1));
    assert_eq!(home.read(&red).changes, on(&now, 0.2));
    for (variant, changes) in [(&blue, on(&now, 0.5)), (&red, on(&["chair/frame"], 0.6))] {
        let opened = home.open_on(variant);
        assert_eq!(opened.changes, changes);
        // It is what the trial was made on, under another name.
        assert!(!opened.has_moved);
    }
    assert_eq!(home.open(CHAIR).changes, on(&now, 0.7));
    // The others are as they were, to the byte.
    let after = home.all();
    for variant in [&green, &stool] {
        let file = home.file(variant);
        assert_eq!(after[&file], before[&file]);
    }
    assert_eq!(after.len(), before.len());

    let losses = home.variants();
    let losses = losses.lost(&home.trials(), &home.path(CHAIR), &chair());
    assert!(losses.unwrap().parts.is_empty());
}

#[test]
fn what_is_not_known_follows_the_part() {
    let home = Home::new();
    let kept = home.keep(CHAIR, "Blue", &Changes::default());
    let start = home.text(&kept);
    let text = format!(
        "{start}\n# As the shop wants it.\n[[change]]\non = {{ object = \"chair/seat\" }}\n\
         roughness = 0.4\nmetallic = 7\n# Of a later one.\nglow = 3\n\
         \n[[change.layer]]\nid = 1\nname = \"\"\nstrength = 1.0\n\
         mask = \"everywhere\"\ntint = \"#ffffff\"\nshine = 2\n\
         \n[[change]]\non = {{ object = \"chair/seat\", zone = \"front\" }}\ntint = \"#000000\"\n"
    );
    fs::write(home.file(&kept), &text).unwrap();
    let given = home.give_seat().unwrap();
    // As when a variant is kept over: it is said.
    assert_eq!(given.wrong.len(), 1);
    let expected = text.replace("chair/seat", "chair/seat_01");
    assert_eq!(home.text(&kept), expected.replace("metallic = 7\n", ""));
    home.take_back(&given).unwrap();
    assert_eq!(home.text(&kept), text);

    // Both parts have something that is not known: each keeps its own, with its comment.
    let there = "\n# Mine.\n[[change]]\non = { object = \"chair/seat_01\" }\n\
                 roughness = 0.4\nglow = 4\n";
    fs::write(home.file(&kept), format!("{text}{there}")).unwrap();
    home.give_seat().unwrap();
    let now = home.text(&kept);
    let places = now.matches("{ object = \"chair/seat\" }").count();
    assert_eq!(places, 1, "{now}");
    for kept in [
        "on = { object = \"chair/seat\" }\n# Of a later one.\nglow = 3\n",
        "roughness = 0.4\nglow = 4\n",
        "shine = 2\n",
        "# Mine.\n",
        "# As the shop wants it.\n",
    ] {
        assert_eq!(now.matches(kept).count(), 1, "{kept}: {now}");
    }
}

#[test]
fn a_variant_changed_meanwhile_is_not_written_over() {
    let home = Home::new();
    let blue = home.keep(CHAIR, "Blue", &on(&["chair/seat"], 0.1));
    home.keep(CHAIR, "Red", &on(&["chair/seat"], 0.2));
    let given = home.give_seat().unwrap();
    // Somebody else wrote one of them since.
    let text = home.text(&blue).replace("Blue", "Theirs");
    fs::write(home.file(&blue), text).unwrap();
    let before = home.all();
    let refused = home.take_back(&given);
    let Err(GiveError::File(path, VariantError::Changed)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(path, home.file(&blue));
    assert_eq!(home.all(), before);

    // The same once it was removed.
    fs::remove_file(home.file(&blue)).unwrap();
    let before = home.all();
    assert!(home.take_back(&given).is_err());
    assert_eq!(home.all(), before);

    // A trial that a window still holds is not written over what was given: it is told.
    let held = home.open(CHAIR);
    write(&held, &on(&["chair/seat"], 0.3));
    home.give_seat().unwrap();
    held.file.give(on(&["chair/seat"], 0.4));
    assert!(held.file.write().is_err());
    assert_eq!(home.open(CHAIR).changes, on(&["chair/seat_01"], 0.3));
}

#[test]
fn a_model_that_moved_is_found_by_its_content() {
    let home = Home::new();
    let blue = home.keep(CHAIR, "Blue", &on(&["chair/frame"], 0.1));
    let red = home.keep(CHAIR, "Red", &on(&["chair/frame"], 0.2));
    for index in 0..300 {
        home.place(&format!("project/many/{index}.glb"), "another size");
    }
    home.place("project/many/like.glb", "a table");
    assert_eq!(home.find_moved(), (Vec::new(), 0));

    fs::create_dir(home.path("project/old")).unwrap();
    fs::rename(home.path(CHAIR), home.path("project/old/armchair.glb")).unwrap();
    let (found, steps) = home.find_moved();
    let [found] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(found.gone, home.path(CHAIR));
    assert_eq!(found.model, home.path("project/old/armchair.glb"));
    let mut files = [blue.file.clone(), red.file.clone()];
    files.sort();
    let mut told = found.variants.clone();
    told.sort();
    assert_eq!(told, files);
    // After each folder, and after each of the two models of its size.
    assert!(steps < 10, "{steps}");

    // Asked to stop, it reads nothing more.
    let variants = home.variants();
    let listed = variants.list().unwrap();
    let mut steps = 0;
    let is_cut = variants.find_moved(&listed, &mut Numbers::default(), |_| {
        steps += 1;
        ControlFlow::Break(())
    });
    assert!(is_cut && steps == 1);

    // Without the size, the one of the same name is read before the others.
    for variant in [&blue, &red] {
        let text = home.text(variant).replace("size = 7\n", "");
        fs::write(home.file(variant), text).unwrap();
    }
    fs::rename(
        home.path("project/old/armchair.glb"),
        home.path("project/old/chair.glb"),
    )
    .unwrap();
    let (found, steps) = home.find_moved();
    assert_eq!(found[0].model, home.path("project/old/chair.glb"));
    assert!(found.len() == 1 && steps < 10, "{steps} {found:?}");
    // Under any name, all may have to be.
    fs::rename(
        home.path("project/old/chair.glb"),
        home.path("project/old/seat.glb"),
    )
    .unwrap();
    assert_eq!(
        home.find_moved().0[0].model,
        home.path("project/old/seat.glb")
    );
}

#[test]
fn a_script_that_moved_is_found_and_not_read_twice() {
    let home = Home::new();
    let script = "return ka.model({ version = 1 })";
    home.place("project/seats/bench.kasset", script);
    home.keep(
        "project/seats/bench.kasset",
        "Blue",
        &on(&["bench/top"], 0.1),
    );
    let (from, to) = (
        home.path("project/seats/bench.kasset"),
        home.path("project/bench.kasset"),
    );
    fs::rename(&from, &to).unwrap();
    let variants = home.variants();
    let listed = variants.list().unwrap();
    let mut numbers = Numbers::default();
    let mut look = || {
        let mut found = Vec::new();
        variants.find_moved(&listed, &mut numbers, |it| {
            found.extend(it.map(|it| it.model));
            ControlFlow::Continue(())
        });
        found
    };
    assert_eq!(look(), std::slice::from_ref(&to));

    // Another text of the same length and of the same date: only one that is read again tells it.
    let date = fs::metadata(&to).unwrap().modified().unwrap();
    fs::write(&to, script.replace('1', "2")).unwrap();
    let file = fs::File::options().write(true).open(&to).unwrap();
    file.set_modified(date).unwrap();
    assert_eq!(look(), std::slice::from_ref(&to));
    file.set_modified(date + std::time::Duration::from_secs(1))
        .unwrap();
    assert!(look().is_empty());
}

#[test]
fn the_variants_go_to_another_model_together() {
    let home = Home::new();
    let blue = home.keep(CHAIR, "Blue", &on(&["chair/seat"], 0.1));
    let red = home.keep(CHAIR, "Red", &on(&["chair/seat"], 0.2));
    let lamp = home.keep(LAMP, "Red", &on(&["lamp"], 0.3));
    // One from before the size was written, with a line that somebody added.
    let text = home.text(&blue).replace("size = 7\n", "");
    let text = text.replace("name =", "# For the shop.\nname =");
    fs::write(home.file(&blue), &text).unwrap();
    write(&home.open_on(&blue), &on(&["chair/seat"], 0.4));
    write(&home.open(CHAIR), &on(&["chair/seat"], 0.5));
    fs::remove_file(home.path(CHAIR)).unwrap();
    let before = home.all();

    let given = home.give_model(CHAIR, STOOL).unwrap();
    assert_eq!(given.holders.len(), 4);
    assert!(given.stayed.is_empty() && given.unread.is_empty());
    let listed = home.variants().list().unwrap();
    assert!(listed.variants.iter().all(|it| it.is_there));
    for (variant, roughness) in [(&blue, 0.1), (&red, 0.2)] {
        let read = home.read(variant);
        assert_eq!(read.model, home.path(STOOL));
        assert_eq!(
            (read.size, read.changes),
            (Some(13), on(&["chair/seat"], roughness))
        );
        // It is found again there, if it moves in its turn.
        assert_ne!(read.content, blue.content);
    }
    let number = home.read(&blue).content.unwrap();
    let old = format!("content = \"{}\"\n", blue.content.as_deref().unwrap());
    let new = format!("content = \"{number}\"\n");
    // Nothing else of the file changes.
    let expected = text.replace("seats/chair.glb", "seats/stool.glb");
    let expected = expected.replace(&old, &new);
    let expected = expected.replace("model =", "size = 13\nmodel =");
    assert_eq!(home.text(&blue), expected);
    let opened = home.open_on(&blue);
    assert_eq!(opened.changes, on(&["chair/seat"], 0.4));
    assert!(!opened.has_moved);
    assert_eq!(home.open(STOOL).changes, on(&["chair/seat"], 0.5));
    assert!(home.open(CHAIR).changes.is_empty());
    let after = home.all();
    assert_eq!(after.len(), before.len());
    assert_eq!(after[&home.file(&lamp)], before[&home.file(&lamp)]);

    // The other model has a trial of its own: the one that comes stays, and is said.
    write(&home.open(LAMP), &on(&["lamp"], 0.6));
    let given = home.give_model(STOOL, LAMP).unwrap();
    assert_eq!((given.holders.len(), given.stayed.len()), (3, 1));
    assert_eq!(home.open(LAMP).changes, on(&["lamp"], 0.6));
    assert_eq!(home.open(STOOL).changes, on(&["chair/seat"], 0.5));

    let before = home.all();
    let refused = home.give_model(LAMP, "project/none.glb");
    let is_not_there = matches!(refused, Err(GiveError::Model(FolderError::NotFound)));
    assert!(is_not_there, "{refused:?}");
    assert!(home.give_model(LAMP, LAMP).unwrap().holders.is_empty());
    assert_eq!(home.all(), before);
}

#[test]
fn each_of_them_is_taken_back_to_the_byte() {
    let home = Home::new();
    let blue = home.keep(CHAIR, "Blue", &on(&["chair/seat"], 0.1));
    home.keep(CHAIR, "Red", &on(&["chair/seat"], 0.2));
    // Written by hand, in a way that is not that of Kassets.
    let text = home
        .text(&blue)
        .replace("roughness = 0.1", "roughness   = 0.10 # soft");
    fs::write(home.file(&blue), text.replace('\n', "\r\n")).unwrap();
    write(&home.open_on(&blue), &on(&["chair/seat"], 0.3));
    write(&home.open(CHAIR), &on(&["chair/seat"], 0.4));

    let before = home.all();
    let given = home.give_seat().unwrap();
    let between = home.all();
    assert_ne!(between, before);
    assert!(home.text(&blue).lines().count() > 1);
    // Then the model, and both are taken back, the last one first.
    let moved = home.give_model(CHAIR, STOOL).unwrap();
    assert!(home.take_back(&given).is_err());
    home.take_back(&moved).unwrap();
    assert_eq!(home.all(), between);
    home.take_back(&given).unwrap();
    assert_eq!(home.all(), before);
    // Once is enough.
    assert!(home.take_back(&given).is_err());
    assert_eq!(home.all(), before);
}

/// Nothing is written through a link that took the place of the folder.
#[cfg(unix)]
#[test]
fn no_link_is_followed_to_give() {
    let home = Home::new();
    home.keep(CHAIR, "Blue", &on(&["chair/seat"], 0.1));
    let given = home.give_seat().unwrap();
    let folder: &Path = &home.path("project").join(VARIANTS);
    fs::rename(folder, home.path("away")).unwrap();
    std::os::unix::fs::symlink(home.path("away"), folder).unwrap();
    let refused = home.take_back(&given);
    let is_link = matches!(refused, Err(GiveError::Files(VariantError::Link(_))));
    assert!(is_link, "{refused:?}");
    assert!(home.give_seat().is_err());
}

#[test]
fn what_is_tried_on_a_piece_follows_it_in_the_trials() {
    let home = Home::new();
    let mut choices = Choices::default();
    choices.put("high", Some(Value::Number(4.0)), &[]);
    let mut changes = Changes::default();
    let mut tried = PieceTried::from(choices);
    changes.put_placed("chair/seat", tried.clone());
    write(&home.open(CHAIR), &changes);
    // With a variant that was written by hand.
    let trials = fs::read_dir(home.path("state/kassets/trials")).unwrap();
    let trials = trials.map(|entry| entry.unwrap().path());
    let mut trials = trials.filter(|path| path.extension().is_some_and(|it| it == "toml"));
    let file = trials.next().expect("a trial");
    let text = fs::read_to_string(&file).unwrap();
    let line = "key = \"chair/seat\"\n";
    let text = text.replace(line, &format!("{line}variant = \"worn\"\n"));
    fs::write(&file, &text).unwrap();

    let given = home.give_seat().unwrap();
    assert_eq!(given.holders, [Holder::Trial(None)]);
    let now = fs::read_to_string(&file).unwrap();
    assert_eq!(now, text.replace("chair/seat", "chair/seat_01"));
    let mut expected = Changes::default();
    tried.variant = TriedVariant::Named("worn".into());
    expected.put_placed("chair/seat_01", tried);
    assert_eq!(home.open(CHAIR).changes, expected);
    home.take_back(&given).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
}

/// A setting, and what is set on a part of the chair.
fn tried(setting: &str, part: &str) -> Changes {
    let mut choices = Choices::default();
    choices.put(setting, Some(Value::Number(4.0)), &[]);
    let mut changes = on(&[part], 0.4);
    changes.put_choices(choices);
    changes
}

#[test]
fn what_does_not_go_with_the_other_model_is_all_that_is_left() {
    let home = Home::new();
    let mut changes = tried("high", "chair/frame");
    let mut choices = changes.choices().clone();
    choices.put("wide", Some(Value::Number(4.0)), &[]);
    changes.put_choices(choices);
    changes.put(
        object("chair/seat"),
        on(&["seat"], 0.4).get(&object("seat")),
    );
    write(&home.open(CHAIR), &changes);
    let trials = home.path("state/kassets/trials");
    let files = |all: BTreeMap<PathBuf, Vec<u8>>| -> Vec<(PathBuf, String)> {
        let all = all
            .into_iter()
            .filter(|(path, _)| path.starts_with(&trials));
        all.map(|(path, content)| (path, String::from_utf8(content).unwrap()))
            .collect()
    };
    let (file, text) = files(home.all()).remove(0);
    // What is not known, and a comment, go with what they are beside.
    let text = text.replace("version = 1\n", "version = 1\nmine = \"kept\"\n");
    let text = text.replace("wide = ", "# as the wall\nwide = ");
    let seat = "on = { object = \"chair/seat\" }\n";
    assert!(text.contains(seat), "{text}");
    let text = text.replace(seat, &format!("{seat}later = 1\n"));
    fs::write(&file, &text).unwrap();
    let before = home.all();

    let left = Staying::from([(None, tried("wide", "chair/seat"))]);
    let given = home.give_model_but(CHAIR, STOOL, &left).unwrap();
    assert_eq!(given.holders, [Holder::Trial(None)]);
    let after = home.all();
    assert_eq!(home.open(STOOL).changes, tried("high", "chair/frame"));
    assert_eq!(home.open(CHAIR).changes, tried("wide", "chair/seat"));
    for (path, text) in files(after.clone()) {
        let is_old = path == file;
        assert_eq!(text.contains("mine"), !is_old, "{text}");
        assert_eq!(text.contains("later"), is_old, "{text}");
        assert_eq!(text.contains("as the wall"), is_old, "{text}");
    }

    // A machine that stopped between the two files left the first one whole: it is only to be cut.
    fs::write(&file, &text).unwrap();
    let again = home.give_model_but(CHAIR, STOOL, &left).unwrap();
    assert!(again.stayed.is_empty(), "{again:?}");
    assert_eq!(home.all(), after);

    fs::write(&file, &text).unwrap();
    fs::remove_file(files(after).into_iter().find(|it| it.0 != file).unwrap().0).unwrap();
    let given = home.give_model_but(CHAIR, STOOL, &left).unwrap();
    home.take_back(&given).unwrap();
    assert_eq!(home.all(), before);

    // Nothing of it goes: nothing is written.
    let given = home.give_model_but(CHAIR, STOOL, &Staying::from([(None, changes)]));
    assert!(given.unwrap().holders.is_empty());
    assert_eq!(home.all(), before);
}

#[test]
fn some_of_what_is_tried_on_a_piece_may_stay() {
    let home = Home::new();
    let piece = |settings: &[&str], variant: TriedVariant| {
        let mut choices = Choices::default();
        for name in settings {
            choices.put(name, Some(Value::Number(4.0)), &[]);
        }
        let mut tried = PieceTried::from(choices);
        tried.variant = variant;
        let mut changes = Changes::default();
        changes.put_placed("chair/seat", tried);
        changes
    };
    let worn = || TriedVariant::Named("worn".into());
    write(&home.open(CHAIR), &piece(&["high", "wide"], worn()));
    // Whatever the value is: only the names count.
    let left = Staying::from([(None, piece(&["wide"], TriedVariant::Without))]);
    home.give_model_but(CHAIR, STOOL, &left).unwrap();
    let high = piece(&["high"], TriedVariant::AsPlaced);
    assert_eq!(home.open(STOOL).changes, high);
    assert_eq!(home.open(CHAIR).changes, piece(&["wide"], worn()));
}
