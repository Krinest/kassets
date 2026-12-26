//! The zones that are kept with the changes: their text, how they are found again on a model, and what
//! an export makes of them.

#[allow(dead_code)]
mod shapes;

use kassets_core::changes::text::{read, read_zone, write};
use kassets_core::changes::{
    Changes, Giving, Piece, Places, Said, Settings, Share, Target, Tint, Trial, lost,
};
use kassets_core::export::as_seen;
use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::model::{Material, Mesh, Part, Surface};
use kassets_core::zones::{self, Step, Steps, Unfound, Worked};
use kassets_core::{Folder, Limits, Model};

fn target(object: &str, zone: &str) -> Target {
    Target::Zone {
        object: object.to_owned(),
        zone: zone.to_owned(),
    }
}

fn click(at: Vec3) -> Steps {
    Steps::new(vec![Step::Region { at, reach: None }]).unwrap()
}

fn rough(value: f32) -> Settings {
    Settings {
        roughness: Some(Said::To(Share::new(value).unwrap())),
        ..Settings::default()
    }
}

fn tint(color: [u8; 3]) -> Settings {
    Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    }
}

/// Objects at the root that all show one mesh, of one material.
fn model(mut surface: Surface, objects: &[(&str, Mat4)]) -> Model {
    surface.material = Some(0);
    surface.normals = vec![Vec3::Y; surface.positions.len()];
    let part = |(name, world): &(&str, Mat4)| Part {
        name: (*name).to_owned(),
        rank: 1,
        parent: None,
        local: *world,
        world: *world,
        mesh: Some(0),
        volume: None,
    };
    Model {
        parts: objects.iter().map(part).collect(),
        meshes: vec![Mesh {
            name: String::new(),
            surfaces: vec![surface],
        }],
        materials: vec![Material {
            name: "clay".into(),
            ..Material::default()
        }],
        ..Model::default()
    }
}

fn put(model: &mut Model, changes: &Changes) -> Vec<Unfound> {
    zones::put(model, changes, &mut Worked::default(), &|| true).unwrap()
}

/// The triangles that have half of the only zone.
fn found(model: &Model, on: usize) -> Vec<bool> {
    let owners = zones::owners(model, on, 0);
    owners.iter().map(Option::is_some).collect()
}

const TEXT: &str = r##"version = 1

[[change]]
on = "model"
roughness = 0.5

[[change]]
on = { object = "chair", zone = "Seat" }
steps = [
    { region = [0.0, 0.45, 0.1], reach = 0.3 },
    { region = [0.1, 0.45, 0.1] },
    { paint = [[0.1, 0.45, 0.3], [0.12, 0.45, 0.3]], radius = 0.04 },
    { erase = [[-0.25, 0.4, 0.0]], radius = 0.02 },
]
tint = "#3f6a8c"

[[change]]
on = { object = "chair", zone = "Arm" }
steps = [
    { region = [0.3, 0.6, 0.0] },
]
"##;

#[test]
fn a_zone_is_read_and_written_in_its_order() {
    let kept = read(TEXT).unwrap();
    assert_eq!(kept.wrong, []);
    let names: Vec<&Target> = kept.changes.zones().map(|(zone, _)| zone).collect();
    // By their order, and not by their names: the later one is over the other.
    assert_eq!(names, [&target("chair", "Seat"), &target("chair", "Arm")]);
    let steps = kept.changes.zone(names[0]).unwrap().list();
    assert_eq!(steps.len(), 4);
    let at = Vec3::new(0.0, 0.45, 0.1);
    let reach = Some(0.3);
    assert_eq!(steps[0], Step::Region { at, reach });
    assert_eq!(write(&kept.changes, &kept.unknown).unwrap(), TEXT);

    // The same zones in another order are other changes.
    let seat = names[0].clone();
    let mut other = kept.changes.clone();
    other.put_zone(seat.clone(), None);
    other.put_zone(seat.clone(), kept.changes.zone(&seat).cloned());
    other.put(seat.clone(), kept.changes.get(&seat));
    assert_ne!(other, kept.changes);
}

