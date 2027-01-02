//! What the light of a model is made of: what each direction light comes from sees of it, and its
//! shadow on the ground.
//!
//! Each model has its own, so that the next one is lit while the last is still drawn, and one that
//! comes back is lit already.

mod still;

use std::cell::RefCell;
use std::mem::offset_of;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable, bytes_of};
use kassets_core::glam::Vec3;

use crate::Light;
use crate::camera::axes;
use crate::offscreen::extent;
use crate::pipelines::{GROUND_FORMAT, LIGHT_FORMAT, MAP_FORMAT};
use crate::prepared::{LookKind, Prepared};
use crate::renderer::{Common, FrameValues, depth, one, whole_pass};
use crate::scene::{Piece, Scene, bind};
use crate::studio::{self, AROUND, MAIN, RAYS, Ray};
use still::Still;

/// How finely the light of a model is drawn: the pixels along a side of each of its depth maps, and
/// of the picture of its ground, then one of how many of its directions a picture that is read is lit
/// from: a window sees them all come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shadows {
    pub maps: u32,
    pub ground: u32,
    pub step: usize,
}

impl Shadows {
    /// What the window and the command line draw with.
    pub const EXACT: Self = Self {
        maps: 512,
        ground: 768,
        step: 1,
    };
    /// For a test whose light is not compared with the one of the command line: without a card, the
    /// exact light is a third of what a test of the window takes. Its directions are those of a model
    /// under a hand.
    pub const COARSE: Self = Self {
        maps: 64,
        ground: 96,
        step: COARSE,
    };
}

/// A map is a little wider than the model, so that nothing touches its edges.
const MAP_AIR: f32 = 1.02;
/// How far the picture of the ground goes, in times the radius of the model.
pub(crate) const GROUND_REACH: f32 = 6.0;
/// Maps drawn in one go, and triangles. The card is shared: it must not be held for a whole large
/// model.
const MAPS_AT_ONCE: usize = 16;
const TRIANGLES_AT_ONCE: usize = 4_000_000;
/// The triangles an image asks for, at most, while the light of a large model moves: seven
/// milliseconds of a desktop card, by proportion of what a first picture takes there.
pub(crate) const TRIANGLES_AN_IMAGE: usize = 8_000_000;
/// The same for the draws, which are the processor's: about as long on that of a desktop, for a model
/// of many meshes. Those of one mesh are one draw.
pub(crate) const DRAWS_AN_IMAGE: usize = 8_000;
/// The maps of the main light. The ones after them are for a light that moves.
const EXACT: Range<usize> = AROUND..RAYS;
/// The directions of a main light that moves, when all of them are too many for an image: fewer
/// show as separate shadows.
const FEWEST: usize = 8;
const FEW: usize = 16;
/// One direction of so many is enough while a hand changes the model, and for a large one to be seen.
/// They are among the exact ones, whose maps are then drawn beside theirs.
const COARSE: usize = 4;
/// The same under a hand that changes a large model: its main light then has the [`FEWEST`] that it has
/// when it moves.
const COARSEST: usize = 8;
/// Of two lights, one that is seen and one that is being drawn. The same as in `lights.wgsl`.
const MOST_RAYS: usize = RAYS + 2 * FEW;
/// How wide the steps between the directions are smoothed on the ground, in times half a map.
const STEPS: f32 = 0.09;
/// Where each ray starts in the buffer of the depth maps: what every device takes.
const RAY_STRIDE: usize = 256;

/// How many directions the main light of a model of so many triangles, and of so many draws a map,
/// has while it moves, when an image may ask for `most` triangles and [`DRAWS_AN_IMAGE`]. None when
/// it can have them all.
pub(crate) fn few(triangles: usize, draws: usize, most: usize) -> usize {
    if triangles.saturating_mul(MAIN) <= most && draws.saturating_mul(MAIN) <= DRAWS_AN_IMAGE {
        0
    } else {
        let by_triangles = most / triangles.max(1);
        let by_draws = DRAWS_AN_IMAGE / draws.max(1);
        by_triangles.min(by_draws).clamp(FEWEST, FEW)
    }
}

/// How many more maps such a model has, for what does not move while the rest does: as many as its `few`
/// directions when they are too much for one image, and none when they fit. See `still.rs`.
pub(crate) fn kept(few: usize, triangles: usize, draws: usize, most: usize) -> usize {
    let fits = triangles.saturating_mul(few) <= most && draws.saturating_mul(few) <= DRAWS_AN_IMAGE;
    if fits { 0 } else { few }
}

