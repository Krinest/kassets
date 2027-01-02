//! Draws a request.

use std::ops::{Deref, Range};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable, bytes_of};
use kassets_core::glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::broken::Through;
use crate::drawn::Run;
use crate::gpu::{with_memory, with_support};
use crate::layers::{Kit, Layered};
use crate::lighting::{GROUND_REACH, Shadows, TRIANGLES_AN_IMAGE, frame_group};
use crate::measure::{Stages, Watch};
use crate::offscreen::{check_size, extent};
use crate::packed::Packed;
use crate::parts::Marks;
use crate::pipelines::{
    Broken, ByCull, COLOURS_FORMAT, Cull, LIGHT_FORMAT, Layouts, Lit, Pipelines, STUDIO_FORMAT,
    Tones, Zones,
};
use crate::prepared::{self, LookKind};
use crate::scene::{OnCard, Piece, Room, Samplers, Sent, Shape, bind};
use crate::sending::{Stop, wait};
use crate::studio::{self, SIDE};
use crate::{
    Background, Beside, DEPTH_FORMAT, Error, Filter, Growth, Light, Outline, Picture, Prepared,
    Request, SAMPLES, Scene,
};

/// The pixels along a side of a depth map of what is beside the model, which is small and simple,
/// unless those of the model are fewer.
const BESIDE_MAP_SIDE: u32 = 256;

/// The levels of the studio, from what a mirror reflects to what a matte surface does.
const REFLECTION_LEVELS: u32 = 6;

/// Draws models with a device.
pub struct Renderer {
    pub(crate) common: Arc<Common>,
    format: wgpu::TextureFormat,
    tone: wgpu::Buffer,
    target: Option<Target>,
    /// What was last beside a model.
    pub(crate) beside: Option<Companion>,
    /// Only for what measures it.
    pub(crate) watch: Option<Watch>,
    /// What the last picture took: see [`Self::took`].
    took: Took,
}

/// What a picture took on the processor, step by step, and what it asked of the card: the line that
/// `KASSETS_TIMES` writes for an image of a window says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Took {
    /// Its light, and what it is drawn with, written for the card.
    pub light: Duration,
    /// What is in sight chosen and sorted, and the commands of its draws written.
    pub commands: Duration,
    /// These commands checked, translated for the driver and given to the card.
    pub sent: Duration,
    /// Those of its pieces, its light left out.
    pub draws: usize,
    /// How many pieces its parts are broken into, for a model in its pieces.
    pub pieces: Option<usize>,
}

/// What is beside a model, on the device of a [`Renderer`]. It has a light of its own, so that the
/// one of the model does not change.
pub struct Companion {
    is: Beside,
    pub(crate) scene: Scene,
}

impl Companion {
    fn new(common: &Common, beside: &Beside) -> Result<Self, Error> {
        let prepared = beside.reference.prepared(beside.place);
        let side = BESIDE_MAP_SIDE.min(common.shadows.maps);
        Ok(Self {
            is: *beside,
            scene: whole(Scene::new(common, &prepared, side, &|| true))?,
        })
    }

    /// The same as [`Scene::free`].
    pub fn free(self) {
        self.scene.free();
    }
}

/// What does not depend on the model.
pub(crate) struct Common {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    made: Arc<Made>,
    pub tones: Arc<Tones>,
    /// What an image may ask of the card for a light that moves.
    pub triangles_an_image: usize,
    /// How finely the light of a model is drawn.
    pub shadows: Shadows,
    /// The pictures of the models that are there.
    sent: Mutex<Sent<Packed, OnCard>>,
    /// Their shapes.
    shapes: Mutex<Sent<prepared::Shape, Shape>>,
    /// Where those are.
    rooms: Mutex<Vec<Weak<Room>>>,
}

impl Deref for Common {
    type Target = Made;

    fn deref(&self) -> &Made {
        &self.made
    }
}

/// What every renderer of a device draws with: made once, as its pipelines take a second on a card
/// that is software. It holds the studio on the card, half a megabyte, and what the driver keeps of
/// the pipelines; it goes with the last renderer of the device, so one that is lost leaves nothing.
pub(crate) struct Made {
    device: wgpu::Device,
    pub layouts: Layouts,
    pub pipelines: Pipelines,
    pub samplers: Samplers,
    pub smooth: wgpu::Sampler,
    pub nearer: wgpu::Sampler,
    pub studio: wgpu::TextureView,
    /// In place of the colours of the corners of a model that has none.
    pub no_colours: wgpu::TextureView,
    /// Made for the first layer: see `layers.rs`.
    pub kit: OnceLock<Result<Kit, String>>,
    /// The same for the first one on the edges or in the hollows.
    pub by_faces: OnceLock<Result<Arc<Lit>, String>>,
    /// The same for the first zone, then for the first one with such a layer.
    pub zones: [OnceLock<Result<Zones, String>>; 2],
    /// Made for the first model in its pieces: see `broken.rs`.
    pub broken: OnceLock<Arc<Broken>>,
    /// For each format of texture that is drawn in.
    tones: Mutex<Vec<(wgpu::TextureFormat, Arc<Tones>)>>,
}

/// Those of the devices that have renderers.
static MADE: Mutex<Vec<Weak<Made>>> = Mutex::new(Vec::new());

