//! The pictures of the disk: from the bytes of a file to pixels, within limits that are known before
//! one is decoded. Those of the models and of the parts, and the photographs of the references.

use std::io::{self, BufRead, Cursor, Read, Seek, SeekFrom};
use std::panic::AssertUnwindSafe;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader};

use crate::solids::grouped;

/// The longest side of a picture, twice what a graphics card takes. A picture of a pixel by a hundred
/// million would need far more memory than its pixels to be made smaller.
const LONGEST: u32 = 65_536;

/// A picture whose size is known and not its pixels.
#[derive(Clone, Copy)]
pub struct Header {
    format: ImageFormat,
    pub width: u32,
    pub height: u32,
    /// Whether it has an alpha: a PNG with a transparent colour has one.
    pub alpha: bool,
}

impl Header {
    /// The bytes of the picture once decoded, for one kind, its levels included.
    pub fn memory(&self) -> u64 {
        memory((self.width, self.height))
    }

    /// The bytes of the picture as it is sent to a graphics card, for one kind, its levels included.
    pub fn on_card(&self) -> u64 {
        on_card((self.width, self.height))
    }
}

/// The same for a picture of this size.
pub fn on_card((mut width, mut height): (u32, u32)) -> u64 {
    let mut bytes = 4 * u64::from(width) * u64::from(height);
    while width > 1 || height > 1 {
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        bytes += 4 * u64::from(width) * u64::from(height);
    }
    bytes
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
    header_of(from, format)
}

fn header_of(from: impl BufRead + Seek, format: ImageFormat) -> Result<Header, String> {
    let size = || -> Result<_, ImageError> {
        let decoder = ImageReader::with_format(from, format).into_decoder()?;
        Ok((decoder.dimensions(), decoder.color_type().has_alpha()))
    };
    // What it holds is only read.
    let ((width, height), alpha) = guarded(AssertUnwindSafe(size))?;
    if width == 0 || height == 0 {
        return Err("it has no pixel".to_owned());
    }
    if width.max(height) > LONGEST {
        return Err(format!(
            "its {} x {} pixels are more than {} on a side",
            grouped(width.into()),
            grouped(height.into()),
            grouped(LONGEST.into())
        ));
    }
    Ok(Header {
        format,
        width,
        height,
        alpha,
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
    Ok(decoded(bytes, header, still_wanted, false)?
        .into_rgba8()
        .into_raw())
}

/// `turned` follows the turn that the file says of itself.
fn decoded(
    bytes: &[u8],
    header: &Header,
    still_wanted: &dyn Fn() -> bool,
    turned: bool,
) -> Result<DynamicImage, String> {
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
        // One that is not understood is no reason to refuse the picture.
        let turn = turned.then(|| decoder.orientation().ok()).flatten();
        let mut picture = DynamicImage::from_decoder(decoder)?;
        picture.apply_orientation(turn.unwrap_or(Orientation::NoTransforms));
        Ok(picture)
    };
    // What it holds is only read.
    guarded(AssertUnwindSafe(decode))
}

/// A picture of a person, upright: a photograph, or a capture from another tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Photo {
    /// How the name of its file ends: `png`, `jpg` or `webp`.
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
    /// 4 bytes a pixel, from the top left corner, row by row.
    pub rgba: Vec<u8>,
}

