//! A picture that repeats has only the colours of its tiles.

use glam::Vec3;
use kassets_core::changes::Mask;
use kassets_core::model::{Channel, Material, Surface};
use kassets_core::{Model, Role};
use kassets_render::{Filter, Picture, Request};

use crate::layers::over;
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

/// The pixels that have not the colour of a tile near them, nor a mix of several.
fn specks(tiles: &Picture, seen: &Picture) -> Vec<(u32, u32)> {
    // A picture seen from its side is mixed over two pixels around.
    const NEAR: u32 = 2;
    // Of 255: the colour of a tile is not the same to the last bit.
    const MARGIN: u8 = 6;
    let is_wrong = |&(x, y): &(u32, u32)| {
        let own = pixel(seen, x, y);
        let around = |channel: usize| {
            (y - NEAR..=y + NEAR)
                .flat_map(move |y| (x - NEAR..=x + NEAR).map(move |x| (x, y)))
                .map(move |(x, y)| pixel(tiles, x, y)[channel])
        };
        (0..3).any(|channel| {
            own[channel] > around(channel).max().unwrap().saturating_add(MARGIN)
                || own[channel] < around(channel).min().unwrap().saturating_sub(MARGIN)
        })
    };
    let inside = |side: u32| NEAR..side - NEAR;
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
        for (what, picture) in [
            ("of the model", draw(&prepared, &request)),
            ("worn", closet.worn(&plain, &worn, &request)),
            ("of a layer", closet.worn(&plain, &layer, &request)),
        ] {
            let wrong = specks(&wanted, &picture);
            if !wrong.is_empty() {
                let some = &wrong[..wrong.len().min(12)];
                let name = named(&request);
                far.push(format!("{what}, {name}: {} pixels, {some:?}", wrong.len()));
            }
        }
    }
    assert!(far.is_empty(), "{far:#?}");
}
