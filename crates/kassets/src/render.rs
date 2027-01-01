//! `ka render`: a picture of a model, without a window.

use std::collections::HashSet;
use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use kassets_core::changes::{Looks, MOST_LAYERS, Piece, Places, TextureFile};
use kassets_core::declared::quoted;
use kassets_core::engine::breaks::Breaks;
use kassets_core::facts::Facts;
use kassets_core::glam::Vec3;
use kassets_core::model::{Bounds, TextureSource};
use kassets_core::project;
use kassets_core::report::in_two;
use kassets_core::scripts::is_script;
use kassets_core::solids::grouped;
use kassets_core::times;
use kassets_core::views::{Views, taken};
use kassets_core::{Finding, FindingKind, Folder, Limits, Model, zones};
use kassets_render::{
    Background, Breaking, COLOR_FORMAT, Camera, Driver, Error, Filter, Gpu, Guest, LONGEST_SIDE,
    Light, Prepared, Renderer, Request, SIDE, Scene, Shattered, Unshattered, View, Viewpoint,
    Wardrobe, with_signs_shown,
};
use kassets_script::motions::Runs;
use kassets_script::{or_which, plain};
use serde::{Deserialize, Serialize};

use crate::against::{Against, Way};
use crate::asked::{Asked, Making, Opened};
use crate::clips;
use crate::export;
use crate::inspect::{self, counted, not_misnamed};
use crate::kept_pieces;
use crate::named::Named;
use crate::output::{self, Code, Failure, shown};
use crate::references::Referred;
use crate::script::{Script, SettingFacts};
use crate::unbroken;
use crate::variants;
use crate::views::{self, Eyes};

/// Larger than this, a file is not the description of a camera.
const LARGEST_CAMERA: u64 = 64 * 1024;

#[derive(Args)]
pub struct Options {
    /// The model: FBX, GLB or glTF, or the script that makes it, which is run
    model: PathBuf,
    /// The folder files may be read from, when the textures are not beside the model
    /// [default: the folder of the model]
    #[arg(long)]
    folder: Option<PathBuf>,
    /// The PNG to write, or `-` for the standard output
    /// [default: the name of the model with `.png`, in the current folder]
    #[arg(long)]
    output: Option<PathBuf>,
    /// Replace the file when it exists
    #[arg(long)]
    force: bool,
    /// The size in pixels, as 1920x1080 [default: 1024x1024]
    #[arg(long, value_name = "WxH", value_parser = size)]
    size: Option<(u32, u32)>,
    #[command(flatten)]
    look: Look,
    /// From the camera of a reference of the model, by its name or by its file
    #[arg(
        long,
        value_name = "NAME OR FILE",
        conflicts_with_all = ["view", "camera"],
        allow_hyphen_values = true
    )]
    reference: Option<String>,
    /// With the picture of the reference, beside the model or over it, as the reference has it.
    /// Beside, the picture that is written is wider than its size
    #[arg(long, requires = "reference")]
    with_reference: bool,
    #[command(flatten)]
    making: Making,
    /// With a variant of the model, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    variant: Option<String>,
    /// With the changes tried in the window on the model, or on the variant
    #[arg(long)]
    trial: bool,
    /// With a script, the model at a moment of one of its movements, by its name: `--at` says the
    /// time in seconds [default: its start]
    #[arg(long, value_name = "NAME", conflicts_with = "curtain")]
    motion: Option<String>,
    /// With a script, the parts that its matters break in their pieces, so far from each other: from 0,
    /// the whole model with its cracks, to 1. In a project that turns `destruction` on
    #[arg(
        long,
        value_name = "0 TO 1",
        value_parser = share,
        conflicts_with = "motion",
        allow_hyphen_values = true
    )]
    broken: Option<f32>,
    /// With --broken, a colour for each piece, and grey for what is not broken
    #[arg(long, requires = "broken")]
    piece_colours: bool,
    #[command(flatten)]
    against: Against,
    /// [default: studio]
    #[arg(long)]
    background: Option<BackgroundName>,
    /// How textures look from close [default: what the project says, or else smooth]
    #[arg(long)]
    textures: Option<TexturesName>,
    /// Draw lines on the ground every 10 cm
    #[arg(long)]
    grid: bool,
    /// Where the main light comes from, in degrees. Or `inside`: from every side, for what is under a
    /// roof [default: what the view of the project says, or else -42,50]
    #[arg(long, value_name = "YAW,PITCH|inside", value_parser = light, allow_hyphen_values = true)]
    light: Option<Lit>,
    /// What draws [default: a graphics card, or else the processor]
    #[arg(long)]
    driver: Option<DriverName>,
}

// Where the camera is, the same for a reference that is added. Not for the help, where it would be the
// one of the command.
#[derive(Args)]
pub struct Look {
    /// The side the model is seen from: three-quarters, front, back, left, right or top. Or eye-level,
    /// or a view of the project, by its name or by its file [default: three-quarters]
    #[arg(
        long,
        value_name = "NAME OR FILE",
        conflicts_with = "camera",
        allow_hyphen_values = true
    )]
    view: Option<String>,
    #[command(flatten)]
    eyes: Eyes,
    /// The exact camera: the `camera` that `--json` gives, or a file that holds it
    #[arg(long, value_name = "JSON OR FILE")]
    camera: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum BackgroundName {
    Studio,
    Transparent,
}