impl Made {
    fn of(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Arc<Self>, Error> {
        let find = |all: &mut Vec<Weak<Self>>| {
            all.retain(|made| made.strong_count() > 0);
            all.iter()
                .filter_map(Weak::upgrade)
                .find(|made| made.device == *device)
        };
        // Nothing that can panic is done while it is held.
        let lock = || MADE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(made) = find(&mut lock()) {
            return Ok(made);
        }
        // Not while it is held: the renderers of other devices would wait for it.
        let made = Arc::new(with_support(device, || Self::new(device, queue))?);
        let mut all = lock();
        Ok(find(&mut all).unwrap_or_else(|| {
            all.push(Arc::downgrade(&made));
            made
        }))
    }

    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let layouts = Layouts::new(device);
        let pipelines = Pipelines::new(device, &layouts);
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("smooth"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let nearer = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("nearer"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let studio = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("studio"),
            size: wgpu::Extent3d {
                depth_or_array_layers: 6,
                ..extent(SIDE as u32, SIDE as u32)
            },
            mip_level_count: REFLECTION_LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: STUDIO_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        reflect(device, queue, &layouts, &pipelines, &smooth, &studio);
        let studio = studio.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let no_colours = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("no colours"),
                size: wgpu::Extent3d::default(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOURS_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &[0; 4],
        );
        Self {
            device: device.clone(),
            samplers: Samplers::new(device),
            layouts,
            pipelines,
            smooth,
            nearer,
            studio,
            no_colours: no_colours.create_view(&Default::default()),
            kit: OnceLock::new(),
            by_faces: OnceLock::new(),
            zones: Default::default(),
            broken: OnceLock::new(),
            tones: Mutex::default(),
        }
    }

    /// Those that put a picture in that format.
    fn tones(&self, format: wgpu::TextureFormat) -> Result<Arc<Tones>, Error> {
        let find = |all: &[(wgpu::TextureFormat, Arc<Tones>)]| {
            let found = all.iter().find(|(made_for, _)| *made_for == format);
            found.map(|(_, tones)| tones.clone())
        };
        // The same as `MADE`.
        let lock = || self.tones.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tones) = find(&lock()) {
            return Ok(tones);
        }
        let device = &self.device;
        let made = Arc::new(with_support(device, || {
            Tones::new(device, &self.layouts, format)
        })?);
        let mut all = lock();
        Ok(find(&all).unwrap_or_else(|| {
            all.push((format, made.clone()));
            made
        }))
    }
}

impl Common {
    pub fn sent(&self) -> MutexGuard<'_, Sent<Packed, OnCard>> {
        // Nothing that can panic is done while it is held.
        self.sent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn shapes(&self) -> MutexGuard<'_, Sent<prepared::Shape, Shape>> {
        // The same.
        self.shapes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The rooms of the shapes that are there.
    pub fn rooms(&self) -> Vec<Arc<Room>> {
        // The same.
        let mut all = self.rooms.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|room| room.strong_count() > 0);
        all.iter().filter_map(Weak::upgrade).collect()
    }

    pub fn keep_room(&self, room: &Arc<Room>) {
        // The same.
        let mut all = self.rooms.lock().unwrap_or_else(PoisonError::into_inner);
        all.push(Arc::downgrade(room));
    }
}

/// Sends models to the device of a [`Renderer`] from another thread, while it draws.
#[derive(Clone)]
pub struct Uploader(pub(crate) Arc<Common>);

impl Uploader {
    /// Sends a model and lights it, in small steps: whoever draws with the same device never waits
    /// for more than one of them. It is given up, and gives nothing, once it is not wanted any more.
    /// It is for a picture that is read: a window has [`Self::upload_seen`].
    ///
    /// The pixels of its textures are then only on the card: see [`Prepared`].
    pub fn upload(
        &self,
        prepared: &Prepared,
        light: Light,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Result<Scene, Error>> {
        self.send(prepared, light, Purpose::Read, still_wanted)
    }

    /// The same for a window, which sees a large model before its light is exact: [`Renderer::follow`]
    /// and [`Renderer::go_on`] find the directions that it lacks. A small one has them all.
    pub fn upload_seen(
        &self,
        prepared: &Prepared,
        light: Light,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Result<Scene, Error>> {
        self.send(prepared, light, Purpose::Seen, still_wanted)
    }

    /// The same for a model that a hand is changing, which another one is about to follow: it is
    /// lit from fewer directions, and is [held](Scene::hold).
    pub fn upload_held(
        &self,
        prepared: &Prepared,
        light: Light,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Result<Scene, Error>> {
        self.send(prepared, light, Purpose::Held, still_wanted)
    }

    fn send(
        &self,
        prepared: &Prepared,
        light: Light,
        purpose: Purpose,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Result<Scene, Error>> {
        let common = &*self.0;
        let mut scene = match Scene::new(common, prepared, common.shadows.maps, still_wanted) {
            Ok(scene) => scene,
            Err(Stop::NotWanted) => return None,
            Err(Stop::Failed(error)) => return Some(Err(error)),
        };
        let mut go_on = |step| {
            wait(&common.device, step);
            still_wanted()
        };
        scene.hold(purpose == Purpose::Held);
        if purpose != Purpose::Read {
            scene.is_seen();
        }
        let is_coarse = match purpose {
            Purpose::Read => false,
            Purpose::Seen => scene.is_large(),
            Purpose::Held => true,
        };
        let is_lit = match is_coarse {
            true => scene.light_coarsely(common, light, &mut go_on),
            false => scene.light(common, light, &mut go_on),
        };
        is_lit.then(|| {
            prepared.let_go();
            Ok(scene)
        })
    }

    /// The same for what is beside a model, to give to [`Renderer::put_beside`].
    pub fn beside(&self, beside: &Beside, light: Light) -> Result<Companion, Error> {
        let common = &*self.0;
        let companion = Companion::new(common, beside)?;
        companion.scene.light(common, light, &mut |step| {
            wait(&common.device, step);
            true
        });
        Ok(companion)
    }
}

/// What a model is lit for when it is sent.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Read,
    Seen,
    Held,
}

/// What became of the light of a picture that was drawn: see [`Renderer::go_on`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Nothing is left to do.
    pub is_exact: bool,
    /// The picture is not the one that would be drawn now.
    pub is_changed: bool,
}

/// Another model in the same picture: the same camera, the same light and one ground, on which both
/// have their middle at the same place. Each has its side of a line, and nothing else tells them
/// apart: neither is resized.
#[derive(Clone, Copy)]
pub struct Guest<'a> {
    pub scene: &'a Scene,
    /// The line, in shares of the width: the guest is on its right.
    pub from: f32,
    /// The same as [`Request::aside`], for the guest: with the one of the request, the line cuts one
    /// picture. With others, the two are beside each other.
    pub aside: f32,
}

impl Guest<'_> {
    /// The first of its columns, in a picture of this width.
    fn line(&self, width: u32) -> u32 {
        (self.from.clamp(0.0, 1.0) * width as f32).round() as u32
    }
}

