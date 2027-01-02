//! What the graphics card runs, and what it is given.

use kassets_core::changes::MOST_LAYERS;
use wgpu::{BindGroupLayout, BindingType, RenderPipeline, ShaderStages, TextureFormat};

use crate::prepared::{PLACE_FLOATS, ROLES, VERTEX_FLOATS};
use crate::{DEPTH_FORMAT, SAMPLES};

/// Light has no upper bound: a lamp in a mirror is far brighter than a white wall.
pub const LIGHT_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
pub const MAP_FORMAT: TextureFormat = TextureFormat::Depth16Unorm;
pub const GROUND_FORMAT: TextureFormat = TextureFormat::R16Float;
/// The number of a piece, from 1, then that of a corner of the triangle that is seen.
pub const NUMBER_FORMAT: TextureFormat = TextureFormat::Rg32Uint;
/// What the colours of the corners are in, two pixels for each: see `scene.rs`.
pub const COLOURS_FORMAT: TextureFormat = TextureFormat::R32Uint;
pub const MARK_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
pub const STUDIO_FORMAT: TextureFormat = TextureFormat::Rg16Float;

const MODEL_SHADER: &str = concat!(
    include_str!("shaders/lights.wgsl"),
    include_str!("shaders/material.wgsl"),
    include_str!("shaders/model.wgsl"),
    include_str!("shaders/together.wgsl")
);
const PARTS_SHADER: &str = concat!(
    include_str!("shaders/lights.wgsl"),
    include_str!("shaders/material.wgsl"),
    include_str!("shaders/model.wgsl"),
    include_str!("shaders/parts.wgsl")
);
const BROKEN_SHADER: &str = concat!(
    include_str!("shaders/lights.wgsl"),
    include_str!("shaders/material.wgsl"),
    include_str!("shaders/model.wgsl"),
    include_str!("shaders/parts.wgsl"),
    include_str!("shaders/broken.wgsl")
);
const LAYERS_SHADER: &str = concat!(
    include_str!("shaders/lights.wgsl"),
    include_str!("shaders/material.wgsl"),
    include_str!("shaders/model.wgsl"),
    include_str!("shaders/layers.wgsl")
);
const GROUND_SHADER: &str = concat!(
    include_str!("shaders/lights.wgsl"),
    include_str!("shaders/ground.wgsl")
);
const DEPTH_SHADER: &str = concat!(
    include_str!("shaders/material.wgsl"),
    include_str!("shaders/depth.wgsl")
);
const TONE_SHADER: &str = include_str!("shaders/tone.wgsl");
const OUTLINE_SHADER: &str = concat!(
    include_str!("shaders/tone.wgsl"),
    include_str!("shaders/outline.wgsl")
);
const REFLECTION_SHADER: &str = include_str!("shaders/reflection.wgsl");

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4];
const PLACE_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    4 => Float32x4, 5 => Float32x4, 6 => Float32x4,
    7 => Float32x4, 8 => Float32x4, 9 => Float32x4
];
/// The piece an instance is, among those that are drawn together.
const CASTER_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![11 => Uint32];
/// How much of a zone there is.
const ZONE_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![10 => Float32];

/// The place of a corner of a draft, and how much of it is taken.
const DRAFT_ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 10 => Float32];

/// The middle of the piece that a corner is of, and the colour of that piece: see `broken.rs`.
const BROKEN_ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![12 => Float32x3, 13 => Unorm8x4];
/// An end of a crack, and the middle of a piece beside it.
const CRACK_ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 12 => Float32x3];

/// The faces that are left out. A mirrored part has its triangles turned over, so what is its front
/// for everyone else is its back for the card.
#[derive(Clone, Copy)]
pub enum Cull {
    Nothing,
    Backs,
    Fronts,
}

/// One pipeline for each value of [`Cull`].
pub struct ByCull([RenderPipeline; 3]);

impl ByCull {
    fn new(make: impl Fn(Option<wgpu::Face>) -> RenderPipeline) -> Self {
        Self([None, Some(wgpu::Face::Back), Some(wgpu::Face::Front)].map(make))
    }

