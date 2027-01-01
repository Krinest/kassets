//! `ka inspect`: what a model contains.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::changes::{Changes, Known, Places};
use kassets_core::distances::{self, Distances};
use kassets_core::engine::breaks::{
    Breaks, Together, Unbroken, hardly_breaks, in_several, too_much,
};
use kassets_core::export::one::Drawn;
use kassets_core::facts::{
    self, Facts, MaterialFacts, Memory, PartFacts, PiecesFacts, SourceFacts, TextureFacts,
};
use kassets_core::fixings::{self, Cut, FixingFacts, Near};
use kassets_core::folder::FolderError;
use kassets_core::glam::{DMat2, DVec2, DVec3};
use kassets_core::layout::{Picture, Signs, Texels};
use kassets_core::made_of::{MadeOf, ModelKind, PartKind, own_identity};
use kassets_core::matters;
use kassets_core::model::{Material, Surface};
use kassets_core::project;
use kassets_core::ropes::{self, RopeFacts};
use kassets_core::same::Same;
use kassets_core::scripts::{self, is_script};
use kassets_core::sizes::Correction;
use kassets_core::solids::{Detail, Resting, Unrested, grouped, rests, too_many_at_one_place};
use kassets_core::threads::cores;
use kassets_core::times;
use kassets_core::{Finding, FindingKind, Folder, Limits, Model, Reading, read_model, zones};
use kassets_render::{memory, memory_in_picture};
use kassets_script::motions::Runs;
use kassets_script::{Chosen, PutByHand, Shared, Sleeping, plain};
use serde::{Serialize, Serializer};

use crate::asked::{Asked, Making, Opened};
use crate::export;
use crate::kept_pieces;
use crate::named::Named;
use crate::output::{self, Code, Failure, bytes, length, shown};
use crate::script::{self, Row, Script, SettingFacts};
use crate::tried::{KeptFacts, TriedFacts, kept_in_words};
use crate::tries;
use crate::variants::{self, Entry, Unread};

#[derive(Args)]
pub struct Options {
    /// The model: FBX, GLB or glTF, or the script that makes it, which is run
    model: PathBuf,
    /// The folder files may be read from, when the textures are not beside the model
    /// [default: the folder of the model]
    #[arg(long)]
    folder: Option<PathBuf>,
    #[command(flatten)]
    making: Making,
    /// With a variant of the model, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    variant: Option<String>,
    /// With the changes tried in the window on the model, or on the variant
    #[arg(long)]
    trial: bool,
    /// With the movements of a script noted: the parts that each one moves, and how many moments, or
    /// why it is refused. The script is run again along each of them
    #[arg(long)]
    motions: bool,
    /// With the parts of a script broken as their matters ask, in a project that turns `destruction` on: how
    /// many pieces each one gives, or why it is not broken. The script is run once more
    #[arg(long)]
    pieces: bool,
}

#[derive(Serialize)]
struct Inspection {
    /// From the opened folder.
    model: String,
    /// What corrected its size.
    correction: Option<Correction>,
    /// Those of a script, with the values it was run with. None for a file.
    #[serde(serialize_with = "as_facts")]
    settings: Option<Vec<Chosen>>,
    /// `fine` or `light`. None for a file.
    detail: Option<&'static str>,
    /// What an engine holds it by: see [`model_id`].
    id: String,
    /// What the script says the model is. None for a file, and for a script that says nothing.
    kind: Option<ModelKind>,
    /// Whether the script says that the model is of use alone, though others place it.
    standalone: bool,
    /// The one picture its script asks for. None for a file, and for a script that asks none.
    picture: Option<PictureFacts>,
    /// Those its script declares. None for a file.
    motions: Option<Vec<MotionFacts>>,
    /// Each sign once on each part that shows it. None for a file.
    signs: Option<Vec<SignFacts>>,
    /// The occurrences that something is tried on, by their keys. None for a file.
    tried: Option<Vec<TriedFacts>>,
    /// Those that a hand placed, in the order of their text. None for a file.
    placed: Option<Vec<PlacedFacts>>,
    /// The one that was asked for.
    variant: Option<Named>,
    /// What is tried on it was asked for.
    trial: bool,
    /// Whether the project turns on the module that its matters, or its fixings, ask for. None when nothing asks.
    destruction: Option<bool>,
    /// What its points hold, in their order.
    fixings: Vec<FixingFacts>,
    /// Its ropes, in the order of their parts, with what they are tied to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ropes: Vec<RopeFacts>,
    /// Whether they hold something but a rope: it may not have been looked at.
    #[serde(skip)]
    has_fixings: bool,
    /// Where the pieces stopped being counted. None when they all were, or when it was not asked.
    pieces_stopped: Option<PiecesStopped>,
    /// What the pieces of two parts rest on, once they are all counted.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rests: Vec<RestFacts>,
    /// What goes too deep into another part to rest on it, then.
    #[serde(skip_serializing_if = "Option::is_none")]
    sunk: Option<SunkFacts>,
    /// What nearly touches another part, and rests on nothing, then.
    #[serde(skip_serializing_if = "Option::is_none")]
    near: Option<NearFacts>,
    #[serde(flatten)]
    facts: Facts,
    /// On a graphics card.
    memory_bytes: Memory,
    same: Groups,
    /// By name.
    variants: Vec<Entry>,
    unread_variants: Vec<Unread>,
}

/// A piece that a hand placed: described in `docs/cli.md`.
#[derive(Serialize)]
struct PlacedFacts {
    /// The path of the part.
    part: String,
    /// The line of its table in the text of the places.
    line: usize,
    at: Option<[f64; 3]>,
    turn: f64,
    /// Where the script puts it.
    given: Option<[f64; 3]>,
    model: Option<String>,
    /// What the text makes it with: that is not of the script.
    #[serde(flatten)]
    kept: KeptFacts,
    /// The same, for the text.
    #[serde(skip)]
    made_with: String,
}

impl PlacedFacts {
    fn of(put: &PutByHand) -> Self {
        Self {
            part: put.key.clone(),
            line: put.line,
            at: put.at,
            turn: put.turn,
            given: put.given,
            model: put.model.clone(),
            kept: KeptFacts::of(&put.with),
            made_with: kept_in_words(&put.with),
        }
    }
}

/// The part that was too much with those before it. Those after it have a count only when they break as one of
/// these does.
#[derive(Serialize)]
struct PiecesStopped {
    /// By its path.
    at: String,
    why: String,
}

/// What the pieces of two parts rest on, as a build says it: described in `docs/cli.md`.
#[derive(Serialize)]
struct RestFacts {
    /// The paths of the two parts, the first one first.
    between: [String; 2],
    pieces: Vec<RestRow>,
}

/// The two parts whose pieces go too deep into each other to rest: described in `docs/cli.md`.
#[derive(Serialize)]
struct SunkFacts {
    /// How many two parts.
    count: usize,
    /// The paths of the two that go the deepest, the first one first.
    deepest: [String; 2],
    /// How deep, in metres.
    depth: f64,
}

/// The two parts whose pieces nearly touch and rest on nothing: described in `docs/cli.md`.
#[derive(Serialize)]
struct NearFacts {
    /// How many two parts.
    count: usize,
    /// The paths of the two that are the nearest, the first one first.
    nearest: [String; 2],
    /// How far apart, in metres.
    gap: f64,
}

/// What the pieces of two parts rest on, what goes too deep to rest, and what nearly touches.
#[derive(Default)]
struct Rests {
    rests: Vec<RestFacts>,
    sunk: Option<SunkFacts>,
    near: Option<NearFacts>,
}

/// Two pieces: their numbers in their parts, the area, the centre and the direction from the first to the second, in
/// the space of the first part.
type RestRow = (u32, u32, f64, f64, f64, f64, f64, f64, f64);

/// A movement that a script declares.
#[derive(Serialize)]
struct MotionFacts {
    name: String,
    setting: String,
    from: f64,
    to: f64,
    seconds: f64,
    /// What was noted along it. None when it was not asked for.
    noted: Option<NotedFacts>,
}

#[derive(Serialize)]
struct NotedFacts {
    /// Those that move, by their paths.
    parts: Vec<String>,
    moments: usize,
    /// Why it is refused. None when it is noted.
    error: Option<String>,
}

/// The one picture of a script, as it is laid.
#[derive(Serialize)]
struct PictureFacts {
    /// Texels by metre.
    density: u32,
    /// None when its islands are not laid.
    width: Option<u32>,
    height: Option<u32>,
    /// How much of it is on a triangle, in percent. None when it is not counted.
    on_triangles: Option<f64>,
    /// Why its islands are not laid. None when they are.
    not_laid: Option<String>,
    /// That its texels by metre were halved to fit, as the export says it. None when they were not.
    halved: Option<String>,
    /// Whether it is that of the settings that share it. When it is not, it is the model's own.
    shared: bool,
    /// What the text says when it is not.
    #[serde(skip)]
    own: Option<String>,
    /// Each rectangle with texels of its own, the highest first.
    islands: Vec<IslandFacts>,
    /// The materials that are kept beside the one of the picture, by their keys.
    apart: Vec<String>,
    /// None when the picture is not laid.
    distances: Option<DistancesFacts>,
    /// The texels of a pixel of a sign: 1, or less when the picture was halved.
    #[serde(skip)]
    by_pixel: f64,
}

/// An image laid on a part.
#[derive(Serialize)]
struct SignFacts {
    part: String,
    /// From the opened folder.
    image: String,
    /// Across and down, in metres, as it lies on its largest triangle, to the micrometre.
    size: [f64; 2],
    /// Across and down: its pixels, or fewer in one picture that was halved.
    texels: [u32; 2],
}