/// The pieces whose shadows are drawn, in the order of their maps: by mesh, then by material for
/// those the light goes through, then as in the model. What a zone is over hides the light already.
/// What the pieces are made of decides it, never where they are: what moves keeps it. Then the draws
/// of a map when none is hidden.
pub(crate) fn casters(prepared: &Prepared) -> (Vec<u32>, usize) {
    let key = |index: &u32| {
        let piece = &prepared.pieces[*index as usize];
        let is_solid = prepared.materials[piece.material].kind == LookKind::Opaque;
        (piece.shape, (!is_solid).then_some(piece.material))
    };
    let pieces = (0..).zip(&prepared.pieces);
    let pieces = pieces.filter(|(_, piece)| piece.over.is_none());
    let mut casters: Vec<u32> = pieces.map(|(index, _)| index).collect();
    casters.sort_by_key(key);
    let draws = casters.chunk_by(|one, next| key(one) == key(next)).count();
    (casters, draws)
}

/// The bytes it takes on the card with maps of this side, of 16 bits a pixel, then the ground of
/// this side, of 64 and of 16.
pub(crate) const fn memory(side: u32, ground: u32, few: usize, kept: usize) -> u64 {
    side as u64 * side as u64 * (RAYS + 2 * few + kept) as u64 * 2
        + ground as u64 * ground as u64 * 10
}

pub(crate) struct Lighting {
    /// The pixels along a side of a depth map.
    side: u32,
    /// All the depth maps: those of the exact light, those of two lights that move, then those of what
    /// does not move.
    texture: wgpu::Texture,
    /// One view for each of them.
    maps: Vec<wgpu::TextureView>,
    rays: wgpu::Buffer,
    rays_group: wgpu::BindGroup,
    lights: wgpu::Buffer,
    /// The middle and half of the side of each map of what comes from around, as it was drawn: what
    /// `lights` says of them. A light that is given up half way leaves maps of several balls.
    around: RefCell<[[f32; 4]; AROUND]>,
    pub lights_group: wgpu::BindGroup,
    hidden: wgpu::TextureView,
    hidden_group: wgpu::BindGroup,
    pub ground: wgpu::TextureView,
    /// The frame that is drawn sees the ground.
    pub frame: wgpu::Buffer,
    pub frame_group: wgpu::BindGroup,
    /// The directions of a main light that moves. None for a small model.
    few: usize,
    /// See [`kept`].
    kept: usize,
    /// One of how many directions its exact light has: see [`Shadows`] and [`Scene::is_seen`].
    finest: usize,
    state: RefCell<State>,
    /// The maps that were drawn, whole, since it was made: see [`Scene::maps_drawn`].
    drawn_maps: std::cell::Cell<usize>,
    /// The triangles that were asked for its maps.
    #[cfg(test)]
    asked: std::cell::Cell<usize>,
    /// The draws that were asked for them.
    #[cfg(test)]
    drawn: std::cell::Cell<usize>,
    /// Whether each piece is drawn alone, as it was before they were drawn together.
    #[cfg(test)]
    alone: std::cell::Cell<bool>,
}

/// The main light at a place, and the maps of its directions.
#[derive(Clone, Debug, PartialEq)]
struct Main {
    light: Light,
    maps: Range<usize>,
    /// One of how many of these maps is drawn: 1 for all of them.
    step: usize,
}

#[derive(Default)]
struct State {
    /// One of how many of the maps of what comes from around are of the pieces as they are now: 0 for none
    /// of them. They do not move with the main light.
    known: usize,
    /// One of how many of the maps of what comes from around can be read, be they old.
    around: usize,
    /// The light the model is drawn with.
    shown: Option<Main>,
    /// Whether some of its maps were drawn before a piece was hidden, shown again, or moved.
    is_old: bool,
    making: Option<Making>,
    still: Option<Still>,
    /// The one a picture gave it, else its own.
    ground: Option<f32>,
    /// Whether it is old because its pieces went away from each other, or back: see
    /// [`Lighting::were_put_apart`].
    is_put_apart: bool,
}

/// A light whose maps are being drawn, and what comes next: a triangle of a piece, in a map.
struct Making {
    main: Main,
    maps: Vec<usize>,
    /// The place of the one that is being drawn among them.
    map: usize,
    /// The place of the piece among the casters of the scene.
    caster: usize,
    triangle: usize,
    /// The pieces that are drawn, by their places in the scene, over a copy of the maps of what does not
    /// move. None when all of them are, over nothing.
    over: Option<Arc<[u32]>>,
    /// What its maps are drawn with: a hand may take a piece out of the ball around the model meanwhile.
    seen: SeenByMaps,
    /// Something moved since it began: it is shown, and drawn again.
    is_late: bool,
}

impl Making {
    fn new(maps: Vec<usize>, main: Main, seen: SeenByMaps) -> Self {
        Self {
            main,
            maps,
            map: 0,
            caster: 0,
            triangle: 0,
            over: None,
            seen,
            is_late: false,
        }
    }

