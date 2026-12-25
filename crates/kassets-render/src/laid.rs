//! The picture of a reference put with a render: beside it, or over it. It is done here for the window
//! and the command line, by the processor.

use std::ops::Range;

use kassets_core::pictures::Photo;
use kassets_core::references::{Placed, Way};

use crate::pixels::{to_light, to_srgb};
use crate::{LONGEST_SIDE, Picture};

impl Picture {
    /// This one with a photograph, as a reference places it. Beside, the whole is wider: this one is
    /// at its left, as it was, and the photograph at its right as high as it, unless it is then wider
    /// than a render may be. Over, the size stays, and what is out of it is cut.
    pub fn with_reference(&self, photo: &Photo, placed: &Placed) -> Self {
        let mut whole = self.clone();
        let height = f64::from(self.height);
        let ratio = f64::from(photo.width) / f64::from(photo.height);
        match placed.way {
            Way::Beside => {
                let wide = (height * ratio).min(f64::from(LONGEST_SIDE));
                let across = Side {
                    start: i64::from(self.width),
                    length: (wide.round() as i64).max(1),
                };
                whole.widen(across.length as u32);
                let down = Side::around(height / 2.0, wide / ratio);
                whole.put(photo, across, down, 1.0);
            }
            Way::Over => {
                let high = height * f64::from(placed.scale);
                let [right, down] = placed.moved.map(|it| f64::from(it) * height);
                let across = Side::around(f64::from(self.width) / 2.0 + right, high * ratio);
                let down = Side::around(height / 2.0 + down, high);
                whole.put(photo, across, down, placed.opacity);
            }
        }
        whole
    }

    /// Adds pixels at the right, where nothing is.
    fn widen(&mut self, more: u32) {
        let width = self.width + more;
        let mut rgba = Vec::with_capacity(width as usize * self.height as usize * 4);
        for row in self.rgba.chunks_exact(self.width as usize * 4) {
            rgba.extend_from_slice(row);
            rgba.resize(rgba.len() + more as usize * 4, 0);
        }
        (self.width, self.rgba) = (width, rgba);
    }

