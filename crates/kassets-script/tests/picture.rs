//! The one picture of a script: its islands, as the script lays them in metres, and where they lie.
//! See docs/one-picture.md.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::Project;
use kassets_core::Folder;
use kassets_core::Model;
use kassets_core::distances::Distances;
use kassets_core::export::painting;
use kassets_core::layout::{self, Asked, Island, Picture, Signs, Texels, lay};
use kassets_core::solids::Detail;
use kassets_core::trust::Runnable;
use kassets_script::{Asked as Run, Files, Given, Limits, Made, ScriptErrorKind, Shared, Stop};

/// A stool of oak, whose picture is a file, and of rubber, which is one colour.
const STOOL: &str = r##"
local oak = ka.material("oak", { texture = { color = "./textures/fabric_basecolor.png" }, pattern = 0.3 })
local rubber = ka.material("rubber", { tint = "#313235", roughness = 0.62 })
return ka.model({
	version = 1,
	picture = { density = 256 },
	make = function(s)
		local leg = ka.box(0.03, 0.42, 0.03, { round = 0.004 }):move(0.15, 0.21, 0.15):paint(oak)
		local foot = ka.box(0.04, 0.01, 0.04):move(0.15, 0.005, 0.15):paint(rubber)
		return ka.part("stool", {
			ka.part("seat", { ka.box(0.4, 0.03, 0.4, { round = 0.005 }):move(0, 0.435, 0):paint(oak) }),
			ka.part("leg_1", { leg, foot }),
			ka.part("leg_2", { leg:mirror("x"), foot:mirror("x") }),
		})
	end,
})
"##;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn stool() -> Project {
    let project = Project::new(&[("stool.kasset", STOOL)]);
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    project
}

fn picture_of(project: &Project) -> (Model, Picture) {
    let made = project
        .model("stool.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    let asked = made.picture.expect("the script asks for a picture");
    let model = made.reading.model;
    let picture = Picture::of(&model, asked, &made.signs);
    (model, picture)
}

#[test]
fn the_same_script_gives_the_same_layout() {
    let (model, picture) = picture_of(&stool());
    assert_eq!(
        picture.asked,
        Asked {
            density: 256,
            distances: None
        }
    );
    let layout = picture.layout.clone().unwrap_or_else(|why| panic!("{why}"));
    // Of another run, in another folder.
    let (_, again) = picture_of(&stool());
    assert_eq!(picture, again);
    // The islands in another order lie where they lay.
    let mut reversed = picture.islands.clone();
    reversed.reverse();
    let mut places = lay(&reversed).unwrap().places;
    places.reverse();
    assert_eq!(places, layout.places);
    // Oak has texels, rubber one block.
    let texels = |name: &str| {
        let islands = picture.islands.iter().filter(|it| it.material == name);
        islands.map(|it| it.texels).collect::<Vec<_>>()
    };
    assert!(texels("oak").iter().all(|it| *it == Texels::ByMetre(256.0)));
    assert!(!texels("rubber").is_empty());
    assert!(texels("rubber").iter().all(|it| *it == Texels::Plain));
    let on = layout::on_triangles(&model, &picture.islands, &layout).unwrap();
    assert!(on > 0 && on < u64::from(layout.width) * u64::from(layout.height));
}

#[test]
fn a_picture_asks_for_a_density_within_its_limits() {
    for (picture, says) in [
        (
            "{ density = 8 }",
            "\"density\" of \"picture\" of ka.model is 8: from 16 to 4096",
        ),
        ("{ density = 100.5 }", "a whole number is asked for"),
        ("{ }", "\"picture\" of ka.model needs \"density\""),
        (
            "{ density = 64, size = 2 }",
            "has no \"size\": it takes \"density\"",
        ),
        ("512", "\"picture\" of ka.model is a number"),
    ] {
        let script = format!(
            "return ka.model({{ version = 1, picture = {picture}, make = function(s) return ka.point('a') end }})"
        );
        let error = common::error_of(&script);
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{picture}: {error}");
        assert!(error.what.contains(says), "{picture}: {error}");
    }
}

/// The model of a script of the demo, as written.
fn demo(script: &str) -> Model {
    let folder = Folder::open(&root().join("assets/demo")).unwrap();
    let runnable = Runnable::named(&folder, &folder.root().join(script)).unwrap();
    let asked = kassets_script::Asked::default();
    let mut files = Files::default();
    // The corner takes some seconds without optimisation.
    let limits = Limits {
        time: Duration::from_secs(60),
        ..Limits::default()
    };
    let made = kassets_script::model(&runnable, &asked, &limits, &Stop::default(), &mut files);
    made.unwrap_or_else(|error| panic!("{script}: {error}"))
        .reading
        .model
}

/// What a plain material spares, measured on the demo at 512 texels by metre: the picture when its
/// islands are laid as any other, and when they take one block. The figures are in the page.
#[test]
fn a_plain_material_spares_texels_in_the_demo() {
    for (name, script) in [
        ("Demo chair", "chair.kasset"),
        ("Demo corner", "corner/corner.kasset"),
    ] {
        let model = demo(script);
        let islands = layout::islands(
            &model,
            Asked {
                density: 512,
                distances: None,
            },
            &Signs::new(),
        );
        let as_any: Vec<Island> = islands
            .iter()
            .map(|island| Island {
                texels: Texels::ByMetre(512.0),
                ..island.clone()
            })
            .collect();
        let mut said = Vec::new();
        let mut areas = Vec::new();
        for (how, islands) in [("before", &as_any), ("after", &islands)] {
            let layout = lay(islands).unwrap_or_else(|why| panic!("{name}: {why}"));
            let on = layout::on_triangles(&model, islands, &layout).unwrap();
            let all = u64::from(layout.width) * u64::from(layout.height);
            let mut own: Vec<_> = layout.places.iter().map(|it| it.at).collect();
            own.sort_unstable();
            own.dedup();
            said.push(format!(
                "{name}, {how}: {} x {}, {:.0} % on a triangle, {} islands, {} rectangles",
                layout.width,
                layout.height,
                on as f64 / all as f64 * 100.0,
                islands.len(),
                own.len()
            ));
            areas.push(all);
        }
        println!("{}", said.join("\n"));
        assert!(areas[1] <= areas[0], "{said:?}");
    }
}

/// A crate of oak, with a lid of oak wider than the crate that only one setting has.
const CRATE: &str = r##"
local oak = ka.material("oak", { texture = { color = "./textures/fabric_basecolor.png" }, pattern = 0.3 })
return ka.model({
	version = 1,
	settings = {
		ka.switch("lid", false),
		ka.length("width", 0.5, { min = 0.3, max = 1 }),
	},
	picture = { density = 128, settings = { { lid = true } } },
	make = function(s)
		local shapes = { ka.box(s.width, 0.4, 0.4):paint(oak) }
		if s.lid then
			shapes[2] = ka.box(1.2, 0.02, 1.2):move(0, 0.21, 0):paint(oak)
		end
		return ka.part("crate", shapes)
	end,
})
"##;

fn crate_with(script: &str) -> Project {
    let project = Project::new(&[("crate.kasset", script)]);
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    project
}

/// The model of the crate with these settings, and the picture it shares.
fn shared_of(project: &Project, settings: &[(&str, Given)]) -> (Made, Shared) {
    let settings = settings
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()));
    let asked = Run {
        settings: settings.collect(),
        ..Run::default()
    };
    let made = project.model_with("crate.kasset", &asked).0;
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let run = |asked: &Run| project.model_with("crate.kasset", asked).0;
    let wanted = made.picture.expect("the script asks for a picture");
    let mut shared = Shared::of(wanted, &made.sharing, Detail::Fine, run);
    shared.picture_of(&made.settings);
    (made, shared)
}