    fn is_drawn(&self) -> bool {
        self.map == self.maps.len()
    }

    /// The end of those that were started.
    fn started(&self) -> usize {
        self.map + usize::from((self.caster, self.triangle) != (0, 0))
    }
}

/// What became of the light of a model at an image: see [`Scene::follow`].
pub(crate) struct Followed {
    /// The one the model has now.
    pub light: Light,
    /// Nothing is left to do.
    pub is_exact: bool,
    /// The model is not lit as it was: a picture of before is another one.
    pub is_changed: bool,
}

/// What each map is drawn with, besides its direction: see [`Scene::seen_by_maps`].
type SeenByMaps = ([f32; 4], f32);

/// The same as `Ray` in `lights.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RayValues {
    right: [f32; 4],
    up: [f32; 4],
    to_light: [f32; 4],
}

/// The same as `Lights` in `lights.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightsValues {
    center: [f32; 4],
    ground: f32,
    reach: f32,
    lift: f32,
    steps: f32,
    turn: [f32; 4],
    main: [[f32; 4]; 3],
    main_rays: [u32; 4],
    rays: [RayValues; MOST_RAYS],
    around: [[f32; 4]; AROUND],
}

impl RayValues {
    fn of(ray: &Ray) -> Self {
        Self {
            right: ray.right.extend(ray.light).to_array(),
            up: ray.up.extend(ray.threshold).to_array(),
            to_light: ray.to_light.extend(0.0).to_array(),
        }
    }
}

impl Lighting {
    /// `changes` are those of the pieces, and `colours` those of their corners: they are read with the
    /// light. Its maps read `places`, where the pieces are.
    pub fn new(
        common: &Common,
        side: u32,
        [few, kept]: [usize; 2],
        [changes, places]: [&wgpu::Buffer; 2],
        colours: &wgpu::TextureView,
    ) -> Self {
        let layers = (RAYS + 2 * few + kept) as u32;
        let device = &common.device;
        let layouts = &common.layouts;
        let texture = |label, side, layers, format, more| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    depth_or_array_layers: layers,
                    ..extent(side, side)
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | more,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let no_more = wgpu::TextureUsages::empty();
        let copied = match kept {
            0 => no_more,
            _ => wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        };
        let maps = texture("depth maps", side, layers, MAP_FORMAT, copied);
        let [hidden, ground] = [LIGHT_FORMAT, GROUND_FORMAT].map(|format| {
            let ground = texture("ground", common.shadows.ground, 1, format, no_more);
            ground.create_view(&Default::default())
        });
        let resources = vec![wgpu::BindingResource::TextureView(&hidden)];
        let hidden_group = bind(device, "hidden", &layouts.hidden, resources);

        let buffer = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let rays = buffer("rays", RAY_STRIDE * layers as usize);
        let one_ray = wgpu::BufferBinding {
            buffer: &rays,
            offset: 0,
            size: wgpu::BufferSize::new(64),
        };
        let one_ray = wgpu::BindingResource::Buffer(one_ray);
        let colours = wgpu::BindingResource::TextureView(colours);
        let resources = vec![one_ray, colours.clone(), places.as_entire_binding()];
        let rays_group = bind(device, "ray", &layouts.toward, resources);
        let lights = buffer("lights", size_of::<LightsValues>());
        let all_maps = maps.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let resources = vec![
            lights.as_entire_binding(),
            wgpu::BindingResource::TextureView(&all_maps),
            wgpu::BindingResource::Sampler(&common.nearer),
            wgpu::BindingResource::TextureView(&common.studio),
            wgpu::BindingResource::Sampler(&common.smooth),
            changes.as_entire_binding(),
            colours,
        ];
        let lights_group = bind(device, "lights", &layouts.lights, resources);
        let frame = buffer("frame", size_of::<FrameValues>());
        // Nothing is beside it.
        let frame_group = frame_group(common, &frame, [&ground, &ground]);
        Self {
            side,
            maps: (0..layers).map(|layer| one(&maps, layer, 0)).collect(),
            texture: maps,
            rays,
            rays_group,
            lights,
            around: RefCell::new([[0.0; 4]; AROUND]),
            lights_group,
            hidden,
            hidden_group,
            ground,
            frame,
            frame_group,
            few,
            kept,
            finest: common.shadows.step,
            state: RefCell::default(),
            drawn_maps: Default::default(),
            #[cfg(test)]
            asked: Default::default(),
            #[cfg(test)]
            drawn: Default::default(),
            #[cfg(test)]
            alone: Default::default(),
        }
    }

    /// The triangles that were asked for its maps since the last time.
    #[cfg(test)]
    pub fn forget_asked(&self) -> usize {
        self.asked.take()
    }

