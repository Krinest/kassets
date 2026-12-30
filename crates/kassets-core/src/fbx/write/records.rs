//! The records of a binary FBX 7400, whatever they say.
//!
//! A record is where it ends in the file, how many values it has and how long they are, its name, its
//! values, then the records inside it, closed by an empty one. From the description of Blender's
//! authors, <https://code.blender.org/2013/08/fbx-binary-file-format-specification/>, and from the
//! bytes of `assets/demo/chair.fbx`.

use super::{WriteError, model};

/// Where a record ends is a number of 32 bits.
const MOST: u64 = u32::MAX as u64;

/// What a file starts with, before its version.
const MAGIC: &[u8; 23] = b"Kaydara FBX Binary  \0\x1a\0";
pub(super) const VERSION: i32 = 7400;

/// Three numbers and the length of the name. An empty record is that, all 0.
const HEAD: usize = 13;

/// What follows the last record in every file seen, whoever wrote it with a [`FILE_ID`] like this
/// one. Nobody says what it means.
const FOOT: [u8; 16] = [
    0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e,
];
/// The last bytes of a file.
const LAST: [u8; 16] = [
    0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b,
];
/// The three go with the foot: a file that has one of them has the others.
pub(super) const FILE_ID: [u8; 16] = [
    0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1,
];
pub(super) const CREATION_TIME: &str = "1970-01-01 10:00:00:000";

pub(super) enum Value {
    Flag(bool),
    Int(i32),
    Long(i64),
    Double(f64),
    Text(String),
    Raw(Vec<u8>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
    Floats(Vec<f32>),
    Doubles(Vec<f64>),
}

macro_rules! value {
    ($($from:ty => $kind:ident),*) => {$(
        impl From<$from> for Value {
            fn from(value: $from) -> Self {
                Self::$kind(value.into())
            }
        }
    )*};
}
value!(bool => Flag, i32 => Int, i64 => Long, f64 => Double, &str => Text, String => Text,
    [u8; 16] => Raw, Vec<i32> => Ints, Vec<i64> => Longs, Vec<f32> => Floats,
    Vec<f64> => Doubles);

impl Value {
    fn size(&self) -> u64 {
        // A list says how many it has, whether it is compressed, and its length.
        1 + match self {
            Self::Flag(_) => 1,
            Self::Int(_) => 4,
            Self::Long(_) | Self::Double(_) => 8,
            Self::Text(text) => 4 + text.len() as u64,
            Self::Raw(bytes) => 4 + bytes.len() as u64,
            Self::Ints(list) => 12 + 4 * list.len() as u64,
            Self::Longs(list) => 12 + 8 * list.len() as u64,
            Self::Floats(list) => 12 + 4 * list.len() as u64,
            Self::Doubles(list) => 12 + 8 * list.len() as u64,
        }
    }

    fn is_finite(&self) -> bool {
        match self {
            Self::Double(value) => value.is_finite(),
            Self::Floats(list) => list.iter().all(|value| value.is_finite()),
            Self::Doubles(list) => list.iter().all(|value| value.is_finite()),
            _ => true,
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Flag(value) => out.extend([b'C', u8::from(*value)]),
            Self::Int(value) => {
                out.push(b'I');
                out.extend(value.to_le_bytes());
            }
            Self::Long(value) => {
                out.push(b'L');
                out.extend(value.to_le_bytes());
            }
            Self::Double(value) => {
                out.push(b'D');
                out.extend(value.to_le_bytes());
            }
            Self::Text(text) => sized(out, b'S', text.as_bytes()),
            Self::Raw(bytes) => sized(out, b'R', bytes),
            Self::Ints(list) => {
                list_head(out, b'i', list.len(), 4);
                out.extend(list.iter().flat_map(|value| value.to_le_bytes()));
            }
            Self::Longs(list) => {
                list_head(out, b'l', list.len(), 8);
                out.extend(list.iter().flat_map(|value| value.to_le_bytes()));
            }
            Self::Floats(list) => {
                list_head(out, b'f', list.len(), 4);
                out.extend(list.iter().flat_map(|value| value.to_le_bytes()));
            }
            Self::Doubles(list) => {
                list_head(out, b'd', list.len(), 8);
                out.extend(list.iter().flat_map(|value| value.to_le_bytes()));
            }
        }
    }
}

fn sized(out: &mut Vec<u8>, kind: u8, bytes: &[u8]) {
    out.push(kind);
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
}

/// The lists are not compressed.
fn list_head(out: &mut Vec<u8>, kind: u8, count: usize, size: usize) {
    out.push(kind);
    for number in [count, 0, count * size] {
        out.extend((number as u32).to_le_bytes());
    }
}

pub(super) struct Record {
    name: &'static str,
    values: Vec<Value>,
    records: Vec<Record>,
    is_block: bool,
}

/// A record of that name, still empty.
pub(super) fn record(name: &'static str) -> Record {
    Record {
        name,
        values: Vec::new(),
        records: Vec::new(),
        is_block: false,
    }
}

impl Record {
    pub fn value(mut self, value: impl Into<Value>) -> Self {
        self.values.push(value.into());
        self
    }