    pub fn get(&self, cull: Cull) -> &RenderPipeline {
        &self.0[cull as usize]
    }
}

/// The light of the pieces, for each kind of material. What is seen through is dimmed, then its own
/// light is added.
pub struct Lit {
    pub solid: ByCull,
    pub cutout: ByCull,
    pub dimmed: ByCull,
    pub added: ByCull,
}

/// The light of the pieces of the zones, over those that are there: as much of it as there is of the
/// zone.
pub struct Zones {
    pub solid: ByCull,
    pub cutout: ByCull,
}

pub struct Layouts {
    pub lights: BindGroupLayout,
    pub toward: BindGroupLayout,
    pub material: BindGroupLayout,
    pub frame: BindGroupLayout,
    pub layers: BindGroupLayout,
    /// Where the pieces are, for those that are drawn together. In the place of the layers: what has some
    /// is drawn alone, and they take all the lists that every card offers.
    pub places: BindGroupLayout,
    pub hidden: BindGroupLayout,
    pub tone: BindGroupLayout,
    pub outline: BindGroupLayout,
    pub reflection: BindGroupLayout,
}

/// What draws a model: one for those that are whole, and one for those in their pieces.
pub struct OfModel {
    /// The depth of the model alone, before it is lit: what is hidden then costs nothing.
    pub depth: ByCull,
    pub lit: Lit,
    pub map: RenderPipeline,
    pub map_with_holes: RenderPipeline,
    /// The marks of the pieces that are outlined: all of them, and what is seen of them. The
    /// constant of the blending says which mark.
    pub marked: ByCull,
    pub marked_seen: ByCull,
    /// The numbers of the pieces in a pixel.
    pub number: ByCull,
}

/// What draws a model in its pieces, made for the first one.
pub struct Broken {
    pub model: OfModel,
    pub cracks: RenderPipeline,
}

pub struct Pipelines {
    pub model: OfModel,
    pub background: RenderPipeline,
    /// The depth of the thing that is beside the model, once the background is there, then its
    /// light: as much of it as the constant of the blending says.
    pub beside_depth: RenderPipeline,
    pub beside: RenderPipeline,
    /// What the model hides of the light of the ground, then its shadow.
    pub hidden: RenderPipeline,
    pub ground: RenderPipeline,
    /// What hides the pieces in a pixel, and has no number.
    pub nobody: RenderPipeline,
    /// What is taken for a zone so far, over the light of the pieces.
    pub draft: RenderPipeline,
    pub reflection: RenderPipeline,
}

/// What puts a picture in the format of a texture.
pub struct Tones {
    pub tone: RenderPipeline,
    /// The same as `tone`, with the outline.
    pub outlined: RenderPipeline,
}

impl Layouts {
    pub fn new(device: &wgpu::Device) -> Self {
        let both = ShaderStages::VERTEX_FRAGMENT;
        let picture = |view_dimension| BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        let flat = picture(wgpu::TextureViewDimension::D2);
        let cube = picture(wgpu::TextureViewDimension::Cube);
        let slices = picture(wgpu::TextureViewDimension::D2Array);
        let smooth = BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let values = |moves| BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: moves,
            min_binding_size: None,
        };
        let numbers = BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let maps = BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let samples = BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: true,
        };
        // The only one that is read for each vertex: see `lacking` in `material.wgsl`.
        let words = BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Uint,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let compare = BindingType::Sampler(wgpu::SamplerBindingType::Comparison);
        let layout = |label, entries: &[BindingType]| {
            let entries: Vec<_> = (0_u32..)
                .zip(entries)
                .map(|(binding, &ty)| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: match ty {
                        BindingType::Buffer { .. } => both,
                        BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Uint,
                            ..
                        } => ShaderStages::VERTEX,
                        _ => ShaderStages::FRAGMENT,
                    },
                    ty,
                    count: None,
                })
                .collect();
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &entries,
            })
        };
        let mut material = vec![values(false)];
        material.extend([flat; ROLES]);
        material.extend([smooth; ROLES]);
        // See `layers.wgsl`.
        let mut layers = vec![slices; MOST_LAYERS];
        layers.extend([
            smooth,
            values(false),
            numbers,
            numbers,
            numbers,
            values(false),
        ]);
        Self {
            lights: layout(
                "lights",
                &[values(false), maps, compare, cube, smooth, numbers, words],
            ),
            toward: layout("toward", &[values(true), words, numbers]),
            material: layout("material", &material),
            frame: layout("frame", &[values(false), flat, flat]),
            layers: layout("layers", &layers),
            places: layout("places", &[numbers, numbers, numbers]),
            hidden: layout("hidden", &[flat]),
            tone: layout("tone", &[samples, values(false)]),
            outline: layout("outline", &[flat, values(false)]),
            reflection: layout("reflection", &[cube, smooth]),
        }
    }
}

