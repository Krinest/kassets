//! A picture that repeats has only the colours of its tiles.

use glam::Vec3;
use kassets_core::changes::Mask;
use kassets_core::model::{Channel, Material, Surface};
use kassets_core::{Model, Role};
use kassets_render::{Filter, Picture, Request};

use crate::layers::{Hit, over, seen};
use crate::model::{draw, grey, pixel, three_quarters};
use crate::shapes::{block, map, model, prepare, quad, texture};
use crate::worn::{Closet, corners, first, texture_of};

/// How many times the picture is there on a side of the box. It ends in the middle of one.
const TIMES: f32 = 2.5;

fn whole() -> Surface {
    block(Vec3::new(-0.2, 0.0, -0.3), Vec3::new(0.4, 0.5, 0.3))
}

/// The box with coordinates that repeat a picture.
fn repeated() -> Surface {
    let mut shape = whole();
    for uv in &mut shape.uv_sets[0] {
        *uv *= TIMES;
    }
    shape
}

/// The same box without a picture: each tile of `corners` is a square of its own, of one colour.
fn tiled() -> Model {
    let shape = whole();
    let count = (TIMES * 2.0) as u32;
    let half = 0.5 / count as f32;
    let mut tiles = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| {
        let light = |byte: u8| ((f32::from(byte) / 255.0 + 0.055) / 1.055).powf(2.4);
        let [red, green, blue, _] = corners(x * 32, y * 32);
        let color = Material {
            base_color: Vec3::new(light(red), light(green), light(blue)),
            ..Material::default()
        };
        (Surface::default(), color)
    });
    for side in shape.positions.chunks(4) {
        let (right, up) = (side[1] - side[0], side[3] - side[0]);
        for (x, y) in (0..count).flat_map(|y| (0..count).map(move |x| (x, y))) {
            let at = |tile: u32| (tile as f32 + 0.5) / count as f32;
            let center = side[3] + right * at(x) - up * at(y);
            let square = quad(center, right * half, up * half);
            let tile = &mut tiles[(y % 2 * 2 + x % 2) as usize].0;
            let start = tile.positions.len() as u32;
            tile.positions.extend(square.positions);
            tile.normals.extend(square.normals);
            let triangles = square.triangles.iter();
            tile.triangles
                .extend(triangles.map(|triangle| triangle.map(|index| index + start)));
        }
    }
    model(tiles)
}

/// The pixels that have not the colour of a tile near them, nor a mix of several. Those beside
/// another side of the box, or beside the background, are left out: they are mixed with it.
fn specks(sides: &[Option<Hit>], tiles: &Picture, picture: &Picture) -> Vec<(u32, u32)> {
    const NEAR: u32 = 2;
    // Of 255: from afar, a pixel seen from its side is mixed with a little of what is beyond.
    const MARGIN: u8 = 10;
    let side = |x: u32, y: u32| sides[(y * tiles.width + x) as usize].as_ref();
    let is_wrong = |&(x, y): &(u32, u32)| {
        let around =
            || (y - NEAR..=y + NEAR).flat_map(move |y| (x - NEAR..=x + NEAR).map(move |x| (x, y)));
        let own = side(x, y).map(|hit| hit.normal);
        let is_whole = own.is_some_and(|own| {
            around().all(|(x, y)| side(x, y).is_some_and(|hit| hit.normal.dot(own) > 0.99))
        });
        is_whole
            && (0..3).any(|channel| {
                let value = pixel(picture, x, y)[channel];
                let near = || around().map(|(x, y)| pixel(tiles, x, y)[channel]);
                value > near().max().unwrap().saturating_add(MARGIN)
                    || value < near().min().unwrap().saturating_sub(MARGIN)
            })
    };
    let inside = |length: u32| NEAR..length - NEAR;
    inside(tiles.height)
        .flat_map(|y| inside(tiles.width).map(move |x| (x, y)))
        .filter(is_wrong)
        .collect()
}

/// From close and from afar, from two corners above and one below: each side of the box is seen.
fn requests(of: &Model) -> Vec<Request> {
    let bounds = prepare(of).bounds;
    let mut all = Vec::new();
    for side in [96, 160, 420] {
        for (turn, is_below) in [(0.0, false), (180.0, false), (0.0, true)] {
            for textures in [Filter::Smooth, Filter::Sharp] {
                let mut request = three_quarters(bounds, side, side);
                request.camera.yaw += turn;
                if is_below {
                    request.camera.pitch = -request.camera.pitch;
                }
                request.textures = textures;
                all.push(request);
            }
        }
    }
    all
}

fn named(request: &Request) -> String {
    let (camera, side) = (&request.camera, request.width);
    format!(
        "{:?} {side} {} {}",
        request.textures, camera.yaw, camera.pitch
    )
}

#[test]
fn a_repeated_picture_has_no_speck() {
    let closet = Closet::new([("corners.png", corners)]);
    let texture_alone = texture_of([(Role::Colour, "corners.png")]);
    let own = Material {
        base_color: Vec3::ONE,
        base_color_map: Some(map(0, Channel::Rgb)),
        ..Material::default()
    };
    let mut own = model([(repeated(), own)]);
    own.textures = vec![texture(64, corners)];
    let plain = model([(repeated(), grey(0.5))]);
    let tiles = tiled();
    let (prepared, prepared_tiles) = (prepare(&own), prepare(&tiles));
    let worn = first(texture_alone.clone());
    let layer = over([(Mask::Everywhere, 1.0, texture_alone)]);

    let mut far = Vec::new();
    for request in requests(&plain) {
        let wanted = draw(&prepared_tiles, &request);
        let sides = seen(&plain, &request.camera, request.width);
        for (what, picture) in [
            ("of the model", draw(&prepared, &request)),
            ("worn", closet.worn(&plain, &worn, &request)),
            ("of a layer", closet.worn(&plain, &layer, &request)),
        ] {
            let wrong = specks(&sides, &wanted, &picture);
            if !wrong.is_empty() {
                let some = &wrong[..wrong.len().min(12)];
                let name = named(&request);
                far.push(format!("{what}, {name}: {} pixels, {some:?}", wrong.len()));
            }
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}
