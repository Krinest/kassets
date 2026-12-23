//! A small scene made for these tests: a cube with a texture and a normal map, a sphere, and a
//! face of glass in front of both.

use glam::{Mat4, Quat, Vec3, camera::rh};
use kassets_render::{COLOR_FORMAT, DEPTH_FORMAT, Error, Gpu, Offscreen, Picture, SAMPLES};
use wgpu::util::DeviceExt;

const FIELD_OF_VIEW: f32 = 35.0;
const EYE: Vec3 = Vec3::new(2.2, 1.9, 3.6);
const TARGET: Vec3 = Vec3::new(0.05, 0.45, 0.0);
const TEXTURE_SIZE: usize = 256;
const RINGS: u32 = 16;
const SEGMENTS: u32 = 32;
const ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Float32x4, 5 => Float32
];
const VERTEX_FLOATS: usize = 16;

/// What can be wrong in the scene, to see that it is noticed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Defect {
    None,
    /// The light goes around the scene by this angle.
    LightTurned {
        degrees: f32,
    },
    /// The green of the normal map points the other way: bumps become hollows.
    NormalMapInverted,
    /// A side of the cube is not drawn.
    CubeSideMissing,
    /// One triangle among the thousand of the sphere is not drawn.
    SphereTriangleMissing,
}

pub struct Scene {
    opaque: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    bindings: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    opaque_count: u32,
    count: u32,
}

impl Scene {
    pub fn new(gpu: &Gpu, defect: Defect) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene"),
            source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let (layout, bindings) = bindings(gpu, defect);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |glass: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("scene"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: (VERTEX_FLOATS * 4) as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &ATTRIBUTES,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: (!glass).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(!glass),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fragment"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT,
                        blend: glass.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let mut data = Vec::new();
        cube(&mut data, defect == Defect::CubeSideMissing);
        sphere(&mut data, defect == Defect::SphereTriangleMissing);
        let opaque_count = data.len() / VERTEX_FLOATS;
        let glass_color = [0.55, 0.8, 0.75, 0.4];
        let glass_center = Vec3::new(0.3, 0.6, 0.95);
        let (right, up) = (Vec3::X * 0.45, Vec3::Y * 0.5);
        quad(&mut data, glass_center, right, up, glass_color, 0.0);
        Self {
            opaque: pipeline(false),
            glass: pipeline(true),
            bindings,
            opaque_count: opaque_count as u32,
            count: (data.len() / VERTEX_FLOATS) as u32,
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("scene"),
                contents: &bytes(&data),
                usage: wgpu::BufferUsages::VERTEX,
            }),
        }
    }

    pub fn draw(&self, gpu: &Gpu, size: u32) -> Result<Picture, Error> {
        let target = Offscreen::new(gpu, size, size)?;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let background = wgpu::Color {
            r: 0.32,
            g: 0.34,
            b: 0.38,
            a: 1.0,
        };
        let mut pass = target.pass(&mut encoder, background);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_pipeline(&self.opaque);
        pass.draw(0..self.opaque_count, 0..1);
        pass.set_pipeline(&self.glass);
        pass.draw(self.opaque_count..self.count, 0..1);
        drop(pass);
        gpu.queue.submit([encoder.finish()]);
        target.read(gpu)
    }
}

fn bindings(gpu: &Gpu, defect: Defect) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let device = &gpu.device;
    let turn = match defect {
        Defect::LightTurned { degrees } => degrees.to_radians(),
        _ => 0.0,
    };
    let light = Quat::from_rotation_y(turn) * Vec3::new(0.45, 0.8, 0.65).normalize();
    // The camera of wgpu has its Y axis up and its depth from 0 to 1, as DirectX.
    let projection = rh::proj::directx::perspective(FIELD_OF_VIEW.to_radians(), 1.0, 0.1, 20.0);
    let view_projection: Mat4 = projection * rh::view::look_at_mat4(EYE, TARGET, Vec3::Y);
    let mut frame = view_projection.to_cols_array().to_vec();
    frame.extend(EYE.extend(0.0).to_array());
    frame.extend(light.extend(0.0).to_array());
    let frame = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("frame"),
        contents: &bytes(&frame),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let colors = texture(gpu, wgpu::TextureFormat::Rgba8UnormSrgb, color_texel);
    let green = if defect == Defect::NormalMapInverted {
        -1.0
    } else {
        1.0
    };
    let normals = texture(gpu, wgpu::TextureFormat::Rgba8Unorm, |x, y| {
        normal_texel(x, y, green)
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });

    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let texture_type = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let sampler_type = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let fragment = wgpu::ShaderStages::FRAGMENT;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene"),
        entries: &[
            entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, uniform),
            entry(1, fragment, texture_type),
            entry(2, fragment, texture_type),
            entry(3, fragment, sampler_type),
        ],
    });
    let bound = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene"),
        layout: &layout,
        entries: &[
            bound(0, frame.as_entire_binding()),
            bound(1, wgpu::BindingResource::TextureView(&colors)),
            bound(2, wgpu::BindingResource::TextureView(&normals)),
            bound(3, wgpu::BindingResource::Sampler(&sampler)),
        ],
    });
    (layout, group)
}

