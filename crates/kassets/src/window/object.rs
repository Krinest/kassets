//! What the window shows as long as no file is opened: a stool of 45 cm, made of boxes.

use kassets_core::Model;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Material, Mesh, Part, Surface};

pub fn stool() -> Model {
    let leg = |x: f32, z: f32| {
        let at = Vec3::new(x, 0.21, z);
        block(at, Vec3::new(0.04, 0.42, 0.04))
    };
    let legs = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
    let legs = legs.map(|(x, z)| leg(x as f32 * 0.14, z as f32 * 0.14));
    let seat = block(Vec3::new(0.0, 0.435, 0.0), Vec3::new(0.36, 0.03, 0.36));
    let mut model = Model::default();
    for (index, (name, color, surfaces)) in [
        ("seat", Vec3::new(0.6, 0.35, 0.2), vec![seat]),
        ("legs", Vec3::splat(0.2), legs.into()),
    ]
    .into_iter()
    .enumerate()
    {
        model.materials.push(Material {
            name: name.to_owned(),
            base_color: color,
            ..Material::default()
        });
        model.meshes.push(Mesh {
            name: name.to_owned(),
            surfaces: surfaces
                .into_iter()
                .map(|surface| Surface {
                    material: Some(index),
                    ..surface
                })
                .collect(),
        });
        model.parts.push(Part {
            name: name.to_owned(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(index),
        });
    }
    model
}

fn block(center: Vec3, size: Vec3) -> Surface {
    let half = size / 2.0;
    let mut block = Surface::default();
    for (right, up) in [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
        (Vec3::Z, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z),
        (Vec3::X, Vec3::Z),
    ] {
        let out = right.cross(up);
        let first = block.positions.len() as u32;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            block
                .positions
                .push(center + (out + right * x + up * y) * half);
            block.normals.push(out);
        }
        block.triangles.push([first, first + 1, first + 2]);
        block.triangles.push([first, first + 2, first + 3]);
    }
    block
}
