//! The numbers of a glTF file: buffers, views and accessors. Every offset is checked. A file can
//! ask for far more memory than its own size, so what is unpacked is counted first.

use std::borrow::Cow;

use base64::Engine;
use base64::engine::general_purpose::STANDARD_PAD_INDIFFERENT;
use percent_encoding::percent_decode_str;

use super::json::{Accessor, Root};
use crate::report::{Problem, ReadErrorKind, quoted};

/// Why something of the file is not there.
pub enum Fail {
    /// Its data is compressed in a way that is not read.
    Compressed,
    Wrong(Problem),
}

impl From<Problem> for Fail {
    fn from(problem: Problem) -> Self {
        Self::Wrong(problem)
    }
}

/// What is left of the memory a model may take.
pub struct Memory {
    pub left: u64,
}

impl Memory {
    pub fn take(&mut self, place: &str, count: usize, size: usize) -> Result<(), Problem> {
        let bytes = (count as u64).checked_mul(size as u64);
        match bytes.and_then(|bytes| self.left.checked_sub(bytes)) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(Problem::new(
                ReadErrorKind::TooLarge,
                place,
                "the model needs more memory than allowed",
            )),
        }
    }
}

pub struct Data<'a> {
    pub root: &'a Root,
    /// None when the file says that the data is not there: it is compressed elsewhere.
    pub buffers: Vec<Option<Cow<'a, [u8]>>>,
    pub memory: Memory,
}

impl Data<'_> {
    /// Triples or pairs of numbers, turned to floats whatever they are stored as.
    pub fn floats<const N: usize>(
        &mut self,
        index: usize,
        kind: &str,
        place: &str,
    ) -> Result<Vec<[f32; N]>, Fail> {
        self.read(index, kind, place, Component::float)
    }

    /// The indices of the vertices of each corner.
    pub fn indices(&mut self, index: usize, place: &str) -> Result<Vec<u32>, Fail> {
        let known = [Component::U8, Component::U16, Component::U32];
        let accessor = self.accessor(index, place)?;
        if !Component::from_code(accessor.component_type).is_some_and(|c| known.contains(&c)) {
            let what = format!("accessors[{index}] does not hold indices");
            return Err(Problem::damaged(place, what).into());
        }
        let read = self.read::<u32, 1>(index, "SCALAR", place, |c, bytes, _| c.index(bytes))?;
        Ok(read.into_iter().flatten().collect())
    }

    fn accessor(&self, index: usize, place: &str) -> Result<&Accessor, Problem> {
        self.root.accessors.get(index).ok_or_else(|| {
            let what = format!("it uses accessors[{index}], which does not exist");
            Problem::damaged(place, what)
        })
    }

    fn read<T: Copy + Default, const N: usize>(
        &mut self,
        index: usize,
        kind: &str,
        place: &str,
        convert: impl Fn(Component, &[u8], bool) -> T,
    ) -> Result<Vec<[T; N]>, Fail> {
        let root = self.root;
        self.accessor(index, place)?;
        let accessor = &root.accessors[index];
        let wrong = |what: String| Problem::damaged(format!("accessors[{index}]"), what);
        if accessor.kind != kind {
            let found = quoted(&accessor.kind);
            return Err(wrong(format!("{place} needs {kind}, not {found}")).into());
        }
        let component = |code: u32| {
            Component::from_code(code)
                .ok_or_else(|| wrong(format!("{code} is not a type of number")))
        };
        let number = component(accessor.component_type)?;
        let width = number.size() * N;
        let normalized = accessor.normalized;
        let fill = |item: &mut [T; N], bytes: &[u8]| {
            for (value, bytes) in item.iter_mut().zip(bytes.chunks(number.size())) {
                *value = convert(number, bytes, normalized);
            }
        };

        self.memory
            .take(place, accessor.count, size_of::<[T; N]>())?;
        let mut items = vec![[T::default(); N]; accessor.count];
        if let Some(view) = accessor.buffer_view {
            let stride = match root.buffer_views.get(view).and_then(|v| v.byte_stride) {
                Some(stride) if stride < width => {
                    let what = format!("a step of {stride} bytes for items of {width}");
                    return Err(Problem::damaged(format!("bufferViews[{view}]"), what).into());
                }
                Some(stride) => stride,
                None => width,
            };
            let bytes = self.view(view, place)?;
            let bytes = rows(bytes, accessor.byte_offset, stride, width, items.len())
                .ok_or_else(|| wrong(format!("it goes past the end of bufferViews[{view}]")))?;
            for (item, bytes) in items.iter_mut().zip(bytes) {
                fill(item, bytes);
            }
        }

        if let Some(sparse) = &accessor.sparse {
            let count = sparse.count;
            let past = |view: usize| {
                wrong(format!(
                    "its sparse values go past the end of bufferViews[{view}]"
                ))
            };
            let (at, values) = (&sparse.indices, &sparse.values);
            let position = component(at.component_type)?;
            let size = position.size();
            let indices = rows(
                self.view(at.buffer_view, place)?,
                at.byte_offset,
                size,
                size,
                count,
            )
            .ok_or_else(|| past(at.buffer_view))?;
            let view = self.view(values.buffer_view, place)?;
            let values = rows(view, values.byte_offset, width, width, count)
                .ok_or_else(|| past(values.buffer_view))?;
            for (index, bytes) in indices.zip(values) {
                let index = position.index(index);
                let item = items.get_mut(index as usize).ok_or_else(|| {
                    wrong(format!("its sparse index {index} is not one of its items"))
                })?;
                fill(item, bytes);
            }
        }
        Ok(items)
    }

    /// The bytes of a view.
    pub fn view(&self, index: usize, place: &str) -> Result<&[u8], Fail> {
        let Some(view) = self.root.buffer_views.get(index) else {
            let what = format!("it uses bufferViews[{index}], which does not exist");
            return Err(Problem::damaged(place, what).into());
        };
        let here = || format!("bufferViews[{index}]");
        let buffer = match self.buffers.get(view.buffer) {
            Some(Some(buffer)) => buffer,
            Some(None) if view.extensions.is_used() => return Err(Fail::Compressed),
            Some(None) => {
                let what = format!("the data of buffers[{}] is not in the file", view.buffer);
                return Err(Problem::damaged(here(), what).into());
            }
            None => {
                let what = format!("it uses buffers[{}], which does not exist", view.buffer);
                return Err(Problem::damaged(here(), what).into());
            }
        };
        let end = view.byte_offset.checked_add(view.byte_length);
        let bytes = end.and_then(|end| buffer.get(view.byte_offset..end));
        bytes.ok_or_else(|| {
            let what = format!("it goes past the end of buffers[{}]", view.buffer);
            Problem::damaged(here(), what).into()
        })
    }
}