/// Reads a PNG, a JPEG or a WebP, known by what it holds. The turn that it says of itself is followed,
/// and nothing else of what it tells. `most` is the memory it may take. One that is cut short is
/// refused, also where its decoder would fill the rest with grey.
pub fn photo(bytes: &[u8], most: u64) -> Result<Photo, String> {
    let (bytes, format, kind) = match image::guess_format(bytes) {
        Ok(ImageFormat::Png) => (bytes, ImageFormat::Png, "png"),
        Ok(ImageFormat::Jpeg) if is_whole_jpeg(bytes) => (bytes, ImageFormat::Jpeg, "jpg"),
        Ok(ImageFormat::Jpeg) => return Err(CUT.to_owned()),
        Ok(ImageFormat::WebP) => (still_webp(bytes)?, ImageFormat::WebP, "webp"),
        _ => return Err("it is not a PNG, a JPEG or a WebP".to_owned()),
    };
    let header = header_of(Cursor::new(bytes), format)?;
    if header.memory() > most {
        return Err(format!(
            "its {} x {} pixels are more than the memory allowed",
            grouped(header.width.into()),
            grouped(header.height.into())
        ));
    }
    let picture = decoded(bytes, &header, &|| true, true)?.into_rgba8();
    Ok(Photo {
        kind,
        width: picture.width(),
        height: picture.height(),
        rgba: picture.into_raw(),
    })
}

const CUT: &str = "it is cut short";

/// Whether the mark of its end comes after what is compressed. A small picture in what a camera writes
/// first has its own.
fn is_whole_jpeg(bytes: &[u8]) -> bool {
    const SCAN: u8 = 0xda;
    let mut at = 2;
    loop {
        match bytes.get(at..at + 4) {
            None => return false,
            // Marks may be filled with more of it.
            Some([0xff, 0xff, ..]) => at += 1,
            Some(&[0xff, mark, high, low]) => {
                at += 2 + usize::from(u16::from_be_bytes([high, low]));
                if mark == SCAN {
                    break;
                }
            }
            // What this is, the decoder says.
            Some(_) => return true,
        }
    }
    // In what is compressed, this byte alone is followed by a zero.
    let scan = bytes.get(at..).unwrap_or_default();
    scan.windows(2).any(|it| it == [0xff, 0xd9])
}

/// A WebP without what follows it, once each of its pieces is there: its decoder asks for the memory
/// that a piece says before it looks for it.
fn still_webp(bytes: &[u8]) -> Result<&[u8], String> {
    let size = |at: usize| -> Option<usize> {
        let size = bytes.get(at + 4..at + 8)?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(size)).ok()
    };
    let whole = size(0).and_then(|size| bytes.get(..size.checked_add(8)?));
    let whole = whole.ok_or(CUT)?;
    let mut at = 12;
    while let Some(name) = whole.get(at..at + 4) {
        if name == b"ANIM" || name == b"ANMF" {
            return Err("it moves, and only still pictures are read".to_owned());
        }
        let end = size(at).and_then(|size| size.checked_add(at + 8));
        let end = end.filter(|end| *end <= whole.len()).ok_or(CUT)?;
        at = end + end % 2;
    }
    Ok(whole)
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

#[cfg(test)]
mod tests {
    use image::codecs::jpeg::JpegEncoder;
    use image::codecs::png::PngEncoder;
    use image::codecs::webp::WebPEncoder;
    use image::{ExtendedColorType, ImageEncoder};

    use super::*;

    const MOST: u64 = 1 << 20;
    const LEFT: [u8; 3] = [250, 10, 10];
    const RIGHT: [u8; 3] = [10, 10, 250];

    /// 32 x 16 pixels, half of a colour and half of another, with what a camera says of its turn.
    fn encoded(format: ImageFormat, turn: Option<u16>) -> Vec<u8> {
        let side = |x: u32| if x < 16 { LEFT } else { RIGHT };
        let rgb: Vec<u8> = (0..32 * 16).flat_map(|at| side(at % 32)).collect();
        let mut bytes = Vec::new();
        let said = turn.map(exif);
        let kind = ExtendedColorType::Rgb8;
        fn write(
            mut encoder: impl ImageEncoder,
            said: Option<Vec<u8>>,
            rgb: &[u8],
            kind: ExtendedColorType,
        ) {
            if let Some(said) = said {
                encoder.set_exif_metadata(said).unwrap();
            }
            encoder.write_image(rgb, 32, 16, kind).unwrap();
        }
        match format {
            ImageFormat::Png => write(PngEncoder::new(&mut bytes), said, &rgb, kind),
            ImageFormat::Jpeg => {
                let encoder = JpegEncoder::new_with_quality(&mut bytes, 100);
                write(encoder, said, &rgb, kind);
            }
            _ => write(WebPEncoder::new_lossless(&mut bytes), said, &rgb, kind),
        }
        bytes
    }