#[test]
fn what_is_not_known_of_a_zone_is_kept() {
    let text = TEXT.replace("reach = 0.3 },", "reach = 0.3 }, # by hand");
    let text = text.replace("tint =", "shine = 3\ntint =");
    let kept = read(&text).unwrap();
    assert_eq!(kept.wrong, []);
    let written = write(&kept.changes, &kept.unknown).unwrap();
    assert!(written.contains("# by hand") && written.contains("shine = 3"));
    assert_eq!(read(&written).unwrap().changes, kept.changes);

    // One whose steps are not understood changes nothing, and is as it was.
    let many = format!("steps = [{}]", "{ region = [0, 0, 0] }, ".repeat(1_001));
    for steps in [
        "",
        "steps = [{ region = [0, 0.4] }]",
        "steps = [{ region = [0, nan, 0] }]",
        "steps = [{ region = [0, 1e300, 0] }]",
        "steps = [{ region = [0, 0, 0], reach = 2 }]",
        "steps = [{ region = [0, 0, 0], smooth = true }]",
        "steps = [{ paint = [[0, 0, 0]], radius = 0 }]",
        "steps = [{ paint = [], radius = 1 }]",
        "steps = [{ lasso = [[0, 0, 0]] }]",
        &many,
    ] {
        let zone = format!("on = {{ object = \"chair\", zone = \"Seat\" }}\n{steps}\n");
        let kept = read(&format!("[[change]]\n{zone}tint = \"#ffffff\"\n")).unwrap();
        assert_eq!(kept.wrong.len(), 1, "{steps}");
        assert!(kept.changes.is_empty(), "{steps}");
        let written = write(&kept.changes, &kept.unknown).unwrap();
        assert!(written.contains(zone.trim_end()), "{written}");
    }

    // Neither is a second one of the same name, which is not the first one either.
    let twice = TEXT.replace("\"Arm\"", "\"Seat\"");
    let kept = read(&twice).unwrap();
    assert_eq!((kept.wrong.len(), kept.changes.zones().count()), (1, 1));
    let written = write(&kept.changes, &kept.unknown).unwrap();
    assert_eq!(written.matches("zone = \"Seat\"").count(), 2);
}

#[test]
fn a_zone_is_typed_in_one_line() {
    let typed = r##"{ object = "chair", steps = [{ region = [0, 0, 0] }], tint = "#3f6a8c", layer = [{ tint = "#ffffff" }] }"##;
    let one = read_zone("Seat", typed).unwrap();
    let seat = target("chair", "Seat");
    assert_eq!(one.get(&seat), tint([0x3f, 0x6a, 0x8c]));
    // It takes the place of the one of its name, over the others.
    let mut changes = read(TEXT).unwrap().changes;
    changes.take_zones(&one);
    let names: Vec<&Target> = changes.zones().map(|(zone, _)| zone).collect();
    assert_eq!(names, [&target("chair", "Arm"), &seat]);
    assert_eq!(changes.layers(&seat).list.len(), 1);
    let steps = "steps = [{ region = [0, 0, 0] }]";
    for wrong in [
        "3".to_owned(),
        format!("{{ {steps} }}"),
        "{ object = \"chair\" }".to_owned(),
        format!("{{ object = \"chair\", {steps}, tnit = \"#ffffff\" }}"),
        format!("{{ object = \"chair\", {steps}, tint = \"blue\" }}"),
        format!("{{ object = \"chair\", {steps} }}\nversion = 1"),
    ] {
        assert!(read_zone("Seat", &wrong).is_err(), "{wrong}");
    }
}

#[test]
fn a_seat_is_the_same_piece_whatever_the_mesh() {
    let chair = shapes::armchair();
    let first = chair.mesh(70);
    let shape = zones::Shape::new([&first.surface], Mat4::IDENTITY);
    let at = shape.hit(Vec3::new(0.0, 2.0, 0.05), Vec3::NEG_Y).unwrap();
    let mut changes = Changes::default();
    changes.put_zone(target("chair", "Seat"), Some(click(at.point)));
    // What `docs/zones.md` measures for a click on each of these meshes.
    for (cells, least) in [(70, 0.9), (55, 0.85), (40, 0.85), (25, 0.7)] {
        let made = chair.mesh(cells);
        let mut model = model(made.surface.clone(), &[("chair", Mat4::IDENTITY)]);
        assert_eq!(put(&mut model, &changes), []);
        // The faces of these meshes are about of one size.
        let found = found(&model, 0);
        let wanted = made.pieces.iter().map(|piece| *piece == chair.wanted);
        let two: Vec<(bool, bool)> = found.into_iter().zip(wanted).collect();
        let both = two.iter().filter(|(a, b)| *a && *b).count() as f64;
        let share = both / two.iter().filter(|(a, b)| *a || *b).count() as f64;
        assert!(share > least, "{cells} cells: {share:.2}");
    }
}