/// The signs of a model, whose texels each have `by_pixel` of a pixel.
fn signs_of(folder: &Folder, model: &Model, signs: &Signs, by_pixel: f64) -> Vec<SignFacts> {
    let mut found = Vec::new();
    for (at, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh else { continue };
        let world = part.world.as_dmat4();
        // By material: the area of the largest triangle on the image, and the metres of the sign by it.
        let mut largest: BTreeMap<usize, (f64, [f64; 2])> = BTreeMap::new();
        for surface in &model.meshes[mesh].surfaces {
            let Some(material) = surface.material else {
                continue;
            };
            let (Some(signed), Some(spots)) = (signs.get(&material), surface.uv_sets.get(1)) else {
                continue;
            };
            let pixels = DVec2::from(signed.pixels.map(f64::from));
            for triangle in &surface.triangles {
                let place =
                    |at: u32| world.transform_point3(surface.positions[at as usize].as_dvec3());
                let [a, b, c] = triangle.map(place);
                let [u, v, w] = triangle.map(|at| spots[at as usize].as_dvec2() * pixels);
                let [right, down] = [v - u, w - u];
                let area = right.perp_dot(down).abs();
                let known = largest.get(&material).map_or(0.0, |(area, _)| *area);
                if !(area > known && area.is_finite()) {
                    continue;
                }
                // From a pixel to metres: the sides of the triangle over those it has on the image.
                let inverse = DMat2::from_cols(right, down).inverse();
                let [one, other] = [b - a, c - a];
                let across = one * inverse.x_axis.x + other * inverse.x_axis.y;
                let downward = one * inverse.y_axis.x + other * inverse.y_axis.y;
                let size = [across.length() * pixels.x, downward.length() * pixels.y];
                largest.insert(material, (area, size.map(|it| (it * 1e6).round() / 1e6)));
            }
        }
        for (material, (_, size)) in largest {
            let signed = &signs[&material];
            found.push(SignFacts {
                part: model.part_path(at),
                image: facts::relative(folder, &signed.image),
                size,
                texels: signed
                    .pixels
                    .map(|it| (f64::from(it) * by_pixel).ceil() as u32),
            });
        }
    }
    found
}

/// The picture of how far each place is from an edge and a hollow.
#[derive(Serialize)]
struct DistancesFacts {
    texels_by_metre: f64,
    /// In metres: 255 in the picture.
    reach: f32,
    /// None when it is not painted.
    width: Option<u32>,
    height: Option<u32>,
    /// Why it is not painted. None when it is.
    not_painted: Option<String>,
}

impl DistancesFacts {
    /// `models` are those of all the settings that share the picture: its reach is the largest one's.
    fn of(models: &[&Model], picture: &Picture) -> Self {
        let painted = Distances::of(models, picture.asked, &|| true);
        Self {
            texels_by_metre: distances::by_metre(picture.asked),
            reach: distances::reach(models),
            width: painted.as_ref().ok().map(|it| it.width),
            height: painted.as_ref().ok().map(|it| it.height),
            not_painted: painted.err().map(|why| why.to_string()),
        }
    }
}

/// A rectangle of the picture, and the islands that lie in it.
#[derive(Serialize)]
struct IslandFacts {
    material: String,
    /// None for a plain material, each of whose islands has its own to fit in its block, and for a sign.
    texels_by_metre: Option<f64>,
    /// For a sign, the texels of a pixel of its image: 1, or less in a picture that was halved.
    texels_by_pixel: Option<f64>,
    /// Where it starts and its size, its margin included, in texels.
    at: [u32; 2],
    size: [u32; 2],
    islands: usize,
}

impl PictureFacts {
    /// `own` says why it is the model's own, when it is not shared. `models` are those whose
    /// distances the picture holds: that of the model shown, among them.
    /// `name` is that of the model.
    fn of(
        (name, model): (&str, &Model),
        models: &[&Model],
        picture: &Picture,
        own: Option<String>,
    ) -> Self {
        let laid = picture.layout.as_ref();
        let on = picture.on_triangles(model);
        let share = laid.ok().zip(on).map(|(layout, on)| {
            let all = u64::from(layout.width) * u64::from(layout.height);
            (on as f64 / all as f64 * 1000.0).round() / 10.0
        });
        let rectangles = picture.rectangles().unwrap_or_default();
        let islands = rectangles.into_iter().map(|rectangle| IslandFacts {
            material: rectangle.material.to_owned(),
            texels_by_metre: match rectangle.texels {
                Texels::ByMetre(by_metre) => Some(by_metre),
                Texels::Plain | Texels::ByPixel(_) => None,
            },
            texels_by_pixel: match rectangle.texels {
                Texels::ByPixel(by_pixel) => Some(by_pixel),
                Texels::Plain | Texels::ByMetre(_) => None,
            },
            at: rectangle.at,
            size: rectangle.size,
            islands: rectangle.islands,
        });
        let is_apart = |it: &&Material| it.is_apart || Drawn::of(it) != Drawn::Opaque;
        let apart = model.materials.iter().filter(is_apart);
        Self {
            density: picture.asked.density,
            width: laid.ok().map(|it| it.width),
            height: laid.ok().map(|it| it.height),
            on_triangles: share,
            not_laid: laid.err().map(ToString::to_string),
            halved: picture.halved(name),
            shared: own.is_none(),
            own,
            islands: islands.collect(),
            apart: apart.map(Material::key).collect(),
            distances: laid.is_ok().then(|| DistancesFacts::of(models, picture)),
            by_pixel: picture.islands[picture.shown.clone()]
                .iter()
                .find_map(|island| match island.texels {
                    Texels::ByPixel(by_pixel) => Some(by_pixel),
                    Texels::Plain | Texels::ByMetre(_) => None,
                })
                .unwrap_or(1.0),
        }
    }
}

/// The parts that are the same, in the order of the model.
#[derive(Serialize)]
struct Groups {
    groups: Vec<Vec<Twin>>,
    /// False when a limit was reached: others may be the same.
    complete: bool,
}

/// One of several parts that are the same.
#[derive(Serialize)]
struct Twin {
    path: String,
    /// Said from the first one.
    mirrored: bool,
    /// Its place among the parts.
    #[serde(skip)]
    part: usize,
}

impl Groups {
    /// `became` is what each part is now, when changes were put on the model.
    fn of(same: &Same, became: Option<&[Option<usize>]>, parts: &[PartFacts]) -> Self {
        let now = |part: usize| became.map_or(Some(part), |became| became[part]);
        let groups = same.groups().iter().filter_map(|group| {
            let there = group.iter();
            let there = there.filter_map(|twin| Some((now(twin.part)?, twin.mirrored)));
            let there: Vec<(usize, bool)> = there.collect();
            let &(_, first) = there.first()?;
            let twins = there.iter().map(|&(part, mirrored)| Twin {
                path: parts[part].path.clone(),
                mirrored: mirrored != first,
                part,
            });
            (there.len() > 1).then(|| twins.collect())
        });
        Self {
            groups: groups.collect(),
            complete: same.is_complete(),
        }
    }
}

fn as_facts<S: Serializer>(all: &Option<Vec<Chosen>>, serializer: S) -> Result<S::Ok, S::Error> {
    let all = all.as_ref();
    let facts = all.map(|all| all.iter().map(SettingFacts::from).collect::<Vec<_>>());
    facts.serialize(serializer)
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let model = &options.model;
    let asked = Asked {
        model,
        folder: options.folder.as_deref(),
        making: &options.making,
        variant: options.variant.as_deref(),
        trial: options.trial,
    };
    let inspection = inspect(&asked, options.motions, options.pieces)?;
    let findings = &inspection.facts.findings;
    let code = if findings.iter().any(|finding| finding.kind.is_error()) {
        Code::ModelErrors
    } else {
        Code::Done
    };
    let file = model.to_string_lossy();
    for unread in &inspection.unread_variants {
        let message = &unread.message;
        output::message_line("warning", Some(&unread.file), Some("variant"), message);
    }
    if !json {
        return Ok(output::print(&text(&inspection), code));
    }
    for finding in findings {
        let message = counted(finding);
        output::message_line("warning", Some(&file), Some(&finding.place), &message);
    }
    Ok(output::print_document(&inspection, code))
}

