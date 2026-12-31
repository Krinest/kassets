use std::rc::Rc;

use kassets_core::changes::{Choices, Given};
use kassets_core::declared::SettingKind;
use kassets_core::facts::{MaterialFacts, PartFacts, Roles, SourceFacts};
use kassets_core::made_of::{MadeValue, PartKind};
use kassets_core::solids::Detail;

use super::*;

/// What is said of a model with these objects, each by its path and with the keys of its materials.
/// An object comes after the one that holds it, as in a real one.
fn facts(objects: &[(&str, &[&str])]) -> Facts {
    let parts = objects.iter().map(|(path, worn)| {
        let (parent, step) = match path.rsplit_once('/') {
            Some((parent, step)) => (Some(parent.to_owned()), step),
            None => (None, *path),
        };
        PartFacts {
            path: (*path).to_owned(),
            id: (*path).to_owned(),
            kind: PartKind::Part,
            role: None,
            matter: None,
            pieces: None,
            name: name_in(step),
            label: None,
            parent,
            triangles: 12,
            same_corners: Some(0),
            materials: worn.iter().map(|key| (*key).to_owned()).collect(),
            source: None,
            own_box: None,
            position: [0.0; 3],
            rotation: None,
            scale: None,
            volume: None,
            volume_triangles: None,
            volume_corners: None,
            is_partly_bare: false,
            apart: None,
        }
    });
    let mut keys: Vec<&str> = Vec::new();
    for key in objects.iter().flat_map(|(_, worn)| worn.iter()) {
        if !keys.contains(key) {
            keys.push(key);
        }
    }
    Facts {
        size_m: None,
        triangles: 12 * objects.len(),
        unique_triangles: 12 * objects.len(),
        meshes: objects.len(),
        parts: parts.collect(),
        sources: None,
        matters: Vec::new(),
        materials: keys.into_iter().map(material).collect(),
        textures: Vec::new(),
        findings: Vec::new(),
    }
}

fn name_in(key: &str) -> String {
    key.split('#').next().unwrap_or_default().to_owned()
}

fn material(key: &str) -> MaterialFacts {
    MaterialFacts {
        key: key.to_owned(),
        id: key.to_owned(),
        name: name_in(key),
        base_color: [1.0; 3],
        metallic: 0.0,
        roughness: 0.5,
        opacity: 1.0,
        transparency: "opaque",
        alpha_cutoff: None,
        transmission: 0.0,
        emissive: [0.0; 3],
        double_sided: false,
        textures: Roles {
            base_color: None,
            metallic: None,
            roughness: None,
            normal: None,
            occlusion: None,
            opacity: None,
            emissive: None,
        },
    }
}

fn tree(objects: &[(&str, &[&str])]) -> Arc<Tree> {
    Arc::new(Tree::of(&"stool".into(), &facts(objects)))
}

fn shown_parts(objects: &[(&str, &[&str])]) -> Parts {
    let mut parts = Parts::default();
    parts.show(tree(objects), false);
    parts
}

const STOOL: [(&str, &[&str]); 5] = [
    ("frame", &[]),
    ("frame/leg", &["Wood"]),
    ("frame/leg#2", &["Wood", "Iron"]),
    ("frame/leg#2/foot", &["Rubber"]),
    ("cushion", &["Red"]),
];

// The rows of its list.
const WHOLE: usize = 0;
const FRAME: usize = 1;
const LEG: usize = 2;
const OTHER_LEG: usize = 3;
const WOOD: usize = 4;
const IRON: usize = 5;
const FOOT: usize = 6;
const CUSHION: usize = 7;

fn piece(part: usize, material: usize) -> Option<PieceKey> {
    Some(PieceKey {
        part,
        material: Some(material),
    })
}

fn names(parts: &Parts) -> Vec<&str> {
    let rows = parts.rows().into_iter();
    rows.filter_map(|row| parts.tree.get(row))
        .map(|part| part.name.as_ref())
        .collect()
}

#[test]
fn an_object_of_one_material_is_one_part() {
    let parts = shown_parts(&STOOL);
    let expected = [
        "stool", "frame", "leg", "leg#2", "Wood", "Iron", "foot", "cushion",
    ];
    assert_eq!(names(&parts), expected);
    let levels: Vec<usize> = parts.tree.parts.iter().map(|part| part.level).collect();
    assert_eq!(levels, [1, 1, 2, 2, 3, 3, 3, 1]);
    assert_eq!((parts.tree.count(), parts.tree.objects()), (5, 5));
    let foot = Target::MaterialOf {
        object: "frame/leg#2/foot".to_owned(),
        material: "Rubber".to_owned(),
    };
    assert_eq!(parts.tree.parts[FOOT].target, foot);
}

