//! The boxes of a model, found once for all that ask for them: that of each mesh, and that around the whole
//! model. A script that runs again gives most meshes again, and most parts where they were: with
//! [`KnownBoxes`], their triangles are not gone through again.
//!
//! They are those that the triangles give, to the last bit. The box around the box of a part that is turned
//! is larger than the part, and the ground under the model would move: it is never taken for it.

use std::collections::HashMap;

use glam::{Mat4, Vec3};

use crate::Model;
use crate::model::{Bounds, Mesh};

/// The most boxes that are kept from a model to the next: a part that moves is somewhere else at each pose.
/// It is some megabytes.
const MOST: usize = 40_000;

/// The boxes of a model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boxes {
    /// Of each mesh, in its own space. None for one that shows nothing.
    pub meshes: Vec<Option<Bounds>>,
    /// Around the whole model: see [`Model::bounds`].
    pub model: Option<Bounds>,
}

/// The boxes that were found for the models before, by the [numbers](Mesh::number) of their meshes.
#[derive(Default)]
pub struct KnownBoxes {
    meshes: HashMap<String, Known>,
    kept: usize,
    found: u64,
}

struct Known {
    own: Option<Bounds>,
    /// In the space of the model, by the place of the part, to the last bit.
    placed: HashMap<[u32; 16], Bounds>,
}

impl Boxes {
    pub fn of(model: &Model) -> Self {
        Self {
            meshes: model.meshes.iter().map(Mesh::bounds).collect(),
            model: model.bounds(),
        }
    }

    /// The same. `numbers` are those of the meshes of the model, in their order.
    pub fn after(model: &Model, numbers: &[String], known: &mut KnownBoxes) -> Self {
        if known.kept > MOST {
            // All of them: those that are of use are found again, once.
            known.meshes.clear();
            known.kept = 0;
        }
        let meshes = model.meshes.iter().zip(numbers);
        let meshes = meshes.map(|(mesh, number)| known.of_mesh(mesh, number).own);
        let meshes: Vec<Option<Bounds>> = meshes.collect();
        let parts = model.parts.iter().filter_map(|part| {
            let mesh = part.mesh?;
            known.of_part(&model.meshes[mesh], &numbers[mesh], &part.world)
        });
        Self {
            model: parts.reduce(Bounds::and),
            meshes,
        }
    }
}

impl KnownBoxes {
    /// How many times the triangles of a mesh were gone through, for want of its box being known.
    pub fn found(&self) -> u64 {
        self.found
    }

    fn of_mesh(&mut self, mesh: &Mesh, number: &str) -> &mut Known {
        let Self {
            meshes,
            kept,
            found,
        } = self;
        meshes.entry(number.to_owned()).or_insert_with(|| {
            *kept += 1;
            *found += 1;
            Known {
                own: mesh.bounds(),
                placed: HashMap::new(),
            }
        })
    }

    fn of_part(&mut self, mesh: &Mesh, number: &str, world: &Mat4) -> Option<Bounds> {
        let known = self.of_mesh(mesh, number);
        if let Some(moved) = moved(known.own?, world) {
            return Some(moved);
        }
        let place = world.to_cols_array().map(f32::to_bits);
        if let Some(there) = known.placed.get(&place) {
            return Some(*there);
        }
        let there = mesh.bounds_at(world)?;
        known.placed.insert(place, there);
        self.kept += 1;
        self.found += 1;
        Some(there)
    }
}

