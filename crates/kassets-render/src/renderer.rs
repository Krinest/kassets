//! Draws a request.

use std::ops::Range;

use bytemuck::{Pod, Zeroable, bytes_of};
use kassets_core::glam::Vec3;
use wgpu::util::DeviceExt;

use crate::camera::axes;
use crate::gpu::with_memory;
use crate::offscreen::{check_size, extent};
use crate::pipelines::{
    Cull, GROUND_FORMAT, LIGHT_FORMAT, Layouts, MAP_FORMAT, Pipelines, STUDIO_FORMAT,
};
use crate::prepared::LookKind;
use crate::scene::{Piece, Samplers, bind};
use crate::studio::{self, AROUND, RAYS, Ray, SIDE};
use crate::{
    Background, DEPTH_FORMAT, Error, Filter, Light, Picture, Prepared, Request, SAMPLES, Scene,
};

/// The pixels along a side of a depth map.
const MAP_SIDE: u32 = 512;
/// A map is a little wider than the model, so that nothing touches its edges.
const MAP_AIR: f32 = 1.02;
/// The pixels along a side of the picture of the ground, and how far it goes, in times the radius
/// of the model.
const GROUND_SIDE: u32 = 1024;
const GROUND_REACH: f32 = 6.0;
/// The levels of the studio, from what a mirror reflects to what a matte surface does.
const REFLECTION_LEVELS: u32 = 6;
/// The rounds of rays added for the shadows on the ground, of the sky and of the main light, for a
/// model of a given number of triangles at most. A heavier one has coarser shadows rather than a
/// long wait.
const ROUNDS: [(u64, usize, usize); 2] = [(200_000, 3, 1), (3_000_000, 1, 0)];
/// Maps drawn in one go. The card is shared: it must not be held for a whole large model.
const MAPS_AT_ONCE: usize = 16;
/// Where each ray starts in the buffer of the depth maps: what every device takes.
const RAY_STRIDE: usize = 256;

const CLEARED: wgpu::LoadOp<wgpu::Color> = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);

/// Draws models with a device. It holds what does not depend on the model, and the light of the
/// last one that was drawn.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    layouts: Layouts,
    pipelines: Pipelines,
    samplers: Samplers,
    /// One view for each depth map.
    maps: Vec<wgpu::TextureView>,
    rays: wgpu::Buffer,
    rays_group: wgpu::BindGroup,
    lights: wgpu::Buffer,
    lights_group: wgpu::BindGroup,
    ground_sky: wgpu::TextureView,
    ground_main: wgpu::TextureView,
    frame: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    tone: wgpu::Buffer,
    target: Option<Target>,
    /// What the depth maps and the ground are those of: a scene and its light.
    lit: Option<(u64, Light)>,
    scenes: u64,
}

/// Where the light of a picture is drawn, before it is a picture.
struct Target {
    size: (u32, u32),
    light: wgpu::TextureView,
    depth: wgpu::TextureView,
    group: wgpu::BindGroup,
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
    sky_share: f32,
    turn: [f32; 4],
    main: [[f32; 4]; 3],
    first: u32,
    last: u32,
    share: f32,
    unused: f32,
    rays: [RayValues; RAYS],
}

