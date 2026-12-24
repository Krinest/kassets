//! The parsing of a TOML text that anyone may have made.
//!
//! The parser takes eighty values inside each other, under eighty names each: some six thousand
//! levels. What it builds is walked and dropped by calling itself once for each, and that of a
//! text it refuses is built too. So a text is read with a stack of its own, and only a document
//! that is shallow enough for any thread leaves it.

use std::{fmt, thread};

use toml_edit::{Document, Item, Table, TomlError, Value};

/// Values inside each other: far more than any file has, and few enough to go through.
const DEEPEST: usize = 200;

/// Room for the deepest text the parser lets through. It is reserved, and used only that far.
const STACK: usize = 64 << 20;

/// Why a text gives no document.
#[derive(Debug)]
pub enum Refused {
    /// The parser says what and where.
    NotToml(TomlError),
    TooDeep,
    /// Nothing is known of the text.
    NotRead(&'static str),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotToml(error) => write!(f, "not TOML: {error}"),
            Self::TooDeep => f.write_str("too many values are inside each other"),
            Self::NotRead(why) => f.write_str(why),
        }
    }
}

pub fn parse(text: &str) -> Result<Document<&str>, Refused> {
    let work = || {
        let document = Document::parse(text).map_err(Refused::NotToml)?;
        if depth(document.as_item()) > DEEPEST {
            return Err(Refused::TooDeep);
        }
        Ok(document)
    };
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, work);
        let thread =
            thread.map_err(|_| Refused::NotRead("the system gives no thread to read it"))?;
        let read = thread.join();
        read.unwrap_or(Err(Refused::NotRead("the parser failed")))
    })
}

fn depth(item: &Item) -> usize {
    let of_table = |table: &Table| table.iter().map(|(_, item)| depth(item)).max();
    1 + match item {
        Item::None => None,
        Item::Value(value) => return depth_of_value(value),
        Item::Table(table) => of_table(table),
        Item::ArrayOfTables(list) => list.iter().filter_map(of_table).max(),
    }
    .unwrap_or(0)
}

fn depth_of_value(value: &Value) -> usize {
    1 + match value {
        Value::Array(list) => list.iter().map(depth_of_value).max(),
        Value::InlineTable(table) => table.iter().map(|(_, it)| depth_of_value(it)).max(),
        _ => None,
    }
    .unwrap_or(0)
}
