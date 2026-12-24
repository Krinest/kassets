//! What the light of a model is made of: what each direction light comes from sees of it, and its
//! shadow on the ground.
//!
//! Each model has its own, so that the next one is lit while the last is still drawn, and one that
//! comes back is lit already.

use std::cell::RefCell;
use std::ops::Range;

use bytemuck::{Pod, Zeroable, bytes_of};
use kassets_core::glam::Vec3;

use crate::Light;
use crate::camera::axes;
use crate::offscreen::extent;
use crate::pipelines::{GROUND_FORMAT, LIGHT_FORMAT, MAP_FORMAT};
use crate::prepared::LookKind;
use crate::renderer::{Common, FrameValues, depth, one, put_some, whole_pass};
use crate::scene::{Scene, bind};
use crate::studio::{self, AROUND, MAIN, RAYS, Ray};

/// The pixels along a side of a depth map.
pub(crate) const MAP_SIDE: u32 = 512;
/// A map is a little wider than the model, so that nothing touches its edges.
const MAP_AIR: f32 = 1.02;
/// The pixels along a side of the picture of the ground, and how far it goes, in times the radius
/// of the model.
const GROUND_SIDE: u32 = 768;
pub(crate) const GROUND_REACH: f32 = 6.0;
/// Maps drawn in one go, and triangles. The card is shared: it must not be held for a whole large
/// model.
const MAPS_AT_ONCE: usize = 16;
const TRIANGLES_AT_ONCE: usize = 4_000_000;
/// The triangles an image asks for, at most, while the light of a large model moves: seven
/// milliseconds of a desktop card, by proportion of what a first picture takes there.
pub(crate) const TRIANGLES_AN_IMAGE: usize = 8_000_000;
/// The maps of the main light. The ones after them are for a light that moves.
const EXACT: Range<usize> = AROUND..RAYS;
/// The directions of a main light that moves, when all of them are too many for an image: fewer
/// show as separate shadows.
const FEWEST: usize = 8;
const FEW: usize = 16;
/// Of two lights, one that is seen and one that is being drawn. The same as in `lights.wgsl`.
const MOST_RAYS: usize = RAYS + 2 * FEW;
/// How wide the steps between the directions are smoothed on the ground, in times half a map.
const STEPS: f32 = 0.09;
/// Where each ray starts in the buffer of the depth maps: what every device takes.
const RAY_STRIDE: usize = 256;

/// How many directions the main light of a model of so many triangles has while it moves, when an
/// image may ask for `most`. None when it can have them all.
pub(crate) fn few(triangles: usize, most: usize) -> usize {
    if triangles.saturating_mul(MAIN) <= most {
        0
    } else {
        (most / triangles).clamp(FEWEST, FEW)
    }
}

/// The bytes it takes on the card with maps of this side, of 16 bits a pixel, then the ground, of 64
/// and of 16.
pub(crate) const fn memory(side: u32, few: usize) -> u64 {
    side as u64 * side as u64 * (RAYS + 2 * few) as u64 * 2
        + GROUND_SIDE as u64 * GROUND_SIDE as u64 * 10
}

pub(crate) struct Lighting {
    /// The pixels along a side of a depth map.
    side: u32,
    /// One view for each depth map.
    maps: Vec<wgpu::TextureView>,
    rays: wgpu::Buffer,
    rays_group: wgpu::BindGroup,
    lights: wgpu::Buffer,
    pub lights_group: wgpu::BindGroup,
    hidden: wgpu::TextureView,
    hidden_group: wgpu::BindGroup,
    pub ground: wgpu::TextureView,
    /// The frame that is drawn sees the ground.
    pub frame: wgpu::Buffer,
    pub frame_group: wgpu::BindGroup,
    /// The directions of a main light that moves. None for a small model.
    few: usize,
    state: RefCell<State>,
    /// The triangles that were asked for its maps.
    #[cfg(test)]
    asked: std::cell::Cell<usize>,
}

/// The main light at a place, and the maps of its directions.
#[derive(Clone, Debug, PartialEq)]
struct Main {
    light: Light,
    maps: Range<usize>,
}

#[derive(Default)]
struct State {
    /// What comes from around the model is known: it does not move with the main light.
    has_around: bool,
    /// The light the model is drawn with.
    shown: Option<Main>,
    /// Whether its maps were drawn before a piece was hidden, or shown again.
    is_old: bool,
    making: Option<Making>,
}

/// A light whose maps are being drawn, and what comes next: a triangle of a piece, in a map.
struct Making {
    main: Main,
    map: usize,
    piece: usize,
    triangle: usize,
}

