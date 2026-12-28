//! What makes two pictures the same, and what is left behind when they are not.

use std::{fmt, fs, io, path::Path, path::PathBuf};

use kassets_render::Picture;

/// A pixel has changed when one of its channels moved by more than this.
pub const LEVEL: u8 = 2;
/// A picture is refused when more pixels than this have changed.
pub const PIXELS: usize = 16;

const STEPS: [u8; 4] = [1, 2, 4, 8];

/// How far two pictures of the same size are from each other. The difference of a pixel is that of
/// its channel that moved the most.
#[derive(Debug)]
pub struct Difference {
    pub largest: u8,
    /// How many pixels are above each of `STEPS`.
    pub above: [usize; 4],
    /// How many have changed, and the corners of the box that holds them.
    pub changed: usize,
    pub around: Option<[(u32, u32); 2]>,
}

impl Difference {
    /// Nothing when the sizes are not the same.
    pub fn between(expected: &Picture, obtained: &Picture) -> Option<Self> {
        if (expected.width, expected.height) != (obtained.width, obtained.height) {
            return None;
        }
        let mut difference = Self {
            largest: 0,
            above: [0; 4],
            changed: 0,
            around: None,
        };
        for (index, moved) in moves(expected, obtained).enumerate() {
            difference.largest = difference.largest.max(moved);
            for (count, step) in difference.above.iter_mut().zip(STEPS) {
                *count += usize::from(moved > step);
            }
            if moved > LEVEL {
                difference.changed += 1;
                let at = (index as u32 % expected.width, index as u32 / expected.width);
                let [low, high] = difference.around.unwrap_or([at, at]);
                difference.around = Some([
                    (low.0.min(at.0), low.1.min(at.1)),
                    (high.0.max(at.0), high.1.max(at.1)),
                ]);
            }
        }
        Some(difference)
    }

    pub fn is_tolerated(&self) -> bool {
        self.changed <= PIXELS
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "largest {}; pixels above", self.largest)?;
        for (count, step) in self.above.iter().zip(STEPS) {
            write!(f, " {step}: {count},")?;
        }
        match self.around {
            Some([low, high]) => write!(f, " changed between {low:?} and {high:?}"),
            None => f.write_str(" none changed"),
        }
    }
}

/// Compares with `kept/<name>.png` of the renderer. When it is refused, the picture obtained and the difference are
/// written in `target/image-tests/`.
pub fn assert_looks_like_the_kept(name: &str, obtained: &Picture) {
    let kept = kept(name);
    let found = match &kept {
        Ok(kept) => Difference::between(kept, obtained),
        Err(_) => None,
    };
    if let Some(difference) = &found {
        println!("{name}, against the kept picture: {difference}");
        if difference.is_tolerated() {
            return;
        }
    }
    let folder = crate_folder().join("../../target/image-tests");
    fs::create_dir_all(&folder).unwrap();
    write(&folder.join(format!("{name}-obtained.png")), obtained);
    let reason = match (kept, found) {
        (Err(error), _) => format!("no kept picture ({error})"),
        (Ok(kept), None) => format!("the kept picture is {} x {}", kept.width, kept.height),
        (Ok(kept), Some(difference)) => {
            let map = map(&kept, obtained);
            write(&folder.join(format!("{name}-difference.png")), &map);
            difference.to_string()
        }
    };
    panic!("{name} is refused: {reason}; see target/image-tests/{name}-*.png");
}

pub fn kept(name: &str) -> io::Result<Picture> {
    // Through the folder above: the tests of the command share this file and these pictures.
    let folder = crate_folder().join("../kassets-render/tests/images/kept");
    read(&folder.join(format!("{name}.png")))
}

/// Given by cargo when the tests run, so that a binary built elsewhere can be told.
fn crate_folder() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR is the folder of the crate")
        .into()
}

fn moves(a: &Picture, b: &Picture) -> impl Iterator<Item = u8> {
    let (a, b) = (a.rgba.as_chunks::<4>().0, b.rgba.as_chunks::<4>().0);
    a.iter()
        .zip(b)
        .map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap())
}

/// Black where nothing moved. A difference of 1 is made visible.
pub fn map(expected: &Picture, obtained: &Picture) -> Picture {
    let grey = |moved: u8| {
        if moved == 0 {
            0
        } else {
            moved.saturating_mul(16).max(48)
        }
    };
    Picture {
        rgba: moves(expected, obtained)
            .flat_map(|moved| [grey(moved), grey(moved), grey(moved), 255])
            .collect(),
        ..*expected
    }
}

pub fn read(path: &Path) -> io::Result<Picture> {
    let mut reader = png::Decoder::new(io::BufReader::new(fs::File::open(path)?)).read_info()?;
    let mut rgba = vec![0; reader.output_buffer_size().expect("a small picture")];
    let info = reader.next_frame(&mut rgba)?;
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{}: a kept picture has 4 channels of 8 bits",
        path.display()
    );
    Ok(Picture {
        width: info.width,
        height: info.height,
        rgba,
    })
}

fn write(path: &Path, picture: &Picture) {
    let file = io::BufWriter::new(fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&picture.rgba).unwrap();
    writer.finish().unwrap();
}

#[test]
fn a_difference_says_how_far_and_where() {
    let black = Picture {
        width: 8,
        height: 4,
        rgba: vec![0; 8 * 4 * 4],
    };
    let mut other = black.clone();
    let mut set = |x: usize, y: usize, channel: usize, value| {
        other.rgba[(y * 8 + x) * 4 + channel] = value;
    };
    set(0, 0, 0, 2);
    set(2, 1, 1, 3);
    set(5, 3, 3, 9);
    let difference = Difference::between(&black, &other).unwrap();
    assert_eq!(difference.largest, 9);
    assert_eq!(difference.above, [3, 2, 1, 1]);
    assert_eq!(difference.changed, 2);
    assert_eq!(difference.around, Some([(2, 1), (5, 3)]));
}

#[test]
fn a_picture_of_another_size_is_never_the_same() {
    let picture = |width, height| Picture {
        width,
        height,
        rgba: vec![0; 32],
    };
    assert!(Difference::between(&picture(4, 2), &picture(2, 4)).is_none());
}
