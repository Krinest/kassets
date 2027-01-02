//! The layers of the pieces on the graphics card: `layers.wgsl` draws them, with pipelines of their
//! own. A model without a layer has none of this.
//!
//! What a layer reads is one texture of several slices. A device that is only asked for what every
//! card has gives 16 textures to a shader: the light and the material take 11, and what is left is one
//! for each layer. So the pictures of one texture have the size of the largest of them, and those of
//! two layers have nothing in common.

use std::sync::{Arc, Mutex, PoisonError};

use bytemuck::{Pod, Zeroable, bytes_of};
use kassets_core::Role;
use kassets_core::changes::{LayerLook, MOST_LAYERS, Mask, Share, TextureFile, Worn};
use kassets_core::masks;
use kassets_core::model::Wrap;
use wgpu::util::DeviceExt;

use crate::gpu::{with_memory, with_support};
use crate::near::Near;
use crate::pipelines::{Lit, Zones};
use crate::pixels::{self, Kind, Pixels};
use crate::prepared::channel;
use crate::renderer::Common;
use crate::scene::{Shape, ball, bind};
use crate::wardrobe::Cloth;
use crate::{Error, Scene};

/// How far the patches are from each other, in reaches: see `docs/masks.md`.
const PATCH: f32 = 3.0;

/// What a texture has for a layer, in the bits of the shader.
const COLOR: usize = 0;
const ROUGHNESS: usize = 1;
const NORMAL: usize = 2;
const METAL: usize = 3;
const OCCLUSION: usize = 4;
const ROLES: [Role; 5] = [
    Role::Colour,
    Role::Roughness,
    Role::Normal,
    Role::Metallic,
    Role::Occlusion,
];

/// The pictures of the texture of a layer, by the ranks above, each with the channel of a number.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Set([Option<(TextureFile, usize)>; ROLES.len()]);

impl Set {
    /// None when nothing of the texture is drawn.
    pub fn of(worn: &Worn) -> Option<Self> {
        let set = ROLES.map(|role| {
            let (file, from) = worn.map(role)?;
            Some((file.clone(), channel(from) as usize))
        });
        set.iter().any(Option::is_some).then_some(Self(set))
    }

    /// Each file once.
    pub fn files(&self) -> Vec<&TextureFile> {
        let mut files: Vec<_> = self.0.iter().flatten().map(|(file, _)| file).collect();
        files.sort_unstable();
        files.dedup();
        files
    }

    fn has(&self) -> u32 {
        let there = (0..).zip(&self.0).filter(|(_, map)| map.is_some());
        there.map(|(role, _): (u32, _)| 1_u32 << role).sum()
    }

    /// Where the colour and the roughness are, the normal and the metal, then the occlusion.
    fn slices(&self) -> [Option<usize>; 3] {
        let mut count = 0;
        [&[COLOR, ROUGHNESS][..], &[NORMAL, METAL], &[OCCLUSION]].map(|roles| {
            let is_there = roles.iter().any(|role| self.0[*role].is_some());
            is_there.then(|| {
                count += 1;
                count - 1
            })
        })
    }

    /// How many slices it takes.
    pub fn count(&self) -> usize {
        self.slices().iter().flatten().count()
    }
}

/// The slices of a [`Set`], filled with one file after the other.
pub(crate) struct Slices<'a> {
    set: &'a Set,
    size: (u32, u32),
    pixels: Vec<Vec<u8>>,
}

impl<'a> Slices<'a> {
    pub fn new(set: &'a Set, size: (u32, u32)) -> Self {
        let bytes = size.0 as usize * size.1 as usize * 4;
        Self {
            set,
            size,
            pixels: vec![vec![255; bytes]; set.count()],
        }
    }

    /// Puts a file where it is used. None once it is not wanted any more.
    pub fn put(
        &mut self,
        file: &TextureFile,
        mut rgba: Vec<u8>,
        size: (u32, u32),
        still_wanted: &dyn Fn() -> bool,
    ) -> Option<()> {
        if size != self.size {
            rgba = pixels::enlarged(&rgba, size, self.size, still_wanted)?;
        }
        let from = rgba.as_chunks::<4>().0;
        let slices = self.set.slices();
        for (role, map) in self.set.0.iter().enumerate() {
            let Some((_, channel)) = map.as_ref().filter(|(own, _)| own == file) else {
                continue;
            };
            let slice = match role {
                COLOR | ROUGHNESS => slices[0],
                NORMAL | METAL => slices[1],
                _ => slices[2],
            };
            let into = &mut self.pixels[slice.expect("it is there for this role")];
            let pairs = into.as_chunks_mut::<4>().0.iter_mut().zip(from);
            match role {
                COLOR | NORMAL => pairs.for_each(|(to, from)| to[..3].copy_from_slice(&from[..3])),
                _ => pairs.for_each(|(to, from)| to[3] = from[*channel]),
            }
        }
        Some(())
    }

