//! Sends bytes to the card a few megabytes at a time, from a thread that draws nothing.
//!
//! The window draws with the same queue, and must never wait behind a model. `Queue::write_texture`
//! copies the bytes while it holds a lock that the window needs to draw: here they are first copied
//! in memory of our own, without any lock. Then the card is waited for between two steps, so that it
//! never has more than one of them to do before a picture of the window.

use std::time::Duration;
use std::{mem, thread};

use crate::Error;
use crate::gpu::with_memory;
use crate::offscreen::extent;

/// What a step sends: about a millisecond of the card.
pub(crate) const STEP: usize = 8 << 20;

/// Between two questions to the card.
const PAUSE: Duration = Duration::from_micros(300);

/// Where the rows of a texture start in a buffer. A multiple of what every other copy needs.
const ROW: usize = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;

/// Why a model did not go to the card.
pub(crate) enum Stop {
    NotWanted,
    Failed(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

pub(crate) struct Steps<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    still_wanted: &'a dyn Fn() -> bool,
    /// The same one for all the steps. The processor holds it between two of them.
    staging: wgpu::Buffer,
    used: usize,
    encoder: wgpu::CommandEncoder,
}

impl<'a> Steps<'a> {
    pub fn new(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        still_wanted: &'a dyn Fn() -> bool,
    ) -> Result<Self, Error> {
        let staging = with_memory(device, || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("on its way to the card"),
                size: STEP as u64,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            })
        })?;
        Ok(Self {
            device,
            queue,
            still_wanted,
            staging,
            used: 0,
            encoder: device.create_command_encoder(&Default::default()),
        })
    }

    /// Fills a buffer. The bytes are a multiple of four.
    pub fn buffer(&mut self, buffer: &wgpu::Buffer, bytes: &[u8]) -> Result<(), Stop> {
        self.buffer_at(buffer, 0, bytes)
    }

    /// The same from this byte on, a multiple of four.
    pub fn buffer_at(&mut self, buffer: &wgpu::Buffer, at: u64, bytes: &[u8]) -> Result<(), Stop> {
        let mut sent = 0;
        while sent < bytes.len() {
            let some = self.room(ROW)?.min(bytes.len() - sent);
            let from = self.write(some, &bytes[sent..][..some], some)?;
            self.encoder.copy_buffer_to_buffer(
                &self.staging,
                from,
                buffer,
                at + sent as u64,
                some as u64,
            );
            sent += some;
        }
        Ok(())
    }

    /// Fills a level of a slice of a texture whose pixels take four bytes.
    pub fn level(
        &mut self,
        texture: &wgpu::Texture,
        (slice, level): (u32, u32),
        (width, height): (u32, u32),
        bytes: &[u8],
    ) -> Result<(), Stop> {
        let row = width as usize * 4;
        let stride = row.next_multiple_of(ROW);
        let mut top = 0;
        while top < height {
            let rows = (self.room(stride)? / stride).min((height - top) as usize);
            let some = &bytes[top as usize * row..][..rows * row];
            let offset = self.write(rows * stride, some, row)?;
            self.encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(stride as u32),
                        rows_per_image: None,
                    },
                },
                wgpu::TexelCopyTextureInfo {
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: top,
                        z: slice,
                    },
                    ..texture.as_image_copy()
                },
                extent(width, rows as u32),
            );
            top += rows as u32;
        }
        Ok(())
    }

    /// The room that is left, once there is at least this much.
    fn room(&mut self, least: usize) -> Result<usize, Stop> {
        if STEP.saturating_sub(self.used) < least {
            self.go()?;
        }
        Ok(STEP - self.used)
    }

    /// Writes rows of `row` bytes, spread evenly over `length`. Where they start.
    fn write(&mut self, length: usize, bytes: &[u8], row: usize) -> Result<u64, Stop> {
        let from = self.used as u64;
        let there = self
            .staging
            .get_mapped_range_mut(from..from + length as u64);
        // It was asked for again after the last step: only a lost device says no.
        let mut there = there.map_err(|error| Error::Lost(error.to_string()))?;
        let stride = length / (bytes.len() / row);
        for (index, line) in bytes.chunks_exact(row).enumerate() {
            let at = index * stride;
            there.slice(at..at + row).copy_from_slice(line);
        }
        self.used = (self.used + length).next_multiple_of(ROW);
        Ok(from)
    }

    /// Has the card do what was prepared, and waits for it.
    pub fn go(&mut self) -> Result<(), Stop> {
        self.staging.unmap();
        let next = self.device.create_command_encoder(&Default::default());
        let encoder = mem::replace(&mut self.encoder, next);
        let step = self.queue.submit([encoder.finish()]);
        // It is there once the step is done. A failure is seen by who writes in it.
        self.staging.map_async(wgpu::MapMode::Write, .., |_| {});
        wait(self.device, step);
        self.used = 0;
        if (self.still_wanted)() {
            Ok(())
        } else {
            Err(Stop::NotWanted)
        }
    }
}

/// Waits until the card has done a step. A lost device has nothing more to do.
///
/// The step is asked for again and again rather than waited for: `Device::poll` holds a lock as long
/// as it waits, and the window needs that lock to put its image on the screen.
pub(crate) fn wait(device: &wgpu::Device, step: Option<wgpu::SubmissionIndex>) {
    let Some(step) = step else { return };
    let is_done = || {
        let answer = device.poll(wgpu::PollType::Wait {
            submission_index: Some(step.clone()),
            timeout: Some(Duration::ZERO),
        });
        !matches!(answer, Err(wgpu::PollError::Timeout))
    };
    while !is_done() {
        thread::sleep(PAUSE);
    }
}

#[cfg(test)]
mod tests;
