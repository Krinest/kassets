//! Which piece of a model is at a point of its picture, and the outline of those that are chosen.
//!
//! The card says what is at a point: it draws the pixel that is asked about, with the faces and
//! the holes of the picture, and is read some images later. Nothing is kept for it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use bytemuck::bytes_of;
use kassets_core::glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

use crate::broken::{Numbers, number_of};
use crate::gpu::with_memory;
use crate::lighting::frame_group;
use crate::offscreen::extent;
use crate::pipelines::{Cull, MARK_FORMAT, NUMBER_FORMAT};
use crate::prepared::LookKind;
use crate::renderer::{Common, FrameValues, bind_frame, depth, put, view_projection};
use crate::scene::{Piece, Scene, bind};
use crate::{DEPTH_FORMAT, Error, PieceKey, Renderer, Request, SAMPLES};

/// The samples along a side of the pixel that is asked about: a wire thinner than it is found too.
/// The same as in `parts.wgsl`.
const FINER: usize = 5;
/// How much wider than that pixel the pieces are looked for in: see [`is_away`].
const WIDER: f32 = 2.0;
/// How far an outline goes, in pixels of the interface. The sum of those of `outline.wgsl`.
const REACH: f32 = 3.0;
/// The pixels of the picture in one of the interface that an outline follows.
const SCALES: [f32; 2] = [0.5, 4.0];

/// What is outlined in an image of a window. It is no part of a [`Request`]: the picture of a model
/// has no outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// They have one outline around them all, fainter where something is before them. What the
    /// changes hide has none.
    pub chosen: Marked,
    /// What is under the pointer: the same, thinner, and what the changes hide has one too, where
    /// it was.
    pub pointed: Marked,
    /// The pixels of the picture in one of the interface.
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Marked {
    /// Those the model does not have are left out.
    pub pieces: Vec<PieceKey>,
    /// How much of the outline is there, from 0 to 1.
    pub shown: f32,
}

impl Default for Outline {
    /// None.
    fn default() -> Self {
        Self {
            chosen: Marked::default(),
            pointed: Marked::default(),
            scale: 1.0,
        }
    }
}

impl Default for Marked {
    fn default() -> Self {
        Self {
            pieces: Vec::new(),
            shown: 1.0,
        }
    }
}

impl Marked {
    pub(crate) fn is_seen(&self) -> bool {
        self.shown > 0.0 && !self.pieces.is_empty()
    }
}

/// A question to the card, from [`Renderer::ask`]. Dropped, it is given up.
pub struct Question {
    /// Without the piece until it is known.
    asked: Answer,
    /// None when there was nothing to ask.
    reading: Option<Reading>,
    /// The triangles the card was asked for.
    #[cfg(test)]
    triangles: usize,
}

struct Reading {
    device: wgpu::Device,
    buffer: wgpu::Buffer,
    told: Receiver<Result<(), wgpu::BufferAsyncError>>,
    /// The pieces that may be there, by their number, with what says which one of a broken part is seen.
    pieces: Vec<(u32, PieceKey, Option<Numbers>)>,
}

/// What was at a point, and all that was asked: the camera or the model may have changed since.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    /// The [`Scene::id`] of the model.
    pub model: u64,
    pub request: Request,
    pub at: [f32; 2],
    /// None for the background, the ground and what is beside the model.
    pub piece: Option<PieceKey>,
    /// Of a part that is [in its pieces](crate::Prepared::with_pieces), the number of the one that is there:
    /// its place among those of [`InPieces::broken`](crate::InPieces::broken).
    pub broken: Option<u32>,
}

impl Question {
    /// The answer, once. None as long as the card has not given it: it is never waited for.
    ///
    /// A lost device must not be asked: wgpu panics.
    pub fn answer(&self) -> Option<Result<Answer, Error>> {
        let Some(reading) = &self.reading else {
            return Some(Ok(self.asked));
        };
        let failed = |error: &dyn std::fmt::Display| Some(Err(Error::Read(error.to_string())));
        if let Err(error) = reading.device.poll(wgpu::PollType::Poll) {
            return failed(&error);
        }
        match reading.told.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(error) => failed(&error),
            Ok(Err(error)) => failed(&error),
            Ok(Ok(())) => match reading.buffer.get_mapped_range(..) {
                Ok(mapped) => {
                    let there = reading.piece(&mapped);
                    Some(Ok(Answer {
                        piece: there.map(|(piece, _)| piece),
                        broken: there.and_then(|(_, broken)| broken),
                        ..self.asked
                    }))
                }
                Err(error) => failed(&error),
            },
        }
    }
}

