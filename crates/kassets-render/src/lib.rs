//! The rendering, the same for the window and the command line.
//!
//! A model becomes a picture in three steps:
//!
//! 1. [`Prepared::new`] decodes its pictures and lays out its geometry. It is slow and needs no
//!    graphics card: it belongs to a thread that draws nothing.
//! 2. [`Renderer::upload`] sends it to the card, as a [`Scene`]. An [`Uploader`] does it from another
//!    thread, while the renderer draws.
//! 3. [`Renderer::draw`] draws a [`Request`] of it, in a texture given by the caller. Turning the
//!    camera costs only this one.
//!
//! A window draws with [`Renderer::follow`], which also takes an [`Outline`], and asks what is under
//! its pointer with [`Renderer::ask`].
//!
//! A [`Loader`] does the first step in the background, from the file on. [`Thumbnails`] do all of
//! them, for a small picture of each model of a folder, and keep it.
//!
//! When the device is lost, the renderer and its scenes are dropped. A new renderer takes the same
//! [`Prepared`] and gives the same pictures.

mod camera;
mod gpu;
mod lighting;
mod loader;
mod offscreen;
mod parts;
mod pipelines;
mod pixels;
mod prepared;
mod reference;
mod renderer;
mod request;
mod scene;
mod sending;
mod shot;
mod studio;
pub mod thumbnails;

pub use camera::{Camera, FIELD_OF_VIEW, View};
pub use gpu::{Driver, Error, Gpu};
pub use loader::{Loaded, Loader, Ready};
pub use offscreen::{COLOR_FORMAT, DEPTH_FORMAT, Offscreen, Picture, SAMPLES};
pub use parts::{Answer, Marked, Outline, PieceKey, Question};
pub use prepared::Prepared;
pub use reference::{Beside, Reference};
pub use renderer::{Companion, Renderer, Uploader};
pub use request::{Background, Filter, Light, Request};
pub use scene::Scene;
pub use shot::{EyeLevel, LONGEST_SIDE, SIDE, Viewpoint};
pub use thumbnails::{Thumbnail, Thumbnails};
