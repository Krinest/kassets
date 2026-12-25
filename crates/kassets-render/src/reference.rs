//! Things whose size everybody knows, to put beside a model. They are made here, with the ground at
//! 0 and the front towards +Z, and are no part of the model.

use kassets_core::glam::{Affine3A, Mat4, Quat, Vec2, Vec3};
use kassets_core::model::{Bounds, Material, Surface};

use crate::Prepared;
use crate::camera::center;

/// A model that is smaller than this, in metres, is compared with something held in a hand.
const SMALL: f32 = 0.5;
/// Two sides of a shape that turn by less than this are one round surface.
const ROUND: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    /// Someone of 1.75 m.
    Person,
    /// A drink can of 11.5 cm.
    Can,
}

/// Something of a known size that stands on the ground beside a model. The model is drawn as it is
/// without it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beside {
    pub reference: Reference,
    /// Where its feet are.
    pub place: Vec3,
    /// From 0, when it is not there, to 1.
    pub shown: f32,
}

impl Beside {
    /// The one that suits a model, on its left and outside of its box.
    pub fn of(model: &Bounds) -> Self {
        let (reference, apart) = if model.size().max_element() < SMALL {
            (Reference::Can, 0.05)
        } else {
            (Reference::Person, 0.22)
        };
        let x = model.min.x - apart - reference.bounds().max.x;
        Self {
            reference,
            place: Vec3::new(x, model.min.y, center(model).z),
            shown: 1.0,
        }
    }

    /// The box around it, where it stands.
    pub fn bounds(&self) -> Bounds {
        let Bounds { min, max } = self.reference.bounds();
        Bounds {
            min: self.place + min,
            max: self.place + max,
        }
    }
}

impl Reference {
    pub fn height(self) -> f32 {
        self.bounds().max.y
    }

    fn bounds(self) -> Bounds {
        let (min, max) = match self {
            Self::Person => (Vec3::new(-0.29, 0.0, -0.11), Vec3::new(0.29, 1.75, 0.17)),
            Self::Can => (
                Vec3::new(-0.033, 0.0, -0.033),
                Vec3::new(0.033, 0.115, 0.033),
            ),
        };
        Bounds { min, max }
    }

    fn surface(self) -> Surface {
        let mut made = Surface {
            material: None,
            positions: Vec::new(),
            normals: Vec::new(),
            tangents: Vec::new(),
            uv_sets: Vec::new(),
            colours: Vec::new(),
            triangles: Vec::new(),
        };
        match self {
            Self::Person => person(&mut made),
            Self::Can => {
                let profile = [
                    [0.0, 0.004],
                    [0.024, 0.004],
                    [0.026, 0.0],
                    [0.033, 0.01],
                    [0.033, 0.102],
                    [0.027, 0.113],
                    [0.026, 0.115],
                    [0.0245, 0.112],
                    [0.0, 0.112],
                ];
                turned(&mut made, &profile, 32, Affine3A::IDENTITY);
            }
        }
        made
    }

    pub(crate) fn prepared(self, place: Vec3) -> Prepared {
        let material = Material {
            base_color: Vec3::new(0.27, 0.34, 0.43),
            roughness: 0.85,
            ..Material::default()
        };
        let Bounds { min, max } = self.bounds();
        let bounds = Bounds {
            min: place + min,
            max: place + max,
        };
        let world = Mat4::from_translation(place);
        Prepared::of_surface(&self.surface(), &material, world, bounds)
    }
}

/// A figure without a face nor clothes, as on a sign.
fn person(made: &mut Surface) {
    ball(
        made,
        Vec3::new(0.0, 1.63, 0.0),
        Vec3::new(0.092, 0.12, 0.105),
        12,
    );
    limb(
        made,
        Vec3::new(0.0, 1.38, 0.0),
        Vec3::new(0.0, 1.55, 0.0),
        [0.055, 0.048],
    );
    let torso = [
        [0.0, 0.86],
        [0.1, 0.87],
        [0.155, 0.94],
        [0.145, 1.08],
        [0.168, 1.3],
        [0.155, 1.4],
        [0.09, 1.455],
        [0.0, 1.465],
    ];
    let flat = Affine3A::from_scale(Vec3::new(1.0, 1.0, 0.64));
    turned(made, &torso, 14, flat);
    for side in [-1.0, 1.0] {
        let at = |x: f32, y, z| Vec3::new(side * x, y, z);
        limb(
            made,
            at(0.082, 0.9, 0.0),
            at(0.098, 0.07, 0.0),
            [0.077, 0.043],
        );
        ball(
            made,
            at(0.102, 0.035, 0.045),
            Vec3::new(0.046, 0.035, 0.125),
            8,
        );
        limb(
            made,
            at(0.182, 1.375, 0.0),
            at(0.243, 0.83, 0.03),
            [0.054, 0.032],
        );
        ball(
            made,
            at(0.249, 0.77, 0.037),
            Vec3::new(0.026, 0.066, 0.04),
            8,
        );
    }
}

fn ball(made: &mut Surface, middle: Vec3, radii: Vec3, sides: u32) {
    let rings = sides / 2;
    let ring = |index: u32| {
        // To the last bit at both ends.
        if index == 0 || index == rings {
            return [0.0, if index == 0 { -1.0 } else { 1.0 }];
        }
        let (sin, cos) = (index as f32 / rings as f32 * std::f32::consts::PI).sin_cos();
        [sin, -cos]
    };
    let profile: Vec<_> = (0..=rings).map(ring).collect();
    let place = Affine3A::from_scale_rotation_translation(radii, Quat::IDENTITY, middle);
    turned(made, &profile, sides, place);
}

