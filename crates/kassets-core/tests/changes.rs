//! What is changed on a model: which change wins, the history, a model exported again, the text.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use kassets_core::changes::text::{self, MOST_BYTES, TextError, Unknown};
use kassets_core::changes::{
    Changes, Length, Look, Looks, Piece, Places, Said, Setting, Settings, Share, Target,
    TextureFile, Tint, Trial, Worn,
};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Channel, Material, Mesh, Part, Surface};
use kassets_core::{Folder, Model, Role};

// ---------------------------------------------------------------- a model made by hand

/// The name of an object, the one that holds it, and its materials.
type Object<'a> = (&'a str, Option<usize>, &'a [Option<usize>]);

/// The ranks are given as a reader does.
fn model(objects: &[Object], materials: &[&str]) -> Model {
    let mut model = Model::default();
    for &(name, parent, worn) in objects {
        let same = |part: &&Part| part.parent == parent && part.name == name;
        let surface = |&material| Surface {
            material,
            ..Surface::default()
        };
        model.parts.push(Part {
            name: name.to_owned(),
            rank: model.parts.iter().filter(same).count() + 1,
            parent,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(model.meshes.len()),
        });
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: worn.iter().map(surface).collect(),
        });
    }
    for &name in materials {
        let same = |material: &&Material| material.name == name;
        let rank = model.materials.iter().filter(same).count() + 1;
        model.materials.push(Material {
            name: name.to_owned(),
            rank,
            ..Material::default()
        });
    }
    model
}

const WOOD: Option<usize> = Some(0);
const METAL: Option<usize> = Some(1);
const BOTH: &[Option<usize>] = &[WOOD, METAL];
const CHAIR: usize = 0;
const FRAME: usize = 1;
const LEG: usize = 2;
const OTHER_LEG: usize = 3;
const LAMP: usize = 4;

/// `chair` (wood) holds `frame` (wood, metal), which holds two `leg` (metal). `lamp` (metal, and a
/// surface without a material) is beside.
fn chair() -> Model {
    model(
        &[
            ("chair", None, &[WOOD]),
            ("frame", Some(CHAIR), &[WOOD, METAL]),
            ("leg", Some(FRAME), &[METAL]),
            ("leg", Some(FRAME), &[METAL]),
            ("lamp", None, &[METAL, None]),
        ],
        &["Wood", "Metal"],
    )
}

fn piece(part: usize, material: Option<usize>) -> Piece {
    Piece { part, material }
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

fn share(value: f32) -> Share {
    Share::new(value).unwrap()
}

fn rough(value: f32) -> Setting {
    Setting::Roughness(Said::To(share(value)))
}

fn metal(value: f32) -> Setting {
    Setting::Metallic(Said::To(share(value)))
}

fn tint(color: [u8; 3]) -> Setting {
    Setting::Tint(Said::To(Tint(color)))
}

fn pattern(metres: f32) -> Setting {
    Setting::Pattern(Said::To(Length::new(metres).unwrap()))
}

fn worn(files: &[(Role, &str)]) -> Worn {
    let files = files.iter().map(|&(role, file)| (role, file.into()));
    Worn::inside(&files.collect()).unwrap()
}

fn texture(files: &[(Role, &str)]) -> Setting {
    Setting::Texture(Said::To(worn(files)))
}

fn only(setting: Setting) -> Settings {
    Settings::default().with(setting)
}

fn hidden() -> Settings {
    Settings {
        hidden: true,
        ..Settings::default()
    }
}

fn changes(list: impl IntoIterator<Item = (Target, Settings)>) -> Changes {
    let mut changes = Changes::default();
    for (target, settings) in list {
        changes.put(target, settings);
    }
    changes
}

fn roughness(looks: &Looks, part: usize, material: Option<usize>) -> Option<f32> {
    looks.of(piece(part, material)).roughness.map(Share::get)
}

// ---------------------------------------------------------------- which one wins

#[test]
fn the_most_precise_change_wins() {
    let places = Places::of(&chair());
    // From the widest to the most precise: each one is seen where nothing nearer speaks.
    let list = [
        (Target::Model, only(rough(0.1))),
        (material("Metal"), only(rough(0.2))),
        (object("chair"), only(rough(0.3))),
        (object("chair/frame/leg#2"), only(rough(0.4))),
        (material_of("chair/frame", "Metal"), only(rough(0.5))),
    ];
    let looks = places.looks(&changes(list));
    assert_eq!(roughness(&looks, LAMP, None), Some(0.1));
    assert_eq!(roughness(&looks, LAMP, METAL), Some(0.2));
    assert_eq!(roughness(&looks, CHAIR, WOOD), Some(0.3));
    assert_eq!(roughness(&looks, FRAME, WOOD), Some(0.3));
    // What is said of the metal of the frame is not said of what the frame holds.
    assert_eq!(roughness(&looks, LEG, METAL), Some(0.3));
    assert_eq!(roughness(&looks, OTHER_LEG, METAL), Some(0.4));
    assert_eq!(roughness(&looks, FRAME, METAL), Some(0.5));

    // Setting by setting: the nearest one says nothing of the tint, so a wider one does.
    let list = [
        (Target::Model, only(tint([1, 2, 3])).with(metal(1.0))),
        (object("chair"), only(metal(0.5))),
        (material_of("chair", "Wood"), only(rough(0.4))),
    ];
    let look = places.looks(&changes(list)).of(piece(CHAIR, WOOD));
    let expected = Look {
        tint: Some(Tint([1, 2, 3])),
        roughness: Some(share(0.4)),
        metallic: Some(share(0.5)),
        ..Look::default()
    };
    assert_eq!(look, expected);

    // "As the model says" is something said: it stops a wider one.
    let as_opened = only(rough(0.0).as_opened());
    let list = [
        (Target::Model, only(rough(0.1))),
        (object("chair/frame"), as_opened),
    ];
    let looks = places.looks(&changes(list));
    assert_eq!(roughness(&looks, FRAME, WOOD), None);
    assert_eq!(roughness(&looks, CHAIR, WOOD), Some(0.1));
}

#[test]
fn what_is_inside_something_hidden_is_found_again_as_it_was() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let hides = |trial: &Trial, part, material| {
        let looks = places.looks(trial.changes());
        looks.of(piece(part, material)).hidden
    };
    trial.hide(&places, &[object("chair/frame/leg")], true);
    trial.hide(&places, &[object("chair")], true);
    assert!(hides(&trial, CHAIR, WOOD) && hides(&trial, OTHER_LEG, METAL));
    assert!(!hides(&trial, LAMP, METAL));
    trial.hide(&places, &[object("chair")], false);
    assert!(hides(&trial, LEG, METAL));
    assert!(!hides(&trial, CHAIR, WOOD) && !hides(&trial, OTHER_LEG, METAL));

    trial.hide(&places, &[material("Metal")], true);
    assert!(hides(&trial, LAMP, METAL) && !hides(&trial, LAMP, None));

    // The whole model stays: a gesture that asks for it does nothing.
    let mut trial = Trial::default();
    trial.hide(&places, &[Target::Model], true);
    assert!(trial.changes().is_empty() && !trial.can_undo());
}