impl Making {
    fn is_drawn(&self) -> bool {
        self.map == self.main.maps.end
    }
}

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
    /// `changes` are those of the pieces, which are read with the light.
    pub fn new(common: &Common, side: u32, few: usize, changes: &wgpu::Buffer) -> Self {
        let layers = (RAYS + 2 * few) as u32;
        let device = &common.device;
        let layouts = &common.layouts;
        let texture = |label, side, layers, format| {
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
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let maps = texture("depth maps", side, layers, MAP_FORMAT);
        let [hidden, ground] = [LIGHT_FORMAT, GROUND_FORMAT].map(|format| {
            let ground = texture("ground", GROUND_SIDE, 1, format);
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
        let rays_group = bind(device, "ray", &layouts.toward, vec![one_ray]);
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
        ];
        let lights_group = bind(device, "lights", &layouts.lights, resources);
        let frame = buffer("frame", size_of::<FrameValues>());
        // Nothing is beside it.
        let frame_group = frame_group(common, &frame, [&ground, &ground]);
        Self {
            side,
            maps: (0..layers).map(|layer| one(&maps, layer, 0)).collect(),
            rays,
            rays_group,
            lights,
            lights_group,
            hidden,
            hidden_group,
            ground,
            frame,
            frame_group,
            few,
            state: RefCell::default(),
            #[cfg(test)]
            asked: Default::default(),
        }
    }

    /// The triangles that were asked for its maps since the last time.
    #[cfg(test)]
    pub fn forget_asked(&self) -> usize {
        self.asked.take()
    }

    /// Pieces were hidden, or shown again: every map has to be drawn again. Until then the ones
    /// there are stay in use.
    pub fn has_moved(&mut self) {
        let state = self.state.get_mut();
        state.has_around = false;
        state.is_old = true;
        state.making = None;
    }

    /// Starts to draw the maps of a light, or goes on when it was started already.
    fn make<'a>(
        &self,
        common: &Common,
        half: [f32; 4],
        state: &'a mut State,
        main: Main,
    ) -> &'a mut Making {
        let State {
            has_around,
            shown,
            making,
            ..
        } = state;
        if making.as_ref().is_none_or(|making| making.main != main) {
            // Its maps are about to be another light.
            shown.take_if(|shown| shown.maps == main.maps);
            // A few directions are drawn without waiting for what comes from around the model.
            let first = if *has_around || main.maps != EXACT {
                main.maps.start
            } else {
                0
            };
            let rays = main.rays();
            let rays = rays.iter().filter(|(map, _)| *map >= first);
            let mut bytes = Vec::with_capacity(RAY_STRIDE * RAYS);
            for (_, ray) in rays {
                let start = bytes.len();
                bytes.extend(bytes_of(&half));
                bytes.extend(bytes_of(&RayValues::of(ray)));
                bytes.resize(start + RAY_STRIDE, 0);
            }
            let place = (first * RAY_STRIDE) as u64;
            common.queue.write_buffer(&self.rays, place, &bytes);
            *making = Some(Making {
                main,
                map: first,
                piece: 0,
                triangle: 0,
            });
        }
        making.as_mut().expect("it was just made")
    }
}

impl Main {
    /// Each direction of the studio, with the place of its map.
    fn rays(&self) -> Vec<(usize, Ray)> {
        let Light { yaw, pitch } = self.light;
        let around = studio::rays(yaw, pitch).into_iter().take(AROUND);
        let main = studio::main_rays(yaw, pitch, self.maps.len());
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
        let state = &mut *self.lighting.state.borrow_mut();
        let exact = Main { light, maps: EXACT };
        if state.shown.as_ref() == Some(&exact) && !state.is_old {
            state.making = None;
            return true;
        }
        let making = self.lighting.make(common, self.half_map(), state, exact);
        while !making.is_drawn() {
            let (step, _) = self.draw_maps(common, making, TRIANGLES_AT_ONCE);
            if !go_on(step) {
                return false;
            }
        }
        go_on(self.show_light(common, state))
    }

    /// Goes towards this light by what an image may ask of the card. Gives the light the model has
    /// now, and whether nothing is left to do.
    ///
    /// A small model has it at once. A large one has it from a few directions while it moves, then
    /// from all of them, drawn over the next images and shown once they are all there: some of a
    /// light with some of another would make two shadows.
    ///
    /// The same goes for a piece that is hidden: its main shadow leaves first, then what it hid of
    /// the light around, a direction after the other.
    pub(crate) fn follow(&self, common: &Common, light: Light) -> (Light, bool) {
        let few = self.lighting.few;
        let (shown, is_old) = {
            let state = self.lighting.state.borrow();
            (state.shown.clone(), state.is_old)
        };
        let exact = Main { light, maps: EXACT };
        let Some(shown) = shown.filter(|shown| few > 0 && (is_old || *shown != exact)) else {
            self.light(common, light, &mut |_| true);
            return (light, true);
        };
        let state = &mut *self.lighting.state.borrow_mut();
        // A few that are half way are finished, even if the light has moved since: else the one of
        // a huge model would not move before the hand stops.
        let is_half_way = (state.making.as_ref()).is_some_and(|making| making.main.maps != EXACT);
        let next = match &state.making {
            _ if shown.light == light && !is_old => exact.clone(),
            Some(making) if is_half_way => making.main.clone(),
            _ => {
                // Not where the ones that are seen are.
                let start = RAYS + if shown.maps.start == RAYS { few } else { 0 };
                let maps = start..start + few;
                Main { light, maps }
            }
        };
        let making = self.lighting.make(common, self.half_map(), state, next);
        let mut left = common.triangles_an_image;
        while left > 0 && !making.is_drawn() {
            let (_, drawn) = self.draw_maps(common, making, left.min(TRIANGLES_AT_ONCE));
            left -= drawn;
        }
        if !making.is_drawn() {
            return (shown.light, false);
        }
        let main = making.main.clone();
        self.show_light(common, state);
        (main.light, main == exact)
    }

