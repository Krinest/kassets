//! What is changed on a model: which change wins, the history, a model exported again, the text.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use kassets_core::changes::text::{self, At, MOST_BYTES, TextError, Unknown};
use kassets_core::changes::{
    Changes, Layer, LayerChange, LayerId, Layers, Length, Look, Looks, MOST_LAYERS, Mask, Piece,
    Places, Said, Setting, Settings, Share, Target, TextureFile, Tint, Trial, Worn,
};
use kassets_core::glam::{Affine2, Mat4, Vec3};
use kassets_core::model::{Channel, Map, Material, Mesh, Part, Surface, Wrap};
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
            volume: None,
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

fn ranks(changes: &[usize]) -> Vec<At> {
    changes.iter().copied().map(At::Change).collect()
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

/// The number of the material multiplies its picture, and the one that is set takes the place of both.
#[test]
fn a_number_set_over_a_picture_is_a_change() {
    let map = |channel| Map {
        texture: 0,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    let mut model = chair();
    model.materials[0] = Material {
        roughness: 1.0,
        roughness_map: Some(map(Channel::Green)),
        // Its picture changes nothing.
        metallic: 0.0,
        metallic_map: Some(map(Channel::Blue)),
        ..model.materials[0].clone()
    };
    let places = Places::of(&model);
    let mut trial = Trial::default();
    trial.set(&places, &[object("chair")], rough(1.0));
    trial.set(&places, &[object("chair")], metal(0.0));
    let look = places.looks(trial.changes()).of(piece(CHAIR, WOOD));
    assert_eq!(look.roughness, Some(share(1.0)));
    let own = Places::of(&chair());
    let mut plain = Trial::default();
    plain.set(&own, &[object("lamp")], rough(0.7));
    plain.set(&own, &[object("lamp")], metal(0.0));
    assert!(plain.changes().is_empty());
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
fn all_as_kept_can_be_undone() {
    let places = Places::of(&chair());
    let kept = changes([
        (material("Metal"), only(tint([1, 2, 3]))),
        (object("gone"), only(metal(1.0))),
    ]);
    let mut trial = Trial::new(kept.clone());
    trial.set(&places, &[material("Metal")], tint([9, 9, 9]));
    trial.set(&places, &[Target::Model], rough(0.1));
    let tried = trial.changes().clone();
    trial.all_as(&kept);
    assert_eq!(trial.changes(), &kept);
    assert!(trial.undo());
    assert_eq!(trial.changes(), &tried);
    // From nothing.
    let mut trial = Trial::default();
    trial.all_as(&kept);
    assert_eq!(trial.changes(), &kept);
    // Once it is so, it is no step.
    assert!(trial.undo() && !trial.can_undo());
    trial.all_as(&Changes::default());
    assert!(!trial.can_undo());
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

/// Whether a piece is in one of these places, by its names.
fn is_in(model: &Model, piece: Piece, on: &[Target]) -> bool {
    let path = model.part_path(piece.part);
    let key = piece
        .material
        .map_or(String::new(), |it| model.material_key(it));
    on.iter().any(|target| match target {
        Target::Model => true,
        Target::Material(material) => *material == key,
        Target::Object(object) => path == *object || path.starts_with(&format!("{object}/")),
        Target::MaterialOf { object, material } => path == *object && *material == key,
        Target::Zone { object, zone } => path == format!("{object}/{zone}"),
    })
}

/// What a gesture asks for is what is seen on all it touches.
fn is_seen_there(places: &Places, trial: &Trial, on: &[Target], setting: &Setting) {
    let looks = places.looks(trial.changes());
    let model = chair();
    for it in places.pieces() {
        if !is_in(&model, it, on) {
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
    let wrong: Vec<At> = read.wrong.iter().map(|wrong| wrong.at.clone()).collect();
    assert_eq!(wrong, ranks(&[1, 2, 2, 3, 4, 5, 6]), "{:?}", read.wrong);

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

// ---------------------------------------------------------------- the layers

fn number(id: u64) -> LayerId {
    LayerId::new(id).unwrap()
}

/// One of a colour, seen everywhere.
fn layer(id: u64, name: &str) -> Layer {
    Layer {
        id: number(id),
        name: name.into(),
        strength: share(0.5),
        mask: Mask::Everywhere,
        settings: only(tint([id as u8, 0, 0])),
    }
}

fn layers(list: impl IntoIterator<Item = Layer>) -> Layers {
    Layers {
        list: list.into_iter().collect(),
        ..Layers::default()
    }
}

fn layered(list: impl IntoIterator<Item = (Target, Layers)>) -> Changes {
    let mut changes = Changes::default();
    for (target, layers) in list {
        changes.put_layers(target, layers);
    }
    changes
}

/// The names of the layers of a piece, from the lowest to the highest.
fn stack(places: &Places, trial: &Trial, part: usize, material: Option<usize>) -> Vec<String> {
    let looks = places.looks(trial.changes());
    let stack = looks.layers(piece(part, material)).iter();
    stack.map(|layer| layer.name.to_string()).collect()
}

fn strength(value: f32) -> LayerChange {
    LayerChange::Strength(share(value))
}

#[test]
fn layers_are_added_named_carried_hidden_and_removed() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let on = [material("Metal"), object("chair")];
    let mut copies = vec![Changes::default()];

    let low = trial.add_layer(&places, &on, "Dust").unwrap();
    copies.push(trial.changes().clone());
    let high = trial.add_layer(&places, &on, "Dust").unwrap();
    copies.push(trial.changes().clone());
    assert_ne!(low, high);
    trial.rename_layer(high, "Worn edges");
    copies.push(trial.changes().clone());
    for change in [
        LayerChange::Setting(tint([200, 180, 150])),
        strength(0.42),
        LayerChange::Mask(Mask::Edges),
    ] {
        trial.change_layer(&places, &on, high, &change);
        copies.push(trial.changes().clone());
    }
    for (part, of) in [(CHAIR, WOOD), (LEG, METAL), (LAMP, METAL)] {
        assert_eq!(stack(&places, &trial, part, of), ["Dust", "Worn edges"]);
        let look = places.looks(trial.changes()).of(piece(part, of));
        // The other one says nothing yet.
        assert_eq!(look.layers.len(), 1);
        assert_eq!(look.layers[0].strength, share(0.42));
        assert_eq!(look.layers[0].mask, Mask::Edges);
        assert_eq!(look.layers[0].look.tint, Some(Tint([200, 180, 150])));
    }
    assert!(stack(&places, &trial, LAMP, None).is_empty());

    trial.move_layer(&places, &on, low, Some(high));
    copies.push(trial.changes().clone());
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Worn edges", "Dust"]);
    trial.move_layer(&places, &on, low, None);
    copies.push(trial.changes().clone());
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Dust", "Worn edges"]);
    trial.change_layer(&places, &on, high, &LayerChange::Hidden(true));
    copies.push(trial.changes().clone());
    let looks = places.looks(trial.changes());
    assert!(looks.of(piece(LEG, METAL)).layers.is_empty());
    assert!(!looks.of(piece(LEG, METAL)).hidden);
    trial.remove_layer(&places, &on, low);
    copies.push(trial.changes().clone());
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Worn edges"]);
    trial.remove_layer(&places, &on, high);
    assert!(trial.changes().is_empty());

    // Each of them is one step.
    for copy in copies.iter().rev() {
        assert!(trial.undo());
        assert_eq!(trial.changes(), copy);
    }
    assert!(!trial.can_undo());
    // A number is not given again, even after its layer was taken back.
    let other = trial.add_layer(&places, &on, "Snow").unwrap();
    assert!(other > high);

    // Nor is a layer put on what is not there, and a whole drag is one step too.
    assert_eq!(trial.add_layer(&places, &[object("gone")], "Snow"), None);
    let before = trial.changes().clone();
    trial.begin();
    for value in 0..100 {
        trial.change_layer(&places, &on, other, &strength(value as f32 / 100.0));
    }
    trial.end();
    assert!(trial.undo());
    assert_eq!(trial.changes(), &before);
}

#[test]
fn a_piece_is_as_opened_when_nothing_is_said_of_it() {
    let places = Places::of(&chair());
    let is_as_opened = |trial: &Trial, part, of| {
        let looks = places.looks(trial.changes());
        looks.is_as_opened(piece(part, of))
    };
    let mut trial = Trial::default();
    assert!(is_as_opened(&trial, LEG, METAL));
    trial.set(&places, &[material("Metal")], tint([10, 20, 30]));
    assert!(!is_as_opened(&trial, LEG, METAL));
    assert!(is_as_opened(&trial, CHAIR, WOOD));
    assert!(trial.undo());
    assert!(is_as_opened(&trial, LEG, METAL));

    // A layer counts before it changes anything, and hidden too.
    let on = [object("chair")];
    let id = trial.add_layer(&places, &on, "Dust").unwrap();
    assert!(!is_as_opened(&trial, LEG, METAL));
    assert!(is_as_opened(&trial, LAMP, METAL));
    trial.change_layer(&places, &on, id, &LayerChange::Hidden(true));
    assert!(!is_as_opened(&trial, LEG, METAL));
    trial.remove_layer(&places, &on, id);
    assert!(is_as_opened(&trial, LEG, METAL));
}

#[test]
fn the_layers_of_every_place_add_up_in_order() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    // From the most precise to the widest: the order in time does not count.
    for (name, target) in [
        ("piece", material_of("chair/frame", "Metal")),
        ("leg", object("chair/frame/leg")),
        ("frame", object("chair/frame")),
        ("chair", object("chair")),
        ("metal", material("Metal")),
        ("model", Target::Model),
        ("frame 2", object("chair/frame")),
    ] {
        trial.add_layer(&places, &[target], name).unwrap();
    }
    let stack = |part, of| stack(&places, &trial, part, of);
    assert_eq!(
        stack(FRAME, METAL),
        ["model", "metal", "chair", "frame", "frame 2", "piece"]
    );
    assert_eq!(stack(FRAME, WOOD), ["model", "chair", "frame", "frame 2"]);
    assert_eq!(
        stack(LEG, METAL),
        ["model", "metal", "chair", "frame", "frame 2", "leg"]
    );
    assert_eq!(stack(LAMP, METAL), ["model", "metal"]);
    assert_eq!(stack(LAMP, None), ["model"]);

    // Put again in a more precise place, a layer keeps its rank, unless that place orders it.
    let places_of = |list: Vec<Layer>| {
        layered([
            (material("Metal"), layers([layer(1, "a"), layer(2, "b")])),
            (object("chair/frame/leg"), layers(list)),
        ])
    };
    let ranks = |list: Vec<Layer>| {
        let looks = places.looks(&places_of(list));
        let of = looks.layers(piece(LEG, METAL)).iter();
        of.map(|layer| layer.id.get()).collect::<Vec<_>>()
    };
    assert_eq!(ranks(vec![layer(1, "a")]), [1, 2]);
    assert_eq!(ranks(vec![layer(3, "c")]), [1, 2, 3]);
    assert_eq!(ranks(vec![layer(1, "a"), layer(3, "c")]), [1, 2, 3]);
    assert_eq!(ranks(vec![layer(3, "c"), layer(1, "a")]), [2, 3, 1]);
    assert_eq!(ranks(vec![layer(2, "b"), layer(1, "a")]), [2, 1]);
}

#[test]
fn a_layer_of_no_strength_changes_nothing() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let on = [material("Metal")];
    let metal_pieces = [FRAME, LEG, OTHER_LEG, LAMP].map(|part| piece(part, METAL));
    let mut before = places.looks(trial.changes());
    let mut told = |trial: &Trial| {
        let now = places.looks(trial.changes());
        let changed = places.changed(&before, &now);
        before = now;
        changed
    };

    // One that says nothing, or only how large a pattern it does not have is.
    let id = trial.add_layer(&places, &on, "Dust").unwrap();
    assert_eq!(told(&trial), []);
    let large = LayerChange::Setting(pattern(2.0));
    trial.change_layer(&places, &on, id, &large);
    assert_eq!(told(&trial), []);
    let red = LayerChange::Setting(tint([255, 0, 0]));
    trial.change_layer(&places, &on, id, &red);
    assert_eq!(told(&trial), metal_pieces);

    // Its name is not drawn, and its strength is.
    trial.rename_layer(id, "Rust");
    assert_eq!(told(&trial), []);
    trial.change_layer(&places, &on, id, &strength(0.6));
    assert_eq!(told(&trial), metal_pieces);

    trial.change_layer(&places, &on, id, &strength(0.0));
    let look = places.looks(trial.changes()).of(piece(LEG, METAL));
    assert_eq!(look, Look::default());
    trial.undo();
    trial.change_layer(&places, &on, id, &LayerChange::Hidden(true));
    let look = places.looks(trial.changes()).of(piece(LEG, METAL));
    assert_eq!(look, Look::default());
    trial.change_layer(&places, &on, id, &LayerChange::Hidden(false));
    let as_opened = LayerChange::Setting(tint([0; 3]).as_opened());
    trial.change_layer(&places, &on, id, &as_opened);
    let look = places.looks(trial.changes()).of(piece(LEG, METAL));
    assert_eq!(look, Look::default());
    // It is there all along.
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Rust"]);
}

#[test]
fn a_layer_is_changed_only_where_it_is_touched() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let everywhere = [material("Metal")];
    let leg = [object("chair/frame/leg")];
    let dust = trial.add_layer(&places, &everywhere, "Dust").unwrap();
    let red = LayerChange::Setting(tint([255, 0, 0]));
    trial.change_layer(&places, &everywhere, dust, &red);
    let start = trial.changes().clone();
    let own = |trial: &Trial, part| {
        let looks = places.looks(trial.changes());
        looks.layers(piece(part, METAL)).first().cloned()
    };

    // One of the four that wear it, held as an object: the others stay as they are.
    trial.change_layer(&places, &leg, dust, &strength(0.9));
    assert_eq!(own(&trial, LEG).unwrap().strength, share(0.9));
    for part in [FRAME, OTHER_LEG, LAMP] {
        assert_eq!(own(&trial, part).unwrap().strength, share(0.5));
    }
    // It is said once more, for that leg.
    assert_eq!(trial.changes().layered().count(), 2);

    // It is still the same layer: another change of all of them comes to that leg too, which keeps
    // its strength until that one is changed.
    let blue = LayerChange::Setting(tint([0, 0, 255]));
    trial.change_layer(&places, &everywhere, dust, &blue);
    let there = own(&trial, LEG).unwrap();
    assert_eq!(there.settings, only(tint([0, 0, 255])));
    assert_eq!(there.strength, share(0.9));
    trial.change_layer(&places, &everywhere, dust, &strength(0.5));
    trial.change_layer(&places, &everywhere, dust, &red);
    // Nothing is left of what the leg had of its own.
    assert_eq!(trial.changes(), &start);

    // Hidden, then removed, on one of them.
    trial.change_layer(&places, &leg, dust, &LayerChange::Hidden(true));
    let looks = places.looks(trial.changes());
    assert!(looks.of(piece(LEG, METAL)).layers.is_empty());
    assert_eq!(looks.of(piece(OTHER_LEG, METAL)).layers.len(), 1);
    trial.remove_layer(&places, &leg, dust);
    assert_eq!(own(&trial, LEG), None);
    assert!(own(&trial, OTHER_LEG).is_some());

    // One put on the leg, carried under one that comes from everywhere, there only.
    assert!(trial.undo() && trial.undo());
    let mud = trial.add_layer(&places, &leg, "Mud").unwrap();
    let rust = trial.add_layer(&places, &everywhere, "Rust").unwrap();
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Dust", "Rust", "Mud"]);
    trial.move_layer(&places, &leg, mud, Some(dust));
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Dust", "Mud", "Rust"]);
    trial.move_layer(&places, &leg, rust, None);
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Rust", "Dust", "Mud"]);
    assert_eq!(stack(&places, &trial, OTHER_LEG, METAL), ["Dust", "Rust"]);
    // Everywhere, where some have others between the two.
    trial.move_layer(&places, &everywhere, dust, Some(rust));
    assert_eq!(stack(&places, &trial, LEG, METAL), ["Rust", "Dust", "Mud"]);
    assert_eq!(stack(&places, &trial, OTHER_LEG, METAL), ["Rust", "Dust"]);

    // Once a layer is seen nowhere, nothing is left of it.
    trial.remove_layer(&places, &leg, dust);
    trial.remove_layer(&places, &everywhere, rust);
    trial.remove_layer(&places, &leg, mud);
    let rest = [FRAME, OTHER_LEG, LAMP].map(|part| piece(part, METAL));
    let rest = rest.map(|it| material_of(&chair().part_path(it.part), "Metal"));
    trial.remove_layer(&places, &rest, dust);
    assert_eq!(trial.changes(), &Changes::default());
}

#[test]
fn a_hand_changes_the_layers_its_parts_share() {
    let places = Places::of(&chair());
    let mut trial = Trial::default();
    let both = [object("chair/frame/leg"), object("lamp")];
    let own = trial.add_layer(&places, &both[..1], "Mud").unwrap();
    let shared = trial.add_layer(&places, &both, "Dust").unwrap();
    let of_metal = trial
        .add_layer(&places, &[material("Metal")], "Rust")
        .unwrap();
    let share_of = |trial: &Trial, on: &[Target]| {
        let looks = places.looks(trial.changes());
        places.shared_layers(&looks, on)
    };
    assert_eq!(share_of(&trial, &both), [shared]);
    assert_eq!(share_of(&trial, &both[..1]), [of_metal, own, shared]);
    assert_eq!(share_of(&trial, &[material("Metal")]), [of_metal]);
    assert_eq!(share_of(&trial, &[object("gone")]), []);

    // What the parts do not share changes only where it is.
    let hidden = LayerChange::Hidden(true);
    trial.change_layer(&places, &both, of_metal, &hidden);
    let looks = places.looks(trial.changes());
    assert!(
        looks
            .layers(piece(LAMP, None))
            .iter()
            .all(|it| it.id == shared)
    );
    assert!(looks.layers(piece(LAMP, METAL))[0].settings.hidden);
    assert!(!looks.layers(piece(OTHER_LEG, METAL))[0].settings.hidden);
}

#[test]
fn more_layers_than_are_drawn_are_said_and_kept() {
    let places = Places::of(&chair());
    let many = (1..=MOST_LAYERS as u64 + 2).map(|id| layer(id, "one more"));
    let mut quiet = layer(100, "hidden");
    quiet.settings.hidden = true;
    let all = layered([
        (object("lamp"), layers(many)),
        (material("Metal"), layers([quiet])),
    ]);
    let looks = places.looks(&all);
    let drawn = looks.of(piece(LAMP, METAL)).layers;
    let red: Vec<u8> = drawn.iter().map(|it| it.look.tint.unwrap().0[0]).collect();
    assert_eq!(red, [3, 4, 5, 6, 7]);
    assert_eq!(looks.layers(piece(LAMP, METAL)).len(), 8);
    let said = [(piece(LAMP, None), 2), (piece(LAMP, METAL), 2)];
    assert_eq!(looks.too_many_layers(), said);
    let text = text::write(&all, &Unknown::default()).unwrap();
    assert_eq!(text::read(&text).unwrap().changes, all);

    // One less of those that change something, and one less is said.
    let mut trial = Trial::new(all);
    let hidden = LayerChange::Hidden(true);
    trial.change_layer(&places, &[object("lamp")], number(7), &hidden);
    let looks = places.looks(trial.changes());
    assert_eq!(looks.too_many_layers()[0].1, 1);

    // Far too many for a hand, on one place: they are bounded when they are seen, never lost.
    let mut text = "[[change]]\non = 'model'\n".to_owned();
    text += &"[[change.layer]]\ntint = '#010203'\n".repeat(30_000);
    let mut trial = Trial::new(text::read(&text).unwrap().changes);
    let looks = places.looks(trial.changes());
    assert_eq!(looks.of(piece(CHAIR, WOOD)).layers.len(), MOST_LAYERS);
    assert!(looks.layers(piece(CHAIR, WOOD)).len() < 100);
    trial.change_layer(&places, &[Target::Model], number(1), &strength(0.1));
    let list = trial.changes().layers(&Target::Model).list;
    assert_eq!((list.len(), list[0].strength), (30_000, share(0.1)));
    assert_eq!(trial.add_layer(&places, &[Target::Model], "Snow"), None);
}

#[test]
fn layers_are_kept_with_the_changes() {
    let dust = Layer {
        strength: share(0.36),
        mask: Mask::FromAbove,
        settings: only(texture(&[(Role::Colour, "surfaces/grains.png")])).with(pattern(0.2)),
        ..layer(1, "Dust")
    };
    let mut edges = Layer {
        strength: share(0.42),
        mask: Mask::Edges,
        settings: only(tint([0xc9, 0xb7, 0x9a])),
        ..layer(2, "Worn \"edges\"")
    };
    edges.settings.hidden = true;
    let mut of_chair = layers([Layer {
        mask: Mask::Patches,
        settings: Settings::default(),
        ..edges.clone()
    }]);
    of_chair.without.insert(number(1));
    let mut all = layered([
        (material("Metal"), layers([dust, edges])),
        (object("chair"), of_chair),
    ]);
    all.put(object("chair"), only(rough(0.5)));
    let text = text::write(&all, &Unknown::default()).unwrap();
    let expected = r##"version = 1

[[change]]
on = { material = "Metal" }

[[change.layer]]
id = 1
name = "Dust"
strength = 0.36
mask = "from above"
texture = { color = "surfaces/grains.png" }
pattern = 0.2

[[change.layer]]
id = 2
name = 'Worn "edges"'
strength = 0.42
mask = "edges"
tint = "#c9b79a"
hidden = true

[[change]]
on = { object = "chair" }
roughness = 0.5
without = [1]

[[change.layer]]
id = 2
name = 'Worn "edges"'
strength = 0.42
mask = "patches"
"##;
    assert_eq!(text, expected);
    let read = text::read(&text).unwrap();
    assert_eq!(read.changes, all);
    assert_eq!(read.wrong, []);
    assert_eq!(text::write(&read.changes, &read.unknown).unwrap(), text);
}

#[test]
fn layers_made_by_hand_keep_what_is_not_known() {
    let text = r##"[[change]]
on = "model"

# the good one
[[change.layer]]
name = "Snow"
depth = 3 # cm
mask = "snow line"
tint = "#ffffff"

[[change.layer]]
id = 1
mask = { from = "edges", width = 0.01 }
[change.layer.finish]
coat = 1

[[change.layer]]
id = 1
strength = 3
roughness = "as opened"
metallic = 1

[[change]]
on = { object = "chair" }
without = ["Snow"]
layer = 3
"##;
    let read = text::read(text).unwrap();
    let wrong: Vec<At> = read.wrong.iter().map(|wrong| wrong.at.clone()).collect();
    assert_eq!(wrong, ranks(&[1, 1, 1, 1, 2, 2]), "{:?}", read.wrong);
    // One without a number gets one, and so does the second of a number.
    let plain = |id| Layer {
        strength: share(1.0),
        settings: Settings::default(),
        ..layer(id, "")
    };
    let snow = Layer {
        name: "Snow".into(),
        mask: Mask::NotKnown,
        settings: only(tint([255; 3])),
        ..plain(2)
    };
    let numbered = Layer {
        mask: Mask::NotKnown,
        ..plain(1)
    };
    let last = Layer {
        settings: only(metal(1.0)),
        ..plain(3)
    };
    let expected = layered([(Target::Model, layers([snow, numbered, last]))]);
    assert_eq!(read.changes, expected);
    // A mask that is not known is not everywhere.
    let places = Places::of(&chair());
    let look = places.looks(&read.changes).of(piece(CHAIR, WOOD));
    assert_eq!(look.layers.len(), 1);
    assert_eq!(look.layers[0].look.metallic, Some(share(1.0)));

    let written = text::write(&read.changes, &read.unknown).unwrap();
    for kept in [
        "# the good one\n[[change.layer]]\nid = 2\nname = \"Snow\"\n",
        "mask = \"snow line\"\n",
        "depth = 3 # cm\n",
        "mask = { from = \"edges\", width = 0.01 }\n",
        "[change.layer.finish]\ncoat = 1\n",
    ] {
        assert!(written.contains(kept), "{kept}: {written}");
    }
    let again = text::read(&written).unwrap();
    assert_eq!(again.changes, read.changes);
    let twice = text::write(&again.changes, &again.unknown).unwrap();
    assert_eq!(twice, written);

    // The rest stays when another mask is chosen, and goes away with the layer.
    let mut trial = Trial::new(read.changes);
    let on = [Target::Model];
    let mask = LayerChange::Mask(Mask::Hollows);
    trial.change_layer(&places, &on, number(2), &mask);
    let written = text::write(trial.changes(), &read.unknown).unwrap();
    assert!(!written.contains("snow line"), "{written}");
    assert!(written.contains("mask = \"hollows\"\n"), "{written}");
    assert!(written.contains("depth = 3 # cm\n"), "{written}");
    trial.remove_layer(&places, &on, number(2));
    let written = text::write(trial.changes(), &read.unknown).unwrap();
    assert!(!written.contains("depth") && !written.contains("good one"));
    assert!(written.contains("coat = 1"), "{written}");
}

#[test]
fn the_layers_of_a_part_that_is_gone_wait() {
    let old = Places::of(&chair());
    let mut trial = Trial::default();
    let on = [object("chair"), object("lamp")];
    let dust = trial.add_layer(&old, &on, "Dust").unwrap();
    let snow = trial.add_layer(&old, &on[1..], "Snow").unwrap();

    // Exported again without its lamp.
    let again = model(&[("chair", None, &[WOOD])], &["Wood"]);
    let new = Places::of(&again);
    assert_eq!(new.looks(trial.changes()).waiting(), &on[1..]);
    trial.change_layer(&new, &on, dust, &strength(0.8));
    trial.change_layer(&new, &[Target::Model], snow, &strength(0.8));
    trial.remove_layer(&new, &[Target::Model], dust);
    assert!(trial.changes().layers(&on[0]).is_empty());
    // A layer that is added now is neither of those that wait.
    let rust = trial.add_layer(&new, &on, "Rust").unwrap();
    assert!(rust > snow);
    // A name is that of the layer, wherever it is.
    trial.rename_layer(snow, "Ice");

    let looks = old.looks(trial.changes());
    assert_eq!(looks.waiting(), []);
    let of_lamp = looks.layers(piece(LAMP, METAL));
    let of_lamp: Vec<_> = of_lamp.iter().map(|it| (it.id, &*it.name)).collect();
    assert_eq!(of_lamp, [(dust, "Dust"), (snow, "Ice")]);
    assert_eq!(looks.layers(piece(LAMP, METAL))[1].strength, share(0.5));
}

#[test]
fn a_layer_is_dragged_on_a_large_model() {
    let names: Vec<String> = (0..5_000).map(|index| format!("part {index}")).collect();
    let objects = names.iter().enumerate().map(|(index, name)| {
        let first = index - index % 50;
        (name.as_str(), (index > first).then_some(first), BOTH)
    });
    let objects: Vec<_> = objects.collect();
    let model = model(&objects, &["Wood", "Metal"]);
    let places = Places::of(&model);
    let alone = (0..5_000).filter(|index| index % 50 != 0);
    let alone: Vec<Target> = alone
        .map(|it| Target::Object(model.part_path(it)))
        .collect();
    let mut trial = Trial::default();
    let id = trial.add_layer(&places, &alone, "Dust").unwrap();
    let everywhere = [material("Metal")];
    let of_metal = trial.add_layer(&places, &everywhere, "Rust").unwrap();
    trial.begin();
    for value in 0..10 {
        trial.change_layer(&places, &alone, id, &strength(value as f32 / 20.0));
        let value = strength(value as f32 / 40.0);
        trial.change_layer(&places, &everywhere, of_metal, &value);
    }
    trial.end();
    let looks = places.looks(trial.changes());
    let of = |part| looks.layers(piece(part, METAL));
    assert_eq!(of(0).len(), 1);
    assert!((0..5_000).all(|part| of(part)[0].strength == share(0.225)));
    assert_eq!(of(4_999)[1].strength, share(0.45));
    assert_eq!(trial.changes().layered().count(), alone.len() + 1);
    let text = text::write(trial.changes(), &Unknown::default()).unwrap();
    assert_eq!(&text::read(&text).unwrap().changes, trial.changes());
}

/// Against the simplest layers there are: a list for each piece, and a copy of the changes after
/// each step.
#[test]
fn any_mix_of_gestures_on_layers_can_be_undone() {
    let model = chair();
    let places = Places::of(&model);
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
    let stacks = |trial: &Trial| -> Vec<Vec<Layer>> {
        let looks = places.looks(trial.changes());
        places
            .pieces()
            .map(|it| looks.layers(it).to_vec())
            .collect()
    };
    let rank = |stack: &[Layer], id| stack.iter().position(|it| it.id == id);
    for seed in 1..=60 {
        let mut made = Made(seed * 0x9e37_79b9);
        let mut trial = Trial::new(layered([(object("gone"), layers([layer(1, "waits")]))]));
        let mut ids = vec![number(1)];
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
                3 if made.below(10) == 0 => trial.all_as_opened(),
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
                        let id = ids[made.below(ids.len())];
                        let other = ids[made.below(ids.len())];
                        let mut expected = stacks(&trial);
                        let touched = places.pieces().map(|it| is_in(&model, it, on));
                        let touched: Vec<bool> = touched.collect();
                        let hit = expected.iter_mut().zip(&touched);
                        let hit = hit.filter(|(_, is_touched)| **is_touched);
                        let hit = hit.map(|(stack, _)| stack);
                        match made.below(8) {
                            0 | 1 if ids.len() < 9 => {
                                let new = trial.add_layer(&places, on, "one more");
                                assert_eq!(new.is_some(), on.iter().any(|it| places.has(it)));
                                let mut now = stacks(&trial);
                                for (stack, is_touched) in now.iter_mut().zip(&touched) {
                                    let has = stack.iter().any(|it| Some(it.id) == new);
                                    assert_eq!(has, *is_touched);
                                    stack.retain(|it| Some(it.id) != new);
                                }
                                assert_eq!(now, expected);
                                ids.extend(new);
                                continue;
                            }
                            2 => {
                                trial.remove_layer(&places, on, id);
                                hit.for_each(|stack| stack.retain(|it| it.id != id));
                            }
                            3 | 4 => {
                                let over = (made.below(3) > 0).then_some(other);
                                trial.move_layer(&places, on, id, over);
                                for stack in hit {
                                    let Some(from) = rank(stack, id) else {
                                        continue;
                                    };
                                    if over == Some(id)
                                        || over.is_some_and(|it| rank(stack, it).is_none())
                                    {
                                        continue;
                                    }
                                    let one = stack.remove(from);
                                    let to = over.map_or(0, |it| rank(stack, it).unwrap() + 1);
                                    stack.insert(to, one);
                                }
                            }
                            kind => {
                                let value = share([0.0, 0.3, 0.7][made.below(3)]);
                                let hidden = made.below(2) == 0;
                                let change = match kind {
                                    5 => LayerChange::Strength(value),
                                    6 => LayerChange::Hidden(hidden),
                                    _ => LayerChange::Setting(Setting::Roughness(Said::To(value))),
                                };
                                trial.change_layer(&places, on, id, &change);
                                for it in hit.flatten().filter(|it| it.id == id) {
                                    match kind {
                                        5 => it.strength = value,
                                        6 => it.settings.hidden = hidden,
                                        _ => it.settings.roughness = Some(Said::To(value)),
                                    }
                                }
                            }
                        }
                        assert_eq!(stacks(&trial), expected, "{on:?} {id:?} {other:?}");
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
        }
        let last = trial.changes();
        let text = text::write(last, &Unknown::default()).unwrap();
        let read = text::read(&text).unwrap();
        assert_eq!((&read.changes, read.wrong.len()), (last, 0), "{text}");
    }
}