#[test]
fn what_is_touched_is_what_changes() {
    let places = Places::of(&chair());
    let seen = |trial: &Trial, part, material| {
        let looks = places.looks(trial.changes());
        roughness(&looks, part, material)
    };

    // The whole chair, after one of its legs.
    let mut trial = Trial::default();
    trial.set(&places, &[object("chair/frame/leg")], rough(0.1));
    trial.set(&places, &[object("chair")], rough(0.2));
    assert_eq!(seen(&trial, LEG, METAL), Some(0.2));
    assert_eq!(
        trial.changes(),
        &changes([(object("chair"), only(rough(0.2)))])
    );

    // Then the metal wherever it is: also in the chair, whose wood keeps its own.
    trial.set(&places, &[material("Metal")], rough(0.3));
    for (part, of) in [
        (LAMP, METAL),
        (FRAME, METAL),
        (LEG, METAL),
        (OTHER_LEG, METAL),
    ] {
        assert_eq!(seen(&trial, part, of), Some(0.3));
    }
    assert_eq!(seen(&trial, CHAIR, WOOD), Some(0.2));
    assert_eq!(seen(&trial, FRAME, WOOD), Some(0.2));

    // Then the chair again, all of it; the lamp keeps the metal of everywhere.
    trial.set(&places, &[object("chair")], rough(0.4));
    assert_eq!(seen(&trial, LEG, METAL), Some(0.4));
    assert_eq!(seen(&trial, LAMP, METAL), Some(0.3));

    // The other settings are left alone all along.
    trial.set(&places, &[object("chair/frame/leg")], metal(1.0));
    trial.set(&places, &[Target::Model], rough(0.5));
    let expected = [
        (Target::Model, only(rough(0.5))),
        (object("chair/frame/leg"), only(metal(1.0))),
    ];
    assert_eq!(trial.changes(), &changes(expected));

    // One part put back while a wider change goes on.
    trial.put_back(&places, &[material_of("chair", "Wood")], rough(0.0));
    assert_eq!(seen(&trial, CHAIR, WOOD), None);
    assert_eq!(seen(&trial, FRAME, WOOD), Some(0.5));
}

