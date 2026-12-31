//! The settings of a script as the panel lays them out: which control each has, how its value is
//! read, and where its line is. Plain values, which know nothing of a window.

use std::collections::BTreeMap;

use gpui_kit::SharedString;
use kassets_render::{Scripted, With};
use kassets_script::{Again, Chosen, Given, Setting, SettingKind, Unmet, Untried};

use crate::output::shown;

/// The height of the line of a setting, and of the name of a group.
pub const LINE: f32 = 31.0;
const GROUP: f32 = 26.0;
/// Under the last of them.
const END: f32 = 8.0;

/// The digits after the point of a number without a unit, at most.
const MOST_DECIMALS: usize = 6;
/// How many places a hand tells apart on the line of a slider, about.
const PLACES: f64 = 200.0;
/// With fewer steps than this, those of the unit are too long for these limits.
const FEWEST: f64 = 20.0;
/// The words of a choice that fit side by side: how many, and how long all together. Longer ones
/// are in a menu.
const SIDE_BY_SIDE: usize = 4;
const LETTERS: usize = 14;

/// What the script of a model says of its settings.
#[derive(Debug, Default)]
pub struct Settings {
    /// What the model was made with.
    pub with: With,
    pub chosen: Vec<Chosen>,
    pub unmet: Vec<Unmet>,
    /// What came of the pieces that something was tried on, by their keys.
    pub tried: BTreeMap<String, Result<Again, Untried>>,
    /// Each with its top.
    lines: Vec<(f32, Line)>,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Group(SharedString),
    /// By its rank.
    Setting(usize),
}

/// What a number is moved and written by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: f64,
    pub decimals: usize,
    pub unit: Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Metres,
    Degrees,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// Limits that a hand can go over.
    Slider(Number),
    /// No limits, or limits so far apart that a line would jump over what is wanted.
    Field(Number),
    Switch,
    Words(Vec<String>),
    /// The same, too many or too long to be side by side.
    Menu(Vec<String>),
}

impl Settings {
    pub fn of(script: &Scripted) -> Self {
        let chosen = script.settings.clone();
        let (mut lines, mut top) = (Vec::with_capacity(chosen.len()), 0.0);
        let mut group = None;
        for (rank, it) in chosen.iter().enumerate() {
            let its = it.setting.group.as_ref();
            if its != group {
                group = its;
                lines.push((top, Line::Group(shown(its.map_or("", |it| it)).into())));
                top += GROUP;
            }
            lines.push((top, Line::Setting(rank)));
            top += LINE;
        }
        let height = if lines.is_empty() { 0.0 } else { top + END };
        Self {
            with: script.with.clone(),
            unmet: script.unmet.clone(),
            tried: script.tried.clone(),
            chosen,
            lines,
            height,
        }
    }

    /// The lines between two heights: the others are not drawn.
    pub fn between(&self, top: f32, bottom: f32) -> &[(f32, Line)] {
        let first = self.lines.partition_point(|(at, _)| at + LINE < top);
        let last = self.lines.partition_point(|(at, _)| *at <= bottom);
        &self.lines[first.min(last)..last]
    }

    pub fn top_of(&self, rank: usize) -> Option<f32> {
        let mut lines = self.lines.iter();
        let line = lines.find(|(_, line)| *line == Line::Setting(rank));
        line.map(|(top, _)| *top)
    }
}

/// `back_height` is read `Back height`: the name of a setting, or the word of a choice.
pub fn title(name: &str) -> SharedString {
    let words = name.replace('_', " ");
    let words = words.trim();
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), letters.as_str()).into(),
        None => shown(name).into(),
    }
}

/// The value a setting has with what a trial says of it.
pub fn value(setting: &Setting, said: Option<&Given>) -> Given {
    said.map_or_else(|| setting.written.clone(), |said| setting.nearest(said))
}