    pub fn holds(mut self, records: impl IntoIterator<Item = Record>) -> Self {
        self.records.extend(records);
        self
    }

    /// A block with nothing in it: some readers want the end of the block still.
    pub fn block(mut self) -> Self {
        self.is_block = true;
        self
    }

    /// One without a value is a block, even when nothing is in it.
    fn is_block(&self) -> bool {
        self.is_block || !self.records.is_empty() || self.values.is_empty()
    }

    /// How long it is in the file. An error when a number of it is none.
    fn size(&self) -> Result<u64, WriteError> {
        if !self.values.iter().all(Value::is_finite) {
            return Err(model("the model holds a value that is not a number"));
        }
        let values: u64 = self.values.iter().map(Value::size).sum();
        let mut size = (HEAD + self.name.len()) as u64 + values;
        for record in &self.records {
            size += record.size()?;
        }
        if self.is_block() {
            size += HEAD as u64;
        }
        Ok(size)
    }

    fn write(&self, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend([0; HEAD]);
        out.extend(self.name.as_bytes());
        let values = out.len();
        for value in &self.values {
            value.write(out);
        }
        let length = out.len() - values;
        for record in &self.records {
            record.write(out);
        }
        if self.is_block() {
            out.extend([0; HEAD]);
        }
        let numbers = [out.len(), self.values.len(), length];
        for (at, number) in numbers.into_iter().enumerate() {
            out[start + at * 4..][..4].copy_from_slice(&(number as u32).to_le_bytes());
        }
        out[start + HEAD - 1] = self.name.len() as u8;
    }
}

/// The whole file.
pub(super) fn file(records: &[Record]) -> Result<Vec<u8>, WriteError> {
    file_up_to(records, MOST)
}

/// Every length and every count in it is smaller than the file: when its end fits, all do.
fn file_up_to(records: &[Record], most: u64) -> Result<Vec<u8>, WriteError> {
    let mut size = (MAGIC.len() + 4 + HEAD) as u64;
    for record in records {
        size += record.size()?;
    }
    if size > most {
        return Err(model("the model is over 4 GiB, which an FBX cannot hold"));
    }
    let mut out = Vec::with_capacity(size as usize + 200);
    out.extend(MAGIC);
    out.extend(VERSION.to_le_bytes());
    for record in records {
        record.write(&mut out);
    }
    out.extend([0; HEAD]);
    end(&mut out);
    Ok(out)
}

/// Its zeros were counted in sixteen files, one for each place the foot can end at: 4 of them, then
/// as many as it takes to be at a multiple of 16, 16 when it is there already.
fn end(out: &mut Vec<u8>) {
    out.extend(FOOT);
    out.extend([0; 4]);
    let next = (out.len() / 16 + 1) * 16;
    out.resize(next, 0);
    out.extend(VERSION.to_le_bytes());
    out.extend([0; 120]);
    out.extend(LAST);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    #[test]
    fn a_record_says_where_it_ends() {
        let records = [
            record("A").value(true).value(-2).value(3_i64).value(0.5),
            record("Bc")
                .value("é")
                .holds([record("In"), record("I").value([7; 16])]),
            record("L").value(vec![1, -1]).value(vec![1.0]),
        ];
        let bytes = file(&records).unwrap();

        let mut wanted = b"Kaydara FBX Binary  \0\x1a\0\xe8\x1c\0\0".to_vec();
        let mut add = |bytes: &[u8]| wanted.extend(bytes);
        // 27 + 13 + 1 + 25 = 66.
        add(b"\x42\0\0\0\x04\0\0\0\x19\0\0\0\x01A");
        add(b"C\x01I\xfe\xff\xff\xffL\x03\0\0\0\0\0\0\0D\0\0\0\0\0\0\xe0\x3f");
        // 66 + 13 + 2 + 7 = 88, then 28, then 35, then 13: 164.
        add(b"\xa4\0\0\0\x01\0\0\0\x07\0\0\0\x02BcS\x02\0\0\0\xc3\xa9");
        // An empty block is closed too.
        add(b"\x74\0\0\0\0\0\0\0\0\0\0\0\x02In");
        add(&[0; 13]);
        // One that has only values is not.
        add(b"\x97\0\0\0\x01\0\0\0\x15\0\0\0\x01IR\x10\0\0\0");
        add(&[7; 16]);
        add(&[0; 13]);
        // 164 + 13 + 1 + 21 + 21 = 220.
        add(b"\xdc\0\0\0\x02\0\0\0\x2a\0\0\0\x01L");
        add(b"i\x02\0\0\0\0\0\0\0\x08\0\0\0\x01\0\0\0\xff\xff\xff\xff");
        add(b"d\x01\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\0\0\0\xf0\x3f");
        add(&[0; 13]);
        assert_eq!(bytes[..wanted.len()], wanted);
        assert!(bytes[wanted.len()..].starts_with(&FOOT));
    }

    #[test]
    fn the_end_is_the_one_of_the_demo_chair() {
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
        for name in ["chair.fbx", "chair_simple.fbx"] {
            let theirs = fs::read(demo.join(name)).unwrap();
            let foot = theirs.windows(16).rposition(|bytes| bytes == FOOT).unwrap();
            let mut ours = theirs[..foot].to_vec();
            end(&mut ours);
            assert!(ours == theirs, "{name}");
        }
    }

    #[test]
    fn the_end_is_the_one_of_other_tools_wherever_it_starts() {
        // The zeros after the foot, by where it ends in 16 bytes, as counted in files of Blender.
        let counted = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 20, 19, 18, 17];
        for (at, zeros) in counted.into_iter().enumerate() {
            let mut bytes = vec![1; at];
            end(&mut bytes);
            let after = &bytes[at + 16..];
            assert_eq!(
                after.iter().position(|&byte| byte != 0),
                Some(zeros),
                "{at}"
            );
            assert_eq!(after.len(), zeros + 4 + 120 + 16, "{at}");
        }
    }

    #[test]
    fn what_does_not_fit_32_bits_is_refused() {
        let records = [record("A").value(vec![0.0; 10])];
        let whole = file(&records).unwrap();
        // The end of the file is after its last record.
        let records_end = whole.windows(16).position(|bytes| bytes == FOOT).unwrap() as u64;
        assert!(file_up_to(&records, records_end).is_ok());
        let refused = file_up_to(&records, records_end - 1);
        assert!(matches!(refused, Err(WriteError::Model(_))));
    }

    #[test]
    fn what_is_not_a_number_is_refused() {
        for wrong in [f64::NAN, f64::INFINITY] {
            for record in [
                record("A").value(wrong),
                record("A").holds([record("B").value(vec![0.0, wrong])]),
            ] {
                assert!(matches!(file(&[record]), Err(WriteError::Model(_))));
            }
        }
    }
}