#[test]
fn a_change_put_back_leaves_nothing() {
    let mut model = chair();
    model.materials[0].base_color = Tint([200, 100, 50]).linear();
    model.materials[1].roughness = 0.25;
    let places = Places::of(&model);
    let mut trial = Trial::default();
    let frame = [material_of("chair/frame", "Metal")];

    trial.set(&places, &frame, rough(0.9));
    trial.set(&places, &frame, rough(0.25));
    assert!(trial.changes().is_empty());
    trial.set(&places, &frame, metal(0.9));
    trial.put_back(&places, &frame, metal(0.0));
    assert!(trial.changes().is_empty());
    let wood = [material("Wood")];
    trial.set(&places, &wood, tint([0, 0, 255]));
    trial.set(&places, &wood, tint([200, 100, 50]));
    assert!(trial.changes().is_empty());
    trial.hide(&places, &wood, true);
    trial.hide(&places, &wood, false);
    assert!(trial.changes().is_empty());

    // What the metal says is a difference for the wood beside it.
    trial.set(&places, &[object("chair/frame")], rough(0.25));
    assert_eq!(trial.changes().iter().count(), 1);

    // The number of the model over a wider change: as the model says, and not a number that would
    // stay the same if the model had another one.
    let mut trial = Trial::new(changes([(material("Metal"), only(rough(0.9)))]));
    trial.set(&places, &frame, rough(0.25));
    let settings = trial.changes().get(&frame[0]);
    assert_eq!(settings.roughness, Some(Said::AsOpened));
    // The wider one put back, nothing is left of either.
    trial.put_back(&places, &[material("Metal")], rough(0.0));
    assert!(trial.changes().is_empty());
}

#[test]
fn a_colour_goes_to_the_materials_and_back() {
    for color in [[0, 0, 0], [255, 255, 255], [1, 10, 11], [138, 90, 60]] {
        assert_eq!(Tint::of_linear(Tint(color).linear()), Some(Tint(color)));
    }
    // Half of what is seen is a fifth of the light.
    assert!((Tint([127; 3]).linear().x - 0.212).abs() < 0.001);
    assert_eq!(Tint::of_linear(Vec3::new(0.0, f32::NAN, 0.0)), None);
    assert_eq!(Tint::of_linear(Vec3::new(0.0, 1.5, 0.0)), None);
    for value in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
        assert_eq!(Share::new(value), None);
    }
}

#[test]
fn a_renderer_is_told_only_what_changed() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let mut before = places.looks(trial.changes());
    let mut told = |trial: &Trial| {
        let now = places.looks(trial.changes());
        let changed = places.changed(&before, &now);
        before = now;
        changed
    };
    trial.set(&places, &[material("Metal")], rough(0.3));
    let metal = [FRAME, LEG, OTHER_LEG, LAMP].map(|part| piece(part, METAL));
    assert_eq!(told(&trial), metal);
    assert_eq!(told(&trial), []);
    trial.hide(&places, &[object("chair/frame/leg#2")], true);
    assert_eq!(told(&trial), [piece(OTHER_LEG, METAL)]);
    trial.set(&places, &[material("")], tint([9, 9, 9]));
    assert_eq!(told(&trial), [piece(LAMP, None)]);
}

// ---------------------------------------------------------------- the history

#[test]
fn one_gesture_is_one_step() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    trial.set(&places, &[object("chair")], rough(0.5));
    let before = trial.changes().clone();
    let both = [object("chair/frame"), object("lamp")];

    trial.begin();
    for value in 0..300 {
        trial.set(&places, &both, rough(value as f32 / 300.0));
    }
    trial.set(&places, &both, metal(1.0));
    trial.end();
    let after = trial.changes().clone();
    assert_eq!(
        after.get(&both[1]),
        only(rough(299.0 / 300.0)).with(metal(1.0))
    );
    assert!(trial.undo());
    assert_eq!(trial.changes(), &before);
    assert!(trial.redo());
    assert_eq!(trial.changes(), &after);
    assert!(trial.undo());

    // Ended where it began: no step, and what was undone can still be done again.
    trial.begin();
    trial.set(&places, &[object("chair")], rough(0.9));
    trial.set(&places, &[object("chair")], rough(0.5));
    trial.end();
    assert!(trial.redo());
    assert_eq!(trial.changes(), &after);
}

#[test]
fn a_gesture_given_up_leaves_nothing() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let metal_everywhere = [material("Metal")];
    trial.set(&places, &[object("chair/frame")], rough(0.4));
    trial.set(
        &places,
        &metal_everywhere,
        texture(&[(Role::Colour, "kept.png")]),
    );
    trial.set(&places, &metal_everywhere, rough(0.2));
    assert!(trial.undo());
    let before = trial.changes().clone();

    // The pointer goes over a hundred textures, then leaves.
    trial.begin();
    for index in 0..100 {
        let file = format!("wood/{index}.png");
        trial.set(
            &places,
            &metal_everywhere,
            texture(&[(Role::Colour, file.as_str())]),
        );
        trial.set(&places, &metal_everywhere, pattern(0.5));
        trial.set(&places, &[object("chair")], rough(0.9));
    }
    assert_ne!(trial.changes(), &before);
    trial.give_up();
    assert_eq!(trial.changes(), &before);

    // What was undone can still be done again, and no step was added before it.
    assert!(trial.can_redo() && trial.redo());
    assert!(trial.undo() && trial.undo() && trial.undo() && !trial.can_undo());
    assert!(trial.changes().is_empty());

    // Without a gesture there is nothing to give up; a change made after one is a step again.
    trial.set(&places, &metal_everywhere, rough(0.1));
    let after = trial.changes().clone();
    trial.give_up();
    assert_eq!(trial.changes(), &after);
    assert!(trial.undo() && trial.changes().is_empty());
}