#[derive(Clone, Copy, ValueEnum)]
enum TexturesName {
    Smooth,
    Sharp,
}

impl From<TexturesName> for Filter {
    fn from(name: TexturesName) -> Self {
        match name {
            TexturesName::Smooth => Self::Smooth,
            TexturesName::Sharp => Self::Sharp,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum DriverName {
    Card,
    Software,
}

fn size(text: &str) -> Result<(u32, u32), String> {
    let side = |text: &str| {
        let side = text.parse().ok()?;
        (1..=LONGEST_SIDE).contains(&side).then_some(side)
    };
    text.split_once('x')
        .and_then(|(width, height)| Some((side(width)?, side(height)?)))
        .ok_or_else(|| {
            format!(
                "a size is WIDTHxHEIGHT, each from 1 to {} pixels",
                grouped(LONGEST_SIDE.into())
            )
        })
}

/// How far from each other the pieces are.
fn share(text: &str) -> Result<f32, String> {
    let share: Option<f32> = text.parse().ok();
    let share = share.filter(|share| (0.0..=1.0).contains(share));
    share.ok_or_else(|| {
        "the pieces go from 0, where they are the whole model, to 1, the furthest from each other"
            .to_owned()
    })
}

/// The light that is asked for.
#[derive(Clone, Copy)]
enum Lit {
    From(Light),
    Inside,
}

/// What `--json`, `--light` and a view of the project call the light of the inside.
pub const INSIDE: &str = "inside";

fn light(text: &str) -> Result<Lit, String> {
    if text == INSIDE {
        return Ok(Lit::Inside);
    }
    let light = text.split_once(',').and_then(|(yaw, pitch)| {
        let (yaw, pitch) = (yaw.parse().ok()?, pitch.parse().ok()?);
        Some(Light { yaw, pitch })
    });
    let light = light.ok_or("a light is `inside` or YAW,PITCH, two numbers of degrees")?;
    light.check()?;
    Ok(Lit::From(light))
}

/// A camera as `--json` writes it and as `--camera` takes it.
#[derive(Serialize, Deserialize)]
pub struct CameraValues {
    target: [f32; 3],
    yaw: f32,
    pitch: f32,
    distance: f32,
    field_of_view: f32,
}

impl From<CameraValues> for Camera {
    fn from(values: CameraValues) -> Self {
        Self {
            target: Vec3::from_array(values.target),
            yaw: values.yaw,
            pitch: values.pitch,
            distance: values.distance,
            field_of_view: values.field_of_view,
        }
    }
}

impl From<Camera> for CameraValues {
    fn from(camera: Camera) -> Self {
        Self {
            target: camera.target.to_array(),
            yaw: camera.yaw,
            pitch: camera.pitch,
            distance: camera.distance,
            field_of_view: camera.field_of_view,
        }
    }
}

#[derive(Serialize)]
struct Report {
    /// As it was given, or the name chosen.
    file: String,
    width: u32,
    height: u32,
    camera: CameraValues,
    /// `inside`, or None for the one that has a direction.
    light: Option<&'static str>,
    textures: Textures,
    /// The one of the project that was asked for.
    view: Option<Named>,
    /// The one whose camera was asked for.
    reference: Option<Named>,
    /// As it was given.
    model: String,
    /// The one that was drawn.
    variant: Option<Named>,
    /// Those of a script, with what it was drawn with. None for a file.
    settings: Option<Vec<SettingFacts>>,
    /// The moment of a movement that was drawn. None for the model at rest.
    motion: Option<Moment>,
    /// How its pieces were drawn. None for the whole model.
    broken: Option<BrokenReport>,
    /// The other model of the picture.
    other: Option<OtherReport>,
    adapter: Adapter,
    /// Those of the model, as `inspect` says them.
    findings: Vec<Finding>,
    /// What could not be drawn as the model says.
    drawing_findings: Vec<Finding>,
}

/// A moment of a movement of a script.
#[derive(Serialize)]
struct Moment {
    name: String,
    /// In seconds from its start.
    at: f32,
    /// How long it is.
    seconds: f64,
}

/// The pieces of a script, as they were drawn.
#[derive(Serialize)]
struct BrokenReport {
    /// How far from each other, from 0 to 1.
    apart: f32,
    /// How many there are in the picture.
    pieces: usize,
    /// Whether each had a colour in place of its material.
    colours: bool,
}

/// The fields that it has in common with [`Report`] say the same of the other model.
#[derive(Serialize)]
struct OtherReport {
    model: String,
    /// `beside` or `curtain`.
    way: &'static str,
    /// Where the line of the curtain is.
    at: Option<f32>,
    variant: Option<Named>,
    settings: Option<Vec<SettingFacts>>,
    findings: Vec<Finding>,
    drawing_findings: Vec<Finding>,
}

/// How the textures look from close, and who said so.
#[derive(Serialize)]
struct Textures {
    /// `smooth` or `sharp`.
    filter: &'static str,
    /// `option`, `project` or `default`.
    from: &'static str,
}

#[derive(Serialize)]
struct Adapter {
    name: String,
    /// `card` or `software`.
    driver: &'static str,
    /// The name and the version of the driver, as it gives them.
    version: String,
}

/// Where the picture goes.
enum Destination {
    StandardOutput,
    File(PathBuf),
}

/// A model of the picture, ready to be sent to the card.
struct Laid<'a> {
    asked: Asked<'a>,
    opened: Opened,
    findings: Vec<Finding>,
    prepared: Prepared,
    /// Of the whole model.
    bounds: Bounds,
    /// How many pieces it is in. None for the whole model.
    pieces: Option<usize>,
    /// With its changes and those of the variants that its script places, when it has some, and the parts
    /// of a variant that it does not have.
    changed: Option<(Looks, Vec<Finding>)>,
}

impl<'a> Laid<'a> {
    fn new(
        asked: Asked<'a>,
        mut opened: Opened,
        breaks: Option<(&Breaks, bool)>,
        destination: &Destination,
        limits: &Limits,
    ) -> Result<Self, Failure> {
        let findings = Facts::of(asked.model, &opened.reading, &opened.folder)?.findings;
        if let Destination::File(path) = destination {
            never_a_source(path, &opened)?;
        }
        // Its facts are those of the model alone.
        let (model, mut worked) = (&mut opened.reading.model, zones::Worked::default());
        let unfound = zones::put(model, &opened.changes, &mut worked, &|| true);
        let unfound = unfound.unwrap_or_default();
        // Its signs are drawn as its export paints them.
        let shown = (opened.picture, &opened.signs);
        let folder = &opened.folder;
        let mut prepared = times::spent(times::PREPARED, || {
            with_signs_shown(&mut opened.reading.model, shown, limits, |model| {
                Prepared::new(folder, model, limits)
            })
        });
        let bounds = bounds(&prepared, asked.model)?;
        let is_dressed = !opened.reading.model.dressed.is_empty();
        let is_changed =
            asked.trial || opened.variant.is_some() || asked.making.has_zones() || is_dressed;
        let changed = is_changed
            .then(|| changed(&asked, &opened, destination, &unfound))
            .transpose()?;
        let pieces = match breaks {
            Some((breaks, has_colours)) => {
                let looks = changed.as_ref().map(|(looks, _)| looks);
                let model = &opened.reading.model;
                let broken = times::spent(times::PIECES, || {
                    break_up(&asked, &mut prepared, model, (breaks, has_colours), looks)
                });
                Some(broken?)
            }
            None => None,
        };
        Ok(Self {
            asked,
            opened,
            findings,
            prepared,
            bounds,
            pieces,
            changed,
        })
    }

    /// On the card with its changes, and what cannot be drawn as the model says.
    fn send(&self, renderer: &Renderer, limits: &Limits) -> Result<(Scene, Vec<Finding>), Failure> {
        let mut scene = renderer.upload(&self.prepared).map_err(not_drawn)?;
        let mut findings = self.prepared.findings.clone();
        findings.extend(scene.findings.iter().cloned());
        if let Some((looks, gone)) = &self.changed {
            findings.extend(gone.iter().cloned());
            let wardrobe = Wardrobe::new(&renderer.uploader(), limits.clone(), 0, || {});
            let wardrobe = wardrobe.map_err(|error| {
                let what = format!("the textures cannot be read: {error}");
                Failure::of_kind(Code::NoPicture, "graphics", None, what)
            })?;
            let dressed = wardrobe.dress_whole(&mut scene, &self.opened.folder, looks);
            findings.extend(dressed.wrong.into_iter().map(|wrong| {
                let place = format!("texture {:?}", wrong.file.path());
                let what = format!("it cannot be worn: {}", wrong.why);
                Finding::new(FindingKind::Damaged, place, what)
            }));
            findings.extend(
                dressed
                    .missing
                    .into_iter()
                    .map(|what| Finding::new(FindingKind::NotRead, "layers", what)),
            );
        }
        Ok((scene, findings))
    }

    /// Says what is not right in it, `drawing` being what cannot be drawn. The parts that are not broken come
    /// last, those of one reason together: a model may have thousands of them.
    fn warn(&self, drawing: &[Finding]) {
        let file = self.name();
        let findings = self.findings.iter().chain(drawing);
        let (whole, others): (Vec<&Finding>, Vec<&Finding>) =
            findings.partition(|finding| finding.kind == FindingKind::CannotBreak);
        for finding in others {
            let message = counted(finding);
            output::message_line("warning", Some(&file), Some(&finding.place), &message);
        }
        let whys = whole.iter().map(|finding| {
            let (_, why) = in_two(&finding.what);
            (finding.place.as_str(), why.unwrap_or(&finding.what))
        });
        for reason in unbroken::reasons(whys) {
            let (place, message) = match reason.parts[..] {
                [part] => {
                    let why = reason.why();
                    (
                        part,
                        format!("it cannot be broken into pieces, and is drawn as it is: {why}"),
                    )
                }
                _ => {
                    let what = "cannot be broken into pieces, and are drawn as they are";
                    ("", reason.said(what))
                }
            };
            output::message_line("warning", Some(&file), Some(place), &message);
        }
    }

    fn name(&self) -> String {
        self.asked.model.to_string_lossy().into_owned()
    }

    fn variant(&self) -> Option<Named> {
        self.opened.variant.clone().map(Named::from)
    }

    fn settings(&self) -> Option<Vec<SettingFacts>> {
        let settings = self.opened.settings.iter().map(SettingFacts::from);
        is_script(self.asked.model).then(|| settings.collect())
    }
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    // All that is wrong in the command is said before any work.
    let sight = options.look.sight()?;
    let other = options
        .against
        .other(&options.making, options.motion.is_some())?;
    let destination = destination(options, json)?;
    let model = &options.model;
    not_misnamed(model)?;
    if options.motion.is_some() && !is_script(model) {
        let what = "--motion goes with a script: a file declares no movement";
        return Err(Failure::usage_of(model, what));
    }
    if options.broken.is_some() && !is_script(model) {
        let what = "--broken goes with a script: a file does not say what it breaks into";
        return Err(Failure::usage_of(model, what));
    }

    let breaking = options.broken.map(|_| options.making.breaking());
    let asked = Asked {
        model,
        folder: options.folder.as_deref(),
        making: breaking.as_ref().unwrap_or(&options.making),
        variant: options.variant.as_deref(),
        trial: options.trial,
    };
    let limits = Limits::default();
    let (opened, moment) = match &options.motion {
        Some(name) => {
            let script = Script::named(model, options.folder.as_deref())?;
            let mut opened = asked.open_script(&script)?;
            let at = options.against.seconds().unwrap_or(0.0);
            let moment = pose(&asked, &script, &mut opened, (name, at))?;
            (opened, Some(moment))
        }
        None => (asked.open(&limits)?, None),
    };
    let breaks = options.broken.map(|_| breaks_of(&asked, &opened));
    let breaks = breaks.transpose()?;
    let reference = options.reference.as_deref();
    let reference = reference.map(|given| Referred::of(&opened, model, given));
    let reference = reference.transpose()?;
    let (viewpoint, view, is_inside) = match &reference {
        Some(reference) => (reference.viewpoint(), None, false),
        None => sight.viewpoint(&opened.folder)?,
    };
    if let (Destination::File(path), Some(reference)) = (&destination, &reference) {
        reference.never_its_picture(path)?;
    }
    // Before all that is long.
    let photo = reference.as_ref().filter(|_| options.with_reference);
    let photo = photo.map(|it| it.photo(&limits)).transpose()?;
    let broken = breaks
        .as_ref()
        .map(|breaks| (breaks, options.piece_colours));
    let laid = Laid::new(asked, opened, broken, &destination, &limits)?;
    let other = match &other {
        Some(other) => {
            let asked = Asked {
                model: other.model,
                folder: options.folder.as_deref(),
                making: &other.making,
                variant: other.variant,
                // What is tried is on the first one, as in the window.
                trial: false,
            };
            let opened = asked.open(&limits)?;
            let laid = Laid::new(asked, opened, None, &destination, &limits)?;
            Some((laid, other.way))
        }
        None => None,
    };

    let (width, height) = options.size.unwrap_or((SIDE, SIDE));
    let aspect = width as f32 / height as f32;
    let bounds = match viewpoint {
        // Of the pieces where they are drawn: at 1 for all, a wall that is whole would be small.
        Viewpoint::Side(_) => {
            let apart = options.broken.unwrap_or(0.0);
            laid.prepared.bounds_apart(apart).unwrap_or(laid.bounds)
        }
        Viewpoint::EyeLevel(..) | Viewpoint::Exact(_) => laid.bounds,
    };
    let camera = match &other {
        Some((other, way)) => {
            let company = way.company(other.bounds.size());
            viewpoint.camera_with(&bounds, &company, aspect)
        }
        None => viewpoint.camera(&bounds, aspect),
    };
    let mut request = Request::new(camera, width, height);
    if let Some(apart) = options.broken {
        request.breaking = Breaking {
            apart,
            colours: f32::from(u8::from(options.piece_colours)),
            faint: 0.0,
        };
    }
    let is_inside = match options.light {
        Some(Lit::From(light)) => {
            request.light = light;
            false
        }
        Some(Lit::Inside) => true,
        None => is_inside,
    };
    request.inside = f32::from(u8::from(is_inside));
    if let Some(BackgroundName::Transparent) = options.background {
        request.background = Background::Transparent;
    }
    let (filter, from, not_said) = textures(options, &laid.opened.folder);
    request.textures = filter;
    request.grid = options.grid;

    let (gpu, driver) = times::spent(times::PICTURE, || device(options.driver))?;
    let renderer = times::spent(times::PICTURE, || {
        Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT)
    });
    let mut renderer = renderer.map_err(not_drawn)?;
    let (scene, mut drawing_findings) =
        times::spent(times::PICTURE, || laid.send(&renderer, &limits))?;
    drawing_findings.extend(not_said);
    let theirs = match &other {
        Some((other, _)) => Some(other.send(&renderer, &limits)?),
        None => None,
    };
    let picture = times::spent(times::PICTURE, || {
        match other.as_ref().zip(theirs.as_ref()) {
            Some(((_, way), (theirs, _))) => {
                let cut = way.cut(aspect);
                request.aside = cut.host;
                let guest = Guest {
                    scene: theirs,
                    from: cut.line,
                    aside: cut.guest,
                };
                renderer.picture_with(&scene, &request, &guest)
            }
            None => renderer.picture(&scene, &request),
        }
    });
    let mut picture = picture.map_err(not_drawn)?;
    if let Some((photo, placed)) = &photo {
        picture = picture.with_reference(photo, placed);
    }
    let png = times::spent(times::WRITTEN, || picture.png()).map_err(not_drawn)?;

    laid.warn(&drawing_findings);
    let other = other.zip(theirs).map(|((other, way), (_, findings))| {
        other.warn(&findings);
        OtherReport::of(other, way, findings)
    });

    let path = match destination {
        Destination::StandardOutput => return Ok(output::print_bytes(&png, Code::Done)),
        Destination::File(path) => path,
    };
    times::spent(times::WRITTEN, || write(&path, &png, options.force))?;
    let report = Report {
        file: path.to_string_lossy().into_owned(),
        width: picture.width,
        height: picture.height,
        camera: camera.into(),
        light: is_inside.then_some(INSIDE),
        textures: Textures {
            filter: filter.name(),
            from,
        },
        view,
        reference: reference.map(|it| it.named()),
        model: laid.name(),
        variant: laid.variant(),
        settings: laid.settings(),
        motion: moment,
        broken: (options.broken.zip(laid.pieces)).map(|(apart, pieces)| BrokenReport {
            apart,
            pieces,
            colours: options.piece_colours,
        }),
        other,
        adapter: Adapter {
            driver,
            version: format!("{} {}", gpu.adapter.driver, gpu.adapter.driver_info),
            name: gpu.adapter.name,
        },
        findings: laid.findings,
        drawing_findings,
    };
    Ok(if json {
        output::print_document(&report, Code::Done)
    } else {
        let (width, height) = (report.width, report.height);
        // Smooth is what is expected.
        let sharp = match (filter, from) {
            (Filter::Smooth, _) => "",
            (Filter::Sharp, "project") => ", sharp textures, as the project says",
            (Filter::Sharp, _) => ", sharp textures",
        };
        let light = if is_inside { ", inside light" } else { "" };
        let line = format!(
            "{}: {width} x {height}{light}{sharp}\n",
            shown(&report.file)
        );
        output::print(&line, Code::Done)
    })
}

impl OtherReport {
    fn of(other: Laid<'_>, way: Way, drawing_findings: Vec<Finding>) -> Self {
        Self {
            model: other.name(),
            way: way.name(),
            at: way.at(),
            variant: other.variant(),
            settings: other.settings(),
            findings: other.findings,
            drawing_findings,
        }
    }
}

/// Puts the model of a script at a moment of one of its movements, by the places that are noted along
/// it, as the window and an export have them.
fn pose(
    asked: &Asked,
    script: &Script,
    opened: &mut Opened,
    (name, at): (&str, f32),
) -> Result<Moment, Failure> {
    let Some(motion) = opened.motions.iter().find(|it| it.name == name) else {
        let what = if opened.motions.is_empty() {
            "--motion goes with a script that declares movements: this one declares none".to_owned()
        } else {
            let names = opened.motions.iter().map(|it| it.name.as_str());
            format!(
                "it has no movement {}{}",
                quoted(name),
                or_which(name, names)
            )
        };
        return Err(Failure::usage_of(asked.model, what));
    };
    let seconds = motion.seconds;
    // As it is typed: 1.1 is not the same number in both.
    if !(0.0..=seconds as f32).contains(&at) {
        let (name, seconds) = (&motion.name, plain(seconds));
        let what = format!("the movement {name} lasts {seconds} s: --at goes from 0 to {seconds}");
        return Err(Failure::usage_of(asked.model, what));
    }
    let Some(run_with) = &opened.run_with else {
        let what = "--motion goes with a script: a file declares no movement";
        return Err(Failure::usage_of(asked.model, what));
    };
    let (rest, _) = script
        .run(run_with)
        .map_err(|error| script.failure(error))?;
    let mut runs = Runs::new(script.runs_at_once());
    let noted = clips::noted_of(motion, || script.note(motion, &rest, run_with, &mut runs));
    let noted = noted.map_err(|why| export::not_noted(asked, &why))?;
    let places: Vec<_> = noted.at(at).collect();
    let moment = Moment {
        name: motion.name.clone(),
        at,
        seconds,
    };
    opened.reading.model.put_places(places);
    Ok(moment)
}

/// What the parts of a script break into, in a project that turns `destruction` on.
fn breaks_of(asked: &Asked, opened: &Opened) -> Result<Breaks, Failure> {
    let made_of = &opened.made_of;
    if !made_of.asks_for_destruction() {
        let what = "--broken goes with a script that asks for pieces: none of its parts has a matter with \
                    `pieces`";
        return Err(Failure::usage_of(asked.model, what));
    }
    let (is_on, unsaid) = inspect::destruction(&opened.folder, made_of);
    if let Some(unsaid) = unsaid {
        return Err(inspect::module_not_said(asked.model, &unsaid));
    }
    if !is_on {
        let what = format!(
            "destruction is off in {}, and nothing is broken: write destruction = true under [modules]",
            project::FILE
        );
        return Err(Failure::usage_of(asked.model, what));
    }
    let model = (&opened.reading.model, made_of);
    inspect::breaks_of(asked.model, &opened.folder, model, &opened.changes)
}

/// Puts a model in its pieces, and gives how many there are. What is not broken, and what the pieces do not
/// show, is said with what is prepared. `has_colours` is whether each has its own, and `looks` are those of its
/// changes.
fn break_up(
    asked: &Asked,
    prepared: &mut Prepared,
    model: &Model,
    (breaks, has_colours): (&Breaks, bool),
    looks: Option<&Looks>,
) -> Result<usize, Failure> {
    let refused = |kind: &str, what: String| {
        Failure::of_kind(Code::ModelErrors, kind, Some(asked.model), what)
    };
    let shattered = Shattered::of(breaks, &|| true, kept_pieces::kept());
    let shattered = shattered.map_err(|error| match error {
        Unshattered::TooMuch { part, why } => {
            let part = model.part_path(part);
            let what = format!(
                "its parts are broken into too many pieces, all together: {why}, and {part:?} goes past them. A larger size makes fewer pieces"
            );
            refused("too_large", what)
        }
        Unshattered::Stopped => unreachable!("nobody stops it"),
    });
    let Shattered { parts, whole } = shattered?;
    if parts.is_empty() {
        let paths: Vec<String> = whole.iter().map(|it| model.part_path(it.0)).collect();
        let each = || {
            paths
                .iter()
                .zip(&whole)
                .map(|(part, (_, why))| (part.as_str(), why.as_str()))
        };
        let what = "cannot be broken into pieces";
        let whys: Vec<String> = each()
            .map(|(part, why)| format!("{part:?} {what}: {why}"))
            .collect();
        let reasons = unbroken::reasons(each());
        let lines = reasons.iter().map(|it| it.said(what)).collect();
        let what = match whys.is_empty() {
            true => {
                "no part that is seen has a shape to break: there are no pieces to draw".to_owned()
            }
            false => whys.join(". "),
        };
        return Err(refused("cannot_break", what).said_by(lines));
    }
    let in_pieces = prepared.with_pieces(model, &parts);
    *prepared = in_pieces.map_err(|refusal| refused("too_large", refusal.to_string()))?;
    prepared
        .findings
        .extend(whole.into_iter().map(|(part, why)| {
            let path = model.part_path(part);
            let what = format!("it cannot be broken into pieces, and is drawn as it is: {why}");
            Finding::new(FindingKind::CannotBreak, path.clone(), what).about(Some(path), None)
        }));
    let has_more = |part: &usize| {
        looks.is_some_and(|looks| has_layers(model, looks, *part) || has_zones(model, looks, *part))
    };
    let broken: Vec<usize> = parts.iter().map(|(part, _)| *part).collect();
    // A zone is said with what it is on.
    let zones = model.zones.iter().flatten().map(|zone| zone.part);
    let left_out: HashSet<usize> = zones.chain(broken.iter().copied()).collect();
    let is_drawn = |part: usize| model.parts[part].mesh.is_some();
    let coloured = (0..model.parts.len())
        .filter(|part| has_colours && is_drawn(*part) && !left_out.contains(part));
    let coloured: Vec<usize> = coloured.collect();
    for (what, parts) in [
        (
            "the layers and the zones of a part are not drawn on its pieces",
            broken,
        ),
        (
            "the layers and the zones of what is whole are not drawn beside the colours of the pieces",
            coloured,
        ),
    ] {
        let all = parts.len();
        let bare = parts.into_iter().filter(has_more);
        let bare: Vec<String> = bare.map(|part| model.part_path(part)).collect();
        if !bare.is_empty() {
            let what = format!("{what}: {}", unbroken::which(&bare, all));
            let finding = Finding::new(FindingKind::NotRead, "pieces", what);
            prepared.findings.push(finding);
        }
    }
    Ok(parts.iter().map(|(_, own)| own.broken.pieces.len()).sum())
}

fn has_layers(model: &Model, looks: &Looks, part: usize) -> bool {
    let surfaces = model.parts[part]
        .mesh
        .map(|mesh| &model.meshes[mesh].surfaces);
    let mut surfaces = surfaces.into_iter().flatten();
    surfaces.any(|surface| {
        let material = surface.material;
        let look = looks.of(Piece { part, material });
        !look.hidden && !look.layers.is_empty()
    })
}

fn has_zones(model: &Model, looks: &Looks, part: usize) -> bool {
    let mut zones = model.zones.iter().flatten();
    zones.any(|zone| zone.on == part && !looks.hides(zone.part))
}

/// How the textures look: the option first, then what the project says. When that is not understood,
/// the picture is made all the same, and it is said.
fn textures(options: &Options, folder: &Folder) -> (Filter, &'static str, Option<Finding>) {
    if let Some(name) = options.textures {
        return (name.into(), "option", None);
    }
    match project::textures(folder) {
        Ok(Some(filter)) => (filter, "project", None),
        Ok(None) => (Filter::default(), "default", None),
        Err(error) => {
            let what = format!("they are drawn smooth: {}: {error}", project::FILE);
            let finding = Finding::new(FindingKind::NotRead, "textures", what);
            (Filter::default(), "default", Some(finding))
        }
    }
}

/// The size of what a model shows, which every camera but an exact one depends on.
pub fn bounds(prepared: &Prepared, model: &Path) -> Result<Bounds, Failure> {
    prepared.bounds.ok_or_else(|| {
        let what = "the model shows nothing: there is no picture to make";
        Failure::of_kind(Code::ModelErrors, "nothing_shown", Some(model), what)
    })
}

/// The model with its changes, and the parts of a variant that it does not have. What is not right in
/// them is said, and the rest is drawn.
fn changed(
    asked: &Asked,
    opened: &Opened,
    destination: &Destination,
    unfound: &[zones::Unfound],
) -> Result<(Looks, Vec<Finding>), Failure> {
    let Opened { changes, known, .. } = opened;
    let places = Places::of(&opened.reading.model);
    let looks = places.looks(changes);
    if let Destination::File(path) = destination {
        let worn = places.pieces().flat_map(|piece| {
            let look = looks.of(piece);
            let layers = look.layers.iter().filter_map(|it| it.look.texture.clone());
            look.texture.into_iter().chain(layers).collect::<Vec<_>>()
        });
        let files = worn.flat_map(|worn| worn.files().values().cloned().collect::<Vec<_>>());
        never_worn(path, &opened.folder, files)?;
    }
    // Those of a variant are said one by one, with what they may be.
    let mut gone = Vec::new();
    let waiting = looks.waiting().iter().filter(|place| !known.has(place));
    let waiting = waiting.count();
    if opened.variant.is_some() || asked.making.has_zones() {
        let lost = variants::gone(&opened.reading.model, &places, known, changes);
        gone.extend(lost.into_iter().map(part_gone));
    } else if waiting > 0 {
        asked.warn(&format!(
            "{} of its changes are for places the model does not have",
            grouped(waiting as u64)
        ));
    }
    gone.extend(unfound.iter().map(|unfound| {
        let part = variants::Part::from(&unfound.zone);
        let finding = Finding::new(FindingKind::NotRead, part.words(), unfound.what.clone());
        finding.about(part.object, None)
    }));
    if !looks.too_many_layers().is_empty() {
        let count = looks.too_many_layers().len();
        asked.warn(&format!(
            "{} of its parts have more than {MOST_LAYERS} layers: the lowest ones are not drawn",
            grouped(count as u64)
        ));
    }
    Ok((looks, gone))
}

pub(crate) fn part_gone(gone: variants::Gone) -> Finding {
    let why = match gone.part.zone {
        Some(_) => "nothing of the model is where it was made",
        None => "the model does not have it any more",
    };
    let mut what = format!("{why}: what is set on it is not drawn");
    if let Some(likely) = &gone.likely {
        what.push_str(&format!(". It may be {}", likely.words()));
    }
    let place = gone.part.words();
    let variants::Part {
        object, material, ..
    } = gone.part;
    Finding::new(FindingKind::PartGone, place, what).about(object, material)
}

/// Where the command says to look from.
pub enum Sight<'a> {
    Here(Viewpoint),
    /// A view of the project.
    Kept(&'a str),
}

impl Look {
    pub fn sight(&self) -> Result<Sight<'_>, Failure> {
        let given = self.view.as_deref();
        // Those that are always there win over a view of the project.
        let name = given.map_or(Some("three-quarters"), taken);
        let is_at_eye_level = name == Some("eye-level");
        if self.eyes.is_given() && !is_at_eye_level {
            let what = "--eye-height, --distance, --fov and --direction go with --view eye-level: a view \
                    or a reference of the project has its own";
            return Err(Failure::usage(what));
        }
        let viewpoint = if let Some(given) = &self.camera {
            Viewpoint::Exact(camera(given)?)
        } else if is_at_eye_level {
            let (eyes, direction) = self.eyes.values();
            Viewpoint::EyeLevel(eyes, direction)
        } else {
            match (name.and_then(views::side), given) {
                (None, Some(given)) => return Ok(Sight::Kept(given)),
                (side, _) => Viewpoint::Side(side.unwrap_or(View::ThreeQuarters)),
            }
        };
        viewpoint.check().map_err(Failure::usage)?;
        Ok(Sight::Here(viewpoint))
    }
}