/// `noting` is `--motions`, and `breaking` is `--pieces`.
fn inspect(asked: &Asked, noting: bool, breaking: bool) -> Result<Inspection, Failure> {
    let model = asked.model;
    let script = is_script(model).then(|| Script::named(model, asked.folder));
    let script = script.transpose()?;
    let opened = match &script {
        Some(script) => asked.open_script(script)?,
        None => asked.open(&Limits::default())?,
    };
    let (motions, of_motions) = match &script {
        Some(script) => {
            let (motions, of_motions) = motions_of(script, &opened, noting)?;
            (Some(motions), of_motions)
        }
        None => (None, Vec::new()),
    };
    // Those of the model before its changes: what a variant hides is not gone.
    let places = Places::of(&opened.reading.model);
    // Of that one too: a copy that a variant paints otherwise is still a copy.
    let same = Same::of_model(&opened.reading.model);
    // Of the model as its script gives it: a variant does not change the picture of its settings.
    let picture = opened.picture.zip(script.as_ref()).map(|(wanted, script)| {
        let run = |asked: &kassets_script::Asked| script.run(asked).map(|(made, _)| made);
        let sharing = &opened.sharing;
        // Their models are kept: the distances are those of all the settings that share the picture.
        let mut shared = Shared::with_models(wanted, sharing, asked.making.detail(), run);
        let model = &opened.reading.model;
        let name = asked
            .model
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        // With a part that is tried, it is none of those that share it, whatever its settings.
        if opened.tried.is_empty()
            && let Some((picture, models)) = shared.picture_and_models(&opened.settings)
        {
            return PictureFacts::of((&*name, model), &models, picture, None);
        }
        let mut changed = shared.changed(&opened.settings);
        if !opened.tried.is_empty() {
            let before = if changed.is_empty() { "" } else { ", " };
            changed.push_str(&format!("{before}with what is tried"));
        }
        let own = format!(
            "{name} ({changed}) is not among picture.settings: it has a picture of its own"
        );
        // One picture takes only what a script made, and the model has a picture of its own too.
        let alone = match distances::placed_file(model, &opened.made_of) {
            Some(why) => Picture::unmade(wanted, why),
            None => Picture::of(model, wanted, &opened.signs),
        };
        PictureFacts::of((&*name, model), &[model], &alone, Some(own))
    });
    let by_pixel = picture.as_ref().map_or(1.0, |picture| picture.by_pixel);
    let signs = script.as_ref().map(|_| {
        let model = &opened.reading.model;
        signs_of(&opened.folder, model, &opened.signs, by_pixel)
    });
    // Before a variant takes parts away: what it hides is said.
    let fixings = fixings_of(&opened.reading.model, &opened.made_of, &opened.changes);
    let (mut fixings, unseen) = match fixings {
        Ok(known) => known,
        Err(what) => (Vec::new(), vec![fixings::not_looked_at(&what)]),
    };
    let dressed = (&opened.reading.model, &opened.changes);
    let ropes = ropes_of(dressed, &opened.made_of, &fixings);
    // As a build does, which goes by what the script says: a variant may hide all that asks.
    let mut holding = opened.made_of.fixings.iter();
    let has_fixings = holding.any(|it| !opened.made_of.is_on_rope(it));
    let by_fixings = has_fixings.then(|| destruction(&opened.folder, &opened.made_of));
    let tried = script.as_ref().map(|_| TriedFacts::of(&opened));
    let placed = opened.placed.iter().map(PlacedFacts::of);
    let placed = script.is_some().then(|| placed.collect());
    let is_dressed = !opened.reading.model.dressed.is_empty();
    let is_changed =
        asked.trial || opened.variant.is_some() || asked.making.has_zones() || is_dressed;
    let seen = is_changed.then(|| export::seen(asked, &opened));
    let seen = seen.transpose()?;
    let mut sleeping = Sleeping::default();
    let known = |changes: &Changes| match &script {
        Some(script) => script.known(&mut sleeping, &places, changes),
        None => Known::default(),
    };
    let model_places = (&opened.reading.model, &places);
    let of_model = variants::of_model(&opened.folder, &opened.real, model_places, known);
    let (mut reading, mut made_of) = (opened.reading, opened.made_of);
    let mut became = None;
    if let Some(seen) = seen {
        export::say(model, &[], &seen.lost);
        reading.model = seen.model;
        made_of = made_of.left(&seen.became);
        became = Some(seen.became);
    }
    let mut facts = match &script {
        Some(script) => {
            // Those of the model as the script gives it: a variant that hides a part moves the others.
            let lines = opened.lines.as_ref().filter(|_| !is_changed);
            script.facts_of(&reading, &made_of, lines)?
        }
        None => Facts::of(model, &reading, &opened.folder)?,
    };
    facts.findings.extend(of_motions);
    facts
        .findings
        .extend(ropes.iter().flat_map(RopeFacts::findings));
    // A rope falls in the game that breaks nothing too.
    let is_said = |fixing: &FixingFacts| fixing.on_rope && fixing.left_out.is_some();
    let of_ropes = fixings.iter().filter(|it| is_said(it));
    facts
        .findings
        .extend(of_ropes.flat_map(FixingFacts::findings));
    facts.findings.extend(unseen);
    let by_parts = || destruction(&opened.folder, &made_of);
    let asked_for = by_fixings.or_else(|| made_of.asks_for_destruction().then(by_parts));
    let destruction = asked_for.map(|(is_on, found)| {
        facts.findings.extend(found);
        is_on
    });
    let (mut pieces_stopped, mut rests) = (None, Rests::default());
    if breaking {
        // As a build does: nobody chose.
        let mut findings = facts.findings.iter();
        if let Some(unsaid) = findings.find(|it| it.kind == FindingKind::ModuleNotSaid) {
            return Err(module_not_said(model, unsaid));
        }
        if let (Some(true), Some(script), Some(run_with)) = (destruction, &script, &opened.run_with)
        {
            let changed = (&opened.changes, became.as_deref());
            let into = (&mut facts.parts[..], &mut fixings[..], &mut facts.findings);
            let rested = count_pieces(script, run_with, &opened.folder, changed, into)?;
            (pieces_stopped, rests) = rested;
            let others = fixings.iter().filter(|it| !is_said(it));
            facts
                .findings
                .extend(others.flat_map(FixingFacts::findings));
        }
    }
    // What its export takes, in its one picture when it is laid.
    let laid = picture.as_ref().and_then(|it| it.width.zip(it.height));
    let memory_bytes = match laid {
        Some(size) => memory_in_picture(&opened.folder, &reading.model, size, &Limits::default()),
        None => memory(&opened.folder, &reading.model, &Limits::default()),
    };
    Ok(Inspection {
        model: facts::relative(&opened.folder, &opened.real),
        correction: opened.correction,
        settings: script.is_some().then_some(opened.settings),
        detail: script.is_some().then(|| match asked.making.detail() {
            Detail::Fine => "fine",
            Detail::Light => "light",
        }),
        id: model_id(&opened.folder, &opened.real, opened.id),
        kind: opened.kind,
        standalone: opened.standalone,
        picture,
        motions,
        signs,
        tried,
        placed,
        variant: opened.variant.map(Named::from),
        trial: asked.trial,
        same: Groups::of(&same, became.as_deref(), &facts.parts),
        destruction,
        fixings,
        ropes,
        has_fixings,
        pieces_stopped,
        rests: rests.rests,
        sunk: rests.sunk,
        near: rests.near,
        facts,
        memory_bytes,
        variants: of_model.variants,
        unread_variants: of_model.unread,
    })
}

/// What an engine holds a model by: the path that its script says, or else its own.
fn model_id(folder: &Folder, real: &Path, said: Option<String>) -> String {
    said.unwrap_or_else(|| own_identity(project::root_of(folder), real))
}

/// Reads one model in the size the project says, and what corrected it. `real` is its real path.
pub(crate) fn read(
    folder: &Folder,
    model: &Path,
    real: &Path,
    limits: &Limits,
) -> Result<(Reading, Option<Correction>), Failure> {
    times::making(|| facts::relative(folder, real));
    let reading = times::spent(times::READ, || read_model(folder, model, limits))?;
    Ok(reading.corrected(project::size_of(folder, real)))
}

/// What the command says.
#[cfg(test)]
pub(crate) fn said(model: &Path) -> String {
    let asked = Asked {
        model,
        folder: None,
        making: &Making::default(),
        variant: None,
        trial: false,
    };
    text(&inspect(&asked, false, false).unwrap())
}

/// The movements of a script, each noted along its way when `noting`, as the script was run, and what
/// is to be said of them then.
fn motions_of(
    script: &Script,
    opened: &Opened,
    noting: bool,
) -> Result<(Vec<MotionFacts>, Vec<Finding>), Failure> {
    let mut said = Vec::new();
    let rest = match (&opened.run_with, noting && !opened.motions.is_empty()) {
        (Some(asked), true) => {
            let made = script.run(asked).map_err(|error| script.failure(error))?;
            Some((asked, made.0))
        }
        _ => None,
    };
    let mut runs = Runs::new(script.runs_at_once());
    let facts = opened.motions.iter().map(|motion| {
        let noted = rest.as_ref().map(|(asked, rest)| {
            let model = &rest.reading.model;
            let noted = || script.note(motion, rest, asked, &mut runs);
            match times::spent_with(times::MOTION, || motion.name.clone(), noted) {
                Ok(noted) => {
                    said.extend(tries::out_of_motion(motion, rest, &noted));
                    said.extend(tries::far_pivot(motion, model, &noted));
                    said.extend(tries::left_out(script, motion, rest, &noted));
                    NotedFacts {
                        parts: noted
                            .tracks
                            .iter()
                            .map(|track| model.part_path(track.part))
                            .collect(),
                        moments: noted.times.len(),
                        error: None,
                    }
                }
                Err(error) => NotedFacts {
                    parts: Vec::new(),
                    moments: 0,
                    error: Some(error.to_string()),
                },
            }
        });
        MotionFacts {
            name: motion.name.clone(),
            setting: motion.setting.clone(),
            from: motion.from,
            to: motion.to,
            seconds: motion.seconds,
            noted,
        }
    });
    let facts = facts.collect();
    Ok((facts, said))
}

/// Whether the project of a script that asks for pieces turns `destruction` on, and what is to be said when
/// nobody chose.
pub(crate) fn destruction(folder: &Folder, made_of: &MadeOf) -> (bool, Option<Finding>) {
    match project::modules(folder) {
        Ok(modules) => match modules.destruction {
            Some(is_on) => (is_on, None),
            None => (false, matters::not_said(made_of, project::root_of(folder))),
        },
        Err(error) => {
            let what = format!("{}: {error}. No module is on", project::FILE);
            let found = Finding::new(FindingKind::ModuleNotSaid, "", what);
            (false, Some(found))
        }
    }
}

pub(crate) fn module_not_said(model: &Path, unsaid: &Finding) -> Failure {
    let (kind, what) = ("module_not_said", unsaid.what.clone());
    Failure::of_kind(Code::ModelErrors, kind, Some(model), what)
}

/// What the parts of a script break into, once the changes are put on them. The model is as its run gave it,
/// with the shapes that are broken, and without its zones.
pub(crate) fn breaks_of(
    given: &Path,
    folder: &Folder,
    (model, made_of): (&Model, &MadeOf),
    changes: &Changes,
) -> Result<Breaks, Failure> {
    let (with_zones, _) = zones::on(model, changes);
    let looks = Places::of(&with_zones).looks(changes);
    Breaks::of(model, made_of, &looks, folder, &|| true).map_err(|error| {
        let what = error.to_string();
        Failure::of_kind(Code::ModelErrors, "too_large", Some(given), what)
    })
}

/// What the points of a model hold, once the changes are put on it, and what is said of those that are not looked at.
/// The model is as its run gave it, without its zones. An error is the sentence that says that none is.
fn fixings_of(
    model: &Model,
    made_of: &MadeOf,
    changes: &Changes,
) -> Result<(Vec<FixingFacts>, Vec<Finding>), String> {
    if made_of.fixings.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let (with_zones, _) = zones::on(model, changes);
    let looks = Places::of(&with_zones).looks(changes);
    fixings::facts(model, made_of, &looks, || true)
}