#[test]
fn an_undone_change_is_done_again() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let chair = [object("chair")];
    trial.set(&places, &chair, rough(0.1));
    trial.set(&places, &chair, rough(0.2));
    assert!(trial.undo() && trial.undo() && !trial.undo());
    assert!(trial.changes().is_empty());
    assert!(trial.redo());
    assert_eq!(
        trial.changes(),
        &changes([(object("chair"), only(rough(0.1)))])
    );

    // Until something else is changed.
    trial.set(&places, &chair, metal(1.0));
    assert!(!trial.can_redo() && !trial.redo());
    assert!(trial.undo());
    assert_eq!(
        trial.changes(),
        &changes([(object("chair"), only(rough(0.1)))])
    );
}

#[test]
fn all_as_opened_can_be_undone() {
    let places = Places::of(&chair());
    let list = [
        (Target::Model, only(rough(0.1))),
        (material("Metal"), only(tint([1, 2, 3]))),
        (object("chair"), hidden()),
        (object("gone"), only(metal(1.0))),
    ];
    let all = changes(list);
    let mut trial = Trial::new(all.clone());
    trial.all_as_opened();
    assert!(trial.changes().is_empty());
    let looks = places.looks(trial.changes());
    assert!(places.pieces().all(|it| looks.of(it) == Look::default()));
    assert!(trial.undo() && !trial.can_undo());
    assert_eq!(trial.changes(), &all);
}

#[test]
fn the_history_is_bounded() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    for step in 0..1_500_u16 {
        let [high, low] = step.to_be_bytes();
        trial.set(&places, &[Target::Model], tint([high, low, 1]));
    }
    let mut undone = 0;
    while trial.undo() {
        undone += 1;
    }
    assert_eq!(undone, 1_000);
}

/// Numbers that look random, and are the same each time.
struct Made(u64);

impl Made {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % most as u64) as usize
    }
}

/// Against the simplest history there is: a copy of the changes after each step.
#[test]
fn any_mix_of_changes_can_be_undone_and_done_again() {
    let places = Places::of(&chair());
    let targets = [
        Target::Model,
        material("Metal"),
        material("Wood"),
        material(""),
        object("chair"),
        object("chair/frame"),
        object("chair/frame/leg#2"),
        material_of("chair/frame", "Metal"),
        material_of("lamp", ""),
        object("gone"),
    ];
    for seed in 1..=60 {
        let mut made = Made(seed * 0x9e37_79b9);
        let mut trial = Trial::new(changes([(object("gone"), hidden())]));
        let mut copies = vec![trial.changes().clone()];
        let mut at = 0_usize;
        for _ in 0..200 {
            match made.below(8) {
                0 | 1 => {
                    assert_eq!(trial.undo(), at > 0);
                    at = at.saturating_sub(1);
                }
                2 => {
                    let ahead = at + 1 < copies.len();
                    assert_eq!(trial.redo(), ahead);
                    at += usize::from(ahead);
                }
                3 if made.below(6) == 0 => trial.all_as_opened(),
                _ => {
                    let several = made.below(4) == 0;
                    if several {
                        trial.begin();
                    }
                    for _ in 0..if several { 5 } else { 1 } {
                        let on = [
                            targets[made.below(targets.len())].clone(),
                            targets[made.below(targets.len())].clone(),
                        ];
                        let on = &on[..1 + made.below(2)];
                        // Also what the model says: 0.7 rough, and no metal.
                        let value = [0.0, 0.3, 0.7][made.below(3)];
                        let setting = match made.below(6) {
                            0 => tint([made.below(3) as u8, 0, 0]),
                            2 => texture(&[(Role::Colour, ["a.png", "b.png"][made.below(2)])]),
                            3 => pattern(0.5 + value),
                            1 => metal(value),
                            _ => rough(value),
                        };
                        match made.below(6) {
                            0 => trial.hide(&places, on, true),
                            1 => trial.hide(&places, on, false),
                            2 => trial.put_back(&places, on, setting),
                            _ => {
                                trial.set(&places, on, setting.clone());
                                is_seen_there(&places, &trial, on, &setting);
                            }
                        }
                    }
                    if several {
                        trial.end();
                    }
                }
            }
            if *trial.changes() != copies[at] {
                copies.truncate(at + 1);
                copies.push(trial.changes().clone());
                at += 1;
            }
            assert_eq!(trial.can_undo(), at > 0);
            let waits = trial.changes().get(&object("gone")) == hidden();
            assert!(waits || trial.changes().get(&object("gone")).is_empty());
        }
        let last = trial.changes();
        let text = text::write(last, &Unknown::default()).unwrap();
        assert_eq!(&text::read(&text).unwrap().changes, last, "{text}");
    }
}