    /// One entry: the orientation.
    fn exif(turn: u16) -> Vec<u8> {
        let mut said = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        said.extend(turn.to_le_bytes());
        said.extend([0; 6]);
        said
    }

    fn at(photo: &Photo, x: u32, y: u32) -> [u8; 3] {
        let at = (y * photo.width + x) as usize * 4;
        [photo.rgba[at], photo.rgba[at + 1], photo.rgba[at + 2]]
    }

    fn near(found: [u8; 3], wanted: [u8; 3]) -> bool {
        let mut both = found.into_iter().zip(wanted);
        both.all(|(a, b)| a.abs_diff(b) <= 8)
    }

    #[test]
    fn a_photograph_is_turned_as_it_says() {
        for (format, kind) in [
            (ImageFormat::Png, "png"),
            (ImageFormat::Jpeg, "jpg"),
            (ImageFormat::WebP, "webp"),
        ] {
            for turn in [None, Some(1), Some(99)] {
                let read = photo(&encoded(format, turn), MOST).unwrap();
                assert_eq!((read.kind, read.width, read.height), (kind, 32, 16));
                let sides = [at(&read, 2, 8), at(&read, 29, 8)];
                assert!(near(sides[0], LEFT) && near(sides[1], RIGHT), "{sides:?}");
            }
            // A phone that was held upright: its left side is the top of the picture.
            let read = photo(&encoded(format, Some(6)), MOST).unwrap();
            assert_eq!((read.width, read.height), (16, 32), "{kind}");
            let sides = [at(&read, 8, 2), at(&read, 8, 29)];
            assert!(near(sides[0], LEFT) && near(sides[1], RIGHT), "{sides:?}");
        }
        // A texture is as its pixels are.
        let bytes = encoded(ImageFormat::Png, Some(6));
        let head = header(&bytes, false).unwrap();
        assert_eq!((head.width, head.height), (32, 16));
        assert_eq!(decode(&bytes, &head).unwrap()[..3], LEFT);
    }

    #[test]
    fn a_photograph_that_is_not_whole_is_refused() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
            let bytes = encoded(format, Some(6));
            for length in 0..bytes.len() - 1 {
                let read = photo(&bytes[..length], MOST);
                // The last bytes of a PNG hold none of its pixels.
                let is_end = format == ImageFormat::Png && length > bytes.len() - 20;
                assert!(read.is_err() || is_end, "{format:?}, {length}");
            }
            // What a tool leaves after it is not looked at.
            let more = [&bytes[..], &[0xff; 40]].concat();
            assert_eq!(photo(&more, MOST), photo(&bytes, MOST), "{format:?}");
            // 32 x 16 pixels take 3 KB with their levels.
            let why = photo(&bytes, 3_000).unwrap_err();
            assert!(why.contains("32 x 16"), "{why}");
        }
        assert!(photo(b"GIF89a and more", MOST).is_err());

        // A piece that says 4 GB is not asked for.
        let mut bytes = encoded(ImageFormat::WebP, Some(6));
        let exif = bytes.windows(4).position(|it| it == b"EXIF").unwrap();
        bytes[exif + 4..exif + 8].fill(0xff);
        assert_eq!(photo(&bytes, MOST).unwrap_err(), CUT);
        let mut bytes = encoded(ImageFormat::WebP, Some(6));
        bytes[exif..exif + 4].copy_from_slice(b"ANMF");
        assert!(photo(&bytes, MOST).unwrap_err().contains("it moves"));
    }
}
