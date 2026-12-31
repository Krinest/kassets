//! What was changed on a part that is not there any more: the parts that may be it, and what
//! becomes of the changes once it is given to another one.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use kassets_core::Model;
use kassets_core::changes::{
    Changes, Choices, Given, Giving, Known, Layer, LayerId, Layers, Lost, MOST_LIKELY, Mask,
    PieceTried, Places, Reason, Said, Setting, Settings, Share, Target, Tint, Trial, TriedVariant,
    lost, lost_but,
};
use kassets_core::glam::Mat4;
use kassets_core::model::{Material, Mesh, Part, Surface};

/// A model from the paths of its objects, each after the one that holds it, with the material it
/// wears. No two are the same.
fn model(objects: &[(&str, &str)]) -> Model {
    let mut model = Model::default();
    let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut materials: BTreeMap<&str, usize> = BTreeMap::new();
    for &(path, worn) in objects {
        let (holder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let count = materials.len();
        let material = *materials.entry(worn).or_insert(count);
        if material == count {
            model.materials.push(Material {
                name: worn.to_owned(),
                ..Material::default()
            });
        }
        parts.insert(path, model.parts.len());
        model.parts.push(Part {
            name: name.to_owned(),
            rank: 1,
            parent: parts.get(holder).copied(),
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(model.meshes.len()),
            volume: None,
        });
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![Surface {
                material: Some(material),
                ..Surface::default()
            }],
        });
    }
    model
}

fn places(objects: &[(&str, &str)]) -> Places {
    Places::of(&model(objects))
}

fn object(path: &str) -> Target {
    Target::Object(path.to_owned())
}

fn material(key: &str) -> Target {
    Target::Material(key.to_owned())
}

fn material_of(object: &str, material: &str) -> Target {
    Target::MaterialOf {
        object: object.to_owned(),
        material: material.to_owned(),
    }
}

fn rough(value: f32) -> Settings {
    let share = Share::new(value).unwrap();
    Settings::default().with(Setting::Roughness(Said::To(share)))
}

fn blue(settings: Settings) -> Settings {
    settings.with(Setting::Tint(Said::To(Tint([0, 0, 255]))))
}

/// Something is said of each of these.
fn on(targets: &[Target]) -> Changes {
    let mut changes = Changes::default();
    for target in targets {
        changes.put(target.clone(), rough(0.5));
    }
    changes
}

/// The parts that may be the one that is lost, and why.
fn likely(lost: &Lost) -> Vec<(Target, Reason)> {
    let likely = lost.likely.iter();
    likely.map(|it| (it.part.clone(), it.reason)).collect()
}

/// The same for the only one that is lost.
fn likely_of(objects: &[(&str, &str)], changed: &[Target]) -> Vec<(Target, Reason)> {
    let all = lost(&places(objects), &[&on(changed)]);
    assert_eq!(all.len(), 1, "{all:?}");
    likely(&all[0])
}