#[test]
fn a_second_click_takes_what_contains_it() {
    let mut parts = shown_parts(&STOOL);
    let mut click = |piece| {
        parts.click(piece, How::Alone);
        parts.chosen().to_vec()
    };
    let iron = piece(2, 1);
    for expected in [IRON, OTHER_LEG, FRAME, WHOLE, IRON] {
        assert_eq!(click(iron), [expected]);
    }
    // Elsewhere, it starts again.
    assert_eq!(click(iron), [OTHER_LEG]);
    assert_eq!(click(piece(1, 0)), [LEG]);
    assert_eq!(click(piece(1, 0)), [FRAME]);
    assert_eq!(click(piece(4, 3)), [CUSHION]);
    assert_eq!(click(piece(4, 3)), [WHOLE]);
    assert_eq!(click(None), [0_usize; 0]);

    // The key does the same.
    parts.choose(FOOT, How::Alone);
    for expected in [OTHER_LEG, FRAME, WHOLE, WHOLE] {
        parts.widen();
        assert_eq!(parts.chosen(), [expected]);
    }
}

#[test]
fn what_holds_nothing_more_is_skipped() {
    let mut parts = shown_parts(&[
        ("scene", &[]),
        ("scene/group", &[]),
        ("scene/group/ball", &["Glass"]),
    ]);
    let ball = piece(2, 0);
    parts.click(ball, How::Alone);
    assert_eq!(parts.chosen(), [2]);
    // There is only one thing to see: nothing contains it.
    assert_eq!(parts.holder(), None);
    parts.click(ball, How::Alone);
    assert_eq!(parts.chosen(), [2]);
}

#[test]
fn several_parts_are_chosen() {
    let mut parts = shown_parts(&STOOL);
    parts.click(piece(1, 0), How::Alone);
    parts.click(piece(2, 1), How::Also);
    assert_eq!(parts.chosen(), [LEG, IRON]);
    let both: Vec<PieceKey> = piece(1, 0).into_iter().chain(piece(2, 1)).collect();
    assert_eq!(parts.pieces(), both);
    let said = parts.said().unwrap();
    assert_eq!(said.name, "2 chosen");
    assert_eq!(said.what, "1 part, 1 material");
    assert_eq!((said.place, said.holder), (None, None));
    // Beside the model, by mistake.
    parts.click(None, How::Also);
    assert_eq!(parts.chosen(), [LEG, IRON]);
    parts.click(piece(1, 0), How::Also);
    assert_eq!(parts.chosen(), [IRON]);

    // In the list, from the last one that was chosen alone or with Ctrl.
    parts.choose(LEG, How::Alone);
    parts.choose(IRON, How::UpTo);
    assert_eq!(parts.chosen(), [LEG, OTHER_LEG, WOOD, IRON]);
    // Those of the leg are counted once.
    assert_eq!(parts.pieces().len(), 4);
    parts.choose(FRAME, How::UpTo);
    assert_eq!(parts.chosen(), [LEG, FRAME]);
    assert_eq!(parts.on(), Some(FRAME));
}

#[test]
fn what_is_chosen_is_said() {
    let mut parts = shown_parts(&STOOL);
    assert_eq!(parts.said(), None);
    let mut said = |part| {
        parts.choose(part, How::Alone);
        parts.said().unwrap()
    };
    let expected = |name: &str, place: Option<&str>, what: &str, holder: Option<&str>| Said {
        name: name.into(),
        key: None,
        of: None,
        place: place.map(SharedString::from),
        what: what.into(),
        holder: holder.map(SharedString::from),
        everywhere: None,
        same: None,
        occurrence: None,
        around: None,
        placed: None,
    };
    let leg = Said {
        everywhere: Some(2),
        ..expected("leg", Some("frame"), "Wood", Some("frame"))
    };
    assert_eq!(said(LEG), leg);
    let place = Some("frame / leg#2");
    let iron = expected("Iron", place, "Iron · 1 object", Some("leg#2"));
    assert_eq!(said(IRON), iron);
    let frame = expected("frame", None, "4 parts", Some("Whole model"));
    assert_eq!(said(FRAME), frame);
    let whole = Said {
        of: Some("stool".into()),
        ..expected("Whole model", None, "5 parts", None)
    };
    assert_eq!(said(WHOLE), whole);
}

