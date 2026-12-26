//! The views of a project: one file for each, that is the user's.

use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::Folder;
use kassets_core::changes::text::TextError;
use kassets_core::eyes::EyeLevel;
use kassets_core::project::{self, FILE};
use kassets_core::views::{KeptError, LONGEST_NAME, TAKEN, VIEWS, View, ViewError, Views};

struct Home(tempfile::TempDir);

const EYES: EyeLevel = EyeLevel {
    height: 1.2,
    distance: 2.5,
    field_of_view: 45.0,
};

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        fs::create_dir_all(home.path("project/seats/wood")).unwrap();
        home
    }

    /// The real path, as the core gives it.
    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(path)
    }

    fn from(&self, folder: &str) -> Views {
        Views::of(&Folder::open(&self.path(folder)).unwrap())
    }

    fn views(&self) -> Views {
        self.from("project")
    }

    fn file(&self, view: &View) -> PathBuf {
        self.views().path_of(view).unwrap()
    }

    fn text(&self, view: &View) -> String {
        fs::read_to_string(self.file(view)).unwrap()
    }

    /// Writes a view by hand, and gives the name of its file.
    fn by_hand(&self, file: &str, text: &str) -> PathBuf {
        let folder = self.path("project").join(VIEWS);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{file}.toml"));
        fs::write(&path, text).unwrap();
        path
    }

    fn count(&self) -> usize {
        let folder = fs::read_dir(self.path("project").join(VIEWS));
        folder.map_or(0, Iterator::count)
    }
}

fn names(views: &Views) -> Vec<String> {
    let listed = views.list().unwrap();
    assert!(listed.unread.is_empty() && !listed.cut);
    listed.views.into_iter().map(|view| view.name).collect()
}

#[test]
fn a_view_is_kept_and_read_again() {
    let home = Home::new();
    let views = home.views();
    assert!(names(&views).is_empty());
    // To look writes nothing.
    assert!(!home.path("project/kassets").exists());

    let kept = views
        .keep(" Across the table ", EYES, -90.0, false)
        .unwrap();
    assert!(kept.file.starts_with("across-the-table-"), "{}", kept.file);
    assert_eq!(kept.file.len(), "across-the-table-".len() + 4);
    assert_eq!(
        home.text(&kept),
        "version = 1\nname = \"Across the table\"\nheight = 1.2\ndistance = 2.5\nfov = 45\n\
         direction = -90\n"
    );
    let read = views.open(&kept.file).unwrap();
    assert_eq!(read, kept);
    assert_eq!((read.eyes, read.direction), (EYES, -90.0));
    assert_eq!(views.list().unwrap().views, [kept]);

    // As a window turns, and as a hand may type: the same number to the last bit.
    for (at, value) in [0.1_f32 + 0.2, 1.0 / 3.0, 1e-7, 1e6, 0.0]
        .into_iter()
        .enumerate()
    {
        let eyes = EyeLevel {
            height: -value,
            distance: value.max(1e-30),
            field_of_view: 1.0 + 1.0 / (value + 1.0),
        };
        let kept = views
            .keep(&format!("{at}"), eyes, 725.3 + value, false)
            .unwrap();
        let read = views.open(&kept.file).unwrap();
        assert_eq!((read.eyes, read.direction), (eyes, 725.3 + value));
    }

    // What is not known stays, and so does all that is not changed.
    let text = "# mine\r\nfov=60.0 # wide\r\nlater = { a = [1, 2] }\r\nname = 'Table'\r\n\
                height = 1\r\ndistance = 2_0.5\r\ndirection = 0x10\r\n\r\n[more]\r\nfov = 3\r\n";
    home.by_hand("table", text);
    let read = views.open("table").unwrap();
    assert_eq!(read.eyes.distance, 20.5);
    assert_eq!((read.eyes.height, read.direction), (1.0, 16.0));
    let same = views
        .keep_over(&read, read.eyes, read.direction, false)
        .unwrap();
    assert_eq!(home.text(&same), text);
    let eyes = EyeLevel {
        field_of_view: 45.5,
        ..read.eyes
    };
    let over = views.keep_over(&same, eyes, 35.0, false).unwrap();
    let expected = text.replace("fov=60.0", "fov=45.5").replace("0x10", "35");
    assert_eq!(home.text(&over), expected);
    let named = views.rename(&over, "Bar \"2\"").unwrap();
    let expected = expected.replace("'Table'", "\"Bar \\\"2\\\"\"");
    assert_eq!(home.text(&named), expected);
    assert_eq!((named.file.as_str(), named.eyes), ("table", eyes));
    assert_eq!(views.open("table").unwrap(), named);
}