/// What a gesture asks for is what is seen on all it touches.
fn is_seen_there(places: &Places, trial: &Trial, on: &[Target], setting: &Setting) {
    let looks = places.looks(trial.changes());
    let model = chair();
    for it in places.pieces() {
        let path = model.part_path(it.part);
        let key = it
            .material
            .map_or(String::new(), |it| model.material_key(it));
        let touched = on.iter().any(|target| match target {
            Target::Model => true,
            Target::Material(material) => *material == key,
            Target::Object(object) => path == *object || path.starts_with(&format!("{object}/")),
            Target::MaterialOf { object, material } => path == *object && *material == key,
        });
        if !touched {
            continue;
        }
        let look = looks.of(it);
        match setting {
            Setting::Texture(said) => assert_eq!(look.texture, said.clone().value()),
            Setting::Pattern(said) => assert_eq!(look.pattern, said.value()),
            Setting::Tint(said) => assert_eq!(look.tint, said.value()),
            Setting::Roughness(said) => {
                assert_eq!(look.roughness.or(Some(share(0.7))), said.value());
            }
            Setting::Metallic(said) => {
                assert_eq!(look.metallic.or(Some(share(0.0))), said.value());
            }
        }
    }
}

// ---------------------------------------------------------------- exported again

#[test]
fn changes_find_their_parts_on_a_model_exported_again() {
    let list = [
        (material("Metal"), only(metal(1.0))),
        (object("chair/frame/leg#2"), only(rough(0.2))),
        (object("lamp"), hidden()),
        (material_of("chair", "Wood"), only(rough(0.4))),
        (material_of("chair/frame", "Metal"), only(rough(0.6))),
    ];
    let mut trial = Trial::new(changes(list));
    let old = Places::of(&chair());
    assert_eq!(old.looks(trial.changes()).waiting(), []);
    trial.set(&old, &[object("chair/frame/leg")], rough(0.1));

    // Another order, a new object, the frame without metal, and no lamp.
    let again = model(
        &[
            ("table", None, &[Some(1)]),
            ("chair", None, &[Some(1)]),
            ("frame", Some(1), &[Some(1)]),
            ("leg", Some(2), &[Some(0)]),
            ("leg", Some(2), &[Some(0)]),
        ],
        &["Metal", "Wood"],
    );
    let new = Places::of(&again);
    let looks = new.looks(trial.changes());
    assert_eq!(roughness(&looks, 1, Some(1)), Some(0.4));
    assert_eq!(roughness(&looks, 3, Some(0)), Some(0.1));
    assert_eq!(roughness(&looks, 4, Some(0)), Some(0.2));
    assert_eq!(looks.of(piece(4, Some(0))).metallic, Some(share(1.0)));
    assert_eq!(looks.of(piece(0, Some(1))), Look::default());
    let gone = [object("lamp"), material_of("chair/frame", "Metal")];
    assert_eq!(looks.waiting(), gone);

    // They wait: a gesture on what is around them does not take them away, nor one on them.
    trial.set(&new, &[object("chair")], rough(0.8));
    trial.hide(&new, &[object("lamp")], false);
    let looks = old.looks(trial.changes());
    assert_eq!(roughness(&looks, FRAME, METAL), Some(0.6));
    assert!(looks.of(piece(LAMP, METAL)).hidden);

    // The history goes by names too.
    assert!(trial.undo() && trial.undo());
    let leg = trial.changes().get(&object("chair/frame/leg"));
    assert!(leg.is_empty());
}

#[test]
fn a_large_model_is_changed_all_at_once() {
    let names: Vec<String> = (0..5_000).map(|index| format!("part {index}")).collect();
    // A hundred objects that hold forty-nine others each.
    let objects = names.iter().enumerate().map(|(index, name)| {
        let first = index - index % 50;
        (name.as_str(), (index > first).then_some(first), BOTH)
    });
    let objects: Vec<_> = objects.collect();
    let model = model(&objects, &["Wood", "Metal"]);
    let places = Places::of(&model);
    let all: Vec<Target> = (0..5_000)
        .map(|it| Target::Object(model.part_path(it)))
        .collect();
    let mut trial = Trial::default();
    trial.set(&places, &all, rough(0.1));
    trial.begin();
    for value in 0..20 {
        trial.set(&places, &[material("Metal")], rough(value as f32 / 40.0));
    }
    trial.end();
    let looks = places.looks(trial.changes());
    assert!((0..5_000).all(|part| roughness(&looks, part, METAL) == Some(0.475)));
    assert!((0..5_000).all(|part| roughness(&looks, part, WOOD) == Some(0.1)));
    let text = text::write(trial.changes(), &Unknown::default()).unwrap();
    assert_eq!(&text::read(&text).unwrap().changes, trial.changes());
}

// ---------------------------------------------------------------- the text

