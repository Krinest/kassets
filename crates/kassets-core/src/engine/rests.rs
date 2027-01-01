//! What the pieces of two parts of an output rest on, as its description says it: `docs/pieces.md`.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use glam::{DMat4, DVec3};

use super::pieces::OfFile;
use super::text::{Number, RestEnd, RestLine, line};
use super::{Building, Cutting, EngineError, end_of};
use crate::fixings::path_to;
use crate::model::Surface;
use crate::report::quoted;
use crate::solids::{Resting, Touch, Unrested, rests, too_many_at_one_place};

/// What a file says of a part: what it was made from, and the envelopes of its pieces.
type Read = (String, Arc<Vec<Surface>>);

/// A part that is broken, among all those that an output holds.
struct Of {
    /// Of the model that was run.
    part: usize,
    path: Vec<String>,
    made_from: String,
    /// From the space of its node to the one of the output.
    into: DMat4,
    /// The other way.
    back: DMat4,
    /// In the space of its node, as the file has them.
    envelopes: Arc<Vec<Surface>>,
}

/// The lines of the description, one for each two parts whose pieces rest on each other, in the order of the nodes.
/// `own` is the file of the pieces of this output, and `placed` what each of its nodes places, by their
/// identities: those of another output are read back from its file, which is made before. `whose` begins the
/// sentence of an error.
pub(super) fn of(
    building: &Building,
    cutting: &Cutting,
    at: usize,
    own: Option<&[u8]>,
    placed: &HashMap<&str, &str>,
    whose: &str,
) -> Result<Vec<String>, EngineError> {
    let ran = cutting.ran;
    let model = ran.model;
    if at >= model.parts.len() {
        return Ok(Vec::new());
    }
    let end = end_of(model, at);
    // Most outputs hold nothing that breaks, and are not looked at further.
    if (at..end).all(|part| ran.made_of.matter(part).is_none()) {
        return Ok(Vec::new());
    }
    // From the root of the output, as its nodes are: the place that it is given, in a larger one, never counts. In
    // 64 bits, as a far part keeps its tenth of a millimetre.
    let mut into: Vec<DMat4> = Vec::with_capacity(end - at);
    let mut files: HashMap<Option<&str>, OfFile> = HashMap::new();
    // What a file says of a part, read once for all the occurrences of its output.
    let mut read: HashMap<(Option<&str>, String), Option<Read>> = HashMap::new();
    // What the nodes of an output place, by their identities: an output may place thousands of them.
    let mut nodes: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    // Those of one model that is placed rest on each other in that model: by the first step of their paths.
    let mut groups: HashMap<String, u32> = HashMap::new();
    let (mut parts, mut of_group) = (Vec::new(), Vec::new());
    for part in at..end {
        if !(ran.go_on)() {
            return Err(EngineError::Stopped);
        }
        let here = match model.parts[part].parent.filter(|_| part > at) {
            Some(parent) => into[parent - at] * model.parts[part].local.as_dmat4(),
            None => DMat4::IDENTITY,
        };
        into.push(here);
        let path = path_to((model, ran.made_of), &cutting.identities, at, part);
        let Some((id, through)) = path.split_last() else {
            continue;
        };
        let mut output: Option<&str> = None;
        for (depth, node) in through.iter().enumerate() {
            output = match (depth, output) {
                (0, _) => placed.get(node).copied(),
                (_, Some(output)) => {
                    let its = nodes.entry(output);
                    let its = its.or_insert_with(|| building.nodes_of(output));
                    its.get(node).copied()
                }
                (_, None) => None,
            };
        }
        let file = match output {
            Some(output) => building.pieces_of(output),
            None => own.filter(|_| through.is_empty()),
        };
        let Some(file) = file else {
            continue;
        };
        let known = match read.entry((output, (*id).to_owned())) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(place) => {
                let file = match files.entry(output) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(place) => {
                        let file = OfFile::open(file).map_err(|why| not_read_back(output, &why))?;
                        place.insert(file)
                    }
                };
                let envelopes = file.envelopes(id);
                let envelopes = envelopes.map_err(|why| not_read_back(output, &why))?;
                place.insert(envelopes.map(|(from, envelopes)| {
                    let digits = from.iter().map(|byte| format!("{byte:02x}"));
                    (digits.collect(), Arc::new(envelopes))
                }))
            }
        };
        let Some((made_from, envelopes)) = known else {
            continue;
        };
        let next = groups.len() as u32;
        of_group.push(*groups.entry(path[0].to_owned()).or_insert(next));
        parts.push(Of {
            part,
            path: path.iter().map(|&step| step.to_owned()).collect(),
            made_from: made_from.clone(),
            into: here,
            back: here.inverse(),
            envelopes: Arc::clone(envelopes),
        });
    }
    if groups.len() < 2 {
        return Ok(Vec::new());
    }

    // In the order of the parts, then of their pieces: the first of two is of the first part.
    let mut resting = Vec::new();
    let mut of_piece = Vec::new();
    for (rank, part) in (0_u32..).zip(&parts) {
        for (number, envelope) in (0_u32..).zip(part.envelopes.iter()) {
            resting.push(Resting {
                envelope,
                into: part.into,
                part: rank,
                group: of_group[rank as usize],
            });
            of_piece.push((rank, number));
        }
    }
    let found = rests(&resting, false, ran.go_on).map_err(|why| match why {
        Unrested::Stopped => EngineError::Stopped,
        Unrested::TooLong(most) => {
            let names = most.map(|two| two.map(|rank| model.part_path(parts[rank as usize].part)));
            let names = names
                .as_ref()
                .map(|[one, other]| [one.as_str(), other.as_str()]);
            EngineError::Model(format!("{whose}{}", too_many_at_one_place(names)))
        }
    })?;

    // What goes too deep to rest is said by `ka inspect --pieces` alone: a building with its beams in its walls is
    // right so.
    let mut rows: BTreeMap<[u32; 2], Vec<[Number; 9]>> = BTreeMap::new();
    for touch in &found.touches {
        let [(one, piece), (other, its_piece)] = touch.pieces.map(|it| of_piece[it as usize]);
        let [piece, its_piece] = [piece, its_piece].map(|it| it as f32);
        let row = said(touch, parts[one as usize].back).map(|it| it as f32);
        let [area, x, y, z, a, b, c] = row;
        let row = [piece, its_piece, area, x, y, z, a, b, c];
        rows.entry([one, other]).or_default().push(row.map(Number));
    }
    let lines = rows.iter().map(|(&[one, other], pieces)| {
        let end = |rank: u32| {
            let part = &parts[rank as usize];
            RestEnd {
                path: &part.path,
                made_from: &part.made_from,
            }
        };
        line(&RestLine {
            between: [end(one), end(other)],
            pieces,
        })
    });
    lines.collect()
}

