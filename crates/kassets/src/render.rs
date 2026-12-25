//! `ka render`: a picture of a model, without a window.

use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use kassets_core::changes::{Looks, MOST_LAYERS, Places, TextureFile};
use kassets_core::facts::Facts;
use kassets_core::glam::Vec3;
use kassets_core::model::{Bounds, TextureSource};
use kassets_core::views::{Views, taken};
use kassets_core::{Finding, FindingKind, Folder, Limits};
use kassets_render::{
    Background, COLOR_FORMAT, Camera, Driver, Error, Filter, Gpu, LONGEST_SIDE, Light, Prepared,
    Renderer, Request, SIDE, View, Viewpoint, Wardrobe,
};
use serde::{Deserialize, Serialize};

use crate::asked::{Asked, Making, Opened};
use crate::inspect::counted;
use crate::named::{ENDING, Named};
use crate::output::{self, Code, Failure, shown};
use crate::references::Referred;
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
    /// [default: studio]
    #[arg(long)]
    background: Option<BackgroundName>,
    /// How textures look from close [default: smooth]
    #[arg(long)]
    textures: Option<TexturesName>,
    /// Draw lines on the ground every 10 cm
    #[arg(long)]
    grid: bool,
    /// Where the main light comes from, in degrees [default: -42,50]
    #[arg(long, value_name = "YAW,PITCH", value_parser = light, allow_hyphen_values = true)]
    light: Option<Light>,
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
        .ok_or_else(|| format!("a size is WIDTHxHEIGHT, each from 1 to {LONGEST_SIDE} pixels"))
}