/// The box of a part from that of its mesh, when it is the one that its triangles give, to the last bit: each
/// side of the model is then along one side of the mesh, and rounding keeps the order of the points. None
/// for a part that leans.
fn moved(own: Bounds, world: &Mat4) -> Option<Bounds> {
    let is_along = |axis: usize| {
        let row = world.row(axis).to_array();
        let sides = row[..3].iter().filter(|side| **side != 0.0);
        // Nothing added to -0 may be -0 or 0, by the point that gives it: anything else hides which.
        sides.count() <= 1 && row[3].to_bits() != (-0.0_f32).to_bits()
    };
    let is_finite = world.is_finite() && own.min.is_finite() && own.max.is_finite();
    if !(is_finite && (0..3).all(is_along)) {
        return None;
    }
    let ends: [Vec3; 2] = [own.min, own.max].map(|corner| world.transform_point3(corner));
    Some(Bounds {
        min: ends[0].min(ends[1]),
        max: ends[0].max(ends[1]),
    })
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;
    use crate::model::{Part, Surface};

    /// A shape with nothing even in it, whose corners are not those of its box.
    fn lamp() -> Mesh {
        let point = |at: u16| {
            let at = f32::from(at);
            Vec3::new(
                (at * 1.7).sin() * 0.31,
                at * 0.013,
                (at * 2.3).cos() * 0.27 - 0.1,
            )
        };
        let positions: Vec<Vec3> = (0..60).map(point).collect();
        Mesh {
            name: "lamp".to_owned(),
            surfaces: vec![Surface {
                normals: vec![Vec3::Y; positions.len()],
                // The last points are of no triangle.
                triangles: (0..16).map(|at| [at * 3, at * 3 + 1, at * 3 + 2]).collect(),
                positions,
                ..Surface::default()
            }],
        }
    }

    fn placed(worlds: &[Mat4]) -> Model {
        let part = |(at, world): (usize, &Mat4)| Part {
            name: format!("lamp_{at}"),
            rank: 1,
            parent: None,
            local: *world,
            world: *world,
            mesh: Some(0),
            volume: None,
        };
        Model {
            parts: worlds.iter().enumerate().map(part).collect(),
            meshes: vec![lamp()],
            ..Model::default()
        }
    }

    fn bits(bounds: Option<Bounds>) -> [u32; 6] {
        let bounds = bounds.expect("it shows something");
        let [a, b, c] = bounds.min.to_array().map(f32::to_bits);
        let [d, e, f] = bounds.max.to_array().map(f32::to_bits);
        [a, b, c, d, e, f]
    }

    #[test]
    fn a_box_is_that_of_the_triangles_wherever_the_part_is() {
        let quarter = Mat4::from_cols_array(&[
            0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.3, 0.1, 7.7, 1.0,
        ]);
        let along = [
            Mat4::IDENTITY,
            Mat4::from_translation(Vec3::new(12.34, -0.1, 1e4)),
            Mat4::from_scale(Vec3::new(-0.7, 3.1, 0.0)),
            quarter,
        ];
        let leans = [
            Mat4::from_rotation_y(0.5),
            Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4),
            Mat4::from_rotation_translation(
                Quat::from_euler(glam::EulerRot::XYZ, 0.3, 1.1, -2.0),
                Vec3::new(3.3, 0.2, -5.0),
            ),
        ];
        let numbers = [lamp().number()];
        for world in along.iter().chain(&leans) {
            let model = placed(&[*world]);
            let boxes = Boxes::after(&model, &numbers, &mut KnownBoxes::default());
            assert_eq!(bits(boxes.model), bits(model.bounds()), "{world}");
            assert_eq!(boxes, Boxes::of(&model));
        }

        // The mesh once, and each part that leans once, however many times it is asked.
        let all: Vec<Mat4> = along.iter().chain(&leans).copied().collect();
        let model = placed(&all);
        let mut known = KnownBoxes::default();
        for _ in 0..3 {
            let boxes = Boxes::after(&model, &numbers, &mut known);
            assert_eq!(bits(boxes.model), bits(model.bounds()));
            assert_eq!(known.found(), 1 + leans.len() as u64);
        }
        // One that turns further is another box.
        let turned = placed(&[Mat4::from_rotation_y(0.6)]);
        let boxes = Boxes::after(&turned, &numbers, &mut known);
        assert_eq!(bits(boxes.model), bits(turned.bounds()));
        assert_eq!(known.found(), 2 + leans.len() as u64);
    }

    #[test]
    fn the_box_around_a_turned_box_is_never_taken() {
        // Its box is 2 by 1: turned by half a quarter, that one would be 2.12 wide.
        let mesh = Mesh {
            name: String::new(),
            surfaces: vec![Surface {
                positions: vec![Vec3::X, Vec3::Z, Vec3::NEG_X],
                normals: vec![Vec3::Y; 3],
                triangles: vec![[0, 1, 2]],
                ..Surface::default()
            }],
        };
        let world = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_4);
        let model = Model {
            meshes: vec![mesh.clone()],
            ..placed(&[world])
        };
        let boxes = Boxes::after(&model, &[mesh.number()], &mut KnownBoxes::default());
        let width = boxes.model.expect("it shows something").size().x;
        assert!((width - std::f32::consts::SQRT_2).abs() < 1e-6, "{width}");
    }

    #[test]
    fn what_moves_for_long_is_not_kept_for_ever() {
        let numbers = [lamp().number()];
        let mut known = KnownBoxes::default();
        let poses = u16::try_from(MOST / 1_000).unwrap() + 5;
        for pose in 0..poses {
            let world =
                |at: u16| Mat4::from_rotation_y(0.1 + f32::from(pose) + f32::from(at) * 1e-4);
            let worlds: Vec<Mat4> = (0..1_000).map(world).collect();
            Boxes::after(&placed(&worlds), &numbers, &mut known);
            assert!(known.kept <= MOST + worlds.len() + 1);
        }
    }
}
