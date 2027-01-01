//! Makes the thumbnail of a model with the device of the window.
//!
//! The window and the thumbnails share one device. A second one would never be in the way, but it
//! costs its own memory on the card, for all the time the window is open. With one, two things keep
//! an image of the interface from being late:
//!
//! - the card takes what it is given in order, so it is given small pieces, one at a time
//!   ([`crate::Uploader`]);
//! - wgpu may be used by several threads, but holds a lock while a thread waits for the card, and
//!   showing an image needs that lock: nothing here waits in wgpu ([`crate::gpu::until`]).

use std::fs::File;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

use kassets_core::changes::{Changes, Looks, Places};
use kassets_core::facts::{self, Facts, Size};
use kassets_core::solids::Detail;
use kassets_core::{FindingKind, Folder, Limits, ReadErrorKind, Reading, Sources};
use kassets_script::ScriptErrorKind;

use super::{HEIGHT, Made, Maker, Measures, Reason, Thumbnail, WIDTH};
use crate::gpu::until;
use crate::script::{Given, How, Who};
use crate::{
    COLOR_FORMAT, Camera, Error, Filter, Picture, Prepared, Renderer, Request, Scripts, Shadows,
    Unread, View, Wardrobe, With, with_signs_shown,
};

/// The longest side a texture is kept at. A tile shows most of the model, and a part of a texture
/// may cover it: this is more than twice the width of a thumbnail.
const LONGEST: u32 = 1024;

/// The device that draws the windows now, given by whoever has it, and how finely it draws a light.
pub(super) type Device = Arc<Mutex<Option<(wgpu::Device, wgpu::Queue, Shadows)>>>;

pub(super) struct Drawing {
    limits: Limits,
    scripts: Scripts,
    device: Device,
    /// It holds memory of the card: only while there is something to draw.
    renderer: Option<(wgpu::Device, Renderer)>,
}

impl Drawing {
    pub fn new(limits: Limits, scripts: Scripts, device: Device) -> Self {
        Self {
            limits,
            scripts,
            device,
            renderer: None,
        }
    }

    fn given(&self) -> Option<(wgpu::Device, wgpu::Queue, Shadows)> {
        let given = self.device.lock().unwrap_or_else(PoisonError::into_inner);
        given.clone()
    }

    /// Reads a model in the size its file says: the picture of one that is corrected is the same, and is
    /// not to be made again. None when `go_on` said no on the way.
    fn read(
        &self,
        folder: &Folder,
        path: &Path,
        sources: &mut Sources,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Result<Given, Unread>> {
        let with = With {
            detail: Detail::Light,
            ..With::default()
        };
        let how = How {
            who: Who::Small,
            with: &with,
            is_stopped: &|| false,
            breaks: false,
        };
        (self.scripts).read(folder, path, &self.limits, how, sources, go_on)
    }

    /// Whether the device still does what it is asked. One that is lost makes nothing, and says it
    /// only of what is read back.
    fn has_device(&self) -> bool {
        let Some((device, ..)) = self.given() else {
            return false;
        };
        let answers = || {
            let _scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("is there a device"),
                size: 4,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let (sender, receiver) = mpsc::channel();
            buffer.map_async(wgpu::MapMode::Read, .., move |result| {
                let _ = sender.send(result.is_ok());
            });
            until(&device, || match receiver.try_recv() {
                Err(TryRecvError::Empty) => None,
                told => Some(told == Ok(true)),
            })
        };
        catch_unwind(AssertUnwindSafe(answers)).is_ok_and(|answer| answer.unwrap_or(false))
    }

    /// None when `go_on` said no on the way. `worn` is what a script put on its model, whose pictures go
    /// from the folder.
    fn draw(
        &mut self,
        prepared: &Prepared,
        worn: Option<(&Folder, &Looks)>,
        request: &Request,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Option<Picture>, Error> {
        let Some((device, queue, shadows)) = self.given() else {
            return Err(Error::Device("there is none now".to_owned()));
        };
        if self.renderer.as_ref().is_some_and(|(of, _)| *of != device) {
            self.renderer = None;
        }
        let limits = self.limits.clone();
        // What is wrong here is not told to the window as an error of its own.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let drawn = (|| {
            if self.renderer.is_none() {
                let renderer = Renderer::shaded(&device, &queue, COLOR_FORMAT, shadows)?;
                self.renderer = Some((device.clone(), renderer));
            }
            let (_, renderer) = self.renderer.as_mut().expect("it was just made");
            let uploader = renderer.uploader();
            let Some(scene) = uploader.upload(prepared, request.light, go_on) else {
                return Ok(None);
            };
            let mut scene = scene?;
            if let Some((folder, looks)) = worn {
                match Wardrobe::new(&uploader, limits, 0, || {}) {
                    Ok(wardrobe) => {
                        wardrobe.dress_whole(&mut scene, folder, looks);
                    }
                    // Without its textures, it still tells what it is of.
                    Err(_) => {
                        scene.wear(looks);
                    }
                }
            }
            renderer.picture(&scene, request).map(Some)
        })();
        let wrong = pollster::block_on(scope.pop());
        // The model is no longer used: its memory is given back now, not with the next one.
        let _ = device.poll(wgpu::PollType::Poll);
        match wrong {
            Some(error) if drawn.is_ok() => Err(Error::unsupported(&error)),
            _ => drawn,
        }
    }
}