impl Sight<'_> {
    /// With what the project of the opened folder keeps, which view it was, and whether it is in the
    /// light of the inside.
    pub fn viewpoint(self, folder: &Folder) -> Result<(Viewpoint, Option<Named>, bool), Failure> {
        let given = match self {
            Self::Here(viewpoint) => return Ok((viewpoint, None, false)),
            Self::Kept(given) => given,
        };
        let view = views::find(folder, &Views::of(folder), given)?;
        let named = Named {
            file: views::file_of(&view),
            name: view.name,
        };
        let viewpoint = Viewpoint::EyeLevel(view.eyes, view.direction);
        Ok((viewpoint, Some(named), view.is_inside))
    }
}

/// The camera given to `--camera`: its JSON, or a file that holds it.
fn camera(given: &str) -> Result<Camera, Failure> {
    let inline = given.trim_start().starts_with('{');
    let text = if inline {
        given.to_owned()
    } else {
        let path = Path::new(given);
        let read = || {
            let mut text = String::new();
            let file = File::open(path)?;
            file.take(LARGEST_CAMERA).read_to_string(&mut text)?;
            io::Result::Ok(text)
        };
        read().map_err(|error| Failure::unreadable(path, error.to_string()))?
    };
    let values: CameraValues = serde_json::from_str(&text)
        .map_err(|error| Failure::usage(format!("--camera is not a camera: {error}")))?;
    Ok(values.into())
}

