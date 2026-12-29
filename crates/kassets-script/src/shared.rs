//! The settings of a script that share its one picture: see `docs/one-picture.md`.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::time::{Duration, Instant};

use kassets_core::Limits;
use kassets_core::distances::{self, Distances};
use kassets_core::export::one::{self, Pictures};
use kassets_core::export::painting::{self, Contents, Run};
use kassets_core::layout::{self, Picture, Signs};
use kassets_core::made_of::MadeOf;
use kassets_core::model::{Model, TextureSource};
use kassets_core::solids::Detail;

use crate::words::plain;
use crate::{Asked, Chosen, Given, Made};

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
    /// What the materials of each run give the engine, by their keys, in the order of the runs.
    numbers: Vec<BTreeMap<String, f32>>,
    /// The images that the signs of each run lay, in the order of the runs.
    signs: Vec<Signs>,
    /// As the script asks it: the picture may be at half its density.
    wanted: layout::Asked,
    /// The settings that share it, as `picture.settings` writes them: when a run gives no model,
    /// they still say which settings have a picture of their own.
    sharing: Vec<BTreeMap<String, Given>>,
    /// A file is placed in one of the runs: no setting has a picture then.
    is_refused: bool,
    /// What the models kept take in memory, counted as [`bytes_of`] does.
    held: u64,
}

/// The run of the setting that is exported, as [`Shared::in_picture`] takes it.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub model: &'a Model,
    pub made_of: &'a MadeOf,
    pub settings: &'a [Chosen],
    /// What its materials give the engine, by their keys.
    pub numbers: &'a BTreeMap<String, f32>,
    /// The images its signs lay.
    pub signs: &'a Signs,
}

impl<'a> From<&'a Made> for Shown<'a> {
    fn from(made: &'a Made) -> Self {
        Self {
            model: &made.reading.model,
            made_of: &made.made_of,
            settings: &made.settings,
            numbers: &made.numbers,
            signs: &made.signs,
        }
    }
}

/// A model of a script in its one picture: see [`Shared::in_picture`].
#[derive(Clone, Debug)]
pub struct InPicture {
    /// Laid in the picture, with the materials of the script still: see [`one::in_picture`].
    pub model: Model,
    pub pictures: Pictures,
    /// What is said beside: a picture of its own, a density halved, what the pictures do not hold.
    pub said: Vec<String>,
}

impl Shared {
    /// Runs the script for the settings that share its picture, one after the other, at `detail`,
    /// and lays them: the script as written, then each of `sharing`. Only their islands are kept.
    pub fn of<E: fmt::Display>(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        run: impl FnMut(&Asked) -> Result<Made, E>,
    ) -> Self {
        Self::made(wanted, sharing, detail, false, run)
    }

    /// The same, and their models are kept, in the order of the runs, for whatever paints the
    /// distances: see [`Shared::picture_and_models`].
    pub fn with_models<E: fmt::Display>(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        run: impl FnMut(&Asked) -> Result<Made, E>,
    ) -> Self {
        Self::made(wanted, sharing, detail, true, run)
    }