    /// Draws a photograph over this one, a row at a time: enlarged, it may be far larger than what is
    /// seen of it.
    fn put(&mut self, photo: &Photo, across: Side, down: Side, opacity: f32) {
        let columns = across.seen(self.width);
        let rows = down.seen(self.height);
        if columns.is_empty() || rows.is_empty() {
            return;
        }
        let light = to_light();
        let spans = across.spans(columns.clone(), photo.width);
        let of_rows = down.spans(rows.clone(), photo.height);
        let mut sums = vec![[0.0; 4]; photo.width as usize];
        for (y, of_row) in rows.zip(&of_rows) {
            sums.fill([0.0; 4]);
            let size = photo.width as usize * 4;
            for (row, share) in of_row.shares() {
                let row = &photo.rgba[row * size..][..size];
                for (sum, pixel) in sums.iter_mut().zip(row.as_chunks::<4>().0) {
                    let alpha = f32::from(pixel[3]) / 255.0 * share;
                    for (sum, value) in sum.iter_mut().zip(&pixel[..3]) {
                        *sum += light[usize::from(*value)] * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let start = (y as usize * self.width as usize + columns.start as usize) * 4;
            let under = self.rgba[start..].as_chunks_mut::<4>().0;
            for (under, span) in under.iter_mut().zip(&spans) {
                let mut sum = [0.0; 4];
                for (column, share) in span.shares() {
                    for (sum, value) in sum.iter_mut().zip(sums[column]) {
                        *sum += value * share;
                    }
                }
                lay(under, sum, opacity);
            }
        }
    }
}

/// Lays a colour in light, already multiplied by its opacity, over a pixel. The two are mixed as they
/// are written, which is how a window mixes them.
fn lay(under: &mut [u8], [red, green, blue, alpha]: [f32; 4], opacity: f32) {
    let over = (alpha * opacity).min(1.0);
    if over <= 0.0 {
        return;
    }
    let kept = f32::from(under[3]) / 255.0 * (1.0 - over);
    let whole = over + kept;
    for (under, light) in under.iter_mut().zip([red, green, blue]) {
        let color = to_srgb((light / alpha).clamp(0.0, 1.0)) * 255.0;
        let mixed = (color * over + f32::from(*under) * kept) / whole;
        *under = mixed.round() as u8;
    }
    under[3] = (whole * 255.0).round() as u8;
}

/// Where the pixels of a photograph go on an axis, in pixels of the render.
#[derive(Clone, Copy)]
struct Side {
    start: i64,
    length: i64,
}

impl Side {
    /// Between whole pixels, and never less than one.
    fn around(middle: f64, length: f64) -> Self {
        let start = (middle - length / 2.0).round() as i64;
        let end = (middle + length / 2.0).round() as i64;
        Self {
            start,
            length: (end - start).max(1),
        }
    }

    /// The pixels of the render it takes.
    fn seen(self, side: u32) -> Range<i64> {
        self.start.max(0)..(self.start + self.length).min(i64::from(side))
    }

    /// What each of these pixels takes of the `count` pixels of the photograph: those around it when
    /// it is enlarged, all those it covers when it is reduced.
    fn spans(self, seen: Range<i64>, count: u32) -> Vec<Span> {
        let step = f64::from(count) / self.length as f64;
        let reach = step.max(1.0);
        let last = f64::from(count) - 1.0;
        let span = |at: i64| {
            let middle = ((at - self.start) as f64 + 0.5) * step - 0.5;
            let first = (middle - reach).ceil().max(0.0) as usize;
            let end = (middle + reach).floor().min(last) as usize;
            let share = |at| (1.0 - (at as f64 - middle).abs() / reach).max(0.0) as f32;
            let mut shares: Vec<f32> = (first..=end).map(share).collect();
            let sum: f32 = shares.iter().sum();
            shares.iter_mut().for_each(|share| *share /= sum);
            Span { first, shares }
        };
        seen.map(span).collect()
    }
}

struct Span {
    first: usize,
    shares: Vec<f32>,
}

impl Span {
    fn shares(&self) -> impl Iterator<Item = (usize, f32)> {
        (self.first..).zip(self.shares.iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: [u8; 4] = [100, 100, 100, 255];

    fn render(width: u32, height: u32) -> Picture {
        Picture {
            width,
            height,
            rgba: GREY.repeat((width * height) as usize),
        }
    }

    fn photo(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Photo {
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        Photo {
            kind: "png",
            width,
            height,
            rgba: places.flat_map(|(x, y)| color(x, y)).collect(),
        }
    }

    fn at(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * picture.width + x) * 4) as usize;
        picture.rgba[at..at + 4].try_into().unwrap()
    }

    fn over(opacity: f32) -> Placed {
        Placed {
            way: Way::Over,
            opacity,
            ..Placed::default()
        }
    }

    #[test]
    fn a_picture_of_the_size_of_the_render_is_not_changed() {
        let all = photo(16, 16, |x, y| {
            [(y * 16 + x) as u8, (x * 9) as u8, 255 - y as u8, 255]
        });
        let whole = render(16, 16).with_reference(&all, &over(1.0));
        assert!(whole.rgba == all.rgba);
        let beside = render(16, 16).with_reference(&all, &Placed::default());
        assert_eq!((beside.width, beside.height), (32, 16));
        for (x, y) in (0..16).flat_map(|y| (0..16).map(move |x| (x, y))) {
            assert_eq!(at(&beside, x, y), GREY);
            assert_eq!(at(&beside, x + 16, y), at(&whole, x, y));
        }
    }

    #[test]
    fn a_reduced_picture_keeps_its_light() {
        // Lines of a pixel, black and white: half of the light, and not half of the number.
        let lines = photo(64, 64, |x, _| {
            let value = if x % 2 == 0 { 0 } else { 255 };
            [value, value, value, 255]
        });
        let whole = render(8, 8).with_reference(&lines, &over(1.0));
        let [value, _, _, alpha] = at(&whole, 4, 4);
        assert!(value.abs_diff(188) <= 2 && alpha == 255, "{value}");
    }

    #[test]
    fn what_is_transparent_shows_what_is_under_it() {
        let hole = photo(4, 4, |x, _| [255, 0, 0, if x < 2 { 0 } else { 255 }]);
        let whole = render(4, 4).with_reference(&hole, &over(1.0));
        assert_eq!(at(&whole, 0, 0), GREY);
        assert_eq!(at(&whole, 3, 0), [255, 0, 0, 255]);
        // On a render without a background, half of it is half there.
        let mut empty = render(4, 4);
        empty.rgba.fill(0);
        let whole = empty.with_reference(&hole, &over(0.5));
        assert_eq!(at(&whole, 0, 0), [0; 4]);
        assert_eq!(at(&whole, 3, 0), [255, 0, 0, 128]);
    }

    #[test]
    fn a_picture_out_of_the_render_or_of_a_strange_shape_is_drawn_all_the_same() {
        let red = |_, _| [255, 0, 0, 255];
        let mut far = over(1.0);
        far.moved = [100.0, -100.0];
        let whole = render(8, 6).with_reference(&photo(4, 4, red), &far);
        assert!(whole.rgba == render(8, 6).rgba);

        let mut large = over(1.0);
        large.scale = 100.0;
        let whole = render(8, 6).with_reference(&photo(3, 2, red), &large);
        assert!(whole.rgba == [255, 0, 0, 255].repeat(48));

        // As wide as a render may be, and no more: it is then in the middle of the height.
        let line = photo(60_000, 1, red);
        let whole = render(8, 6).with_reference(&line, &Placed::default());
        assert_eq!((whole.width, whole.height), (8 + LONGEST_SIDE, 6));
        assert_eq!(at(&whole, 8, 0), [0; 4]);
        assert_eq!(at(&whole, 8, 3), [255, 0, 0, 255]);
        let column = photo(1, 60_000, red);
        let whole = render(8, 6).with_reference(&column, &Placed::default());
        assert_eq!((whole.width, at(&whole, 8, 5)), (9, [255, 0, 0, 255]));
    }
}