/// The ropes of a model, once the changes are put on it, by what [`fixings_of`] found of its fixings.
fn ropes_of(
    (model, changes): (&Model, &Changes),
    made_of: &MadeOf,
    fixings: &[FixingFacts],
) -> Vec<RopeFacts> {
    if made_of.ropes.iter().all(Option::is_none) {
        return Vec::new();
    }
    let (with_zones, _) = zones::on(model, changes);
    let looks = Places::of(&with_zones).looks(changes);
    ropes::facts(model, made_of, &looks, fixings, || true)
}

/// Breaks the parts of a script, and says of each what it gives. The script is run again with the shapes of
/// those parts, which a model does not keep. `became` is what each part is now, once the changes are put on it.
/// The parts of each model, those that no model that it places holds, have one limit, as in a build, where each model
/// is an output: it gives where it stopped, and what the pieces of two parts rest on when it did not. The fixings get
/// the pieces that carry them, or `findings` says why they do not.
fn count_pieces(
    script: &Script,
    run_with: &kassets_script::Asked,
    folder: &Folder,
    (changes, became): (&Changes, Option<&[Option<usize>]>),
    (parts, fixings, findings): (&mut [PartFacts], &mut [FixingFacts], &mut Vec<Finding>),
) -> Result<(Option<PiecesStopped>, Rests), Failure> {
    let asked = kassets_script::Asked {
        breaks: true,
        ..run_with.clone()
    };
    let (made, _) = script.run(&asked).map_err(|error| script.failure(error))?;
    let model = &made.reading.model;
    let all = breaks_of(script.given(), folder, (model, &made.made_of), changes)?;
    // The first part of each break, with what is said of it.
    let mut known: Vec<Option<(String, PiecesFacts)>> = vec![None; all.breaks.len()];
    // The breaks that a fixing is on, by the parts that it holds, and their pieces once they are known. Those of one
    // that is left out would allow more looks than a build does.
    let holding = made.made_of.fixings.iter().zip(fixings.iter());
    let holding = holding.filter(|(_, facts)| facts.left_out.is_none());
    let held = holding.flat_map(|(fixing, _)| fixing.ends.all().iter().map(|end| end.part));
    let break_of: HashMap<usize, usize> = held
        .filter_map(|part| match &all.parts[part] {
            Some(Ok(own)) => Some((part, own.at)),
            _ => None,
        })
        .collect();
    let on_fixings: HashSet<usize> = break_of.values().copied().collect();
    let mut near: HashMap<usize, Near> = HashMap::new();
    // The breaks that are in several that touch nowhere, or that hardly break, each with the places in `findings` of
    // what is said of it, and those places by what is said: a hundred benches may be broken each in its own way, and
    // are said once.
    let mut apart: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut said_apart: HashMap<String, usize> = HashMap::new();
    let kept = kept_pieces::kept();
    let output = outputs_of(model, &made.made_of);
    // Each output has all of the limit to itself, as when the build breaks it, the one after the other.
    let mut togethers: HashMap<Option<usize>, Together> = HashMap::new();
    let mut stopped = None;
    let mut to_break: HashMap<Option<usize>, usize> = HashMap::new();
    for (part, asked) in all.parts.iter().enumerate() {
        if asked.as_ref().is_some_and(Result::is_ok) {
            *to_break.entry(output[part]).or_default() += 1;
        }
    }
    let mut done: HashMap<Option<usize>, usize> = HashMap::new();
    // The envelopes of each break, and the parts that have pieces with their breaks, in their order.
    let mut envelopes: HashMap<usize, Vec<Surface>> = HashMap::new();
    let mut broken_parts: Vec<(usize, usize, usize)> = Vec::new();
    // The parts that are broken where they are counted are in it, and say what was taken from the cache too.
    times::spent(times::PIECES, || {
        // Those of the parts that the changes took away too: they are few, and say nothing of the others.
        let ahead = Together::keeping(kept.clone());
        let mut ahead = ahead.ahead(all.breaks.iter().collect(), &|| true, cores());
        for (before, asked) in all.parts.into_iter().enumerate() {
            let now = became.map_or(Some(before), |became| became[before]);
            let (Some(now), Some(asked)) = (now, asked) else {
                continue;
            };
            let of = output[before];
            let together = togethers
                .entry(of)
                .or_insert_with(|| Together::keeping(kept.clone()));
            let done = done.entry(of).or_default();
            let part = &mut parts[now];
            let at = asked.as_ref().ok().map(|own| own.at);
            part.pieces = Some(match asked {
                Err(why) => PiecesFacts {
                    why: Some(why),
                    ..PiecesFacts::default()
                },
                Ok(own) => match &known[own.at] {
                    Some((first, said)) => {
                        *done += usize::from(said.count.is_some());
                        for &at in apart.get(&own.at).into_iter().flatten() {
                            findings[at].count += 1;
                        }
                        PiecesFacts {
                            same_as: said.count.map(|_| first.clone()),
                            ..said.clone()
                        }
                    }
                    None if stopped.is_some() => PiecesFacts::default(),
                    None => {
                        let said = match together.pieces_ahead(&mut ahead, own.at, &|| true) {
                            Ok(broken) => {
                                *done += 1;
                                let all = broken.pieces.iter().map(|it| it.envelope.clone());
                                envelopes.insert(own.at, all.collect());
                                if on_fixings.contains(&own.at) {
                                    near.extend(
                                        Near::of_broken(&broken).ok().map(|it| (own.at, it)),
                                    );
                                }
                                let several = in_several(&broken)
                                    .map(|it| (FindingKind::InSeveral, format!("it is {it}")));
                                let hardly = hardly_breaks(&broken)
                                    .map(|it| (FindingKind::HardlyBreaks, format!("it {it}")));
                                for (kind, what) in several.into_iter().chain(hardly) {
                                    let path = part.path.clone();
                                    let next = findings.len();
                                    let at = *said_apart.entry(what.clone()).or_insert(next);
                                    apart.entry(own.at).or_default().push(at);
                                    if at < next {
                                        findings[at].count += 1;
                                    } else {
                                        let finding = Finding::new(kind, path.clone(), what);
                                        findings.push(finding.about(Some(path), None));
                                    }
                                }
                                PiecesFacts {
                                    count: Some(broken.pieces.len()),
                                    mean: Some((broken.mean_size() * 1e6).round() / 1e6),
                                    ..PiecesFacts::default()
                                }
                            }
                            Err(Unbroken::Alone(why)) => PiecesFacts {
                                why: Some(why.to_string()),
                                ..PiecesFacts::default()
                            },
                            Err(Unbroken::Heavy(why)) => {
                                stopped = Some(PiecesStopped {
                                    at: part.path.clone(),
                                    why: why.to_string(),
                                });
                                PiecesFacts::default()
                            }
                            Err(Unbroken::Together) => {
                                let why = too_much(*done, to_break[&of]);
                                stopped = Some(PiecesStopped {
                                    at: part.path.clone(),
                                    why: format!("the parts are too much, all together: {why}"),
                                });
                                PiecesFacts::default()
                            }
                            Err(Unbroken::Stopped) => unreachable!("nobody stops it"),
                        };
                        if stopped.is_none() {
                            known[own.at] = Some((part.path.clone(), said.clone()));
                        }
                        said
                    }
                },
            });
            let has_pieces = part.pieces.as_ref().is_some_and(|it| it.count.is_some());
            if let Some(at) = at.filter(|_| has_pieces) {
                broken_parts.push((before, now, at));
            }
        }
    });
    let (mut work, mut is_cut) = (fixings::work_on(near.values()), false);
    for (fixing, facts) in made.made_of.fixings.iter().zip(fixings.iter_mut()) {
        if facts.left_out.is_some() {
            continue;
        }
        for (end, facts) in fixing.ends.all().iter().zip(&mut facts.ends) {
            let near = break_of.get(&end.part).and_then(|at| near.get(at));
            match near.map(|near| near.carrier(end, &mut work)) {
                Some(Ok(Some(carrier))) => {
                    (facts.piece, facts.beside) = (Some(carrier.piece), carrier.beside);
                    facts.is_cut = carrier.is_cut;
                }
                Some(Err(Cut)) => is_cut = true,
                Some(Ok(None)) | None => {}
            }
        }
    }
    if is_cut {
        // Which ones were found goes by their order alone.
        for end in fixings.iter_mut().flat_map(|fixing| &mut fixing.ends) {
            (end.piece, end.beside) = (None, None);
        }
        let what = fixings::no_carriers(fixings.len());
        findings.push(Finding::new(FindingKind::NotRead, "pieces", what));
    }
    // A leaf is hung a few millimetres from its post: two parts that a fixing holds are not said to nearly touch.
    let joined = made.made_of.fixings.iter();
    let joined = joined.filter_map(|fixing| match fixing.ends.all() {
        [one, other] => Some([one.part.min(other.part), one.part.max(other.part)]),
        _ => None,
    });
    let joined: HashSet<[usize; 2]> = joined.collect();
    let rests = match stopped {
        None => rests_of(model, &broken_parts, &envelopes, &joined, parts, findings),
        Some(_) => Rests::default(),
    };
    Ok((stopped, rests))
}

/// The output that each part of a model is in, as a build cuts it: the model that places it last, by its source, or
/// None for the one of the script. Those of one source are one output however many times it is placed.
fn outputs_of(model: &Model, made_of: &MadeOf) -> Vec<Option<usize>> {
    let mut outputs: Vec<Option<usize>> = Vec::with_capacity(model.parts.len());
    for (part, it) in model.parts.iter().enumerate() {
        let placed = made_of.parts.get(part).and_then(Option::as_ref);
        let placed = placed.and_then(|ranks| ranks.first().copied());
        let output = match (it.parent, placed) {
            (Some(_), Some(source)) => Some(source),
            (Some(parent), None) => outputs[parent],
            (None, _) => None,
        };
        outputs.push(output);
    }
    outputs
}