/// `ka inspect` and the limits count the objects, whatever they wear.
#[test]
fn a_part_with_three_materials_is_one_part() {
    let mut parts = shown_parts(&[
        ("chair", &[]),
        ("chair/seat", &["Wood", "Iron", "Red"]),
        ("chair/back", &["Wood", "Iron"]),
        ("chair/back/knob", &["Iron", "Red"]),
    ]);
    // One line for each material, which is chosen as before.
    let lines = [
        "stool", "seat", "Wood", "Iron", "Red", "back", "Wood", "Iron", "knob", "Iron", "Red",
    ];
    assert_eq!(names(&parts), lines);
    assert_eq!((parts.tree.count(), parts.tree.objects()), (7, 4));
    let mut said = |part| {
        parts.choose(part, How::Alone);
        parts.said().unwrap().what
    };
    assert_eq!(said(0), "4 parts");
    assert_eq!(said(1), "1 part, 3 materials");
    assert_eq!(said(5), "2 parts");
}

#[test]
fn what_is_chosen_tells_parts_from_materials() {
    let mut parts = shown_parts(&STOOL);
    let mut said = |chosen: &[usize]| {
        parts.clear();
        for part in chosen {
            parts.choose(*part, How::Also);
        }
        parts.said().unwrap().what
    };
    assert_eq!(said(&[WOOD, IRON]), "2 materials");
    assert_eq!(said(&[LEG, CUSHION]), "2 parts");
    assert_eq!(said(&[LEG, CUSHION, IRON]), "2 parts, 1 material");
    // What a chosen object holds is in it already.
    assert_eq!(said(&[OTHER_LEG, IRON, FOOT]), "2 parts");
    assert_eq!(said(&[FRAME, LEG]), "4 parts");
}

#[test]
fn a_model_of_two_hundred_parts_is_searched() {
    let mut paths = Vec::new();
    for shelf in 1..=20 {
        paths.push(format!("shelf {shelf}"));
        paths.extend((1..=10).map(|book| format!("shelf {shelf}/book {book}")));
    }
    let objects: Vec<(&str, &[&str])> = paths
        .iter()
        .map(|path| {
            let worn: &[&str] = match path.contains('/') {
                true => &["Paper"],
                false => &[],
            };
            (path.as_str(), worn)
        })
        .collect();
    let mut parts = shown_parts(&objects);
    assert_eq!((parts.tree.count(), parts.tree.objects()), (200, 220));
    assert!(parts.is_many());
    // It comes folded.
    assert_eq!(parts.rows().len(), 21);

    parts.search("Book 7 shelf 12");
    assert_eq!(parts.found(), Some(1));
    assert_eq!(names(&parts), ["book 7"]);
    parts.search("shelf 12");
    assert_eq!(parts.found(), Some(11));
    parts.search("no such thing");
    assert_eq!(names(&parts), [""; 0]);

    // The row of what is chosen in the view is in the list: its shelf is unfolded, alone.
    parts.click(piece(1, 0), How::Alone);
    assert_eq!((parts.words(), parts.found()), ("", None));
    assert_eq!(parts.rows().len(), 31);
    let on = parts.on().unwrap();
    assert!(parts.rows().contains(&on));
    let shelf = parts.holder().unwrap();
    assert_eq!(parts.unfolded(shelf), Some(true));
    parts.fold(shelf, false);
    assert_eq!(parts.rows().len(), 21);

    let few = shown_parts(&STOOL);
    assert!(!few.is_many());
    assert_eq!(few.rows().len(), 8);
}

#[test]
fn the_choice_holds_when_the_model_is_read_again() {
    let mut parts = shown_parts(&STOOL);
    parts.choose(IRON, How::Alone);
    parts.choose(LEG, How::Also);
    parts.choose(CUSHION, How::Also);
    parts.fold(OTHER_LEG, false);
    // One more at the start, and one less.
    let mut objects = STOOL[..4].to_vec();
    objects.insert(0, ("back", &["Wood"]));
    parts.show(tree(&objects), true);
    assert_eq!(parts.chosen(), [IRON + 1, LEG + 1]);
    assert_eq!(parts.unfolded(OTHER_LEG + 1), Some(false));

    // An object that was one part with its material now has two.
    parts.choose(LEG + 1, How::Alone);
    objects[2].1 = &["Iron", "Rubber"];
    parts.show(tree(&objects), true);
    assert_eq!(parts.chosen(), [0_usize; 0]);

    parts.choose(FRAME, How::Alone);
    parts.show(tree(&STOOL), false);
    assert_eq!(parts.on(), None);
}

