//! What the light of a model is made of: what each direction light comes from sees of it, and its
//! shadow on the ground.
//!
//! Each model has its own, so that the next one is lit while the last is still drawn, and one that
//! comes back is lit already.

use std::cell::Cell;
use std::ops::Range;

use bytemuck::{Pod, Zeroable, bytes_of};
use kassets_core::glam::Vec3;

use crate::Light;
use crate::camera::axes;
use crate::offscreen::extent;
use crate::pipelines::{GROUND_FORMAT, LIGHT_FORMAT, MAP_FORMAT};
use crate::prepared::LookKind;
use crate::renderer::{Common, FrameValues, depth, one, put, whole_pass};
use crate::scene::{Scene, bind};
use crate::studio::{self, AROUND, RAYS};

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
/// Where each ray starts in the buffer of the depth maps: what every device takes.
const RAY_STRIDE: usize = 256;

/// The bytes it takes on the card with maps of this side, of 16 bits a pixel, then the ground, of 64
/// and of 16.
pub(crate) const fn memory(side: u32) -> u64 {
    side as u64 * side as u64 * RAYS as u64 * 2 + GROUND_SIDE as u64 * GROUND_SIDE as u64 * 10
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
    /// The light that the maps and the ground are those of.
    lit: Cell<Option<Light>>,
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
    unused: f32,
    turn: [f32; 4],
    main: [[f32; 4]; 3],
    rays: [RayValues; RAYS],
}

impl Lighting {
    pub fn new(common: &Common, side: u32) -> Self {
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
        let maps = texture("depth maps", side, RAYS as u32, MAP_FORMAT);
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
        let rays = buffer("rays", RAY_STRIDE * RAYS);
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
        ];
        let lights_group = bind(device, "lights", &layouts.lights, resources);
        let frame = buffer("frame", size_of::<FrameValues>());
        // Nothing is beside it.
        let frame_group = frame_group(common, &frame, [&ground, &ground]);
        Self {
            side,
            maps: (0..RAYS as u32).map(|layer| one(&maps, layer, 0)).collect(),
            rays,
            rays_group,
            lights,
            lights_group,
            hidden,
            hidden_group,
            ground,
            frame,
            frame_group,
            lit: Cell::new(None),
        }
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
        let lighting = &self.lighting;
        let before = lighting.lit.get();
        if before == Some(light) {
            return true;
        }
        // What comes from around the model does not move with the main light.
        let first = if before.is_some() { AROUND } else { 0 };
        let half = self.radius * MAP_AIR;
        let mut lights = LightsValues::zeroed();
        lights.center = self.center.extend(half).to_array();
        lights.ground = self.ground;
        lights.reach = self.radius * GROUND_REACH;
        // A pixel and a half of a map: less, and a surface would be in its own shadow.
        lights.lift = 1.5 * 2.0 * half / lighting.side as f32;
        let (sin, cos) = light.yaw.to_radians().sin_cos();
        lights.turn = [cos, sin, 0.0, 0.0];
        lights.main = axes(light.yaw, light.pitch).map(|axis: Vec3| axis.extend(0.0).to_array());

        let mut maps = vec![0; RAY_STRIDE * RAYS];
        for (index, ray) in studio::rays(light.yaw, light.pitch).iter().enumerate() {
            let values = RayValues {
                right: ray.right.extend(ray.light).to_array(),
                up: ray.up.extend(ray.threshold).to_array(),
                to_light: ray.to_light.extend(0.0).to_array(),
            };
            lights.rays[index] = values;
            let bytes = &mut maps[index * RAY_STRIDE..];
            bytes[..16].copy_from_slice(bytes_of(&lights.center));
            bytes[16..64].copy_from_slice(bytes_of(&values));
        }
        lighting.lit.set(None);
        let queue = &common.queue;
        queue.write_buffer(&lighting.lights, 0, bytes_of(&lights));
        queue.write_buffer(&lighting.rays, 0, &maps);
        if !self.draw_maps(common, first..RAYS, go_on) {
            return false;
        }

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
        lighting.lit.set(Some(light));
        go_on(step)
    }

    fn draw_maps(
        &self,
        common: &Common,
        maps: Range<usize>,
        go_on: &mut dyn FnMut(Option<wgpu::SubmissionIndex>) -> bool,
    ) -> bool {
        let lighting = &self.lighting;
        let shapes = self.pieces.iter().map(|piece| &self.shapes[piece.shape]);
        let triangles: usize = shapes.flatten().map(|shape| shape.count as usize / 3).sum();
        let at_once = (TRIANGLES_AT_ONCE / triangles.max(1)).clamp(1, MAPS_AT_ONCE);
        let maps: Vec<usize> = maps.collect();
        maps.chunks(at_once).all(|some| {
            let mut encoder = common.device.create_command_encoder(&Default::default());
            for &map in some {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("depth map"),
                    depth_stencil_attachment: Some(depth(
                        &lighting.maps[map],
                        wgpu::LoadOp::Clear(1.0),
                        wgpu::StoreOp::Store,
                    )),
                    ..Default::default()
                });
                pass.set_bind_group(0, &lighting.rays_group, &[(map * RAY_STRIDE) as u32]);
                for piece in &self.pieces {
                    let solid = self.materials[piece.material].kind == LookKind::Opaque;
                    pass.set_pipeline(if solid {
                        &common.pipelines.map
                    } else {
                        &common.pipelines.map_with_holes
                    });
                    put(&mut pass, self, piece);
                }
            }
            go_on(common.queue.submit([encoder.finish()]))
        })
    }
}