/// How a pipeline treats the depth of what is already there. The nearest has the largest depth.
fn depth(compare: wgpu::CompareFunction, write: bool) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// The buffers of vertices that a pipeline reads.
#[derive(Clone, Copy)]
enum Reads {
    /// None: a triangle covers everything.
    Nothing,
    Model,
    /// The vertices, and the piece of each instance: the shader reads where it is.
    ModelByNumber,
    /// Where the pieces are. Their vertices are read by the shader itself.
    Places,
    /// The same as the last two, with how much of a zone there is.
    ModelOfZone,
    PlacesOfZone,
    /// Where the pieces are, and the corners of a draft.
    Draft,
    /// The same as `Model` and `ModelByNumber`, with what each corner has of its broken piece.
    ModelInPieces,
    CastersInPieces,
    /// Where the pieces are, and the lines of the cracks.
    Cracks,
}

/// How the pieces come to a pipeline: its groups, what the shader starts with, and what it reads.
#[derive(Clone, Copy)]
struct Start<'a> {
    groups: &'a [&'a BindGroupLayout],
    vertex: &'a str,
    reads: Reads,
}

/// What changes from a pipeline to another.
struct Recipe<'a> {
    label: &'a str,
    groups: &'a [&'a BindGroupLayout],
    shader: &'a wgpu::ShaderModule,
    vertex: &'a str,
    fragment: Option<&'a str>,
    reads: Reads,
    cull: Option<wgpu::Face>,
    depth: Option<wgpu::DepthStencilState>,
    samples: u32,
    target: Option<wgpu::ColorTargetState>,
    constants: &'a [(&'a str, f64)],
}