    /// What the model hides of the light of the ground, then its shadow, as `lights` says.
    fn draw_ground(&self, common: &Common) -> Option<wgpu::SubmissionIndex> {
        let mut encoder = common.device.create_command_encoder(&Default::default());
        let mut pass = whole_pass(&mut encoder, "hidden", &self.hidden);
        pass.set_pipeline(&common.pipelines.hidden);
        pass.set_bind_group(0, &self.lights_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        let mut pass = whole_pass(&mut encoder, "ground", &self.ground);
        pass.set_pipeline(&common.pipelines.ground);
        pass.set_bind_group(0, &self.lights_group, &[]);
        pass.set_bind_group(1, &self.hidden_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        common.queue.submit([encoder.finish()])
    }

    /// Pieces were hidden, or shown again: every map has to be drawn again. Until then the ones
    /// there are stay in use.
    pub fn has_moved(&mut self) {
        let state = self.state.get_mut();
        state.known = 0;
        state.is_old = true;
        state.making = None;
        state.is_put_apart = false;
    }

    /// Pieces moved along a movement, or away from each other: the same, but a light of a few directions
    /// that is half way is finished first, as under a hand. It is then an old one: another follows it.
    pub fn was_posed(&self) {
        let state = &mut *self.state.borrow_mut();
        state.known = 0;
        state.is_old = true;
        state.making.take_if(|making| making.main.maps == EXACT);
        if let Some(making) = &mut state.making {
            making.is_late = true;
        }
        state.is_put_apart = false;
    }

    /// Pieces went away from each other, or back: the same, and the next image has a light of a few
    /// directions even when no hand holds them. A step of a key is over before the next image when an
    /// image is slow: the exact light then comes over the images after, and the next step is not
    /// behind it.
    pub fn were_put_apart(&self) {
        self.was_posed();
        self.state.borrow_mut().is_put_apart = true;
    }

    /// Starts to draw the maps of a light, or goes on when it was started already. `half` is that of
    /// [`Scene::half_map`], and `apart` how far the pieces of a broken model are from each other.
    fn make<'a>(
        &self,
        common: &Common,
        seen: SeenByMaps,
        state: &'a mut State,
        main: Main,
    ) -> &'a mut Making {
        let State {
            known,
            shown,
            is_old,
            making,
            ..
        } = state;
        if making.as_ref().is_none_or(|making| making.main != main) {
            // Some of its maps are there already when it was only a coarse one.
            let begun = (shown.as_ref())
                .filter(|shown| !*is_old && shown.step > self.finest && shown.light == main.light)
                .map(|shown| shown.step);
            if begun.is_none() {
                // Its maps are about to be another light.
                shown.take_if(|shown| shown.maps == main.maps);
            }
            // A few directions are drawn without waiting for what comes from around the model.
            let first = if *known == self.finest || main.maps != EXACT {
                main.maps.start
            } else {
                0
            };
            self.write_rays(common, seen, &main, first);
            let is_wanted = |map: &usize| {
                let there = if *map < AROUND {
                    (*known > 0).then_some(*known)
                } else {
                    begun.filter(|_| main.maps == EXACT)
                };
                let is_there = there.is_some_and(|step| is_among(*map, step));
                *map >= first && is_among(*map, main.step) && !is_there
            };
            let maps = (0..AROUND).chain(main.maps.clone()).filter(is_wanted);
            *making = Some(Making::new(maps.collect(), main, seen));
        }
        making.as_mut().expect("it was just made")
    }

    /// Writes what the maps of a light are drawn with, from the map `first` on.
    fn write_rays(&self, common: &Common, (half, apart): SeenByMaps, main: &Main, first: usize) {
        let rays = main.rays(1);
        let rays = rays.iter().filter(|(map, _)| *map >= first);
        let mut bytes = Vec::with_capacity(RAY_STRIDE * RAYS);
        for (_, ray) in rays {
            let start = bytes.len();
            bytes.extend(bytes_of(&half));
            let mut ray = RayValues::of(ray);
            ray.to_light[3] = apart;
            bytes.extend(bytes_of(&ray));
            bytes.resize(start + RAY_STRIDE, 0);
        }
        let place = (first * RAY_STRIDE) as u64;
        common.queue.write_buffer(&self.rays, place, &bytes);
    }
}

/// Whether something may still be asked of the card, of so many triangles and so many draws.
fn has_room(left: [usize; 2]) -> bool {
    left.iter().all(|left| *left > 0)
}

/// Whether a map is one of those of a light that has one direction of `step`.
fn is_among(map: usize, step: usize) -> bool {
    studio::nth(map / step, step) == map
}