impl Maker for Drawing {
    fn make(
        &mut self,
        folder: &Folder,
        path: &Path,
        textures: Filter,
        go_on: &dyn Fn() -> bool,
    ) -> Made {
        let mut sources = Sources::default();
        let Some(read) = self.read(folder, path, &mut sources, go_on) else {
            return Made::GivenUp;
        };
        let Given {
            mut reading,
            textures: files,
            script,
            kind,
            standalone,
            signs,
            picture,
            ..
        } = match read {
            Ok(given) => given,
            Err(Unread::Untrusted(_)) => {
                return Made::NotRun("it is a script that was not run".to_owned());
            }
            Err(error) => {
                let is_unreadable = match &error {
                    Unread::File(error) => error.kind == ReadErrorKind::Unreadable,
                    Unread::Script(error) => error.kind == ScriptErrorKind::Unreadable,
                    Unread::Untrusted(_) => false,
                };
                let what = match error {
                    Unread::File(error) if error.place.is_empty() => error.what,
                    Unread::File(error) => format!("{}: {}", error.place, error.what),
                    // The machine may have been busy.
                    Unread::Script(error)
                        if matches!(
                            error.kind,
                            ScriptErrorKind::TooLong | ScriptErrorKind::NotRun
                        ) =>
                    {
                        return Made::Failed(error.to_string());
                    }
                    error => error.to_string(),
                };
                // A file that is not given now, for its rights or for a disk that is away, may be
                // given later without any change that shows.
                let opens = |file: &Path| file.is_file() && File::open(file).is_ok();
                let all_open = opens(path) && sources.files.iter().all(|file| opens(file));
                if is_unreadable && !all_open {
                    return Made::Failed(what);
                }
                return Made::Right(Thumbnail::unshown(Reason::Unreadable, &what), None, sources);
            }
        };
        sources.placed = script.made_of.placed(&reading.model, folder.root());
        sources.kind = kind;
        sources.standalone = standalone;
        if !go_on() {
            return Made::GivenUp;
        }
        let Some(size) = size(&reading) else {
            let findings = Facts::of(path, &reading, folder).map(|facts| facts.findings);
            let findings = findings.unwrap_or_default();
            let said = findings.iter().find_map(|finding| match finding.kind {
                FindingKind::AnimationOnly => Some((Reason::AnimationOnly, &finding.what)),
                FindingKind::NothingShown => Some((Reason::NothingShown, &finding.what)),
                _ => None,
            });
            let (reason, what) = match said {
                Some((reason, what)) => (reason, what.as_str()),
                None => (Reason::NothingShown, "nothing is shown"),
            };
            return Made::Right(Thumbnail::unshown(reason, what), None, sources);
        };
        let (shown, limits) = ((picture, &signs), &self.limits);
        let prepared = with_signs_shown(&mut reading.model, shown, limits, |model| {
            Prepared::small(&files, model, limits, LONGEST)
        });
        // A thumbnail is of the model as it is opened.
        let is_dressed = !reading.model.dressed.is_empty();
        let looks = is_dressed.then(|| Places::of(&reading.model).looks(&Changes::default()));
        drop(reading);
        let Some(bounds) = prepared.bounds else {
            return Made::Failed("nothing is shown".to_owned());
        };
        if !go_on() {
            return Made::GivenUp;
        }
        let aspect = WIDTH as f32 / HEIGHT as f32;
        let camera = Camera::named(View::ThreeQuarters, &bounds, aspect);
        let mut request = Request::new(camera, WIDTH, HEIGHT);
        request.textures = textures;
        // wgpu panics when it asks a device that was just lost whether it is done.
        let worn = looks.as_ref().map(|looks| (folder, looks));
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            self.draw(&prepared, worn, &request, go_on)
        }));
        let what = match drawn {
            Ok(Ok(None)) => return Made::GivenUp,
            Ok(Ok(Some(picture))) => {
                return Made::Right(Thumbnail::Picture(Arc::new(picture)), Some(size), sources);
            }
            Ok(Err(error)) => error.to_string(),
            Err(_) => "Kassets failed while drawing it".to_owned(),
        };
        // It may be what fills the card, or hold a device that is gone.
        self.renderer = None;
        if self.has_device() {
            Made::Failed(what)
        } else {
            Made::DeviceLost
        }
    }

    fn measure(
        &mut self,
        folder: &Folder,
        path: &Path,
        go_on: &dyn Fn() -> bool,
    ) -> Option<Option<Measures>> {
        let read = self.read(folder, path, &mut Sources::default(), go_on)?;
        Some(read.ok().map(|given| Measures {
            size: size(&given.reading),
            placed: (given.script.made_of).placed(&given.reading.model, folder.root()),
            kind: given.kind,
            standalone: given.standalone,
        }))
    }

    fn rest(&mut self) {
        self.renderer = None;
    }
}

/// None when nothing is shown.
fn size(reading: &Reading) -> Option<Size> {
    let bounds = reading.model.bounds()?;
    Some(facts::size(bounds.size()))
}