#[test]
fn parts_of_the_same_name_or_without_one_are_told_apart() {
    let mut facts = facts(&[("#1", &["#1"]), ("#2", &["Wood", "Wood#2"])]);
    facts.parts[1].is_partly_bare = true;
    let mut parts = Parts::default();
    parts.show(Arc::new(Tree::of(&"stool".into(), &facts)), false);
    let expected = ["stool", "#1", "#2", "Wood", "Wood#2", "No material"];
    assert_eq!(names(&parts), expected);
    let bare = PieceKey {
        part: 1,
        material: None,
    };
    parts.click(Some(bare), How::Alone);
    assert_eq!(parts.said().unwrap().what, "No material · 1 object");
}

#[test]
fn a_model_with_one_root_has_no_second_row_of_its_name() {
    // The object that all the others are in, which has the name of the file.
    let mut parts = shown_parts(&[
        ("stool", &[]),
        ("stool/frame", &[]),
        ("stool/frame/leg", &["Wood"]),
        ("stool/seat", &["Red"]),
    ]);
    assert_eq!(names(&parts), ["stool", "frame", "leg", "seat"]);
    let levels: Vec<usize> = parts.tree.parts.iter().map(|part| part.level).collect();
    assert_eq!(levels, [1, 1, 2, 1]);
    parts.choose(0, How::Alone);
    let said = parts.said().unwrap();
    assert_eq!(
        (said.name.as_ref(), said.of.as_deref()),
        ("Whole model", Some("stool"))
    );
    // What is in it is in no object that is not listed.
    parts.choose(2, How::Alone);
    let said = parts.said().unwrap();
    assert_eq!(said.place.as_deref(), Some("frame"));
    parts.choose(3, How::Alone);
    assert_eq!(parts.said().unwrap().place, None);

    // What it holds itself is under the whole model: its materials, beside its objects.
    let parts = shown_parts(&[("stool", &["Wood", "Iron"]), ("stool/seat", &["Red"])]);
    assert_eq!(names(&parts), ["stool", "Wood", "Iron", "seat"]);
    assert!(parts.tree.parts.iter().all(|part| part.level == 1));

    // All there is: the material stays to be chosen, and a click in the view finds it.
    let mut parts = shown_parts(&[("stool", &["Wood"])]);
    assert_eq!(names(&parts), ["stool", "Wood"]);
    parts.click(piece(0, 0), How::Alone);
    assert_eq!(parts.chosen(), [1]);

    // The search takes a material of it by its name, as that of any object.
    let mut parts = shown_parts(&[("stool", &["Wood", "Iron"]), ("stool/seat", &["Red"])]);
    parts.search("iron");
    assert_eq!(names(&parts), ["Iron"]);
}

#[test]
fn a_model_with_several_roots_shows_them_all() {
    let parts = shown_parts(&[("stool", &[]), ("stool/leg", &["Wood"]), ("seat", &["Red"])]);
    assert_eq!(names(&parts), ["stool", "stool", "leg", "seat"]);
}

