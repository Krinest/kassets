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
//! [`Scene::wear`] puts the changes of the model on a scene, for the price of some numbers. A
//! [`Wardrobe`] does the same with their textures and their layers, which it makes ready in the
//! background.
//!
//! [`Prepared::with_pieces`] gives a model whose parts are broken into the pieces of a shape, which
//! [`Shattered`] makes for the model of a script. A [`Request`] says how far they are from each other.
//!
//! A window draws with [`Renderer::follow`], which also takes an [`Outline`], and asks what is under
//! its pointer with [`Renderer::ask`]. With a [`Guest`], another model takes a side of the picture: a
//! [`Company`] says how both are framed, and a [`Cut`] what each has of it.
//!
//! A [`Loader`] does the first step in the background, from the file on, or from the script that gives
//! the model, which [`Scripts`] runs when its project is trusted. [`Thumbnails`] do all of
//! them, for a small picture of each model of a folder, and keep it. A [`Portrait`] is one of a model
//! with its changes.
//!
//! When the device is lost, the renderer and its scenes are dropped. A new renderer takes the same
//! [`Prepared`] and gives the same pictures, decoded again when the card alone had them.

mod broken;
mod camera;
mod company;
mod decoded;
mod draft;
mod drawn;
mod freed;
mod gpu;
mod laid;
mod layers;
mod lighting;
mod loader;
#[doc(hidden)]
pub mod measure;
mod memory;
mod near;
mod offscreen;
mod packed;
mod parts;
mod pipelines;
mod pixels;
mod portrait;
mod posed;
mod prepared;
mod reference;
mod renderer;
mod request;
mod scene;
mod script;
mod sending;
mod shot;
mod signs;
mod studio;
pub mod thumbnails;
mod wardrobe;
mod wearing;

pub use broken::{InPieces, Shattered, Unshattered};
pub use camera::{Camera, FIELD_OF_VIEW, View};
pub use company::{Company, Cut};
pub use draft::Draft;
pub use freed::give_large_back;
pub use gpu::{Driver, Error, Gpu};
/// What names a piece of a model: the material of one object. It stays the same whatever the piece is
/// drawn with.
pub use kassets_core::changes::Piece as PieceKey;
/// The numbers of someone who looks at a model, as a view of the project holds them.
pub use kassets_core::eyes::EyeLevel;
/// How a texture is seen from close.
pub use kassets_core::pixels::Filter;
pub use laid::Laid;
pub use lighting::Shadows;
pub use loader::{
    Judged, Judging, LaidOut, LayOut, Loaded, Loader, Noting, Ready, Refused, Shards, Spent, Times,
    Told, Wanted, panicked,
};
pub use memory::{memory, memory_in_picture};
pub use offscreen::{COLOR_FORMAT, DEPTH_FORMAT, Offscreen, Picture, SAMPLES};
pub use parts::{Answer, Marked, Outline, Question};
pub use portrait::Portrait;
pub use posed::Posing;
pub use prepared::Prepared;
pub use reference::{Beside, Reference};
pub use renderer::{Companion, Guest, Progress, Renderer, Took, Uploader};
pub use request::{Background, Breaking, Growth, Light, Request};
pub use scene::{Counted, Scene};
pub use script::{Noter, Running, Scripted, Scripts, ToWrite, Unread, Untrusted, With, sources_of};
pub use shot::{LONGEST_SIDE, SIDE, Viewpoint};
pub use signs::with_signs_shown;
pub use thumbnails::{Thumbnail, Thumbnails};
pub use wardrobe::{Dressed, Wardrobe, Wrong};