/// Where the light of a picture is drawn, before it is a picture.
struct Target {
    size: (u32, u32),
    light: wgpu::TextureView,
    depth: wgpu::TextureView,
    group: wgpu::BindGroup,
    /// Made for the first outline.
    marks: Option<Marks>,
}

/// The same as `Frame` in `model.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct FrameValues {
    view_projection: [f32; 16],
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    sharp: u32,
    shadow: u32,
    grid: u32,
    transparent: u32,
    size: [f32; 2],
    inside: f32,
    apart: f32,
    beside: [f32; 4],
}

impl FrameValues {
    /// Where the pieces are and how their textures are read, without any light.
    /// `apart` is how far from each other those of the scene are.
    pub fn of_pieces(view_projection: &Mat4, request: &Request, apart: f32) -> Self {
        Self {
            view_projection: view_projection.to_cols_array(),
            sharp: u32::from(request.textures == Filter::Sharp),
            apart,
            ..Self::zeroed()
        }
    }
}

impl Renderer {
    /// `format` is the one of the textures the pictures are drawn in: 8 bits a channel, in sRGB or
    /// not. The picture is the same: a texture that is not in sRGB receives the values of one that
    /// is.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<Self, Error> {
        Self::shaded(device, queue, format, Shadows::EXACT)
    }

    /// The same, with a light drawn that finely.
    pub fn shaded(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        shadows: Shadows,
    ) -> Result<Self, Error> {
        let made = Made::of(device, queue)?;
        let tones = made.tones(format)?;
        with_support(device, || {
            Self::make(device, queue, format, shadows, made, tones)
        })
    }

    fn make(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        shadows: Shadows,
        made: Arc<Made>,
        tones: Arc<Tones>,
    ) -> Self {
        Self {
            format,
            tone: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tone"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            target: None,
            beside: None,
            watch: None,
            took: Took::default(),
            common: Arc::new(Common {
                device: device.clone(),
                queue: queue.clone(),
                made,
                tones,
                triangles_an_image: TRIANGLES_AN_IMAGE,
                shadows,
                sent: Mutex::default(),
                shapes: Mutex::default(),
                rooms: Mutex::default(),
            }),
        }
    }

    /// Sends a model to the device. The scene is only for this renderer.
    pub fn upload(&self, prepared: &Prepared) -> Result<Scene, Error> {
        whole(Scene::new(
            &self.common,
            prepared,
            self.common.shadows.maps,
            &|| true,
        ))
    }

    /// To do the same from another thread.
    pub fn uploader(&self) -> Uploader {
        Uploader(self.common.clone())
    }

    /// Whether this can be drawn beside a model at once: else [`Renderer::draw`] makes it first.
    pub fn has_beside(&self, beside: &Beside) -> bool {
        let there = self.beside.as_ref().map(|there| &there.is);
        there.is_some_and(|is| (is.reference, is.place) == (beside.reference, beside.place))
    }

    /// What was last beside a model, and may be drawn at once.
    pub fn last_beside(&self) -> Option<Beside> {
        self.beside.as_ref().map(|there| there.is)
    }

    /// Takes what an [`Uploader`] made, and gives back the one that was there.
    pub fn put_beside(&mut self, companion: Companion) -> Option<Companion> {
        self.beside.replace(companion)
    }

    /// Draws in a texture of the size of the request and of the format of the renderer.
    ///
    /// The first picture of a light takes longer: the model is first seen from each direction light
    /// comes from. A scene of an [`Uploader`] has already been. The next ones only depend on the size
    /// of the picture.
    ///
    /// On a transparent background, the colours are not multiplied by the opacity, as in a PNG.
    pub fn draw(
        &mut self,
        scene: &Scene,
        request: &Request,
        picture: &wgpu::TextureView,
    ) -> Result<(), Error> {
        self.draw_lit(scene, request, &Outline::default(), picture, false)
            .map(|_| ())
    }

    /// The same for one image of a window, which must not wait for a very large model. While the
    /// light of such a model moves, it is approached, and may be a few images late. Whether the
    /// picture is the one of [`Renderer::draw`]: else the same request has to be drawn again, at
    /// the next image, until it is, or [gone on with](Self::go_on). One that is [held](Scene::hold) is
    /// not the exact one, and has nothing more to draw until it is let go.
    ///
    /// Only this one has an outline. Without any, it asks nothing of the card.
    pub fn follow(
        &mut self,
        scene: &Scene,
        request: &Request,
        outline: &Outline,
        picture: &wgpu::TextureView,
    ) -> Result<bool, Error> {
        self.draw_lit(scene, request, outline, picture, true)
    }

    /// The same as [`Self::follow`], with another model on a side of the picture. Only the first one
    /// has an outline, and something beside it.
    pub fn follow_with(
        &mut self,
        scene: &Scene,
        request: &Request,
        outline: &Outline,
        guest: &Guest,
        picture: &wgpu::TextureView,
    ) -> Result<bool, Error> {
        self.draw_two(scene, request, outline, guest, picture, true)
    }

    /// Finds more of the light of a picture that [`Self::follow`] or [`Self::follow_with`] drew before it
    /// was exact, by what an image may ask, and draws nothing: as long as the light that is seen is the
    /// same, so is the picture.
    pub fn go_on(&self, scene: &Scene, request: &Request, guest: Option<&Guest>) -> Progress {
        let width = request.width;
        let line = guest.map_or(width, |guest| guest.line(width));
        let own = (line > 0).then_some(scene);
        let theirs = guest.filter(|_| line < width).map(|guest| guest.scene);
        let mut progress = Progress {
            is_exact: true,
            is_changed: false,
        };
        for scene in own.into_iter().chain(theirs) {
            let followed = scene.follow(&self.common, request.light);
            progress.is_exact &= followed.is_exact;
            progress.is_changed |= followed.is_changed;
        }
        progress
    }

    fn draw_two(
        &mut self,
        scene: &Scene,
        request: &Request,
        outline: &Outline,
        guest: &Guest,
        picture: &wgpu::TextureView,
        is_bounded: bool,
    ) -> Result<bool, Error> {
        check_size(&self.common.device, request.width, request.height)?;
        let width = request.width;
        let line = guest.line(width);
        let mut theirs = *request;
        theirs.beside = None;
        theirs.growth = Growth::default();
        theirs.aside = guest.aside;
        // On the ground of the first one, which is where its own is.
        theirs.ground = None;
        // The camera is where it is for the first one: it is the guest that is brought there.
        let growth = &request.growth;
        let stands_at = scene.stands_at(request.ground) - growth.from + growth.to;
        theirs.camera.target += guest.scene.stands_at(None) - stands_at;
        let sides = [
            (scene, request, outline, 0..line),
            (guest.scene, &theirs, &Outline::default(), line..width),
        ];
        let mut is_exact = true;
        for (scene, request, outline, columns) in sides {
            if !columns.is_empty() {
                let drawn = self.draw_side(scene, request, outline, picture, (is_bounded, columns));
                is_exact &= drawn?;
            }
        }
        Ok(is_exact)
    }

    fn draw_lit(
        &mut self,
        scene: &Scene,
        request: &Request,
        outline: &Outline,
        picture: &wgpu::TextureView,
        is_bounded: bool,
    ) -> Result<bool, Error> {
        let columns = 0..request.width;
        self.draw_side(scene, request, outline, picture, (is_bounded, columns))
    }

    /// Draws those columns of a picture. The others stay as they are, but for the first ones, which
    /// come first and empty them.
    fn draw_side(
        &mut self,
        scene: &Scene,
        request: &Request,
        outline: &Outline,
        picture: &wgpu::TextureView,
        (is_bounded, columns): (bool, Range<u32>),
    ) -> Result<bool, Error> {
        let start = Instant::now();
        let asked = scene.asked.get()[0];
        check_size(&self.common.device, request.width, request.height)?;
        let size = (request.width, request.height);
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            // The old one goes first: both may not fit.
            self.target = None;
            let device = &self.common.device;
            self.target = Some(with_memory(device, || self.target(size))?);
        }
        if let Some(target) = &mut self.target
            && target.marks.is_none()
            && outline.is_seen()
        {
            let common = &*self.common;
            target.marks = Some(with_memory(&common.device, || Marks::new(common, size))?);
        }
        // At nothing, it is not there.
        let beside = request.beside.filter(|beside| beside.shown > 0.0);
        if let Some(beside) = beside.filter(|beside| !self.has_beside(beside)) {
            self.beside = Some(Companion::new(&self.common, &beside)?);
        }
        let common = &*self.common;
        scene.break_up(request.breaking);
        scene.stand_on(common, request.ground);
        let (light, is_exact) = if is_bounded {
            let followed = scene.follow(common, request.light);
            (followed.light, followed.is_exact)
        } else {
            scene.light(common, request.light, &mut |_| true);
            (request.light, true)
        };
        let companion = beside.zip(self.beside.as_ref()).map(|(beside, there)| {
            let other = &there.scene;
            // The light the model has now: two shadows never come from two places.
            other.light(common, light, &mut |_| true);
            // Each on the ground of both.
            let grounds = [&scene.lighting.ground, &other.lighting.ground];
            let groups = [
                frame_group(common, &scene.lighting.frame, grounds),
                frame_group(common, &other.lighting.frame, [grounds[1], grounds[0]]),
            ];
            (beside.shown, other, groups)
        });
        let frame_group = match &companion {
            Some((_, _, [own, _])) => own,
            None => &scene.lighting.frame_group,
        };

        let transparent = u32::from(request.background == Background::Transparent);
        let camera = &request.growth.camera(&request.camera);
        let [right, up, back] = camera.axes();
        let high = (camera.field_of_view.to_radians() / 2.0).tan();
        let aspect = request.aspect();
        let other = companion.as_ref().map(|(_, other, _)| *other);
        let view_projection = view_projection(request, scene, other);
        let breaking = scene.breaking();
        let frame = FrameValues {
            view_projection: view_projection.to_cols_array(),
            eye: camera.eye().extend(1.0).to_array(),
            right: (right * high * aspect).extend(breaking.faint).to_array(),
            up: (up * high).extend(breaking.colours).to_array(),
            // What is in the middle of a picture that is slid is beside where the camera looks.
            forward: (-back - right * high * 2.0 * request.aside)
                .extend(0.0)
                .to_array(),
            sharp: u32::from(request.textures == Filter::Sharp),
            shadow: u32::from(request.shadow),
            grid: u32::from(request.grid),
            transparent,
            size: [request.width as f32, request.height as f32],
            inside: request.inside,
            apart: breaking.apart,
            beside: companion.as_ref().map_or([0.0; 4], |(shown, other, _)| {
                let reach = other.radius * GROUND_REACH / request.growth.by;
                let center = request.growth.beside().transform_point3(other.center);
                [center.x, center.z, reach, shown.min(1.0)]
            }),
        };
        common
            .queue
            .write_buffer(&scene.lighting.frame, 0, bytes_of(&frame));
        if let Some((_, other, _)) = &companion {
            // In its own size, which does not grow.
            let theirs = FrameValues {
                view_projection: (view_projection * request.growth.beside()).to_cols_array(),
                eye: (request.camera.eye() - request.growth.apart)
                    .extend(1.0)
                    .to_array(),
                ..frame
            };
            common
                .queue
                .write_buffer(&other.lighting.frame, 0, bytes_of(&theirs));
        }
        let tone = [transparent, 0, 0, 0];
        common.queue.write_buffer(&self.tone, 0, bytes_of(&tone));

        let target = self.target.as_ref().expect("it was just made");
        let outlined = target.marks.as_ref().filter(|_| outline.is_seen());
        let outlined = outlined.and_then(|marks| {
            let outlined = scene.outlined(outline, &view_projection, size)?;
            Some((marks, outlined))
        });
        let lit = Instant::now();
        let mut encoder = common.device.create_command_encoder(&Default::default());
        let clock = self.watch.as_ref().and_then(|watch| watch.clock.as_ref());
        if let Some(clock) = clock {
            encoder.write_timestamp(&clock.set, 0);
        }
        let view = &view_projection;
        let (runs, numbers) = scene.at_once(view);
        common
            .queue
            .write_buffer(&scene.numbers_in_sight, 0, bytemuck::cast_slice(&numbers));
        let runs_of = |kind: LookKind| {
            let runs = runs.iter();
            runs.filter(move |run| scene.materials[run.piece.material].kind == kind)
        };
        let zones_of = |kind: LookKind| {
            scene.pieces_shown().filter(move |piece| {
                piece.over.is_some()
                    && scene.materials[piece.material].kind == kind
                    && scene.is_in_sight(piece, view)
            })
        };
        let opaque: Vec<&Run> = runs_of(LookKind::Opaque).collect();
        let cutout: Vec<&Run> = runs_of(LookKind::Cutout).collect();
        let asks = write_asks(common, scene, opaque.iter().chain(&cutout));
        let within = |pass: &mut wgpu::RenderPass| {
            pass.set_scissor_rect(columns.start, 0, columns.len() as u32, request.height);
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("depth"),
            depth_stencil_attachment: Some(depth(
                &target.depth,
                wgpu::LoadOp::Clear(0.0),
                wgpu::StoreOp::Store,
            )),
            ..Default::default()
        });
        within(&mut pass);
        bind_frame(&mut pass, scene, frame_group);
        put_runs(&mut pass, (common, scene), &opaque, None, asks);
        drop(pass);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("light"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.light,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(depth(
                &target.depth,
                wgpu::LoadOp::Load,
                match outlined {
                    Some(_) => wgpu::StoreOp::Store,
                    None => wgpu::StoreOp::Discard,
                },
            )),
            ..Default::default()
        });
        within(&mut pass);
        bind_frame(&mut pass, scene, frame_group);
        put_runs(
            &mut pass,
            (common, scene),
            &opaque,
            Some(|lit| &lit.solid),
            asks,
        );
        // In their order: a later one is over the others.
        for piece in zones_of(LookKind::Opaque) {
            put_zone(&mut pass, common, scene, piece, |zones| &zones.solid);
        }
        // Before the cutouts, whose edges mix with what is behind them.
        pass.set_pipeline(&common.pipelines.background);
        pass.set_bind_group(1, &scene.materials[0].values, &[]);
        pass.draw(0..3, 0..1);
        if let Some((shown, other, [_, group])) = &companion {
            bind_frame(&mut pass, other, group);
            let share = f64::from(*shown);
            pass.set_blend_constant(wgpu::Color {
                r: share,
                g: share,
                b: share,
                a: share,
            });
            for pipeline in [&common.pipelines.beside_depth, &common.pipelines.beside] {
                pass.set_pipeline(pipeline);
                for piece in &other.pieces {
                    put(&mut pass, other, piece);
                }
            }
            bind_frame(&mut pass, scene, frame_group);
        }
        let after = asks.map(|(asks, first)| (asks, first + opaque.len()));
        put_runs(
            &mut pass,
            (common, scene),
            &cutout,
            Some(|lit| &lit.cutout),
            after,
        );
        for piece in zones_of(LookKind::Cutout) {
            put_zone(&mut pass, common, scene, piece, |zones| &zones.cutout);
        }
        let clear = scene.clear_in_sight(view, back);
        for together in clear.chunk_by(|one, other| one.group == other.group) {
            // Of a hollow object, the inside is behind the outside.
            for backs in [true, false] {
                for seen in together {
                    if backs && !scene.materials[seen.piece.material].double_sided {
                        continue;
                    }
                    let faces = seen.piece.hidden(backs);
                    put_through(&mut pass, common, scene, seen, |lit| &lit.dimmed, faces);
                    put_through(&mut pass, common, scene, seen, |lit| &lit.added, faces);
                }
            }
        }
        if let Some(draft) = &scene.draft
            && let Some((corners, count)) = &draft.corners
            // Any of them says where the part is.
            && let Some(piece) = scene.pieces.iter().find(|it| it.key.part == draft.part)
        {
            pass.set_pipeline(&common.pipelines.draft);
            pass.set_bind_group(1, scene.values(piece), &[]);
            pass.set_vertex_buffer(0, corners.slice(..));
            pass.set_vertex_buffer(1, scene.places.slice(..));
            pass.draw(0..*count, piece.index..piece.index + 1);
        }
        scene.put_cracks(&mut pass);
        drop(pass);

        if let Some((marks, outlined)) = &outlined {
            let lit = (scene, frame_group);
            marks.draw(
                common,
                &mut encoder,
                lit,
                &target.depth,
                (outline, outlined),
            );
        }
        let load = match columns.start {
            0 => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            _ => wgpu::LoadOp::Load,
        };
        let mut pass = pass_from(&mut encoder, "tone", picture, load);
        within(&mut pass);
        pass.set_pipeline(&common.tones.tone);
        pass.set_bind_group(0, &target.group, &[]);
        pass.draw(0..3, 0..1);
        if let Some((marks, outlined)) = &outlined {
            // Again, only where it may be.
            let [x, y] = &outlined.place;
            let x = x.start.max(columns.start)..x.end.min(columns.end);
            if !x.is_empty() {
                pass.set_scissor_rect(x.start, y.start, x.len() as u32, y.len() as u32);
                pass.set_pipeline(&common.tones.outlined);
                pass.set_bind_group(1, &marks.group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        drop(pass);
        if let Some(clock) = clock {
            encoder.write_timestamp(&clock.set, 1);
            encoder.resolve_query_set(&clock.set, 0..2, &clock.resolved, 0);
        }
        let written = Instant::now();
        let commands = encoder.finish();
        let translated = Instant::now();
        common.queue.submit([commands]);
        let submitted = Instant::now();
        self.took = Took {
            light: lit - start,
            commands: written - lit,
            sent: submitted - written,
            draws: scene.asked.get()[0] - asked,
            pieces: scene.apart.as_ref().map(|own| own.count),
        };
        if let Some(watch) = &mut self.watch {
            watch.stages = Some(Stages {
                start,
                lit,
                written,
                translated,
                submitted,
            });
        }
        Ok(is_exact)
    }

    /// How long the light of the last picture took on the processor: the maps that it drew, and what
    /// the picture is drawn with.
    pub fn light_took(&self) -> Duration {
        self.took.light
    }

    /// What the last picture took, of the last side of one with a guest.
    pub fn took(&self) -> Took {
        self.took
    }

    /// Draws without a window, and reads the picture.
    pub fn picture(&mut self, scene: &Scene, request: &Request) -> Result<Picture, Error> {
        self.read(request, |renderer, view| {
            renderer.draw(scene, request, view)
        })
    }

    /// The same, with another model on a side of the picture.
    pub fn picture_with(
        &mut self,
        scene: &Scene,
        request: &Request,
        guest: &Guest,
    ) -> Result<Picture, Error> {
        let outline = Outline::default();
        self.read(request, |renderer, view| {
            let drawn = renderer.draw_two(scene, request, &outline, guest, view, false);
            drawn.map(|_| ())
        })
    }

    fn read(
        &mut self,
        request: &Request,
        draw: impl FnOnce(&mut Self, &wgpu::TextureView) -> Result<(), Error>,
    ) -> Result<Picture, Error> {
        check_size(&self.common.device, request.width, request.height)?;
        let texture = with_memory(&self.common.device, || {
            self.common.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("picture"),
                size: extent(request.width, request.height),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        })?;
        draw(self, &texture.create_view(&Default::default()))?;
        Picture::read(&self.common.device, &self.common.queue, &texture)
    }

    fn target(&self, (width, height): (u32, u32)) -> Target {
        let texture = |label, format, usage| {
            let texture = self.common.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(width, height),
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let read = wgpu::TextureUsages::TEXTURE_BINDING;
        let light = texture("light", LIGHT_FORMAT, read);
        let depth = texture("depth", DEPTH_FORMAT, wgpu::TextureUsages::empty());
        let resources = vec![
            wgpu::BindingResource::TextureView(&light),
            self.tone.as_entire_binding(),
        ];
        Target {
            size: (width, height),
            group: bind(
                &self.common.device,
                "tone",
                &self.common.layouts.tone,
                resources,
            ),
            light,
            depth,
            marks: None,
        }
    }
}

/// From the space of the model to its picture, without cutting it nor what is beside it.
pub(crate) fn view_projection(request: &Request, scene: &Scene, beside: Option<&Scene>) -> Mat4 {
    let camera = request.growth.camera(&request.camera);
    let mut near = camera.near(scene.center, scene.radius);
    if let Some(other) = beside {
        let center = request.growth.beside().transform_point3(other.center);
        near = near.min(camera.near(center, other.radius / request.growth.by));
    }
    let slid = Mat4::from_translation(Vec3::X * (request.aside * 2.0 / request.aspect()));
    slid * camera.view_projection(request.aspect(), near)
}

pub(crate) fn bind_frame(pass: &mut wgpu::RenderPass, lit: &Scene, frame_group: &wgpu::BindGroup) {
    pass.set_bind_group(0, &lit.lighting.lights_group, &[]);
    pass.set_bind_group(2, frame_group, &[]);
}

/// Of what is always wanted.
fn whole(scene: Result<Scene, Stop>) -> Result<Scene, Error> {
    match scene {
        Ok(scene) => Ok(scene),
        Err(Stop::Failed(error)) => Err(error),
        Err(Stop::NotWanted) => unreachable!("it is always wanted"),
    }
}

impl Piece {
    /// What to leave out so that only its fronts are drawn, or only its backs.
    pub(crate) fn hidden(&self, backs: bool) -> Cull {
        if self.mirrored == backs {
            Cull::Backs
        } else {
            Cull::Fronts
        }
    }
}

/// Draws the light of a piece alone, with its layers.
fn put_lit(
    pass: &mut wgpu::RenderPass,
    common: &Common,
    scene: &Scene,
    piece: &Piece,
    step: fn(&Lit) -> &ByCull,
    cull: Cull,
) {
    let layered = piece.layered.as_ref();
    let Some(layered) = layered.filter(|_| scene.shows_layers(piece)) else {
        pass.set_pipeline(step(&scene.pipelines(common).lit).get(cull));
        return put(pass, scene, piece);
    };
    pass.set_pipeline(step(&layered.lit).get(cull));
    pass.set_bind_group(3, &layered.group, &[]);
    put_layered(pass, scene, piece, layered, None);
}

/// Draws the light of what is seen through: a piece, or some of its triangles, those of a broken one.
fn put_through(
    pass: &mut wgpu::RenderPass,
    common: &Common,
    scene: &Scene,
    seen: &Through,
    step: fn(&Lit) -> &ByCull,
    cull: Cull,
) {
    let Some(triangles) = &seen.triangles else {
        return put_lit(pass, common, scene, seen.piece, step, cull);
    };
    pass.set_pipeline(step(&scene.pipelines(common).lit).get(cull));
    let third = scene.third(seen.piece);
    put_some(pass, scene, seen.piece, triangles.clone(), third);
}

/// Draws a piece with the pipeline that is set, which has its layers. `third` is as in [`put_some`].
fn put_layered(
    pass: &mut wgpu::RenderPass,
    scene: &Scene,
    piece: &Piece,
    layered: &Layered,
    third: Option<wgpu::BufferSlice>,
) {
    if layered.shape.is_none() {
        return put_some(pass, scene, piece, 0..scene.triangles(piece), third);
    }
    if let Some(third) = third {
        pass.set_vertex_buffer(2, third);
    }
    pass.set_bind_group(1, scene.values(piece), &[]);
    pass.set_vertex_buffer(1, scene.places.slice(..));
    let triangles = scene.triangles(piece);
    pass.draw(0..triangles as u32 * 3, piece.index..piece.index + 1);
    scene.asks(triangles);
}

/// Draws the light of a piece of a zone over what is there. Nothing until a
/// [`Wardrobe`](crate::Wardrobe) has made what draws it.
fn put_zone(
    pass: &mut wgpu::RenderPass,
    common: &Common,
    scene: &Scene,
    piece: &Piece,
    step: fn(&Zones) -> &ByCull,
) {
    let (Some(over), Some(layered)) = (&piece.over, &piece.layered) else {
        return;
    };
    if !scene.shows_layers(piece) {
        return;
    }
    let made = common.zones[usize::from(layered.shape.is_some())].get();
    let Some(Ok(zones)) = made else {
        return;
    };
    pass.set_pipeline(step(zones).get(scene.cull(piece)));
    pass.set_bind_group(3, &layered.group, &[]);
    put_layered(pass, scene, piece, layered, Some(over.weights.slice(..)));
}

/// What the draws of pieces together that follow each other in a pass have bound: the next one binds only
/// what changes, and nothing between two shapes of one room. Another draw forgets it.
#[derive(Default)]
struct Bound {
    room: Option<usize>,
    places: Option<usize>,
}

/// Writes for the card the draws of these runs, in their order, and gives where they are, from the first,
/// when it can ask for several of them at once. Else they are asked one after the other.
fn write_asks<'a, 'b>(
    common: &Common,
    scene: &'a Scene,
    runs: impl Iterator<Item = &'b &'b Run<'b>>,
) -> Option<(&'a wgpu::Buffer, usize)> {
    // Each draw says where its numbers start: without it, all would start at the first.
    let can = wgpu::Features::INDIRECT_FIRST_INSTANCE;
    if !common.device.features().contains(can) {
        return None;
    }
    #[cfg(test)]
    if scene.alone.get() || scene.one_by_one.get() {
        return None;
    }
    let args: Vec<_> = runs
        .map(|run| {
            let shape = scene.shapes[run.piece.shape].as_ref();
            let args = shape.map(|shape| {
                let indexes = run.indexes.clone().unwrap_or_else(|| shape.indexes());
                wgpu::util::DrawIndexedIndirectArgs {
                    index_count: indexes.len() as u32,
                    instance_count: run.numbers.len() as u32,
                    first_index: indexes.start,
                    base_vertex: 0,
                    first_instance: run.numbers.start,
                }
            });
            // One without a shape is not drawn.
            args.unwrap_or(wgpu::util::DrawIndexedIndirectArgs {
                index_count: 0,
                instance_count: 0,
                first_index: 0,
                base_vertex: 0,
                first_instance: 0,
            })
        })
        .collect();
    if !args.is_empty() {
        let bytes = bytemuck::cast_slice(&args);
        common.queue.write_buffer(&scene.asks_in_sight, 0, bytes);
    }
    Some((&scene.asks_in_sight, 0))
}

/// Draws runs of pieces together: the depth of what is solid without a step, else the light of what is
/// solid or cut out, and one with its layers alone. Those that follow each other with one pipeline, one
/// material and one room are asked at once from `asks`, the draws of [`write_asks`], from the one given
/// on for the first of these runs. Without it, those that are drawn by their vertices are asked in one draw
/// as long as their indexes follow each other.
fn put_runs(
    pass: &mut wgpu::RenderPass,
    (common, scene): (&Common, &Scene),
    runs: &[&Run],
    step: Option<fn(&Lit) -> &ByCull>,
    asks: Option<(&wgpu::Buffer, usize)>,
) {
    let pipelines = scene.pipelines(common);
    let pipeline = |run: &Run| {
        let cull = scene.cull(run.piece);
        match step {
            Some(step) => step(&pipelines.lit).get(cull),
            None => pipelines.depth.get(cull),
        }
    };
    let alone = |run: &Run| match step {
        Some(step) if run.piece.layered.is_some() && scene.shows_layers(run.piece) => Some(step),
        _ => None,
    };
    // What the runs that are asked at once have in common. The depth does not read the material.
    let key = |run: &Run| {
        let shape = scene.shapes[run.piece.shape].as_ref();
        (
            at(pipeline(run)),
            step.map(|_| at(scene.values(run.piece))),
            shape.map(|shape| at(&*shape.room)),
            at(scene.places_group(run.piece)),
        )
    };
    let mut bound = Bound::default();
    let mut first = 0;
    while first < runs.len() {
        let run: &Run = runs[first];
        if let Some(step) = alone(run) {
            bound = Bound::default();
            put_lit(pass, common, scene, run.piece, step, scene.cull(run.piece));
            first += 1;
            continue;
        }
        let mut end = first + 1;
        let own = key(run);
        let is_with = |next: &Run| alone(next).is_none() && key(next) == own;
        // Where the indexes drawn at once end.
        let mut last = run.indexes.as_ref().map(|indexes| indexes.end);
        if asks.is_some() {
            let next = runs[end..].iter().copied();
            end += next.take_while(|next| is_with(next)).count();
        } else if last.is_some() {
            let next = runs[end..].iter().copied();
            end += next
                .take_while(|next| {
                    let indexes = next.indexes.as_ref();
                    let follows = indexes.is_some_and(|it| Some(it.start) == last) && is_with(next);
                    if follows {
                        last = indexes.map(|it| it.end);
                    }
                    follows
                })
                .count();
        }
        let together = &runs[first..end];
        let at_once = asks.map(|(asks, at)| (asks, at + first));
        first = end;
        let Some(shape) = &scene.shapes[run.piece.shape] else {
            continue;
        };
        pass.set_pipeline(pipeline(run));
        // The same one again binds nothing.
        pass.set_bind_group(1, scene.values(run.piece), &[]);
        let places = scene.places_group(run.piece);
        if bound.places.replace(at(places)) != Some(at(places)) {
            pass.set_bind_group(3, places, &[]);
        }
        let room = &shape.room;
        if bound.room.replace(at(&**room)) != Some(at(&**room)) {
            pass.set_vertex_buffer(0, room.vertices.slice(..));
            pass.set_vertex_buffer(1, scene.numbers_in_sight.slice(..));
            pass.set_index_buffer(room.triangles.slice(..), wgpu::IndexFormat::Uint32);
        }
        match at_once {
            Some((asks, at)) => {
                let size = size_of::<wgpu::util::DrawIndexedIndirectArgs>() as u64;
                let count = together.len() as u32;
                pass.multi_draw_indexed_indirect(asks, at as u64 * size, count);
            }
            None => {
                let indexes = match (&run.indexes, last) {
                    (Some(indexes), Some(last)) => indexes.start..last,
                    _ => shape.indexes(),
                };
                pass.draw_indexed(indexes, 0, run.numbers.clone());
            }
        }
        let triangles = together.iter().map(|run| match &run.indexes {
            Some(indexes) => indexes.len() / 3,
            None => scene.triangles(run.piece) * run.numbers.len(),
        });
        scene.asks(triangles.sum());
    }
}

/// Where a value is.
fn at<T>(it: &T) -> usize {
    std::ptr::from_ref(it) as usize
}

/// Draws a piece alone with the pipeline that is set, one of the others of [`Scene::pipelines`] or of a
/// whole model.
pub(crate) fn put(pass: &mut wgpu::RenderPass, scene: &Scene, piece: &Piece) {
    let triangles = 0..scene.triangles(piece);
    put_some(pass, scene, piece, triangles, scene.third(piece));
}

/// The same for some of its triangles. `third` is what the pipeline reads beside the vertices and the
/// places, which is not the same for all of them.
fn put_some(
    pass: &mut wgpu::RenderPass,
    scene: &Scene,
    piece: &Piece,
    triangles: Range<usize>,
    third: Option<wgpu::BufferSlice>,
) {
    let Some(shape) = &scene.shapes[piece.shape] else {
        return;
    };
    pass.set_bind_group(1, scene.values(piece), &[]);
    pass.set_vertex_buffer(0, shape.vertices());
    pass.set_vertex_buffer(1, scene.places.slice(..));
    if let Some(third) = third {
        pass.set_vertex_buffer(2, third);
    }
    pass.set_index_buffer(shape.triangles(), wgpu::IndexFormat::Uint32);
    let corners = triangles.start as u32 * 3..triangles.end as u32 * 3;
    // Its indexes count from the start of its room, and its vertices are bound from its first one.
    let first_vertex = -(shape.first_vertex as i32);
    pass.draw_indexed(corners, first_vertex, piece.index..piece.index + 1);
    scene.asks(triangles.len());
}

pub(crate) fn depth(
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<f32>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load, store }),
        stencil_ops: None,
    }
}

