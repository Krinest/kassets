//! The pictures of a model: from the bytes of a file to pixels and their smaller levels.

use std::io::{self, BufRead, Cursor, Read, Seek, SeekFrom};
use std::panic::AssertUnwindSafe;

use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader};

/// The longest side of a picture, twice what a graphics card takes. A picture of a pixel by a hundred
/// million would need far more memory than its pixels to be made smaller.
const LONGEST: u32 = 65_536;

/// What the pixels of a picture stand for, which decides how several of them become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Numbers.
    Plain,
    /// Colours in sRGB.
    Color,
    /// Colours in sRGB, and how much of them is there: what is not there does not count.
    ColorAndOpacity,
}

/// A picture and its smaller levels, 4 bytes a pixel, from the largest to the one of a pixel.
#[derive(Clone, Debug)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub kind: Kind,
    pub levels: Vec<Vec<u8>>,
}

/// A picture whose size is known and not its pixels.
#[derive(Clone, Copy)]
pub struct Header {
    format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

impl Header {
    /// The bytes of the picture once decoded, for one kind, its levels included.
    pub fn memory(&self) -> u64 {
        memory((self.width, self.height))
    }

    /// The bytes of the [`levels`](Pixels::levels) it is sent to the card as, for one kind.
    pub fn on_card(&self) -> u64 {
        let (mut width, mut height) = (self.width, self.height);
        let mut bytes = 4 * u64::from(width) * u64::from(height);
        while width > 1 || height > 1 {
            (width, height) = ((width / 2).max(1), (height / 2).max(1));
            bytes += 4 * u64::from(width) * u64::from(height);
        }
        bytes
    }
}

/// The same for a picture of this size.
pub fn memory((width, height): (u32, u32)) -> u64 {
    (u64::from(width) * u64::from(height)).saturating_mul(6)
}

/// Reads the size of a PNG, a JPEG or a TGA. A TGA is only known by its name.
pub fn header(bytes: &[u8], named_tga: bool) -> Result<Header, String> {
    header_in(Cursor::new(bytes), named_tga)
}

/// The same from a file that is not read whole.
pub fn header_in(mut from: impl BufRead + Seek, named_tga: bool) -> Result<Header, String> {
    /// What the known formats begin with is shorter.
    const START: u64 = 64;
    let mut start = Vec::new();
    let read = from.by_ref().take(START).read_to_end(&mut start);
    read.and_then(|_| from.rewind())
        .map_err(|error| format!("it cannot be read: {error}"))?;
    let format = match image::guess_format(&start) {
        Ok(format) => format,
        Err(_) if named_tga => ImageFormat::Tga,
        Err(_) => return Err("it is not a PNG, a JPEG or a TGA".to_owned()),
    };
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Tga
    ) {
        let name = format.extensions_str().first().unwrap_or(&"");
        return Err(format!(
            "this kind of picture is not read ({name}), only PNG, JPEG and TGA are"
        ));
    }
    let size = || ImageReader::with_format(from, format).into_dimensions();
    // What it holds is only read.
    let (width, height) = guarded(AssertUnwindSafe(size))?;
    if width == 0 || height == 0 {
        return Err("it has no pixel".to_owned());
    }
    if width.max(height) > LONGEST {
        return Err(format!(
            "its {width} x {height} pixels are more than {LONGEST} on a side"
        ));
    }
    Ok(Header {
        format,
        width,
        height,
    })
}

/// Decodes a picture, 4 bytes a pixel.
pub fn decode(bytes: &[u8], header: &Header) -> Result<Vec<u8>, String> {
    decode_while(bytes, header, &|| true)
}

/// The same, given up with an error once it is not wanted any more: half way for a PNG or a TGA, and
/// not for a JPEG, whose decoder takes the whole file first.
pub fn decode_while(
    bytes: &[u8],
    header: &Header,
    still_wanted: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let decode = || -> Result<DynamicImage, ImageError> {
        let bytes = Wanted {
            bytes: Cursor::new(bytes),
            still_wanted,
        };
        let mut decoder = ImageReader::with_format(bytes, header.format).into_decoder()?;
        // The size was accepted: what the decoder needs besides stays in proportion.
        let mut limits = image::Limits::no_limits();
        limits.max_alloc = Some(decoder.total_bytes().saturating_mul(2) + (64 << 20));
        decoder.set_limits(limits)?;
        DynamicImage::from_decoder(decoder)
    };
    // What it holds is only read.
    let decoded = guarded(AssertUnwindSafe(decode))?;
    Ok(decoded.into_rgba8().into_raw())
}