/// What the pieces of two parts rest on, as a build finds it, in the whole model: each occurrence of a model has its
/// own. `broken` has the parts that have pieces, in their order, each as it is in `model` and in `parts`, with its
/// break. What takes too long is said in `findings`. `joined` has the parts of `model` that a fixing holds together,
/// the lower first.
fn rests_of(
    model: &Model,
    broken: &[(usize, usize, usize)],
    envelopes: &HashMap<usize, Vec<Surface>>,
    joined: &HashSet<[usize; 2]>,
    parts: &[PartFacts],
    findings: &mut Vec<Finding>,
) -> Rests {
    let (mut resting, mut of_piece) = (Vec::new(), Vec::new());
    for (rank, &(part, _, at)) in (0_u32..).zip(broken) {
        let into = model.parts[part].world.as_dmat4();
        for (number, envelope) in (0_u32..).zip(envelopes.get(&at).into_iter().flatten()) {
            resting.push(Resting {
                envelope,
                into,
                part: rank,
                group: rank,
            });
            of_piece.push((rank, number));
        }
    }
    let path = |rank: u32| parts[broken[rank as usize].1].path.as_str();
    let found = match rests(&resting, true, &|| true) {
        Ok(found) => found,
        Err(Unrested::TooLong(most)) => {
            let what = too_many_at_one_place(most.map(|two| two.map(path)));
            findings.push(Finding::new(FindingKind::NotRead, "pieces", what));
            return Rests::default();
        }
        Err(Unrested::Stopped) => return Rests::default(),
    };
    let said = |it: f64| (it * 1e6).round() / 1e6 + 0.0;
    let mut rows: BTreeMap<[u32; 2], Vec<RestRow>> = BTreeMap::new();
    for touch in found.touches {
        let [(one, piece), (other, its_piece)] = touch.pieces.map(|it| of_piece[it as usize]);
        let back = model.parts[broken[one as usize].0]
            .world
            .as_dmat4()
            .inverse();
        let centre = back.transform_point3(DVec3::from_array(touch.centre));
        let way = back.transform_vector3(DVec3::from_array(touch.way));
        let [x, y, z] = centre.to_array().map(said);
        let [a, b, c] = way.normalize_or_zero().to_array().map(said);
        let row = (piece, its_piece, said(touch.area), x, y, z, a, b, c);
        rows.entry([one, other]).or_default().push(row);
    }
    let rests = rows.into_iter().map(|([one, other], pieces)| RestFacts {
        between: [one, other].map(|rank| path(rank).to_owned()),
        pieces,
    });
    // The first of those that are as deep, in the order of the parts.
    let deepest =
        found.sunk.iter().fold(
            None,
            |best: Option<(&[u32; 2], f64)>, (two, &depth)| match best {
                Some((_, most)) if most >= depth => best,
                _ => Some((two, depth)),
            },
        );
    let sunk = deepest.map(|(two, depth)| SunkFacts {
        count: found.sunk.len(),
        deepest: two.map(|rank| path(rank).to_owned()),
        depth: said(depth),
    });
    let of_model = |rank: u32| broken[rank as usize].0;
    let nearly = found.nearly.iter().filter(|&(two, _)| {
        let [one, other] = two.map(of_model);
        !joined.contains(&[one.min(other), one.max(other)])
    });
    // The first of those that are as near, in the order of the parts.
    let nearest = nearly.clone().fold(
        None,
        |best: Option<(&[u32; 2], f64)>, (two, &gap)| match best {
            Some((_, least)) if least <= gap => best,
            _ => Some((two, gap)),
        },
    );
    let near = nearest.map(|(two, gap)| NearFacts {
        count: nearly.count(),
        nearest: two.map(|rank| path(rank).to_owned()),
        gap: said(gap),
    });
    Rests {
        rests: rests.collect(),
        sunk,
        near,
    }
}

/// Refuses a file that is meant to be a model and is not named so: nothing reads it as the model it was
/// meant to be, and nothing renames it. A helper is refused too, which gives no model.
pub(crate) fn not_misnamed(model: &Path) -> Result<(), Failure> {
    let real = fs::canonicalize(model).ok();
    let folder = real.as_deref().and_then(Path::parent);
    let folder = folder.and_then(|folder| Folder::open(folder).ok());
    let right =
        (real.as_ref().zip(folder)).and_then(|(real, folder)| scripts::misnamed(&folder, real));
    let Some(right) = right else {
        // One that is not there is said by who opens it.
        if real.is_some() && scripts::is_helper(model) {
            let what = "a .luau file is a helper, which gives no model: a model is a .kasset file";
            return Err(Failure::usage_of(model, what));
        }
        return Ok(());
    };
    let name = right.file_name().unwrap_or_default().to_string_lossy();
    let what = format!("a model is a .kasset file: rename it to {}", shown(&name));
    Err(Failure::usage_of(model, what))
}

/// The folder to open for a model, and the real path of the model in it.
pub(crate) fn open(
    model: &Path,
    folder: Option<&Path>,
) -> Result<(Folder, std::path::PathBuf), Failure> {
    not_misnamed(model)?;
    let unreadable = |file: &Path, error: FolderError| Failure::unreadable(file, error.to_string());
    let real = fs::canonicalize(model).map_err(|e| unreadable(model, e.into()))?;
    // The folder of a file always exists: only the root of the disk has none.
    let root = folder.or_else(|| real.parent()).unwrap_or(&real);
    let opened = Folder::open(root).map_err(|e| unreadable(root, e.into()))?;
    let folder = match folder {
        Some(_) => opened.known_as_project(),
        None => opened,
    };
    match folder.locate(&real) {
        Ok(real) => Ok((folder, real)),
        Err(FolderError::Outside) => Err(Failure::usage_of(
            model,
            "the model is not in the folder given by --folder",
        )),
        Err(error) => Err(unreadable(model, error)),
    }
}

pub(crate) fn counted(finding: &Finding) -> String {
    match finding.count {
        1 => finding.what.clone(),
        count => format!("{} (in {} places)", finding.what, grouped(count as u64)),
    }
}

/// Those that are drawn, then those that are held: one number when nothing is shared.
pub(crate) fn triangles(facts: &Facts) -> String {
    let drawn = grouped(facts.triangles as u64);
    let meshes = match facts.meshes {
        1 => "1 mesh".to_owned(),
        count => format!("{} meshes", grouped(count as u64)),
    };
    if facts.unique_triangles == facts.triangles {
        return format!("{drawn}, in {meshes}");
    }
    let unique = grouped(facts.unique_triangles as u64);
    format!("{drawn} drawn, {unique} unique, in {meshes}")
}

/// The text form. No colour: it reads the same in a terminal and in a file.
fn text(inspection: &Inspection) -> String {
    let facts = &inspection.facts;
    let mut lines = vec![shown(&inspection.model)];
    if let Some(Named { name, file }) = &inspection.variant {
        lines.push(format!("variant    {} ({})", shown(name), shown(file)));
    }
    if inspection.trial {
        lines.push("trial      with what is tried on it".to_owned());
    }
    if inspection.detail == Some("light") {
        lines.push("detail     light".to_owned());
    }
    if inspection.standalone {
        lines.push("standalone as its script says".to_owned());
    }
    let size = match facts.size_m {
        Some(size) => format!(
            "{} × {} × {} (width × depth × height)",
            length(size.width),
            length(size.depth),
            length(size.height)
        ),
        None => "nothing is shown".into(),
    };
    lines.push(format!("size       {size}"));
    if let Some(Correction { factor, place }) = &inspection.correction {
        let by = shown(place);
        lines.push(format!(
            "corrected  × {factor}, by {by} in {}",
            project::FILE
        ));
    }
    lines.push(format!("triangles  {}", triangles(facts)));
    let memory = &inspection.memory_bytes;
    let laid = inspection
        .picture
        .as_ref()
        .is_some_and(|it| it.width.is_some());
    lines.push(format!(
        "memory     {} on the card{}: shapes {}, textures {}",
        bytes(memory.shapes + memory.textures),
        if laid { " in one picture" } else { "" },
        bytes(memory.shapes),
        bytes(memory.textures)
    ));
    if let Some(picture) = &inspection.picture {
        lines.push(format!("picture    {}", picture_line(picture)));
        lines.extend(picture.own.iter().map(|own| format!("           {own}")));
        lines.extend(picture.halved.iter().map(|it| format!("           {it}")));
        if let Some(distances) = &picture.distances {
            lines.push(format!("distances  {}", distances_line(distances)));
        }
        if !picture.apart.is_empty() {
            let apart = picture.apart.iter().map(|key| shown(key));
            let apart: Vec<String> = apart.collect();
            lines.push(format!("apart      {}", apart.join(", ")));
        }
    }

    let broken = facts.parts.iter().filter_map(|part| part.pieces.as_ref());
    let mut broken = broken.peekable();
    if broken.peek().is_some() {
        let once = broken.filter(|pieces| pieces.same_as.is_none());
        let count: usize = once.filter_map(|pieces| pieces.count).sum();
        let count = grouped(count as u64);
        lines.push(match &inspection.pieces_stopped {
            None => format!("pieces     {count}, each part once"),
            Some(PiecesStopped { at, why }) => format!(
                "pieces     more than {count}: they are not counted from {} on, as {}",
                shown(at),
                shown(why)
            ),
        });
    }
    if !inspection.rests.is_empty() {
        let rows: usize = inspection.rests.iter().map(|it| it.pieces.len()).sum();
        lines.push(format!(
            "rests      {}, between the pieces of {} two parts",
            grouped(rows as u64),
            grouped(inspection.rests.len() as u64)
        ));
    }
    if let Some(SunkFacts {
        count,
        deepest: [one, other],
        depth,
    }) = &inspection.sunk
    {
        lines.push(format!(
            "sunk       {} two parts go too deep into each other to rest, the deepest {} and {}, \
             {} mm in",
            grouped(*count as u64),
            shown(one),
            shown(other),
            (depth * 1e4).round() / 10.0
        ));
    }
    if let Some(NearFacts {
        count,
        nearest: [one, other],
        gap,
    }) = &inspection.near
    {
        lines.push(format!(
            "near       {} two parts nearly touch and rest on nothing, the nearest {} and {}, \
             {} mm apart",
            grouped(*count as u64),
            shown(one),
            shown(other),
            (gap * 1e4).round() / 10.0
        ));
    }

    // Without a line in the project, a warning says it.
    let mut findings = facts.findings.iter();
    let is_warned = findings.any(|finding| finding.kind == FindingKind::ModuleNotSaid);
    if inspection.destruction == Some(false) && !is_warned {
        let breaks = facts.matters.iter().any(|matter| !matter.breaks.is_empty());
        // Those of a rope are kept, as what it is tied to.
        let what = match (breaks, inspection.has_fixings) {
            (false, true) => "no fixing is kept",
            (true, true) => "no part is broken into pieces, and no fixing is kept",
            (_, false) => "no part is broken into pieces",
        };
        lines.push(format!(
            "modules    destruction is off in {}: {what}",
            project::FILE
        ));
    }

    // What is wrong comes before the lists, which may be long.
    if !facts.findings.is_empty() {
        let rows = facts.findings.iter().map(|finding| {
            let place = match finding.place.as_str() {
                "" => String::new(),
                place => format!("{}: ", shown(place)),
            };
            format!("  {place}{}", shown(&counted(finding)))
        });
        let mut rows: Vec<_> = rows.collect();
        let more = cut(&mut rows);
        section(&mut lines, "warnings", facts.findings.len(), rows);
        lines.extend(more);
    }

    if let Some(settings) = &inspection.settings {
        settings_of(&mut lines, settings);
    }
    motions_said(
        &mut lines,
        inspection.motions.as_deref().unwrap_or_default(),
    );
    made_of(&mut lines, facts.sources.as_deref().unwrap_or_default());
    tried_said(&mut lines, inspection);
    placed_said(&mut lines, inspection.placed.as_deref().unwrap_or_default());
    let rows = tree(&facts.parts, &inspection.same);
    section(&mut lines, "parts", facts.parts.len(), rows);
    fixings_listed(&mut lines, &inspection.fixings);
    ropes_listed(&mut lines, &inspection.ropes);
    // Every material of an FBX is double sided: it is only worth a word when some are not.
    let materials = &facts.materials;
    let sides_differ = materials
        .iter()
        .any(|m| m.double_sided != materials[0].double_sided);
    let rows = materials.iter().map(|m| material(m, sides_differ));
    let mut rows: Vec<_> = rows.collect();
    let more = cut(&mut rows);
    section(&mut lines, "materials", materials.len(), table(rows));
    lines.extend(more);
    textures(&mut lines, &facts.textures);
    signs_listed(&mut lines, inspection.signs.as_deref().unwrap_or_default());
    if let Some(picture) = &inspection.picture {
        islands_of(&mut lines, picture);
    }
    variants_of(&mut lines, &inspection.variants);
    lines.push(String::new());
    lines.join("\n")
}

