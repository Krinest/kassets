//! Small models made for these tests, without a file.

use glam::{Affine2, Mat4, Vec2, Vec3};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Wrap,
};
use kassets_core::{Folder, Limits, Model};
use kassets_render::Prepared;

/// A model of one part for each surface, all with their own material.
pub fn model(things: impl IntoIterator<Item = (Surface, Material)>) -> Model {
    let mut model = Model::default();
    for (index, (mut surface, material)) in things.into_iter().enumerate() {
        surface.material = Some(index);
        model.materials.push(material);
        model.meshes.push(Mesh {
            name: String::new(),
            surfaces: vec![surface],
        });
        model.parts.push(Part {
            name: "thing".to_owned(),
            rank: index + 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(index),
            volume: None,
        });
    }
    model
}

/// Nothing is read from a disk.
pub fn prepare(model: &Model) -> Prepared {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let prepared = Prepared::new(&folder, model, &Limits::default());
    assert_eq!(prepared.findings, []);
    prepared
}

/// Two triangles around a center, seen from where `right` and `up` are what they say. The picture
/// is upright on it.
pub fn quad(center: Vec3, right: Vec3, up: Vec3) -> Surface {
    Surface {
        material: None,
        positions: vec![
            center - right - up,
            center + right - up,
            center + right + up,
            center - right + up,
        ],
        normals: vec![right.cross(up).normalize(); 4],
        tangents: Vec::new(),
        uv_sets: vec![vec![Vec2::Y, Vec2::ONE, Vec2::X, Vec2::ZERO]],
        colours: Vec::new(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }
}

/// A box, standing on the ground at the height of its lowest point.
pub fn block(low: Vec3, high: Vec3) -> Surface {
    let half = (high - low) / 2.0;
    let mut block = Surface {
        uv_sets: vec![Vec::new()],
        ..Surface::default()
    };
    for (right, up) in [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
        (Vec3::Z, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z),
        (Vec3::X, Vec3::Z),
    ] {
        let out = right.cross(up) * half;
        let side = quad(low + half + out, right * half, up * half);
        let first = block.positions.len() as u32;
        block.positions.extend(side.positions);
        block.normals.extend(side.normals);
        block.uv_sets[0].extend(&side.uv_sets[0]);
        let triangles = side.triangles.iter();
        block
            .triangles
            .extend(triangles.map(|triangle| triangle.map(|index| index + first)));
    }
    block
}

pub fn sphere(center: Vec3, radius: f32) -> Surface {
    const RINGS: u32 = 48;
    const SEGMENTS: u32 = 96;
    let mut sphere = Surface {
        uv_sets: vec![Vec::new()],
        ..Surface::default()
    };
    for ring in 0..=RINGS {
        for segment in 0..=SEGMENTS {
            let (v, u) = (ring as f32 / RINGS as f32, segment as f32 / SEGMENTS as f32);
            let (sin, cos) = (v * std::f32::consts::PI).sin_cos();
            let (around, ahead) = (u * std::f32::consts::TAU).sin_cos();
            let normal = Vec3::new(sin * around, cos, sin * ahead);
            sphere.positions.push(center + normal * radius);
            sphere.normals.push(normal);
            sphere.uv_sets[0].push(Vec2::new(u * 4.0, v * 2.0));
            if ring < RINGS && segment < SEGMENTS {
                let at = ring * (SEGMENTS + 1) + segment;
                let below = at + SEGMENTS + 1;
                sphere.triangles.push([at, below, below + 1]);
                sphere.triangles.push([at, below + 1, at + 1]);
            }
        }
    }
    sphere
}

/// A whole picture as a colour, or as its opacity with [`Channel::Alpha`].
pub fn map(texture: usize, channel: Channel) -> Map {
    Map {
        texture,
        channel,
        uv_set: 0,
        uv_transform: Affine2::IDENTITY,
        wrap: [Wrap::Repeat; 2],
    }
}

/// A square picture held by the model.
pub fn texture(side: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Texture {
    wide_texture(side, side, pixel)
}

/// The same, of any size.
pub fn wide_texture(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Texture {
    let rgba: Vec<u8> = (0..width * height)
        .flat_map(|at| pixel(at % width, at / width))
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgba).unwrap();
    writer.finish().unwrap();
    Texture {
        name: "made".to_owned(),
        source: TextureSource::Embedded(bytes.into()),
        found: None,
    }
}