#[test]
fn changes_are_read_back_as_they_were_written() {
    let list = [
        (material_of("chair/frame", "Metal"), only(metal(1.0))),
        (object("chair/leg#2"), hidden()),
        (Target::Model, only(rough(0.35))),
        (
            material("Seat, \"red\""),
            only(tint([0x8a, 0x5a, 0x3c])).with(rough(0.0).as_opened()),
        ),
        (material(""), only(rough(0.0))),
    ];
    let all = changes(list);
    let text = text::write(&all, &Unknown::default()).unwrap();
    let expected = r##"version = 1

[[change]]
on = "model"
roughness = 0.35

[[change]]
on = { material = "" }
roughness = 0.0

[[change]]
on = { material = 'Seat, "red"' }
tint = "#8a5a3c"
roughness = "as opened"

[[change]]
on = { object = "chair/leg#2" }
hidden = true

[[change]]
on = { object = "chair/frame", material = "Metal" }
metallic = 1.0
"##;
    assert_eq!(text, expected);
    let read = text::read(&text).unwrap();
    assert_eq!(read.changes, all);
    assert_eq!(read.wrong, []);
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);

    // Nothing at all is nothing to read, and what is written then too.
    let nothing = text::read("").unwrap();
    assert!(nothing.changes.is_empty());
    let text = text::write(&nothing.changes, &nothing.unknown).unwrap();
    assert_eq!(text, "version = 1\n");
    assert!(text::read(&text).unwrap().changes.is_empty());
}

#[test]
fn a_texture_is_kept_with_the_changes() {
    let oak = [
        (Role::Colour, "wood/oak_color.png"),
        (Role::Normal, "wood/oak_normal.png"),
        (Role::Packed, "wood/oak_orm.png"),
    ];
    let elsewhere = TextureFile::elsewhere(Path::new("/srv/\"mine\"/red wool.jpg")).unwrap();
    let wool = Worn::new(BTreeMap::from([(Role::Colour, elsewhere)])).unwrap();
    let all = changes([
        (material("Seat"), only(texture(&oak)).with(pattern(0.5))),
        (
            object("chair"),
            only(Setting::Texture(Said::To(wool.clone()))),
        ),
        (
            material_of("chair", "Seat"),
            only(texture(&oak).as_opened()).with(pattern(1.0).as_opened()),
        ),
    ]);
    let text = text::write(&all, &Unknown::default()).unwrap();
    let expected = r##"version = 1

[[change]]
on = { material = "Seat" }
texture = { color = "wood/oak_color.png", normal = "wood/oak_normal.png", occlusion_roughness_metallic = "wood/oak_orm.png" }
pattern = 0.5

[[change]]
on = { object = "chair" }
texture = { color = { elsewhere = '/srv/"mine"/red wool.jpg' } }

[[change]]
on = { object = "chair", material = "Seat" }
texture = "as opened"
pattern = "as opened"
"##;
    assert_eq!(text, expected);
    let read = text::read(&text).unwrap();
    assert_eq!(read.changes, all);
    assert_eq!(read.wrong, []);
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);

    // Each setting apart: the texture of the object, with the size said of the material.
    let mut model = chair();
    model.materials[0].name = "Seat".to_owned();
    let places = Places::of(&model);
    let look = places.looks(&all).of(piece(FRAME, WOOD));
    assert_eq!(look.texture, Some(wool));
    assert_eq!(look.pattern.map(Length::get), Some(0.5));
    let look = places.looks(&all).of(piece(CHAIR, WOOD));
    assert_eq!((look.texture, look.pattern), (None, None));

    // Where each thing is read.
    let oak = worn(&oak);
    let map = |role| oak.map(role).map(|(file, channel)| (file.path(), channel));
    let packed = "wood/oak_orm.png";
    assert_eq!(
        map(Role::Normal),
        Some(("wood/oak_normal.png", Channel::Rgb))
    );
    assert_eq!(map(Role::Occlusion), Some((packed, Channel::Red)));
    assert_eq!(map(Role::Roughness), Some((packed, Channel::Green)));
    assert_eq!(map(Role::Metallic), Some((packed, Channel::Blue)));
    assert_eq!(map(Role::Height), None);
}

#[test]
fn a_texture_made_by_hand_keeps_what_is_not_known() {
    let text = r##"
[[change]]
on = "model"
texture = { color = "a.png", sheen = "b.png" } # mine

[[change]]
on.material = "Metal"
[change.texture]
color = "metal/a.png"

[[change]]
on = { material = "Wood" }
texture = { color = { library = "of the house" } }

[[change]]
on.object = "chair"
[change.texture]
# the good one
color = "wood/./a.png"
"##;
    let read = text::read(text).unwrap();
    assert_eq!(read.wrong, []);
    let expected = changes([
        (Target::Model, only(texture(&[(Role::Colour, "a.png")]))),
        (
            material("Metal"),
            only(texture(&[(Role::Colour, "metal/a.png")])),
        ),
        (
            object("chair"),
            only(texture(&[(Role::Colour, "wood/a.png")])),
        ),
    ]);
    assert_eq!(read.changes, expected);
    let written = text::write(&read.changes, &read.unknown).unwrap();
    for kept in [
        "texture = { color = \"a.png\", sheen = \"b.png\" } # mine\n",
        "texture = { color = \"metal/a.png\" }\n",
        "texture = { color = { library = \"of the house\" } }\n",
        "# the good one\n",
    ] {
        assert!(written.contains(kept), "{kept}: {written}");
    }
    let again = text::read(&written).unwrap();
    assert_eq!(again.changes, read.changes);
    assert_eq!(
        text::write(&again.changes, &again.unknown).unwrap(),
        written
    );

    // Another texture takes nothing of the one it replaces.
    let mut other = read.changes.clone();
    for target in [Target::Model, material("Wood"), object("chair")] {
        other.put(target, only(texture(&[(Role::Colour, "c.png")])));
    }
    let written = text::write(&other, &read.unknown).unwrap();
    assert_eq!(written.matches("{ color = \"c.png\" }").count(), 3);
    assert!(!written.contains("sheen") && !written.contains("library"));
}

