//! The settings of a script that share its one picture: see `docs/one-picture.md`.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use kassets_core::distances;
use kassets_core::layout::{self, Picture};
use kassets_core::model::Model;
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
    /// The model of each run, in their order, when they were asked to be kept: the distances of the
    /// picture are of all of them. Empty otherwise: they are heavy, and a laid picture does not need them.
    models: Vec<Model>,
}

impl Shared {
    /// Runs the script for the settings that share its picture, one after the other, at `detail`,
    /// and lays them: the script as written, then each of `sharing`. Only their islands are kept.
    pub fn of(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        run: impl FnMut(&Asked) -> Result<Made, ScriptError>,
    ) -> Self {
        Self::made(wanted, sharing, detail, false, run)
    }

    /// The same, and their models are kept, in the order of the runs: [`Shared::models`] gives them
    /// to whatever paints the distances: see [`Shared::picture_and_models`].
    pub fn with_models(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        run: impl FnMut(&Asked) -> Result<Made, ScriptError>,
    ) -> Self {
        Self::made(wanted, sharing, detail, true, run)
    }

    fn made(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        keep: bool,
        mut run: impl FnMut(&Asked) -> Result<Made, ScriptError>,
    ) -> Self {
        let start = Instant::now();
        let mut islands = Vec::new();
        let mut runs: Vec<(Vec<Given>, Range<usize>)> = Vec::new();
        let mut models = Vec::new();
        let unmade = |why: String| Self {
            picture: Picture::unmade(wanted, why),
            runs: Vec::new(),
            models: Vec::new(),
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
            // One picture takes only what a script made: a file placed in any setting refuses it all.
            if let Some(why) = distances::placed_file(&made.reading.model, &made.made_of) {
                return unmade(format!("{name}: {why}"));
            }
            let chosen = chosen(&made.settings);
            // Made the same, it is the same islands.
            if runs.iter().any(|(values, _)| *values == chosen) {
                continue;
            }
            let from = islands.len();
            islands.extend(layout::islands(&made.reading.model, wanted));
            runs.push((chosen, from..islands.len()));
            if keep {
                models.push(made.reading.model);
            }
        }
        Self {
            picture: Picture::laid(wanted, islands),
            runs,
            models,
        }
    }

    /// The picture of a model that the script made with these settings at the same detail, its
    /// islands shown. None when they are not among those that share it: it has a picture of its own.
    pub fn picture_of(&mut self, settings: &[Chosen]) -> Option<&Picture> {
        self.show(settings).then_some(&self.picture)
    }

    /// The same, with the models of all the runs: the distances of the picture are of all of them.
    /// There are none when [`Shared::of`] made it.
    pub fn picture_and_models(&mut self, settings: &[Chosen]) -> Option<(&Picture, Vec<&Model>)> {
        self.show(settings)
            .then(|| (&self.picture, self.models.iter().collect()))
    }

    /// Shows the islands of the run with these settings. False when none has them.
    fn show(&mut self, settings: &[Chosen]) -> bool {
        if self.picture.layout.is_ok() {
            let chosen = chosen(settings);
            let Some((_, islands)) = self.runs.iter().find(|(values, _)| *values == chosen) else {
                return false;
            };
            self.picture.shown = islands.clone();
        }
        true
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