impl Reading {
    fn piece(&self, mapped: &[u8]) -> Option<(PieceKey, Option<u32>)> {
        let rows = mapped.chunks(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let samples = rows.flat_map(|row| row[..FINER * 8].as_chunks::<4>().0.as_chunks::<2>().0);
        let samples: Vec<[u32; 2]> = samples.map(|it| it.map(u32::from_le_bytes)).collect();
        let numbers: Vec<u32> = samples.iter().map(|[number, _]| *number).collect();
        let number = seen(&numbers)?;
        let mut pieces = self.pieces.iter();
        let (_, key, broken) = pieces.find(|(index, ..)| index + 1 == number)?;
        let broken = broken.as_ref().and_then(|broken| {
            // Among the samples of that one alone, from 1 too.
            let own = samples.iter().map(|[of, corner]| {
                let there = number_of(broken, *corner).filter(|_| *of == number);
                there.map_or(0, |there| there + 1)
            });
            let own: Vec<u32> = own.collect();
            seen(&own).map(|there| there - 1)
        });
        Some((*key, broken))
    }
}

/// What a pixel shows: what is in its middle, else what takes the most of it. 0 is nothing.
fn seen(numbers: &[u32]) -> Option<u32> {
    let there = |number: &u32| *number != 0;
    let middle = Some(numbers[numbers.len() / 2]).filter(there);
    middle.or_else(|| {
        let count = |number: &u32| numbers.iter().filter(|other| *other == number).count();
        let others = numbers.iter().copied().filter(there);
        others.max_by_key(|number| (count(number), *number))
    })
}

impl Renderer {
    /// Asks which piece is seen at a point of the picture, in its pixels from its upper left
    /// corner. The hole of a texture gives what is behind it, and glass is taken itself.
    ///
    /// Neither this nor the answer waits for the card, which draws one pixel with the pieces that
    /// may be there. A window has one question on its way at most: what is under a pointer that
    /// moved since is asked once it is answered.
    pub fn ask(&self, scene: &Scene, request: &Request, at: [f32; 2]) -> Result<Question, Error> {
        let mut question = Question {
            asked: Answer {
                model: scene.id,
                request: *request,
                at,
                piece: None,
                broken: None,
            },
            reading: None,
            #[cfg(test)]
            triangles: 0,
        };
        let size = [request.width as f32, request.height as f32];
        if (0..2).any(|axis| !(0.0..size[axis]).contains(&at[axis])) {
            return Ok(question);
        }
        // As in the picture that is asked about.
        scene.break_up(request.breaking);
        let beside = request.beside.filter(|beside| beside.shown > 0.0);
        let beside = beside.filter(|beside| self.has_beside(beside));
        let beside = beside.and(self.beside.as_ref()).map(|there| &there.scene);
        let to_pixel = around_pixel(at, size) * view_projection(request, scene, beside);
        let pieces = scene.in_order().filter(|piece| {
            scene.triangles(piece) > 0 && !is_away(&scene.corners(piece), &to_pixel, WIDER)
        });
        let pieces: Vec<&Piece> = pieces.collect();
        if pieces.is_empty() {
            return Ok(question);
        }
        #[cfg(test)]
        {
            question.triangles = pieces.iter().map(|piece| scene.triangles(piece)).sum();
        }
        let device = &self.common.device;
        let reading = with_memory(device, || {
            self.common
                .number(scene, beside, &pieces, request, &to_pixel)
        })?;
        question.reading = Some(reading);
        Ok(question)
    }
}

impl Common {
    /// Has the card draw the numbers of those pieces in one pixel, and give them back.
    fn number(
        &self,
        scene: &Scene,
        beside: Option<&Scene>,
        pieces: &[&Piece],
        request: &Request,
        to_pixel: &Mat4,
    ) -> Reading {
        let device = &self.device;
        // Its own: the one of the scene is for the pictures.
        let frame = FrameValues::of_pieces(to_pixel, request, scene.breaking().apart);
        let frame = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("frame of a point"),
            contents: bytes_of(&frame),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let ground = &scene.lighting.ground;
        let frame = frame_group(self, &frame, [ground, ground]);
        let side = FINER as u32;
        let texture = |format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("point"),
                size: extent(side, side),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let numbers = texture(NUMBER_FORMAT, wgpu::TextureUsages::COPY_SRC);
        let depths = texture(DEPTH_FORMAT, wgpu::TextureUsages::empty());
        let row = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("point"),
            size: u64::from(row * side),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("point"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &numbers.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(depth(
                &depths.create_view(&Default::default()),
                wgpu::LoadOp::Clear(0.0),
                wgpu::StoreOp::Discard,
            )),
            ..Default::default()
        });
        bind_frame(&mut pass, scene, &frame);
        let kind_of = |piece: &Piece| scene.materials[piece.material].kind;
        let pipelines = scene.pipelines(self);
        let number = |pass: &mut wgpu::RenderPass, piece: &Piece| {
            pass.set_pipeline(pipelines.number.get(scene.cull(piece)));
            put(pass, scene, piece);
        };
        // The first that is drawn is kept where two are as near: in the picture it is the last of
        // the solid ones, before all that is cut out, then what is seen through. Their order is that of the
        // picture: see `Scene::put_in_order`.
        let solid = pieces.iter().rev();
        for piece in solid.filter(|piece| kind_of(piece) == LookKind::Opaque) {
            number(&mut pass, piece);
        }
        if let Some(other) = beside {
            pass.set_pipeline(&self.pipelines.nobody);
            for piece in &other.pieces {
                put(&mut pass, other, piece);
            }
        }
        for kind in [LookKind::Cutout, LookKind::Clear] {
            for piece in pieces.iter().filter(|piece| kind_of(piece) == kind) {
                number(&mut pass, piece);
            }
        }
        drop(pass);
        encoder.copy_texture_to_buffer(
            numbers.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            extent(side, side),
        );
        self.queue.submit([encoder.finish()]);
        let (sender, told) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            // Nobody listens to a question that was given up.
            let _ = sender.send(result);
        });
        Reading {
            device: device.clone(),
            buffer,
            told,
            pieces: pieces
                .iter()
                .map(|piece| (piece.index, piece.key, scene.numbers(piece)))
                .collect(),
        }
    }
}

