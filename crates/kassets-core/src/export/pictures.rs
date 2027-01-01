//! The pictures of an exported model: those that are read before they are promised, and those that
//! are made. The memory each takes is counted before it is asked for.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use image::codecs::png::PngEncoder;
use image::{
    ColorType, DynamicImage, ImageBuffer, ImageDecoder, ImageError, ImageFormat, ImageReader,
};

use crate::changes::Tint;
use crate::solids::grouped;

/// The longest side of a picture: the one of the renderer.
const LONGEST: u32 = 65_536;

/// Decodes a PNG, a JPEG or a TGA, those Kassets draws. A TGA is only known by its name.
///
/// `as_colors` is the form it is wanted in, to be written again in that form: `left` is what all that
/// takes at the most. Without it the picture is as the file has it.
pub(super) fn decoded(
    bytes: &[u8],
    is_tga: bool,
    as_colors: Option<ColorType>,
    left: u64,
) -> Result<DynamicImage, String> {
    let format = format_of(bytes, is_tga)?;
    let read = || -> Result<Result<DynamicImage, String>, ImageError> {
        let mut decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder()?;
        let (width, height) = decoder.dimensions();
        if width == 0 || height == 0 {
            return Ok(Err("it has no pixel".to_owned()));
        }
        let pixels = u64::from(width) * u64::from(height);
        let mut memory = decoder.total_bytes();
        if let Some(wanted) = as_colors {
            let made = pixels.saturating_mul(u64::from(wanted.bytes_per_pixel()));
            // The file that is written is not longer, but for a few bytes a line.
            let file = made.saturating_add(u64::from(height) * 16);
            let is_another = decoder.color_type() != wanted;
            memory = memory
                .saturating_add(if is_another { made } else { 0 })
                .saturating_add(file);
        }
        if width.max(height) > LONGEST || memory > left {
            return Ok(Err(format!(
                "its {} x {} pixels are more than the memory allowed",
                grouped(width.into()),
                grouped(height.into())
            )));
        }
        // What the decoder needs besides stays in proportion.
        let mut limits = image::Limits::no_limits();
        limits.max_alloc = Some(decoder.total_bytes().saturating_mul(2) + (64 << 20));
        decoder.set_limits(limits)?;
        DynamicImage::from_decoder(decoder).map(Ok)
    };
    guarded(read)
}

/// What a PNG, a JPEG or a TGA holds, before it is decoded: its pixels across and down, the bytes
/// its decoder gives, and in which colours.
pub(super) fn measured(bytes: &[u8], is_tga: bool) -> Result<(u32, u32, u64, ColorType), String> {
    let format = format_of(bytes, is_tga)?;
    guarded(|| {
        let decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder()?;
        let (width, height) = decoder.dimensions();
        Ok(Ok((
            width,
            height,
            decoder.total_bytes(),
            decoder.color_type(),
        )))
    })
}

fn format_of(bytes: &[u8], is_tga: bool) -> Result<ImageFormat, String> {
    let format = match image::guess_format(bytes) {
        Ok(format) => format,
        Err(_) if is_tga => ImageFormat::Tga,
        Err(_) => return Err("it is not a PNG, a JPEG or a TGA".to_owned()),
    };
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Tga
    ) {
        return Err("only PNG, JPEG and TGA are read".to_owned());
    }
    Ok(format)
}

/// A decoder that fails on a hostile file takes the picture with it, and nothing else.
fn guarded<T>(read: impl FnOnce() -> Result<Result<T, String>, ImageError>) -> Result<T, String> {
    match catch_unwind(AssertUnwindSafe(read)) {
        Err(_) => Err("its decoder failed".to_owned()),
        Ok(Err(error)) => {
            // What the decoder says may hold text of the file.
            let said: String = error.to_string().chars().take(200).collect();
            Err(said.replace(|c: char| c.is_control(), " "))
        }
        Ok(Ok(read)) => read,
    }
}

