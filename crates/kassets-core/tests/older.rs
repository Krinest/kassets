//! What a version wrote is read by all that follow, and what a later one wrote is left as it is.

#[path = "common/older.rs"]
mod kept_from;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::categories::Categories;
use kassets_core::changes::{Appearance, Changes, Choices, Said, Settings, Share, Target};
use kassets_core::exports::{Exports, Inputs, Place};
use kassets_core::eyes::{EyeLevel, Sight};
use kassets_core::glam::Mat4;
use kassets_core::limits::{Allowed, Kind};
use kassets_core::looks::KeptLooks;
use kassets_core::model::Part;
use kassets_core::project;
use kassets_core::references::{Placed, References, Taken};
use kassets_core::settings::{Channel, Settings as UserSettings};
use kassets_core::solids::Detail;
use kassets_core::state;
use kassets_core::trials::Trials;
use kassets_core::trust::{Answer, Question, Trust};
use kassets_core::unsaved::{Text, Unsaved, number_of};
use kassets_core::variants::{Staying, Variant, Variants};
use kassets_core::views::Views;
use kassets_core::{Folder, Limits, Model};
use tempfile::TempDir;

use kept_from::Older;

fn object(path: &str, settings: Settings) -> Changes {
    let mut changes = Changes::default();
    changes.put(Target::Object(path.to_owned()), settings);
    changes
}

fn rough(value: f32) -> Settings {
    Settings {
        roughness: Some(Said::To(Share::new(value).unwrap())),
        ..Settings::default()
    }
}