/// From the picture to the pixel that holds a point.
fn around_pixel(at: [f32; 2], [width, height]: [f32; 2]) -> Mat4 {
    let x = (at[0].floor() + 0.5) * 2.0 - width;
    let y = height - (at[1].floor() + 0.5) * 2.0;
    Mat4::from_cols(
        Vec4::X * width,
        Vec4::Y * height,
        Vec4::Z,
        Vec4::new(-x, -y, 0.0, 1.0),
    )
}

/// Whether a box is outside of what is looked at. One that is not sure is not: what is seen is taken for
/// `wider` than it is, by more than what the rounding moves.
pub(crate) fn is_away(corners: &[Vec3; 8], view: &Mat4, wider: f32) -> bool {
    let corners = corners.map(|corner| *view * corner.extend(1.0));
    let all = |is_out: &dyn Fn(&Vec4) -> bool| corners.iter().all(is_out);
    // Behind the eye.
    all(&|at| at.w <= 0.0)
        || all(&|at| at.x > at.w * wider)
        || all(&|at| at.x < at.w * -wider)
        || all(&|at| at.y > at.w * wider)
        || all(&|at| at.y < at.w * -wider)
}

/// Where the marks of what is outlined are drawn.
pub(crate) struct Marks {
    samples: wgpu::TextureView,
    view: wgpu::TextureView,
    values: wgpu::Buffer,
    pub group: wgpu::BindGroup,
}

/// The pieces that are outlined in a picture, and where.
pub(crate) struct Outlined<'a> {
    pub chosen: Vec<&'a Piece>,
    pointed: Vec<&'a Piece>,
    /// The first pixel that may change and the one after the last, along each side.
    pub place: [Range<u32>; 2],
}

