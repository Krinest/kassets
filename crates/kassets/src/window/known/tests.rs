use std::path::Path;

use kassets_core::glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::{Folder, Model, Reading};

use super::*;

/// A stool whose top and foot have the colour of one texture, and the opacity of the second one for the
/// foot. None of the two is there.
fn stool(findings: Vec<Finding>) -> (Facts, Tree) {
    let map = |texture| Map {
        texture,
        channel: Channel::Rgb,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    };
    let material = |name: &str| Material {
        name: name.into(),
        base_color_map: Some(map(0)),
        ..Material::default()
    };
    let glass = Material {
        opacity_map: Some(map(1)),
        ..material("Glass")
    };
    let mesh = |material| Mesh {
        surfaces: vec![Surface {
            material: Some(material),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uv_sets: vec![vec![Vec2::ZERO; 3]],
            triangles: vec![[0, 1, 2]],
            ..Surface::default()
        }],
        ..Mesh::default()
    };
    let part = |name: &str, parent, mesh| Part {
        name: name.into(),
        rank: 1,
        parent,
        local: Mat4::IDENTITY,
        world: Mat4::IDENTITY,
        mesh,
        volume: None,
    };
    let texture = |file: &str| Texture {
        name: String::new(),
        source: TextureSource::Missing(file.into()),
        found: None,
    };
    let model = Model {
        parts: vec![
            part("stool", None, None),
            part("top", Some(0), Some(0)),
            part("foot", Some(0), Some(1)),
        ],
        meshes: vec![mesh(0), mesh(1)],
        materials: vec![material("Oak"), glass],
        textures: vec![texture("oak.png"), texture("glass.png")],
        ..Model::default()
    };
    let reading = Reading {
        model,
        findings: Vec::new(),
    };
    let folder = Folder::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let facts = Facts::of(Path::new("stool.glb"), &reading, &folder).unwrap();
    let tree = Tree::of(&"stool".into(), &facts);
    (Facts { findings, ..facts }, tree)
}

fn turned(part: &str) -> Finding {
    let what = format!("the part \"stool/{part}\" is inside out");
    Finding::new(FindingKind::InsideOut, "", what).about(Some(format!("stool/{part}")), None)
}

fn missing(texture: usize, file: &str) -> Finding {
    let what = format!("the texture \"{file}\" is left out: it is not there");
    Finding {
        texture: Some(texture),
        ..Finding::new(FindingKind::NotFound, "images[0]", what)
    }
}

/// What the lines say, those under another one after a dash.
fn said(known: &Known, mended: &HashSet<Spot>, open: &HashSet<SharedString>) -> Vec<String> {
    let lines = known.lines(mended, open).into_iter();
    let said = lines.map(|line| {
        let Words { title, more, .. } = known.words(line);
        match line {
            Line::Each(_) => format!("- {title} | {more}"),
            Line::One(_) | Line::Several(..) => format!("{title} | {more}"),
        }
    });
    said.collect()
}

#[test]
fn a_limit_is_said_with_whose_it_is() {
    let over = |has: usize| Finding {
        limit: Some(Box::new(Over {
            name: "parts",
            category: Some("Seats".into()),
            line: 2,
            value: 2.into(),
            has: has.into(),
            nearest: None,
        })),
        ..Finding::new(
            FindingKind::OverLimit,
            "kassets.toml:2",
            format!("{has} parts, 2 at most for Seats"),
        )
    };
    let none = HashSet::new();
    let known = |has| {
        let (facts, tree) = stool(vec![turned("top")]);
        Known::of(&facts, &[over(has)], &tree)
    };
    let (three, four) = (known(3), known(4));
    // An error comes first, and its line is the same one while the number changes.
    let first = three.lines(&none, &HashSet::new())[0];
    assert_eq!(three.key(first), four.key(first));
    let words = three.words(first);
    assert_eq!(words.title, "3 parts, 2 at most for Seats");
    assert_eq!((&*words.more, words.is_error), ("Limit of Seats.", true));
    let limit = words.limit.unwrap();
    assert_eq!(limit.kind, Kind::Parts);
    assert_eq!(limit.category.as_deref(), Some("Seats"));
}

#[test]
fn the_same_thing_on_several_parts_is_one_line_that_opens() {
    let flat = Finding::new(FindingKind::NoNormals, "meshes[1]", "there are no normals")
        .about(Some("stool/foot".into()), None);
    let (facts, tree) = stool(vec![turned("top"), flat, turned("foot")]);
    let known = Known::of(&facts, &[], &tree);
    let (none, closed) = (HashSet::new(), HashSet::new());
    assert_eq!(known.count(&none), 3);
    let lines = [
        "2 parts are inside out | In whole or in part.",
        "There are no normals | foot",
    ];
    assert_eq!(said(&known, &none, &closed), lines);

    let first = known.lines(&none, &closed)[0];
    assert_eq!(known.rows(first, &none), [1, 2]);
    let open = HashSet::from([known.key(first).clone()]);
    let opened = [
        lines[0],
        "- top | The part \"stool/top\" is inside out",
        "- foot | The part \"stool/foot\" is inside out",
        lines[1],
    ];
    assert_eq!(said(&known, &none, &open), opened);
    let signs = known.signs(&none);
    assert_eq!(signs, HashMap::from([(1, false), (2, false)]));

    // One that is alone says its own sentence, under the same key.
    let (facts, tree) = stool(vec![turned("foot")]);
    let alone = Known::of(&facts, &[], &tree);
    let line = alone.lines(&none, &closed)[0];
    assert_eq!(alone.key(line), known.key(first));
    let words = alone.words(line);
    assert_eq!(words.whole, "The part \"stool/foot\" is inside out.");
    assert_eq!(alone.rows(line, &none), [2]);
}

#[test]
fn what_a_texture_replaces_is_put_right_by_one() {
    let (facts, tree) = stool(vec![missing(0, "oak.png"), missing(1, "glass.png")]);
    let known = Known::of(&facts, &[], &tree);
    let (none, closed) = (HashSet::new(), HashSet::new());
    let lines = ["2 textures are not found | Put them back, or choose others."];
    assert_eq!(said(&known, &none, &closed), lines);
    // Each of its parts has to have one.
    let top = tree.get(1).unwrap().piece.unwrap();
    assert!(known.mended(|piece| piece == top).is_empty());
    // An opacity is never replaced.
    let mended = known.mended(|_| true);
    assert_eq!(known.count(&mended), 1);
    let left = ["The texture \"glass.png\" is left out | It is not there."];
    assert_eq!(said(&known, &mended, &closed), left);
    let line = known.lines(&mended, &closed)[0];
    assert_eq!(known.rows(line, &mended), [2]);
    assert!(!known.words(line).wants_texture);
}
