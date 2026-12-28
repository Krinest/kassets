//! The one picture of a script: its islands, as the script lays them in metres, and where they lie.
//! See docs/one-picture.md.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::Project;
use kassets_core::Folder;
use kassets_core::Model;
use kassets_core::layout::{self, Asked, Island, Picture, Texels, lay};
use kassets_core::trust::Runnable;
use kassets_script::{Files, Limits, ScriptErrorKind, Stop};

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
    let project = Project::new(&[("stool.luau", STOOL)]);
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    project
}

fn picture_of(project: &Project) -> (Model, Picture) {
    let made = project
        .model("stool.luau")
        .unwrap_or_else(|error| panic!("{error}"));
    let asked = made.picture.expect("the script asks for a picture");
    let model = made.reading.model;
    let picture = Picture::of(&model, asked);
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
        ("Demo chair", "chair.luau"),
        ("Demo corner", "corner/corner.luau"),
    ] {
        let model = demo(script);
        let islands = layout::islands(
            &model,
            Asked {
                density: 512,
                distances: None,
            },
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