impl Main {
    fn exact(light: Light) -> Self {
        Self {
            light,
            maps: EXACT,
            step: 1,
        }
    }

    fn coarse(light: Light, step: usize) -> Self {
        Self {
            step,
            ..Self::exact(light)
        }
    }

    /// Whether a model with this light, and with one of `around` of the maps of what comes from around,
    /// reads this map.
    fn reads(&self, map: usize, around: usize) -> bool {
        if map < AROUND {
            is_among(map, around)
        } else {
            self.maps.contains(&map) && is_among(map, self.step)
        }
    }

    /// Each direction of the studio, with the place of its map. Of what comes from around, one of
    /// `step` brings the light of the others.
    fn rays(&self, step: usize) -> Vec<(usize, Ray)> {
        let Light { yaw, pitch } = self.light;
        let mut around = studio::rays(yaw, pitch);
        around.truncate(AROUND);
        let mut main: Vec<Ray> = studio::main_rays(yaw, pitch, self.maps.len()).collect();
        if step > 1 {
            let (above, below) = around.split_at_mut(AROUND / 2);
            studio::gather(above, step);
            studio::gather(below, step);
        }
        for ray in &mut main {
            ray.light *= self.step as f32;
        }
        (0..AROUND)
            .zip(around)
            .chain(self.maps.clone().zip(main))
            .collect()
    }
}

/// What a scene is drawn with: the camera, the light of its own ground, then of the other's.
pub(crate) fn frame_group(
    common: &Common,
    frame: &wgpu::Buffer,
    [own, other]: [&wgpu::TextureView; 2],
) -> wgpu::BindGroup {
    let resources = vec![
        frame.as_entire_binding(),
        wgpu::BindingResource::TextureView(own),
        wgpu::BindingResource::TextureView(other),
    ];
    bind(&common.device, "frame", &common.layouts.frame, resources)
}

impl Scene {
    /// Finds what each direction of the light reaches, unless it is already known. `go_on` is
    /// asked after each thing given to the card: once it says no, the light is not known.
    pub(crate) fn light(
        &self,
        common: &Common,
        light: Light,
        go_on: &mut dyn FnMut(Option<wgpu::SubmissionIndex>) -> bool,
    ) -> bool {
        self.light_with(common, self.exact(light), go_on)
    }

    /// The same from fewer directions, for a model that a hand is changing or that is large.
    /// [`Self::follow`] finds the others, once it is [let go](Self::hold).
    pub(crate) fn light_coarsely(
        &self,
        common: &Common,
        light: Light,
        go_on: &mut dyn FnMut(Option<wgpu::SubmissionIndex>) -> bool,
    ) -> bool {
        let step = if self.is_held && self.is_large() {
            COARSEST
        } else {
            COARSE
        };
        let step = step.max(self.lighting.finest);
        self.light_with(common, Main::coarse(light, step), go_on)
    }

    /// It is in a window, which sees its light come from a few directions to all of them: the tests of
    /// the window look at that, whatever their light.
    pub(crate) fn is_seen(&mut self) {
        self.lighting.finest = 1;
    }

    /// Its light from all the directions it has.
    fn exact(&self, light: Light) -> Main {
        Main::coarse(light, self.lighting.finest)
    }

    /// How many maps of its light were drawn since it was made: what a picture drew of it.
    pub fn maps_drawn(&self) -> usize {
        self.lighting.drawn_maps.get()
    }

    /// Whether the exact light of the model is too much for an image.
    pub(crate) fn is_large(&self) -> bool {
        self.lighting.few > 0
    }

    /// Whether the model is drawn with all the directions of its light.
    pub fn has_exact_light(&self) -> bool {
        let state = self.lighting.state.borrow();
        let finest = self.lighting.finest;
        let is_exact = |shown: &Main| shown.maps == EXACT && shown.step == finest;
        !state.is_old && state.shown.as_ref().is_some_and(is_exact)
    }

    fn light_with(
        &self,
        common: &Common,
        main: Main,
        go_on: &mut dyn FnMut(Option<wgpu::SubmissionIndex>) -> bool,
    ) -> bool {
        let state = &mut *self.lighting.state.borrow_mut();
        if state.shown.as_ref() == Some(&main) && !state.is_old {
            state.making = None;
            return true;
        }
        let making = self.lighting.make(common, self.seen_by_maps(), state, main);
        let runs = self.casting(|_| true);
        while !making.is_drawn() {
            let most = [TRIANGLES_AT_ONCE, usize::MAX];
            let (step, _) = self.draw_maps(common, making, &runs, most);
            if !go_on(step) {
                return false;
            }
        }
        go_on(self.show_light(common, state))
    }

