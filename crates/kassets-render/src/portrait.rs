//! One picture of a model with its changes, for a question that is asked about it: small, from three
//! quarters, and made like a [thumbnail](crate::thumbnails) with the device of the window.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use kassets_core::changes::{Changes, Looks, Places};
use kassets_core::solids::Detail;
use kassets_core::typed::Typed;
use kassets_core::{Folder, Limits, Sources, zones};

use crate::script::{Given, How, Who};
use crate::{
    COLOR_FORMAT, Camera, Error, Filter, Picture, Prepared, Renderer, Request, Scene, Scripts,
    Shadows, View, Wardrobe, With, with_signs_shown,
};

/// The size of a portrait.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
/// The longest side a texture is kept at, when the model is read for its portrait alone.
const LONGEST: u32 = 1024;

/// Makes portraits. It takes its time and waits for the card: it belongs to a thread that draws
/// nothing else.
pub struct Portrait<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// The textures of the changes are looked for in it.
    pub folder: &'a Folder,
    pub limits: Limits,
    /// How textures look from close: what the project says.
    pub filter: Filter,
    pub shadows: Shadows,
    /// What draws them: made for the first one, and kept for the next ones of the same device, as it
    /// takes longer to make than a portrait.
    pub renderer: &'a Mutex<Option<Renderer>>,
}

#[cfg(test)]
mod tests;

impl Portrait<'_> {
    /// Of a model that is not read yet, or not with the settings of these changes. None when another
    /// script goes first: it can be asked again a little later. `typed` is of the scripts that are
    /// not saved.
    pub fn read(
        &self,
        (path, typed): (&Path, &Typed),
        changes: &Changes,
        scripts: &Scripts,
    ) -> Option<Result<Picture, String>> {
        let with = With {
            kept: changes.choices().clone(),
            placed: changes.placed().clone(),
            detail: Detail::Light,
            typed: typed.clone(),
        };
        let how = How {
            who: Who::Small,
            with: &with,
            is_stopped: &|| false,
            breaks: false,
        };
        let (limits, mut sources) = (&self.limits, Sources::default());
        let read = scripts.read(self.folder, path, limits, how, &mut sources, &|| true);
        let Given {
            mut reading,
            textures,
            signs,
            picture,
            ..
        } = match read? {
            Ok(given) => given,
            Err(error) => return Some(Err(error.to_string())),
        };
        let shown = (picture, &signs);
        let (prepared, looks) = with_signs_shown(&mut reading.model, shown, limits, |model| {
            let (model, _) = zones::on(model, changes);
            let prepared = Prepared::small(&textures, &model, limits, LONGEST);
            (prepared, Places::of(&model).looks(changes))
        });
        Some(self.draw(&prepared, &looks))
    }

    /// Of a model that was read, from its own looks.
    pub fn draw(&self, prepared: &Prepared, looks: &Looks) -> Result<Picture, String> {
        // wgpu panics when it asks a device that was just lost whether it is done.
        let drawn = catch_unwind(AssertUnwindSafe(|| self.drawn(prepared, looks)));
        match drawn {
            Ok(drawn) => drawn.map_err(|error| error.to_string()),
            Err(_) => {
                // It may be left half way.
                *self.renderer.lock().unwrap_or_else(PoisonError::into_inner) = None;
                Err("Kassets failed while drawing it".to_owned())
            }
        }
    }

    fn drawn(&self, prepared: &Prepared, looks: &Looks) -> Result<Picture, Error> {
        let Some(bounds) = prepared.bounds else {
            let what = "nothing is shown".to_owned();
            let whole = what.clone();
            return Err(Error::Unsupported { what, whole });
        };
        let camera = Camera::named(View::ThreeQuarters, &bounds, WIDTH as f32 / HEIGHT as f32);
        let mut request = Request::new(camera, WIDTH, HEIGHT);
        request.textures = self.filter;
        // What is wrong here is not told to the window as an error of its own.
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let drawn = self.scene(prepared, looks, &request);
        let wrong = pollster::block_on(scope.pop());
        // Its memory is given back now.
        let _ = self.device.poll(wgpu::PollType::Poll);
        match wrong {
            Some(error) if drawn.is_ok() => Err(Error::unsupported(&error)),
            _ => drawn,
        }
    }

    fn scene(
        &self,
        prepared: &Prepared,
        looks: &Looks,
        request: &Request,
    ) -> Result<Picture, Error> {
        let mut kept = self.renderer.lock().unwrap_or_else(PoisonError::into_inner);
        if kept
            .as_ref()
            .is_some_and(|renderer| renderer.common.device != *self.device)
        {
            // The old one goes first: both may not fit.
            *kept = None;
        }
        if kept.is_none() {
            let renderer = Renderer::shaded(self.device, self.queue, COLOR_FORMAT, self.shadows)?;
            *kept = Some(renderer);
        }
        let renderer = kept.as_mut().expect("it was just made");
        let uploader = renderer.uploader();
        // By small pieces: the window draws meanwhile.
        let Some(scene) = uploader.upload(prepared, request.light, &|| true) else {
            return Err(Error::Device("it was given up".to_owned()));
        };
        let mut scene: Scene = scene?;
        match Wardrobe::new(&uploader, self.limits.clone(), 0, || {}) {
            Ok(wardrobe) => {
                wardrobe.dress_whole(&mut scene, self.folder, looks);
            }
            // Without its textures, it still tells what it is of.
            Err(_) => {
                scene.wear(looks);
            }
        }
        renderer.picture(&scene, request)
    }
}