/// Two triangles, seen from the side where `right` and `up` are what they say.
fn quad(data: &mut Vec<f32>, center: Vec3, right: Vec3, up: Vec3, color: [f32; 4], textured: f32) {
    let normal = right.cross(up).normalize();
    for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, -1), (1, 1), (-1, 1)] {
        let (x, y) = (x as f32, y as f32);
        let uv = [(x + 1.0) / 2.0, (1.0 - y) / 2.0];
        let position = center + right * x + up * y;
        vertex(
            data,
            position,
            normal,
            right.normalize(),
            uv,
            color,
            textured,
        );
    }
}

fn cube(data: &mut Vec<f32>, side_missing: bool) {
    let center = Vec3::new(-0.6, 0.5, 0.0);
    let turn = Quat::from_rotation_y(0.35);
    let sides = [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::Y),
        (Vec3::Z, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z),
        (Vec3::X, Vec3::Z),
    ];
    for (index, (right, up)) in sides.into_iter().enumerate() {
        // The third looks towards +X, which this camera sees at an angle.
        if side_missing && index == 2 {
            continue;
        }
        let (right, up) = (turn * right / 2.0, turn * up / 2.0);
        let out = right.cross(up).normalize() / 2.0;
        quad(data, center + out, right, up, [1.0; 4], 1.0);
    }
}

fn sphere(data: &mut Vec<f32>, triangle_missing: bool) {
    let center = Vec3::new(0.75, 0.5, 0.1);
    let color = [0.75, 0.3, 0.2, 1.0];
    let mut point = |ring: u32, segment: u32| {
        let (down, around) = (
            std::f32::consts::PI * ring as f32 / RINGS as f32,
            std::f32::consts::TAU * segment as f32 / SEGMENTS as f32,
        );
        let normal = Vec3::new(
            down.sin() * around.cos(),
            down.cos(),
            down.sin() * around.sin(),
        );
        let tangent = Vec3::new(-around.sin(), 0.0, around.cos());
        let position = center + normal * 0.5;
        vertex(data, position, normal, tangent, [0.0; 2], color, 0.0);
    };
    for ring in 0..RINGS {
        for segment in 0..SEGMENTS {
            for (down, around) in [(0, 0), (0, 1), (1, 1)] {
                point(ring + down, segment + around);
            }
            // This one looks at the camera.
            if triangle_missing && (ring, segment) == (6, 6) {
                continue;
            }
            for (down, around) in [(0, 0), (1, 1), (1, 0)] {
                point(ring + down, segment + around);
            }
        }
    }
}

fn vertex(
    data: &mut Vec<f32>,
    position: Vec3,
    normal: Vec3,
    tangent: Vec3,
    uv: [f32; 2],
    color: [f32; 4],
    textured: f32,
) {
    data.extend(position.to_array());
    data.extend(normal.to_array());
    data.extend(tangent.to_array());
    data.extend(uv);
    data.extend(color);
    data.push(textured);
}

/// A texture and its smaller levels, each the average of the one before.
fn texture(
    gpu: &Gpu,
    format: wgpu::TextureFormat,
    texel: impl Fn(usize, usize) -> [u8; 4],
) -> wgpu::TextureView {
    let mut level: Vec<[u8; 4]> = (0..TEXTURE_SIZE * TEXTURE_SIZE)
        .map(|index| texel(index % TEXTURE_SIZE, index / TEXTURE_SIZE))
        .collect();
    let mut data = level.as_flattened().to_vec();
    let mut side = TEXTURE_SIZE;
    while side > 1 {
        let half = side / 2;
        level = (0..half * half)
            .map(|index| {
                let first = index / half * 2 * side + index % half * 2;
                let four = [first, first + 1, first + side, first + side + 1];
                std::array::from_fn(|channel| {
                    let sum: u32 = four.iter().map(|&at| u32::from(level[at][channel])).sum();
                    ((sum + 2) / 4) as u8
                })
            })
            .collect();
        data.extend(level.as_flattened());
        side = half;
    }
    let size = TEXTURE_SIZE as u32;
    let descriptor = wgpu::TextureDescriptor {
        label: Some("texture"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: size.ilog2() + 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    let order = wgpu::util::TextureDataOrder::LayerMajor;
    gpu.device
        .create_texture_with_data(&gpu.queue, &descriptor, order, &data)
        .create_view(&Default::default())
}

/// Squares of two colours, with a gradient: a texture that is moved or turned over shows.
fn color_texel(x: usize, y: usize) -> [u8; 4] {
    let shade = (x / 4) as u8;
    if (x / 32 + y / 32).is_multiple_of(2) {
        [90 + shade, 120, 150 - shade / 2, 255]
    } else {
        [210, 170 + shade, 110, 255]
    }
}

/// Round bumps, 4 along each side.
fn normal_texel(x: usize, y: usize, green: f32) -> [u8; 4] {
    let across = |at: usize| (at % 64) as f32 / 31.5 - 1.0;
    let (x, y) = (across(x), across(y));
    let inside = (1.0 - x * x - y * y).max(0.0);
    // The green of the map goes up, and its rows go down.
    let slope = Vec3::new(x * inside * 1.6, -y * inside * 1.6 * green, 1.0).normalize();
    let byte = |value: f32| ((value * 0.5 + 0.5) * 255.0).round() as u8;
    [byte(slope.x), byte(slope.y), byte(slope.z), 255]
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect()
}