pub fn control(setting: &Setting) -> Control {
    let slider = |min: f64, max: f64, step: f64, unit| {
        let step = match (max - min) / step < FEWEST {
            true => round_step((max - min) / PLACES),
            false => step,
        };
        let number = Number {
            min: Some(min),
            max: Some(max),
            step,
            decimals: decimals(step),
            unit,
        };
        // Where a place of the line is worth more than what the script says, nobody can aim.
        let written = match setting.written {
            Given::Number(written) => written.abs(),
            _ => 0.0,
        };
        if (max - min) / PLACES > written.max(1.0) {
            let field = Number {
                step: 1.0,
                decimals: match unit {
                    Unit::Metres => 3,
                    Unit::Degrees => 1,
                    Unit::None => decimals(written).max(2),
                },
                ..number
            };
            return Control::Field(field);
        }
        Control::Slider(number)
    };
    match &setting.kind {
        SettingKind::Length { min, max } => slider(*min, *max, 0.001, Unit::Metres),
        SettingKind::Angle { min, max } => slider(*min, *max, 0.5, Unit::Degrees),
        SettingKind::Number { min, max } => slider(*min, *max, f64::INFINITY, Unit::None),
        SettingKind::Whole { min, max } => Control::Field(Number {
            min: *min,
            max: *max,
            step: 1.0,
            decimals: 0,
            unit: Unit::None,
        }),
        SettingKind::Switch => Control::Switch,
        SettingKind::Choice(all) => {
            let letters: usize = all.iter().map(|word| word.chars().count()).sum();
            // Segments have no place for a colour.
            let is_short = all.len() <= SIDE_BY_SIDE && letters <= LETTERS;
            match is_short && setting.colours.is_empty() {
                true => Control::Words(all.clone()),
                false => Control::Menu(all.clone()),
            }
        }
    }
}

/// A value as it is read beside the name of its setting: a number with its unit, `On` or `Off`, the
/// word of a choice.
pub fn said(setting: &Setting, value: &Given) -> SharedString {
    match (control(setting), value) {
        (Control::Slider(how) | Control::Field(how), Given::Number(number)) => {
            how.written(*number).into()
        }
        (_, Given::Number(number)) => format!("{number}").into(),
        (_, Given::Switch(true)) => "On".into(),
        (_, Given::Switch(false)) => "Off".into(),
        (_, Given::Word(word)) => title(word),
    }
}

/// The lowest and the highest of a number, with the unit once: `0.40–0.60 m`.
pub fn ends(setting: &Setting, low: f64, high: f64) -> SharedString {
    match control(setting) {
        Control::Slider(how) | Control::Field(how) => {
            let low = how.written(low);
            let low = low.strip_suffix(how.unit.sign()).unwrap_or(&low);
            format!("{low}–{}", how.written(high)).into()
        }
        _ => format!("{low}–{high}").into(),
    }
}

/// The round step just under: 1, 2 or 5 of its digit.
fn round_step(step: f64) -> f64 {
    if !(step.is_finite() && step > 0.0) {
        return 1.0;
    }
    let digit = step.log10().floor() as i32;
    let unit = 10_f64.powi(digit);
    let by = [5.0, 2.0]
        .into_iter()
        .find(|by| by * unit <= step * 1.000_001);
    let round = by.unwrap_or(1.0) * unit;
    // Of the digits of a float, only those.
    let digits = (-digit).max(0) as usize;
    format!("{round:.digits$}").parse().unwrap_or(round)
}

/// How many digits a number has after its point.
fn decimals(number: f64) -> usize {
    let written = format!("{number}");
    let after = written.split_once('.').map_or(0, |(_, after)| after.len());
    after.min(MOST_DECIMALS)
}

impl Number {
    /// `0.50 m`, or `0.476 m` when it is not a whole number of centimetres; `9°`.
    pub fn written(&self, value: f64) -> String {
        let least = match self.unit {
            Unit::Metres => 2,
            _ => 0,
        };
        let mut said = format!("{value:.*}", self.decimals.max(least));
        while decimals(value) < self.decimals
            && said.ends_with('0')
            && said.split_once('.').is_some_and(|(_, it)| it.len() > least)
        {
            said.pop();
        }
        let said = said.trim_end_matches('.');
        let said = if said
            .trim_start_matches('-')
            .chars()
            .all(|c| "0.".contains(c))
        {
            said.trim_start_matches('-')
        } else {
            said
        };
        format!("{said}{}", self.unit.sign())
    }

    /// What is typed, with its unit or without.
    pub fn read(&self, typed: &str) -> Option<f64> {
        let typed = typed.trim();
        let typed = match self.unit {
            Unit::Metres => typed.trim_end_matches(['m', 'M']),
            Unit::Degrees => typed.trim_end_matches('°'),
            Unit::None => typed,
        };
        typed.trim().parse().ok().filter(|it: &f64| it.is_finite())
    }
}

impl Unit {
    fn sign(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Metres => " m",
            Self::Degrees => "°",
        }
    }

    /// Beside a field, which has no unit in what is typed.
    pub fn beside(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Metres => Some("m"),
            Self::Degrees => Some("°"),
        }
    }
}

#[cfg(test)]
mod tests {
    use kassets_core::changes::Tint;

    use super::*;

    fn setting(kind: SettingKind, written: Given) -> Setting {
        Setting {
            name: "a_name".into(),
            kind,
            written,
            group: None,
            note: None,
            colours: BTreeMap::new(),
        }
    }

    fn number(kind: SettingKind, written: f64) -> Control {
        control(&setting(kind, Given::Number(written)))
    }

