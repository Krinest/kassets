//! What a picture of a large assembly costs while the camera moves, for a test and for the example
//! `camera-times`, which runs on a card. Nothing that draws uses it.
//!
//! A picture is timed on the processor step by step (see [`Stages`]), then until the card is done
//! with it, and on the card by its own clock when it has one. Its draws and their triangles are those that
//! were asked for. What changes from one to the next is counted as `Renderer::draw_side` asks it of a
//! model without zones, layers, outline nor anything beside it, which the assemblies are.

use std::fs;
use std::hint::black_box;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use kassets_core::glam::{Quat, Vec3};
use kassets_core::motions::{Noted, Place, Track};
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits};
use kassets_script::{Files, Stop};

use crate::broken::Through;
use crate::drawn::Run;
use crate::lighting;
use crate::offscreen::extent;
use crate::prepared::LookKind;
use crate::renderer::{Common, view_projection};
use crate::scene::{Piece, Scene};
use crate::studio::{MAIN, RAYS};
use crate::{COLOR_FORMAT, Camera, Error, Gpu, Outline, Posing, Prepared, Renderer, Request, View};

/// Why an assembly is not measured, on one line.
type Failed = String;

/// How far the camera turns between two pictures, and the light, in degrees.
const TURN: f32 = 3.0;
const LIGHT_TURN: f32 = 15.0;
/// The images a light that moves may take to be exact again.
const MOST_IMAGES: usize = 100;
/// How far from the middle of an assembly the camera is for its pictures from close by, in metres.
const NEAR: f32 = 1.0;

/// What is measured.
pub struct Asked<'a> {
    /// The pieces of each assembly. Each count makes two: a few pieces placed again and again, then as
    /// many that are all different.
    pub counts: &'a [usize],
    /// The pictures while the camera moves, after the first one.
    pub pictures: usize,
    /// Those while the light moves, after them.
    pub lights: usize,
    /// The size of the pictures. What the processor does does not depend on it.
    pub size: (u32, u32),
}

/// What was measured of an assembly, beside the times that are written.
#[derive(Debug)]
pub struct Measured {
    pub count: usize,
    pub different: bool,
    /// Those of the model on the card.
    pub pieces: usize,
    /// Those of its pieces that a picture asks for while the camera moves, and their triangles.
    pub draws: usize,
    pub triangles: usize,
    /// The same from close by, where most of it is out of sight.
    pub near_draws: usize,
    pub near_triangles: usize,
    /// Those a map of its light asks for.
    pub map_draws: usize,
    /// Whether every picture was the exact one.
    pub exact: bool,
}

/// When each step of the last picture ended, on the processor.
#[derive(Clone, Copy)]
pub(crate) struct Stages {
    pub start: Instant,
    /// Its light is there, and what it is drawn with is written for the card.
    pub lit: Instant,
    /// Its pieces are chosen, sorted and their commands written.
    pub written: Instant,
    /// wgpu has checked them and made those of the driver, which it does once they are finished.
    pub translated: Instant,
    pub submitted: Instant,
}

/// What a [`Renderer`] that is measured keeps of its last picture.
pub(crate) struct Watch {
    /// None when the card has no timestamps.
    pub clock: Option<Clock>,
    pub stages: Option<Stages>,
}

/// Two timestamps of the card, before and after the commands of a picture.
pub(crate) struct Clock {
    pub set: wgpu::QuerySet,
    pub resolved: wgpu::Buffer,
    readable: wgpu::Buffer,
}

