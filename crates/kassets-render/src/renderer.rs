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
use crate::studio::{self, AROUND, RAYS, SIDE};
use crate::{
    Background, DEPTH_FORMAT, Error, Filter, Light, Picture, Prepared, Reference, Request, SAMPLES,
    Scene,
};

/// The pixels along a side of a depth map.
const MAP_SIDE: u32 = 512;
/// The same for what is beside the model, which is small and simple.
const BESIDE_MAP_SIDE: u32 = 256;
/// A map is a little wider than the model, so that nothing touches its edges.
const MAP_AIR: f32 = 1.02;
/// The pixels along a side of the picture of the ground, and how far it goes, in times the radius
/// of the model.
const GROUND_SIDE: u32 = 768;
const GROUND_REACH: f32 = 6.0;
/// The levels of the studio, from what a mirror reflects to what a matte surface does.
const REFLECTION_LEVELS: u32 = 6;
/// Maps drawn in one go. The card is shared: it must not be held for a whole large model.
const MAPS_AT_ONCE: usize = 16;
/// Where each ray starts in the buffer of the depth maps: what every device takes.
const RAY_STRIDE: usize = 256;

/// Draws models with a device. It holds what does not depend on the model, and the light of the
/// last one that was drawn.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    layouts: Layouts,
    pipelines: Pipelines,
    samplers: Samplers,
    smooth: wgpu::Sampler,
    nearer: wgpu::Sampler,
    studio: wgpu::TextureView,
    lighting: Lighting,
    /// What was last beside a model. It has a light of its own, so that the one of the model does
    /// not change.
    beside: Option<Companion>,
    frame: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    tone: wgpu::Buffer,
    target: Option<Target>,
    scenes: u64,
}

struct Companion {
    /// None before the first one is sent.
    scene: Option<(Reference, Vec3, Scene)>,
    lighting: Lighting,
    frame_group: wgpu::BindGroup,
}