/// The picture under a tint, as a PNG: each place is the tint, multiplied by how light the picture
/// is there and divided by how light it is on the average. The same as `tinted` in `material.wgsl`.
///
/// With `opacity`, what is transparent does not count, and stays so. Ok(None) for a picture that is
/// all black: the tint is then the colour.
pub(super) fn tinted(
    bytes: &[u8],
    is_tga: bool,
    tint: Tint,
    opacity: bool,
    left: u64,
) -> Result<Option<Vec<u8>>, String> {
    let kind = if opacity {
        ColorType::Rgba8
    } else {
        ColorType::Rgb8
    };
    let picture = decoded(bytes, is_tga, Some(kind), left)?;
    let (width, height) = (picture.width(), picture.height());
    let made = if opacity {
        let mut pixels = picture.into_rgba8().into_raw();
        let is_made = tint_all::<4>(&mut pixels, tint);
        is_made.then(|| {
            let made = ImageBuffer::from_raw(width, height, pixels);
            DynamicImage::ImageRgba8(made.expect("it has the size of before"))
        })
    } else {
        let mut pixels = picture.into_rgb8().into_raw();
        let is_made = tint_all::<3>(&mut pixels, tint);
        is_made.then(|| {
            let made = ImageBuffer::from_raw(width, height, pixels);
            DynamicImage::ImageRgb8(made.expect("it has the size of before"))
        })
    };
    let Some(made) = made else { return Ok(None) };
    let mut file = Vec::new();
    made.write_with_encoder(PngEncoder::new(&mut file))
        .map_err(|error| error.to_string())?;
    Ok(Some(file))
}

/// Colours of three bytes, or of four with the opacity. False when there is no light in them.
fn tint_all<const N: usize>(pixels: &mut [u8], tint: Tint) -> bool {
    let light: [f32; 256] = std::array::from_fn(|byte| Tint([byte as u8, 0, 0]).linear().x);
    let lightness = |pixel: &[u8; N]| {
        let [r, g, b] = [0, 1, 2].map(|channel| light[usize::from(pixel[channel])]);
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    let (pixels, _) = pixels.as_chunks_mut::<N>();
    let (mut sum, mut there) = (0.0_f64, 0.0_f64);
    for pixel in pixels.iter() {
        let share = pixel.get(3).map_or(1.0, |&alpha| f64::from(alpha));
        sum += f64::from(lightness(pixel)) * share;
        there += share;
    }
    let mean = (sum / there) as f32;
    // Nothing is there, or it is all black.
    if mean.is_nan() || mean <= 0.0 {
        return false;
    }
    // The byte of each light, finer than what a byte tells apart.
    const STEPS: usize = 1 << 16;
    let shown: Vec<u8> = (0..=STEPS)
        .map(|step| {
            let light = step as f32 / STEPS as f32;
            let tint = Tint::of_linear(glam::Vec3::splat(light));
            tint.expect("it is between 0 and 1").0[0]
        })
        .collect();
    let tint = tint.linear().to_array();
    for pixel in pixels {
        let much = lightness(pixel) / mean;
        for channel in 0..3 {
            let light = (tint[channel] * much).min(1.0);
            pixel[channel] = shown[(light * STEPS as f32).round() as usize];
        }
    }
    true
}

/// The mean of one channel of a picture, from 0 to 1, and whether it is the same everywhere.
pub(super) fn mean(
    bytes: &[u8],
    is_tga: bool,
    channel: usize,
    left: u64,
) -> Result<(f32, bool), String> {
    let picture = decoded(bytes, is_tga, Some(ColorType::Rgba8), left)?.into_rgba8();
    let values = || picture.pixels().map(|pixel| pixel.0[channel]);
    let sum: u64 = values().map(u64::from).sum();
    let count = u64::from(picture.width()) * u64::from(picture.height());
    let first = values().next();
    let is_flat = values().all(|value| Some(value) == first);
    Ok(((sum as f64 / count as f64 / 255.0) as f32, is_flat))
}