impl Marks {
    pub fn new(common: &Common, (width, height): (u32, u32)) -> Self {
        let device = &common.device;
        let texture = |label, sample_count, usage| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(width, height),
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: MARK_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let samples = texture("samples of marks", SAMPLES, wgpu::TextureUsages::empty());
        let view = texture("marks", 1, wgpu::TextureUsages::TEXTURE_BINDING);
        let values = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("outline"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let resources = vec![
            wgpu::BindingResource::TextureView(&view),
            values.as_entire_binding(),
        ];
        let group = bind(device, "outline", &common.layouts.outline, resources);
        Self {
            samples,
            view,
            values,
            group,
        }
    }

    /// Marks each piece twice: all of it, then what the depth of the picture leaves of it.
    pub fn draw(
        &self,
        common: &Common,
        encoder: &mut wgpu::CommandEncoder,
        (scene, frame): (&Scene, &wgpu::BindGroup),
        depths: &wgpu::TextureView,
        (outline, outlined): (&Outline, &Outlined),
    ) {
        let shown = |marked: &Marked, pieces: &[&Piece]| match pieces {
            [] => 0.0,
            _ => marked.shown.clamp(0.0, 1.0),
        };
        let values = [
            outline.scale(),
            shown(&outline.chosen, &outlined.chosen),
            shown(&outline.pointed, &outlined.pointed),
            0.0,
        ];
        common
            .queue
            .write_buffer(&self.values, 0, bytes_of(&values));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("marks"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.samples,
                depth_slice: None,
                resolve_target: Some(&self.view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(depth(
                depths,
                wgpu::LoadOp::Load,
                wgpu::StoreOp::Discard,
            )),
            ..Default::default()
        });
        bind_frame(&mut pass, scene, frame);
        let pipelines = scene.pipelines(common);
        let (r, g, b, a) = (1.0, 1.0, 1.0, 1.0);
        let none = wgpu::Color::TRANSPARENT;
        for (pieces, pipelines, mark) in [
            (
                &outlined.chosen,
                &pipelines.marked,
                wgpu::Color { r, ..none },
            ),
            (
                &outlined.chosen,
                &pipelines.marked_seen,
                wgpu::Color { g, ..none },
            ),
            (
                &outlined.pointed,
                &pipelines.marked,
                wgpu::Color { b, ..none },
            ),
            (
                &outlined.pointed,
                &pipelines.marked_seen,
                wgpu::Color { a, ..none },
            ),
        ] {
            pass.set_blend_constant(mark);
            for piece in pieces {
                pass.set_pipeline(pipelines.get(scene.cull(piece)));
                put(&mut pass, scene, piece);
            }
        }
    }
}

impl Outline {
    pub(crate) fn is_seen(&self) -> bool {
        self.chosen.is_seen() || self.pointed.is_seen()
    }

    fn scale(&self) -> f32 {
        let [least, most] = SCALES;
        self.scale.clamp(least, most)
    }
}

impl Scene {
    /// What to leave out of a piece: a surface seen from its back is not there, unless its material
    /// says otherwise.
    pub(crate) fn cull(&self, piece: &Piece) -> Cull {
        if self.materials[piece.material].double_sided {
            Cull::Nothing
        } else {
            piece.hidden(false)
        }
    }

    /// The pieces to outline in a picture of this size. None when nothing of them is near it.
    pub(crate) fn outlined(
        &self,
        outline: &Outline,
        view: &Mat4,
        (width, height): (u32, u32),
    ) -> Option<Outlined<'_>> {
        let named = |marked: &Marked, with_hidden: bool| -> Vec<&Piece> {
            if !marked.is_seen() {
                return Vec::new();
            }
            let keys: HashSet<_> = marked.pieces.iter().collect();
            // Whoever asks does not know the faces between the broken pieces: they go with their part, once
            // all of its outside is asked for.
            let mut whole: HashMap<usize, bool> = HashMap::new();
            if self.apart.is_some() {
                for piece in self.pieces.iter().filter(|it| !self.is_between(it)) {
                    *whole.entry(piece.key.part).or_insert(true) &= keys.contains(&piece.key);
                }
            }
            let pieces = self.pieces.iter();
            let pieces = pieces.filter(|piece| !piece.is_gone && (with_hidden || !piece.is_hidden));
            let pieces = pieces.filter(|piece| {
                let is_whole = || whole.get(&piece.key.part) == Some(&true);
                keys.contains(&piece.key) || (self.is_between(piece) && is_whole())
            });
            pieces.collect()
        };
        let (chosen, pointed) = (named(&outline.chosen, false), named(&outline.pointed, true));
        let size = [width as f32, height as f32];
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        for corner in chosen
            .iter()
            .chain(&pointed)
            .flat_map(|piece| self.corners(piece))
        {
            let at = *view * corner.extend(1.0);
            for axis in 0..2 {
                // From the upper left corner. What reaches behind the eye may be anywhere.
                let (first, last) = if at.w > 0.0 {
                    let side = if axis == 0 { at.x } else { -at.y };
                    let place = (side / at.w * 0.5 + 0.5) * size[axis];
                    (place, place)
                } else {
                    (0.0, size[axis])
                };
                low[axis] = low[axis].min(first);
                high[axis] = high[axis].max(last);
            }
        }
        let reach = (REACH * outline.scale()).ceil() + 1.0;
        let place = [0, 1].map(|axis| {
            let end = |at: f32| at.clamp(0.0, size[axis]) as u32;
            end((low[axis] - reach).floor())..end((high[axis] + reach).ceil())
        });
        let is_there = place.iter().all(|side| !side.is_empty());
        is_there.then_some(Outlined {
            chosen,
            pointed,
            place,
        })
    }
}

#[cfg(test)]
mod tests;