#[test]
fn a_texture_never_leaves_the_folder_without_saying_so() {
    for wrong in [
        "\"/etc/a.png\"",
        "\"../a.png\"",
        "\"wood/../../a.png\"",
        "\"wood/a.txt\"",
        "\"\"",
        "3",
        "{}",
        "{ elsewhere = \"a.png\" }",
        "{ elsewhere = \"/srv/../a.png\" }",
        "{ elsewhere = \"/etc/passwd\" }",
        "{ elsewhere = 3 }",
    ] {
        let text =
            format!("[[change]]\non = 'model'\nroughness = 0.5\ntexture = {{ color = {wrong} }}\n");
        let read = text::read(&text).unwrap();
        assert_eq!(read.wrong.len(), 1, "{wrong}");
        let rest = changes([(Target::Model, only(rough(0.5)))]);
        assert_eq!(read.changes, rest, "{wrong}");
    }
    for wrong in ["texture = {}", "texture = 'a.png'", "texture = [1]"] {
        let read = text::read(&format!("[[change]]\non = 'model'\n{wrong}\n")).unwrap();
        assert_eq!((read.wrong.len(), read.changes.is_empty()), (1, true));
    }
    for wrong in ["0", "0.0001", "-1", "nan", "1001", "'large'"] {
        let read = text::read(&format!("[[change]]\non = 'model'\npattern = {wrong}\n"));
        assert!(read.unwrap().changes.is_empty(), "{wrong}");
    }

    let home = tempfile::tempdir().unwrap();
    let place = |path: &str| -> PathBuf {
        let path = home.path().canonicalize().unwrap().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not a picture").unwrap();
        path
    };
    let inside = place("opened/wood/oak_color.png");
    let away = place("away/pine_color.png");
    let sister = place("away/pine_normal.png");
    let folder = Folder::open(&home.path().join("opened")).unwrap();

    // Chosen from the disk, one of the folder is still one of the folder.
    let chosen = Worn::chosen(&folder, &inside).unwrap();
    assert_eq!(chosen, worn(&[(Role::Colour, "wood/oak_color.png")]));
    assert_eq!(
        chosen.files()[&Role::Colour].locate(&folder).unwrap(),
        inside
    );
    let chosen = Worn::chosen(&folder, &away).unwrap();
    let files: Vec<&TextureFile> = chosen.files().values().collect();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|file| file.is_elsewhere()));
    assert_eq!(files[0].locate(&folder).unwrap(), away);
    assert_eq!(files[1].locate(&folder).unwrap(), sister);
    assert!(Worn::chosen(&folder, &home.path().join("away/gone.png")).is_none());

    // A link that leads out is not followed for a file said to be inside.
    #[cfg(unix)]
    {
        let link = folder.root().join("linked.png");
        std::os::unix::fs::symlink(&away, &link).unwrap();
        let file = TextureFile::inside(Path::new("linked.png")).unwrap();
        assert!(file.locate(&folder).is_err());
        let file = TextureFile::chosen(&folder, &link).unwrap();
        assert!(file.is_elsewhere() && file.locate(&folder).unwrap() == away);
    }
}

