use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use mlua::Table;

use crate::error::{Said, ScriptErrorKind};

/// Values inside each other.
const DEEPEST: usize = 100;

/// Values in all: a table counts each time it is met.
const MOST_VALUES: usize = 2_000_000;

/// What a script gives back: values without behaviour, that no longer need the script.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Number(f64),
    Text(String),
    Vector([f32; 3]),
    /// A table whose keys are 1, 2, 3… or that is empty.
    List(Vec<Value>),
    /// A table whose keys are texts.
    Table(BTreeMap<String, Value>),
}

/// Takes the values out of Luau.
pub struct Taking<'a> {
    /// Bytes of the texts that may still be taken.
    pub texts: usize,
    /// The script has to stop, and this with it.
    pub is_over: &'a AtomicBool,
    values: usize,
    /// The tables this one is in, by their address.
    around: Vec<*const c_void>,
}

impl<'a> Taking<'a> {
    pub fn new(texts: usize, is_over: &'a AtomicBool) -> Self {
        Self {
            texts,
            is_over,
            values: 0,
            around: Vec::new(),
        }
    }

    /// `at` is where the value is in what is given back: `legs[2].width`.
    pub fn take(&mut self, value: &mlua::Value, at: &str) -> Result<Value, Said> {
        self.values += 1;
        if self.values > MOST_VALUES {
            return Err(Said::failed(format!(
                "it gives back more than {MOST_VALUES} values"
            )));
        }
        if self.is_over.load(Ordering::Relaxed) {
            return Err(Said::failed("it is stopped"));
        }
        Ok(match value {
            mlua::Value::Nil => Value::Nil,
            mlua::Value::Boolean(value) => Value::Bool(*value),
            // Luau has one kind of numbers: a whole one is told apart on the way.
            mlua::Value::Integer(number) => Value::Number(*number as f64),
            mlua::Value::Number(number) => Value::Number(*number),
            mlua::Value::Vector(vector) => Value::Vector([vector.x(), vector.y(), vector.z()]),
            mlua::Value::String(text) => Value::Text(self.text(text, at)?),
            mlua::Value::Table(table) => self.table(table, at)?,
            other => {
                let kind = other.type_name();
                return Err(refused(at, &format!("a {kind} cannot be given back")));
            }
        })
    }

    fn text(&mut self, text: &mlua::LuaString, at: &str) -> Result<String, Said> {
        let bytes = text.as_bytes();
        let left = self.texts.checked_sub(bytes.len());
        self.texts = left.ok_or_else(|| Said {
            kind: ScriptErrorKind::TooMuchMemory,
            at: None,
            what: "the texts it gives back need more memory than allowed".into(),
        })?;
        let text = str::from_utf8(&bytes).map_err(|_| refused(at, "a text is not UTF-8"))?;
        Ok(text.to_owned())
    }

    /// Its metatable is not looked at: nothing of the script runs here.
    fn table(&mut self, table: &Table, at: &str) -> Result<Value, Said> {
        let address = table.to_pointer();
        if self.around.contains(&address) {
            return Err(refused(at, "a table holds itself"));
        }
        if self.around.len() == DEEPEST {
            let what = format!("it gives back more than {DEEPEST} tables inside each other");
            return Err(Said::failed(what));
        }
        self.around.push(address);
        let mut list = BTreeMap::new();
        let mut named = BTreeMap::new();
        for pair in table.pairs::<mlua::Value, mlua::Value>() {
            let (key, value) = pair.map_err(|error| Said::of(&error))?;
            match key {
                mlua::Value::Integer(key) if key >= 1 => {
                    list.insert(key, self.take(&value, &format!("{at}[{key}]"))?);
                }
                mlua::Value::String(key) => {
                    let key = self.text(&key, at)?;
                    let inside = format!("{at}.{}", key.chars().take(40).collect::<String>());
                    let value = self.take(&value, &inside)?;
                    named.insert(key, value);
                }
                _ => return Err(neither(at)),
            }
        }
        self.around.pop();
        let is_whole = list.keys().copied().eq(1..=list.len() as i64);
        if !is_whole || !list.is_empty() && !named.is_empty() {
            return Err(neither(at));
        }
        Ok(if named.is_empty() {
            Value::List(list.into_values().collect())
        } else {
            Value::Table(named)
        })
    }
}

fn neither(at: &str) -> Said {
    refused(
        at,
        "a table is neither a list, from 1 and without a hole, nor values under names",
    )
}

fn refused(at: &str, what: &str) -> Said {
    // Under the first name rather than under a dot.
    let at = at.strip_prefix('.').unwrap_or(at);
    Said::failed(if at.is_empty() {
        what.to_owned()
    } else {
        format!("{what}, at {at}")
    })
}