    /// The middle of a depth map, and half of its side in metres.
    fn half_map(&self) -> [f32; 4] {
        self.center.extend(self.radius * MAP_AIR).to_array()
    }

    /// Draws the model with the light whose maps have just been drawn.
    fn show_light(&self, common: &Common, state: &mut State) -> Option<wgpu::SubmissionIndex> {
        let lighting = &self.lighting;
        let Making { main, .. } = state.making.take()?;
        let Light { yaw, pitch } = main.light;
        let mut lights = LightsValues::zeroed();
        lights.center = self.half_map();
        lights.ground = self.ground;
        lights.reach = self.radius * GROUND_REACH;
        // A pixel and a half of a map: less, and a surface would be in its own shadow.
        lights.lift = 1.5 * 2.0 * lights.center[3] / lighting.side as f32;
        // Fewer directions make wider steps. Smoothed as much as they are wide, the shadow would be
        // softer than the exact one.
        lights.steps = STEPS * (MAIN as f32 / main.maps.len() as f32).sqrt().sqrt();
        let (sin, cos) = yaw.to_radians().sin_cos();
        lights.turn = [cos, sin, 0.0, 0.0];
        lights.main = axes(yaw, pitch).map(|axis: Vec3| axis.extend(0.0).to_array());
        lights.main_rays = [main.maps.start as u32, main.maps.end as u32, 0, 0];
        for (map, ray) in main.rays() {
            lights.rays[map] = RayValues::of(&ray);
        }
        let queue = &common.queue;
        queue.write_buffer(&lighting.lights, 0, bytes_of(&lights));

        let mut encoder = common.device.create_command_encoder(&Default::default());
        let mut pass = whole_pass(&mut encoder, "hidden", &lighting.hidden);
        pass.set_pipeline(&common.pipelines.hidden);
        pass.set_bind_group(0, &lighting.lights_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        let mut pass = whole_pass(&mut encoder, "ground", &lighting.ground);
        pass.set_pipeline(&common.pipelines.ground);
        pass.set_bind_group(0, &lighting.lights_group, &[]);
        pass.set_bind_group(1, &lighting.hidden_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        let step = queue.submit([encoder.finish()]);
        // The few directions of a light that moves are drawn alone.
        state.has_around |= main.maps == EXACT;
        state.is_old = false;
        state.shown = Some(main);
        step
    }

    /// Draws the next maps, up to so many triangles: a map of a huge model takes several goes. Gives
    /// how many there were.
    fn draw_maps(
        &self,
        common: &Common,
        making: &mut Making,
        most: usize,
    ) -> (Option<wgpu::SubmissionIndex>, usize) {
        let lighting = &self.lighting;
        let mut left = most;
        let mut encoder = common.device.create_command_encoder(&Default::default());
        for _ in 0..MAPS_AT_ONCE {
            if left == 0 || making.is_drawn() {
                break;
            }
            let is_new = (making.piece, making.triangle) == (0, 0);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("depth map"),
                depth_stencil_attachment: Some(depth(
                    &lighting.maps[making.map],
                    if is_new {
                        wgpu::LoadOp::Clear(1.0)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    wgpu::StoreOp::Store,
                )),
                ..Default::default()
            });
            let place = (making.map * RAY_STRIDE) as u32;
            pass.set_bind_group(0, &lighting.rays_group, &[place]);
            while let Some(piece) = self.pieces.get(making.piece).filter(|_| left > 0) {
                let solid = self.materials[piece.material].kind == LookKind::Opaque;
                pass.set_pipeline(if solid {
                    &common.pipelines.map
                } else {
                    &common.pipelines.map_with_holes
                });
                let first = making.triangle;
                let count = if piece.is_hidden {
                    0
                } else {
                    self.triangles(piece)
                };
                let end = count.min(first + left);
                put_some(&mut pass, self, piece, first..end);
                left -= end - first;
                making.triangle = end;
                if end == count {
                    making.piece += 1;
                    making.triangle = 0;
                }
            }
            drop(pass);
            if making.piece == self.pieces.len() {
                making.map += 1;
                making.piece = 0;
            }
        }
        let drawn = most - left;
        #[cfg(test)]
        lighting.asked.set(lighting.asked.get() + drawn);
        (common.queue.submit([encoder.finish()]), drawn)
    }
}

#[cfg(test)]
mod tests;