/// A rod from a point to another, round at both ends, with its radius at each.
fn limb(made: &mut Surface, from: Vec3, to: Vec3, [first, last]: [f32; 2]) {
    let along = to - from;
    let long = along.length();
    let profile = [
        [0.0, -first],
        [first * 0.7, -first * 0.7],
        [first, 0.0],
        [last, long],
        [last * 0.7, long + last * 0.7],
        [0.0, long + last],
    ];
    let turn = Quat::from_rotation_arc(Vec3::Y, along / long);
    turned(
        made,
        &profile,
        8,
        Affine3A::from_rotation_translation(turn, from),
    );
}

/// Turns a line around the vertical axis, then places what it makes. Each point of the line is its
/// distance to the axis and its height, from the bottom to the top along the outside.
fn turned(made: &mut Surface, profile: &[[f32; 2]], sides: u32, place: Affine3A) {
    // Out of each piece of the line.
    let outs: Vec<Vec2> = profile
        .windows(2)
        .map(|ends| {
            let along = Vec2::from(ends[1]) - Vec2::from(ends[0]);
            Vec2::new(along.y, -along.x).normalize()
        })
        .collect();
    let of_normals = place.matrix3.inverse().transpose();
    for (index, ends) in profile.windows(2).enumerate() {
        let own = outs[index];
        // Shared with the piece before or after it, unless there is an edge between them.
        let shared = |other: Option<&Vec2>| match other {
            Some(other) if own.dot(*other) > ROUND => (own + *other).normalize(),
            _ => own,
        };
        let before = index.checked_sub(1).and_then(|before| outs.get(before));
        let normals = [shared(before), shared(outs.get(index + 1))];
        let first = made.positions.len() as u32;
        for ([radius, height], normal) in ends.iter().zip(normals) {
            for side in 0..=sides {
                let turn = (side % sides) as f32 / sides as f32 * std::f32::consts::TAU;
                let (sin, cos) = turn.sin_cos();
                let point = Vec3::new(radius * sin, *height, radius * cos);
                let normal = Vec3::new(normal.x * sin, normal.y, normal.x * cos);
                made.positions.push(place.transform_point3(point));
                made.normals.push((of_normals * normal).normalize());
            }
        }
        for low in first..first + sides {
            let high = low + sides + 1;
            // At the axis, a side is a point.
            if ends[0][0] > 0.0 {
                made.triangles.push([low, low + 1, high + 1]);
            }
            if ends[1][0] > 0.0 {
                made.triangles.push([low, high + 1, high]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_has_its_size_and_is_light() {
        for (reference, height) in [(Reference::Person, 1.75), (Reference::Can, 0.115)] {
            let made = reference.surface();
            let low = made.positions.iter().copied().reduce(Vec3::min).unwrap();
            let high = made.positions.iter().copied().reduce(Vec3::max).unwrap();
            assert!(low.y.abs() < 1e-6, "{reference:?}: {low}");
            assert!((high.y - height).abs() < 1e-6, "{reference:?}: {high}");
            assert_eq!(reference.height(), height);
            // The box that is given holds it, and is not much larger.
            let Bounds { min, max } = reference.bounds();
            let (below, above) = (low - min, max - high);
            for apart in [below, above] {
                assert!(apart.min_element() > -1e-6, "{reference:?}: {apart}");
                assert!(apart.max_element() < 0.02, "{reference:?}: {apart}");
            }
            assert!(made.triangles.len() < 900, "{}", made.triangles.len());
        }
    }

    #[test]
    fn a_reference_is_not_inside_out() {
        for reference in [Reference::Person, Reference::Can] {
            let made = reference.surface();
            for triangle in &made.triangles {
                let at = |list: &[Vec3], corner: usize| list[triangle[corner] as usize];
                let [a, b, c] = [0, 1, 2].map(|corner| at(&made.positions, corner));
                let plane = (b - a).cross(c - a).normalize();
                let normals = [0, 1, 2].map(|corner| at(&made.normals, corner));
                let mean = normals.into_iter().sum::<Vec3>().normalize();
                assert!(plane.dot(mean) > 0.5, "{reference:?}: {a} {b} {c}");
            }
        }
    }

    #[test]
    fn a_reference_is_beside_the_model_and_not_in_it() {
        for size in [
            Vec3::new(0.004, 0.02, 0.004),
            Vec3::new(0.1, 0.49, 0.3),
            Vec3::new(0.7, 1.0, 0.7),
            Vec3::new(40.0, 12.0, 25.0),
        ] {
            let min = Vec3::new(7.0, -3.0, 20.0);
            let model = Bounds {
                min,
                max: min + size,
            };
            let beside = Beside::of(&model);
            let expected = match size.max_element() < 0.5 {
                true => Reference::Can,
                false => Reference::Person,
            };
            assert_eq!(beside.reference, expected);
            assert!(beside.bounds().max.x < model.min.x - 0.04);
            // On the same ground.
            assert_eq!(beside.bounds().min.y, model.min.y);
        }
    }
}