    fn made<E: fmt::Display>(
        wanted: layout::Asked,
        sharing: &[BTreeMap<String, Given>],
        detail: Detail,
        keep: bool,
        mut run: impl FnMut(&Asked) -> Result<Made, E>,
    ) -> Self {
        let start = Instant::now();
        let mut islands = Vec::new();
        let mut runs: Vec<(Vec<Given>, Range<usize>)> = Vec::new();
        let mut models = Vec::new();
        let mut numbers = Vec::new();
        let mut signs = Vec::new();
        let mut contents = Contents::default();
        let mut held = 0_u64;
        // Within the memory of an export, which paints the pictures with what is left.
        let most = Limits::default().memory;
        let unmade = |why: String, is_refused: bool| Self {
            picture: Picture::unmade(wanted, why),
            runs: Vec::new(),
            models: Vec::new(),
            numbers: Vec::new(),
            signs: Vec::new(),
            wanted,
            sharing: sharing.to_vec(),
            is_refused,
            held: 0,
        };
        let written = BTreeMap::new();
        for (at, settings) in [&written].into_iter().chain(sharing).enumerate() {
            let name = match at {
                0 => "the script as written".to_owned(),
                _ => format!("picture.settings ({})", values(settings)),
            };
            if start.elapsed() >= LONGEST {
                let longest = LONGEST.as_secs();
                return unmade(
                    format!("{name}: not made, the others took {longest} s already"),
                    false,
                );
            }
            let asked = Asked {
                settings: settings.clone(),
                detail,
                ..Asked::default()
            };
            let made = match run(&asked) {
                Ok(made) => made,
                Err(error) => return unmade(format!("{name}: no model, {error}"), false),
            };
            // One picture takes only what a script made: a file placed in any setting refuses it all.
            if let Some(why) = distances::placed_file(&made.reading.model, &made.made_of) {
                return unmade(format!("{name}: {why}"), true);
            }
            let chosen = chosen(&made.settings);
            // Made the same, it is the same islands.
            if runs.iter().any(|(values, _)| *values == chosen) {
                continue;
            }
            let from = islands.len();
            let model = &made.reading.model;
            islands.extend(layout::islands(model, wanted, &made.signs));
            // A material of one name that paints otherwise in another run has texels of its own.
            contents.tell(model, &mut islands[from..], &made.numbers, &made.signs);
            runs.push((chosen, from..islands.len()));
            numbers.push(made.numbers);
            signs.push(made.signs);
            if keep {
                // Counted before it is kept.
                held = held.saturating_add(bytes_of(&made.reading.model));
                if held > most {
                    let most = most >> 30;
                    return unmade(
                        format!(
                            "{name}: not kept, the models of the settings take more than {most} \
                             GiB together"
                        ),
                        false,
                    );
                }
                models.push(made.reading.model);
            }
        }
        Self {
            picture: Picture::laid(wanted, islands),
            runs,
            models,
            numbers,
            signs,
            wanted,
            sharing: sharing.to_vec(),
            is_refused: false,
            held,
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

    /// The model that the script `name` made, `shown`, in the picture, and the pictures painted: the
    /// picture of its own when its settings are not among those that share it. The models of the runs
    /// are needed: see [`Shared::with_models`]. Takes seconds for a large model: away from the window.
    /// `still_wanted` is asked all along. An error says in a sentence why there is none.
    pub fn in_picture(
        &mut self,
        shown: Shown,
        name: &str,
        limits: &Limits,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<InPicture, String> {
        let mut said = Vec::new();
        let own;
        let (picture, models, ranges, at, numbers, signs) = if self.show(shown.settings) {
            let chosen = chosen(shown.settings);
            let at = self.runs.iter().position(|(values, _)| *values == chosen);
            let ranges = self.runs.iter().map(|(_, islands)| islands.clone());
            let models: Vec<&Model> = self.models.iter().collect();
            let ranges: Vec<Range<usize>> = ranges.collect();
            let numbers: Vec<&BTreeMap<String, f32>> = self.numbers.iter().collect();
            let signs: Vec<&Signs> = self.signs.iter().collect();
            (
                &self.picture,
                models,
                ranges,
                at.unwrap_or(0),
                numbers,
                signs,
            )
        } else {
            let changed = self.changed(shown.settings);
            said.push(format!(
                "{name} ({changed}) is not among picture.settings: it has a picture of its own"
            ));
            let model = shown.model;
            own = match distances::placed_file(model, shown.made_of) {
                Some(why) => Picture::unmade(self.wanted, why),
                None => Picture::of(model, self.wanted, shown.signs),
            };
            let numbers = vec![shown.numbers];
            let signs = vec![shown.signs];
            let ranges = vec![own.shown.clone()];
            (&own, vec![model], ranges, 0, numbers, signs)
        };
        let layout = picture.layout.as_ref();
        let layout = layout.map_err(|why| format!("one picture is not laid: {why}"))?;
        said.extend(picture.halved(name));
        let distances = Distances::of(&models, picture.asked, still_wanted);
        let distances = distances.map_err(|why| format!("its distances are not painted: {why}"))?;
        let runs = models.iter().zip(&ranges).zip(numbers).zip(signs);
        let runs = runs.map(|(((model, islands), numbers), signs)| Run {
            model,
            islands: islands.clone(),
            numbers,
            signs,
        });
        let runs: Vec<Run> = runs.collect();
        // The models and the distances are counted in the same memory as the pictures: the two bytes
        // of each distance, and the three of their picture with the file made of it.
        let distances_held = distances.texels.len() as u64 * 9;
        let left = Limits {
            memory: limits
                .memory
                .saturating_sub(self.held)
                .saturating_sub(distances_held),
            ..limits.clone()
        };
        let mut painted = painting::paint(&runs, picture, &left, still_wanted)?;
        said.append(&mut painted.lost);
        let pictures = painted.into_pictures(&distances, still_wanted)?;
        let model = one::in_picture(models[at], picture, layout, &distances.settings[at]);
        Ok(InPicture {
            model,
            pictures,
            said,
        })
    }

    /// Shows the islands of the run with these settings. False when none has them.
    fn show(&mut self, settings: &[Chosen]) -> bool {
        if self.picture.layout.is_err() {
            // The runs that failed are of those that share the picture: another setting has a
            // picture of its own, and needs none of them. A placed file refuses them all.
            return self.is_refused || self.is_shared(settings);
        }
        let chosen = chosen(settings);
        let Some((_, islands)) = self.runs.iter().find(|(values, _)| *values == chosen) else {
            return false;
        };
        self.picture.shown = islands.clone();
        true
    }

    /// Whether these settings are those of the script as written or of one of `picture.settings`,
    /// by what they ask and not by their runs.
    fn is_shared(&self, settings: &[Chosen]) -> bool {
        let written = BTreeMap::new();
        let mut asked = [&written].into_iter().chain(&self.sharing);
        asked.any(|asked| {
            let named = |name: &String| settings.iter().any(|it| it.setting.name == *name);
            asked.keys().all(named)
                && settings.iter().all(|it| {
                    asked.get(&it.setting.name).unwrap_or(&it.setting.written) == &it.value
                })
        })
    }

    /// The settings that are not as the script is written: `width=0.6`.
    pub fn changed(&self, settings: &[Chosen]) -> String {
        let written = self.runs.first().map(|(values, _)| values);
        // Without a run as written, as the script writes them.
        let changed = settings.iter().enumerate().filter(|(at, chosen)| {
            let written = written.map_or(Some(&chosen.setting.written), |it| it.get(*at));
            written != Some(&chosen.value)
        });
        let changed = changed.map(|(_, it)| (it.setting.name.clone(), it.value.clone()));
        values(&changed.collect())
    }
}

/// What a model takes in memory: its geometry and the pictures inside it.
fn bytes_of(model: &Model) -> u64 {
    let surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    let geometry = surfaces.map(|surface| {
        let sets: usize = surface.uv_sets.iter().map(Vec::len).sum();
        let bytes = (surface.positions.len() + surface.normals.len()) * 12
            + (surface.tangents.len() + surface.colours.len()) * 16
            + sets * 8
            + surface.triangles.len() * 12;
        bytes as u64
    });
    let pictures = model.textures.iter().map(|texture| match &texture.source {
        TextureSource::Embedded(bytes) => bytes.len() as u64,
        _ => 0,
    });
    geometry.chain(pictures).sum()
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
