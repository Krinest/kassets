use std::collections::BTreeMap;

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