    /// Goes towards this light by what an image may ask of the card.
    ///
    /// A small model has it at once. A large one has it from a few directions while it moves, then
    /// from all of them, drawn over the next images and shown once they are all there: some of a
    /// light with some of another would make two shadows.
    ///
    /// The same goes for a piece that is hidden: its main shadow leaves first, then what it hid of
    /// the light around, a direction after the other.
    ///
    /// Of a large model that a movement moves, what stays is only drawn once: see `still.rs`.
    ///
    /// Under a hand that changes the model, the light it came with is enough. The directions that it
    /// lacks are drawn over the images that follow.
    pub(crate) fn follow(&self, common: &Common, light: Light) -> Followed {
        let few = self.lighting.few;
        let (shown, is_old, around, is_put_apart) = {
            let state = self.lighting.state.borrow();
            let is_put_apart = state.is_old && state.is_put_apart;
            (
                state.shown.clone(),
                state.is_old,
                state.around,
                is_put_apart,
            )
        };
        let exact = self.exact(light);
        let finest = self.lighting.finest;
        let is_there = !is_old && shown.as_ref().is_some_and(|shown| shown.light == light);
        let has = |light, is_changed| Followed {
            light,
            is_exact: true,
            is_changed,
        };
        if self.is_held && is_there {
            return has(light, false);
        }
        let is_begun = is_there && shown.as_ref().is_some_and(|shown| shown.step > finest);
        let is_late = |shown: &Main| is_begun || few > 0 && (is_old || *shown != exact);
        let Some(shown) = shown.clone().filter(is_late) else {
            // A scene that moves along a movement under a hand came with its exact light, and so did
            // one whose pieces go away from each other, held or not.
            let is_coarse = (self.is_held
                && (around > finest || self.is_posed() || self.apart.is_some()))
                || is_put_apart;
            let main = if is_coarse {
                Main::coarse(light, COARSE.max(finest))
            } else {
                exact
            };
            let is_changed = is_old || shown.as_ref() != Some(&main);
            self.light_with(common, main, &mut |_| true);
            return has(light, is_changed);
        };
        let state = &mut *self.lighting.state.borrow_mut();
        // A few that are half way are finished, even if the light has moved since: else the one of
        // a huge model would not move before the hand stops.
        let is_half_way = (state.making.as_ref()).is_some_and(|making| making.main.maps != EXACT);
        let mut left = [common.triangles_an_image, DRAWS_AN_IMAGE];
        let (mut over, now) = (None, self.seen_by_maps());
        let mut seen = now;
        let next = match &state.making {
            _ if shown.light == light && !is_old => exact.clone(),
            Some(making) if is_half_way => making.main.clone(),
            _ => {
                // Not where the ones that are seen are.
                let start = RAYS + if shown.maps.start == RAYS { few } else { 0 };
                let maps = start..start + few;
                let mut light = light;
                if let Some(moving) = self.moving() {
                    let still = &mut state.still;
                    let there = self.keep_still(common, still, &moving, light, &mut left);
                    let Some((there, by)) = there else {
                        // The shadows stay where they were until then, as those of all of it would.
                        return Followed {
                            light: shown.light,
                            is_exact: false,
                            is_changed: false,
                        };
                    };
                    (light, seen) = (there, by);
                    over = Some(moving);
                }
                Main {
                    light,
                    maps,
                    step: 1,
                }
            }
        };
        let making = self.lighting.make(common, seen, state, next);
        if over.is_some() {
            making.over = over;
            making.is_late = seen != now;
        }
        let runs = match &making.over {
            Some(moving) => self.casting(|piece| moving.binary_search(&piece).is_ok()),
            None => self.casting(|_| true),
        };
        let first = making.map;
        while has_room(left) && !making.is_drawn() {
            self.draw_some(common, making, &runs, &mut left);
            if is_begun {
                // A hand was just let go: the window does not stop for it.
                break;
            }
        }
        if !making.is_drawn() {
            // What comes from around is seen as it comes, when it was of other places.
            let mut drawn = making.maps[first..making.started()].iter();
            return Followed {
                light: shown.light,
                is_exact: false,
                is_changed: drawn.any(|map| shown.reads(*map, around)),
            };
        }
        let main = making.main.clone();
        self.show_light(common, state);
        Followed {
            light: main.light,
            is_exact: main == exact,
            is_changed: true,
        }
    }

    /// The middle of the maps and half of their side, then how far the pieces of a broken model are from
    /// each other.
    fn seen_by_maps(&self) -> SeenByMaps {
        (self.half_map(), self.breaking().apart)
    }

    /// The middle of a depth map, and half of its side in metres.
    fn half_map(&self) -> [f32; 4] {
        self.center.extend(self.radius * MAP_AIR).to_array()
    }