fn destination(options: &Options, json: bool) -> Result<Destination, Failure> {
    let path = match &options.output {
        Some(path) if path.as_os_str() == "-" => {
            if json {
                let what = "--output - gives the picture: it does not go with --json";
                return Err(Failure::usage(what));
            }
            return Ok(Destination::StandardOutput);
        }
        Some(path) => path.clone(),
        // A path that names no file is refused when the model is opened.
        None => {
            let mut name = options.model.file_stem().unwrap_or_default().to_owned();
            name.push(".png");
            PathBuf::from(name)
        }
    };
    let png = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !png {
        let what = "only PNG is written: the name ends with .png";
        return Err(Failure::usage_of(&path, what));
    }
    if !options.force && fs::symlink_metadata(&path).is_ok() {
        return Err(exists(&path));
    }
    Ok(Destination::File(path))
}

fn exists(path: &Path) -> Failure {
    Failure::usage_of(path, "the file exists: --force replaces it")
}

/// The sources are read only, whatever is asked.
fn never_a_source(output: &Path, opened: &Opened) -> Result<(), Failure> {
    let Ok(target) = fs::canonicalize(output) else {
        return Ok(());
    };
    let textures = opened.reading.model.textures.iter();
    let mut sources = textures.filter_map(|texture| match &texture.source {
        TextureSource::File(path) => fs::canonicalize(path).ok(),
        TextureSource::Embedded(_) | TextureSource::Missing(_) => None,
    });
    let is_used = target == opened.real || opened.used.contains(&target);
    if is_used || sources.any(|source| source == target) {
        let what = "this file is part of the model: it is never written over";
        return Err(Failure::usage_of(output, what));
    }
    Ok(())
}