impl Watch {
    fn new(device: &wgpu::Device) -> Self {
        let wanted =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let clock = device.features().contains(wanted).then(|| {
            let buffer = |label, usage| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: 16,
                    usage,
                    mapped_at_creation: false,
                })
            };
            let resolved = wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC;
            let readable = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
            Clock {
                set: device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("picture"),
                    ty: wgpu::QueryType::Timestamp,
                    count: 2,
                }),
                resolved: buffer("picture timestamps", resolved),
                readable: buffer("picture timestamps, to read", readable),
            }
        });
        Self {
            clock,
            stages: None,
        }
    }

    /// What the card took for the last picture, by its own clock.
    fn on_card(&self, common: &Common) -> Option<Duration> {
        let clock = self.clock.as_ref()?;
        let mut encoder = common.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&clock.resolved, 0, &clock.readable, 0, 16);
        common.queue.submit([encoder.finish()]);
        clock.readable.map_async(wgpu::MapMode::Read, .., |_| {});
        done(common);
        let ticks: [u64; 2] = {
            let mapped = clock.readable.get_mapped_range(..).ok()?;
            bytemuck::pod_read_unaligned(&mapped[..16])
        };
        clock.readable.unmap();
        let period = f64::from(common.queue.get_timestamp_period());
        let nanoseconds = ticks[1].saturating_sub(ticks[0]) as f64 * period;
        Some(Duration::from_nanos(nanoseconds as u64))
    }
}

/// Waits for all that was given to the card.
fn done(common: &Common) {
    let _ = common.device.poll(wgpu::PollType::wait_indefinitely());
}

/// The script of an assembly of `count` pieces, on a square: three pieces placed again and again, or
/// all different ones with the same three materials. A third of them are glass.
pub fn script(count: usize, different: bool) -> String {
    let side = count.isqrt().max(1);
    format!(
        "return ka.model({{ version = 1, make = function()
    local steel = ka.material('steel', {{ tint = '#8a8f94', roughness = 0.3 }})
    local stone = ka.material('stone', {{ tint = '#b8b2a7', roughness = 0.8 }})
    local glass = ka.material('glass', {{ tint = '#9fb4c0', roughness = 0.1, opacity = 0.4 }})
    local paints = {{ steel, stone, glass }}
    local same = {{
        ka.part('post', {{ ka.box(0.1, 0.6, 0.1):paint(steel) }}),
        ka.part('block', {{ ka.box(0.2, 0.2, 0.2):paint(stone) }}),
        ka.part('pane', {{ ka.box(0.2, 0.4, 0.02):paint(glass) }}),
    }}
    local pieces = {{}}
    for at = 1, {count} do
        local piece = same[at % 3 + 1]
        if {different} then
            local size = 0.1 + at * 0.00001
            piece = ka.part('piece', {{ ka.box(size, 0.4, size):paint(paints[at % 3 + 1]) }})
        end
        pieces[at] = piece:move(at % {side} * 0.3, 0, at // {side} * 0.3):named('piece_' .. at)
    end
    return ka.part('assembly', pieces)
end }})
"
    )
}

/// Makes each assembly in `folder`, measures it, and writes the times in `out`, a line for each step.
pub fn assemblies(
    gpu: &Gpu,
    folder: &Path,
    asked: &Asked,
    out: &mut dyn Write,
) -> Result<Vec<Measured>, Failed> {
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT);
    let mut renderer = renderer.map_err(|error| error.to_string())?;
    renderer.watch = Some(Watch::new(&gpu.device));
    let has_clock = renderer.watch.as_ref().is_some_and(|it| it.clock.is_some());
    let card = if has_clock {
        "with its timestamps"
    } else {
        "which has no timestamps"
    };
    say(out, format!("on {}, {card}:", gpu.adapter.name));
    let mut measured = Vec::new();
    for &count in asked.counts {
        for different in [false, true] {
            let start = Instant::now();
            let (prepared, camera) = made(folder, count, different, asked.size)?;
            let assembly = Assembly {
                count,
                different,
                prepared: &prepared,
                camera,
                made: start.elapsed(),
            };
            let it = assembly.measure(&mut renderer, asked, out);
            measured.push(it.map_err(|error| error.to_string())?);
        }
    }
    Ok(measured)
}