/// An object without a shape: enough for a file.
fn model(name: &str) -> Model {
    Model {
        parts: vec![Part {
            name: name.to_owned(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: None,
            volume: None,
        }],
        ..Model::default()
    }
}

fn trust_in(state: &Path, home: &Path) -> Trust {
    Trust::of(Some(state.as_os_str()), Some(home.as_os_str())).unwrap()
}

fn asked(trust: &Trust, folder: &Folder) -> Question {
    match trust.ask(folder) {
        Answer::Not(question) => question,
        Answer::Trusted(_) => panic!("the project is trusted"),
    }
}

#[test]
fn a_project_of_each_version_is_read() {
    for older in Older::all() {
        println!("{}", older.version);
        let folder = older.folder();
        let before = older.files("");

        let rules = project::read(&folder).unwrap();
        assert_eq!(rules.get("furniture/"), Some(older.said("category")));
        let sizes = project::sizes(&folder).unwrap();
        let factor: f64 = older.said("factor").parse().unwrap();
        assert_eq!(sizes.get(older.said("chair")), Some(factor));
        let limits = project::limits(&folder).unwrap();
        let most = older.may_say("triangles");
        let most = most.map(|most| Allowed::Most(most.parse().unwrap()));
        let triangles = limits.get(Kind::Triangles, None);
        assert_eq!(triangles.map(|line| line.allowed), most);

        let variants = Variants::of(&folder).unwrap();
        let listed = variants.list().unwrap();
        assert!(listed.unread.is_empty(), "{:?}", listed.unread);
        assert_eq!(listed.variants.len(), 2);
        for (of, model, changes) in [
            ("blue", "chair", older.blue("blue_roughness")),
            ("low", "stool", older.low()),
        ] {
            let variant = variants.open(older.said(&format!("{of}_file"))).unwrap();
            assert_eq!(variant.name, older.said(&format!("{of}_name")));
            assert_eq!(variant.model, older.file(model));
            assert_eq!(variant.wrong, []);
            assert_eq!(variant.changes, changes);
        }
        // The texture that came from elsewhere is still in the project.
        assert!(older.file("texture").is_file());

        let views = Views::of(&folder).list().unwrap();
        assert!(views.unread.is_empty(), "{:?}", views.unread);
        let [view] = views.views.as_slice() else {
            panic!("{views:?}");
        };
        let eyes = EyeLevel {
            height: older.number("view_height"),
            distance: older.number("view_distance"),
            field_of_view: older.number("view_fov"),
        };
        assert_eq!((&*view.name, view.eyes), (older.said("view_name"), eyes));
        assert_eq!(view.direction, older.number("view_direction"));

        let exports = Exports::of(&folder).unwrap();
        let listed = exports.list().unwrap();
        assert!(listed.unread.is_empty(), "{:?}", listed.unread);
        let [export] = listed.exports.as_slice() else {
            panic!("{listed:?}");
        };
        assert_eq!(export.script, older.said("stool"));
        assert_eq!(export.variant.as_deref(), Some(older.said("low_file")));
        // It may be out of date, when another file would be made now.
        let checked = exports.check(&listed).remove(0);
        assert!(checked.is_current.is_ok(), "{checked:?}");
        assert_eq!(checked.place, Place::There);

        let looks = KeptLooks::of(&folder).unwrap().list().unwrap();
        assert!(looks.unread.is_empty(), "{:?}", looks.unread);
        let look = looks.looks.first();
        assert_eq!(look.map(|it| &*it.name), older.may_say("look_name"));
        if let Some(look) = look {
            let settings = Settings {
                texture: older
                    .blue("blue_roughness")
                    .iter()
                    .next()
                    .unwrap()
                    .1
                    .texture
                    .clone(),
                tint: older.tinted("look_tint").tint,
                ..rough(older.number("look_roughness"))
            };
            assert_eq!(look.wrong, []);
            assert_eq!(look.look, Appearance::new(settings, []));
        }

        let references = References::of(&folder).unwrap();
        let listed = references.list().unwrap();
        assert!(listed.unread.is_empty(), "{:?}", listed.unread);
        let reference = listed.references.first();
        let name = reference.map(|it| &*it.name);
        assert_eq!(name, older.may_say("reference_name"));
        assert!(reference.is_none_or(|it| references.has_picture(it)));

        // To read it all wrote nothing.
        assert_eq!(older.files(""), before);
    }
}

#[test]
fn a_state_of_each_version_is_read() {
    for older in Older::all() {
        println!("{}", older.version);
        let (folder, state) = (older.folder(), older.state());
        let before = older.files("");
        let [chair, stool] = ["chair", "stool"].map(|name| older.file(name));

        // What was tried.
        let trials = Trials::beside(&state);
        let listed = trials.list(&folder).unwrap();
        assert!(listed.unread.is_empty(), "{:?}", listed.unread);
        assert_eq!((listed.of(&chair).len(), listed.of(&stool).len()), (2, 1));
        let blue = Variants::of(&folder).unwrap();
        let blue = blue.open(older.said("blue_file")).unwrap();
        for (opened, changes) in [
            (
                trials.open(&folder, &chair),
                object("chair_simple", older.tinted("tried_tint")),
            ),
            (
                trials.open(&folder, &stool),
                older.with_choices([("width", "tried_width")]),
            ),
            (
                trials.open_on(&folder, &blue),
                older.blue("tried_roughness"),
            ),
        ] {
            let opened = opened.unwrap();
            assert!(opened.set_aside.is_none(), "{:?}", opened.set_aside);
            assert_eq!(opened.wrong, []);
            assert_eq!(opened.changes, changes);
            // The number of the changes of the variant is still made in the same way.
            assert!(!opened.has_moved);
        }

        // What was typed.
        let texts = Unsaved::beside(&state).list(&folder).unwrap();
        assert!(texts.unread.is_empty(), "{:?}", texts.unread);
        let text = Text {
            base: number_of(&fs::read_to_string(&stool).unwrap()),
            script: stool.clone(),
            model: stool.clone(),
            text: format!("{}\n", older.said("typed")).into(),
        };
        assert_eq!(texts.texts, [text]);

        // How the window was left.
        assert_eq!(
            state::last_folder(&state).unwrap().as_deref(),
            Some(folder.root())
        );
        let window = state::window(&state).unwrap();
        assert_eq!(window.width, older.number("window_width"));
        assert!(!window.has_panel);
        let left = state::folder(&state, folder.root()).unwrap().unwrap();
        let [first, second] = left.tabs.as_slice() else {
            panic!("{left:?}");
        };
        let [chair, stool] = ["chair", "stool"].map(|name| PathBuf::from(older.said(name)));
        assert_eq!((&first.path, &second.path), (&chair, &stool));
        assert_eq!(first.look.yaw, Some(older.number("tab_yaw")));
        let distance = first.look.aim.map(|aim| aim.distance);
        assert_eq!(distance, Some(older.number("tab_distance")));
        assert_eq!(second.look.view.as_deref(), Some("left"));
        assert_eq!(left.used, [Some(stool.clone()), Some(chair.clone()), None]);
        assert_eq!(left.chosen, Some(stool));
        assert_eq!(left.favourites, BTreeSet::from([chair]));
        assert_eq!(left.words, older.said("words"));
        assert_eq!(left.category.as_deref(), Some(older.said("category")));
        assert_eq!(left.list_width, Some(older.number("list_width")));

        // What the user chose.
        let trust = trust_in(&older.at("state"), &older.at("home"));
        assert!(matches!(trust.ask(&folder), Answer::Trusted(_)));
        let settings = UserSettings::read(&older.at("config/kassets/settings.toml")).unwrap();
        let channel = settings.channel().unwrap().map(Channel::name);
        assert_eq!(channel, Some(older.said("channel")));

        assert_eq!(older.files(""), before);
    }
}

/// `ka update --version` puts an older Kassets on the files of this one. That one cannot be run here.
/// It reads what it wrote itself: so what this Kassets writes over it is held to be the same, to the
/// byte, once what was changed is changed back.
#[test]
fn going_back_a_version_loses_nothing() {
    for older in Older::all() {
        println!("{}", older.version);
        let (folder, state) = (older.folder(), older.state());
        let before = older.files("");
        let chair = older.said("chair").to_owned();

        // `kassets.toml`, with each table that this Kassets knows.
        let rules = project::read(&folder).unwrap();
        let categories = Categories::new(folder.root(), vec![chair.clone().into()], rules);
        let change = categories.rename(older.said("category"), "Chairs").unwrap();
        project::keep(&folder, &change).unwrap();
        project::keep(&folder, &change.undo()).unwrap();
        let was = project::sizes(&folder).unwrap().get(&chair);
        for factor in [Some(3.0), was] {
            project::correct(&folder, &BTreeMap::from([(chair.clone(), factor)])).unwrap();
        }
        for category in [None, Some("Lamps")] {
            for most in [Some(Allowed::Most(3.0)), None] {
                let limits = BTreeMap::from([(Kind::Parts, most)]);
                project::limit(&folder, category, &limits).unwrap();
            }
        }

        let variants = Variants::of(&folder).unwrap();
        for file in ["blue_file", "low_file"] {
            let variant = variants.open(older.said(file)).unwrap();
            let over = variants.keep_over(&variant, &object("other", rough(0.9)));
            let back = variants
                .keep_over(&over.unwrap(), &variant.changes)
                .unwrap();
            let over = variants.rename(&back, "Another").unwrap();
            variants.rename(&over, &variant.name).unwrap();
        }
        let views = Views::of(&folder);
        for view in views.list().unwrap().views {
            let over = views
                .keep_over(&view, EyeLevel::default(), -90.0, view.is_inside)
                .unwrap();
            views
                .keep_over(&over, view.eyes, view.direction, view.is_inside)
                .unwrap();
        }
        let looks = KeptLooks::of(&folder).unwrap();
        for look in looks.list().unwrap().looks {
            let over = looks.keep_over(&look, &Appearance::new(rough(0.9), []));
            looks.keep_over(&over.unwrap(), &look.look).unwrap();
        }

        let trials = Trials::beside(&state);
        let blue = variants.open(older.said("blue_file")).unwrap();
        for opened in [
            trials.open(&folder, &older.file("chair")),
            trials.open(&folder, &older.file("stool")),
            trials.open_on(&folder, &blue),
        ] {
            let opened = opened.unwrap();
            for changes in [object("other", rough(0.9)), opened.changes] {
                opened.file.give(changes);
                opened.file.write().unwrap();
            }
        }
        let unsaved = Unsaved::beside(&state);
        for text in unsaved.list(&folder).unwrap().texts {
            let over = Text {
                text: "another".into(),
                ..text.clone()
            };
            unsaved.keep(&over).unwrap();
            unsaved.keep(&text).unwrap();
        }

        let window = state::window(&state).unwrap();
        for kept in [state::WindowState::default(), window] {
            state::keep_window(&state, &kept).unwrap();
        }
        for last in [Path::new("/another"), folder.root()] {
            state::keep_last_folder(&state, last).unwrap();
        }
        let left = state::folder(&state, folder.root()).unwrap().unwrap();
        state::keep_folder(&state, folder.root(), &left).unwrap();
        for is_one in [true, false] {
            let other = [PathBuf::from("another.glb")];
            state::keep_favourites(&state, folder.root(), &other, is_one).unwrap();
        }
        let trust = trust_in(&older.at("state"), &older.at("home"));
        assert_eq!(trust.remove(folder.root()).unwrap(), [folder.root()]);
        trust.trust(&asked(&trust, &folder)).unwrap();
        let path = older.at("config/kassets/settings.toml");
        let channel = UserSettings::read(&path).unwrap().channel().unwrap();
        for channel in [Channel::Stable, channel.unwrap()] {
            let mut settings = UserSettings::read(&path).unwrap();
            settings.set_channel(channel);
            settings.write(&path).unwrap();
        }

        let after = older.files("");
        assert!(after.keys().eq(before.keys()), "{:?}", after.keys());
        for (path, bytes) in &before {
            let (was, is) = (text(bytes), text(&after[path]));
            assert_eq!(was, is, "{}", path.display());
        }

        // Another model is exported in place of the one that is there: its record says so, and
        // nothing that was not in the one of before, but the paths of its parts.
        let exports = Exports::of(&folder).unwrap();
        let export = exports.list().unwrap().exports.remove(0);
        let low = variants.open(older.said("low_file")).unwrap();
        let inputs = Inputs {
            script: &older.file("stool"),
            variant: Some(&low),
            settings: &export.settings,
            detail: export.detail,
            files: &[],
        };
        let origin = exports.origin(&inputs).unwrap();
        let written = exports.write(&origin, &export.file, Some(&export), &model("stool"));
        assert!(!written.unwrap().is_unchanged);
        let record = older.at("project").join(export.record_path());
        let own = |bytes: &[u8]| -> Vec<String> {
            let numbers = ["made = ", "content = ", "size = "];
            let is_own = |line: &&str| !numbers.iter().any(|number| line.starts_with(number));
            let text = text(bytes);
            let text = match text.split_once("part_paths = [\n") {
                Some((before, after)) => {
                    let after = after.split_once("]\n").map_or("", |(_, rest)| rest);
                    format!("{before}{after}")
                }
                None => text,
            };
            text.lines().filter(is_own).map(str::to_owned).collect()
        };
        let after = fs::read(&record).unwrap();
        assert_eq!(own(&after), own(&before[&record]));
        let parts = "\npart_paths = [\n  \"stool\",\n]\n";
        assert!(text(&after).contains(parts), "{}", text(&after));
        assert!(!text(&before[&record]).contains("parts"));
    }
}

/// The bytes of a model are no text: they are compared all the same.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A project with a model and a script, and a user.
struct Desk {
    root: PathBuf,
    _dir: TempDir,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for folder in ["project", "home", "state"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        for name in ["kassets.toml", "chair.glb", "stool.glb", "stool.luau"] {
            fs::write(root.join("project").join(name), "").unwrap();
        }
        Self { root, _dir: dir }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn folder(&self) -> Folder {
        Folder::open(&self.at("project")).unwrap()
    }

    fn state(&self) -> PathBuf {
        self.at("state/kassets/state.toml")
    }

    fn blue(&self) -> Variant {
        let variants = Variants::of(&self.folder()).unwrap();
        let chair = self.at("project/chair.glb");
        variants
            .keep(&chair, "Blue", &object("seat", rough(0.4)))
            .unwrap()
    }

    fn trust(&self) -> Trust {
        trust_in(&self.at("state"), &self.at("home"))
    }
}

/// A file that a later Kassets has written since.
struct Later {
    path: PathBuf,
    text: String,
}

impl Later {
    fn over(path: PathBuf) -> Self {
        let now = "version = 2\nlater = { a = 1 }\n";
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("version = 1\n"), "{text}");
        let text = text.replacen("version = 1\n", now, 1);
        fs::write(&path, &text).unwrap();
        Self { path, text }
    }

    #[track_caller]
    fn is_left(&self) {
        assert_eq!(fs::read_to_string(&self.path).unwrap(), self.text);
        let beside = fs::read_dir(self.path.parent().unwrap()).unwrap();
        let mut beside = beside.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        assert!(!beside.any(|name| name.contains("damaged")));
    }

    /// Whether what is said names the file, and what to do.
    #[track_caller]
    fn is_named(&self, said: &str) {
        let name = self.path.file_name().unwrap().to_str().unwrap();
        assert!(said.contains(name), "{said}");
        says_to_update(said);
    }
}

#[track_caller]
fn says_to_update(said: &str) {
    let is_said = said.contains("version 2") && said.contains("ka update");
    assert!(is_said, "{said}");
}

/// One for each kind of file that has a version. A path is said beside what is wrong, by who lists the
/// files.
mod a_file_of_a_later_version_is_never_written_over {
    use super::*;

    #[test]
    fn variant() {
        let desk = Desk::new();
        let (blue, other) = (desk.blue(), desk.blue());
        let later = Later::over(desk.at("project").join(blue.path()));
        let variants = Variants::of(&desk.folder()).unwrap();
        let listed = variants.list().unwrap();
        let [(path, why)] = listed.unread.as_slice() else {
            panic!("{listed:?}");
        };
        assert_eq!(*path, later.path);
        says_to_update(&why.to_string());
        // The others are read.
        assert_eq!(listed.variants.len(), 1);
        assert_eq!(listed.variants[0].file, other.file);

        assert!(variants.open(&blue.file).is_err());
        assert!(variants.keep_over(&blue, &Changes::default()).is_err());
        assert!(variants.rename(&blue, "Red").is_err());
        assert!(variants.delete(&blue).is_err());
        assert!(variants.take_back_kept(&blue, None, &[]).is_err());
        let trials = Trials::beside(&desk.state());
        let [chair, stool] = ["project/chair.glb", "project/stool.glb"].map(|it| desk.at(it));
        let given = variants
            .give_model(&trials, &chair, &stool, &Staying::new())
            .unwrap();
        assert_eq!(given.unread.len(), 1);
        later.is_left();
    }

    #[test]
    fn trial() {
        let desk = Desk::new();
        let (folder, chair) = (desk.folder(), desk.at("project/chair.glb"));
        let trials = Trials::beside(&desk.state());
        let early = trials.open(&folder, &chair).unwrap();
        early.file.give(object("seat", rough(0.4)));
        early.file.write().unwrap();
        let files = fs::read_dir(desk.at("state/kassets/trials")).unwrap();
        let mut files = files.map(|entry| entry.unwrap().path());
        let file = files.find(|file| !file.ends_with(".lock")).unwrap();
        let later = Later::over(file);

        let why = trials.open(&folder, &chair).unwrap_err().to_string();
        later.is_named(&why);
        // Whose it is, is still told.
        assert_eq!(trials.list(&folder).unwrap().of(&chair).len(), 1);
        for changes in [object("seat", rough(0.9)), Changes::default()] {
            early.file.give(changes);
            assert!(early.file.write().is_err());
            later.is_named(&early.file.write_over().unwrap_err().to_string());
        }
        later.is_left();
    }

    #[test]
    fn look() {
        let desk = Desk::new();
        let looks = KeptLooks::of(&desk.folder()).unwrap();
        let look = Appearance::new(rough(0.4), []);
        let silk = looks.keep("Silk", &look).unwrap();
        let later = Later::over(desk.at("project").join(silk.path()));
        let listed = looks.list().unwrap();
        assert_eq!((listed.looks.len(), listed.unread.len()), (0, 1));
        assert_eq!(listed.unread[0].0, later.path);
        says_to_update(&listed.unread[0].1.to_string());
        let other = Appearance::new(rough(0.9), []);
        assert!(looks.keep_over(&silk, &other).is_err());
        assert!(looks.rename(&silk, "Wool").is_err());
        assert!(looks.delete(&silk).is_err());
        later.is_left();
    }

    #[test]
    fn view() {
        let desk = Desk::new();
        let views = Views::of(&desk.folder());
        let table = views
            .keep("Table", EyeLevel::default(), 0.0, false)
            .unwrap();
        let later = Later::over(views.path_of(&table).unwrap());
        let listed = views.list().unwrap();
        assert_eq!((listed.views.len(), listed.unread.len()), (0, 1));
        assert_eq!(listed.unread[0].0, later.path);
        says_to_update(&listed.unread[0].1.to_string());
        assert!(views.keep_over(&table, table.eyes, 90.0, false).is_err());
        assert!(views.rename(&table, "Bar").is_err());
        assert!(views.delete(&table).is_err());
        later.is_left();
    }

    #[test]
    fn reference() {
        let desk = Desk::new();
        let (folder, limits) = (desk.folder(), Limits::default());
        let mut picture = std::io::Cursor::new(Vec::new());
        let pixels = image::RgbImage::new(4, 4);
        pixels
            .write_to(&mut picture, image::ImageFormat::Png)
            .unwrap();
        let picture = Taken::of_bytes(picture.into_inner(), &limits).unwrap();
        let sight = Sight {
            target: [0.0, 0.5, 0.0],
            yaw: 30.0,
            pitch: 10.0,
            distance: 2.0,
            field_of_view: 40.0,
        };
        let references = References::of(&folder).unwrap();
        let chair = desk.at("project/chair.glb");
        let shop = references.add(&chair, "Shop", &picture, sight, Placed::default());
        let shop = shop.unwrap();
        let later = Later::over(desk.at("project").join(shop.path()));
        let listed = references.list().unwrap();
        assert_eq!((listed.references.len(), listed.unread.len()), (0, 1));
        assert_eq!(listed.unread[0].0, later.path);
        says_to_update(&listed.unread[0].1.to_string());
        assert!(references.rename(&shop, "Window").is_err());
        assert!(references.delete(&shop, &limits).is_err());
        assert!(references.has_picture(&shop));
        later.is_left();
    }

    #[test]
    fn export() {
        let desk = Desk::new();
        let exports = Exports::of(&desk.folder()).unwrap();
        let script = desk.at("project/stool.luau");
        let settings = Choices::default();
        let inputs = Inputs {
            script: &script,
            variant: None,
            settings: &settings,
            detail: Detail::Fine,
            files: &[],
        };
        let origin = exports.origin(&inputs).unwrap();
        // As the command does it.
        let export = |file: &str| {
            let (file, before) = exports.target(&origin, file, true)?;
            exports.write(&origin, &file, before.as_ref(), &model("stool"))
        };
        let written = export("made.glb").unwrap().export;
        let later = Later::over(desk.at("project").join(written.record_path()));
        let listed = exports.list().unwrap();
        assert_eq!((listed.exports.len(), listed.unread.len()), (0, 1));
        assert_eq!(listed.unread[0].0, later.path);
        says_to_update(&listed.unread[0].1.to_string());

        // Whether its file is there, the same, or gone: a second record would say it too, and the later
        // Kassets could then write neither.
        let is_refused = || {
            later.is_named(&export("made.glb").unwrap_err().to_string());
            let records = later.path.parent().unwrap();
            assert_eq!(fs::read_dir(records).unwrap().count(), 1);
            later.is_left();
        };
        is_refused();
        fs::remove_file(desk.at("project/made.glb")).unwrap();
        is_refused();
        assert!(!desk.at("project/made.glb").exists());
        // Another file is not its business.
        export("other.glb").unwrap();
        later.is_left();
    }

    #[test]
    fn trusted_list() {
        let desk = Desk::new();
        let (trust, folder) = (desk.trust(), desk.folder());
        trust.trust(&asked(&trust, &folder)).unwrap();
        let later = Later::over(trust.file());
        // Nothing of it counts: it may say less than it seems to.
        let question = asked(&trust, &folder);
        later.is_named(&question.why().unwrap().to_string());
        later.is_named(&trust.trust(&question).unwrap_err().to_string());
        later.is_named(&trust.remove(folder.root()).unwrap_err().to_string());
        later.is_left();
    }

    #[test]
    fn text() {
        let desk = Desk::new();
        let (folder, unsaved) = (desk.folder(), Unsaved::beside(&desk.state()));
        let script = desk.at("project/stool.luau");
        let typed = Text {
            script: script.clone(),
            model: script.clone(),
            base: number_of(""),
            text: "typed".into(),
        };
        unsaved.keep(&typed).unwrap();
        let mut files = fs::read_dir(desk.at("state/kassets/texts")).unwrap();
        let later = Later::over(files.next().unwrap().unwrap().path());
        let listed = unsaved.list(&folder).unwrap();
        assert_eq!((listed.texts.len(), listed.unread.len()), (0, 1));
        later.is_named(&listed.unread[0]);

        let other = Text {
            text: "another".into(),
            ..typed
        };
        let kept = unsaved.keep(&other);
        later.is_left();
        says_to_update(&kept.unwrap_err().to_string());
        // The script is saved, or its text thrown away: that was the text of this window.
        unsaved.forget(&script).unwrap();
        later.is_left();
    }
}

/// `kassets.toml` and the files of the user that hold no work have no version: what is added there has
/// a name of its own.
#[test]
fn what_a_later_version_adds_to_a_file_without_one_stays() {
    let desk = Desk::new();
    let (folder, state) = (desk.folder(), desk.state());
    let added = "\n[later]\na = 1 # why\n";
    let kassets = desk.at("project/kassets.toml");
    let settings = desk.at("state/settings.toml");
    state::keep_last_folder(&state, folder.root()).unwrap();
    state::keep_folder(&state, folder.root(), &state::FolderState::default()).unwrap();
    let mut folders = fs::read_dir(desk.at("state/kassets/folders")).unwrap();
    let left = folders.next().unwrap().unwrap().path();
    fs::write(&settings, "channel = \"beta\"\n").unwrap();
    let files = [&kassets, &state, &left, &settings];
    for file in files {
        let text = fs::read_to_string(file).unwrap();
        fs::write(file, text + added).unwrap();
    }

    let factor = BTreeMap::from([("chair.glb".to_owned(), Some(2.0))]);
    project::correct(&folder, &factor).unwrap();
    let limits = BTreeMap::from([(Kind::Parts, Some(Allowed::Most(3.0)))]);
    project::limit(&folder, Some("Seats"), &limits).unwrap();
    state::keep_window(&state, &state::WindowState::default()).unwrap();
    let words = state::FolderState {
        words: "stool".to_owned(),
        ..state::FolderState::default()
    };
    state::keep_folder(&state, folder.root(), &words).unwrap();
    let mut user = UserSettings::read(&settings).unwrap();
    user.set_channel(Channel::Next);
    user.write(&settings).unwrap();
    for file in files {
        let text = fs::read_to_string(file).unwrap();
        assert!(text.contains(added), "{}: {text}", file.display());
    }
}
