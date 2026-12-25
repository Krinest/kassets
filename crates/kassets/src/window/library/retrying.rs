//! What is kept for the user and that the disk refuses, the trials, the texts and how a folder is
//! left, waits in the memory. It is tried again at the next change, and by itself, more and more
//! seldom, for a disk that has room again to have all of it without a gesture.

use std::time::Duration;

use gpui_kit::{Context, Task};

use super::Library;

/// From a refusal to the next try. Each wait is twice the one before.
const FIRST: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Retrying {
    /// How long the last wait is.
    wait: Option<Duration>,
    waiting: Option<Task<()>>,
}

impl Library {
    /// The disk has refused something: all is tried again later, once.
    pub(super) fn try_later(&mut self, cx: &mut Context<Self>) {
        if self.retrying.waiting.is_some() {
            return;
        }
        let wait = self.retrying.wait;
        let wait = wait.map_or(FIRST, |wait| (wait * 2).min(LONGEST));
        self.retrying.wait = Some(wait);
        self.retrying.waiting = Some(cx.spawn(async move |library, cx| {
            cx.background_executor().timer(wait).await;
            // The window may be closed: its end writes what waits.
            let _ = library.update(cx, |library, cx| {
                library.retrying.waiting = None;
                library.write_trials_soon(cx);
                library.write_texts(cx);
                library.write_state(cx);
            });
        }));
    }

    /// The disk has taken something it refused. Once nothing waits, the next refusal is a first one.
    pub(super) fn is_taken(&mut self) {
        let is_left = self.kept.is_refused || self.kept.is_text_refused || self.back.is_refused;
        if !is_left {
            self.retrying = Retrying::default();
        }
    }
}