#[test]
fn an_object_that_moves_turns_or_grows_keeps_its_zone() {
    let chair = shapes::block_chair(0.1, false);
    let mut steps = click(Vec3::new(0.1, 0.35, 0.05)).list().to_vec();
    // In the unit of the object, whatever its size in the model.
    steps.push(Step::Paint {
        places: vec![Vec3::new(0.33, 0.6, 0.1)],
        radius: 0.02,
    });
    let mut changes = Changes::default();
    let steps = Steps::new(steps).unwrap();
    changes.put_zone(target("chair", "Seat"), Some(steps));
    let turned = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.4);
    let of = |scale: Vec3| Mat4::from_scale_rotation_translation(scale, turned, Vec3::splat(3.0));
    let mut plain = None;
    for world in [
        Mat4::IDENTITY,
        of(Vec3::ONE),
        of(Vec3::splat(0.01)),
        of(Vec3::splat(100.0)),
        of(Vec3::new(-1.0, 1.0, 1.0)),
        of(Vec3::new(1.6, 1.0, 1.0)),
    ] {
        let mut model = model(chair.surface.clone(), &[("chair", world)]);
        assert_eq!(put(&mut model, &changes), []);
        let found = found(&model, 0);
        assert!(found.contains(&true));
        assert_eq!(
            &found,
            plain.get_or_insert_with(|| found.clone()),
            "{world}"
        );
    }
}

#[test]
fn a_zone_takes_what_is_under_it() {
    let chair = shapes::block_chair(0.1, false);
    let mut model = model(
        chair.surface,
        &[("chair", Mat4::IDENTITY), ("twin", Mat4::IDENTITY)],
    );
    let seat = target("chair", "Seat");
    let clay = Target::MaterialOf {
        object: "chair".into(),
        material: "clay".into(),
    };
    let mut changes = Changes::default();
    changes.put_zone(seat.clone(), Some(click(Vec3::new(0.1, 0.35, 0.05))));
    changes.put(seat.clone(), tint([0, 0, 200]));
    changes.put(clay, rough(0.2));
    changes.put(Target::Object("chair".into()), tint([200, 0, 0]));

    // Before anybody looks for it, it is neither there nor gone.
    let places = Places::of(&model);
    assert!(!places.has(&seat));
    assert_eq!(places.looks(&changes).waiting(), []);
    assert_eq!(lost(&places, &[&changes]), []);

    assert_eq!(put(&mut model, &changes), []);
    let places = Places::of(&model);
    assert!(places.has(&seat) && !places.has(&target("twin", "Seat")));
    // Its path is that of an object, which it is not.
    assert!(!places.has(&Target::Object("chair/Seat".into())));
    let looks = places.looks(&changes);
    let material = Some(0);
    let on_seat = looks.of(Piece { part: 2, material });
    assert_eq!(on_seat.tint, Some(Tint([0, 0, 200])));
    assert_eq!(on_seat.roughness, Share::new(0.2));
}

#[test]
fn what_is_done_to_a_zone_is_undone() {
    let seat = target("chair", "Seat");
    let mut trial = Trial::default();
    trial.put_zone(seat.clone(), Some(click(Vec3::ZERO)));
    let first = trial.changes().clone();
    trial.put_zone(seat.clone(), Some(click(Vec3::X)));
    assert_ne!(trial.changes(), &first);
    assert!(trial.undo());
    assert_eq!(trial.changes(), &first);
    trial.put_zone(seat.clone(), None);
    assert!(trial.changes().is_empty());
    assert!(trial.undo() && trial.undo() && !trial.can_undo());
    assert!(trial.changes().is_empty());
}

/// It stays under the ones that were over it, and one step takes the name back.
#[test]
fn a_zone_has_another_name() {
    let [seat, side, pad] = ["Seat", "Side", "Pad"].map(|name| target("chair", name));
    let mut kept = Changes::default();
    kept.put_zone(seat.clone(), Some(click(Vec3::ZERO)));
    kept.put(seat.clone(), rough(0.2));
    kept.put_zone(side.clone(), Some(click(Vec3::X)));
    let mut trial = Trial::new(kept.clone());
    trial.rename_zone(&seat, "Pad");
    let changes = trial.changes();
    let zones: Vec<&Target> = changes.zones().map(|(zone, _)| zone).collect();
    assert_eq!(zones, [&pad, &side]);
    assert_eq!(changes.get(&pad), rough(0.2));
    assert_eq!(changes.zone(&pad), kept.zone(&seat));
    assert!(trial.undo() && !trial.can_undo());
    assert_eq!(trial.changes(), &kept);
    // What is not there has no name.
    trial.rename_zone(&pad, "Cushion");
    assert_eq!(trial.changes(), &kept);
}