#[test]
fn a_label_is_read_with_its_key() {
    let mut facts = facts(&STOOL);
    let long = "a".repeat(300);
    // One cannot write what turns the text around it.
    facts.parts[2].label = Some("Leg / to mend\u{202e}".to_owned());
    facts.parts[4].label = Some(long.clone());
    let mut parts = Parts::default();
    parts.show(Arc::new(Tree::of(&"stool".into(), &facts)), false);
    let read = |row: usize| parts.tree.get(row).unwrap().read();
    assert_eq!(read(LEG), "leg");
    assert_eq!(read(OTHER_LEG), "Leg / to mend\\u{202e} · leg#2");
    assert_eq!(read(CUSHION), format!("{long} · cushion").as_str());
    // A material has the name of the object it is of.
    let title = |row: usize| parts.tree.title(row).unwrap();
    assert_eq!(title(IRON), "Leg / to mend\\u{202e} · leg#2 / Iron");
    // Among other words, it does not hide them.
    let short = format!("{}… · cushion", &long[..40]);
    assert_eq!(title(CUSHION), short.as_str());

    parts.choose(OTHER_LEG, How::Alone);
    let said = parts.said().unwrap();
    assert_eq!(said.name, "Leg / to mend\\u{202e}");
    assert_eq!(said.key.as_deref(), Some("leg#2"));
    assert_eq!(said.place.as_deref(), Some("frame / leg#2"));
    parts.choose(CUSHION, How::Alone);
    assert_eq!(parts.said().unwrap().place.as_deref(), Some("cushion"));
    // What it holds is said by the names alone, which are its path.
    parts.choose(IRON, How::Alone);
    let said = parts.said().unwrap();
    assert_eq!((said.name.as_ref(), said.key), ("Iron", None));
    assert_eq!(said.place.as_deref(), Some("frame / leg#2"));

    // Each is found once, by one or the other.
    parts.search("mend leg");
    assert_eq!(parts.rows(), [OTHER_LEG]);
    parts.search("leg");
    let mut found = parts.rows();
    found.sort_unstable();
    assert_eq!(found, [LEG, OTHER_LEG, WOOD, IRON, FOOT]);
}

#[test]
fn the_label_of_the_single_root_has_no_row() {
    let mut facts = facts(&[("stool", &[]), ("stool/seat", &["Red"])]);
    assert!(!Tree::of(&"stool".into(), &facts).has_labels());
    facts.parts[0].label = Some("The one by the door".to_owned());
    let mut parts = Parts::default();
    parts.show(Arc::new(Tree::of(&"stool".into(), &facts)), false);
    parts.choose(0, How::Alone);
    let said = parts.said().unwrap();
    assert_eq!(
        (said.name.as_ref(), said.of.as_deref(), said.place),
        ("Whole model", Some("stool"), None)
    );
    // An export loses it all the same.
    assert!(parts.tree.has_labels());
}

/// What a model was given over a script that says 1 and false, and that reads it.
fn made_with(given: &[(String, Given)]) -> Arc<MadeWith> {
    let settings = given.iter().map(|(name, value)| {
        let (kind, written) = match value {
            Given::Number(_) => {
                let kind = SettingKind::Length { min: 0.0, max: 9.0 };
                (kind, Given::Number(1.0))
            }
            _ => (SettingKind::Switch, Given::Switch(false)),
        };
        Setting {
            name: name.clone(),
            kind,
            written,
            group: None,
            note: None,
            colours: Default::default(),
        }
    });
    let values = given.iter().map(|(_, value)| MadeValue {
        value: value.clone(),
        is_read: true,
        from: ValueFrom::Given,
        over: None,
    });
    Arc::new(MadeWith {
        settings: settings.collect(),
        values: values.collect(),
    })
}

/// A row of so many lamps, which the street makes itself, and a stool of another script that has one too.
fn street(lamps: usize) -> Arc<Tree> {
    street_and(lamps, &[])
}

/// The same, with more objects after the stool, each with the place of its source when it is an occurrence.
fn street_and(lamps: usize, more: &[(&str, &[&str], Option<usize>)]) -> Arc<Tree> {
    const NONE: &[&str] = &[];
    const IRON: &[&str] = &["Iron"];
    const WOOD: &[&str] = &["Wood"];
    let lamps = (1..=lamps).flat_map(|at| {
        let lamp = format!("street/row/lamp_{at}");
        let head = format!("{lamp}/head");
        [(lamp, NONE, Some(1)), (head, IRON, None)]
    });
    let before = [("street", Some(0)), ("street/row", None)];
    let before = before.map(|(path, source)| (path.to_owned(), NONE, source));
    let after = [
        ("street/stool", NONE, Some(2)),
        ("street/stool/seat", WOOD, None),
        ("street/stool/lamp", IRON, Some(1)),
    ];
    let after = after.map(|(path, worn, source)| (path.to_owned(), worn, source));
    let more = more
        .iter()
        .map(|(path, worn, source)| ((*path).to_owned(), *worn, *source));
    let all: Vec<_> = before
        .into_iter()
        .chain(lamps)
        .chain(after)
        .chain(more)
        .collect();
    let objects = all.iter().map(|(path, worn, _)| (path.as_str(), *worn));
    let mut facts = facts(&objects.collect::<Vec<_>>());
    for (part, (_, _, source)) in facts.parts.iter_mut().zip(&all) {
        part.source = *source;
    }
    let count = |source: usize| all.iter().filter(|it| it.2 == Some(source)).count();
    let source =
        |at: usize, script: &str, line: Option<u32>, settings: Vec<(String, Given)>| SourceFacts {
            key: format!("source-{at}"),
            label: String::new(),
            script: script.to_owned(),
            line,
            variant: None,
            file: None,
            made_with: made_with(&settings),
            settings,
            by: (at > 0).then_some(0),
            occurrences: count(at),
            part: None,
            detail: Detail::Fine,
        };
    let given = vec![
        ("high".to_owned(), Given::Number(4.0)),
        ("lit".to_owned(), Given::Switch(true)),
    ];
    facts.sources = Some(vec![
        source(0, "street.kasset", None, Vec::new()),
        source(1, "street.kasset", Some(5), given),
        source(2, "seats/stool.kasset", None, Vec::new()),
        // The stool gave it back as it is.
        SourceFacts {
            by: Some(2),
            ..source(3, "seats/seat.kasset", None, Vec::new())
        },
    ]);
    Arc::new(Tree::of(&"street".into(), &facts))
}

