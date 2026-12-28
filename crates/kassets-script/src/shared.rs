//! The settings of a script that share its one picture: see `docs/one-picture.md`.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use kassets_core::layout::{self, NotLaid, Picture};
use kassets_core::solids::Detail;

use crate::words::plain;
use crate::{Asked, Chosen, Given, Made, ScriptError};

/// How long the runs of the settings of one picture may take together: as long as those that
/// `ka validate` tries.
pub const LONGEST: Duration = Duration::from_secs(60);

/// The picture that the settings of a script share: the script as written, then each of
/// `picture.settings`, laid together.
#[derive(Clone, Debug)]
pub struct Shared {
    /// Its islands shown are those of the settings that [`Shared::picture_of`] was given last.
    pub picture: Picture,
    /// The values of the settings of each run, and its islands. Those that are made the same are
    /// there once.
    runs: Vec<(Vec<Given>, Range<usize>)>,
}

impl Shared {
    /// Runs the script for the settings that share its picture, one after the other, at `detail`,
    /// and lays them: the script as written, then each of `sharing`.
    pub fn of(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        mut run: impl FnMut(&Asked) -> Result<Made, ScriptError>,
    ) -> Self {
        let start = Instant::now();
        let mut islands = Vec::new();
        let mut runs: Vec<(Vec<Given>, Range<usize>)> = Vec::new();
        let unmade = |why: String| Self {
            picture: Picture {
                asked: wanted,
                islands: Vec::new(),
                layout: Err(NotLaid::Unmade(why)),
                shown: 0..0,
            },
            runs: Vec::new(),
        };
        let written = BTreeMap::new();
        for (at, settings) in [&written].into_iter().chain(sharing).enumerate() {
            let name = match at {
                0 => "the script as written".to_owned(),
                _ => format!("picture.settings ({})", values(settings)),
            };
            if start.elapsed() >= LONGEST {
                let longest = LONGEST.as_secs();
                return unmade(format!(
                    "{name}: not made, the others took {longest} s already"
                ));
            }
            let asked = Asked {
                settings: settings.clone(),
                detail,
                ..Asked::default()
            };
            let made = match run(&asked) {
                Ok(made) => made,
                Err(error) => return unmade(format!("{name}: no model, {error}")),
            };
            let chosen = chosen(&made.settings);
            // Made the same, it is the same islands.
            if runs.iter().any(|(values, _)| *values == chosen) {
                continue;
            }
            let from = islands.len();
            islands.extend(layout::islands(&made.reading.model, wanted));
            runs.push((chosen, from..islands.len()));
        }
        Self {
            picture: Picture::laid(wanted, islands),
            runs,
        }
    }

    /// The picture of a model that the script made with these settings at the same detail, its
    /// islands shown. None when they are not among those that share it: it has a picture of its own.
    pub fn picture_of(&mut self, settings: &[Chosen]) -> Option<&Picture> {
        if self.picture.layout.is_ok() {
            let chosen = chosen(settings);
            let (_, islands) = self.runs.iter().find(|(values, _)| *values == chosen)?;
            self.picture.shown = islands.clone();
        }
        Some(&self.picture)
    }

    /// The settings that are not as the script is written: `width=0.6`.
    pub fn changed(&self, settings: &[Chosen]) -> String {
        let written = self.runs.first().map(|(values, _)| values);
        let changed = settings
            .iter()
            .enumerate()
            .filter(|(at, chosen)| written.and_then(|it| it.get(*at)) != Some(&chosen.value));
        let changed = changed.map(|(_, it)| (it.setting.name.clone(), it.value.clone()));
        values(&changed.collect())
    }
}

fn chosen(settings: &[Chosen]) -> Vec<Given> {
    settings.iter().map(|it| it.value.clone()).collect()
}

/// `width=0.6, lid=true`.
fn values(settings: &BTreeMap<String, Given>) -> String {
    let each = settings.iter().map(|(name, value)| {
        let value = match value {
            Given::Number(number) => plain(*number),
            Given::Switch(value) => value.to_string(),
            Given::Word(word) => word.clone(),
        };
        format!("{name}={value}")
    });
    each.collect::<Vec<_>>().join(", ")
}