#[test]
fn the_likely_part_comes_first() {
    let seat = object("chair/seat");

    // Renamed.
    let objects = [
        ("chair", "Wood"),
        ("chair/back", "Wood"),
        ("chair/frame", "Metal"),
        ("chair/seat_01", "Fabric"),
        // Of another object, which was there all along.
        ("stool", "Wood"),
        ("stool/seat", "Fabric"),
    ];
    let expected = [
        (object("chair/seat_01"), Reason::LongerName),
        (object("stool/seat"), Reason::SameName),
    ];
    assert_eq!(likely_of(&objects, std::slice::from_ref(&seat)), expected);
    // One that somebody chose already is not proposed.
    let changed = [seat.clone(), object("stool/seat")];
    assert_eq!(likely_of(&objects, &changed), expected[..1]);
    // Written another way by the tool that exports.
    let expected = [(object("chair/seat_01"), Reason::AlikeName)];
    let of = likely_of(&objects[..4], &[object("chair/Seat.001")]);
    assert_eq!(of, expected);

    // Moved in the tree.
    let objects = [
        ("chair", "Wood"),
        ("chair/cushion", "Wood"),
        ("chair/cushion/seat", "Fabric"),
        ("chair/seat_belt", "Fabric"),
    ];
    let expected = [
        (object("chair/cushion/seat"), Reason::SameName),
        (object("chair/seat_belt"), Reason::LongerName),
    ];
    assert_eq!(likely_of(&objects, std::slice::from_ref(&seat)), expected);

    // Split in two.
    let objects = [
        ("chair", "Wood"),
        ("chair/frame", "Metal"),
        ("chair/seatLeft", "Fabric"),
        ("chair/seatRight", "Fabric"),
    ];
    let expected = [
        (object("chair/seatLeft"), Reason::LongerName),
        (object("chair/seatRight"), Reason::LongerName),
    ];
    assert_eq!(likely_of(&objects, std::slice::from_ref(&seat)), expected);

    // By its material, then because nothing else is left.
    let objects = [
        ("chair", "Wood"),
        ("chair/arm", "Metal"),
        ("chair/frame", "Metal"),
        ("chair/pad", "Fabric"),
    ];
    let worn = [material_of("chair/seat", "Fabric")];
    let expected = [(object("chair/pad"), Reason::SameMaterial)];
    assert_eq!(likely_of(&objects, &worn), expected);
    let changed = [seat.clone(), object("chair/arm"), object("chair/frame")];
    let expected = [(object("chair/pad"), Reason::OnlyOne)];
    assert_eq!(likely_of(&objects, &changed), expected);

    // Nothing is like it: a wrong guess is worse than none.
    assert_eq!(likely_of(&objects, std::slice::from_ref(&seat)), []);
    // Nor when too many are, and none more than the others.
    let mut objects = vec![("chair", "Wood"), ("chair/frame", "Metal")];
    let others = ["a", "a/seat", "b", "b/seat", "c", "c/seat", "d", "d/seat"];
    objects.extend(others.map(|path| (path, "Wood")));
    let few = likely_of(&objects, &[object("sofa/seat")]);
    assert_eq!(few.len(), MOST_LIKELY);
    objects.extend(["e", "e/seat"].map(|path| (path, "Wood")));
    assert_eq!(likely_of(&objects, &[object("sofa/seat")]), []);
    // One of two was taken away: the other one is not it.
    let objects = [("chair", "Wood"), ("chair/leg", "Metal")];
    assert_eq!(likely_of(&objects, &[object("chair/leg#2")]), []);
}

#[test]
fn a_material_that_is_gone_has_a_likely_one() {
    let objects = [
        ("chair", "Wood"),
        ("chair/frame", "Metal.001"),
        ("chair/seat", "Fabric"),
    ];
    let changed = [material("Metal"), material_of("chair/frame", "Metal")];
    let all = lost(&places(&objects), &[&on(&changed)]);
    // Said wherever it is and on one object, it is one material.
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].part, material("Metal"));
    assert_eq!(all[0].set[&0], on(&changed));
    let expected = [(material("Metal.001"), Reason::LongerName)];
    assert_eq!(likely(&all[0]), expected);
    // One of two was taken away.
    assert_eq!(likely_of(&objects, &[material("Fabric#2")]), []);

    // The material and the object are there, and not together any more.
    let gone = material_of("chair/frame", "Wood");
    let expected = [(material_of("chair/frame", "Metal.001"), Reason::OnlyOne)];
    assert_eq!(likely_of(&objects, &[gone]), expected);
}

#[test]
fn a_likely_part_of_two_that_are_gone_is_said_to_be() {
    let objects = [
        ("chair", "Wood"),
        ("chair/arm", "Wood"),
        ("chair/frame", "Metal"),
        ("chair/seat", "Fabric"),
    ];
    let left = on(&[object("chair/seat_left")]);
    let right = on(&[object("chair/seat_right"), object("chair/Arm")]);
    let all = lost(&places(&objects), &[&left, &right]);
    let told = all.iter().map(|lost| {
        let shared = lost.likely.iter().map(|it| it.is_shared);
        let ranks: Vec<usize> = lost.set.keys().copied().collect();
        (lost.part.clone(), ranks, shared.collect::<Vec<bool>>())
    });
    let expected = [
        (object("chair/Arm"), vec![1], vec![false]),
        (object("chair/seat_left"), vec![0], vec![true]),
        (object("chair/seat_right"), vec![1], vec![true]),
    ];
    assert_eq!(told.collect::<Vec<_>>(), expected);
}