#[test]
fn a_triangle_is_of_the_nearest_source() {
    let tree = street(2);
    let sources = tree.sources().iter();
    let said = sources.map(|it| (it.name.as_ref(), it.times, it.once, it.in_all));
    // The one that the stool has shows half as much: the first one is said.
    let expected = [
        ("street.kasset", 1, 24, 24),
        ("street.kasset:5", 3, 24, 60),
        ("seats/stool.kasset", 1, 24, 24),
        ("seats/seat.kasset", 0, 0, 0),
    ];
    assert_eq!(said.collect::<Vec<_>>(), expected);
    let [_, lamp, stool, seat] = tree.sources() else {
        panic!("four sources");
    };
    assert_eq!(lamp.settings.as_deref(), Some("high = 4, lit = true"));
    assert_eq!(
        (stool.short.as_ref(), &stool.settings),
        ("stool.kasset", &None)
    );
    assert_eq!(seat.given_by.as_deref(), Some("seats/stool.kasset"));
    assert_eq!((&lamp.given_by, &stool.given_by), (&None, &None));
}

#[test]
fn only_what_holds_an_occurrence_comes_unfolded() {
    let mut parts = Parts::default();
    parts.show(street(2), false);
    // The row and the stool hold lamps, whose heads are not listed.
    assert_eq!(parts.rows(), [0, 1, 2, 4, 6, 7, 8]);
    let signed = parts.rows().into_iter();
    let signed: Vec<usize> = signed
        .filter(|row| parts.tree.source_of(*row).is_some())
        .collect();
    assert_eq!(signed, [2, 4, 6, 8]);

    // What a hand unfolds stays so. A lamp that comes is folded, as the others were.
    parts.fold(2, true);
    parts.show(street(3), true);
    assert_eq!(parts.rows(), [0, 1, 2, 3, 4, 6, 8, 9, 10]);
}

#[test]
fn the_occurrences_of_a_source_are_chosen_from_one() {
    let mut parts = Parts::default();
    parts.show(street(2), false);
    // Their holder is unfolded for them.
    parts.fold(6, false);
    parts.choose(4, How::Alone);
    let said = parts.said().unwrap().occurrence.unwrap();
    assert_eq!((said.count, said.is_line), (3, true));
    parts.choose_source();
    assert_eq!(parts.chosen(), [2, 8, 4]);
    assert_eq!(parts.unfolded(6), Some(true));
    // Several are chosen: they are said together.
    assert_eq!(parts.said().unwrap().occurrence, None);
    parts.choose_source();
    assert_eq!(parts.chosen(), [2, 8, 4]);

    // Neither the whole model nor what is in an occurrence is one.
    for row in [0, 3] {
        parts.choose(row, How::Alone);
        assert_eq!(parts.said().unwrap().occurrence, None);
    }
}

/// What the line under the name of a part says of the occurrence around it.
fn around(parts: &Parts) -> Option<(String, String)> {
    let around = parts.said()?.around?;
    Some((around.name.to_string(), around.source.to_string()))
}

fn said_around(name: &str, source: &str) -> Option<(String, String)> {
    Some((name.to_owned(), source.to_owned()))
}

