//! Kassets was updated under the window: what a script asks may then be newer than this program.
//! The window says it, with the version that is there now, and opens again with it when it is asked
//! to. The file is looked at when the window comes back to the front and when a script fails, never
//! on a clock.
//!
//! The kit has no line that stays: it is a notice, said again each time the window comes back and
//! each time a script fails, and the error of a script says it too.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_design_system::{Toast, toast};
use gpui_kit::{AppContext, Context, Window};

use super::{Library, Page};
use crate::window::program::{self, Identity, Program};
use crate::window::said::sentence;

/// The notice, and what says that it was not opened again.
const NOTICE: &str = "behind";
const NOT_OPENED: &str = "not-opened-again";

#[derive(Default)]
pub struct Behind {
    /// None when the file of the program is not known.
    program: Option<Arc<dyn Program>>,
    /// The file looked at last, which is known not to be newer, or to be the one said.
    seen: Option<Identity>,
    /// What `--version` says of this program.
    line: String,
    is_looking: bool,
    /// The version that is there now, once it is another one: None inside when it did not say it.
    pub(super) newer: Option<Option<String>>,
    is_opening: bool,
}

impl Library {
    /// Follows the file of the program the window was started from, which was `started` then.
    pub fn follow_program(&mut self, program: Arc<dyn Program>, started: Identity, line: String) {
        self.behind = Behind {
            program: Some(program),
            seen: Some(started),
            line,
            ..Behind::default()
        };
    }

    /// Looks whether another program took the place of this one: one `stat`, and its version only
    /// when it is another file. Away from the window.
    pub(super) fn look_at_program(&mut self, cx: &mut Context<Self>) {
        if self.behind.newer.is_some() {
            self.say_behind(cx);
        }
        let Some(program) = self.behind.program.clone() else {
            return;
        };
        if self.behind.is_looking {
            return;
        }
        self.behind.is_looking = true;
        let seen = self.behind.seen;
        cx.spawn(async move |library, cx| {
            let looked = cx.background_spawn(async move {
                // A file that is gone without another in its place is not said: nothing would open.
                let there = program.there().filter(|there| Some(*there) != seen)?;
                Some((there, program.version()))
            });
            let looked = looked.await;
            // The window may be closed.
            let _ = library.update(cx, |library, cx| library.program_looked(looked, cx));
        })
        .detach();
    }

    fn program_looked(
        &mut self,
        looked: Option<(Identity, Option<String>)>,
        cx: &mut Context<Self>,
    ) {
        self.behind.is_looking = false;
        let Some((there, version)) = looked else {
            return;
        };
        self.behind.seen = Some(there);
        // The same build put again, a rebuild or a reinstallation: nothing changed for a script.
        let is_same = version.as_deref() == Some(self.behind.line.as_str());
        self.behind.newer = match is_same {
            true => None,
            false => Some(version.and_then(|line| program::number(&line).map(str::to_owned))),
        };
        let is_behind = self.behind.newer.is_some();
        self.view.update(cx, |view, cx| {
            view.is_behind = is_behind;
            cx.notify();
        });
        match is_behind {
            true => self.say_behind(cx),
            false => toast::withdraw(NOTICE, cx),
        }
    }

    fn say_behind(&self, cx: &mut Context<Self>) {
        let Some(newer) = &self.behind.newer else {
            return;
        };
        let title = match newer {
            Some(version) => format!("Kassets was updated to {version}"),
            None => "Kassets was updated".to_owned(),
        };
        let library = cx.weak_entity();
        let notice = Toast::notice(title)
            .detail("Open it again to use it.")
            .primary_action("Open again", move |window, cx| {
                // It is what is drawn: it is there.
                let _ = library.update(cx, |library, cx| library.open_again(window, cx));
            })
            .keyed(NOTICE)
            .reachable();
        toast(notice, cx);
    }

    /// Writes all that closing writes. Then the window closes, and the program that is there now opens
    /// on the same folder; when something is not written, nothing is closed, and it is said.
    fn open_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.behind.is_opening {
            return;
        }
        self.behind.is_opening = true;
        toast::withdraw(NOT_OPENED, cx);
        self.give_trials(cx);
        self.give_texts(cx);
        self.set_down(cx);
        let reader = self.back.reader();
        let (disk, texts) = (self.back.disk(), self.back.texts());
        cx.spawn_in(window, async move |library, cx| {
            let refused = cx.background_spawn(async move {
                let state = reader.left();
                let texts = texts.map(|texts| texts.write()).unwrap_or_default();
                let texts = texts.into_iter().map(|(_, why)| why);
                let trials = disk.map(|disk| disk.write()).unwrap_or_default();
                let trials = trials
                    .into_iter()
                    .filter_map(|written| written.result.err());
                let trials = trials.map(|error| error.to_string());
                state.into_iter().chain(texts).chain(trials).next()
            });
            let refused = refused.await;
            // The window may be closed.
            let _ = library.update_in(cx, |library, window, cx| {
                library.written_to_open_again(refused, window, cx);
            });
        })
        .detach();
    }

    fn written_to_open_again(
        &mut self,
        refused: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.behind.is_opening = false;
        if let Some(why) = refused {
            // What waits is written by itself later, as when nothing is asked.
            self.try_later(cx);
            let library = cx.weak_entity();
            let failure = Toast::failure("Kassets is not opened again")
                .detail(format!("{} The window stays as it is.", sentence(&why)))
                .action("Try again", move |window, cx| {
                    // It is what is drawn: it is there.
                    let _ = library.update(cx, |library, cx| library.open_again(window, cx));
                })
                .keyed(NOT_OPENED)
                .reachable();
            return toast(failure, cx);
        }
        let Some(program) = self.behind.program.clone() else {
            return;
        };
        program.open_again(self.opened_folder());
        window.remove_window();
    }

    /// The folder the window shows, or tried to.
    fn opened_folder(&self) -> Option<PathBuf> {
        match &self.page {
            Page::NoFolder => None,
            Page::Open(open) => Some(match &open.folder {
                Some(folder) => folder.root().to_owned(),
                None => open.path.clone(),
            }),
            Page::Refused(path, _) => Some(path.clone()),
        }
    }
}
