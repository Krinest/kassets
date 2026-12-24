//! A model with its changes beside the GLB it is exported to, read again: they are seen the same.

use std::fs;

use glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::changes::{Changes, Places, Said, Settings, Share, Target, Tint};
use kassets_core::export::as_seen;
use kassets_core::model::{Channel, Map, Material, Surface, Transparency};
use kassets_core::{Folder, Limits, Model, Role, glb, read_model};
use kassets_render::{Picture, Request};

use crate::compare::{self, Difference};
use crate::model::{chair_and_model, draw, grey, three_quarters};
use crate::shapes::{block, map, model, prepare, quad, texture};
use crate::worn::{Closet, Pixel, bumps, corners, packed, pattern, texture_of, wood};

/// The model that is read from the file, with what was said to be lost.
fn exported(closet: &Closet, made: &Model, changes: &Changes) -> (Model, Vec<String>) {
    let looks = Places::of(made).looks(changes);
    assert_eq!(looks.waiting(), []);
    let seen = as_seen(made, &looks, &closet.folder, &Limits::default()).unwrap();
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let path = folder.root().join("exported.glb");
    let written = glb::write(&seen.model, &path, &glb::Options::default()).unwrap();
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, []);
    fs::remove_file(path).unwrap();
    (reading.model, [seen.lost, written.lost].concat())
}

/// The first on the left, the second on the right.
fn beside(a: &Picture, b: &Picture) -> Picture {
    let long = a.width as usize * 4;
    let rows = a.rgba.chunks(long).zip(b.rgba.chunks(long));
    Picture {
        width: a.width + b.width,
        height: a.height,
        rgba: rows.flat_map(|(a, b)| [a, b].concat()).collect(),
    }
}

fn tint(color: [u8; 3]) -> Option<Said<Tint>> {
    Some(Said::To(Tint(color)))
}

fn share(value: f32) -> Option<Said<Share>> {
    Share::new(value).map(Said::To)
}

#[test]
fn an_exported_chair_looks_like_the_chair_with_its_changes() {
    let closet = Closet::new([
        ("wood.png", wood as Pixel),
        ("bumps.png", bumps),
        ("packed.png", packed),
    ]);
    let (prepared, chair) = chair_and_model();
    let mut changes = Changes::default();
    // Over the picture that the material has.
    let plastic = Settings {
        tint: tint([170, 60, 40]),
        ..Settings::default()
    };
    changes.put(Target::Material("plastic".to_owned()), plastic);
    let mut wooden = texture_of([(Role::Colour, "wood.png"), (Role::Packed, "packed.png")]);
    wooden.pattern = pattern(0.1);
    wooden.metallic = share(0.0);
    changes.put(Target::Material("painted_metal".to_owned()), wooden);
    let request = three_quarters(prepared.bounds, 192, 256);
    let both = |changes: &Changes| {
        let (wanted, dressed) = closet.draw((&chair, &prepared), changes, &request);
        assert_eq!(dressed.wrong, []);
        let (again, lost) = exported(&closet, &chair, changes);
        assert_eq!(lost, [] as [String; 0]);
        let found = draw(&prepare(&again), &request);
        let far = Difference::between(&wanted, &found).unwrap();
        println!("the exported chair: {far}");
        (beside(&wanted, &found), far)
    };
    // Over the picture of a texture that is worn.
    let seat = Target::Object("chair/frame/seat".to_owned());
    let mut padded = texture_of([(Role::Colour, "wood.png")]);
    padded.pattern = pattern(0.05);
    padded.tint = tint([46, 94, 140]);
    padded.roughness = share(0.4);
    changes.put(seat.clone(), padded.clone());
    let (_, smooth) = both(&changes);
    // The same, with bumps. On a cushion that is round, those of a file are turned by the tangents
    // of its corners, as in every tool, and those that are worn here by each triangle.
    let bumped = texture_of([(Role::Colour, "wood.png"), (Role::Normal, "bumps.png")]);
    padded.texture = bumped.texture;
    changes.put(seat, padded);
    let (pictures, bumped) = both(&changes);
    // On the left what the window shows, on the right the file.
    compare::assert_looks_like_the_kept("exported", &pictures);
    assert!(smooth.is_tolerated(), "{smooth}");
    assert!(bumped.largest <= 8, "{bumped}");
}

