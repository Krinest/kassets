//! The picture of a reference put with a render: beside it, or over it. It is done here for the window
//! and the command line, by the processor. Where it goes is said by [`Placed::area`].

use std::ops::Range;

use kassets_core::pictures::Photo;
use kassets_core::references::{Area, Placed, Way};

use crate::pixels::{to_light, to_srgb};
use crate::{LONGEST_SIDE, Picture};

/// What is seen of a photograph in a view, made to the size it is seen at: laid there, it gives what
/// [`Picture::with_reference`] gives.
pub struct Laid {
    /// Where its top left corner is in the view.
    pub at: [u32; 2],
    pub picture: Picture,
}

impl Laid {
    /// In a view of this size, in pixels. None when nothing of it is seen.
    pub fn of(photo: &Photo, area: &Area, (width, height): (u32, u32)) -> Option<Self> {
        let [across, down] = Side::both(area);
        let [columns, rows] = [across.seen(width), down.seen(height)];
        if columns.is_empty() || rows.is_empty() {
            return None;
        }
        let size = [&columns, &rows].map(|seen| (seen.end - seen.start) as u32);
        let mut picture = Picture {
            width: size[0],
            height: size[1],
            rgba: vec![0; size[0] as usize * size[1] as usize * 4],
        };
        picture.put(
            photo,
            across.seen_from(columns.start),
            down.seen_from(rows.start),
            1.0,
        );
        Some(Self {
            at: [columns.start, rows.start].map(|start| start as u32),
            picture,
        })
    }
}

impl Picture {
    /// This one with a photograph, as a reference places it. Beside, the whole is wider: this one is
    /// at its left, as it was, and the photograph at its right as high as it, unless it is then wider
    /// than a render may be. Over, the size stays, and what is out of it is cut.
    pub fn with_reference(&self, photo: &Photo, placed: &Placed) -> Self {
        let mut whole = self.clone();
        let view = [f64::from(self.width), f64::from(self.height)];
        let ratio = f64::from(photo.width) / f64::from(photo.height);
        let room = (view[1] * ratio).min(f64::from(LONGEST_SIDE));
        let [across, down] = Side::both(&placed.area(view, room, ratio));
        let opacity = match placed.way {
            Way::Beside => {
                whole.widen(across.length as u32);
                1.0
            }
            Way::Over => placed.opacity,
        };
        whole.put(photo, across, down, opacity);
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
    /// Across, then down.
    fn both(area: &Area) -> [Self; 2] {
        [0, 1].map(|axis| Self::around(area.middle[axis], area.size[axis]))
    }

    /// The same on an axis that starts there.
    fn seen_from(self, start: i64) -> Self {
        Self {
            start: self.start - start,
            ..self
        }
    }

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
    fn what_is_seen_of_a_picture_is_all_that_is_made() {
        let all = photo(90, 60, |x, y| [(x * 2) as u8, (y * 4) as u8, 90, 255]);
        for (moved, scale) in [([0.0, 0.0], 0.5), ([0.3, -0.4], 1.0), ([0.1, 0.2], 40.0)] {
            let placed = Placed {
                moved,
                scale,
                ..over(1.0)
            };
            let area = placed.area([48.0, 32.0], 0.0, 1.5);
            let laid = Laid::of(&all, &area, (48, 32)).unwrap();
            // However large it is there, no more than the view.
            assert!(laid.picture.width <= 48 && laid.picture.height <= 32);
            let whole = render(48, 32).with_reference(&all, &placed);
            for (x, y) in (0..32).flat_map(|y| (0..48).map(move |x| (x, y))) {
                let [left, top] = laid.at;
                let is_in = |at: u32, start: u32, size: u32| (start..start + size).contains(&at);
                let is_laid =
                    is_in(x, left, laid.picture.width) && is_in(y, top, laid.picture.height);
                let expected = match is_laid {
                    true => at(&laid.picture, x - left, y - top),
                    false => GREY,
                };
                assert_eq!(at(&whole, x, y), expected, "{moved:?} {scale}: {x} {y}");
            }
        }
        let mut far = over(1.0);
        far.moved = [100.0, 0.0];
        assert!(Laid::of(&all, &far.area([48.0, 32.0], 0.0, 1.5), (48, 32)).is_none());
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