fn light(text: &str) -> Result<Light, String> {
    let light = text.split_once(',').and_then(|(yaw, pitch)| {
        let (yaw, pitch) = (yaw.parse().ok()?, pitch.parse().ok()?);
        Some(Light { yaw, pitch })
    });
    let light = light.ok_or("a light is YAW,PITCH, two numbers of degrees")?;
    light.check()?;
    Ok(light)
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
    /// The one of the project that was asked for.
    view: Option<Named>,
    /// The one whose camera was asked for.
    reference: Option<Named>,
    /// The one that was drawn.
    variant: Option<Named>,
    adapter: Adapter,
    /// Those of the model, as `inspect` says them.
    findings: Vec<Finding>,
    /// What could not be drawn as the model says.
    drawing_findings: Vec<Finding>,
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

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    // All that is wrong in the command is said before any work.
    let sight = options.look.sight()?;
    let destination = destination(options, json)?;

    let model = &options.model;
    let asked = Asked {
        model,
        folder: options.folder.as_deref(),
        making: &options.making,
        variant: options.variant.as_deref(),
        trial: options.trial,
    };
    let limits = Limits::default();
    let opened = asked.open(&limits)?;
    let Opened {
        folder, reading, ..
    } = &opened;
    let reference = options.reference.as_deref();
    let reference = reference.map(|given| Referred::of(&opened, model, given));
    let reference = reference.transpose()?;
    let (viewpoint, view) = match &reference {
        Some(reference) => (reference.viewpoint(), None),
        None => sight.viewpoint(folder)?,
    };
    let findings = Facts::of(model, reading, folder)?.findings;
    if let Destination::File(path) = &destination {
        never_a_source(path, &opened)?;
        if let Some(reference) = &reference {
            reference.never_its_picture(path)?;
        }
    }
    // Before all that is long.
    let photo = reference.as_ref().filter(|_| options.with_reference);
    let photo = photo.map(|it| it.photo(&limits)).transpose()?;
    let prepared = Prepared::new(folder, &reading.model, &limits);
    let bounds = bounds(&prepared, model)?;

    let (width, height) = options.size.unwrap_or((SIDE, SIDE));
    let camera = viewpoint.camera(&bounds, width as f32 / height as f32);
    let mut request = Request::new(camera, width, height);
    request.light = options.light.unwrap_or_default();
    if let Some(BackgroundName::Transparent) = options.background {
        request.background = Background::Transparent;
    }
    if let Some(TexturesName::Sharp) = options.textures {
        request.textures = Filter::Sharp;
    }
    request.grid = options.grid;

    let changed = (options.trial || opened.variant.is_some())
        .then(|| changed(&asked, &opened, &destination))
        .transpose()?;
    let (gpu, driver) = device(options.driver)?;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).map_err(not_drawn)?;
    let mut scene = renderer.upload(&prepared).map_err(not_drawn)?;
    let mut drawing_findings = prepared.findings.clone();
    drawing_findings.extend(scene.findings.iter().cloned());
    if let Some((looks, gone)) = &changed {
        drawing_findings.extend(gone.iter().cloned());
        let wardrobe = Wardrobe::new(&renderer.uploader(), limits, 0, || {});
        let wardrobe = wardrobe.map_err(|error| {
            let what = format!("the textures cannot be read: {error}");
            Failure::of_kind(Code::NoPicture, "graphics", None, what)
        })?;
        let dressed = wardrobe.dress_whole(&mut scene, folder, looks);
        drawing_findings.extend(dressed.wrong.into_iter().map(|wrong| {
            let place = format!("texture {:?}", wrong.file.path());
            let what = format!("it cannot be worn: {}", wrong.why);
            Finding::new(FindingKind::Damaged, place, what)
        }));
        drawing_findings.extend(
            dressed
                .missing
                .into_iter()
                .map(|what| Finding::new(FindingKind::NotRead, "layers", what)),
        );
    }
    let mut picture = renderer.picture(&scene, &request).map_err(not_drawn)?;
    if let Some((photo, placed)) = &photo {
        picture = picture.with_reference(photo, placed);
    }
    let png = picture.png().map_err(not_drawn)?;

    let file = model.to_string_lossy();
    for finding in findings.iter().chain(&drawing_findings) {
        let message = counted(finding);
        output::message_line("warning", Some(&file), Some(&finding.place), &message);
    }

    let path = match destination {
        Destination::StandardOutput => return Ok(output::print_bytes(&png, Code::Done)),
        Destination::File(path) => path,
    };
    write(&path, &png, options.force)?;
    let report = Report {
        file: path.to_string_lossy().into_owned(),
        width: picture.width,
        height: picture.height,
        camera: camera.into(),
        view,
        reference: reference.map(|it| it.named()),
        variant: opened.variant.map(|variant| Named {
            file: format!("{}{ENDING}", variant.file),
            name: variant.name,
        }),
        adapter: Adapter {
            driver,
            version: format!("{} {}", gpu.adapter.driver, gpu.adapter.driver_info),
            name: gpu.adapter.name,
        },
        findings,
        drawing_findings,
    };
    Ok(if json {
        output::print_document(&report, Code::Done)
    } else {
        let (width, height) = (report.width, report.height);
        let line = format!("{}: {width} x {height}\n", shown(&report.file));
        output::print(&line, Code::Done)
    })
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
    if opened.variant.is_some() {
        let lost = variants::gone(&places, known, changes);
        gone.extend(lost.into_iter().map(part_gone));
    } else if waiting > 0 {
        asked.warn(&format!(
            "{waiting} of its changes are for places the model does not have"
        ));
    }
    if !looks.too_many_layers().is_empty() {
        let count = looks.too_many_layers().len();
        asked.warn(&format!(
            "{count} of its parts have more than {MOST_LAYERS} layers: the lowest ones are not drawn"
        ));
    }
    Ok((looks, gone))
}

pub(crate) fn part_gone(gone: variants::Gone) -> Finding {
    let mut what = "the model does not have it any more: what is set on it is not drawn".to_owned();
    if let Some(likely) = &gone.likely {
        what.push_str(&format!(". It may be {}", likely.words()));
    }
    let place = gone.part.words();
    let variants::Part { object, material } = gone.part;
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
    /// With what the project of the opened folder keeps, and which view it was.
    pub fn viewpoint(self, folder: &Folder) -> Result<(Viewpoint, Option<Named>), Failure> {
        let given = match self {
            Self::Here(viewpoint) => return Ok((viewpoint, None)),
            Self::Kept(given) => given,
        };
        let view = views::find(folder, &Views::of(folder), given)?;
        let named = Named {
            file: views::file_of(&view),
            name: view.name,
        };
        Ok((Viewpoint::EyeLevel(view.eyes, view.direction), Some(named)))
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
        | Error::Unsupported(_)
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