/// What lays a texture otherwise, or holds it otherwise: each beside what is exported of it.
#[test]
fn small_exports_look_like_their_changes() {
    let files: [(&str, Pixel); 3] = [
        ("corners.png", corners),
        ("bumps.png", bumps),
        ("packed.png", packed),
    ];
    let closet = Closet::new(files);
    let shape = || block(Vec3::new(-0.2, 0.0, -0.3), Vec3::new(0.4, 0.5, 0.3));
    // The coordinates of its sides are not stretched: see `docs/scripts.md`, on bumps.
    let even = || block(Vec3::new(-0.2, 0.0, -0.2), Vec3::new(0.2, 0.4, 0.2));
    let bare = || Surface {
        uv_sets: Vec::new(),
        ..shape()
    };
    let pictured = |own: Map| Material {
        base_color: Vec3::new(0.9, 0.6, 0.8),
        base_color_map: Some(own),
        ..Material::default()
    };
    let turned = Map {
        uv_transform: Affine2::from_scale_angle_translation(
            Vec2::splat(1.5),
            0.3,
            Vec2::new(0.2, 0.1),
        ),
        ..map(0, Channel::Rgb)
    };
    let leaf = Material {
        opacity_map: Some(map(0, Channel::Alpha)),
        transparency: Transparency::Cutout(0.5),
        double_sided: true,
        ..pictured(map(0, Channel::Rgb))
    };
    let holed: Pixel = |x, y| {
        let is_there = (x as f32 - 31.5).hypot(y as f32 - 31.5) < 26.0;
        [
            40 + x as u8,
            150,
            50 + y as u8,
            if is_there { 255 } else { 0 },
        ]
    };
    let all = |length| Settings {
        pattern: length,
        ..texture_of([
            (Role::Colour, "corners.png"),
            (Role::Normal, "bumps.png"),
            (Role::Packed, "packed.png"),
        ])
    };
    let only_tint = Settings {
        tint: tint([170, 90, 40]),
        ..Settings::default()
    };
    let both = |length| Settings {
        tint: tint([60, 90, 170]),
        ..all(length)
    };
    let upright = Mat4::IDENTITY;
    let on_its_side = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let mirrored = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let mut far = Vec::new();
    for (name, surface, own, world, settings) in [
        ("a texture", shape(), grey(0.4), upright, all(None)),
        ("a pattern", shape(), grey(0.4), upright, all(pattern(0.2))),
        (
            "without coordinates",
            bare(),
            grey(0.4),
            upright,
            all(pattern(0.25)),
        ),
        (
            "on its side",
            bare(),
            grey(0.4),
            on_its_side,
            all(pattern(0.25)),
        ),
        ("mirrored", bare(), grey(0.4), mirrored, all(pattern(0.25))),
        (
            "a tint",
            shape(),
            pictured(map(0, Channel::Rgb)),
            upright,
            only_tint.clone(),
        ),
        (
            "a tint, turned",
            shape(),
            pictured(turned.clone()),
            upright,
            only_tint.clone(),
        ),
        (
            "both, turned",
            even(),
            pictured(turned),
            upright,
            both(pattern(0.3)),
        ),
        (
            "a leaf",
            quad(Vec3::Y * 0.5, Vec3::X * 0.5, Vec3::Y * 0.5),
            leaf,
            upright,
            only_tint,
        ),
    ] {
        let mut made = model([(surface, own)]);
        made.textures = vec![texture(64, holed)];
        (made.parts[0].local, made.parts[0].world) = (world, world);
        let mut changes = Changes::default();
        changes.put(Target::Object("thing".to_owned()), settings);
        let (again, lost) = exported(&closet, &made, &changes);
        assert_eq!(lost, [] as [String; 0], "{name}");
        let mut request = three_quarters(prepare(&made).bounds, 128, 128);
        for yaw in [request.camera.yaw, request.camera.yaw + 180.0] {
            request.camera.yaw = yaw;
            let request: &Request = &request;
            let wanted = closet.worn(&made, &changes, request);
            let found = draw(&prepare(&again), request);
            let difference = Difference::between(&wanted, &found).unwrap();
            println!("{name}: {difference}");
            if !difference.is_tolerated() {
                far.push(format!("{name}: {difference}"));
            }
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}
