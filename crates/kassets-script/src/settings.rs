//! The settings of a script, and the values they are given.

use std::collections::BTreeMap;
use std::fmt;

pub use kassets_core::changes::Given;
use kassets_core::changes::{Choices, Trial};
use kassets_core::declared::said;
pub use kassets_core::declared::{Chosen, Setting, SettingKind};
use kassets_core::made_of::MadeWith;

use crate::words::{or_which, quoted};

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
    let order: Vec<&str> = settings.iter().map(|it| it.setting.name.as_str()).collect();
    trial.choose(name, differing(&chosen.setting, value), &order);
    true
}

/// The same for one piece of an assembly, by its key: `given` is what it is made with when none of its
/// settings is tried, and leaves nothing.
pub fn choose_placed(
    trial: &mut Trial,
    key: &str,
    given: &MadeWith,
    name: &str,
    value: Given,
) -> bool {
    let mut all = given.settings.iter().zip(&given.values);
    let Some((setting, made)) = all.find(|(it, _)| it.name == name) else {
        return false;
    };
    let as_placed = Setting {
        written: made.value.clone(),
        ..setting.clone()
    };
    let order: Vec<&str> = given.settings.iter().map(|it| it.name.as_str()).collect();
    trial.choose_placed(key, name, differing(&as_placed, value), &order);
    true
}

/// The same while what it is made with otherwise is not known, as when another variant was just given to it:
/// the value stays, whatever it is. `settings` are those of its script.
pub fn put_placed(
    trial: &mut Trial,
    key: &str,
    settings: &[Setting],
    name: &str,
    value: Given,
) -> bool {
    let Some(setting) = settings.iter().find(|it| it.name == name) else {
        return false;
    };
    let order: Vec<&str> = settings.iter().map(|it| it.name.as_str()).collect();
    let value = setting.nearest(&value.tidy());
    trial.choose_placed(key, name, Some(value), &order);
    true
}

/// The nearest value that a setting can have. None for the one that is written.
fn differing(setting: &Setting, value: Given) -> Option<Given> {
    if setting.is_as_written(&value) {
        return None;
    }
    let value = setting.nearest(&value.tidy());
    (!setting.is_as_written(&value)).then_some(value)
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