/// The bytes of a file, given a few at a time for as long as they are wanted.
struct Wanted<'a> {
    bytes: Cursor<&'a [u8]>,
    still_wanted: &'a dyn Fn() -> bool,
}

impl Wanted<'_> {
    /// The most that is given at once.
    const SOME: usize = 64 << 10;

    fn check(&self) -> io::Result<()> {
        let no_more = || io::Error::other("it is not wanted any more");
        (self.still_wanted)().then_some(()).ok_or_else(no_more)
    }
}

impl BufRead for Wanted<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.check()?;
        let left = self.bytes.fill_buf()?;
        Ok(&left[..left.len().min(Self::SOME)])
    }

    fn consume(&mut self, count: usize) {
        self.bytes.consume(count);
    }
}

impl Read for Wanted<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.check()?;
        let some = into.len().min(Self::SOME);
        self.bytes.read(&mut into[..some])
    }
}

impl Seek for Wanted<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.bytes.seek(to)
    }
}

/// A decoder that fails on a hostile file takes the picture with it, not the window.
fn guarded<T>(
    read: impl FnOnce() -> Result<T, ImageError> + std::panic::UnwindSafe,
) -> Result<T, String> {
    std::panic::catch_unwind(read)
        .map_err(|_| "its decoder failed".to_owned())?
        .map_err(|error| reason(&error))
}

fn reason(error: &ImageError) -> String {
    // What the decoder says may hold text of the file.
    let reason: String = error.to_string().chars().take(200).collect();
    reason.replace(|c: char| c.is_control(), " ")
}

impl Pixels {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>, kind: Kind) -> Self {
        let made = Self::made_while(width, height, rgba, kind, &|| true);
        made.expect("it is always wanted")
    }

    /// The same, or None once it is not wanted any more.
    pub fn made_while(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        kind: Kind,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Self> {
        let mut levels = vec![rgba];
        let (mut w, mut h) = (width as usize, height as usize);
        while w > 1 || h > 1 {
            if !still_wanted() {
                return None;
            }
            let largest = &levels[levels.len() - 1];
            let next = half(largest, w, h, kind);
            levels.push(next);
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        Some(Self {
            width,
            height,
            kind,
            levels,
        })
    }

    /// For numbers kept in a texture of colours: the card gives them back as they are here.
    pub fn into_colors(mut self) -> Self {
        let codes: [u8; 256] =
            std::array::from_fn(|byte| (to_srgb(byte as f32 / 255.0) * 255.0).round() as u8);
        for level in &mut self.levels {
            for [numbers @ .., _] in level.as_chunks_mut::<4>().0 {
                *numbers = numbers.map(|byte| codes[usize::from(byte)]);
            }
        }
        self.kind = Kind::Color;
        self
    }

    /// A picture of one colour.
    pub fn flat(rgba: [u8; 4]) -> Self {
        Self::new(1, 1, rgba.to_vec(), Kind::Plain)
    }

    /// What stands for a picture that cannot be shown: a grey checker.
    pub fn checker() -> Self {
        const SIDE: u32 = 256;
        const SQUARE: u32 = SIDE / 8;
        let grey = |at: u32| {
            let odd = (at % SIDE / SQUARE + at / SIDE / SQUARE) % 2 == 1;
            if odd { 176 } else { 112 }
        };
        let pixels = (0..SIDE * SIDE).flat_map(|at| [grey(at), grey(at), grey(at), 255]);
        Self::new(SIDE, SIDE, pixels.collect(), Kind::Color)
    }

    /// The first level whose sides are no longer than this.
    pub fn first_level(&self, longest: u32) -> usize {
        let fits = |level: &usize| self.size(*level).0.max(self.size(*level).1) <= longest;
        (0..self.levels.len()).find(fits).unwrap_or(0)
    }

    /// Without the levels that have a longer side than this.
    pub fn no_longer_than(mut self, longest: u32) -> Self {
        let first = self.first_level(longest);
        (self.width, self.height) = self.size(first);
        self.levels.drain(..first);
        self
    }

    /// How light its colours are on the average, from 0 to 1 and as light. What is not there does not
    /// count. It is told from a small level, whose pixels are means already.
    pub fn lightness(&self) -> f32 {
        const SIDE: u32 = 64;
        let light = to_light();
        let (mut sum, mut seen) = (0.0, 0.0);
        for [r, g, b, alpha] in self.levels[self.first_level(SIDE)].as_chunks::<4>().0 {
            let [r, g, b] = [r, g, b].map(|byte| light[usize::from(*byte)]);
            let there = match self.kind {
                Kind::ColorAndOpacity => f32::from(*alpha),
                Kind::Plain | Kind::Color => 1.0,
            };
            // The same as in `material.wgsl`.
            sum += (r * 0.2126 + g * 0.7152 + b * 0.0722) * there;
            seen += there;
        }
        if seen > 0.0 { sum / seen } else { 0.0 }
    }

    pub fn size(&self, level: usize) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }
}

