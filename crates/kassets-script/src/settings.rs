//! The settings of a script, and the values they are given.

use crate::words::{plain, quoted};

/// The value of a setting.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Number(f64),
    Switch(bool),
    Word(String),
}

/// What a script lets one choose.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// Letters, digits and `_`: what is shown is made from it.
    pub name: String,
    pub kind: SettingKind,
    /// As it is written in the script.
    pub written: Given,
    pub group: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingKind {
    /// Metres.
    Length {
        min: f64,
        max: f64,
    },
    /// Degrees.
    Angle {
        min: f64,
        max: f64,
    },
    Number {
        min: f64,
        max: f64,
    },
    Whole {
        min: Option<f64>,
        max: Option<f64>,
    },
    Switch,
    Choice(Vec<String>),
}

/// A setting as a model was made with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
    pub setting: Setting,
    pub value: Given,
    /// Whether the script asked for it: one that was not read changes nothing for now.
    pub is_read: bool,
}

impl Setting {
    /// Why it cannot have this value, in a sentence.
    pub fn refuses(&self, value: &Given) -> Option<String> {
        let name = quoted(&self.name);
        let is = |value: &str, wanted: &str| {
            Some(format!(
                "the setting {name} is {value}: {wanted} is asked for"
            ))
        };
        let (number, (min, max)) = match (&self.kind, value) {
            (SettingKind::Switch, Given::Switch(_)) => return None,
            (SettingKind::Choice(all), Given::Word(word)) => {
                if all.contains(word) {
                    return None;
                }
                let all: Vec<_> = all.iter().map(|word| quoted(word)).collect();
                return is(&quoted(word), &format!("one of {}", all.join(", ")));
            }
            (SettingKind::Whole { .. }, Given::Number(v)) if v.fract() != 0.0 => {
                return is(&plain(*v), "a whole number");
            }
            (SettingKind::Whole { min, max }, Given::Number(v)) => (*v, (*min, *max)),
            (
                SettingKind::Length { min, max }
                | SettingKind::Angle { min, max }
                | SettingKind::Number { min, max },
                Given::Number(v),
            ) => (*v, (Some(*min), Some(*max))),
            (kind, _) => return is(&said(value), kind.says()),
        };
        // What is not a number is in no limits.
        let is_over = min.is_some_and(|min| number < min) || max.is_some_and(|max| number > max);
        if number.is_finite() && !is_over {
            return None;
        }
        let limits = match (min, max) {
            (Some(min), Some(max)) => format!("from {} to {}", plain(min), plain(max)),
            (Some(min), None) => format!("{} at least", plain(min)),
            (None, Some(max)) => format!("{} at most", plain(max)),
            (None, None) => "a whole number".to_owned(),
        };
        let unit = self.kind.unit();
        let number = plain(number);
        Some(format!("the setting {name} is {number}: {limits}{unit}"))
    }
}

impl SettingKind {
    fn says(&self) -> &'static str {
        match self {
            Self::Length { .. } | Self::Angle { .. } | Self::Number { .. } => "a number",
            Self::Whole { .. } => "a whole number",
            Self::Switch => "true or false",
            Self::Choice(_) => "a word",
        }
    }

    fn unit(&self) -> &'static str {
        match self {
            Self::Length { .. } => " metres",
            Self::Angle { .. } => " degrees",
            _ => "",
        }
    }
}

fn said(value: &Given) -> String {
    match value {
        Given::Number(number) => plain(*number),
        Given::Switch(value) => value.to_string(),
        Given::Word(word) => quoted(word),
    }
}