/// A pass that covers the whole of a texture.
pub(crate) fn whole_pass<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'encoder> {
    let empty = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
    pass_from(encoder, label, view, empty)
}

/// The same, over what is there or not.
fn pass_from<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

/// A layer of a texture at one of its levels.
pub(crate) fn one(texture: &wgpu::Texture, layer: u32, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_mip_level: level,
        mip_level_count: Some(1),
        base_array_layer: layer,
        array_layer_count: Some(1),
        ..Default::default()
    })
}

/// Fills each level of the studio with what a rougher surface reflects of it.
fn reflect(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layouts: &Layouts,
    pipelines: &Pipelines,
    smooth: &wgpu::Sampler,
    studio: &wgpu::Texture,
) {
    let levels = SIDE.ilog2() + 1;
    // Each side with its smaller levels, as the card wants them: one side after the other.
    let mut data: Vec<u16> = Vec::new();
    for side in studio::cube().as_chunks::<{ SIDE * SIDE }>().0 {
        let mut pixels = side.to_vec();
        let mut width = SIDE;
        loop {
            data.extend(pixels.as_flattened().iter().map(|&value| half_float(value)));
            if width == 1 {
                break;
            }
            let next = width / 2;
            pixels = (0..next * next)
                .map(|index| {
                    let first = index / next * 2 * width + index % next * 2;
                    let four = [first, first + 1, first + width, first + width + 1];
                    std::array::from_fn(|channel| {
                        four.iter().map(|&at| pixels[at][channel]).sum::<f32>() / 4.0
                    })
                })
                .collect();
            width = next;
        }
    }
    let source = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("studio, as it is"),
            size: wgpu::Extent3d {
                depth_or_array_layers: 6,
                ..extent(SIDE as u32, SIDE as u32)
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: STUDIO_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&data),
    );
    let source = source.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    });
    let resources = vec![
        wgpu::BindingResource::TextureView(&source),
        wgpu::BindingResource::Sampler(smooth),
    ];
    let group = bind(device, "studio", &layouts.reflection, resources);
    let mut encoder = device.create_command_encoder(&Default::default());
    for level in 0..REFLECTION_LEVELS {
        for side in 0..6 {
            let mut pass = whole_pass(&mut encoder, "studio", &one(studio, side, level));
            pass.set_pipeline(&pipelines.reflection);
            pass.set_bind_group(0, &group, &[]);
            let instance = level * 6 + side;
            pass.draw(0..3, instance..instance + 1);
        }
    }
    queue.submit([encoder.finish()]);
}