/// The first of the smaller levels of a picture whose sides are no longer than this, or the picture
/// itself, with its size. Only the two that are worked on are held. None once it is not wanted any
/// more.
pub fn reduced(
    (mut width, mut height): (u32, u32),
    mut rgba: Vec<u8>,
    kind: Kind,
    longest: u32,
    still_wanted: &dyn Fn() -> bool,
) -> Option<((u32, u32), Vec<u8>)> {
    while width.max(height) > longest.max(1) {
        if !still_wanted() {
            return None;
        }
        rgba = half(&rgba, width as usize, height as usize, kind);
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
    }
    Some(((width, height), rgba))
}

/// A picture with more pixels, mixed from those of a smaller one that goes on past its sides. None
/// once it is not wanted any more.
pub fn enlarged(
    rgba: &[u8],
    (width, height): (u32, u32),
    (wide, high): (u32, u32),
    still_wanted: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    // For each new pixel of a line, the two that are mixed and how much of the second there is.
    let places = |from: u32, to: u32| -> Vec<(usize, usize, f32)> {
        let place = |at: u32| {
            let at = (at as f32 + 0.5) * from as f32 / to as f32 - 0.5;
            let low = at.floor();
            let index = |at: f32| (at as i64).rem_euclid(i64::from(from)) as usize;
            (index(low), index(low + 1.0), at - low)
        };
        (0..to).map(place).collect()
    };
    let columns = places(width, wide);
    let mut large = Vec::with_capacity(wide as usize * high as usize * 4);
    for (above, below, down) in places(height, high) {
        if !still_wanted() {
            return None;
        }
        let row = |y: usize| &rgba[y * width as usize * 4..][..width as usize * 4];
        let (above, below) = (row(above), row(below));
        for &(left, right, along) in &columns {
            for channel in 0..4 {
                let mix = |row: &[u8]| {
                    let [a, b] = [left, right].map(|x| f32::from(row[x * 4 + channel]));
                    a + (b - a) * along
                };
                let (a, b) = (mix(above), mix(below));
                large.push((a + (b - a) * down).round() as u8);
            }
        }
    }
    Some(large)
}