#[test]
fn a_part_given_brings_what_was_in_what_held_it() {
    let objects = [
        ("chair_v2", "Wood"),
        ("chair_v2/frame", "Metal"),
        ("chair_v2/frame/leg", "Metal"),
        ("chair_v2/seat", "Fabric"),
    ];
    let places = places(&objects);
    let leg = object("chair/frame/leg");
    let before = on(&[
        Target::Model,
        material("Metal"),
        leg.clone(),
        material_of("chair/seat", "Fabric"),
        object("chair/cushion"),
    ]);
    let all = lost(&places, &[&before]);
    // The root was renamed: it is one gesture, and one thing to say.
    let parts: Vec<&Target> = all.iter().map(|lost| &lost.part).collect();
    assert_eq!(parts, [&object("chair/cushion"), &leg]);
    let to = object("chair_v2/frame/leg");
    assert_eq!(likely(&all[1]), [(to.clone(), Reason::SameName)]);
    assert_eq!(all[1].set[&0].iter().count(), 2);

    let giving = Giving::new(&places, &leg, &to).unwrap();
    let after = on(&[
        Target::Model,
        material("Metal"),
        to.clone(),
        material_of("chair_v2/seat", "Fabric"),
        // Not found there, so it waits.
        object("chair/cushion"),
    ]);
    assert_eq!(before.given(&giving), after);

    // In a window it is one gesture, with those before it.
    let mut trial = Trial::new(before.clone());
    trial.give_part(&giving);
    assert_eq!(trial.changes(), &after);
    assert!(trial.undo() && !trial.can_undo());
    assert_eq!(trial.changes(), &before);
    assert!(trial.redo());
    assert_eq!(trial.changes(), &after);

    // Only what is gone is given, and only to what is there and is alike.
    for (from, to) in [
        (&to, &to),
        (&leg, &object("chair/seat")),
        (&leg, &material("Metal")),
        (&Target::Model, &to),
    ] {
        assert!(Giving::new(&places, from, to).is_none(), "{from:?} {to:?}");
    }
}

#[test]
fn a_material_given_is_given_on_every_object() {
    let objects = [("chair", "Wood"), ("chair/frame", "Steel")];
    let places = places(&objects);
    let (from, to) = (material("Metal"), material("Steel"));
    let giving = Giving::new(&places, &from, &to).unwrap();
    let changes = on(&[from.clone(), material_of("chair/frame", "Metal")]);
    let expected = on(&[to.clone(), material_of("chair/frame", "Steel")]);
    assert_eq!(changes.given(&giving), expected);
}

#[test]
fn what_a_part_says_already_stays() {
    let places = places(&[("chair", "Wood"), ("chair/seat_01", "Fabric")]);
    let (from, to) = (object("chair/seat"), object("chair/seat_01"));
    let layer = |id: u64, strength: f32| Layer {
        id: LayerId::new(id).unwrap(),
        name: "".into(),
        strength: Share::new(strength).unwrap(),
        mask: Mask::Edges,
        settings: rough(0.9),
    };
    let layers = |list: &[Layer], without: &[u64]| Layers {
        list: list.to_vec(),
        without: without.iter().filter_map(|id| LayerId::new(*id)).collect(),
    };
    let mut changes = Changes::default();
    let mut given = blue(rough(0.1));
    given.hidden = true;
    changes.put(from.clone(), given);
    changes.put_layers(from.clone(), layers(&[layer(1, 0.1), layer(2, 0.1)], &[4]));
    changes.put(to.clone(), rough(0.2));
    changes.put_layers(to.clone(), layers(&[layer(3, 0.2), layer(2, 0.2)], &[]));

    let giving = Giving::new(&places, &from, &to).unwrap();
    let now = changes.given(&giving);
    let mut settings = blue(rough(0.2));
    settings.hidden = true;
    assert_eq!(now.get(&to), settings);
    let stack = [layer(1, 0.1), layer(3, 0.2), layer(2, 0.2)];
    assert_eq!(now.layers(&to), layers(&stack, &[4]));
    // What both say otherwise is not dropped: it waits, and is still told.
    assert_eq!(now.get(&from), rough(0.1));
    assert_eq!(now.layers(&from), layers(&[layer(2, 0.1)], &[]));
    let all = lost(&places, &[&now]);
    assert_eq!((all.len(), &all[0].part), (1, &from));
    assert!(all[0].likely.is_empty());
    // To give it again changes nothing.
    assert_eq!(now.given(&giving), now);
}