/// The model of an assembly, ready for the card, and the camera of its first picture.
fn made(
    folder: &Path,
    count: usize,
    different: bool,
    (width, height): (u32, u32),
) -> Result<(Prepared, Camera), Failed> {
    let path = folder.join(format!("assembly-{count}-{different}.kasset"));
    fs::write(&path, script(count, different)).map_err(|error| error.to_string())?;
    let folder = Folder::open(folder).map_err(|error| error.to_string())?;
    let runnable = Runnable::named(&folder, &path).map_err(|error| error.to_string())?;
    let limits = kassets_script::Limits::default();
    let (stop, mut files) = (Stop::default(), Files::default());
    let made = kassets_script::model(&runnable, &Default::default(), &limits, &stop, &mut files);
    let made = made.map_err(|error| error.to_string())?;
    let model = &made.reading.model;
    let bounds = model.bounds().ok_or("the assembly is empty")?;
    let camera = Camera::named(View::ThreeQuarters, &bounds, width as f32 / height as f32);
    Ok((Prepared::new(&folder, model, &Limits::default()), camera))
}

struct Assembly<'a> {
    count: usize,
    different: bool,
    prepared: &'a Prepared,
    camera: Camera,
    /// What its script and making it ready took.
    made: Duration,
}

impl Assembly<'_> {
    fn measure(
        &self,
        renderer: &mut Renderer,
        asked: &Asked,
        out: &mut dyn Write,
    ) -> Result<Measured, Error> {
        let Self {
            different,
            prepared,
            made,
            ..
        } = *self;
        let count = prepared.pieces.len();
        let kind = if different {
            "all different"
        } else {
            "of three placed again and again"
        };
        let triangles = prepared.triangles_drawn();
        say(
            out,
            format!(
                "{count} pieces {kind}: {} meshes, {} materials, {triangles} triangles, made in {}",
                prepared.shapes.len(),
                prepared.materials.len(),
                ms(made)
            ),
        );
        let start = Instant::now();
        let mut scene = renderer.upload(prepared)?;
        let common = renderer.common.clone();
        done(&common);
        say(
            out,
            format!("  sent in {}, without its light", ms(start.elapsed())),
        );
        let (width, height) = asked.size;
        let texture = common.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("measured picture"),
            size: extent(width, height),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let mut request = Request::new(self.camera, width, height);
        let map_draws = scene.shadow_draws();
        let few = lighting::few(triangles, map_draws, common.triangles_an_image);

        let first = picture(renderer, &scene, &request, &view)?;
        let mut exact = first.exact;
        // A model that has no light yet has all of it at once.
        let maps = RAYS * map_draws;
        say(
            out,
            format!("  first picture, {maps} draws for its light: {first}"),
        );

        let mut near = request;
        near.camera.distance = near.camera.distance.min(NEAR);
        let mut drawn = [[0; 2]; 2];
        for ((request, what), drawn) in [
            (&mut request, "camera moving"),
            (&mut near, "the same from close by"),
        ]
        .into_iter()
        .zip(&mut drawn)
        {
            let mut moving = Vec::with_capacity(asked.pictures);
            for _ in 0..asked.pictures {
                request.camera.yaw += TURN;
                scene.asked.take();
                let taken = picture(renderer, &scene, request, &view)?;
                exact &= taken.exact;
                moving.push(taken);
            }
            *drawn = scene.asked.take();
            let [draws, triangles] = *drawn;
            let (calls, [choosing, boxes]) = calls(&common, &scene, request);
            say(
                out,
                format!(
                    "  {what}, its light kept: {}; {draws} draws of {triangles} triangles, {calls}, of \
                     which choosing and sorting alone {}, and the box of each piece against the view {}",
                    Taken::median(&moving),
                    ms(choosing),
                    ms(boxes)
                ),
            );
            if let Some(slowest) = moving.iter().max_by_key(|taken| taken.until_done) {
                say(out, format!("    the slowest: {slowest}"));
            }
        }
        let [[draws, triangles_asked], [near_draws, near_triangles]] = drawn;

        let mut lit = Vec::with_capacity(asked.lights);
        let mut more = 0;
        for _ in 0..asked.lights {
            request.light.yaw += LIGHT_TURN;
            let mut taken = picture(renderer, &scene, &request, &view)?;
            lit.push(taken);
            // Then the other directions, over the images that follow.
            while !taken.exact && more < MOST_IMAGES {
                taken = picture(renderer, &scene, &request, &view)?;
                more += 1;
            }
            exact &= taken.exact;
        }
        let maps = if few > 0 {
            format!("from {few} directions at first, exact after {more} more images")
        } else {
            format!("{} more draws for its light", MAIN * map_draws)
        };
        say(
            out,
            format!("  light moving, {maps}: {}", Taken::median(&lit)),
        );

        // Two pieces turn along a movement, as the window plays it: held, and without the script.
        let noted = Arc::new(turning(prepared));
        let mut placed = Vec::with_capacity(asked.pictures);
        let mut posed = Vec::with_capacity(asked.pictures);
        scene.hold(true);
        for at in 0..asked.pictures {
            let start = Instant::now();
            scene.pose(&noted, at as f32 / asked.pictures.max(1) as f32);
            placed.push(start.elapsed());
            posed.push(picture(renderer, &scene, &request, &view)?);
        }
        let median = |mut all: Vec<Duration>| {
            all.sort();
            all.get(all.len() / 2).copied().unwrap_or_default()
        };
        let taken = |time: fn(&Taken) -> Duration| median(posed.iter().map(time).collect());
        let posing = Posing {
            places: median(placed),
            light: taken(|it| it.lit),
            picture: taken(|it| it.written + it.translated + it.submitted),
        };
        say(
            out,
            format!(
                "  two pieces moving, without the script: {posing}; {}",
                Taken::median(&posed)
            ),
        );
        scene.hold(false);
        scene.rest();
        let mut images = 0;
        while !picture(renderer, &scene, &request, &view)?.exact && images < MOST_IMAGES {
            images += 1;
        }

        let start = Instant::now();
        let middle = [width as f32 / 2.0, height as f32 / 2.0];
        let question = renderer.ask(&scene, &request, middle)?;
        let asked_in = start.elapsed();
        let answer = loop {
            done(&common);
            if let Some(answer) = question.answer() {
                break answer?;
            }
        };
        let answered = start.elapsed();
        let what = if answer.piece.is_some() {
            "a piece"
        } else {
            "nothing"
        };
        say(
            out,
            format!(
                "  a click in the middle, on {what}: {} on the processor, answered in {}",
                ms(asked_in),
                ms(answered)
            ),
        );
        drop(question);
        scene.free();
        Ok(Measured {
            count: self.count,
            different,
            pieces: count,
            draws,
            triangles: triangles_asked,
            near_draws,
            near_triangles,
            map_draws,
            exact,
        })
    }
}