/// The next level: each pixel is what it covers of the one before, whatever its size.
fn half(from: &[u8], width: usize, height: usize, kind: Kind) -> Vec<u8> {
    let columns = shares(width);
    let rows = shares(height);
    let light = to_light();
    let color = kind != Kind::Plain;
    let mut next = Vec::with_capacity(columns.len() * rows.len() * 4);
    for row in &rows {
        for column in &columns {
            let (mut sum, mut seen, mut plain) = ([0.0_f32; 3], 0.0_f32, [0.0_f32; 3]);
            for &(y, high) in row {
                for &(x, wide) in column {
                    let at = (y * width + x) * 4;
                    let share = high * wide;
                    let there = f32::from(from[at + 3]) * share;
                    seen += there;
                    for channel in 0..3 {
                        let byte = from[at + channel];
                        let value = if color {
                            light[usize::from(byte)]
                        } else {
                            f32::from(byte)
                        };
                        plain[channel] += value * share;
                        sum[channel] += value * there;
                    }
                }
            }
            // Where nothing is there at all, its colour is kept: it is what the edges fade to.
            let mean = if kind == Kind::ColorAndOpacity && seen > 0.0 {
                sum.map(|value| value / seen)
            } else {
                plain
            };
            next.extend(mean.map(|value| {
                let value = if color { to_srgb(value) * 255.0 } else { value };
                value.round() as u8
            }));
            next.push(seen.round() as u8);
        }
    }
    next
}

/// For each pixel of the next level, the ones it covers and how much of it each makes.
fn shares(length: usize) -> Vec<Vec<(usize, f32)>> {
    let next = (length / 2).max(1);
    // Counted in parts of a pixel, so that nothing is lost: a pixel is `next` parts wide.
    let share = |index: usize| {
        let (start, end) = (index * length, (index + 1) * length);
        (start / next..end.div_ceil(next))
            .map(|at| {
                let covered = end.min((at + 1) * next) - start.max(at * next);
                (at, covered as f32 / length as f32)
            })
            .collect()
    };
    (0..next).map(share).collect()
}