    /// With their smaller levels. All are sent as colours: a card gives only one kind to a texture.
    pub fn made(self, still_wanted: &dyn Fn() -> bool) -> Option<Vec<Pixels>> {
        let (width, height) = self.size;
        let colors = self.set.slices()[0];
        let slices = self.pixels.into_iter().enumerate();
        let made = slices.map(|(slice, rgba)| {
            let is_color = colors == Some(slice);
            let kind = if is_color { Kind::Color } else { Kind::Plain };
            let pixels = Pixels::made_while(width, height, rgba, kind, still_wanted)?;
            Some(if is_color {
                pixels
            } else {
                pixels.into_colors()
            })
        });
        made.collect()
    }
}

/// The same as `Layer` in `layers.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct LayerValues {
    tint: [f32; 4],
    roughness: f32,
    metallic: f32,
    pattern: f32,
    strength: f32,
    mask: u32,
    lightness: f32,
    has: u32,
    bumps: u32,
    hollows: u32,
    unused: [u32; 3],
}

/// The same as `Stack` in `layers.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct StackValues {
    count: u32,
    is_near: u32,
    patches: f32,
    unused: u32,
    layers: [LayerValues; MOST_LAYERS],
}

/// A layer that can be drawn, with the pictures it reads.
pub(crate) type Drawn = (LayerLook, Option<(Set, Arc<Cloth>)>);

/// Whether its mask needs to know the edges.
pub(crate) fn is_near(layer: &LayerLook) -> bool {
    matches!(layer.mask, Mask::Edges | Mask::Hollows)
}

fn values((layer, texture): &Drawn) -> LayerValues {
    let look = &layer.look;
    let slices = texture.as_ref().map(|(set, _)| set.slices());
    let slice = |index: usize| slices.and_then(|slices| slices[index]).unwrap_or(0) as u32;
    let color = texture.as_ref().filter(|(set, _)| set.0[COLOR].is_some());
    let number = |share: Option<Share>| share.map_or(-1.0, |it| it.get());
    LayerValues {
        tint: look.tint.map_or([0.0; 4], |tint| {
            let color = tint.linear();
            color.extend(1.0).to_array()
        }),
        roughness: number(look.roughness),
        metallic: number(look.metallic),
        pattern: look.pattern.map_or(0.0, |length| length.get()),
        strength: layer.strength.get(),
        mask: match layer.mask {
            Mask::Everywhere => 0,
            Mask::Edges => 1,
            Mask::Hollows => 2,
            Mask::FromAbove => 3,
            Mask::Patches => 4,
            Mask::NotKnown => unreachable!("such a layer is not drawn"),
        },
        lightness: color.map_or(0.0, |(_, cloth)| cloth.lightness),
        has: texture.as_ref().map_or(0, |(set, _)| set.has()),
        bumps: slice(1),
        hollows: slice(2),
        unused: [0; 3],
    }
}

/// Some layers as the shader reads them, for all the pieces that have the same.
pub(crate) struct Stack {
    /// What the buffer holds.
    values: Mutex<StackValues>,
    buffer: wgpu::Buffer,
    pub cloths: Vec<Option<Arc<Cloth>>>,
}

impl Stack {
    pub fn new(common: &Common, scene: &Scene, layers: &[Drawn]) -> Result<Self, Error> {
        let values = StackValues::of(scene, layers);
        let device = &common.device;
        let buffer = with_memory(device, || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("layers"),
                contents: bytes_of(&values),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        })?;
        Ok(Self {
            values: Mutex::new(values),
            buffer,
            cloths: cloths(layers).map(|cloth| cloth.cloned()).collect(),
        })
    }

    /// Whether [`Self::put`] is enough for these: they read the same pictures, the same way.
    pub fn fits(&self, layers: &[Drawn]) -> bool {
        let holds = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        let same = |(own, other): (&Option<Arc<Cloth>>, Option<&Arc<Cloth>>)| match (own, other) {
            (None, None) => true,
            (Some(own), Some(other)) => Arc::ptr_eq(own, other),
            _ => false,
        };
        self.cloths.len() == layers.len()
            && self.cloths.iter().zip(cloths(layers)).all(same)
            && (holds.is_near != 0) == layers.iter().any(|(layer, _)| is_near(layer))
    }

    /// Changes them for all that have them: a slider that moves asks for no more. Whether they are not
    /// what they were.
    pub fn put(&self, scene: &Scene, layers: &[Drawn]) -> bool {
        let values = StackValues::of(scene, layers);
        let mut holds = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        if *holds == values {
            return false;
        }
        *holds = values;
        scene.queue.write_buffer(&self.buffer, 0, bytes_of(&values));
        true
    }
}

fn cloths(layers: &[Drawn]) -> impl Iterator<Item = Option<&Arc<Cloth>>> {
    let textures = layers.iter().map(|(_, texture)| texture.as_ref());
    textures.map(|texture| texture.map(|(_, cloth)| cloth))
}

