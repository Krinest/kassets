//! Where the time of each pose goes, for who asks with `KASSETS_TIMES`: from a value of a setting
//! that is asked to the first image of its model, one line each on the error output. It says the name
//! of the script, and never where it is.

use std::collections::VecDeque;
use std::mem;
use std::path::Path;
use std::time::{Duration, Instant};

use kassets_render::{Times, With};

use super::Model;
use crate::output::message_line;
use crate::window::card::is_measured;

/// What is kept of the values asked, of the models on their way and of those that were said: the
/// hand goes faster than the models, and those that are skipped are never drawn.
const MOST: usize = 64;

pub struct Timing {
    /// Read once. Without it, nothing is kept nor written.
    pub is_on: bool,
    /// The values asked for, each with when it was.
    asked: VecDeque<(With, Instant)>,
    /// The models of those values, on their way to their first image.
    coming: VecDeque<Coming>,
    /// The readings that were said already: one that comes back was not made again.
    said: VecDeque<u64>,
    /// What was written.
    #[cfg(test)]
    pub lines: Vec<String>,
}

struct Coming {
    id: u64,
    /// Of the script, without its folder.
    name: String,
    since: Instant,
    times: Times,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            is_on: is_measured(),
            asked: VecDeque::new(),
            coming: VecDeque::new(),
            said: VecDeque::new(),
            #[cfg(test)]
            lines: Vec::new(),
        }
    }
}

impl Timing {
    /// A value of the settings is asked for: its pose is timed from now.
    pub fn asks(&mut self, with: &With) {
        if !self.is_on {
            return;
        }
        if self.asked.len() == MOST {
            self.asked.pop_front();
        }
        self.asked.push_back((with.clone(), Instant::now()));
    }

    /// A model is on its way to the picture. It is timed if it is one of the values asked for, and
    /// those asked before it are given up: the hand went on.
    pub(super) fn comes(&mut self, model: &Model) {
        if !self.is_on {
            return;
        }
        let with = &model.settings.with;
        let Some(at) = self.asked.iter().rposition(|(asked, _)| asked == with) else {
            return;
        };
        let since = self.asked[at].1;
        self.asked = self.asked.split_off(at + 1);
        let mut times = Times::default();
        let read = model.read_id();
        if let Some(loaded) = &model.read
            && !self.said.contains(&read)
        {
            if self.said.len() == MOST {
                self.said.pop_front();
            }
            self.said.push_back(read);
            times.took = loaded.script.took;
            times.spent = loaded.spent;
        }
        let name = Path::new(&*model.file).file_name();
        let name = name.map(|name| name.to_string_lossy().into_owned());
        if self.coming.len() == MOST {
            self.coming.pop_front();
        }
        self.coming.push_back(Coming {
            id: model.id(),
            name: name.unwrap_or_default(),
            since,
            times,
        });
    }

    /// Nothing is kept of a value nor of a model.
    #[cfg(test)]
    pub fn holds_nothing(&self) -> bool {
        self.asked.is_empty() && self.coming.is_empty() && self.said.is_empty()
    }

    /// What the sending of a model to the card took.
    pub(super) fn sent(&mut self, id: u64, took: Duration) {
        let coming = self.coming.iter_mut().find(|coming| coming.id == id);
        if let Some(coming) = coming {
            coming.times.sent = took;
        }
    }

    /// A model was drawn: its line is written, once. Those before it were never drawn.
    pub(super) fn drawn(&mut self, id: u64) {
        let Some(at) = self.coming.iter().position(|coming| coming.id == id) else {
            return;
        };
        let rest = self.coming.split_off(at + 1);
        let Some(mut coming) = mem::replace(&mut self.coming, rest).pop_back() else {
            return;
        };
        coming.times.all = coming.since.elapsed();
        let line = coming.times.to_string();
        message_line("pose", Some(&coming.name), None, &line);
        #[cfg(test)]
        self.lines.push(format!("{}: {line}", coming.name));
    }
}