/// Its size and how much of it is on a triangle, or why it is not laid.
fn picture_line(picture: &PictureFacts) -> String {
    let density = picture.density;
    let (Some(width), Some(height)) = (picture.width, picture.height) else {
        let why = picture.not_laid.as_deref().unwrap_or_default();
        return format!("not laid at {density} texels by metre: {why}");
    };
    let (width, height) = (grouped(width.into()), grouped(height.into()));
    let on = match picture.on_triangles {
        Some(share) => format!(", {share}% on a triangle"),
        None => String::new(),
    };
    format!("{width} × {height} texels at {density} by metre{on}")
}

/// Its size, its texels by metre and its reach, or why it is not painted.
fn distances_line(distances: &DistancesFacts) -> String {
    let by_metre = distances.texels_by_metre;
    let reach = length(distances.reach.into());
    let (Some(width), Some(height)) = (distances.width, distances.height) else {
        let why = distances.not_painted.as_deref().unwrap_or_default();
        return format!("not painted at {by_metre} texels by metre: {why}");
    };
    let (width, height) = (grouped(width.into()), grouped(height.into()));
    format!("{width} × {height} texels at {by_metre} by metre, a reach of {reach}")
}

fn islands_of(lines: &mut Vec<String>, picture: &PictureFacts) {
    if picture.islands.is_empty() {
        return;
    }
    let rows = picture.islands.iter().map(|island| {
        let texels = match (island.texels_by_metre, island.texels_by_pixel) {
            (Some(by_metre), _) => format!("{by_metre} by metre"),
            (None, Some(by_pixel)) => format!("{by_pixel} by pixel"),
            (None, None) => "plain".to_owned(),
        };
        let [x, y] = island.at;
        let [width, height] = island.size;
        let count = match island.islands {
            1 => "1 island".to_owned(),
            count => format!("{} islands", grouped(count as u64)),
        };
        vec![
            shown(&island.material),
            texels,
            format!("at {x}, {y}"),
            format!("{width} × {height}"),
            count,
        ]
    });
    let mut rows: Vec<_> = rows.collect();
    let more = cut(&mut rows);
    let count = picture.islands.len();
    section(lines, "rectangles of the picture", count, table(rows));
    lines.extend(more);
}

/// Each sign, with its size on its part and in texels. Nothing for a model without any.
fn signs_listed(lines: &mut Vec<String>, signs: &[SignFacts]) {
    if signs.is_empty() {
        return;
    }
    let rows = signs.iter().take(MOST_ROWS).map(|sign| {
        let [across, down] = sign.size;
        let [wide, high] = sign.texels;
        vec![
            shown(&sign.part),
            shown(&sign.image),
            format!("{} × {}", length(across), length(down)),
            format!("{} × {} texels", grouped(wide.into()), grouped(high.into())),
        ]
    });
    section(lines, "signs", signs.len(), table(rows.collect()));
    lines.extend(left_out(signs.len()));
}

/// Each setting under the title of its group.
fn settings_of(lines: &mut Vec<String>, settings: &[Chosen]) {
    let count = settings.len();
    let mut settings = settings.iter().collect::<Vec<_>>();
    let more = cut(&mut settings);
    let mut titles = Vec::new();
    let mut cells = Vec::new();
    for row in script::rows(&settings) {
        match row {
            Row::Group(title) => titles.push((cells.len(), title)),
            Row::Setting(row) => cells.push(row),
        }
    }
    let mut titles = titles.into_iter().peekable();
    let mut rows = Vec::new();
    for (at, row) in table(cells).into_iter().enumerate() {
        if let Some((_, title)) = titles.next_if(|(before, _)| *before == at) {
            rows.push(format!("  {title}"));
        }
        rows.push(row);
    }
    section(lines, "settings", count, rows);
    lines.extend(more);
}

/// Each movement, with its way and how long it takes, then what was noted when it was asked for.
/// Nothing for a model without any.
fn motions_said(lines: &mut Vec<String>, motions: &[MotionFacts]) {
    if motions.is_empty() {
        return;
    }
    let rows = motions.iter().map(|motion| {
        let way = format!(
            "{} from {} to {}",
            motion.setting,
            plain(motion.from),
            plain(motion.to)
        );
        let mut row = vec![
            shown(&motion.name),
            way,
            format!("{} s", plain(motion.seconds)),
        ];
        row.extend(motion.noted.as_ref().map(|noted| match &noted.error {
            Some(error) => format!("refused: {}", shown(error)),
            None => {
                let parts = match noted.parts.len() {
                    1 => "1 part".to_owned(),
                    count => format!("{} parts", grouped(count as u64)),
                };
                format!("{parts} in {} moments", noted.moments)
            }
        }));
        row
    });
    let mut rows: Vec<_> = rows.collect();
    let more = cut(&mut rows);
    section(lines, "movements", motions.len(), table(rows));
    lines.extend(more);
}

/// What a script is made of. Nothing when it is of itself alone.
fn made_of(lines: &mut Vec<String>, sources: &[SourceFacts]) {
    if sources.len() < 2 {
        return;
    }
    let titles = ["source", "times", "asked by", "settings", "not given"];
    let mut rows = vec![titles.map(str::to_owned).to_vec()];
    rows.extend(sources.iter().take(MOST_ROWS).map(|source| {
        let by = source.by.map(|by| shown(&sources[by].name()));
        // Those of the script itself are said above.
        let not_given = match source.by {
            Some(_) => shown(&script::not_given(source)),
            None => String::new(),
        };
        vec![
            shown(&source.name()),
            source.occurrences.to_string(),
            by.unwrap_or_default(),
            shown(&script::given(source)),
            not_given,
        ]
    }));
    section(lines, "made of", sources.len(), table(rows));
    lines.extend(left_out(sources.len()));
}

/// Each occurrence that something is tried on, with what to write in the script for it to stay. Nothing
/// without any.
fn tried_said(lines: &mut Vec<String>, inspection: &Inspection) {
    let tried = inspection.tried.as_deref().unwrap_or_default();
    if tried.is_empty() {
        return;
    }
    let titles = ["part", "to write", "in", "in place of"];
    let mut rows = vec![titles.map(str::to_owned).to_vec()];
    rows.extend(
        tried
            .iter()
            .map(|it| it.row().map(|cell| shown(&cell)).to_vec()),
    );
    section(lines, "tried", tried.len(), table(rows));
    // What it computed from the settings that it gave stays.
    let model = shown(&inspection.model);
    lines.push(format!("  only there: {model} does not follow"));
}

