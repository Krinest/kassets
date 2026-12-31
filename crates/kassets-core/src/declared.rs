//! The settings that a script declares, and the values a model is made with: what a run says of
//! them, and what the window and `ka inspect` show of them.

use std::collections::BTreeMap;

use crate::changes::{Given, Tint};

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

    /// The value that a build for an engine is made with: the one that the [key](SettingKind::on_grid)
    /// of the model says, or the limit just before it. Two models of one key have then one shape.
    pub fn on_step(&self, value: &Given) -> Given {
        let on_grid = match value {
            Given::Number(number) => {
                Given::Number(self.kind.on_grid(value).parse().unwrap_or(*number))
            }
            other => other.clone(),
        };
        self.nearest(&on_grid)
    }

    /// Whether this is the value of the script, also once it went through a slider.
    pub fn is_as_written(&self, value: &Given) -> bool {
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

    /// The value on the grid of the settings of this kind, as a [key](crate::made_of::Source::key)
    /// writes it, without the digits that nobody wrote. Two that are on one step are one there. The
    /// shape is made with the exact one, but in a build for an engine: see [`Setting::on_step`].
    pub fn on_grid(&self, value: &Given) -> String {
        // A hundredth of a millimetre, a thousandth of a degree, a millionth, a whole number.
        let decimals = match self {
            Self::Length { .. } => 5,
            Self::Angle { .. } => 3,
            Self::Number { .. } => 6,
            Self::Whole { .. } | Self::Switch | Self::Choice(_) => 0,
        };
        match value {
            Given::Number(number) => {
                let text = format!("{number:.decimals$}");
                let short = match text.contains('.') {
                    true => text.trim_end_matches('0').trim_end_matches('.'),
                    false => text.as_str(),
                };
                // One zero, not two.
                let short = if short == "-0" { "0" } else { short };
                short.to_owned()
            }
            Given::Switch(value) => value.to_string(),
            Given::Word(word) => word.clone(),
        }
    }
}

/// A value in a sentence.
pub fn said(value: &Given) -> String {
    match value {
        Given::Number(number) => plain(*number),
        Given::Switch(value) => value.to_string(),
        Given::Word(word) => quoted(word),
    }
}

/// A text of the script in a sentence.
pub fn quoted(text: &str) -> String {
    const SHOWN: usize = 60;
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{:?}…", &text[..end]),
        None => format!("{text:?}"),
    }
}

/// A number without the digits that nobody wrote.
pub fn plain(v: f64) -> String {
    if v.is_nan() {
        "not a number".to_owned()
    } else if v.is_infinite() {
        "infinite".to_owned()
    } else if v == 0.0 || (1e-5..1e15).contains(&v.abs()) {
        ((v * 1e6).round() / 1e6).to_string()
    } else {
        format!("{v:e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_written_on_the_grid_of_its_kind() {
        let (min, max) = (-1e300, 1e300);
        let length = SettingKind::Length { min, max };
        let angle = SettingKind::Angle { min, max };
        let number = SettingKind::Number { min, max };
        let whole = SettingKind::Whole {
            min: None,
            max: None,
        };
        for (kind, value, written) in [
            (&length, 40.0, "40"),
            (&length, 2.000_004, "2"),
            (&length, 2.000_01, "2.00001"),
            (&length, 0.1 + 0.2, "0.3"),
            (&length, -0.000_001, "0"),
            (&angle, 45.000_4, "45"),
            (&angle, -0.5, "-0.5"),
            (&number, 0.000_001, "0.000001"),
            (&number, 100.0, "100"),
            (&whole, 100.0, "100"),
            (&whole, -0.0, "0"),
        ] {
            assert_eq!(kind.on_grid(&Given::Number(value)), written, "{value}");
        }
    }

    #[test]
    fn the_value_of_a_step_is_the_one_that_its_key_says() {
        let of = |min, max| Setting {
            name: "it".to_owned(),
            kind: SettingKind::Length { min, max },
            written: Given::Number(1.0),
            group: None,
            note: None,
            colours: BTreeMap::new(),
        };
        let wide = of(0.0, 9.0);
        // Out of the limits of the setting by less than a step, it is the limit.
        let narrow = of(0.000_004, 2.000_006);
        for (setting, value, wanted) in [
            (&wide, 2.000_004, 2.0),
            (&wide, 2.000_01, 2.000_01),
            (&wide, 0.1 + 0.2, 0.3),
            (&narrow, 0.000_004, 0.000_004),
            (&narrow, 2.000_006, 2.000_006),
        ] {
            let on_step = setting.on_step(&Given::Number(value));
            assert_eq!(on_step, Given::Number(wanted), "{value}");
            assert_eq!(setting.on_step(&on_step), on_step, "{value}");
            let text = |value: &Given| setting.kind.on_grid(value);
            assert_eq!(text(&on_step), text(&Given::Number(value)), "{value}");
        }
    }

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
