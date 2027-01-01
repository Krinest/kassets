//! The window. Nothing of it is touched by the commands: no device and no screen is opened for
//! them.

mod bar;
mod beat;
mod card;
mod checks;
mod choice;
mod controls;
mod engine;
mod exporting;
mod item;
mod known;
mod library;
mod number_in_place;
mod parts;
mod pictures;
mod pose;
mod program;
mod rows;
mod said;
mod settings;
mod shared;
mod sizes;
mod tabs;
#[cfg(test)]
mod tests;
mod trials;
mod unit_field;
mod variants;
mod view;
mod widths;
mod zoned;

use std::cell::RefCell;
use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_design_system::Identity;
use gpui_design_system::omarchy::Omarchy;
use gpui_kit::base::Theme;
use gpui_kit::{
    App, AppContext, AsyncApp, GraphicalEnvironment, TitlebarOptions, WindowOptions,
    WindowingRequest,
};
use kassets_core::state::WindowState;
use kassets_core::trust::Trust;
use kassets_core::{Limits, state};
use kassets_render::thumbnails::Cache;
use kassets_render::{Loader, Scripts, Thumbnails, give_large_back};

use crate::kept_motions::ForWindow;
use crate::output::{Code, Failure, message_line};
use bar::Assets;
use library::Library;
use library::back::{self, Keeper};
use pictures::Pictures;
use program::Installed;
use view::ModelView;

/// The bytes that the models seen may take, for each to come back at once.
const SEEN: u64 = 1 << 30;