/// A movement of a second along which the first two pieces turn half a turn, each around its own
/// pivot.
fn turning(prepared: &Prepared) -> Noted {
    let mut parts: Vec<usize> = prepared.pieces.iter().map(|piece| piece.key.part).collect();
    parts.dedup();
    parts.truncate(2);
    parts.sort_unstable();
    let turns = [0.0, 0.25, 0.5].map(|turn| Quat::from_rotation_y(turn * std::f32::consts::TAU));
    let tracks = parts.into_iter().map(|part| {
        let local = &prepared.tree.locals[part];
        let place = Place::of(local).unwrap_or(Place {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        });
        Track {
            part,
            translations: vec![place.translation; turns.len()],
            rotations: turns.iter().map(|turn| place.rotation * *turn).collect(),
            scales: vec![place.scale],
        }
    });
    Noted {
        times: vec![0.0, 0.5, 1.0],
        values: vec![0.0, 0.5, 1.0],
        tracks: tracks.collect(),
        stays: Vec::new(),
    }
}

/// What a picture took.
#[derive(Clone, Copy)]
struct Taken {
    /// From the start of the picture on the processor until it was given to the card, by step: its
    /// light, writing its commands, translating them, submitting them.
    lit: Duration,
    written: Duration,
    translated: Duration,
    submitted: Duration,
    /// Until the card was done with all of it.
    until_done: Duration,
    /// Of its commands on the card, its light left out, when the card has a clock.
    on_card: Option<Duration>,
    exact: bool,
}

