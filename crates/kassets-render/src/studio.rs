//! The light of every picture: a studio made by the code, white and grey only, so that every
//! colour of a picture is one of the model.
//!
//! It is a main light, which is a square panel, in a grey dome with two weaker panels, over a
//! light grey ground. A light of 1 from everywhere makes a white surface white.

use std::f32::consts::PI;

use kassets_core::glam::{Quat, Vec3};

use crate::camera;

/// The sky and the ground, as directions spread evenly on a sphere. The first half comes from
/// above.
pub const AROUND: usize = 128;
/// Directions spread over the main light.
pub const MAIN: usize = 64;
/// Each direction has its own depth map: a surface is lit by those it is seen from.
pub const RAYS: usize = AROUND + MAIN;

/// What an open and level surface receives from the sky, and one that faces the main light from
/// it. With the light where it is by default they make 1: a colour is then seen as it is.
const SKY: f32 = 0.45;
const MAIN_LIGHT: f32 = 0.735;
/// What the ground sends back up.
const GROUND: f32 = 0.45;

/// Half of the angle the main light covers. It gives shadows their soft edges.
const MAIN_SPREAD: f32 = 11.0;

/// The pixels along a side of the picture of the studio, which is a cube.
pub const SIDE: usize = 128;

/// A direction light comes from.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub right: Vec3,
    pub up: Vec3,
    pub to_light: Vec3,
    /// What it brings to a surface that faces it.
    pub light: f32,
    /// From 0 to 1, spread evenly. A surface that lets half of the light through stops the rays
    /// below a half.
    pub threshold: f32,
}

/// The rays of a studio whose main light is at this yaw and pitch, in degrees.
pub fn rays(yaw: f32, pitch: f32) -> Vec<Ray> {
    // The golden angle: whatever the number of points, no two of them are aligned.
    let golden = PI * (3.0 - 5_f32.sqrt());
    let turn = Quat::from_rotation_y(yaw.to_radians());

    let mut rays = Vec::with_capacity(RAYS);
    for index in 0..AROUND {
        let y = 1.0 - (2 * index + 1) as f32 / AROUND as f32;
        let (sin, cos) = (index as f32 * golden).sin_cos();
        let level = (1.0 - y * y).sqrt();
        let to_light = Vec3::new(level * cos, y, level * sin);
        let right = Vec3::new(sin, 0.0, -cos);
        rays.push(Ray {
            right,
            up: to_light.cross(right),
            to_light,
            light: around(turn.inverse() * to_light) * 4.0 / AROUND as f32,
            threshold: threshold(index),
        });
    }
    // The first half stands for the sky, whose panels are only met by a few of the rays.
    let level: f32 = rays[..AROUND / 2]
        .iter()
        .map(|ray| ray.light * ray.to_light.y)
        .sum();
    for ray in &mut rays[..AROUND / 2] {
        ray.light *= SKY / level;
    }

    rays.extend(main_rays(yaw, pitch, MAIN));
    rays
}

/// Directions spread over the main light. Whatever their number, they bring its whole light.
pub fn main_rays(yaw: f32, pitch: f32, count: usize) -> impl Iterator<Item = Ray> {
    let golden = PI * (3.0 - 5_f32.sqrt());
    let [right, up, back] = camera::axes(yaw, pitch);
    let ray = move |index: usize| {
        let out = ((index as f32 + 0.5) / count as f32).sqrt() * MAIN_SPREAD.to_radians().tan();
        let (sin, cos) = (index as f32 * golden).sin_cos();
        let to_light = (back + (right * cos + up * sin) * out).normalize();
        let right = up.cross(to_light).normalize();
        Ray {
            right,
            up: to_light.cross(right),
            to_light,
            light: MAIN_LIGHT / count as f32,
            threshold: threshold(index),
        }
    };
    (0..count).map(ray)
}

/// Which direction stands for a step of them, the first step being 0: the one of its middle, so that
/// they stay spread as the others were. The same as `nth` in `lights.wgsl`.
///
/// Eight golden angles are almost whole turns: the middles of steps of 8 would all be on one side of the
/// light. There, each step takes the one after.
pub fn nth(at: usize, step: usize) -> usize {
    let turned = if step == 8 { at } else { 0 };
    at * step + (step / 2 + turned) % step
}

/// Lets one direction of `step` bring the light of all of them, those of [`nth`].
pub fn gather(rays: &mut [Ray], step: usize) {
    let level = |ray: &Ray| ray.light * ray.to_light.y.abs();
    let all: f32 = rays.iter().map(level).sum();
    let few = (0..rays.len() / step).map(|at| level(&rays[nth(at, step)]));
    let few: f32 = few.sum();
    for ray in rays {
        ray.light *= all / few.max(1e-6);
    }
}

fn threshold(index: usize) -> f32 {
    (index as f32 * 0.618_034 + 0.5).fract()
}

/// What comes from a direction, without the main light, in a studio whose main light is at yaw 0.
fn around(direction: Vec3) -> f32 {
    // The ground and the sky meet without a line.
    let above = smooth(-0.12, 0.12, direction.y);
    let sky = 0.26 + 0.42 * smooth(0.0, 0.9, direction.y)
        // On the other side of the main light, wide and weak, so that no side is black.
        + panel(direction, 105.0, 24.0, [34.0, 30.0]) * 0.75
        // Behind, narrow and high: it draws the edges.
        + panel(direction, 188.0, 34.0, [15.0, 32.0]) * 1.3;
    GROUND + (sky - GROUND) * above
}