/// Opens the window on a folder, or else on the list of the recent ones, and comes back once it is closed.
pub fn run(folder: Option<&Path>) -> Result<Code, Failure> {
    // Before an update can take its place.
    let program = Installed::new().map(Arc::new);
    let folder = folder.map(there).transpose()?;
    let is_named = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    if !is_named("WAYLAND_DISPLAY") && !is_named("DISPLAY") {
        return Err(no_window(
            "there is no screen to open a window on. `ka --help` says what works without one",
        ));
    }
    // Before any other thread starts.
    give_large_back();
    // The way the first window takes the focus. GPUI takes it away as it starts.
    let activation_token = env::var("XDG_ACTIVATION_TOKEN").ok();
    let screen = GraphicalEnvironment {
        activation_token,
        ..GraphicalEnvironment::detect()
    };
    let state = state::path(
        env::var_os("XDG_STATE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    // Where the day a new version was looked for is kept.
    let looked = state.clone();
    let keeper = state.map(|state| Arc::new(Keeper::new(state)));
    let kept = keeper.clone();
    let failure = Rc::new(RefCell::new(None));
    let failed = failure.clone();
    let follows = program.clone();
    gpui_kit::application()
        .with_assets(Assets)
        // GPUI panics when it starts on a screen that does not answer. Asked later, it says it.
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            cx.spawn(async move |cx| {
                if let Err(message) = open(screen, folder, keeper, follows, looked, cx).await {
                    *failed.borrow_mut() = Some(no_window(message));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    // What the window left as it closed.
    if let Some(kept) = kept {
        kept.end();
    }
    // All of it is written: the new program reads it as it starts.
    if let Some(error) = program.and_then(|program| program.go_on()) {
        return Err(no_window(format!("Kassets does not open again: {error}")));
    }
    match failure.take() {
        Some(failure) => Err(failure),
        None => Ok(Code::Done),
    }
}

fn no_window(message: impl Into<String>) -> Failure {
    Failure::of_kind(Code::NoPicture, "no_window", None, message)
}

/// The whole path of what was given. A file is one too: the window says what is wrong with it.
fn there(folder: &Path) -> Result<PathBuf, Failure> {
    let path = std::path::absolute(folder).and_then(|path| path.metadata().map(|_| path));
    path.map_err(|error| {
        let what = match error.kind() {
            io::ErrorKind::NotFound => "there is no such folder, nor such a command".to_owned(),
            _ => error.to_string(),
        };
        Failure::unreadable(folder, what)
    })
}

async fn open(
    screen: GraphicalEnvironment,
    folder: Option<PathBuf>,
    keeper: Option<Arc<Keeper>>,
    program: Option<Arc<Installed>>,
    looked: Option<PathBuf>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let connected = cx.update(|cx| cx.request_windowing(WindowingRequest::Windowed(screen)));
    connected
        .await
        .map_err(|error| format!("the screen does not answer: {error:#}"))?;
    // One word waiting is enough: all that is there is taken at once.
    let (tell, answers) = async_channel::bounded(1);
    let wake = move || {
        let _ = tell.try_send(());
    };
    let changed = wake.clone();
    let scripts = Scripts::new(Trust::of(
        env::var_os("XDG_STATE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    ));
    scripts.note_with(Arc::new(ForWindow::of_user()));
    let loader = Loader::with_scripts(Limits::default(), SEEN, scripts.clone(), wake.clone())
        .map_err(|error| format!("models cannot be read in the background: {error}"))?;
    let [models, textures] =
        [Of::Models(scripts), Of::Textures].map(|of| pictures(of, wake.clone()));
    let kept = keeper.as_deref().map(Keeper::window).unwrap_or_default();
    let window = cx.update(|cx| {
        let identity = Identity::new("Kassets").desktop(Omarchy::from_system());
        gpui_design_system::init(identity, cx);
        rest_the_caret(cx);
        gpui_kit::open_window(options(kept, cx), cx, move |window, cx| {
            let view = cx.new(|cx| {
                let mut view = ModelView::new(Box::new(shared::current), window, cx);
                view.read_with(Arc::new(wake), textures);
                view.want_panel(kept.has_panel);
                view
            });
            cx.new(|cx| {
                let mut library = Library::new(view, loader, models, keeper, window, cx);
                library.watch(changed);
                if let Some(program) = program {
                    let started = program.started;
                    library.follow_program(program, started, crate::own_version());
                }
                // Only here: not in a test, nor for a picture drawn without a window.
                library.follow_versions(crate::update::Here::of_this_build(), looked, cx);
                match folder {
                    Some(folder) => library.open(folder, cx),
                    None => library.list_recent(cx),
                }
                library
            })
        })
    });
    let (window, library) = window
        .await
        .map_err(|error| format!("the window does not open: {error:#}"))?;
    cx.update(|cx| {
        library::bind_keys(&library, window, cx);
        library.update(cx, |_, cx| {
            cx.spawn(async move |library, cx| {
                // Until the window is closed.
                while answers.recv().await.is_ok() && library.update(cx, Library::woken).is_ok() {}
            })
            .detach();
        });
    });
    Ok(())
}

/// What small pictures are of.
enum Of {
    /// Of files, and of scripts.
    Models(Scripts),
    Textures,
}

/// The window opens without them when they cannot be made.
fn pictures(of: Of, wake: impl Fn() + Send + Sync + 'static) -> Option<Pictures> {
    let cache = Cache::folder(
        env::var_os("XDG_CACHE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    let thumbnails = match of {
        Of::Models(scripts) => Thumbnails::with_scripts(cache, Limits::default(), scripts, wake),
        Of::Textures => Thumbnails::of_textures(cache, Limits::default(), wake),
    };
    match thumbnails {
        Ok(thumbnails) => Some(Pictures::new(thumbnails, Box::new(shared::current))),
        Err(error) => {
            let what = format!("the pictures of a list cannot be made: {error}");
            message_line("warning", None, None, &what);
            None
        }
    }
}

/// The caret stops blinking, still seen, a while after what is typed: a window that is left with the
/// keyboard in a text draws nothing more.
fn rest_the_caret(cx: &mut App) {
    let blink = &mut Theme::global_mut(cx).cursor_blink;
    *blink = blink.with_idle_timeout(Duration::from_secs(5));
}

fn options(size: WindowState, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(back::bounds(size, cx)),
        titlebar: Some(TitlebarOptions {
            title: Some("Kassets".into()),
            ..TitlebarOptions::default()
        }),
        app_id: Some("kassets".to_owned()),
        ..WindowOptions::default()
    }
}