#[test]
fn a_part_says_the_occurrence_it_is_in() {
    let mut parts = Parts::default();
    parts.show(street(2), false);
    // The head of the first lamp, which stays in the script of the street.
    parts.choose(3, How::Alone);
    assert_eq!(around(&parts), said_around("lamp_1", "street.kasset:5"));
    // The source of the stool is said without its folders.
    parts.choose(7, How::Alone);
    assert_eq!(around(&parts), said_around("stool", "stool.kasset"));

    // Several are said to be in it when all of them are, the occurrence itself not.
    parts.choose(8, How::Also);
    assert_eq!(around(&parts), said_around("stool", "stool.kasset"));
    parts.choose(6, How::Also);
    assert_eq!(around(&parts), None);
    parts.choose(3, How::Alone);
    parts.choose(5, How::Also);
    assert_eq!(around(&parts), None);
}

#[test]
fn the_line_chooses_the_occurrence() {
    let mut parts = Parts::default();
    parts.show(street(2), false);
    parts.choose(3, How::Alone);
    parts.choose_around();
    assert_eq!(parts.chosen(), [2]);
    // It says its source, as when it is chosen in the list.
    let said = parts.said().unwrap().occurrence.unwrap();
    assert_eq!((said.count, said.is_line), (3, true));

    // Its row comes in sight.
    parts.choose(3, How::Alone);
    parts.fold(1, false);
    parts.choose_around();
    assert_eq!(parts.chosen(), [2]);
    assert!(parts.rows().contains(&2));
}

#[test]
fn the_nearest_occurrence_is_said() {
    const IRON: &[&str] = &["Iron"];
    let mut parts = Parts::default();
    // The lamp of the stool has a bulb, after the row of its own material.
    parts.show(
        street_and(2, &[("street/stool/lamp/bulb", IRON, None)]),
        false,
    );
    parts.choose(10, How::Alone);
    assert_eq!(around(&parts), said_around("lamp", "street.kasset:5"));
    // The one around that one is said once it is chosen.
    parts.choose_around();
    assert_eq!(parts.chosen(), [8]);
    assert_eq!(around(&parts), said_around("stool", "stool.kasset"));
    parts.choose_around();
    assert_eq!(parts.chosen(), [6]);
    assert_eq!(around(&parts), None);
}

#[test]
fn a_part_of_the_script_itself_says_none() {
    let mut parts = Parts::default();
    parts.show(street(2), false);
    // The whole model, the row that the street makes, and a lamp right in it.
    for row in [0, 1, 2] {
        parts.choose(row, How::Alone);
        assert_eq!(around(&parts), None);
        parts.choose_around();
        assert_eq!(parts.chosen(), [row]);
    }
    // Nor are several when one of them is in none.
    parts.choose(3, How::Alone);
    parts.choose(1, How::Also);
    assert_eq!(around(&parts), None);
}

#[test]
fn what_is_tried_on_pieces_is_counted_by_their_names() {
    let tried = |names: &[&str]| {
        let mut changes = Changes::default();
        for name in names {
            let mut choices = Choices::default();
            choices.put("high", Some(Given::Number(4.0)), &[]);
            choices.put("lit", Some(Given::Switch(false)), &[]);
            changes.put_placed(&format!("yard/{name}"), choices.into());
        }
        let mut unkept = Unkept::default();
        Tree::default().say_tried(changes.placed(), &mut unkept);
        (changes, unkept)
    };
    let (one, unkept) = tried(&["lamp_2"]);
    assert_eq!(unkept.counted().as_deref(), Some("2 settings of lamp_2"));
    let listed: Vec<String> = unkept.listed().iter().map(ToString::to_string).collect();
    assert_eq!(listed, ["lamp_2: High, Lit"]);
    let said = "lamp_2 is still tried: only yard.kasset or its places can keep it.";
    assert_eq!(
        still_tried(&one, Some("yard.kasset")).as_deref(),
        Some(said)
    );
    let (two, unkept) = tried(&["gate", "lamp_2"]);
    let said = "2 settings of gate, 2 settings of lamp_2";
    assert_eq!(unkept.counted().as_deref(), Some(said));
    let said = "gate, lamp_2 are still tried: only the script that places them or its places can keep them.";
    assert_eq!(still_tried(&two, None).as_deref(), Some(said));
    // The variant is one of what is tried.
    let mut changes = one.clone();
    let mut worn = changes.placed()["yard/lamp_2"].clone();
    worn.variant = TriedVariant::Named("worn-2k4p".to_owned());
    changes.put_placed("yard/lamp_2", worn);
    changes.put_placed("yard/gate", TriedVariant::Without.into());
    let mut unkept = Unkept::default();
    Tree::default().say_tried(changes.placed(), &mut unkept);
    let said = "the variant of gate, 2 settings and the variant of lamp_2";
    assert_eq!(unkept.counted().as_deref(), Some(said));
    let listed: Vec<String> = unkept.listed().iter().map(ToString::to_string).collect();
    assert_eq!(listed, ["gate: Variant", "lamp_2: Variant, High, Lit"]);
    // Many are not named one by one.
    let (many, unkept) = tried(&["a", "b", "c", "d"]);
    assert_eq!(unkept.counted().as_deref(), Some("8 settings of 4 pieces"));
    assert_eq!(pieces_said(&many), Some(("4 pieces".to_owned(), true)));
    assert_eq!(pieces_said(&Changes::default()), None);
}