    /// Draws the model with the light whose maps have just been drawn.
    fn show_light(&self, common: &Common, state: &mut State) -> Option<wgpu::SubmissionIndex> {
        let lighting = &self.lighting;
        let Making {
            main,
            seen: (half_map, _),
            is_late,
            ..
        } = state.making.take()?;
        let Light { yaw, pitch } = main.light;
        let mut lights = LightsValues::zeroed();
        lights.center = half_map;
        lights.ground = state.ground.unwrap_or(self.ground);
        lights.reach = self.radius * GROUND_REACH;
        // A pixel and a half of a map: less, and a surface would be in its own shadow.
        lights.lift = 1.5 * 2.0 * lights.center[3] / lighting.side as f32;
        // Fewer directions make wider steps. Smoothed as much as they are wide, the shadow would be
        // softer than the exact one.
        let directions = main.maps.len() / main.step;
        lights.steps = STEPS * (MAIN as f32 / directions as f32).sqrt().sqrt();
        let (sin, cos) = yaw.to_radians().sin_cos();
        lights.turn = [cos, sin, 0.0, 0.0];
        lights.main = axes(yaw, pitch).map(|axis: Vec3| axis.extend(0.0).to_array());
        // The few directions of a light that moves are drawn alone.
        if main.maps == EXACT {
            state.around = main.step;
            state.known = main.step;
        }
        let (first, end) = (main.maps.start as u32, main.maps.end as u32);
        lights.main_rays = [first, end, main.step as u32, state.around as u32];
        for (map, ray) in main.rays(state.around) {
            lights.rays[map] = RayValues::of(&ray);
        }
        lights.around = *lighting.around.borrow();
        common
            .queue
            .write_buffer(&lighting.lights, 0, bytes_of(&lights));
        let step = lighting.draw_ground(common);
        state.is_old = is_late;
        state.shown = Some(main);
        step
    }

    /// Stands on this ground from now on, or on its lowest point with None. The light of the ground is
    /// drawn again for it; the maps of the model stay as they are.
    pub(crate) fn stand_on(&self, common: &Common, ground: Option<f32>) {
        let ground = ground.filter(|ground| *ground != self.ground);
        let state = &mut *self.lighting.state.borrow_mut();
        if state.ground == ground {
            return;
        }
        state.ground = ground;
        // A light that has yet to be shown takes it when it is. The one that is seen does not wait for the
        // maps that are being drawn: those of a large model take many images.
        if state.shown.is_none() {
            return;
        }
        let height = ground.unwrap_or(self.ground);
        let place = offset_of!(LightsValues, ground) as u64;
        let lights = &self.lighting.lights;
        common.queue.write_buffer(lights, place, bytes_of(&height));
        self.lighting.draw_ground(common);
    }

    /// The draws a map of its light asks for.
    pub(crate) fn shadow_draws(&self) -> usize {
        self.casting(|_| true).len()
    }

    /// The pieces whose shadows are drawn together, as places among the casters: shown, of one mesh,
    /// and of one material unless it is solid, whose maps read none. Only those that `is_cast` says of
    /// their number.
    fn casting(&self, is_cast: impl Fn(u32) -> bool) -> Vec<Range<usize>> {
        let is_solid = |piece: &Piece| self.materials[piece.material].kind == LookKind::Opaque;
        let is_together = |one: &Piece, next: &Piece| {
            one.shape == next.shape
                && match (is_solid(one), is_solid(next)) {
                    (true, true) => true,
                    (false, false) => std::ptr::eq(self.values(one), self.values(next)),
                    _ => false,
                }
        };
        let mut runs: Vec<Range<usize>> = Vec::new();
        let mut last: Option<&Piece> = None;
        for (at, index) in self.casters.iter().enumerate() {
            let piece = &self.pieces[*index as usize];
            if !self.is_shown(piece) || self.triangles(piece) == 0 || !is_cast(*index) {
                last = None;
                continue;
            }
            let is_with = last.is_some_and(|last| is_together(last, piece));
            #[cfg(test)]
            let is_with = is_with && !self.lighting.alone.get();
            match runs.last_mut() {
                Some(run) if is_with => run.end = at + 1,
                _ => runs.push(at..at + 1),
            }
            last = Some(piece);
        }
        runs
    }

    /// Draws the next maps once, and takes what that asked of the card from what is left of an image.
    fn draw_some(
        &self,
        common: &Common,
        making: &mut Making,
        runs: &[Range<usize>],
        left: &mut [usize; 2],
    ) {
        let most = [left[0].min(TRIANGLES_AT_ONCE), left[1]];
        let (_, drawn) = self.draw_maps(common, making, runs, most);
        for (left, drawn) in left.iter_mut().zip(drawn) {
            *left -= drawn;
        }
    }