/// Each piece that a hand placed, with where its script puts it, and what the text makes it with. Nothing without any.
fn placed_said(lines: &mut Vec<String>, placed: &[PlacedFacts]) {
    if placed.is_empty() {
        return;
    }
    let place = |[x, y, z]: [f64; 3]| format!("{}, {}, {}", plain(x), plain(y), plain(z));
    let titles = ["part", "at", "turn", "in place of", "made with"];
    let mut titles = titles.map(str::to_owned).to_vec();
    if placed.iter().all(|it| it.made_with.is_empty()) {
        titles.pop();
    }
    let mut rows = vec![titles];
    rows.extend(placed.iter().take(MOST_ROWS).map(|it| {
        let turn = Some(it.turn).filter(|turn| *turn != 0.0);
        let before = match &it.model {
            Some(model) => format!("nothing: it is {}", shown(model)),
            None => it.given.map(place).unwrap_or_default(),
        };
        let at = it.at.map_or_else(|| "taken away".to_owned(), place);
        vec![
            shown(&it.part),
            at,
            turn.map(plain).unwrap_or_default(),
            before,
            shown(&it.made_with),
        ]
    }));
    section(lines, "placed by hand", placed.len(), table(rows));
    lines.extend(left_out(placed.len()));
}

/// Each variant, and under it the parts it lost and the patterns that change nothing. Nothing for a
/// model without any.
fn variants_of(lines: &mut Vec<String>, variants: &[Entry]) {
    if variants.is_empty() {
        return;
    }
    let mut rows = variants::lines(variants);
    let more = cut(&mut rows);
    lines.push(String::new());
    lines.push(format!("variants ({})", grouped(variants.len() as u64)));
    for (row, variant) in table(rows).into_iter().zip(variants) {
        lines.push(row);
        let gone = variant.lost.iter().take(MOST_ROWS);
        lines.extend(gone.map(|gone| format!("    {}", variants::line(gone))));
        let left = variant.lost.len().saturating_sub(MOST_ROWS);
        if left > 0 {
            lines.push(format!(
                "    … {} more, all listed with --json",
                grouped(left as u64)
            ));
        }
        let alone = variant.patterns_alone.iter().take(MOST_ROWS);
        lines.extend(alone.map(|part| {
            let place = shown(&part.words());
            format!("    {place}: {}", variants::PATTERN_ALONE)
        }));
        let left = variant.patterns_alone.len().saturating_sub(MOST_ROWS);
        if left > 0 {
            lines.push(format!(
                "    … {} more, all listed with --json",
                grouped(left as u64)
            ));
        }
    }
    lines.extend(more);
}

/// The most rows of a list: beyond, only their number is said.
const MOST_ROWS: usize = 40;

/// Cuts a list that is too long, and gives the line that says how much of it is left out.
fn cut<T>(rows: &mut Vec<T>) -> Option<String> {
    let more = left_out(rows.len());
    rows.truncate(MOST_ROWS);
    more
}

/// The line that says how much of a list of so many rows is left out.
fn left_out(count: usize) -> Option<String> {
    let left = count.saturating_sub(MOST_ROWS);
    (left > 0).then(|| format!("  … {} more, all listed with --json", grouped(left as u64)))
}

fn section(lines: &mut Vec<String>, title: &str, count: usize, rows: Vec<String>) {
    lines.push(String::new());
    lines.push(format!("{title} ({})", grouped(count as u64)));
    lines.extend(rows);
}

/// Indented rows, their columns aligned.
pub(crate) fn table(rows: Vec<Vec<String>>) -> Vec<String> {
    // A very long name does not push every other line away.
    const WIDEST: usize = 48;
    let mut widths: Vec<usize> = Vec::new();
    for row in &rows {
        widths.resize(widths.len().max(row.len()), 0);
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count().min(WIDEST));
        }
    }
    let line = |row: Vec<String>| {
        let mut line = String::new();
        for (cell, &width) in row.iter().zip(&widths) {
            line.push_str(&format!("  {cell:<width$}"));
        }
        line.trim_end().to_owned()
    };
    rows.into_iter().map(line).collect()
}

/// What the points hold: each with its parts, how far they are and, once they are broken, the pieces that carry it.
fn fixings_listed(lines: &mut Vec<String>, fixings: &[FixingFacts]) {
    if fixings.is_empty() {
        return;
    }
    let rows = fixings.iter().map(|fixing| {
        let ends = fixing.ends.iter().map(|end| {
            let mut said = shown(&end.path);
            // Under half a millimetre, it is written as none.
            if let Some(far) = end.distance.filter(|far| *far >= 5e-4) {
                said.push_str(&format!(", {} away", length(far)));
            }
            if let Some(piece) = end.piece {
                said.push_str(&format!(", piece {piece}"));
            }
            said
        });
        let mut row = vec![
            shown(&fixing.path),
            fixing.role.as_deref().map(shown).unwrap_or_default(),
        ];
        row.extend(ends);
        if fixing.outside {
            row.push("outside".to_owned());
        }
        let away = fixing.taken_away.iter();
        row.extend(away.map(|path| format!("{}, taken away", shown(path))));
        match fixing.left_out {
            None => {}
            Some(fixings::Reason::NotLookedAt) => row.push("not looked at".to_owned()),
            Some(_) => row.push("holds nothing".to_owned()),
        }
        row
    });
    let mut rows: Vec<_> = rows.collect();
    let more = cut(&mut rows);
    section(lines, "fixings", fixings.len(), table(rows));
    lines.extend(more);
}

/// The ropes: each with its width, its length, and the fixings on it at so many metres.
fn ropes_listed(lines: &mut Vec<String>, ropes: &[RopeFacts]) {
    if ropes.is_empty() {
        return;
    }
    let rows = ropes.iter().map(|rope| {
        let mut row = vec![
            shown(&rope.path),
            format!("{} wide", length(rope.width)),
            format!("{} long", length(rope.length)),
        ];
        row.extend((rope.hangs > 0.0).then(|| format!("hangs {}", length(rope.hangs))));
        row.extend(rope.ties.iter().map(|tie| {
            let mut said = format!("{} at {}", shown(&tie.fixing), length(tie.along));
            if let Some(also) = tie.also {
                said.push_str(&format!(" or {}", length(also)));
            }
            said
        }));
        // An end that nothing holds hangs free, which is right: it is said, and is no warning.
        let free = match rope.free() {
            [true, true] => Some("free"),
            [true, false] => Some("its start is free"),
            [false, true] => Some("its end is free"),
            [false, false] => None,
        };
        row.extend(free.map(str::to_owned));
        row
    });
    let mut rows: Vec<_> = rows.collect();
    let more = cut(&mut rows);
    section(lines, "ropes", ropes.len(), table(rows));
    lines.extend(more);
}

/// The parts, each one under its parent. One that is the same as another one beside it has no row
/// when it would only say the same: its name is in the row of the first.
fn tree(parts: &[PartFacts], same: &Groups) -> Vec<String> {
    // Deeper than this, the indentation stops growing.
    const DEEPEST: usize = 16;
    let index: HashMap<&str, usize> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| (part.path.as_str(), index))
        .collect();
    let parent_of = |part: &PartFacts| {
        let parent = part.parent.as_deref();
        parent.and_then(|path| index.get(path).copied())
    };
    let parents: Vec<Option<usize>> = parts.iter().map(parent_of).collect();
    let mut children = vec![Vec::new(); parts.len()];
    let mut next = Vec::new();
    for (at, parent) in parents.iter().enumerate().rev() {
        match parent {
            Some(parent) => children[*parent].push(at),
            None => next.push((at, 0)),
        }
    }
    let mut group_of = vec![None; parts.len()];
    for (group, twins) in same.groups.iter().enumerate() {
        for twin in twins {
            group_of[twin.part] = Some(group);
        }
    }
    let says = what_is_said(parts, &children, &group_of);

    // Without recursion: a file may nest its parts very deep.
    let mut shown_at = Vec::with_capacity(parts.len());
    // The part of each group that has the first row.
    let mut firsts: Vec<Option<usize>> = vec![None; same.groups.len()];
    let mut is_left_out = vec![false; parts.len()];
    while let Some((at, depth)) = next.pop() {
        if let Some(group) = group_of[at] {
            let first = *firsts[group].get_or_insert(at);
            if first != at && parents[first] == parents[at] && says[first] == says[at] {
                is_left_out[at] = true;
                continue;
            }
        }
        shown_at.push((at, depth));
        next.extend(children[at].iter().map(|&child| (child, depth + 1)));
    }
    // What is in a part that is left out goes with it. A part comes after its parent.
    let mut is_inside = vec![false; parts.len()];
    for (at, parent) in parents.iter().enumerate() {
        is_inside[at] = parent.is_some_and(|parent| is_left_out[parent] || is_inside[parent]);
    }

    let some_have_the_same = parts.iter().any(|part| part.same_corners != Some(0));
    let some_carry_one = parts.iter().any(|part| part.volume.is_some());
    let some_have_a_matter = parts.iter().any(|part| part.matter.is_some());
    let some_are_points = parts.iter().any(|part| part.kind == PartKind::Point);
    let some_are_the_same = !same.groups.is_empty();
    let some_are_broken = parts.iter().any(|part| part.pieces.is_some());
    let mut times: HashMap<&str, usize> = HashMap::new();
    for part in parts {
        if let Some(first) = broken_as(part) {
            *times.entry(first).or_default() += 1;
        }
    }
    let more = cut(&mut shown_at);
    // The first part that has each reason not to be broken.
    let mut whys: HashMap<&str, &str> = HashMap::new();
    let rows = shown_at.into_iter().map(|(at, depth)| {
        let part = &parts[at];
        let materials: Vec<_> = part.materials.iter().map(|key| shown(key)).collect();
        let mut row = vec![
            format!("{}{}", "  ".repeat(depth.min(DEEPEST)), with_label(part)),
            part.triangles.to_string(),
            materials.join(", "),
        ];
        if some_have_the_same {
            let same = match part.same_corners {
                Some(0) => String::new(),
                Some(count) => grouped(count as u64),
                None => "not counted".to_owned(),
            };
            row.insert(2, same);
        }
        if some_have_a_matter {
            row.push(part.matter.as_deref().map(shown).unwrap_or_default());
        }
        if some_carry_one {
            row.push(volume(part));
        }
        if some_are_points {
            row.push(position(part));
        }
        if let Some(group) = group_of[at].filter(|&group| firsts[group] == Some(at)) {
            let twins = &same.groups[group];
            row.push(others(parts, twins, at, &is_inside));
        } else if some_are_the_same && some_are_broken {
            row.push(String::new());
        }
        // Last: why a part is not broken is a sentence.
        if some_are_broken {
            row.push(pieces(part, &times, &mut whys));
        }
        row
    });
    let mut rows: Vec<Vec<String>> = rows.collect();
    if rows.is_empty() {
        return Vec::new();
    }
    let mut titles = vec!["part", "triangles", "materials"];
    if some_have_the_same {
        titles.insert(2, "same corners");
    }
    if some_have_a_matter {
        titles.push("matter");
    }
    if some_carry_one {
        titles.push("volume");
    }
    if some_are_points {
        titles.push("position");
    }
    if some_are_the_same {
        titles.push("the same");
    }
    if some_are_broken {
        titles.push("pieces");
    }
    rows.insert(0, titles.into_iter().map(str::to_owned).collect());
    let mut lines = table(rows);
    lines.extend(more);
    if !same.complete {
        lines.push("  not all of them were compared: others may be the same".to_owned());
    }
    lines
}