/// `count` items of `width` bytes, one every `stride`, or None when they are not all there.
fn rows(
    bytes: &[u8],
    offset: usize,
    stride: usize,
    width: usize,
    count: usize,
) -> Option<impl Iterator<Item = &[u8]>> {
    let length = match count.checked_sub(1) {
        Some(steps) => steps.checked_mul(stride)?.checked_add(width)?,
        None => 0,
    };
    let bytes = bytes.get(offset..offset.checked_add(length)?)?;
    Some(bytes.chunks(stride).map(move |row| &row[..width]))
}

/// The bytes of a `data:` address. None when it is an address of another kind, or a path.
pub fn data_uri(uri: &str) -> Option<Result<Vec<u8>, &'static str>> {
    let (scheme, rest) = uri.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("data") {
        return None;
    }
    let Some((header, data)) = rest.split_once(',') else {
        return Some(Err("its data address has no data"));
    };
    if header.ends_with(";base64") {
        let bytes = STANDARD_PAD_INDIFFERENT.decode(data);
        return Some(bytes.map_err(|_| "its data address is not valid base64"));
    }
    Some(Ok(percent_decode_str(data).collect()))
}

/// How a number is stored.
#[derive(Clone, Copy, PartialEq)]
enum Component {
    I8,
    U8,
    I16,
    U16,
    U32,
    F32,
}

impl Component {
    fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            5120 => Self::I8,
            5121 => Self::U8,
            5122 => Self::I16,
            5123 => Self::U16,
            5125 => Self::U32,
            5126 => Self::F32,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::U32 | Self::F32 => 4,
        }
    }

    /// The number as a float. A normalized integer covers 0 to 1, or -1 to 1.
    fn float(self, bytes: &[u8], normalized: bool) -> f32 {
        let (value, most) = match (self, bytes) {
            (Self::I8, &[a]) => (f32::from(a as i8), 127.0),
            (Self::U8, &[a]) => (f32::from(a), 255.0),
            (Self::I16, &[a, b]) => (f32::from(i16::from_le_bytes([a, b])), 32767.0),
            (Self::U16, &[a, b]) => (f32::from(u16::from_le_bytes([a, b])), 65535.0),
            (Self::F32, &[a, b, c, d]) => return f32::from_le_bytes([a, b, c, d]),
            _ => return self.index(bytes) as f32,
        };
        if normalized {
            (value / most).max(-1.0)
        } else {
            value
        }
    }

    /// The number as an index, for the types that can be one.
    fn index(self, bytes: &[u8]) -> u32 {
        match (self, bytes) {
            (Self::U8, &[a]) => u32::from(a),
            (Self::U16, &[a, b]) => u32::from(u16::from_le_bytes([a, b])),
            (Self::U32, &[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]),
            // Never an index of anything.
            _ => u32::MAX,
        }
    }
}