impl StackValues {
    fn of(scene: &Scene, layers: &[Drawn]) -> Self {
        let mut all = [LayerValues::default(); MOST_LAYERS];
        for (own, layer) in all.iter_mut().zip(layers) {
            *own = values(layer);
        }
        Self {
            count: layers.len() as u32,
            is_near: u32::from(layers.iter().any(|(layer, _)| is_near(layer))),
            // Of the model as it is made: they do not change with a moment of a movement.
            patches: masks::reach_of(ball(scene.bounds.as_ref()).1 * 2.0) * PATCH,
            unused: 0,
            layers: all,
        }
    }
}

/// What a piece with layers is drawn with.
pub(crate) struct Layered {
    pub stack: Arc<Stack>,
    pub lit: Arc<Lit>,
    /// The one of the piece, when the masks need the rank of its triangles: it is then drawn without
    /// its indexes.
    pub shape: Option<usize>,
    pub group: wgpu::BindGroup,
}

impl Layered {
    /// `near` comes with a shape: see [`Self::shape`].
    pub fn new(
        common: &Common,
        stack: Arc<Stack>,
        near: Option<(usize, &Shape, &Near)>,
    ) -> Result<Self, String> {
        let kit = common.kit()?;
        let lit = match near {
            Some(_) => common.by_faces()?,
            None => &kit.lit,
        };
        let nothing = [&kit.nothing; 3];
        let [edges, vertices, triangles] = near.map_or(nothing, |(_, shape, near)| {
            [&near.buffer, &shape.room.vertices, &shape.room.triangles]
        });
        // The room is read whole: where the shape starts in it.
        let firsts = near.map_or([0; 4], |(_, shape, _)| {
            [shape.first_vertex, shape.first_index, 0, 0]
        });
        let texture = |index: usize| {
            let cloth = stack.cloths.get(index).and_then(Option::as_ref);
            wgpu::BindingResource::TextureView(cloth.map_or(&kit.white, |cloth| &cloth.view))
        };
        let mut resources: Vec<_> = (0..MOST_LAYERS).map(texture).collect();
        let sampler = common.samplers.get([Wrap::Repeat; 2]);
        resources.push(wgpu::BindingResource::Sampler(sampler));
        let device = &common.device;
        let firsts = with_memory(device, || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("firsts"),
                contents: bytes_of(&firsts),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        let firsts = firsts.map_err(|error| error.to_string())?;
        let buffers = [&stack.buffer, edges, vertices, triangles, &firsts];
        resources.extend(buffers.map(|buffer| buffer.as_entire_binding()));
        let group = with_memory(device, || {
            bind(device, "layers", &common.layouts.layers, resources)
        });
        let group = group.map_err(|error| error.to_string())?;
        Ok(Self {
            lit: lit.clone(),
            shape: near.map(|(index, ..)| index),
            group,
            stack,
        })
    }
}

/// What all the layers need, whatever the model.
pub(crate) struct Kit {
    lit: Arc<Lit>,
    /// In place of the pictures and of the buffers that a stack does not have.
    white: wgpu::TextureView,
    nothing: wgpu::Buffer,
}

impl Common {
    /// Made the first time, in seconds: away from the window, which asks whether it is there.
    pub fn kit(&self) -> Result<&Kit, String> {
        let make = || {
            let device = &self.device;
            let made = with_support(device, || {
                let white = device.create_texture_with_data(
                    &self.queue,
                    &wgpu::TextureDescriptor {
                        label: Some("no texture"),
                        size: wgpu::Extent3d::default(),
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &[255; 4],
                );
                Kit {
                    lit: Arc::new(Lit::layered(device, &self.layouts, false)),
                    white: white.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2Array),
                        ..Default::default()
                    }),
                    nothing: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("no triangle"),
                        size: 16,
                        usage: wgpu::BufferUsages::STORAGE,
                        mapped_at_creation: false,
                    }),
                }
            });
            made.map_err(|error| error.to_string())
        };
        self.kit.get_or_init(make).as_ref().map_err(Clone::clone)
    }

    /// The same for the layers on the edges and in the hollows.
    pub fn by_faces(&self) -> Result<&Arc<Lit>, String> {
        let make = || {
            let device = &self.device;
            let made = with_support(device, || Lit::layered(device, &self.layouts, true));
            made.map(Arc::new).map_err(|error| error.to_string())
        };
        self.by_faces
            .get_or_init(make)
            .as_ref()
            .map_err(Clone::clone)
    }

    /// What draws the zones, with their layers or without any. `by_faces` is for those that have layers
    /// on the edges or in the hollows. The first time is as long as for the two others.
    pub fn zones(&self, by_faces: bool) -> Result<&Zones, String> {
        let make = || {
            let device = &self.device;
            let made = with_support(device, || Zones::new(device, &self.layouts, by_faces));
            made.map_err(|error| error.to_string())
        };
        self.zones[usize::from(by_faces)]
            .get_or_init(make)
            .as_ref()
            .map_err(Clone::clone)
    }
}