    #[test]
    fn a_number_has_the_control_that_a_hand_can_aim_with() {
        let is_slider = |control: &Control| matches!(control, Control::Slider(_));
        let of = |min, max| SettingKind::Number { min, max };
        assert!(is_slider(&number(of(0.0, 1.0), 0.5)));
        assert!(is_slider(&number(of(0.0, 1000.0), 100.0)));
        assert!(!is_slider(&number(of(0.0, 1e6), 5.0)));
        assert!(!is_slider(&number(of(-1e300, 1e300), 0.0)));
        let length = SettingKind::Length {
            min: 0.42,
            max: 0.7,
        };
        let Control::Slider(width) = number(length, 0.5) else {
            panic!("it is a slider");
        };
        assert_eq!(width.step, 0.001);
        // A thin sheet has finer steps than a seat.
        let thin = SettingKind::Length {
            min: 0.0005,
            max: 0.003,
        };
        let Control::Slider(thin) = number(thin, 0.001) else {
            panic!("it is a slider");
        };
        assert_eq!((thin.step, thin.decimals), (0.00001, 5));
        let whole = SettingKind::Whole {
            min: None,
            max: None,
        };
        let Control::Field(feet) = number(whole, 5.0) else {
            panic!("it is a field");
        };
        assert_eq!((feet.min, feet.max, feet.decimals), (None, None, 0));
    }

    #[test]
    fn long_words_are_in_a_menu() {
        let words = |all: &[&str]| {
            let all: Vec<String> = all.iter().map(ToString::to_string).collect();
            let first = Given::Word(all[0].clone());
            control(&setting(SettingKind::Choice(all), first))
        };
        assert!(matches!(words(&["star", "legs"]), Control::Words(_)));
        assert!(matches!(
            words(&["a", "b", "c", "d", "e"]),
            Control::Menu(_)
        ));
        assert!(matches!(
            words(&["a star of five", "four legs"]),
            Control::Menu(_)
        ));
    }

    #[test]
    fn a_choice_with_colours_is_a_menu() {
        let words = vec!["oak".to_owned(), "teak".to_owned()];
        let first = Given::Word("oak".into());
        let mut choice = setting(SettingKind::Choice(words), first);
        assert!(matches!(control(&choice), Control::Words(_)));
        let tint = Tint([0xb9, 0x8f, 0x5d]);
        choice.colours.insert("oak".to_owned(), tint);
        assert!(matches!(control(&choice), Control::Menu(_)));
    }

    #[test]
    fn a_number_is_written_and_read_with_its_unit() {
        let of = |unit, step| Number {
            min: None,
            max: None,
            step,
            decimals: decimals(step),
            unit,
        };
        let metres = of(Unit::Metres, 0.001);
        assert_eq!(
            [0.5, 0.476, 1.0].map(|it| metres.written(it)),
            ["0.50 m", "0.476 m", "1.00 m"]
        );
        let degrees = of(Unit::Degrees, 0.5);
        assert_eq!(
            [9.0, 9.5, -0.0].map(|it| degrees.written(it)),
            ["9°", "9.5°", "0°"]
        );
        let typed = ["0.62", " 0.62 m ", "0.62m"].map(|it| metres.read(it));
        assert_eq!(typed, [Some(0.62); 3]);
        assert_eq!(
            (degrees.read("12°"), degrees.read("a lot")),
            (Some(12.0), None)
        );
        assert_eq!(of(Unit::None, 1.0).written(100.0), "100");
    }

    #[test]
    fn only_the_lines_in_sight_are_drawn() {
        let of = |rank: usize| Chosen {
            setting: Setting {
                name: format!("s{rank}"),
                group: Some(format!("Group {}", rank / 10)),
                ..setting(SettingKind::Switch, Given::Switch(true))
            },
            value: Given::Switch(true),
            is_read: true,
        };
        let settings = Settings::of(&Scripted {
            settings: (0..1000).map(of).collect(),
            ..Scripted::default()
        });
        assert_eq!(settings.height, 1000.0 * LINE + 100.0 * GROUP + END);
        let seen = settings.between(15_000.0, 15_400.0);
        assert!((10..20).contains(&seen.len()), "{}", seen.len());
        assert!(
            seen.iter()
                .all(|(top, _)| (14_900.0..15_401.0).contains(top))
        );
        assert_eq!(settings.top_of(0), Some(GROUP));
        assert!(settings.between(0.0, 1e9).len() == 1100);
        assert!(Settings::default().between(0.0, 100.0).is_empty());
    }

    #[test]
    fn a_name_is_read_as_words() {
        let names = ["back_height", "width", "_", "wheel2"].map(title);
        assert_eq!(names, ["Back height", "Width", "_", "Wheel2"]);
    }
}
