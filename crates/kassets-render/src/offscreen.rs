//! A target that is drawn on without a window, then read back.

use std::sync::mpsc::{self, TryRecvError};

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};

use crate::gpu::until;
use crate::{Error, Gpu};

pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Samples of a pixel: the only number, with 1, that every device has.
pub const SAMPLES: u32 = 4;

/// An image in memory: 4 bytes a pixel (red, green, blue, alpha), from the top left corner, row by
/// row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A colour target with depth and antialiasing.
pub struct Offscreen {
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::Texture,
    resolved_view: wgpu::TextureView,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self, Error> {
        check_size(&gpu.device, width, height)?;
        let texture = |label, format, sample_count, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(width, height),
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let samples = texture("samples", COLOR_FORMAT, SAMPLES, attachment);
        let depth = texture("depth", DEPTH_FORMAT, SAMPLES, attachment);
        let readable = attachment | wgpu::TextureUsages::COPY_SRC;
        let resolved = texture("resolved", COLOR_FORMAT, 1, readable);
        let view = |texture: &wgpu::Texture| texture.create_view(&Default::default());
        Ok(Self {
            samples: view(&samples),
            depth: view(&depth),
            resolved_view: view(&resolved),
            resolved,
        })
    }

    /// Starts a pass over the whole target, filled first with this colour (linear).
    pub fn pass<'encoder>(
        &self,
        encoder: &'encoder mut wgpu::CommandEncoder,
        background: wgpu::Color,
    ) -> wgpu::RenderPass<'encoder> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("offscreen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.samples,
                depth_slice: None,
                resolve_target: Some(&self.resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(background),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }

    /// Waits for what was submitted and reads the target.
    pub fn read(&self, gpu: &Gpu) -> Result<Picture, Error> {
        Picture::read(&gpu.device, &gpu.queue, &self.resolved)
    }
}

/// Refuses a picture the device cannot draw, or that could not be read back.
pub(crate) fn check_size(device: &wgpu::Device, width: u32, height: u32) -> Result<(), Error> {
    let limits = device.limits();
    let sides = 1..=limits.max_texture_dimension_2d;
    let bytes = u64::from(padded_row(width)) * u64::from(height);
    if !sides.contains(&width) || !sides.contains(&height) || bytes > limits.max_buffer_size {
        return Err(Error::Size { width, height });
    }
    Ok(())
}

impl Picture {
    /// The bytes of a PNG file. The same picture gives the same bytes.
    pub fn png(&self) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                ExtendedColorType::Rgba8,
            )
            .map_err(|error| Error::Read(error.to_string()))?;
        Ok(bytes)
    }

    /// Waits for what was submitted and reads a texture of 4 channels of 8 bits, whose usage has
    /// `COPY_SRC`.
    pub fn read(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
    ) -> Result<Self, Error> {
        let (width, height) = (texture.width(), texture.height());
        let blue_first = match texture.format().remove_srgb_suffix() {
            wgpu::TextureFormat::Rgba8Unorm => false,
            wgpu::TextureFormat::Bgra8Unorm => true,
            other => return Err(Error::Read(format!("its format is {other:?}"))),
        };
        let row = padded_row(width);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            extent(width, height),
        );
        queue.submit([encoder.finish()]);

        let (sender, receiver) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            // The receiver is gone only when this function already failed.
            let _ = sender.send(result);
        });
        let failed = |error: &dyn std::fmt::Display| Error::Read(error.to_string());
        until(device, || match receiver.try_recv() {
            Err(TryRecvError::Empty) => None,
            told => Some(told),
        })?
        .map_err(|error| failed(&error))?
        .map_err(|error| failed(&error))?;
        let mapped = buffer
            .get_mapped_range(..)
            .map_err(|error| failed(&error))?;
        let mut rgba: Vec<u8> = mapped
            .chunks_exact(row as usize)
            .flat_map(|padded| &padded[..width as usize * 4])
            .copied()
            .collect();
        if blue_first {
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
}

/// The bytes of a row in a buffer, where each one starts at a multiple the device imposes.
fn padded_row(width: u32) -> u32 {
    width
        .saturating_mul(4)
        .checked_next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        .unwrap_or(u32::MAX)
}

pub(crate) fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}
