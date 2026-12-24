//! The window. Nothing of it is touched by the commands: no device and no screen is opened for
//! them.

mod bar;
mod controls;
mod object;
mod pose;
mod shared;
#[cfg(test)]
mod tests;
mod view;

use std::cell::RefCell;
use std::env;
use std::path::Path;
use std::rc::Rc;

use gpui_design_system::Identity;
use gpui_design_system::omarchy::Omarchy;
use gpui_kit::{
    App, AppContext, AsyncApp, GraphicalEnvironment, TitlebarOptions, WindowBounds, WindowOptions,
    WindowingRequest, px, size,
};
use kassets_core::{Folder, Limits};
use kassets_render::Prepared;

use crate::output::{Code, Failure};
use bar::Assets;
use view::ModelView;

/// Opens the window, and comes back once it is closed.
pub fn run() -> Result<Code, Failure> {
    let is_named = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    if !is_named("WAYLAND_DISPLAY") && !is_named("DISPLAY") {
        return Err(no_window(
            "there is no screen to open a window on. `ka --help` says what works without one",
        ));
    }
    // The way the first window takes the focus. GPUI takes it away as it starts.
    let activation_token = env::var("XDG_ACTIVATION_TOKEN").ok();
    let screen = GraphicalEnvironment {
        activation_token,
        ..GraphicalEnvironment::detect()
    };
    let failure = Rc::new(RefCell::new(None));
    let failed = failure.clone();
    gpui_kit::application()
        .with_assets(Assets)
        // GPUI panics when it starts on a screen that does not answer. Asked later, it says it.
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            cx.spawn(async move |cx| {
                if let Err(message) = open(screen, cx).await {
                    *failed.borrow_mut() = Some(no_window(message));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    match failure.take() {
        Some(failure) => Err(failure),
        None => Ok(Code::Done),
    }
}

fn no_window(message: impl Into<String>) -> Failure {
    Failure::of_kind(Code::NoPicture, "no_window", None, message)
}

async fn open(screen: GraphicalEnvironment, cx: &mut AsyncApp) -> Result<(), String> {
    let connected = cx.update(|cx| cx.request_windowing(WindowingRequest::Windowed(screen)));
    connected
        .await
        .map_err(|error| format!("the screen does not answer: {error:#}"))?;
    let object = object()?;
    let window = cx.update(|cx| {
        let identity = Identity::new("Kassets").desktop(Omarchy::from_system());
        gpui_design_system::init(identity, cx);
        gpui_kit::open_window(options(cx), cx, |window, cx| {
            let view = cx.new(|cx| ModelView::new(Box::new(shared::current), object, cx));
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
            view
        })
    });
    window
        .await
        .map_err(|error| format!("the window does not open: {error:#}"))?;
    Ok(())
}

fn options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(
            None,
            size(px(1280.0), px(800.0)),
            cx,
        )),
        titlebar: Some(TitlebarOptions {
            title: Some("Kassets".into()),
            ..TitlebarOptions::default()
        }),
        app_id: Some("kassets".to_owned()),
        ..WindowOptions::default()
    }
}

fn object() -> Result<Prepared, String> {
    // It names no file: nothing is read there.
    let folder = Folder::open(Path::new("/")).map_err(|error| error.to_string())?;
    Ok(Prepared::new(&folder, &object::stool(), &Limits::default()))
}
