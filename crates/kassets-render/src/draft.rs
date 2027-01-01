//! The mask of a zone that is being chosen, over the picture of its model.
//!
//! It is only for the eye of who chooses: the model is neither sent nor lit again for it, as it is for a zone
//! that is [there](crate::Prepared::with_zones). Its corners go through the same transform as those of the
//! part, so that it is at the very place of the surface.

use kassets_core::Model;
use kassets_core::model::Cover;
use kassets_core::solids::grouped;
use wgpu::util::DeviceExt;

use crate::gpu::with_memory;
use crate::{Error, Scene, Uploader};

/// What is taken of a part so far, on the card.
pub struct Draft {
    pub(crate) part: usize,
    /// The place of each corner in its part, and how much of it is taken. None when nothing is.
    pub(crate) corners: Option<(wgpu::Buffer, u32)>,
}

impl Uploader {
    /// Sends what is taken of the surfaces of a part. It is 48 bytes for each triangle, in one go.
    pub fn draft(&self, model: &Model, part: usize, covers: &[Cover]) -> Result<Draft, Error> {
        let mesh = model.parts[part].mesh.map(|mesh| &model.meshes[mesh]);
        let mut corners: Vec<[f32; 4]> = Vec::new();
        for cover in covers {
            let Some(mesh) = mesh else { break };
            let surface = &mesh.surfaces[cover.surface];
            for (triangle, weights) in cover.triangles.iter().zip(&cover.weights) {
                let triangle = surface.triangles[*triangle as usize];
                corners.extend(triangle.iter().zip(weights).map(|(corner, weight)| {
                    let place = surface.positions[*corner as usize];
                    place.extend(*weight).to_array()
                }));
            }
        }
        let device = &self.0.device;
        if size_of_val(&*corners) as u64 > device.limits().max_buffer_size {
            return Err(Error::Memory(format!(
                "{} triangles",
                grouped(corners.len() as u64 / 3)
            )));
        }
        let buffer = || {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("draft"),
                contents: bytemuck::cast_slice(&corners),
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let there = !corners.is_empty();
        let buffer = there.then(|| with_memory(device, buffer)).transpose()?;
        Ok(Draft {
            part,
            corners: buffer.map(|buffer| (buffer, corners.len() as u32)),
        })
    }
}

impl Scene {
    /// Puts a draft over the picture in place of the one that was there, or takes that one away.
    pub fn put_draft(&mut self, draft: Option<Draft>) {
        self.draft = draft;
    }

    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }
}