    /// Draws the next maps, up to so many triangles and so many draws: a map of a huge model takes
    /// several goes. `runs` are those of [`Self::casting`], the same until all are drawn. Gives how many
    /// there were of each.
    fn draw_maps(
        &self,
        common: &Common,
        making: &mut Making,
        runs: &[Range<usize>],
        most: [usize; 2],
    ) -> (Option<wgpu::SubmissionIndex>, [usize; 2]) {
        let lighting = &self.lighting;
        let pipelines = self.pipelines(common);
        let [mut left, mut draws] = most;
        let mut encoder = common.device.create_command_encoder(&Default::default());
        if making.over.is_some() && making.started() == 0 {
            lighting.copy_still(&mut encoder, &making.main.maps);
        }
        let mut has_other_balls = false;
        for _ in 0..MAPS_AT_ONCE {
            if left == 0 || draws == 0 || making.is_drawn() {
                break;
            }
            let map = making.maps[making.map];
            let is_new = (making.caster, making.triangle) == (0, 0);
            if is_new && map < AROUND {
                let (ball, _) = making.seen;
                let was = std::mem::replace(&mut lighting.around.borrow_mut()[map], ball);
                has_other_balls |= was != ball;
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("depth map"),
                depth_stencil_attachment: Some(depth(
                    &lighting.maps[map],
                    if is_new && making.over.is_none() {
                        wgpu::LoadOp::Clear(1.0)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    wgpu::StoreOp::Store,
                )),
                ..Default::default()
            });
            let place = (map * RAY_STRIDE) as u32;
            pass.set_bind_group(0, &lighting.rays_group, &[place]);
            pass.set_vertex_buffer(1, self.casters_buffer.slice(..));
            let mut run = runs.partition_point(|run| run.end <= making.caster);
            while let Some(own) = runs.get(run).filter(|_| left > 0 && draws > 0) {
                let first = own.start.max(making.caster);
                let piece = &self.pieces[self.casters[first] as usize];
                let count = self.triangles(piece);
                let (casters, triangles) = if making.triangle > 0 || left < count {
                    // A piece alone, or some of its triangles.
                    let end = count.min(making.triangle + left);
                    (first..first + 1, making.triangle..end)
                } else {
                    (first..own.end.min(first + left / count), 0..count)
                };
                let solid = self.materials[piece.material].kind == LookKind::Opaque;
                pass.set_pipeline(if solid {
                    &pipelines.map
                } else {
                    &pipelines.map_with_holes
                });
                put_casters(&mut pass, self, piece, triangles.clone(), casters.clone());
                left -= triangles.len() * casters.len();
                draws -= 1;
                if triangles.end == count {
                    making.caster = casters.end;
                    making.triangle = 0;
                } else {
                    making.caster = first;
                    making.triangle = triangles.end;
                }
                if making.caster == own.end {
                    run += 1;
                }
            }
            drop(pass);
            if run == runs.len() {
                making.map += 1;
                making.caster = 0;
                lighting.drawn_maps.set(lighting.drawn_maps.get() + 1);
            }
        }
        if has_other_balls {
            // The light that is seen may read these maps before the one they are drawn for is shown.
            let place = offset_of!(LightsValues, around) as u64;
            let around = lighting.around.borrow();
            common
                .queue
                .write_buffer(&lighting.lights, place, bytes_of(&*around));
        }
        let drawn = [most[0] - left, most[1] - draws];
        #[cfg(test)]
        {
            lighting.asked.set(lighting.asked.get() + drawn[0]);
            lighting.drawn.set(lighting.drawn.get() + drawn[1]);
        }
        (common.queue.submit([encoder.finish()]), drawn)
    }
}

/// Draws some triangles of the mesh of a piece, for these places among the casters of the scene, with
/// the pipeline that is set: those of one mesh are drawn together.
fn put_casters(
    pass: &mut wgpu::RenderPass,
    scene: &Scene,
    piece: &Piece,
    triangles: Range<usize>,
    casters: Range<usize>,
) {
    let Some(shape) = &scene.shapes[piece.shape] else {
        return;
    };
    pass.set_bind_group(1, scene.values(piece), &[]);
    pass.set_vertex_buffer(0, shape.vertices());
    if let Some(third) = scene.third(piece) {
        pass.set_vertex_buffer(2, third);
    }
    pass.set_index_buffer(shape.triangles(), wgpu::IndexFormat::Uint32);
    let corners = triangles.start as u32 * 3..triangles.end as u32 * 3;
    // The same as in `renderer::put_some`.
    let first_vertex = -(shape.first_vertex as i32);
    pass.draw_indexed(
        corners,
        first_vertex,
        casters.start as u32..casters.end as u32,
    );
}

#[cfg(test)]
mod tests;
