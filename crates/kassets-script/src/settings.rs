//! The settings of a script, and the values they are given.

use std::collections::BTreeMap;
use std::fmt;

pub use kassets_core::changes::Given;
use kassets_core::changes::{Choices, Tint, Trial};

use crate::words::{or_which, plain, quoted};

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
    /// The colour of some words of a choice, by the word. It is only for the eye: it changes no
    /// model.
    pub colours: BTreeMap<String, Tint>,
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

/// Something a variant or a trial says of the settings, and that the script does not take as it is.
/// It stays there: the script may take it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Unmet {
    pub name: String,
    pub value: Given,
    /// What the model is made with. None when the script has no such setting.
    pub used: Option<Given>,
    /// What is wrong, in a sentence.
    pub what: String,
}

impl fmt::Display for Unmet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.what)
    }
}

/// Gives a setting of a script a value in a trial, as one gesture or in the one under way. The
/// nearest value it can have is taken, without the digits that nobody chose. The one of the script
/// leaves nothing. False when the script has no such setting.
pub fn choose(trial: &mut Trial, settings: &[Chosen], name: &str, value: Given) -> bool {
    let Some(chosen) = settings.iter().find(|it| it.setting.name == name) else {
        return false;
    };
    let setting = &chosen.setting;
    let value = if setting.is_as_written(&value) {
        None
    } else {
        let value = setting.nearest(&value.tidy());
        (!setting.is_as_written(&value)).then_some(value)
    };
    let order: Vec<&str> = settings.iter().map(|it| it.setting.name.as_str()).collect();
    trial.choose(name, value, &order);
    true
}

/// Finds the settings of a script that were kept, by their ranks, and says what it does not take.
pub fn met(settings: &[&Setting], kept: &Choices) -> (Vec<(usize, Given)>, Vec<Unmet>) {
    let (mut given, mut unmet) = (Vec::new(), Vec::new());
    for (name, value) in kept.iter() {
        let mut say = |used, what| {
            unmet.push(Unmet {
                name: name.to_owned(),
                value: value.clone(),
                used,
                what,
            });
        };
        let Some(at) = settings.iter().position(|it| it.name == name) else {
            say(None, no_setting(settings, name));
            continue;
        };
        let used = settings[at].nearest(value);
        if let Some(why) = settings[at].refuses(value) {
            let what = format!("{why}. {} is used", said(&used));
            say(Some(used.clone()), what);
        }
        given.push((at, used));
    }
    (given, unmet)
}

/// Finds the settings that are asked for, by their ranks. The first that is wrong is said.
pub fn asked(
    settings: &[&Setting],
    given: BTreeMap<String, Given>,
    typed: BTreeMap<String, String>,
) -> Result<Vec<(usize, Given)>, String> {
    let at = |name: &str| {
        let at = settings.iter().position(|it| it.name == name);
        at.ok_or_else(|| no_setting(settings, name))
    };
    let mut found = Vec::new();
    for (name, value) in given {
        let at = at(&name)?;
        if let Some(why) = settings[at].refuses(&value) {
            return Err(why);
        }
        found.push((at, value));
    }
    for (name, text) in typed {
        let at = at(&name)?;
        found.push((at, settings[at].typed(&text)?));
    }
    Ok(found)
}

fn no_setting(settings: &[&Setting], name: &str) -> String {
    let which = or_which(name, settings.iter().map(|it| it.name.as_str()));
    format!("there is no setting {}{which}", quoted(name))
}

impl Setting {
    /// The value that someone typed for it, or why it cannot be. A choice is a word, whatever it
    /// looks like.
    pub fn typed(&self, text: &str) -> Result<Given, String> {
        let number = |text: &str| text.parse::<f64>().ok();
        let value = match &self.kind {
            SettingKind::Switch => text.parse().ok().map(Given::Switch),
            SettingKind::Choice(_) => Some(Given::Word(text.to_owned())),
            _ => number(text).map(Given::Number),
        };
        let Some(value) = value else {
            // As it is written in half of the world.
            let meant = number(&text.replace(',', "."));
            let meant = meant.filter(|it| self.refuses(&Given::Number(*it)).is_none());
            let meant = meant.map(|it| format!(", as {}", plain(it)));
            return Err(format!(
                "the setting {} is {}: {} is asked for{}",
                quoted(&self.name),
                quoted(text),
                self.kind.says(),
                meant.unwrap_or_default()
            ));
        };
        match self.refuses(&value) {
            None => Ok(value),
            Some(why) => Err(why),
        }
    }

    /// The nearest value it can have: a limit, a whole number, or the one of the script when nothing
    /// is near.
    pub fn nearest(&self, value: &Given) -> Given {
        if self.refuses(value).is_none() {
            return value.clone();
        }
        let near = match (&self.kind, value) {
            (SettingKind::Whole { min, max }, Given::Number(v)) => {
                let v = min.map_or(v.round(), |min| v.round().max(min.ceil()));
                max.map_or(v, |max| v.min(max.floor()))
            }
            (
                SettingKind::Length { min, max }
                | SettingKind::Angle { min, max }
                | SettingKind::Number { min, max },
                Given::Number(v),
            ) if !v.is_nan() => v.max(*min).min(*max),
            _ => return self.written.clone(),
        };
        let near = Given::Number(near);
        match self.refuses(&near) {
            None => near,
            Some(_) => self.written.clone(),
        }
    }

    /// Whether this is the value of the script, also once it went through a slider.
    fn is_as_written(&self, value: &Given) -> bool {
        if let (Given::Number(written), Given::Number(value)) = (&self.written, value) {
            let through_a_slider = f64::from(*written as f32);
            return value == written || *value == through_a_slider;
        }
        *value == self.written
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_read_by_the_kind_of_the_setting() {
        let of = |kind, written| Setting {
            name: "it".to_owned(),
            kind,
            written,
            group: None,
            note: None,
            colours: BTreeMap::new(),
        };
        let number = SettingKind::Length { min: 0.0, max: 2.0 };
        let number = of(number, Given::Number(1.0));
        for (typed, value) in [("1", 1.0), (".5", 0.5), ("2e0", 2.0), ("+1.25", 1.25)] {
            assert_eq!(number.typed(typed), Ok(Given::Number(value)), "{typed}");
        }
        for (typed, what) in [
            ("0,5", "a number is asked for, as 0.5"),
            ("9,5", "a number is asked for"),
            ("1 m", "a number is asked for"),
            ("true", "a number is asked for"),
            ("1e400", "infinite"),
            ("nan", "not a number"),
            ("3", "from 0 to 2 metres"),
        ] {
            let why = number.typed(typed).unwrap_err();
            assert!(why.contains(what), "{typed}: {why}");
            assert_eq!(why.contains(", as "), typed == "0,5", "{typed}: {why}");
        }
        let switch = of(SettingKind::Switch, Given::Switch(true));
        assert_eq!(switch.typed("false"), Ok(Given::Switch(false)));
        assert!(switch.typed("0").is_err() && switch.typed("False").is_err());
        let words = ["2", "true"].map(str::to_owned).to_vec();
        let choice = of(SettingKind::Choice(words), Given::Word("2".into()));
        assert_eq!(choice.typed("true"), Ok(Given::Word("true".into())));
        assert!(choice.typed("2.0").is_err());
    }
}