#[test]
fn a_surface_of_one_setting_has_texels_of_its_own() {
    let project = crate_with(CRATE);
    let (_, mut shared) = shared_of(&project, &[]);
    let (with_lid, _) = shared_of(&project, &[("lid", Given::Switch(true))]);
    let picture = shared.picture.clone();
    let layout = picture.layout.clone().unwrap_or_else(|why| panic!("{why}"));
    let written = picture.shown.clone();
    let lid = shared
        .picture_of(&with_lid.settings)
        .expect("it is among them")
        .shown
        .clone();
    assert!(!written.is_empty() && !lid.is_empty() && written != lid);
    let at = |island: usize| layout.places[island].at;
    // What both have lies at one place; the lid has texels that the crate alone has not.
    let mut own = 0;
    for island in lid {
        let of_lid = &picture.islands[island];
        let same = written.clone().find(|&it| picture.islands[it] == *of_lid);
        match same {
            Some(same) => assert_eq!(layout.places[same], layout.places[island]),
            None if written.clone().all(|it| at(it) != at(island)) => own += 1,
            None => {}
        }
    }
    assert!(own > 0, "{layout:?}");
}

#[test]
fn each_setting_gives_the_same_picture() {
    let project = crate_with(CRATE);
    let (_, written) = shared_of(&project, &[]);
    let (_, lid) = shared_of(&project, &[("lid", Given::Switch(true))]);
    let layout = written
        .picture
        .layout
        .clone()
        .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(lid.picture.layout, Ok(layout));
    assert_eq!(lid.picture.islands, written.picture.islands);
    assert_ne!(lid.picture.shown, written.picture.shown);
    // Of another folder, in another run.
    let (_, again) = shared_of(&crate_with(CRATE), &[("lid", Given::Switch(true))]);
    assert_eq!(again.picture, lid.picture);
}