#[test]
fn a_view_is_kept_with_the_light_of_the_inside() {
    let home = Home::new();
    let views = home.views();
    let kept = views.keep("Room", EYES, 0.0, true).unwrap();
    let text = home.text(&kept);
    assert!(
        text.ends_with("direction = 0\nlight = \"inside\"\n"),
        "{text}"
    );
    assert!(kept.is_inside);
    assert_eq!(views.open(&kept.file).unwrap(), kept);
    let usual = views.keep_over(&kept, EYES, 0.0, false).unwrap();
    assert!(!usual.is_inside);
    assert_eq!(home.text(&usual), text.replace("inside", "usual"));

    // A line that is not there comes before the others, which keep every byte.
    let by_hand = "# mine\r\nname = 'Hall' # long\r\nheight = 1.20\r\ndistance = 2.5\r\n\
                   fov = 45\r\ndirection = 0\r\n";
    home.by_hand("hall", by_hand);
    let read = views.open("hall").unwrap();
    assert!(!read.is_inside);
    let inside = views.keep_over(&read, EYES, 0.0, true).unwrap();
    let expected = by_hand.replace("height", "light = \"inside\"\r\nheight");
    assert_eq!(home.text(&inside), expected);

    // One that is not known is the usual one, and stays as long as nobody chooses another.
    let later = by_hand.replace("fov", "light = \"dusk\"\r\nfov");
    home.by_hand("hall", &later);
    let read = views.open("hall").unwrap();
    assert!(!read.is_inside);
    let same = views.keep_over(&read, EYES, 0.0, false).unwrap();
    assert_eq!(home.text(&same), later);
}

#[test]
fn a_view_is_the_same_from_any_folder_of_the_project() {
    let home = Home::new();
    // Without anything of Kassets above, the opened folder is the project.
    let seats = home.path("project/seats");
    assert_eq!(home.from("project/seats").root(), seats);

    // The views alone say where the project is.
    let kept = home.views().keep("Table", EYES, 0.0, false).unwrap();
    for folder in ["project", "project/seats", "project/seats/wood"] {
        let views = home.from(folder);
        assert_eq!(views.root(), home.path("project"));
        assert_eq!(views.open(&kept.file).unwrap(), kept);
    }
    home.from("project/seats/wood")
        .keep("Bar", EYES, 0.0, false)
        .unwrap();
    assert_eq!(names(&home.views()), ["Bar", "Table"]);
    assert!(!seats.join("kassets").exists());
    let file = project::file_of(&Folder::open(&seats).unwrap());
    assert_eq!(file, home.path("project").join(FILE));

    // A repository is not left, and is the project itself.
    fs::create_dir(seats.join(".git")).unwrap();
    assert_eq!(home.from("project/seats/wood").root(), seats);
}

#[test]
fn two_views_of_the_same_name_are_told_apart() {
    let home = Home::new();
    let views = home.views();
    let first = views.keep("Table", EYES, 0.0, false).unwrap();
    let second = views
        .keep("Table", EyeLevel::default(), 0.0, false)
        .unwrap();
    assert_ne!(first.file, second.file);
    assert_eq!(names(&views), ["Table", "Table"]);
    assert_eq!(views.open(&first.file).unwrap().eyes, EYES);
    assert_eq!(views.open(&second.file).unwrap(), second);
    views.rename(&second, "table").unwrap();
    assert_eq!(names(&views), ["Table", "table"]);
    assert_eq!(home.text(&first).matches("Table").count(), 1);
}

