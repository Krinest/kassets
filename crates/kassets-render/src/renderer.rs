//! Draws a request.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable, bytes_of};
use wgpu::util::DeviceExt;

use crate::gpu::with_memory;
use crate::offscreen::{check_size, extent};
use crate::pipelines::{Cull, LIGHT_FORMAT, Layouts, Pipelines, STUDIO_FORMAT};
use crate::prepared::LookKind;
use crate::scene::{Piece, Samplers, bind};
use crate::sending::{Stop, wait};
use crate::studio::{self, SIDE};
use crate::{
    Background, DEPTH_FORMAT, Error, Filter, Light, Picture, Prepared, Request, SAMPLES, Scene,
};

/// The levels of the studio, from what a mirror reflects to what a matte surface does.
const REFLECTION_LEVELS: u32 = 6;

/// Draws models with a device.
pub struct Renderer {
    common: Arc<Common>,
    format: wgpu::TextureFormat,
    tone: wgpu::Buffer,
    target: Option<Target>,
}

/// What does not depend on the model.
pub(crate) struct Common {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub layouts: Layouts,
    pub pipelines: Pipelines,
    pub samplers: Samplers,
    pub smooth: wgpu::Sampler,
    pub nearer: wgpu::Sampler,
    pub studio: wgpu::TextureView,
}

/// Sends models to the device of a [`Renderer`] from another thread, while it draws.
#[derive(Clone)]
pub struct Uploader(Arc<Common>);

impl Uploader {
    /// Sends a model and lights it, in small steps: whoever draws with the same device never waits
    /// for more than one of them. It is given up, and gives nothing, once it is not wanted any more.
    pub fn upload(
        &self,
        prepared: &Prepared,
        light: Light,
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<Result<Scene, Error>> {
        let common = &*self.0;
        let scene = match Scene::new(common, prepared, still_wanted) {
            Ok(scene) => scene,
            Err(Stop::NotWanted) => return None,
            Err(Stop::Failed(error)) => return Some(Err(error)),
        };
        let mut go_on = |step| {
            wait(&common.device, step);
            still_wanted()
        };
        scene.light(common, light, &mut go_on).then_some(Ok(scene))
    }
}

/// Where the light of a picture is drawn, before it is a picture.
struct Target {
    size: (u32, u32),
    light: wgpu::TextureView,
    depth: wgpu::TextureView,
    group: wgpu::BindGroup,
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
        Self {
            format,
            tone: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tone"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            target: None,
            common: Arc::new(Common {
                device: device.clone(),
                queue: queue.clone(),
                samplers: Samplers::new(device),
                layouts,
                pipelines,
                smooth,
                nearer,
                studio,
            }),
        }
    }

    /// Sends a model to the device. The scene is only for this renderer.
    pub fn upload(&self, prepared: &Prepared) -> Result<Scene, Error> {
        match Scene::new(&self.common, prepared, &|| true) {
            Ok(scene) => Ok(scene),
            Err(Stop::Failed(error)) => Err(error),
            Err(Stop::NotWanted) => unreachable!("it is always wanted"),
        }
    }

    /// To do the same from another thread.
    pub fn uploader(&self) -> Uploader {
        Uploader(self.common.clone())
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
        check_size(&self.common.device, request.width, request.height)?;
        let size = (request.width, request.height);
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            // The old one goes first: both may not fit.
            self.target = None;
            let device = &self.common.device;
            self.target = Some(with_memory(device, || self.target(size))?);
        }
        let common = &*self.common;
        scene.light(common, request.light, &mut |_| true);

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
        common
            .queue
            .write_buffer(&scene.lighting.frame, 0, bytes_of(&frame));
        let tone = [transparent, 0, 0, 0];
        common.queue.write_buffer(&self.tone, 0, bytes_of(&tone));

        let target = self.target.as_ref().expect("it was just made");
        let mut encoder = common.device.create_command_encoder(&Default::default());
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
        bind_frame(&mut pass, scene);
        for piece in by_kind(LookKind::Opaque) {
            pass.set_pipeline(common.pipelines.depth.get(cull(piece)));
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
        bind_frame(&mut pass, scene);
        for piece in by_kind(LookKind::Opaque) {
            pass.set_pipeline(common.pipelines.solid.get(cull(piece)));
            put(&mut pass, scene, piece);
        }
        // Before the cutouts, whose edges mix with what is behind them.
        pass.set_pipeline(&common.pipelines.background);
        pass.set_bind_group(1, &scene.materials[0].values, &[]);
        pass.draw(0..3, 0..1);
        for piece in by_kind(LookKind::Cutout) {
            pass.set_pipeline(common.pipelines.cutout.get(cull(piece)));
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
                pass.set_pipeline(common.pipelines.dimmed.get(faces));
                put(&mut pass, scene, piece);
                pass.set_pipeline(common.pipelines.added.get(faces));
                put(&mut pass, scene, piece);
            }
        }
        drop(pass);

        let mut pass = whole_pass(&mut encoder, "tone", picture);
        pass.set_pipeline(&common.pipelines.tone);
        pass.set_bind_group(0, &target.group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        common.queue.submit([encoder.finish()]);
        Ok(())
    }

    /// Draws without a window, and reads the picture.
    pub fn picture(&mut self, scene: &Scene, request: &Request) -> Result<Picture, Error> {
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
        self.draw(scene, request, &texture.create_view(&Default::default()))?;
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
        }
    }
}

fn bind_frame(pass: &mut wgpu::RenderPass, scene: &Scene) {
    pass.set_bind_group(0, &scene.lighting.lights_group, &[]);
    pass.set_bind_group(2, &scene.lighting.frame_group, &[]);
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
pub(crate) fn put(pass: &mut wgpu::RenderPass, scene: &Scene, piece: &Piece) {
    let Some(shape) = &scene.shapes[piece.shape] else {
        return;
    };
    pass.set_bind_group(1, &scene.materials[piece.material].values, &[]);
    pass.set_vertex_buffer(0, shape.vertices.slice(..));
    pass.set_vertex_buffer(1, scene.places.slice(..));
    pass.set_index_buffer(shape.triangles.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..shape.count, 0, piece.part..piece.part + 1);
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

    #[test]
    fn a_number_goes_to_16_bits() {
        assert_eq!(half_float(0.0), 0);
        assert_eq!(half_float(1.0), 0x3c00);
        assert_eq!(half_float(0.5), 0x3800);
        assert_eq!(half_float(1.5), 0x3e00);
        assert_eq!(half_float(20.0), 0x4d00);
    }
}