fn to_light() -> [f32; 256] {
    std::array::from_fn(|byte| {
        let value = byte as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn to_srgb(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(rgba).unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn a_picture_of_any_size_goes_down_to_one_pixel_of_its_mean() {
        // A ramp from left to right: every level has the same mean.
        for (width, height) in [(8, 8), (7, 5), (1, 9), (13, 1), (1, 1)] {
            let ramp = (0..height).flat_map(|_| 0..width);
            let rgba = ramp.flat_map(|x| [(x * 10) as u8, 200, 0, 255]).collect();
            let pixels = Pixels::new(width, height, rgba, Kind::Plain);
            let last = pixels.levels.last().unwrap();
            assert_eq!(last.len(), 4);
            let mean = (width - 1) as f32 * 5.0;
            assert!(
                (f32::from(last[0]) - mean).abs() <= 1.5,
                "{width}: {last:?}"
            );
            assert_eq!(last[1..], [200, 0, 255]);
            for (level, bytes) in pixels.levels.iter().enumerate() {
                let (w, h) = pixels.size(level);
                assert_eq!(bytes.len(), (w * h * 4) as usize);
            }
        }
    }

    #[test]
    fn colours_are_mixed_as_light() {
        let rgba = vec![0, 0, 0, 255, 255, 255, 255, 255];
        let mixed = Pixels::new(2, 1, rgba.clone(), Kind::Color);
        assert_eq!(mixed.levels[1], [188, 188, 188, 255]);
        let mixed = Pixels::new(2, 1, rgba, Kind::Plain);
        assert_eq!(mixed.levels[1], [128, 128, 128, 255]);
    }

    #[test]
    fn the_lightness_of_a_picture_is_the_mean_of_its_light() {
        let near = |pixels: &Pixels, wanted: f32| {
            let lightness = pixels.lightness();
            assert!(
                (lightness - wanted).abs() < 0.004,
                "{lightness}, not {wanted}"
            );
        };
        let half = vec![0, 0, 0, 255, 255, 255, 255, 255];
        near(&Pixels::new(2, 1, half, Kind::Color), 0.5);
        // Told from a smaller level, and as light: a grey of 128 is far from a half.
        let grey = vec![128; 256 * 128 * 4];
        near(&Pixels::new(256, 128, grey, Kind::Color), 0.2159);
        let hole = vec![255, 255, 255, 255, 0, 0, 0, 0];
        near(&Pixels::new(2, 1, hole.clone(), Kind::ColorAndOpacity), 1.0);
        near(&Pixels::new(2, 1, hole, Kind::Color), 0.5);
        let nothing = Pixels::new(1, 1, vec![255, 255, 255, 0], Kind::ColorAndOpacity);
        near(&nothing, 0.0);
    }

    #[test]
    fn what_is_not_there_does_not_colour_the_edges() {
        let rgba = vec![200, 30, 30, 255, 0, 0, 0, 0];
        let mixed = Pixels::new(2, 1, rgba, Kind::ColorAndOpacity);
        assert_eq!(mixed.levels[1], [200, 30, 30, 128]);
    }

    #[test]
    fn a_picture_too_large_for_the_device_starts_at_a_smaller_level() {
        let pixels = Pixels::new(64, 16, vec![9; 64 * 16 * 4], Kind::Plain);
        assert_eq!(pixels.first_level(64), 0);
        assert_eq!(pixels.first_level(63), 1);
        assert_eq!(pixels.first_level(10), 3);
        assert_eq!(pixels.size(3), (8, 2));

        let smaller = pixels.clone().no_longer_than(10);
        assert_eq!((smaller.width, smaller.height), (8, 2));
        assert_eq!(smaller.levels, pixels.levels[3..]);
        assert_eq!(smaller.no_longer_than(64).levels, pixels.levels[3..]);
    }

    #[test]
    fn a_picture_made_smaller_is_one_of_its_levels() {
        let rgba: Vec<u8> = (0..40 * 12 * 4).map(|at| (at * 7) as u8).collect();
        let pixels = Pixels::new(40, 12, rgba.clone(), Kind::Color);
        for (longest, level) in [(40, 0), (39, 1), (10, 2), (3, 4)] {
            let (size, made) =
                reduced((40, 12), rgba.clone(), Kind::Color, longest, &|| true).unwrap();
            assert_eq!(size, pixels.size(level));
            assert_eq!(made, pixels.levels[level]);
        }
        assert!(reduced((40, 12), rgba, Kind::Color, 10, &|| false).is_none());
    }

    #[test]
    fn a_picture_made_larger_goes_on_past_its_sides() {
        let grey = |value: u8| [value, value, value, 255];
        let small = [grey(0), grey(200)].concat();
        let large = enlarged(&small, (2, 1), (4, 2), &|| true).unwrap();
        // The first pixel is mixed with the last one.
        let row = [grey(50), grey(50), grey(150), grey(150)].concat();
        assert_eq!(large, [row.clone(), row].concat());
        assert_eq!(enlarged(&small, (2, 1), (2, 1), &|| true).unwrap(), small);
        assert!(enlarged(&small, (2, 1), (4, 2), &|| false).is_none());
    }

    #[test]
    fn numbers_come_back_from_a_texture_of_colours() {
        let numbers: Vec<u8> = (0..=255).flat_map(|n| [n, n, n, n]).collect();
        let kept = Pixels::new(256, 1, numbers, Kind::Plain).into_colors();
        let light = to_light();
        for (number, pixel) in kept.levels[0].as_chunks::<4>().0.iter().enumerate() {
            let read = light[usize::from(pixel[0])] * 255.0;
            // A little coarser than a byte.
            assert!((read - number as f32).abs() < 1.2, "{number}: {read}");
            assert_eq!(usize::from(pixel[3]), number);
        }
    }

    #[test]
    fn a_picture_is_read_and_a_cut_one_says_so() {
        let rgba: Vec<u8> = (0..4 * 4 * 4).map(|v| v as u8).collect();
        let bytes = png(4, 4, &rgba);
        let head = header(&bytes, false).unwrap();
        assert_eq!((head.width, head.height), (4, 4));
        assert_eq!(decode(&bytes, &head).unwrap(), rgba);
        assert!(decode(&bytes[..bytes.len() - 30], &head).is_err());
        assert!(header(&bytes[..10], false).is_err());
        assert!(header(b"GIF89a and more", false).is_err());
        assert!(header(b"no picture", false).is_err());
    }

    #[test]
    fn a_tga_is_known_by_its_name() {
        // One pixel of 24 bits, blue first.
        let mut bytes = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0];
        bytes.extend([10, 20, 30]);
        let head = header(&bytes, true).unwrap();
        assert_eq!(decode(&bytes, &head).unwrap(), [30, 20, 10, 255]);
        assert!(header(&bytes, false).is_err());
    }
}
