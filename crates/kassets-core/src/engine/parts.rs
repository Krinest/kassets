//! What became of the parts of each output since the last build. What an engine gave a part, and what a game
//! noted of its pieces, are held by its identity: what goes with it is said before it is lost.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use serde::Serialize;
use serde_json::Value;

use super::disk::Before;
use super::pieces::made_from;
use super::{Build, Place};
use crate::content::Number;

/// The parts of an output that are not those of the last build, by their identities in it: the empty text for
/// its root. One that was moved, or painted again, is the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PartsOf {
    /// The identity of the output.
    pub output: String,
    pub gone: Vec<String>,
    pub came: Vec<String>,
    /// Those that are there in both, and whose pieces are others now.
    pub other_pieces: Vec<String>,
    /// Those that are there in both, and that have no pieces any more.
    pub no_pieces: Vec<String>,
}

impl PartsOf {
    /// Whether something that was noted of them is lost.
    pub fn is_lost(&self) -> bool {
        let lost = [&self.gone, &self.other_pieces, &self.no_pieces];
        lost.iter().any(|ids| !ids.is_empty())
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
            // Nothing is said of those of a file that is not understood.
            let of_before = self.made_from(&output.id).unwrap_or_default();
            let of_now = match &output.pieces {
                Some(file) => made_from(&mut Cursor::new(build.files.get(file)?))?,
                None => HashMap::new(),
            };
            let had_pieces = |id: &&str| had.contains(id) && of_before.contains_key(*id);
            let is_other = |id: &&str| {
                let own = of_now.get(*id);
                had_pieces(id) && own.is_some() && own != of_before.get(*id)
            };
            let has_none = |id: &&str| had_pieces(id) && !of_now.contains_key(*id);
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
                no_pieces: now.iter().filter(|id| has_none(id)).map(owned).collect(),
            };
            (of.is_lost() || !of.came.is_empty()).then_some(of)
        };
        build.outputs.iter().filter_map(of_output).collect()
    }

    /// The outputs that changed by what rests in them alone: their descriptions are the same without `rests`, and
    /// their FBX is too, as the `content` of before tells with the description of before.
    pub(super) fn rests_alone(&self, before: &Before, build: &Build) -> Vec<String> {
        if !before.is_whole {
            return Vec::new();
        }
        let is_alone = |output: &super::Output| {
            let was = before.outputs.get(&output.id)?;
            if was.content == output.content {
                return None;
            }
            let bytes = self.description_bytes(&was.file)?;
            let mut number = Number::default();
            number.add(&bytes);
            let model = output.model.as_ref().and_then(|it| build.files.get(it));
            number.add(model.map_or(&[][..], Vec::as_slice));
            if number.digits() != was.content {
                return None;
            }
            let mut was: Value = serde_json::from_slice(&bytes).ok()?;
            let mut now: Value = serde_json::from_slice(build.files.get(&output.file)?).ok()?;
            let was_rests = was.as_object_mut()?.remove("rests");
            let now_rests = now.as_object_mut()?.remove("rests");
            (was == now && was_rests != now_rests).then(|| output.id.clone())
        };
        build.outputs.iter().filter_map(is_alone).collect()
    }
}

/// The identities of the nodes of a description, in their order.
fn parts(described: &Value) -> Vec<&str> {
    let nodes = described["nodes"].as_array().into_iter().flatten();
    nodes.filter_map(|node| node["id"].as_str()).collect()
}