/// How a scene is lit: what each direction of the light reaches of it, and of the ground around.
struct Lighting {
    /// The pixels along a side of a depth map.
    side: u32,
    /// One view for each depth map.
    maps: Vec<wgpu::TextureView>,
    rays: wgpu::Buffer,
    rays_group: wgpu::BindGroup,
    lights: wgpu::Buffer,
    lights_group: wgpu::BindGroup,
    hidden: wgpu::TextureView,
    hidden_group: wgpu::BindGroup,
    ground: wgpu::TextureView,
    /// What the depth maps and the ground are those of: a scene and its light.
    lit: Option<(u64, Light)>,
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
    unused: f32,
    turn: [f32; 4],
    main: [[f32; 4]; 3],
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
    beside: [f32; 4],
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
        // The device may be one that was opened by someone else, with less than what is needed.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = with_memory(device, || Self::make(device, queue, format));
        match pollster::block_on(scope.pop()) {
            Some(error) => Err(Error::Unsupported(error.to_string())),
            None => made,
        }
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
        let studio = texture(
            device,
            "studio",
            SIDE as u32,
            (6, REFLECTION_LEVELS),
            STUDIO_FORMAT,
        );
        reflect(device, queue, &layouts, &pipelines, &smooth, &studio);
        let studio = studio.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let shared = [&nearer, &smooth];
        let lighting = Lighting::new(device, &layouts, shared, &studio, MAP_SIDE);
        let frame = buffer(device, "frame", size_of::<FrameValues>());
        // Nothing is beside a model before it is asked for.
        let grounds = [&lighting.ground, &lighting.ground];
        let frame_group = frame_group(device, &layouts, &frame, grounds);
        Self {
            device: device.clone(),
            queue: queue.clone(),
            format,
            samplers: Samplers::new(device),
            smooth,
            nearer,
            studio,
            lighting,
            beside: None,
            frame,
            frame_group,
            tone: buffer(device, "tone", 16),
            target: None,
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
        (self.lighting).light(
            &self.device,
            &self.queue,
            &self.pipelines,
            scene,
            request.light,
        );
        // At nothing, it is not there.
        let beside = request.beside.filter(|beside| beside.shown > 0.0);
        if let Some(beside) = beside {
            self.put_beside(beside.reference, beside.place, request.light)?;
        }
        let companion = self.beside.as_ref().and_then(|companion| {
            let (_, _, scene) = companion.scene.as_ref()?;
            Some((beside?, companion, scene))
        });

        let transparent = u32::from(request.background == Background::Transparent);
        let camera = &request.camera;
        let [right, up, back] = camera.axes();
        let high = (camera.field_of_view.to_radians() / 2.0).tan();
        let aspect = request.aspect();
        let mut near = camera.near(scene.center, scene.radius);
        if let Some((_, _, other)) = &companion {
            near = near.min(camera.near(other.center, other.radius));
        }
        let frame = FrameValues {
            view_projection: camera.view_projection(aspect, near).to_cols_array(),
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
            beside: companion.map_or([0.0; 4], |(beside, _, other)| {
                let reach = other.radius * GROUND_REACH;
                [other.center.x, other.center.z, reach, beside.shown.min(1.0)]
            }),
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
        if let Some((beside, companion, other)) = companion {
            pass.set_bind_group(0, &companion.lighting.lights_group, &[]);
            pass.set_bind_group(2, &companion.frame_group, &[]);
            pass.set_blend_constant(wgpu::Color {
                r: f64::from(beside.shown),
                g: f64::from(beside.shown),
                b: f64::from(beside.shown),
                a: f64::from(beside.shown),
            });
            for pipeline in [&self.pipelines.beside_depth, &self.pipelines.beside] {
                pass.set_pipeline(pipeline);
                for piece in &other.pieces {
                    put(&mut pass, other, piece);
                }
            }
            self.bind_frame(&mut pass);
        }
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

        let mut pass = whole_pass(&mut encoder, "tone", picture);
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
        pass.set_bind_group(0, &self.lighting.lights_group, &[]);
        pass.set_bind_group(2, &self.frame_group, &[]);
    }

    /// Makes ready what is beside the model, unless it is the one that is there.
    fn put_beside(&mut self, reference: Reference, place: Vec3, light: Light) -> Result<(), Error> {
        if self.beside.is_none() {
            let shared = [&self.nearer, &self.smooth];
            let (device, layouts) = (&self.device, &self.layouts);
            let companion = with_memory(device, || {
                let lighting =
                    Lighting::new(device, layouts, shared, &self.studio, BESIDE_MAP_SIDE);
                let grounds = [&lighting.ground, &self.lighting.ground];
                Companion {
                    scene: None,
                    frame_group: frame_group(device, layouts, &self.frame, grounds),
                    lighting,
                }
            })?;
            let grounds = [&self.lighting.ground, &companion.lighting.ground];
            self.frame_group = frame_group(device, layouts, &self.frame, grounds);
            self.beside = Some(companion);
        }
        let known = self.beside.as_ref().and_then(|there| there.scene.as_ref());
        let is_there = known.is_some_and(|(kind, at, _)| (*kind, *at) == (reference, place));
        let made = match is_there {
            true => None,
            false => Some(self.upload(&reference.prepared(place))?),
        };
        let companion = self.beside.as_mut().expect("it was just made");
        if let Some(scene) = made {
            companion.scene = Some((reference, place, scene));
        }
        if let Some((_, _, scene)) = &companion.scene {
            let (device, queue) = (&self.device, &self.queue);
            (companion.lighting).light(device, queue, &self.pipelines, scene, light);
        }
        Ok(())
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
}

impl Lighting {
    /// `shared` are the samplers that compare depths and that mix pixels.
    fn new(
        device: &wgpu::Device,
        layouts: &Layouts,
        [nearer, smooth]: [&wgpu::Sampler; 2],
        studio: &wgpu::TextureView,
        side: u32,
    ) -> Self {
        let maps = texture(device, "depth maps", side, (RAYS as u32, 1), MAP_FORMAT);
        let [hidden, ground] = [LIGHT_FORMAT, GROUND_FORMAT].map(|format| {
            let ground = texture(device, "ground", GROUND_SIDE, (1, 1), format);
            ground.create_view(&Default::default())
        });
        let resources = vec![wgpu::BindingResource::TextureView(&hidden)];
        let hidden_group = bind(device, "hidden", &layouts.hidden, resources);
        let rays = buffer(device, "rays", RAY_STRIDE * RAYS);
        let one_ray = wgpu::BufferBinding {
            buffer: &rays,
            offset: 0,
            size: wgpu::BufferSize::new(64),
        };
        let one_ray = wgpu::BindingResource::Buffer(one_ray);
        let rays_group = bind(device, "ray", &layouts.toward, vec![one_ray]);
        let lights = buffer(device, "lights", size_of::<LightsValues>());
        let all_maps = maps.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let resources = vec![
            lights.as_entire_binding(),
            wgpu::BindingResource::TextureView(&all_maps),
            wgpu::BindingResource::Sampler(nearer),
            wgpu::BindingResource::TextureView(studio),
            wgpu::BindingResource::Sampler(smooth),
        ];
        let lights_group = bind(device, "lights", &layouts.lights, resources);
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
            lit: None,
        }
    }

    /// Finds what each direction of the light reaches, unless it is already known.
    fn light(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &Pipelines,
        scene: &Scene,
        light: Light,
    ) {
        if self.lit == Some((scene.id, light)) {
            return;
        }
        // What comes from around the model does not move with the main light.
        let first = match self.lit {
            Some((id, _)) if id == scene.id => AROUND,
            _ => 0,
        };
        let half = scene.radius * MAP_AIR;
        let mut lights = LightsValues::zeroed();
        lights.center = scene.center.extend(half).to_array();
        lights.ground = scene.ground;
        lights.reach = scene.radius * GROUND_REACH;
        // A pixel and a half of a map: less, and a surface would be in its own shadow.
        lights.lift = 1.5 * 2.0 * half / self.side as f32;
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
        queue.write_buffer(&self.lights, 0, bytes_of(&lights));
        queue.write_buffer(&self.rays, 0, &maps);
        self.draw_maps(device, queue, pipelines, scene, first..RAYS);

        let mut encoder = device.create_command_encoder(&Default::default());
        let mut pass = whole_pass(&mut encoder, "hidden", &self.hidden);
        pass.set_pipeline(&pipelines.hidden);
        pass.set_bind_group(0, &self.lights_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        let mut pass = whole_pass(&mut encoder, "ground", &self.ground);
        pass.set_pipeline(&pipelines.ground);
        pass.set_bind_group(0, &self.lights_group, &[]);
        pass.set_bind_group(1, &self.hidden_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        queue.submit([encoder.finish()]);
        self.lit = Some((scene.id, light));
    }

    fn draw_maps(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &Pipelines,
        scene: &Scene,
        maps: Range<usize>,
    ) {
        let maps: Vec<usize> = maps.collect();
        for some in maps.chunks(MAPS_AT_ONCE) {
            let mut encoder = device.create_command_encoder(&Default::default());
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
                        &pipelines.map
                    } else {
                        &pipelines.map_with_holes
                    });
                    put(&mut pass, scene, piece);
                }
            }
            queue.submit([encoder.finish()]);
        }
    }
}

/// Values the shaders read, written again for each picture.
fn buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A square texture that is drawn, then read, with its layers and its levels.
fn texture(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    (layers, levels): (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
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
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// What a scene is drawn with: the camera, the light of its own ground, then of the other's.
fn frame_group(
    device: &wgpu::Device,
    layouts: &Layouts,
    frame: &wgpu::Buffer,
    [own, other]: [&wgpu::TextureView; 2],
) -> wgpu::BindGroup {
    let resources = vec![
        frame.as_entire_binding(),
        wgpu::BindingResource::TextureView(own),
        wgpu::BindingResource::TextureView(other),
    ];
    bind(device, "frame", &layouts.frame, resources)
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
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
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

    #[test]
    fn a_number_goes_to_16_bits() {
        assert_eq!(half_float(0.0), 0);
        assert_eq!(half_float(1.0), 0x3c00);
        assert_eq!(half_float(0.5), 0x3800);
        assert_eq!(half_float(1.5), 0x3e00);
        assert_eq!(half_float(20.0), 0x4d00);
    }
}