/// A number for each part, the same for two whose rows, and those of all they hold, only differ by
/// their own names.
fn what_is_said(
    parts: &[PartFacts],
    children: &[Vec<usize>],
    group_of: &[Option<usize>],
) -> Vec<usize> {
    let mut known = HashMap::new();
    let mut says = vec![0; parts.len()];
    // A part comes after its parent.
    for (at, part) in parts.iter().enumerate().rev() {
        let held = children[at].iter();
        let held = held.map(|&child| (last_step(&parts[child]), says[child]));
        let held: Vec<(&str, usize)> = held.collect();
        let row = (
            &part.label,
            part.triangles,
            part.same_corners,
            &part.materials,
            &part.matter,
            volume(part),
            broken_as(part),
            part.pieces.as_ref().and_then(|it| it.why.as_deref()),
        );
        let new = known.len();
        says[at] = *known.entry((group_of[at], row, held)).or_insert(new);
    }
    says
}

/// The path of the first part that has the pieces of this one: its own when it is that one. None when it is not
/// broken.
fn broken_as(part: &PartFacts) -> Option<&str> {
    let pieces = part.pieces.as_ref().filter(|it| it.count.is_some())?;
    Some(pieces.same_as.as_deref().unwrap_or(&part.path))
}

/// How many pieces a part gives and their mean size, why it is not broken, or that it was not counted. `times` is
/// how many parts have those of each first one, and `whys` the first part of the rows before with each reason.
fn pieces<'a>(
    part: &'a PartFacts,
    times: &HashMap<&str, usize>,
    whys: &mut HashMap<&'a str, &'a str>,
) -> String {
    let Some(pieces) = &part.pieces else {
        return String::new();
    };
    if let Some(why) = &pieces.why {
        let first = *whys.entry(why).or_insert(&part.path);
        return match first == part.path {
            true => format!("not broken: {}", shown(why)),
            false => format!("not broken, as {}", shown(first)),
        };
    }
    if pieces.count.is_none() {
        return "not counted".to_owned();
    }
    let (Some(count), Some(mean), None) = (pieces.count, pieces.mean, &pieces.same_as) else {
        return "the same".to_owned();
    };
    let said = format!("{}, {mean:.2} m", grouped(count as u64));
    match times.get(part.path.as_str()) {
        Some(&times) if times > 1 => format!("{said}, ×{}", grouped(times as u64)),
        _ => said,
    }
}

/// How many are the same as the part of this row, and the names of the others: the path of those
/// that are elsewhere. Those in a part that is left out are named by the row of that one.
fn others(parts: &[PartFacts], twins: &[Twin], at: usize, is_inside: &[bool]) -> String {
    let own = twins.iter().find(|twin| twin.part == at);
    let own = own.is_some_and(|twin| twin.mirrored);
    let named = twins.iter().filter(|twin| twin.part != at);
    let mut named: Vec<&Twin> = named.filter(|twin| !is_inside[twin.part]).collect();
    let more = cut(&mut named);
    let names = named.into_iter().map(|twin| {
        let part = &parts[twin.part];
        let name = if part.parent == parts[at].parent {
            own_name(part)
        } else {
            shown(&part.path)
        };
        let mirrored = if twin.mirrored == own {
            ""
        } else {
            " (mirrored)"
        };
        format!("{name}{mirrored}")
    });
    let mut names: Vec<String> = names.collect();
    names.extend(more.map(|more| more.trim_start().to_owned()));
    let count = twins.len();
    if names.is_empty() {
        return format!("×{}", grouped(count as u64));
    }
    format!("×{}: {}", grouped(count as u64), names.join(", "))
}

/// Its width, height and depth, as a script gives them: those of the box around another shape, which
/// says its triangles and its corners.
fn volume(part: &PartFacts) -> String {
    let Some(sides) = part.volume else {
        return String::new();
    };
    let sides = sides.map(length).join(" × ");
    let triangles = match part.volume_triangles {
        Some(1) => format!("{sides}, 1 triangle"),
        Some(count) => format!("{sides}, {} triangles", grouped(count as u64)),
        None => sides,
    };
    match part.volume_corners {
        Some(1) => format!("{triangles}, 1 corner"),
        Some(count) => format!("{triangles}, {} corners", grouped(count as u64)),
        None => triangles,
    }
}

/// Where a point is in the model, to the millimetre. What is placed on it is there too.
fn position(part: &PartFacts) -> String {
    if part.kind != PartKind::Point {
        return String::new();
    }
    // Adding 0 makes -0 a 0.
    let at = part.position.map(|v| (v * 1e3).round() / 1e3 + 0.0);
    let [x, y, z] = at;
    format!("{x}, {y}, {z} m")
}

/// The last step of the path tells apart those of the same name.
fn last_step(part: &PartFacts) -> &str {
    part.path.rsplit('/').next().unwrap_or_default()
}

fn own_name(part: &PartFacts) -> String {
    let step = last_step(part)
        .replace("~2", "#")
        .replace("~1", "/")
        .replace("~0", "~");
    shown(&step)
}

fn with_label(part: &PartFacts) -> String {
    let name = own_name(part);
    match &part.label {
        Some(label) => format!("{name} \"{}\"", shown(label)),
        None => name,
    }
}

fn material(material: &MaterialFacts, sides_differ: bool) -> Vec<String> {
    let textures = material.textures;
    let roles = [
        ("colour", textures.base_color),
        ("metallic", textures.metallic),
        ("roughness", textures.roughness),
        ("normal", textures.normal),
        ("occlusion", textures.occlusion),
        ("opacity", textures.opacity),
        ("emissive", textures.emissive),
    ];
    let mapped: Vec<_> = roles
        .iter()
        .filter_map(|(role, texture)| texture.map(|_| *role))
        .collect();
    let mut has = vec![match mapped.len() {
        0 => "no texture".to_owned(),
        _ => format!("textures: {}", mapped.join(", ")),
    }];
    // A value that a texture gives says nothing on its own.
    if textures.metallic.is_none() {
        has.push(format!("metallic {:.2}", material.metallic));
    }
    if textures.roughness.is_none() {
        has.push(format!("roughness {:.2}", material.roughness));
    }
    if material.transparency != "opaque" {
        has.push(material.transparency.to_owned());
    }
    if material.transmission > 0.0 {
        has.push(format!("transmission {:.2}", material.transmission));
    }
    if material.emissive != [0.0; 3] {
        has.push("emits light".to_owned());
    }
    if sides_differ && material.double_sided {
        has.push("double sided".to_owned());
    }
    vec![shown(&material.key), has.join("; ")]
}

/// The missing ones first, then the files by their path, then those the model holds, which have
/// no path: they go by their name.
fn textures(lines: &mut Vec<String>, textures: &[TextureFacts]) {
    let of = |source| textures.iter().filter(move |t| t.source == source);
    let missing = of("missing").count();
    lines.push(String::new());
    lines.push(format!(
        "textures: {} found, {} missing",
        grouped((textures.len() - missing) as u64),
        grouped(missing as u64)
    ));

    let lost = of("missing").map(|texture| {
        let named = match &texture.named {
            Some(named) => shown(named),
            None => format!("{} (no file is named)", shown(&texture.name)),
        };
        vec![format!("! missing: {named}")]
    });
    let files = of("file").map(|texture| {
        let path = shown(texture.path.as_deref().unwrap_or_default());
        // Where the model says is what is expected: only the other ways are said.
        match texture.found {
            Some(way @ ("name" | "role")) => vec![path, format!("(found by {way})")],
            _ => vec![path],
        }
    });
    let mut rows: Vec<_> = lost.chain(files).collect();
    let listed = rows.len();
    rows.extend(of("embedded").map(|texture| vec![format!("  {}", shown(&texture.name))]));

    let more = cut(&mut rows);
    let embedded = rows.split_off(listed.min(rows.len()));
    lines.extend(table(rows));
    if !embedded.is_empty() {
        lines.push("  in the model".into());
        lines.extend(table(embedded));
    }
    lines.extend(more);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_not_compared_is_said() {
        let part = PartFacts {
            path: "stool".into(),
            id: String::new(),
            kind: PartKind::Part,
            role: None,
            matter: None,
            pieces: None,
            name: "stool".into(),
            label: None,
            parent: None,
            triangles: 12,
            same_corners: Some(0),
            materials: Vec::new(),
            own_box: None,
            position: [0.0; 3],
            rotation: None,
            scale: None,
            source: None,
            volume: None,
            volume_triangles: None,
            volume_corners: None,
            is_partly_bare: true,
            apart: None,
        };
        let said = |complete: bool| {
            let groups = Vec::new();
            tree(std::slice::from_ref(&part), &Groups { groups, complete })
        };
        assert_eq!(said(true).len(), 2);
        let more = "  not all of them were compared: others may be the same";
        assert_eq!(said(false)[2..], [more]);
    }
}