fn picture(
    renderer: &mut Renderer,
    scene: &Scene,
    request: &Request,
    view: &wgpu::TextureView,
) -> Result<Taken, Error> {
    let exact = renderer.follow(scene, request, &Outline::default(), view)?;
    let common = renderer.common.clone();
    done(&common);
    let ended = Instant::now();
    let watch = renderer.watch.as_ref().expect("it is measured");
    let stages = watch.stages.expect("a picture was drawn");
    let since = |at: Instant| at.duration_since(stages.start);
    Ok(Taken {
        lit: since(stages.lit),
        written: stages.written - stages.lit,
        translated: stages.translated - stages.written,
        submitted: stages.submitted - stages.translated,
        until_done: since(ended),
        on_card: watch.on_card(&common),
        exact,
    })
}

impl Taken {
    /// The median of each of the times, apart.
    fn median(all: &[Self]) -> String {
        if all.is_empty() {
            return "none".to_owned();
        }
        let median = |time: fn(&Self) -> Duration| {
            let mut times: Vec<_> = all.iter().map(time).collect();
            times.sort();
            times[times.len() / 2]
        };
        let on_card = all.iter().all(|it| it.on_card.is_some());
        let taken = Self {
            lit: median(|it| it.lit),
            written: median(|it| it.written),
            translated: median(|it| it.translated),
            submitted: median(|it| it.submitted),
            until_done: median(|it| it.until_done),
            on_card: on_card.then(|| median(|it| it.on_card.unwrap_or_default())),
            exact: all.iter().all(|it| it.exact),
        };
        format!("medians of {}, {taken}", all.len())
    }
}

impl std::fmt::Display for Taken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let processor = self.lit + self.written + self.translated + self.submitted;
        write!(
            f,
            "{} on the processor (light {}, commands {}, translated {}, submitted {}), done on the \
             card after {}",
            ms(processor),
            ms(self.lit),
            ms(self.written),
            ms(self.translated),
            ms(self.submitted),
            ms(self.until_done),
        )?;
        if let Some(on_card) = self.on_card {
            write!(f, ", its commands {} there", ms(on_card))?;
        }
        Ok(())
    }
}

/// What a picture sets before its draws: calls, and those that change what was there.
#[derive(Clone, Copy, Debug, Default)]
struct Calls {
    pipelines: [usize; 2],
    groups: [usize; 2],
    buffers: [usize; 2],
}

impl std::fmt::Display for Calls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [pipelines, new_pipelines] = self.pipelines;
        let [groups, new_groups] = self.groups;
        let [buffers, new_buffers] = self.buffers;
        write!(
            f,
            "{new_pipelines} changes of pipeline of {pipelines} asked, {new_groups} of \
             bindings of {groups}, {new_buffers} of buffers of {buffers}"
        )
    }
}

/// What is set while a pass is written, by where it is.
#[derive(Default)]
struct Recorder {
    calls: Calls,
    pipeline: usize,
    groups: [usize; 4],
    vertices: [usize; 2],
    index: usize,
}

fn at<T>(it: &T) -> usize {
    std::ptr::from_ref(it) as usize
}

fn set(count: &mut [usize; 2], there: &mut usize, new: usize) {
    count[0] += 1;
    if *there != new {
        count[1] += 1;
        *there = new;
    }
}

impl Recorder {
    fn pass(&mut self, scene: &Scene) {
        (self.pipeline, self.groups, self.vertices, self.index) = Default::default();
        self.group(0, &scene.lighting.lights_group);
        self.group(2, &scene.lighting.frame_group);
    }

    fn pipeline(&mut self, pipeline: &wgpu::RenderPipeline) {
        set(&mut self.calls.pipelines, &mut self.pipeline, at(pipeline));
    }

    fn group(&mut self, index: usize, group: &wgpu::BindGroup) {
        set(&mut self.calls.groups, &mut self.groups[index], at(group));
    }