/// The same for the textures of the changes.
fn never_worn(
    output: &Path,
    folder: &Folder,
    mut files: impl Iterator<Item = TextureFile>,
) -> Result<(), Failure> {
    let Ok(target) = fs::canonicalize(output) else {
        return Ok(());
    };
    if files.any(|file| file.locate(folder).is_ok_and(|real| real == target)) {
        let what = "this file is a texture that is tried on the model: it is never written over";
        return Err(Failure::usage_of(output, what));
    }
    Ok(())
}

/// The device, and what it is: a card, or else the processor, unless one of them is asked for.
fn device(asked: Option<DriverName>) -> Result<(Gpu, &'static str), Failure> {
    let open = |driver| {
        let name = match driver {
            Driver::Card => "card",
            Driver::Software => "software",
        };
        Gpu::open(driver).map(|gpu| (gpu, name))
    };
    let opened = match asked {
        Some(DriverName::Card) => open(Driver::Card),
        Some(DriverName::Software) => open(Driver::Software),
        None => match open(Driver::Card) {
            Err(Error::NoAdapter { .. }) => match open(Driver::Software) {
                Ok(opened) => {
                    let what =
                        "no graphics card: the picture is drawn by the processor, which is slow";
                    output::message_line("warning", None, None, what);
                    Ok(opened)
                }
                Err(Error::NoAdapter { found, .. }) => {
                    let found = match found.as_slice() {
                        [] => "no device at all".to_owned(),
                        found => format!("only {}", found.join(", ")),
                    };
                    let what = format!(
                        "no graphics card, and no driver that runs on the processor (lavapipe): \
                         Vulkan finds {found}"
                    );
                    return Err(no_graphics(what));
                }
                other => other,
            },
            other => other,
        },
    };
    opened.map_err(not_drawn)
}