/// From 0 outside of a panel to 1 inside, with soft edges. Angles in degrees.
fn panel(direction: Vec3, yaw: f32, pitch: f32, half: [f32; 2]) -> f32 {
    let [right, up, back] = camera::axes(yaw, pitch);
    let across = direction.dot(right).atan2(direction.dot(back)).abs();
    let along = direction.dot(up).clamp(-1.0, 1.0).asin().abs();
    let [wide, high] = half.map(f32::to_radians);
    smooth(wide * 1.25, wide * 0.8, across) * smooth(high * 1.25, high * 0.8, along)
}

fn smooth(from: f32, to: f32, at: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The studio as it is reflected, for a main light at yaw 0: six sides one after the other, in the
/// order of the graphics card. For each pixel, what is around, then the main light alone as if it
/// were towards +Z.
pub fn cube() -> Vec<[f32; 2]> {
    let mut pixels = Vec::with_capacity(6 * SIDE * SIDE);
    let mut total = 0.0;
    for side in 0..6 {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let across = |at: usize| (at as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
                let (u, v) = (across(x), across(y));
                let toward = match side {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                let direction = toward.normalize();
                // A square as large as the disc the rays come from.
                let half = MAIN_SPREAD * PI.sqrt() / 2.0;
                let main = panel(direction, 0.0, 0.0, [half; 2]);
                // The part of the sphere a pixel covers.
                let covered = (2.0 / SIDE as f32).powi(2) / toward.length_squared().powf(1.5);
                total += main * covered;
                pixels.push([around(direction), main]);
            }
        }
    }
    // The reflection brings as much light as the rays do.
    for pixel in &mut pixels {
        pixel[1] *= MAIN_LIGHT * PI / total;
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a white surface turned this way sends back, with nothing around it.
    fn lit(rays: &[Ray], normal: Vec3) -> f32 {
        rays.iter()
            .map(|ray| ray.light * normal.dot(ray.to_light).max(0.0))
            .sum()
    }

    #[test]
    fn a_level_surface_is_in_full_light_and_no_side_is_black() {
        let rays = rays(-42.0, 50.0);
        assert_eq!(rays.len(), RAYS);
        assert!((lit(&rays, Vec3::Y) - 1.01).abs() < 0.03);
        for degrees in (0..360).step_by(10) {
            let side = Quat::from_rotation_y((degrees as f32).to_radians()) * Vec3::Z;
            let lit = lit(&rays, side);
            assert!((0.32..1.06).contains(&lit), "{degrees}: {lit}");
        }
    }

    #[test]
    fn fewer_directions_bring_as_much_light_from_the_same_place() {
        let all: Vec<_> = main_rays(-42.0, 50.0, MAIN).collect();
        let middle = |rays: &[Ray]| {
            rays.iter()
                .map(|ray| ray.to_light * ray.light)
                .sum::<Vec3>()
        };
        for count in 8..=16 {
            let few: Vec<_> = main_rays(-42.0, 50.0, count).collect();
            let apart = middle(&few).angle_between(middle(&all)).to_degrees();
            assert!(apart < 1.5, "{count}: {apart} degrees");
            for normal in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(-0.6, 0.8, 0.0)] {
                let (few, all) = (lit(&few, normal), lit(&all, normal));
                assert!((few - all).abs() < 0.02, "{count}: {few}, not {all}");
            }
        }
    }

    #[test]
    fn one_direction_of_four_or_of_eight_brings_the_light_of_all() {
        let all = rays(-42.0, 50.0);
        let middle = |rays: &[Ray]| {
            rays.iter()
                .map(|ray| ray.to_light * ray.light)
                .sum::<Vec3>()
        };
        for (step, most) in [(4, 0.08), (8, 0.1)] {
            let mut few = all.clone();
            let (around, main) = few.split_at_mut(AROUND);
            let (above, below) = around.split_at_mut(AROUND / 2);
            for rays in [above, below, main] {
                gather(rays, step);
            }
            let few: Vec<_> = (0..RAYS / step).map(|at| few[nth(at, step)]).collect();
            // The main light does not come from a side of itself.
            let main = &few[AROUND / step..];
            let apart = middle(main).angle_between(middle(&all[AROUND..]));
            assert!(apart.to_degrees() < 1.0, "{step}: {apart}");
            for normal in [Vec3::Y, Vec3::Z, Vec3::X, Vec3::NEG_X, Vec3::NEG_Z] {
                let (few, all) = (lit(&few, normal), lit(&all, normal));
                assert!(
                    (few - all).abs() < most,
                    "{step}, {normal}: {few}, not {all}"
                );
            }
        }
    }

    #[test]
    fn the_axes_of_a_ray_are_square_to_each_other() {
        for ray in rays(10.0, 90.0) {
            let square = [
                ray.right.dot(ray.up),
                ray.up.dot(ray.to_light),
                ray.to_light.dot(ray.right),
            ];
            assert!(square.iter().all(|dot| dot.abs() < 1e-5), "{ray:?}");
            assert!((ray.up.length() - 1.0).abs() < 1e-4, "{ray:?}");
        }
    }

    #[test]
    fn the_studio_is_never_dark_nor_without_measure() {
        for [around, main] in cube() {
            assert!((0.1..3.0).contains(&around), "{around}");
            assert!((0.0..60.0).contains(&main), "{main}");
        }
    }
}