#[test]
fn the_settings_of_a_picture_are_checked() {
    let seventeen = vec!["{ lid = true }"; 17].join(", ");
    for (settings, says) in [
        ("3", "\"settings\" of \"picture\" of ka.model is a number"),
        (
            "{ 3 }",
            "thing 1 of \"settings\" of \"picture\" of ka.model is a number",
        ),
        (&*format!("{{ {seventeen} }}"), "has 17 things: 16 at most"),
        ("{ { size = 1 } }", "there is no setting \"size\""),
        ("{ { detail = \"light\" } }", "the detail of the model"),
    ] {
        let script = CRATE.replace("{ { lid = true } }", settings);
        let error = crate_with(&script).model("crate.kasset").unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{settings}: {error}");
        assert!(error.what.contains(says), "{settings}: {error}");
    }
    // One that gives no model is said with its settings, and nothing is laid.
    let script = CRATE.replace("{ { lid = true } }", "{ { lid = true }, { width = 5 } }");
    let project = crate_with(&script);
    let (_, shared) = shared_of(&project, &[]);
    let why = shared.picture.layout.unwrap_err().to_string();
    assert!(why.contains("width=5") && why.contains("from 0.3"), "{why}");
}

/// The pictures of the stool as it is written, painted, and the picture they are of.
fn painted_stool(script: &str) -> (Picture, painting::Painted, Vec<u8>) {
    let project = Project::new(&[("stool.kasset", script)]);
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    let made = project
        .model("stool.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    let asked = made.picture.expect("the script asks for a picture");
    let model = &made.reading.model;
    let picture = Picture::of(model, asked, &made.signs);
    let runs = [painting::Run {
        model,
        islands: 0..picture.islands.len(),
        numbers: &made.numbers,
        signs: &made.signs,
    }];
    let limits = kassets_core::Limits::default();
    let painted = painting::paint(&runs, &picture, &limits, &|| true);
    let painted = painted.unwrap_or_else(|why| panic!("{why}"));
    let distances = Distances::of(&[model], asked, &|| true).unwrap();
    let pictures = painted.clone().into_pictures(&distances, &|| true).unwrap();
    (picture, painted, pictures.orm)
}

/// How a PNG holds its colours, as its header says: red, green and blue, with alpha or not.
const RGB: u8 = 2;
const RGBA: u8 = 6;

fn colours_of(png: &[u8]) -> u8 {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    png[25]
}

/// The numbers of the rectangles of a material, in the alpha of the picture of occlusion, roughness and
/// metal.
fn numbers_of(picture: &Picture, painted: &painting::Painted, material: &str) -> Vec<u8> {
    let layout = picture.layout.as_ref().unwrap();
    let mut found = Vec::new();
    for (island, place) in picture.islands.iter().zip(&layout.places) {
        if island.material != material {
            continue;
        }
        for y in place.at[1]..place.at[1] + place.size[1] {
            for x in place.at[0]..place.at[0] + place.size[0] {
                found.push(painted.orm[(y * layout.width + x) as usize][3]);
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn a_number_for_the_engine_is_in_the_alpha() {
    let script = STOOL
        .replace("pattern = 0.3 })", "pattern = 0.3, engine = 0.5 })")
        .replace("roughness = 0.62 })", "roughness = 0.62, engine = 0 })");
    let (picture, painted, orm) = painted_stool(&script);
    assert!(painted.has_numbers);
    assert_eq!(numbers_of(&picture, &painted, "oak"), [128]);
    assert_eq!(numbers_of(&picture, &painted, "rubber"), [0]);
    assert_eq!(colours_of(&orm), RGBA);
    // Kassets never reads it: the rest is the same.
    let (_, without, _) = painted_stool(STOOL);
    let rest = |painted: &painting::Painted| {
        let orm = painted.orm.iter().map(|[o, r, m, _]| [*o, *r, *m]);
        (
            painted.colour.clone(),
            painted.normals.clone(),
            orm.collect::<Vec<_>>(),
        )
    };
    assert_eq!(rest(&painted), rest(&without));
    // From 0 to 1.
    let script = STOOL.replace("roughness = 0.62 })", "roughness = 0.62, engine = 2 })");
    let project = Project::new(&[("stool.kasset", &script)]);
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    let error = project.model("stool.kasset").unwrap_err();
    assert!(error.what.contains("\"engine\""), "{error}");
}

#[test]
fn without_a_number_there_is_no_alpha() {
    let (picture, painted, orm) = painted_stool(STOOL);
    assert!(!painted.has_numbers);
    assert_eq!(numbers_of(&picture, &painted, "oak"), [255]);
    assert_eq!(colours_of(&orm), RGB);
}