fn no_graphics(what: String) -> Failure {
    Failure::of_kind(Code::NoPicture, "no_graphics", None, what)
}

fn not_drawn(error: Error) -> Failure {
    let what = error.to_string();
    match error {
        Error::NoAdapter { .. } => no_graphics(what),
        Error::Size { .. } => Failure::usage(what),
        Error::Device(_)
        | Error::Unsupported { .. }
        | Error::Memory(_)
        | Error::Lost(_)
        | Error::Read(_) => Failure::of_kind(Code::NoPicture, "graphics", None, what),
    }
}

/// Writes beside the file, then renames: a picture is whole or not there.
fn write(path: &Path, bytes: &[u8], force: bool) -> Result<(), Failure> {
    let unwritable = |error: io::Error| {
        let what = format!("the file cannot be written: {error}");
        Failure::of_kind(Code::Unreadable, "unwritable", Some(path), what)
    };
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut beside = tempfile::Builder::new()
        .prefix(".kassets-")
        .suffix(".png")
        // As any new file: the mask of the user takes away what it takes.
        .permissions(Permissions::from_mode(0o666))
        .tempfile_in(folder)
        .map_err(unwritable)?;
    beside.write_all(bytes).map_err(unwritable)?;
    let named = if force {
        beside.persist(path)
    } else {
        beside.persist_noclobber(path)
    };
    match named {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Err(exists(path)),
        Err(error) => Err(unwritable(error.error)),
    }
}