#[test]
fn forty_thousand_parts_that_are_gone_are_told_in_time() {
    const HALF: usize = 20_000;
    let names: Vec<(String, String)> = (0..HALF)
        .map(|index| (format!("new/box_{index}"), format!("new/box_{index}/leg")))
        .collect();
    let mut objects = vec![("new", "Wood")];
    for (holder, leg) in &names {
        objects.extend([(holder.as_str(), "Wood"), (leg.as_str(), "Metal")]);
    }
    let places = places(&objects);
    let renamed = |root: &str| {
        let gone = objects[1..].iter();
        let gone = gone.map(|(path, _)| object(&path.replacen("new", root, 1)));
        on(&gone.collect::<Vec<_>>())
    };
    let start = Instant::now();
    let changes = renamed("old");
    let all = lost(&places, &[&changes]);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].set[&0], changes);
    let giving = Giving::new(&places, &all[0].part, &all[0].likely[0].part).unwrap();
    assert_eq!(changes.given(&giving), renamed("new"));

    // As many of one name, that nothing tells from each other.
    let gone = (0..HALF).map(|index| object(&format!("old/crate_{index}/leg")));
    let all = lost(&places, &[&on(&gone.collect::<Vec<_>>())]);
    assert_eq!(all.len(), HALF);
    assert!(all.iter().all(|it| it.likely.is_empty()));
    // Kept in the log. The build of the tests is not optimized, and the machine is shared.
    let took = start.elapsed();
    eprintln!("{took:?}");
    assert!(took < Duration::from_secs(20), "{took:?}");
}

#[test]
fn what_is_tried_on_a_piece_that_is_gone_is_told_and_given() {
    let high = |value: f64| {
        let mut choices = Choices::default();
        choices.put("high", Some(Given::Number(value)), &[]);
        PieceTried::from(choices)
    };
    let places = places(&[
        ("yard", "Stone"),
        ("yard/lamp_b", "Iron"),
        ("yard/gate", "Wood"),
    ]);
    let mut changes = on(&[object("yard/lamp_a")]);
    changes.put_placed("yard/lamp_a", high(4.0));
    changes.put_placed("yard/gate", high(2.5));
    let all = lost(&places, &[&changes]);
    // With what was set on it, once. The one that is there is not told.
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].part, object("yard/lamp_a"));
    let mut set = changes.clone();
    set.put_placed("yard/gate", PieceTried::default());
    assert_eq!(all[0].set[&0], set);
    // Alone, it is told too. One that is there with other settings only sleeps.
    let alone = |key: &str, value: f64| {
        let mut changes = Changes::default();
        changes.put_placed(key, high(value));
        changes
    };
    let gone = alone("yard/lamp_a", 4.0);
    assert_eq!(lost(&places, &[&gone]).len(), 1);
    let mut known = Known::default();
    known.add_place(&object("yard/lamp_a"));
    assert!(lost_but(&places, &known, &[&gone]).is_empty());

    let (from, to) = (object("yard/lamp_a"), object("yard/lamp_b"));
    let giving = Giving::new(&places, &from, &to).unwrap();
    let mut trial = Trial::new(changes.clone());
    trial.give_part(&giving);
    let keys: Vec<&String> = trial.changes().placed().keys().collect();
    assert_eq!(keys, ["yard/gate", "yard/lamp_b"]);
    assert_eq!(trial.changes().get(&to), rough(0.5));
    assert!(trial.undo());
    assert_eq!(trial.changes(), &changes);
    // What both say otherwise is not dropped: it waits where it was.
    let mut both = gone.clone();
    both.put_placed("yard/lamp_b", high(5.0));
    assert_eq!(both.given(&giving), both);
    both.put_placed("yard/lamp_b", high(4.0));
    assert_eq!(both.given(&giving), alone("yard/lamp_b", 4.0));
    // The variant goes in the same way.
    let worn = |file: &str| PieceTried {
        variant: TriedVariant::Named(file.into()),
        ..high(4.0)
    };
    let mut both = Changes::default();
    both.put_placed("yard/lamp_a", worn("red"));
    both.put_placed("yard/lamp_b", high(4.0));
    let mut now = Changes::default();
    now.put_placed("yard/lamp_b", worn("red"));
    assert_eq!(both.given(&giving), now);
    both.put_placed("yard/lamp_b", worn("blue"));
    now = both.clone();
    now.put_placed("yard/lamp_a", TriedVariant::Named("red".into()).into());
    assert_eq!(both.given(&giving), now);
}