/// The same as `Frame` in `model.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameValues {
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
    unused: [f32; 2],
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
        with_memory(device, || Self::make(device, queue, format))
    }

    fn make(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layouts = Layouts::new(device);
        let pipelines = Pipelines::new(device, &layouts, format);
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
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let texture = |label, side, layers, levels, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    depth_or_array_layers: layers,
                    ..extent(side, side)
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: drawn,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let maps = texture("depth maps", MAP_SIDE, RAYS as u32, 1, MAP_FORMAT);
        let [ground_sky, ground_main] = ["ground, sky", "ground, main light"].map(|label| {
            let ground = texture(label, GROUND_SIDE, 1, 1, GROUND_FORMAT);
            ground.create_view(&Default::default())
        });
        let studio = texture("studio", SIDE as u32, 6, REFLECTION_LEVELS, STUDIO_FORMAT);
        reflect(device, queue, &layouts, &pipelines, &smooth, &studio);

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
        let studio = studio.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let resources = vec![
            lights.as_entire_binding(),
            wgpu::BindingResource::TextureView(&all_maps),
            wgpu::BindingResource::Sampler(&nearer),
            wgpu::BindingResource::TextureView(&studio),
            wgpu::BindingResource::Sampler(&smooth),
        ];
        let lights_group = bind(device, "lights", &layouts.lights, resources);
        let frame = buffer("frame", size_of::<FrameValues>());
        let resources = vec![
            frame.as_entire_binding(),
            wgpu::BindingResource::TextureView(&ground_sky),
            wgpu::BindingResource::TextureView(&ground_main),
        ];
        let frame_group = bind(device, "frame", &layouts.frame, resources);
        Self {
            device: device.clone(),
            queue: queue.clone(),
            format,
            samplers: Samplers::new(device),
            maps: (0..RAYS as u32).map(|layer| one(&maps, layer, 0)).collect(),
            rays,
            rays_group,
            lights,
            lights_group,
            ground_sky,
            ground_main,
            frame,
            frame_group,
            tone: buffer("tone", 16),
            target: None,
            lit: None,
            scenes: 0,
            layouts,
            pipelines,
        }
    }

    /// Sends a model to the device. The scene is only for this renderer.
    pub fn upload(&mut self, prepared: &Prepared) -> Result<Scene, Error> {
        self.scenes += 1;
        Scene::new(
            &self.device,
            &self.queue,
            &self.layouts,
            &self.samplers,
            prepared,
            self.scenes,
        )
    }

    /// Draws in a texture of the size of the request and of the format of the renderer.
    ///
    /// The first picture of a scene, or of a light, takes longer: the model is first seen from each
    /// direction light comes from. The next ones only depend on the size of the picture.
    ///
    /// On a transparent background, the colours are not multiplied by the opacity, as in a PNG.
    pub fn draw(
        &mut self,
        scene: &Scene,
        request: &Request,
        picture: &wgpu::TextureView,
    ) -> Result<(), Error> {
        check_size(&self.device, request.width, request.height)?;
        let size = (request.width, request.height);
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            // The old one goes first: both may not fit.
            self.target = None;
            self.target = Some(with_memory(&self.device, || self.target(size))?);
        }
        self.light(scene, request.light);

        let transparent = u32::from(request.background == Background::Transparent);
        let camera = &request.camera;
        let [right, up, back] = camera.axes();
        let high = (camera.field_of_view.to_radians() / 2.0).tan();
        let aspect = request.aspect();
        let frame = FrameValues {
            view_projection: camera
                .view_projection(aspect, scene.center, scene.radius)
                .to_cols_array(),
            eye: camera.eye().extend(1.0).to_array(),
            right: (right * high * aspect).extend(0.0).to_array(),
            up: (up * high).extend(0.0).to_array(),
            forward: (-back).extend(0.0).to_array(),
            sharp: u32::from(request.textures == Filter::Sharp),
            shadow: u32::from(request.shadow),
            grid: u32::from(request.grid),
            transparent,
            size: [request.width as f32, request.height as f32],
            unused: [0.0; 2],
        };
        self.queue.write_buffer(&self.frame, 0, bytes_of(&frame));
        let tone = [transparent, 0, 0, 0];
        self.queue.write_buffer(&self.tone, 0, bytes_of(&tone));

        let target = self.target.as_ref().expect("it was just made");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let by_kind = |kind| {
            scene
                .pieces
                .iter()
                .filter(move |piece| scene.materials[piece.material].kind == kind)
        };
        // A surface seen from its back is not there, unless its material says otherwise.
        let cull = |piece: &Piece| {
            if scene.materials[piece.material].double_sided {
                Cull::Nothing
            } else {
                hidden(piece, false)
            }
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
        self.bind_frame(&mut pass);
        for piece in by_kind(LookKind::Opaque) {
            pass.set_pipeline(self.pipelines.depth.get(cull(piece)));
            put(&mut pass, scene, piece);
        }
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
                wgpu::StoreOp::Discard,
            )),
            ..Default::default()
        });
        self.bind_frame(&mut pass);
        for piece in by_kind(LookKind::Opaque) {
            pass.set_pipeline(self.pipelines.solid.get(cull(piece)));
            put(&mut pass, scene, piece);
        }
        // Before the cutouts, whose edges mix with what is behind them.
        pass.set_pipeline(&self.pipelines.background);
        pass.set_bind_group(1, &scene.materials[0].values, &[]);
        pass.draw(0..3, 0..1);
        for piece in by_kind(LookKind::Cutout) {
            pass.set_pipeline(self.pipelines.cutout.get(cull(piece)));
            put(&mut pass, scene, piece);
        }
        // The farthest first. The order of the model decides between two that are as far.
        let mut clear: Vec<_> = by_kind(LookKind::Clear).collect();
        let nearness = |piece: &Piece| piece.center.dot(back);
        clear.sort_by(|a, b| nearness(a).total_cmp(&nearness(b)));
        for piece in clear {
            // Of a hollow object, the inside is behind the outside.
            let inside = scene.materials[piece.material].double_sided;
            for faces in [
                inside.then(|| hidden(piece, true)),
                Some(hidden(piece, false)),
            ] {
                let Some(faces) = faces else { continue };
                pass.set_pipeline(self.pipelines.dimmed.get(faces));
                put(&mut pass, scene, piece);
                pass.set_pipeline(self.pipelines.added.get(faces));
                put(&mut pass, scene, piece);
            }
        }
        drop(pass);

        let mut pass = whole_pass(&mut encoder, "tone", picture, CLEARED);
        pass.set_pipeline(&self.pipelines.tone);
        pass.set_bind_group(0, &target.group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.queue.submit([encoder.finish()]);
        Ok(())
    }

    /// Draws without a window, and reads the picture.
    pub fn picture(&mut self, scene: &Scene, request: &Request) -> Result<Picture, Error> {
        check_size(&self.device, request.width, request.height)?;
        let texture = with_memory(&self.device, || {
            self.device.create_texture(&wgpu::TextureDescriptor {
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
        self.draw(scene, request, &texture.create_view(&Default::default()))?;
        Picture::read(&self.device, &self.queue, &texture)
    }

    fn bind_frame(&self, pass: &mut wgpu::RenderPass) {
        pass.set_bind_group(0, &self.lights_group, &[]);
        pass.set_bind_group(2, &self.frame_group, &[]);
    }

    fn target(&self, (width, height): (u32, u32)) -> Target {
        let texture = |label, format, usage| {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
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
            group: bind(&self.device, "tone", &self.layouts.tone, resources),
            light,
            depth,
        }
    }

    /// Finds what each direction of the light reaches, unless it is already known.
    fn light(&mut self, scene: &Scene, light: Light) {
        if self.lit == Some((scene.id, light)) {
            return;
        }
        let known = matches!(self.lit, Some((id, _)) if id == scene.id);
        let half = scene.radius * MAP_AIR;
        let mut lights = LightsValues::zeroed();
        lights.center = scene.center.extend(half).to_array();
        lights.ground = scene.ground;
        lights.reach = scene.radius * GROUND_REACH;
        // A pixel and a half of a map: less, and a surface would be in its own shadow.
        lights.lift = 1.5 * 2.0 * half / MAP_SIDE as f32;
        lights.sky_share = studio::sky_share(light.pitch);
        let (sin, cos) = light.yaw.to_radians().sin_cos();
        lights.turn = [cos, sin, 0.0, 0.0];
        lights.main = axes(light.yaw, light.pitch).map(|axis: Vec3| axis.extend(0.0).to_array());

        let rays = studio::rays(light.yaw, light.pitch);
        let (sky_rounds, main_rounds) = ROUNDS
            .iter()
            .find(|(most, ..)| scene.triangles <= *most)
            .map_or((0, 0), |&(_, sky, main)| (sky, main));
        // The rays that also light the model come last: their maps are the ones that stay.
        let main = (main_rounds * RAYS + RAYS - AROUND) as f32;
        for round in 0..main_rounds {
            let more = studio::more_main_rays(light.yaw, light.pitch);
            self.set_rays(&mut lights, &more, 0..RAYS);
            lights.share = RAYS as f32 / main;
            self.draw_maps(scene, 0..RAYS);
            self.draw_ground(&lights, &self.ground_main, round == 0);
        }
        // What comes from around the model does not move with the main light.
        if !known {
            let sky = (sky_rounds * RAYS + AROUND / 2) as f32;
            for round in 0..sky_rounds {
                self.set_rays(&mut lights, &studio::sky_rays(round), 0..RAYS);
                lights.share = RAYS as f32 / sky;
                self.draw_maps(scene, 0..RAYS);
                self.draw_ground(&lights, &self.ground_sky, round == 0);
            }
            self.set_rays(&mut lights, &rays, 0..AROUND / 2);
            lights.share = (AROUND / 2) as f32 / sky;
            self.draw_maps(scene, 0..AROUND);
            self.draw_ground(&lights, &self.ground_sky, sky_rounds == 0);
        } else if main_rounds > 0 {
            self.set_rays(&mut lights, &rays, 0..AROUND / 2);
            self.draw_maps(scene, 0..AROUND);
        }
        self.set_rays(&mut lights, &rays, AROUND..RAYS);
        lights.share = (RAYS - AROUND) as f32 / main;
        self.draw_maps(scene, AROUND..RAYS);
        self.draw_ground(&lights, &self.ground_main, main_rounds == 0);
        self.lit = Some((scene.id, light));
    }

    /// Gives the rays to the maps that will be drawn next, and says which ones light the ground.
    fn set_rays(&self, lights: &mut LightsValues, rays: &[Ray], ground: Range<usize>) {
        let mut maps = vec![0; RAY_STRIDE * RAYS];
        for (index, ray) in rays.iter().enumerate() {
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
        lights.first = ground.start as u32;
        lights.last = ground.end as u32;
        self.queue.write_buffer(&self.rays, 0, &maps);
    }

    fn draw_maps(&self, scene: &Scene, maps: Range<usize>) {
        let maps: Vec<usize> = maps.collect();
        for some in maps.chunks(MAPS_AT_ONCE) {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            for &map in some {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("depth map"),
                    depth_stencil_attachment: Some(depth(
                        &self.maps[map],
                        wgpu::LoadOp::Clear(1.0),
                        wgpu::StoreOp::Store,
                    )),
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.rays_group, &[(map * RAY_STRIDE) as u32]);
                for piece in &scene.pieces {
                    let solid = scene.materials[piece.material].kind == LookKind::Opaque;
                    pass.set_pipeline(if solid {
                        &self.pipelines.map
                    } else {
                        &self.pipelines.map_with_holes
                    });
                    put(&mut pass, scene, piece);
                }
            }
            self.queue.submit([encoder.finish()]);
        }
    }

    /// Adds the light of some rays to a picture of the ground, or starts it again.
    fn draw_ground(&self, lights: &LightsValues, ground: &wgpu::TextureView, again: bool) {
        self.queue.write_buffer(&self.lights, 0, bytes_of(lights));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let load = if again { CLEARED } else { wgpu::LoadOp::Load };
        let mut pass = whole_pass(&mut encoder, "ground", ground, load);
        pass.set_pipeline(&self.pipelines.ground);
        pass.set_bind_group(0, &self.lights_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.queue.submit([encoder.finish()]);
    }
}

/// What to leave out so that only the fronts of a piece are drawn, or only its backs.
fn hidden(piece: &Piece, backs: bool) -> Cull {
    if piece.mirrored == backs {
        Cull::Backs
    } else {
        Cull::Fronts
    }
}

/// Draws a piece with the pipeline that is set.
fn put(pass: &mut wgpu::RenderPass, scene: &Scene, piece: &Piece) {
    let Some(shape) = &scene.shapes[piece.shape] else {
        return;
    };
    pass.set_bind_group(1, &scene.materials[piece.material].values, &[]);
    pass.set_vertex_buffer(0, shape.vertices.slice(..));
    pass.set_vertex_buffer(1, scene.places.slice(..));
    pass.set_index_buffer(shape.triangles.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..shape.count, 0, piece.part..piece.part + 1);
}

fn depth(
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
fn whole_pass<'encoder>(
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
fn one(texture: &wgpu::Texture, layer: u32, level: u32) -> wgpu::TextureView {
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
    for side in studio::cube().chunks_exact(SIDE * SIDE) {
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
            let mut pass = whole_pass(&mut encoder, "studio", &one(studio, side, level), CLEARED);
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

    #[test]
    fn a_number_goes_to_16_bits() {
        assert_eq!(half_float(0.0), 0);
        assert_eq!(half_float(1.0), 0x3c00);
        assert_eq!(half_float(0.5), 0x3800);
        assert_eq!(half_float(1.5), 0x3e00);
        assert_eq!(half_float(20.0), 0x4d00);
    }
}