#[test]
fn a_view_that_makes_no_sense_is_refused() {
    let home = Home::new();
    let views = home.views();
    let right = "name = \"Table\"\nheight = 1.2\ndistance = 2.5\nfov = 45\ndirection = 0\n";
    let long = "a".repeat(LONGEST_NAME + 1);
    for (from, to, said) in [
        ("distance = 2.5", "distance = 0", "line 3: `distance`"),
        ("distance = 2.5", "distance = \"2.5\"", "line 3: `distance`"),
        ("distance = 2.5\n", "", "`distance` is not there"),
        ("height = 1.2", "height = 1e9", "line 2: `height`"),
        ("height = 1.2", "height = nan", "line 2: `height`"),
        ("fov = 45", "fov = 180", "line 4: `fov`"),
        ("fov = 45", "fov = [45]", "line 4: `fov`"),
        ("fov = 45", "[fov]", "line 4: `fov`"),
        ("direction = 0", "direction = inf", "line 5: `direction`"),
        (
            "direction = 0",
            "direction = \"front\"",
            "line 5: `direction`",
        ),
        ("direction = 0", "direction =", "line 5: "),
        ("direction = 0", "fov = 45", "line "),
        ("\"Table\"", "\" \"", "line 1: `name`"),
        ("Table", long.as_str(), "line 1: `name`"),
        ("name", "version = 0\nname", "`version` is not one"),
    ] {
        let text = right.replace(from, to);
        let path = home.by_hand("wrong", &text);
        let why = views.open("wrong").unwrap_err().to_string();
        assert!(why.contains(said), "{text}: {why}");
        // It does not stop the others, and is not written over.
        let kept = views.keep("Other", EYES, 0.0, false).unwrap();
        let listed = views.list().unwrap();
        assert_eq!(listed.views, std::slice::from_ref(&kept));
        assert_eq!(listed.unread.len(), 1);
        assert_eq!(listed.unread[0].0, path);
        assert_eq!(listed.unread[0].1.to_string(), why);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        views.delete(&kept).unwrap();
    }

    // Read before it was one: it is not written over either.
    let path = home.by_hand("wrong", right);
    let read = views.open("wrong").unwrap();
    for text in ["fov = 0\n", "version = 2\nname = \"Table\"\n", right] {
        // The last one is the same but for a comment.
        let text = format!("{text}# mine\n");
        fs::write(&path, &text).unwrap();
        for done in [
            views.keep_over(&read, EYES, 1.0, false).map(drop),
            views.rename(&read, "Bar").map(drop),
            views.delete(&read).map(drop),
        ] {
            let is_said = matches!(done, Err(ViewError::Kept(KeptError::Changed)));
            assert!(is_said, "{done:?}");
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
    fs::write(&path, "version = 2\nheight = \"tall\"\n").unwrap();
    let newer = views.open("wrong").unwrap_err();
    let is_newer = matches!(newer, ViewError::Kept(KeptError::Text(TextError::Newer(2))));
    assert!(is_newer, "{newer:?}");
    fs::write(&path, format!("{right}#{}", " ".repeat(64 << 10))).unwrap();
    let too_large = ViewError::Kept(KeptError::Text(TextError::TooLarge)).to_string();
    assert_eq!(views.open("wrong").unwrap_err().to_string(), too_large);
    assert_eq!(views.list().unwrap().unread[0].1.to_string(), too_large);

    // Nor is one kept.
    let count = home.count();
    for (eyes, direction) in [
        (
            EyeLevel {
                height: f32::NAN,
                ..EYES
            },
            0.0,
        ),
        (
            EyeLevel {
                distance: -1.0,
                ..EYES
            },
            0.0,
        ),
        (
            EyeLevel {
                field_of_view: 0.5,
                ..EYES
            },
            0.0,
        ),
        (EYES, f32::INFINITY),
    ] {
        let kept = views.keep("Table", eyes, direction, false);
        assert!(matches!(kept, Err(ViewError::Number(_))), "{kept:?}");
    }
    for name in ["", " \t", "a\nb", long.as_str()] {
        let kept = views.keep(name, EYES, 0.0, false);
        let is_said = matches!(kept, Err(ViewError::Kept(KeptError::NotAName)));
        assert!(is_said, "{kept:?}");
    }
    for file in ["", "..", "../wrong", ".wrong", "gone", "a/b"] {
        let opened = views.open(file);
        let is_said = matches!(opened, Err(ViewError::Kept(KeptError::NotThere)));
        assert!(is_said, "{file}: {opened:?}");
    }
    assert_eq!(home.count(), count);
}

#[test]
fn a_view_cannot_take_a_name_of_the_command_line() {
    let home = Home::new();
    let views = home.views();
    let others = [
        "Front",
        "TOP",
        " B\u{e2}ck ",
        "e\u{301}ye level",
        "Three_Quarters",
    ];
    for name in TAKEN.into_iter().chain(others) {
        let kept = views.keep(name, EYES, 0.0, false);
        assert!(matches!(kept, Err(ViewError::Taken(_))), "{name}: {kept:?}");
    }
    assert!(!home.path("project/kassets").exists());
    let kept = views.keep("Front desk", EYES, 0.0, false).unwrap();
    let named = views.rename(&kept, "FRONT");
    assert!(matches!(named, Err(ViewError::Taken("front"))), "{named:?}");
    assert_eq!(views.open(&kept.file).unwrap(), kept);

    // One written by hand is there, to be renamed.
    home.by_hand("mine", &home.text(&kept).replace("Front desk", "Front"));
    let read = views.open("mine").unwrap();
    assert_eq!(read.name, "Front");
    assert_eq!(views.rename(&read, "Mine").unwrap().name, "Mine");
}

#[test]
fn a_deleted_view_is_put_back() {
    let home = Home::new();
    let views = home.views();
    let kept = views.keep("Table", EYES, 0.0, false).unwrap();
    let odd = format!("# mine\r\n{}", home.text(&kept));
    fs::write(home.file(&kept), &odd).unwrap();
    let read = views.open(&kept.file).unwrap();
    let deleted = views.delete(&read).unwrap();
    assert_eq!(home.count(), 0);
    let twice = views.delete(&read);
    assert!(matches!(twice, Err(ViewError::Kept(_))), "{twice:?}");

    // Even once the folder is gone too.
    fs::remove_dir_all(home.path("project/kassets")).unwrap();
    assert_eq!(views.put_back(&deleted).unwrap(), read);
    assert_eq!(home.text(&kept), odd);
    // Twice is once, and what took its place is left.
    views.put_back(&deleted).unwrap();
    fs::write(home.file(&kept), "mine").unwrap();
    let back = views.put_back(&deleted);
    let is_said = matches!(back, Err(ViewError::Kept(KeptError::Changed)));
    assert!(is_said, "{back:?}");
    assert_eq!(home.text(&kept), "mine");
    assert_eq!(home.count(), 1);
}

#[test]
fn what_was_written_last_is_taken_back() {
    let home = Home::new();
    let views = home.views();
    let made = views.not_there();
    let kept = views.keep("Table", EYES, 0.0, false).unwrap();
    // Nothing is left of the first one, nor of its folders.
    views.take_back(&kept, None, &made).unwrap();
    assert!(!home.path("project/kassets").exists());

    let kept = views.keep("Table", EYES, 0.0, false).unwrap();
    let odd = format!("# mine\r\n{}", home.text(&kept));
    fs::write(home.file(&kept), &odd).unwrap();
    let read = views.open(&kept.file).unwrap();
    let renamed = views.rename(&read, "Bar").unwrap();
    let over = views.keep_over(&renamed, EYES, 90.0, false).unwrap();
    views.take_back(&over, Some(&renamed), &[]).unwrap();
    assert_eq!(views.open(&kept.file).unwrap(), renamed);
    views.take_back(&renamed, Some(&read), &[]).unwrap();
    assert_eq!(home.text(&kept), odd);

    // What something else wrote since is left.
    fs::write(home.file(&kept), "mine").unwrap();
    for before in [None, Some(&read)] {
        let taken = views.take_back(&renamed, before, &[]);
        let is_said = matches!(taken, Err(ViewError::Kept(KeptError::Changed)));
        assert!(is_said, "{taken:?}");
    }
    assert_eq!(home.text(&kept), "mine");
}

#[cfg(unix)]
#[test]
fn no_link_is_followed_to_a_view() {
    use std::os::unix::fs::symlink;
    let home = Home::new();
    let views = home.views();
    let kept = views.keep("Table", EYES, 0.0, false).unwrap();
    let is_link = |done: Result<(), ViewError>| {
        let is_said = matches!(done, Err(ViewError::Kept(KeptError::Link(_))));
        assert!(is_said, "{done:?}");
    };
    let away = home.path("away.toml");
    fs::rename(home.file(&kept), &away).unwrap();
    symlink(&away, home.file(&kept)).unwrap();
    is_link(views.open(&kept.file).map(drop));
    is_link(views.keep_over(&kept, EYES, 9.0, false).map(drop));
    is_link(views.delete(&kept).map(drop));
    assert_eq!(views.list().unwrap().unread.len(), 1);
    assert!(fs::read_to_string(&away).unwrap().contains("Table"));

    let folder: &Path = &home.path("project").join(VIEWS);
    fs::remove_dir_all(folder).unwrap();
    symlink(home.path("project/seats"), folder).unwrap();
    is_link(views.keep("Bar", EYES, 0.0, false).map(drop));
    is_link(views.list().map(drop));
    let seats = fs::read_dir(home.path("project/seats")).unwrap();
    assert_eq!(seats.count(), 1);
}
