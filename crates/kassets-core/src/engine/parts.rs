//! What became of the parts of each output since the last build. What an engine gave a part, and what a game
//! noted of its pieces, are held by its identity: what goes with it is said before it is lost.

use std::collections::HashSet;
use std::io::Cursor;

use serde::Serialize;
use serde_json::Value;

use super::disk::Before;
use super::pieces::made_from;
use super::{Build, Place};

/// The parts of an output that are not those of the last build, by their identities in it: the empty text for
/// its root. One that was moved, or painted again, is the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PartsOf {
    /// The identity of the output.
    pub output: String,
    pub gone: Vec<String>,
    pub came: Vec<String>,
    /// Those that are there in both, and whose pieces are others now, or that have none any more.
    pub other_pieces: Vec<String>,
}

impl PartsOf {
    /// Whether something that was noted of them is lost.
    pub fn is_lost(&self) -> bool {
        !self.gone.is_empty() || !self.other_pieces.is_empty()
    }
}

impl Place {
    /// Those of the outputs of a build that is not written yet, against the one that is there. Nothing for an output
    /// whose parts are all the same.
    pub fn parts_of(&self, build: &Build) -> Vec<PartsOf> {
        self.parts_since(&self.before(), build)
    }

    pub(super) fn parts_since(&self, before: &Before, build: &Build) -> Vec<PartsOf> {
        // After one that was stopped, the descriptions may be of two builds.
        if !before.is_whole {
            return Vec::new();
        }
        let of_output = |output: &super::Output| {
            let was = before.outputs.get(&output.id)?;
            if was.content == output.content {
                return None;
            }
            let was = self.description(&was.file)?;
            let now: Value = serde_json::from_slice(build.files.get(&output.file)?).ok()?;
            let (was, now) = (parts(&was), parts(&now));
            let [had, has]: [HashSet<&str>; 2] =
                [&was, &now].map(|it| it.iter().copied().collect());
            // An output whose file of pieces goes is said by itself.
            let bytes = output
                .pieces
                .as_ref()
                .and_then(|file| build.files.get(file));
            let pieces = bytes.and_then(|bytes| {
                let now = made_from(&mut Cursor::new(bytes))?;
                Some((self.made_from(&output.id)?, now))
            });
            let is_other = |id: &&str| {
                let pieces = pieces.as_ref().filter(|_| had.contains(id));
                pieces.is_some_and(|(was, now)| {
                    let own = was.get(*id);
                    own.is_some() && own != now.get(*id)
                })
            };
            let owned = |id: &&str| (*id).to_owned();
            let of = PartsOf {
                output: output.id.clone(),
                gone: was
                    .iter()
                    .filter(|id| !has.contains(*id))
                    .map(owned)
                    .collect(),
                came: now
                    .iter()
                    .filter(|id| !had.contains(*id))
                    .map(owned)
                    .collect(),
                other_pieces: now.iter().filter(|id| is_other(id)).map(owned).collect(),
            };
            (of.is_lost() || !of.came.is_empty()).then_some(of)
        };
        build.outputs.iter().filter_map(of_output).collect()
    }
}

/// The identities of the nodes of a description, in their order.
fn parts(described: &Value) -> Vec<&str> {
    let nodes = described["nodes"].as_array().into_iter().flatten();
    nodes.filter_map(|node| node["id"].as_str()).collect()
}