    /// As `renderer::put`.
    fn put(&mut self, scene: &Scene, piece: &Piece) {
        let Some(shape) = &scene.shapes[piece.shape] else {
            return;
        };
        self.group(1, scene.values(piece));
        // Its own part of its room.
        let buffers = &mut self.calls.buffers;
        set(buffers, &mut self.vertices[0], at(&**shape));
        set(buffers, &mut self.vertices[1], at(&scene.places));
        set(buffers, &mut self.index, at(&**shape));
    }

    /// As `renderer::put_runs` one after the other, which asks only for what changes.
    fn put_run(&mut self, scene: &Scene, run: &Run, pipeline: &wgpu::RenderPipeline) {
        self.pipeline(pipeline);
        let Some(shape) = &scene.shapes[run.piece.shape] else {
            return;
        };
        self.group(1, scene.values(run.piece));
        let places = scene.places_group(run.piece);
        if self.groups[3] != at(places) {
            self.group(3, places);
        }
        let room = &shape.room;
        if self.vertices[0] != at(&room.vertices) {
            let buffers = &mut self.calls.buffers;
            set(buffers, &mut self.vertices[0], at(&room.vertices));
            set(buffers, &mut self.vertices[1], at(&scene.numbers_in_sight));
            set(buffers, &mut self.index, at(&room.triangles));
        }
    }

    fn put_with(&mut self, scene: &Scene, piece: &Piece, pipeline: &wgpu::RenderPipeline) {
        self.pipeline(pipeline);
        self.put(scene, piece);
    }
}

/// What a picture of this request asks of the card, and the time that choosing and sorting its pieces
/// take alone, then what looking at the box of each piece takes of it.
fn calls(common: &Common, scene: &Scene, request: &Request) -> (Calls, [Duration; 2]) {
    let view = &view_projection(request, scene, None);
    let sorted = || scene.clear_in_sight(view, request.camera.axes()[2]);
    let start = Instant::now();
    let (runs, _) = black_box(scene.at_once(view));
    black_box(sorted());
    let choosing = start.elapsed();
    let start = Instant::now();
    let in_sight = scene.pieces_shown();
    black_box(in_sight.filter(|it| scene.is_in_sight(it, view)).count());
    let boxes = start.elapsed();
    let runs_of = |kind: LookKind| {
        let runs = runs.iter();
        runs.filter(move |run| scene.materials[run.piece.material].kind == kind)
    };

    let pipelines = &common.pipelines;
    let mut recorder = Recorder::default();
    recorder.pass(scene);
    let cull = |run: &Run| scene.cull(run.piece);
    for run in runs_of(LookKind::Opaque) {
        recorder.put_run(scene, run, pipelines.model.depth.get(cull(run)));
    }
    recorder.pass(scene);
    for run in runs_of(LookKind::Opaque) {
        recorder.put_run(scene, run, pipelines.model.lit.solid.get(cull(run)));
    }
    recorder.pipeline(&pipelines.background);
    recorder.group(1, &scene.materials[0].values);
    for run in runs_of(LookKind::Cutout) {
        recorder.put_run(scene, run, pipelines.model.lit.cutout.get(cull(run)));
    }
    for Through { piece, .. } in sorted() {
        let inside = scene.materials[piece.material].double_sided;
        let faces = [
            inside.then(|| piece.hidden(true)),
            Some(piece.hidden(false)),
        ];
        for faces in faces.into_iter().flatten() {
            recorder.put_with(scene, piece, pipelines.model.lit.dimmed.get(faces));
            recorder.put_with(scene, piece, pipelines.model.lit.added.get(faces));
        }
    }
    // The tone of the picture, from its light, which is its only binding.
    (recorder.pipeline, recorder.groups) = Default::default();
    recorder.pipeline(&common.tones.tone);
    set(&mut recorder.calls.groups, &mut recorder.groups[0], 1);
    (recorder.calls, [choosing, boxes])
}

fn ms(time: Duration) -> String {
    format!("{:.2} ms", time.as_secs_f64() * 1e3)
}

/// A line for whoever reads, at once.
fn say(out: &mut dyn Write, line: String) {
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}