/// The area of a touch, then its centre and its way in the space of the node of its first piece: `back` is from the
/// space of the output to that one. The way is taken back as any other one, and is of length 1 there.
fn said(touch: &Touch, back: DMat4) -> [f64; 7] {
    let centre = back.transform_point3(DVec3::from_array(touch.centre));
    let way = back.transform_vector3(DVec3::from_array(touch.way));
    let [x, y, z] = centre.to_array();
    let [a, b, c] = way.normalize_or_zero().to_array();
    [touch.area, x, y, z, a, b, c]
}

fn not_read_back(output: Option<&str>, why: &str) -> EngineError {
    let of = output.map(|output| format!(" of {}", quoted(output)));
    let of = of.unwrap_or_default();
    EngineError::Model(format!("the pieces{of} cannot be read back: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_sized_along_one_axis_has_its_way_as_the_vector_that_it_places() {
        // Twice as long along X, then turned: no script gives such a part yet, but the description says how to read it.
        let into = DMat4::from_translation(DVec3::new(3.0, 1.0, -2.0))
            * DMat4::from_rotation_y(0.5)
            * DMat4::from_scale(DVec3::new(2.0, 1.0, 1.0));
        let (way, centre) = (DVec3::new(1.0, 1.0, 0.0), DVec3::new(0.25, 0.5, 0.0));
        let touch = Touch {
            pieces: [0, 1],
            area: 0.5,
            centre: into.transform_point3(centre).to_array(),
            way: into.transform_vector3(way).normalize().to_array(),
        };
        let [area, x, y, z, a, b, c] = said(&touch, into.inverse());
        assert_eq!(area, 0.5);
        assert!(DVec3::new(x, y, z).distance(centre) < 1e-12);
        let said = DVec3::new(a, b, c);
        assert!(said.distance(way.normalize()) < 1e-12, "{said}");
        // Placed as a vector, it is the way in the output again: not as a normal, which would lean the other way.
        let placed = into.transform_vector3(said).normalize();
        assert!(placed.distance(DVec3::from_array(touch.way)) < 1e-12);
        let normal = into
            .inverse()
            .transpose()
            .transform_vector3(said)
            .normalize();
        assert!(normal.distance(placed) > 0.1, "{normal}");
    }
}
