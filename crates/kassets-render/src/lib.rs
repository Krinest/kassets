//! The rendering, the same for the window and the command line.

mod gpu;
mod offscreen;

pub use gpu::{Driver, Error, Gpu};
pub use offscreen::{COLOR_FORMAT, DEPTH_FORMAT, Offscreen, Picture, SAMPLES};

/// The distance, in metres, from which a sphere of this radius fills a vertical field of view
/// given in radians.
pub fn framing_distance(radius: f32, field_of_view: f32) -> f32 {
    radius / (field_of_view / 2.0).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sphere_is_framed_from_a_distance_that_follows_its_size() {
        let field_of_view = 60_f32.to_radians();
        assert!((framing_distance(1.0, field_of_view) - 2.0).abs() < 1e-5);
        assert!((framing_distance(3.0, field_of_view) - 6.0).abs() < 1e-5);
    }
}