#[test]
fn a_file_made_by_hand_loses_only_what_is_wrong() {
    let text = r##"# mine
from = "elsewhere"

[[change]]
tint = "#8A5A3C" # as the leather
on = { material = "Seat", object = "chair" }
roughness = 1.5
shine = [1, 2]

[change.texture]
file = "a.png"

# the legs
[[change]]
on.object = "chair/leg"
roughness = 1
metallic = nan
tint = "blue"

[[change]]
on = { object = "chair", zone = "back" }
tint = "#000000"

[[change]]
on = { object = "chair/leg" }
roughness = 0.5
hidden = true

[[change]]
on = "model"
hidden = true
metallic = 0.12345

[[change]]
roughness = 0.5

[author]
name = "me"
# the end
"##;
    let read = text::read(text).unwrap();
    let of_leg = Settings {
        hidden: true,
        ..only(rough(1.0))
    };
    let expected = changes([
        (material_of("chair", "Seat"), only(tint([0x8a, 0x5a, 0x3c]))),
        (object("chair/leg"), of_leg),
        (Target::Model, only(metal(0.123))),
    ]);
    assert_eq!(read.changes, expected);
    let wrong: Vec<usize> = read.wrong.iter().map(|wrong| wrong.change).collect();
    assert_eq!(wrong, [1, 2, 2, 3, 4, 5, 6], "{:?}", read.wrong);

    // The wrong values are gone; all that is not known is there, with the comments.
    let expected = r##"version = 1
# mine
from = "elsewhere"

[author]
name = "me"

[[change]]
on = "model"
metallic = 0.123

# the legs
[[change]]
on = { object = "chair/leg" }
roughness = 1.0
hidden = true

[[change]]
on = { object = "chair", material = "Seat" }
tint = "#8a5a3c" # as the leather
shine = [1, 2]

[change.texture]
file = "a.png"

[[change]]
on = { object = "chair", zone = "back" }
tint = "#000000"

[[change]]
roughness = 0.5
# the end
"##;
    let written = text::write(&read.changes, &read.unknown).unwrap();
    assert_eq!(written, expected);
    let again = text::read(&written).unwrap();
    assert_eq!(again.changes, read.changes);
    assert_eq!(
        text::write(&again.changes, &again.unknown).unwrap(),
        written
    );

    // Everything put back: what is not known stays, and what was about a change goes with it.
    let written = text::write(&Changes::default(), &read.unknown).unwrap();
    assert!(
        written.contains("shine = [1, 2]\n\n[change.texture]\n"),
        "{written}"
    );
    assert!(
        !written.contains("the legs") && !written.contains("leather"),
        "{written}"
    );
    assert!(text::read(&written).unwrap().changes.is_empty());
}

#[test]
fn a_text_that_is_not_understood_is_an_error() {
    let newer = text::read("version = 2\n[[change]]\non = 'model'\nroughness = 1\n");
    assert_eq!(newer.unwrap_err(), TextError::Newer(2));
    for (text, expected) in [
        ("a = 1\nb =\n", "line 2"),
        ("version = 'one'", "version"),
        ("version = 0", "version"),
        ("change = 3", "list"),
        ("change = [3]", "list"),
        ("[change]\non = 'model'", "list"),
    ] {
        let error = text::read(text).unwrap_err().to_string();
        assert!(error.contains(expected), "{text}: {error}");
    }
    // The other way TOML writes a list.
    let read = text::read("change = [{ on = 'model', roughness = 1 }]").unwrap();
    assert_eq!(read.changes, changes([(Target::Model, only(rough(1.0)))]));
    assert!(text::read("change = []").unwrap().changes.is_empty());
}

#[test]
fn any_name_is_read_back() {
    let mut odd: Vec<String> = [
        "'\"",
        "a\nb\r\n\tc",
        "'''\"\"\"\\",
        "\0\u{1b}\u{7f}\u{85}\u{2028}\u{feff}",
        "#",
        " ",
        "{ on = \"model\" }",
        "é/日本/🪑",
        "~0~1~2#99999999999999999999",
        "////",
        "\\u0041",
    ]
    .map(str::to_owned)
    .into();
    odd.push("/".repeat(10_000));
    odd.push("x".repeat(100_000));
    let list = odd.iter().flat_map(|name| {
        let of = material_of(name, name);
        [material(name), object(name), of].map(|target| (target, only(rough(0.5))))
    });
    let all = changes(list);
    let text = text::write(&all, &Unknown::default()).unwrap();
    let read = text::read(&text).unwrap();
    assert_eq!(read.changes, all);
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);
    let places = Places::of(&chair());
    assert_eq!(places.looks(&all).waiting().len(), all.iter().count());
}

#[test]
fn a_text_made_for_harm_is_bounded() {
    let million = "[[change]]\n".repeat(1_000_000);
    assert_eq!(text::read(&million).unwrap_err(), TextError::TooLarge);

    // All on one place, all wrong, and all on places of their own.
    let same = "[[change]]\non = 'model'\nroughness = 9\n".repeat(20_000);
    let read = text::read(&same).unwrap();
    assert_eq!((read.changes.is_empty(), read.wrong.len()), (true, 20_000));
    let mut own = String::new();
    for index in 0..30_000 {
        writeln!(own, "[[change]]\non.object = 'a/{index}'\nhidden = true").unwrap();
    }
    assert_eq!(text::read(&own).unwrap().changes.iter().count(), 30_000);

    // Eighty tables inside each other, each under eighty names.
    let names = ["a"; 79].join(".");
    let mut deep = String::new();
    for _ in 0..79 {
        write!(deep, "{{{names}=").unwrap();
    }
    deep = format!("x = {deep}1{}", "}".repeat(79));
    let error = text::read(&deep).unwrap_err();
    assert!(matches!(error, TextError::NotUnderstood(_)), "{error}");
    assert!(text::read(&format!("x = {}", "[".repeat(1_000_000))).is_err());

    // What would not be read back is not written.
    let large = changes([(object(&"x".repeat(MOST_BYTES)), hidden())]);
    let written = text::write(&large, &Unknown::default());
    assert_eq!(written.unwrap_err(), TextError::TooLarge);
}
