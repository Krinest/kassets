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
use crate::solids::{Resting, Unrested, rests, too_many_at_one_place};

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
    let Some(root) = model.parts.get(at) else {
        return Ok(Vec::new());
    };
    let root = root.world.as_dmat4().inverse();
    let mut files: HashMap<Option<&str>, OfFile> = HashMap::new();
    // What a file says of a part, read once for all the occurrences of its output.
    let mut read: HashMap<(Option<&str>, String), Option<Read>> = HashMap::new();
    // Those of one model that is placed rest on each other in that model: by the first step of their paths.
    let mut groups: HashMap<String, u32> = HashMap::new();
    let (mut parts, mut of_group) = (Vec::new(), Vec::new());
    for part in at..end_of(model, at) {
        if !(ran.go_on)() {
            return Err(EngineError::Stopped);
        }
        let path = path_to((model, ran.made_of), &cutting.identities, at, part);
        let Some((id, through)) = path.split_last() else {
            continue;
        };
        let mut output: Option<&str> = None;
        for (depth, node) in through.iter().enumerate() {
            output = match (depth, output) {
                (0, _) => placed.get(node).copied(),
                (_, Some(output)) => building.placed_by(output, node),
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
            into: root * model.parts[part].world.as_dmat4(),
            envelopes: Arc::clone(envelopes),
        });
    }
    if groups.len() < 2 {
        return Ok(Vec::new());
    }

    // In the order of the parts, then of their pieces: the first of two is of the first part.
    let mut placed_envelopes = Vec::new();
    let mut of_piece = Vec::new();
    for (rank, part) in (0_u32..).zip(&parts) {
        for (number, envelope) in (0_u32..).zip(part.envelopes.iter()) {
            let positions = envelope.positions.iter();
            let positions = positions.map(|it| part.into.transform_point3(it.as_dvec3()).as_vec3());
            placed_envelopes.push(Surface {
                positions: positions.collect(),
                triangles: envelope.triangles.clone(),
                ..Surface::default()
            });
            of_piece.push((rank, number));
        }
    }
    let resting = placed_envelopes.iter().zip(&of_piece);
    let resting = resting.map(|(envelope, &(rank, _))| Resting {
        envelope,
        part: rank,
        group: of_group[rank as usize],
    });
    let resting: Vec<Resting> = resting.collect();
    let found = rests(&resting, ran.go_on).map_err(|why| match why {
        Unrested::Stopped => EngineError::Stopped,
        Unrested::TooLong(most) => {
            let names = most.map(|two| two.map(|rank| model.part_path(parts[rank as usize].part)));
            let names = names
                .as_ref()
                .map(|[one, other]| [one.as_str(), other.as_str()]);
            EngineError::Model(format!("{whose}{}", too_many_at_one_place(names)))
        }
    })?;

    let mut rows: BTreeMap<[u32; 2], Vec<[Number; 9]>> = BTreeMap::new();
    for touch in found {
        let [(one, piece), (other, its_piece)] = touch.pieces.map(|it| of_piece[it as usize]);
        let back = parts[one as usize].into.inverse();
        let centre = back.transform_point3(DVec3::from_array(touch.centre));
        let way = back
            .transform_vector3(DVec3::from_array(touch.way))
            .normalize_or_zero();
        let [x, y, z] = centre.to_array().map(|it| it as f32);
        let [a, b, c] = way.to_array().map(|it| it as f32);
        let row = [
            piece as f32,
            its_piece as f32,
            touch.area as f32,
            x,
            y,
            z,
            a,
            b,
            c,
        ];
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

fn not_read_back(output: Option<&str>, why: &str) -> EngineError {
    let of = output.map(|output| format!(" of {}", quoted(output)));
    let of = of.unwrap_or_default();
    EngineError::Model(format!("the pieces{of} cannot be read back: {why}"))
}