#[test]
fn a_tree_says_what_it_holds() {
    let long = "a very long name for a stool in the yard";
    let of = |name: &str| Tree::of(&"yard".into(), &facts(&[(name, &["Wood"]), ("lamp", &[])]));
    assert!(of(long).bytes() >= of("a").bytes() + long.len() - 1);
    // What is found of it once counts with it.
    assert!(of(long).with_all_found().bytes() > of(long).bytes() + long.len());
}

/// What the list and the panel are given is what the parts say, and was found once.
#[track_caller]
fn assert_kept(kept: &KeptParts, what: &str) {
    let rows = kept.rows().clone();
    let said = kept.said();
    let looked = kept.looked().clone();
    let made = kept.made();
    assert!(Rc::ptr_eq(&rows, kept.rows()), "after {what}");
    assert_eq!(kept.said(), said, "after {what}");
    assert!(Rc::ptr_eq(&looked, kept.looked()), "after {what}");
    assert_eq!(kept.made(), made, "after {what}");

    let all: Vec<usize> = rows.all.iter().map(|row| row.part).collect();
    assert_eq!(all, Parts::rows(kept), "after {what}");
    for row in &rows.all {
        assert_eq!(row.unfolded, kept.unfolded(row.part), "after {what}");
        assert_eq!(row.level, kept.tree().get(row.part).unwrap().level);
    }
    let chosen: HashSet<usize> = kept.chosen().iter().copied().collect();
    assert_eq!(rows.chosen, chosen, "after {what}");
    let on = rows.on.map(|at| rows.all[at].part);
    let listed = kept.on().filter(|on| all.contains(on));
    assert_eq!(on, listed, "after {what}");
    assert_eq!(rows.is_found, kept.found().is_some(), "after {what}");
    assert_eq!(said, Parts::said(kept), "after {what}");
    assert_eq!(looked.pieces, Parts::looked(kept), "after {what}");
    assert_eq!(looked.targets, kept.look_targets(), "after {what}");
}

#[test]
fn what_is_kept_of_the_parts_follows_each_change() {
    type Change = (&'static str, fn(&mut KeptParts));
    let changes: [Change; 17] = [
        ("a model", |parts| parts.show(street(2), false)),
        ("a choice", |parts| parts.choose(4, How::Alone)),
        ("a fold", |parts| parts.fold(1, false)),
        ("an unfolding", |parts| parts.fold(1, true)),
        ("one more", |parts| parts.choose(2, How::Also)),
        ("a click", |parts| {
            let piece = parts.tree().pieces(8).next();
            parts.click(piece, How::Alone);
        }),
        ("a wider choice", |parts| parts.widen()),
        ("a search", |parts| parts.search("lamp")),
        ("another search", |parts| parts.search("stool")),
        ("no search", |parts| parts.search("")),
        ("the objects that are the same", |parts| {
            parts.knows_same(Arc::new(Same::default()));
        }),
        ("the source", |parts| {
            parts.choose(4, How::Alone);
            parts.choose_source();
        }),
        ("the model read again", |parts| parts.show(street(3), true)),
        ("several", |parts| parts.choose_all(&[1, 3])),
        ("one material", |parts| {
            let key = parts.worn().pop().map(|material| material.key);
            parts.narrow(key);
        }),
        ("nothing chosen", |parts| parts.clear()),
        ("another model", |parts| parts.show(tree(&STOOL), false)),
    ];
    let mut kept = KeptParts::default();
    for (what, change) in changes {
        let before = kept.made();
        change(&mut kept);
        assert_kept(&kept, what);
        assert_eq!(kept.made(), before.map(|made| made + 1), "after {what}");
    }
}