/// The number on 16 bits nearest below a positive one that is not huge.
fn half_float(value: f32) -> u16 {
    // Below this the exponent is another one, and nothing is seen.
    if value < 6.2e-5 {
        return 0;
    }
    ((value.to_bits() >> 13) - (112 << 10)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{COLOR_FORMAT, Driver, Gpu};

    #[test]
    fn the_renderers_of_a_device_make_their_pipelines_once() {
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let renderer = |format| Renderer::new(&gpu.device, &gpu.queue, format).unwrap();
        let (first, again) = (renderer(COLOR_FORMAT), renderer(COLOR_FORMAT));
        let window = renderer(wgpu::TextureFormat::Bgra8Unorm);
        assert!(Arc::ptr_eq(&first.common.made, &again.common.made));
        assert!(Arc::ptr_eq(&first.common.made, &window.common.made));
        assert!(Arc::ptr_eq(&first.common.tones, &again.common.tones));
        assert!(!Arc::ptr_eq(&first.common.tones, &window.common.tones));
        // What is its own stays so.
        assert!(!Arc::ptr_eq(&first.common, &again.common));

        let other = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let elsewhere = Renderer::new(&other.device, &other.queue, COLOR_FORMAT).unwrap();
        assert!(!Arc::ptr_eq(&first.common.made, &elsewhere.common.made));

        let made = Arc::downgrade(&first.common.made);
        drop((first, again, window));
        assert!(made.upgrade().is_none(), "held once its renderers are gone");
    }

    #[test]
    fn a_number_goes_to_16_bits() {
        assert_eq!(half_float(0.0), 0);
        assert_eq!(half_float(1.0), 0x3c00);
        assert_eq!(half_float(0.5), 0x3800);
        assert_eq!(half_float(1.5), 0x3e00);
        assert_eq!(half_float(20.0), 0x4d00);
    }
}