fn pipeline(device: &wgpu::Device, recipe: Recipe) -> RenderPipeline {
    let groups: Vec<_> = recipe.groups.iter().copied().map(Some).collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(recipe.label),
        bind_group_layouts: &groups,
        immediate_size: 0,
    });
    let vertices = wgpu::VertexBufferLayout {
        array_stride: (VERTEX_FLOATS * 4) as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRIBUTES,
    };
    let places = wgpu::VertexBufferLayout {
        array_stride: (PLACE_FLOATS * 4) as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &PLACE_ATTRIBUTES,
    };
    let casters = wgpu::VertexBufferLayout {
        array_stride: 4,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &CASTER_ATTRIBUTES,
    };
    let zones = wgpu::VertexBufferLayout {
        array_stride: 4,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ZONE_ATTRIBUTES,
    };
    let drafts = wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &DRAFT_ATTRIBUTES,
    };
    let broken = wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &BROKEN_ATTRIBUTES,
    };
    let cracks = wgpu::VertexBufferLayout {
        array_stride: 24,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &CRACK_ATTRIBUTES,
    };
    let buffers: &[Option<wgpu::VertexBufferLayout>] = match recipe.reads {
        Reads::Nothing => &[],
        Reads::Model => &[Some(vertices), Some(places)],
        Reads::ModelByNumber => &[Some(vertices), Some(casters)],
        Reads::Places => &[None, Some(places)],
        Reads::ModelOfZone => &[Some(vertices), Some(places), Some(zones)],
        Reads::PlacesOfZone => &[None, Some(places), Some(zones)],
        Reads::Draft => &[Some(drafts), Some(places)],
        Reads::ModelInPieces => &[Some(vertices), Some(places), Some(broken)],
        Reads::CastersInPieces => &[Some(vertices), Some(casters), Some(broken)],
        Reads::Cracks => &[Some(cracks), Some(places)],
    };
    let options = wgpu::PipelineCompilationOptions {
        constants: recipe.constants,
        ..Default::default()
    };
    let targets = [recipe.target];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(recipe.label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: recipe.shader,
            entry_point: Some(recipe.vertex),
            compilation_options: options.clone(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: match recipe.reads {
                Reads::Cracks => wgpu::PrimitiveTopology::LineList,
                _ => wgpu::PrimitiveTopology::TriangleList,
            },
            cull_mode: recipe.cull,
            ..Default::default()
        },
        depth_stencil: recipe.depth,
        multisample: wgpu::MultisampleState {
            count: recipe.samples,
            ..Default::default()
        },
        fragment: recipe.fragment.map(|entry| wgpu::FragmentState {
            module: recipe.shader,
            entry_point: Some(entry),
            compilation_options: options,
            targets: if targets[0].is_some() { &targets } else { &[] },
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn shader(device: &wgpu::Device, label: &str, source: &'static str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

/// What says which piece is in a pixel. The shader, what it starts with and the fragment are named.
fn numbered(
    device: &wgpu::Device,
    layouts: &Layouts,
    shader: &wgpu::ShaderModule,
    [label, vertex, fragment]: [&str; 3],
    reads: Reads,
    cull: Option<wgpu::Face>,
) -> RenderPipeline {
    pipeline(
        device,
        Recipe {
            label,
            groups: &[&layouts.lights, &layouts.material, &layouts.frame],
            shader,
            vertex,
            fragment: Some(fragment),
            reads,
            cull,
            depth: Some(depth(wgpu::CompareFunction::Greater, true)),
            samples: 1,
            target: Some(plain(NUMBER_FORMAT)),
            constants: &[],
        },
    )
}

fn plain(format: TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

fn light(blend: Option<wgpu::BlendState>) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format: LIGHT_FORMAT,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

impl Lit {
    /// `there` is for what is solid or cut out, and `clear` for what is seen through. Each fragment shader
    /// is named, in the order of the fields.
    fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        [there, clear]: [Start; 2],
        [solid, cutout, dimmed, added]: [&str; 4],
    ) -> Self {
        use wgpu::CompareFunction::{Greater, GreaterEqual};
        let lit = |start: Start, fragment, depth: wgpu::DepthStencilState, blend| {
            ByCull::new(|cull| {
                pipeline(
                    device,
                    Recipe {
                        label: fragment,
                        groups: start.groups,
                        shader,
                        vertex: start.vertex,
                        fragment: Some(fragment),
                        reads: start.reads,
                        cull,
                        depth: Some(depth.clone()),
                        samples: SAMPLES,
                        target: Some(light(blend)),
                        constants: &[],
                    },
                )
            })
        };
        Self {
            solid: lit(there, solid, depth(GreaterEqual, false), None),
            cutout: lit(there, cutout, depth(Greater, true), None),
            dimmed: lit(clear, dimmed, depth(Greater, false), Some(DIM)),
            added: lit(clear, added, depth(Greater, false), Some(ADD)),
        }
    }

    /// Those of the pieces that have layers. `by_faces` is for the layers that have to know the rank
    /// of each triangle: the pieces are then drawn without their indexes.
    pub fn layered(device: &wgpu::Device, layouts: &Layouts, by_faces: bool) -> Self {
        let (vertex, reads) = if by_faces {
            ("by_faces", Reads::Places)
        } else {
            ("under_layers", Reads::Model)
        };
        let start = Start {
            groups: &[
                &layouts.lights,
                &layouts.material,
                &layouts.frame,
                &layouts.layers,
            ],
            vertex,
            reads,
        };
        Self::new(
            device,
            &shader(device, "layers", LAYERS_SHADER),
            [start; 2],
            [
                "layered_solid",
                "layered_cutout",
                "layered_dimmed",
                "layered_added",
            ],
        )
    }
}

impl Zones {
    /// `by_faces` is as in [`Lit::layered`].
    pub fn new(device: &wgpu::Device, layouts: &Layouts, by_faces: bool) -> Self {
        let shader = shader(device, "zones", LAYERS_SHADER);
        let groups = [
            &layouts.lights,
            &layouts.material,
            &layouts.frame,
            &layouts.layers,
        ];
        let (vertex, reads) = if by_faces {
            ("zone_by_faces", Reads::PlacesOfZone)
        } else {
            ("zone", Reads::ModelOfZone)
        };
        let lit = |fragment| {
            ByCull::new(|cull| {
                pipeline(
                    device,
                    Recipe {
                        label: fragment,
                        groups: &groups,
                        shader: &shader,
                        vertex,
                        fragment: Some(fragment),
                        reads,
                        cull,
                        // At the very place of what is under it.
                        depth: Some(depth(wgpu::CompareFunction::GreaterEqual, false)),
                        samples: SAMPLES,
                        target: Some(light(Some(wgpu::BlendState::ALPHA_BLENDING))),
                        constants: &[],
                    },
                )
            })
        };
        Self {
            solid: lit("zone_solid"),
            cutout: lit("zone_cutout"),
        }
    }
}

/// What changes from a model that is whole to one in its pieces: the shaders, what they start with, and
/// what they read.
struct Way<'a> {
    model: &'a wgpu::ShaderModule,
    parts: &'a wgpu::ShaderModule,
    map: &'a wgpu::ShaderModule,
    start: Start<'a>,
    /// For the depth of what is solid, then the light of what is solid or cut out: the pieces of one mesh
    /// and one material are drawn together. The same as `start` when they never are.
    together: Start<'a>,
    pointed: &'a str,
    from_light: &'a str,
    /// As in [`Lit::new`].
    lit: [&'a str; 4],
    casters: Reads,
}

impl OfModel {
    fn new(device: &wgpu::Device, layouts: &Layouts, way: &Way) -> Self {
        use wgpu::CompareFunction::{Always, Greater, GreaterEqual, Less};
        let of_map = [&layouts.toward, &layouts.material];
        let marked = |label, compare| {
            ByCull::new(|cull| {
                pipeline(
                    device,
                    Recipe {
                        label,
                        groups: way.start.groups,
                        shader: way.parts,
                        vertex: way.start.vertex,
                        fragment: Some("marked"),
                        reads: way.start.reads,
                        cull,
                        depth: Some(depth(compare, false)),
                        samples: SAMPLES,
                        target: Some(wgpu::ColorTargetState {
                            blend: Some(MARK),
                            ..plain(MARK_FORMAT)
                        }),
                        constants: &[],
                    },
                )
            })
        };
        let map_pipeline = |label, fragment| {
            let state = wgpu::DepthStencilState {
                format: MAP_FORMAT,
                ..depth(Less, true)
            };
            pipeline(
                device,
                Recipe {
                    label,
                    groups: &of_map,
                    shader: way.map,
                    vertex: way.from_light,
                    fragment,
                    reads: way.casters,
                    cull: None,
                    depth: Some(state),
                    samples: 1,
                    target: None,
                    constants: &[],
                },
            )
        };
        Self {
            depth: ByCull::new(|cull| {
                pipeline(
                    device,
                    Recipe {
                        label: "depth",
                        groups: way.together.groups,
                        shader: way.model,
                        vertex: way.together.vertex,
                        fragment: None,
                        reads: way.together.reads,
                        cull,
                        depth: Some(depth(Greater, true)),
                        samples: SAMPLES,
                        target: None,
                        constants: &[],
                    },
                )
            }),
            lit: Lit::new(device, way.model, [way.together, way.start], way.lit),
            map: map_pipeline("depth map", None),
            map_with_holes: map_pipeline("depth map with holes", Some("holes")),
            marked: marked("marks", Always),
            marked_seen: marked("marks of what is seen", GreaterEqual),
            number: ByCull::new(|cull| {
                let names = ["number of a piece", way.pointed, "number_of"];
                numbered(device, layouts, way.parts, names, way.start.reads, cull)
            }),
        }
    }
}

impl Broken {
    pub fn new(device: &wgpu::Device, layouts: &Layouts) -> Self {
        let broken = shader(device, "broken", BROKEN_SHADER);
        let start = Start {
            groups: &[&layouts.lights, &layouts.material, &layouts.frame],
            vertex: "broken",
            reads: Reads::ModelInPieces,
        };
        let way = Way {
            model: &broken,
            parts: &broken,
            map: &shader(device, "depth map", DEPTH_SHADER),
            start,
            together: Start {
                groups: &[
                    &layouts.lights,
                    &layouts.material,
                    &layouts.frame,
                    &layouts.places,
                ],
                vertex: "broken_together",
                // What the corners have of their pieces is read from a list: see `broken.wgsl`.
                reads: Reads::ModelByNumber,
            },
            pointed: "broken_pointed",
            from_light: "broken_from_light",
            lit: [
                "broken_solid",
                "broken_cutout",
                "broken_dimmed",
                "broken_added",
            ],
            casters: Reads::CastersInPieces,
        };
        Self {
            model: OfModel::new(device, layouts, &way),
            cracks: pipeline(
                device,
                Recipe {
                    label: "cracks",
                    groups: &[&layouts.lights, &layouts.material, &layouts.frame],
                    shader: &broken,
                    vertex: "cracked",
                    fragment: Some("crack"),
                    reads: Reads::Cracks,
                    cull: None,
                    depth: Some(depth(wgpu::CompareFunction::GreaterEqual, false)),
                    samples: SAMPLES,
                    target: Some(light(Some(wgpu::BlendState::ALPHA_BLENDING))),
                    constants: &[],
                },
            ),
        }
    }
}

/// Over the whole picture, with no vertex.
fn whole(
    device: &wgpu::Device,
    label: &str,
    groups: &[&BindGroupLayout],
    shader: &wgpu::ShaderModule,
    fragment: &str,
    format: TextureFormat,
    constants: &[(&str, f64)],
) -> RenderPipeline {
    pipeline(
        device,
        Recipe {
            label,
            groups,
            shader,
            vertex: "whole",
            fragment: Some(fragment),
            reads: Reads::Nothing,
            cull: None,
            depth: None,
            samples: 1,
            target: Some(plain(format)),
            constants,
        },
    )
}

impl Tones {
    /// `target` is the format of the texture the picture is drawn in.
    pub fn new(device: &wgpu::Device, layouts: &Layouts, target: TextureFormat) -> Self {
        let tone = shader(device, "tone", TONE_SHADER);
        let outline = shader(device, "outline", OUTLINE_SHADER);
        let encodes = f64::from(u8::from(target != target.remove_srgb_suffix()));
        Self {
            tone: whole(
                device,
                "tone",
                &[&layouts.tone],
                &tone,
                "picture",
                target,
                &[("encodes", encodes)],
            ),
            outlined: whole(
                device,
                "outlined",
                &[&layouts.tone, &layouts.outline],
                &outline,
                "outlined",
                target,
                &[("encodes", encodes)],
            ),
        }
    }
}

impl Pipelines {
    pub fn new(device: &wgpu::Device, layouts: &Layouts) -> Self {
        use wgpu::CompareFunction::{Greater, GreaterEqual};
        let shader = |label, source| shader(device, label, source);
        let model = shader("model", MODEL_SHADER);
        let map = shader("depth map", DEPTH_SHADER);
        let parts = shader("parts", PARTS_SHADER);
        let ground = shader("ground", GROUND_SHADER);
        let reflection = shader("reflection", REFLECTION_SHADER);

        let of_model = [&layouts.lights, &layouts.material, &layouts.frame];
        let beside = |label, fragment, depth, target| {
            pipeline(
                device,
                Recipe {
                    label,
                    groups: &of_model,
                    shader: &model,
                    vertex: "model",
                    fragment: Some(fragment),
                    reads: Reads::Model,
                    cull: Some(wgpu::Face::Back),
                    depth: Some(depth),
                    samples: SAMPLES,
                    target: Some(target),
                    constants: &[],
                },
            )
        };
        let whole = |label, groups, shader, fragment, format| {
            whole(device, label, groups, shader, fragment, format, &[])
        };
        Self {
            model: OfModel::new(
                device,
                layouts,
                &Way {
                    model: &model,
                    parts: &parts,
                    map: &map,
                    start: Start {
                        groups: &of_model,
                        vertex: "model",
                        reads: Reads::Model,
                    },
                    together: Start {
                        groups: &[
                            &layouts.lights,
                            &layouts.material,
                            &layouts.frame,
                            &layouts.places,
                        ],
                        vertex: "together",
                        reads: Reads::ModelByNumber,
                    },
                    pointed: "pointed",
                    from_light: "from_light",
                    lit: ["solid", "cutout", "dimmed", "added"],
                    casters: Reads::ModelByNumber,
                },
            ),
            background: pipeline(
                device,
                Recipe {
                    label: "background",
                    groups: &of_model,
                    shader: &model,
                    vertex: "behind",
                    fragment: Some("background"),
                    reads: Reads::Nothing,
                    cull: None,
                    depth: Some(depth(GreaterEqual, false)),
                    samples: SAMPLES,
                    target: Some(light(None)),
                    constants: &[],
                },
            ),
            beside_depth: beside(
                "depth of what is beside",
                "nothing",
                depth(Greater, true),
                wgpu::ColorTargetState {
                    write_mask: wgpu::ColorWrites::empty(),
                    ..light(None)
                },
            ),
            beside: beside(
                "what is beside",
                "solid",
                depth(GreaterEqual, false),
                light(Some(SHARE)),
            ),
            hidden: whole(
                "hidden",
                &[&layouts.lights],
                &ground,
                "hidden",
                LIGHT_FORMAT,
            ),
            ground: whole(
                "ground",
                &[&layouts.lights, &layouts.hidden],
                &ground,
                "ground",
                GROUND_FORMAT,
            ),
            nobody: numbered(
                device,
                layouts,
                &parts,
                ["no piece", "pointed", "nobody"],
                Reads::Model,
                Some(wgpu::Face::Back),
            ),
            draft: pipeline(
                device,
                Recipe {
                    label: "draft",
                    groups: &of_model,
                    shader: &parts,
                    vertex: "drafted",
                    fragment: Some("draft"),
                    reads: Reads::Draft,
                    cull: None,
                    // At the very place of what is under it.
                    depth: Some(depth(GreaterEqual, false)),
                    samples: SAMPLES,
                    target: Some(light(Some(wgpu::BlendState::ALPHA_BLENDING))),
                    constants: &[],
                },
            ),
            reflection: whole(
                "reflection",
                &[&layouts.reflection],
                &reflection,
                "reflection",
                STUDIO_FORMAT,
            ),
        }
    }
}

/// The colour that is there is multiplied by the one that comes, and what hides the background adds
/// up.
const DIM: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::Src,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent::OVER,
};

const ADD: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

/// As much of the colour that comes as the constant says, and the rest of the one that is there.
const SHARE: wgpu::BlendState = {
    let share = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::OneMinusConstant,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState {
        color: share,
        alpha: share,
    }
};

/// The constant is added to what is there.
const MARK: wgpu::BlendState = {
    let mark = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState {
        color: mark,
        alpha: mark,
    }
};

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::naga;

    /// Without a device, so that a mistake is found before anything is drawn.
    #[test]
    fn the_shaders_are_right() {
        for (name, source) in [
            ("model", MODEL_SHADER),
            ("parts", PARTS_SHADER),
            ("broken", BROKEN_SHADER),
            ("layers", LAYERS_SHADER),
            ("ground", GROUND_SHADER),
            ("depth", DEPTH_SHADER),
            ("tone", TONE_SHADER),
            ("outline", OUTLINE_SHADER),
            ("reflection", REFLECTION_SHADER),
        ] {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
            let mut validator = naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            );
            if let Err(error) = validator.validate(&module) {
                panic!("{name}: {}", error.emit_to_string(source));
            }
        }
    }
}