#[test]
fn a_zone_follows_its_object_and_is_never_dropped() {
    let chair = shapes::block_chair(0.1, false);
    let mut changes = Changes::default();
    let seat = target("chair", "Seat");
    changes.put_zone(seat.clone(), Some(click(Vec3::new(0.1, 0.35, 0.05))));
    changes.put(seat, tint([0, 0, 200]));
    changes.put(Target::Object("chair".into()), rough(0.2));

    // The object has another name now: it is what is gone, with its zone.
    let mut other = model(chair.surface.clone(), &[("stool", Mat4::IDENTITY)]);
    assert_eq!(put(&mut other, &changes), []);
    let places = Places::of(&other);
    let gone = lost(&places, &[&changes]);
    let chair_itself = Target::Object("chair".into());
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].part, chair_itself);
    assert_eq!(gone[0].set[&0].zones().count(), 1);
    let stool = Target::Object("stool".into());
    assert_eq!(gone[0].likely[0].part, stool);
    let given = changes.given(&Giving::new(&places, &chair_itself, &stool).unwrap());
    let seat = target("stool", "Seat");
    assert_eq!(
        given.zones().map(|zone| zone.0).collect::<Vec<_>>(),
        [&seat]
    );
    assert_eq!(given.get(&seat), tint([0, 0, 200]));
    assert_eq!(put(&mut other, &given), []);
    assert!(Places::of(&other).has(&seat));

    // A part of the object has the name of the zone: nobody can tell which is meant.
    let mut other = model(chair.surface, &[("chair", Mat4::IDENTITY)]);
    other.parts.push(Part {
        name: "Seat".into(),
        parent: Some(0),
        mesh: None,
        ..other.parts[0].clone()
    });
    let unfound = put(&mut other, &changes);
    assert_eq!(unfound.len(), 1);
    assert!(unfound[0].what.contains("name"), "{}", unfound[0].what);
    let gone = lost(&Places::of(&other), &[&changes]);
    assert_eq!(gone[0].part, target("chair", "Seat"));
}

#[test]
fn an_export_gives_each_triangle_to_one_part() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let chair = shapes::armchair();
    let made = chair.mesh(40);
    let all = made.surface.triangles.len();
    let shape = zones::Shape::new([&made.surface], Mat4::IDENTITY);
    let at = shape.hit(Vec3::new(0.0, 2.0, 0.05), Vec3::NEG_Y).unwrap();
    // The two share a mesh, and only one has a zone.
    let chairs = [("chair", Mat4::IDENTITY), ("twin", Mat4::IDENTITY)];
    let mut model = model(made.surface, &chairs);
    let mut changes = Changes::default();
    let seat = target("chair", "Seat");
    changes.put_zone(seat.clone(), Some(click(at.point)));
    changes.put(seat.clone(), tint([0, 0, 200]));

    let seen = |model: &Model, changes: &Changes| {
        let looks = Places::of(model).looks(changes);
        as_seen(model, &looks, &folder, &Limits::default()).unwrap()
    };
    // Whoever forgets to put it is told.
    let without = seen(&model, &changes);
    assert_eq!(without.model.parts.len(), 2);
    assert!(without.lost[0].contains("the zone \"Seat\" of \"chair\" is not written"));

    assert_eq!(put(&mut model, &changes), []);
    let seen_with = seen(&model, &changes);
    let paths = (0..3).map(|part| seen_with.model.part_path(part));
    assert_eq!(paths.collect::<Vec<_>>(), ["chair", "twin", "chair/Seat"]);
    let count = |part: usize| {
        let mesh = seen_with.model.parts[part].mesh.unwrap();
        seen_with.model.meshes[mesh].triangle_count()
    };
    assert_eq!((count(0) + count(2), count(1)), (all, all));
    assert!(count(2) > all / 20);
    assert_eq!(seen_with.lost.len(), 1, "{:?}", seen_with.lost);
    assert!(seen_with.lost[0].contains("soft edge of the zone \"Seat\""));

    // Hidden, it takes nothing.
    let mut hidden = changes.clone();
    let settings = Settings {
        hidden: true,
        ..tint([0, 0, 200])
    };
    hidden.put(seat, settings);
    assert_eq!(put(&mut model, &hidden), []);
    assert_eq!(lost(&Places::of(&model), &[&hidden]), []);
    let seen_without = seen(&model, &hidden);
    assert_eq!(seen_without.lost, Vec::<String>::new());
    assert_eq!(seen_without.model.parts.len(), 2);
    assert_eq!(seen_without.model.triangle_count(), all * 2);
}
