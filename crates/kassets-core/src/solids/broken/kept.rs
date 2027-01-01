//! What a part is broken into, as bytes for the cache of the user, and back: see `docs/pieces.md`.
//!
//! What is read back is hostile. Each count is read as long as there are bytes, nothing is asked for before;
//! each number is read by its bits and is finite; each index is one of what it names, each mark one that the
//! breaking gives, and no piece is without a bit nor a bit without a face. The bits are made again from their
//! triangles and from their shapes, as the breaking made them.

use std::sync::Arc;

use glam::{DVec2, DVec3, Vec3};
use sha2::{Digest, Sha256};

use super::Contact;
use super::several::{Bit, BrokenPart, Inside, PartPiece};
use crate::model::Surface;
use crate::solids::mesh::Mesh;
use crate::solids::skin::{Face, Source, Vertex};
use crate::solids::{Budget, Made, Solid};

/// What a triangle inside is, when it is of no contact.
const JOINED: u32 = u32::MAX - 1;
const OTHER: u32 = u32::MAX;

impl Solid {
    /// All that it is, in a number: how its faces are put together, each number to the bit, where it is, and how
    /// it was made. Two that have one are broken alike, which [`Self::broken_from`] says only of two made alike.
    pub(crate) fn whole_number(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        match &self.geometry.source {
            Source::Skin(skin) => {
                hash.update("skin");
                skin.hash_into(&mut hash);
            }
            Source::Mesh(mesh) => {
                let mut bytes = b"mesh".to_vec();
                put_mesh(&mut bytes, mesh);
                hash.update(bytes);
            }
        }
        for bits in self.place.bits() {
            hash.update(bits.to_le_bytes());
        }
        hash.update(format!("{:?}", self.made).as_bytes());
        let mut number = [0; 32];
        number.copy_from_slice(&hash.finalize());
        number
    }

    /// A piece of it that the breaking made of these triangles, where it is and as it was made.
    fn piece_of(&self, mesh: Mesh) -> Self {
        let geometry = Arc::new(mesh.dress());
        let laid = self.made.laid.as_ref();
        let laid = laid.map(|laid| Arc::new(laid.completed(&geometry)));
        Self {
            geometry,
            place: self.place,
            made: Made {
                laid,
                ..self.made.clone()
            },
        }
    }
}

impl BrokenPart {
    /// Its bytes, for the cache of the user, with what breaking its `shapes` took of a budget that had `bound`
    /// looks. None when its bits could not be made again from them.
    pub(crate) fn kept(&self, shapes: &[Solid], (taken, bound): (&Budget, u64)) -> Option<Vec<u8>> {
        let mut to = Vec::new();
        for number in [taken.triangles, taken.bytes, taken.looks, bound] {
            to.extend(number.to_le_bytes());
        }
        put_count(&mut to, self.pieces.len());
        for piece in &self.pieces {
            put_count(&mut to, piece.bits.len());
            for bit in &piece.bits {
                let shape = shapes.get(bit.of as usize)?;
                let Source::Mesh(mesh) = &bit.shape.geometry.source else {
                    return None;
                };
                // It is made again where its shape is.
                if bit.shape.place.bits() != shape.place.bits() {
                    return None;
                }
                to.extend(bit.of.to_le_bytes());
                put_numbers(&mut to, [bit.volume]);
                put_count(&mut to, bit.inside.len());
                for inside in &bit.inside {
                    let number = match *inside {
                        Inside::Contact(at) if at < JOINED => at,
                        Inside::Contact(_) => return None,
                        Inside::Joined => JOINED,
                        Inside::Other => OTHER,
                    };
                    to.extend(number.to_le_bytes());
                }
                put_mesh(&mut to, mesh);
            }
            let Surface {
                material: None,
                positions,
                normals,
                tangents,
                uv_sets,
                colours,
                triangles,
            } = &piece.envelope
            else {
                return None;
            };
            if !tangents.is_empty() || !uv_sets.is_empty() || !colours.is_empty() {
                return None;
            }
            for points in [positions, normals] {
                put_count(&mut to, points.len());
                for point in points {
                    put_small(&mut to, point.to_array());
                }
            }
            put_count(&mut to, triangles.len());
            to.extend(triangles.iter().flatten().flat_map(|it| it.to_le_bytes()));
            put_numbers(&mut to, [piece.volume]);
            put_numbers(&mut to, piece.centre);
        }
        put_count(&mut to, self.contacts.len());
        for contact in &self.contacts {
            let Contact {
                pieces,
                area,
                centre,
                way,
                cracks,
            } = contact;
            to.extend(pieces.iter().flat_map(|it| it.to_le_bytes()));
            put_numbers(&mut to, [*area]);
            put_numbers(&mut to, *centre);
            put_numbers(&mut to, *way);
            put_count(&mut to, cracks.len());
            for [from, end] in cracks {
                put_small(&mut to, from.to_array());
                put_small(&mut to, end.to_array());
            }
        }
        Some(to)
    }

    /// What [`Self::kept`] wrote of these shapes, whose faces inside have the mark `inside`, with what breaking
    /// them took and the looks that were left then. None when anything in it is not what a breaking makes.
    pub(crate) fn from_kept(
        bytes: &[u8],
        shapes: &[Solid],
        inside: u32,
    ) -> Option<(Self, Budget, u64)> {
        let mut left = Left(bytes);
        let taken = Budget {
            triangles: left.whole()?,
            bytes: left.whole()?,
            looks: left.whole()?,
        };
        let bound = left.whole()?;
        let pieces = left.list(|left| {
            let bits = left.list(|left| left.bit(shapes, inside))?;
            let envelope = left.envelope()?;
            let [volume] = left.numbers()?;
            let centre = left.numbers()?;
            (!bits.is_empty() && volume > 0.0).then_some(PartPiece {
                bits,
                envelope,
                volume,
                centre,
            })
        })?;
        let count = pieces.len();
        let contacts = left.list(|left| {
            let pieces = [left.count()?, left.count()?];
            let [area] = left.numbers()?;
            let centre = left.numbers()?;
            let way = left.numbers()?;
            let cracks = left.list(|left| {
                let [from, end] = [left.small()?, left.small()?];
                Some([Vec3::from_array(from), Vec3::from_array(end)])
            })?;
            let is_whole = pieces.iter().all(|&piece| piece < count) && area >= 0.0;
            is_whole.then_some(Contact {
                pieces: pieces.map(|piece| piece as u32),
                area,
                centre,
                way,
                cracks,
            })
        })?;
        let is_there = |inside: &Inside| match *inside {
            Inside::Contact(at) => (at as usize) < contacts.len(),
            Inside::Joined | Inside::Other => true,
        };
        let is_whole = left.0.is_empty()
            && count > 0
            && pieces
                .iter()
                .flat_map(|piece| &piece.bits)
                .flat_map(|bit| &bit.inside)
                .all(is_there);
        is_whole.then_some((Self { pieces, contacts }, taken, bound))
    }
}

/// The points, the vertices and the faces, then whether it is open and how many cuts made it. Each number as
/// its bits.
fn put_mesh(to: &mut Vec<u8>, mesh: &Mesh) {
    let Mesh {
        points,
        vertices,
        faces,
        is_open,
        cuts,
    } = mesh;
    put_count(to, points.len());
    for point in points {
        put_numbers(to, point.to_array());
    }
    put_count(to, vertices.len());
    for vertex in vertices {
        let Vertex {
            place,
            normal,
            uv,
            around,
            piece,
        } = vertex;
        put_numbers(to, place.to_array());
        put_numbers(to, normal.to_array());
        put_numbers(to, uv.to_array());
        put_numbers(to, [*around]);
        to.extend(piece.to_le_bytes());
    }
    put_count(to, faces.len());
    for face in faces {
        let Face {
            points,
            spots,
            round,
            area,
            is_half,
            cut,
            mark,
        } = face;
        to.extend(points.iter().chain(spots).flat_map(|it| it.to_le_bytes()));
        let flags = round.iter().chain([is_half]).enumerate();
        let flags: u32 = flags.map(|(at, &is)| u32::from(is) << at).sum();
        to.extend(flags.to_le_bytes());
        put_numbers(to, area.to_array());
        to.extend(cut.to_le_bytes());
        to.extend(mark.to_le_bytes());
    }
    to.extend(u32::from(*is_open).to_le_bytes());
    to.extend(cuts.to_le_bytes());
}

fn put_numbers<const N: usize>(to: &mut Vec<u8>, numbers: [f64; N]) {
    to.extend(numbers.iter().flat_map(|it| it.to_bits().to_le_bytes()));
}

fn put_small<const N: usize>(to: &mut Vec<u8>, numbers: [f32; N]) {
    to.extend(numbers.iter().flat_map(|it| it.to_bits().to_le_bytes()));
}

/// One that is too large for its place makes an entry that is not read.
fn put_count(to: &mut Vec<u8>, count: usize) {
    to.extend(u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
}

/// What is left to read of an entry.
struct Left<'a>(&'a [u8]);

impl Left<'_> {
    fn some<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (some, left) = self.0.split_first_chunk()?;
        self.0 = left;
        Some(*some)
    }

    fn word(&mut self) -> Option<u32> {
        self.some().map(u32::from_le_bytes)
    }

    fn count(&mut self) -> Option<usize> {
        self.word().map(|it| it as usize)
    }

    fn whole(&mut self) -> Option<u64> {
        self.some().map(u64::from_le_bytes)
    }

    fn numbers<const N: usize>(&mut self) -> Option<[f64; N]> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = f64::from_bits(self.whole()?);
        }
        numbers.iter().all(|it| it.is_finite()).then_some(numbers)
    }

    fn small<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = f32::from_bits(self.word()?);
        }
        numbers.iter().all(|it| it.is_finite()).then_some(numbers)
    }

    /// A list of so many as it says. Nothing is asked for in advance: a count may be any number, and each
    /// one takes some bytes.
    fn list<T>(&mut self, mut each: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let mut all = Vec::new();
        for _ in 0..self.count()? {
            all.push(each(self)?);
        }
        Some(all)
    }

    /// A bit of one of `shapes`, whose faces are those of its shape and those inside, of the mark `inside`: as
    /// many of these as it says what they are.
    fn bit(&mut self, shapes: &[Solid], inside: u32) -> Option<Bit> {
        let of = self.word()?;
        let shape = shapes.get(of as usize)?;
        let [volume] = self.numbers()?;
        let kinds = self.list(|left| {
            Some(match left.word()? {
                JOINED => Inside::Joined,
                OTHER => Inside::Other,
                at => Inside::Contact(at),
            })
        })?;
        let mesh = self.mesh()?;
        let marks = shape.marks();
        let is_marked = |face: &&Face| face.mark == inside || marks.contains(&face.mark);
        let marked = mesh.faces.iter().filter(is_marked).count();
        let inside_count = mesh.faces.iter().filter(|face| face.mark == inside).count();
        let is_whole =
            !mesh.faces.is_empty() && marked == mesh.faces.len() && inside_count == kinds.len();
        is_whole.then(|| Bit {
            of,
            shape: shape.piece_of(mesh),
            volume,
            inside: kinds,
        })
    }

    fn mesh(&mut self) -> Option<Mesh> {
        let points = self.list(|left| Some(DVec3::from_array(left.numbers()?)))?;
        let vertices = self.list(|left| {
            Some(Vertex {
                place: DVec3::from_array(left.numbers()?),
                normal: DVec3::from_array(left.numbers()?),
                uv: DVec2::from_array(left.numbers()?),
                around: left.numbers::<1>()?[0],
                piece: left.word()?,
            })
        })?;
        let faces = self.list(|left| {
            let corners = [left.count()?, left.count()?, left.count()?];
            let spots = [left.count()?, left.count()?, left.count()?];
            let flags = left.word()?;
            let area = DVec3::from_array(left.numbers()?);
            let (cut, mark) = (left.word()?, left.word()?);
            let is_whole = corners.iter().all(|&at| at < points.len())
                && spots.iter().all(|&at| at < vertices.len())
                && flags < 1 << 4;
            is_whole.then(|| Face {
                points: corners.map(|at| at as u32),
                spots: spots.map(|at| at as u32),
                round: [0, 1, 2].map(|at| (flags >> at) & 1 != 0),
                area,
                is_half: (flags >> 3) & 1 != 0,
                cut,
                mark,
            })
        })?;
        let is_open = match self.word()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let cuts = self.word()?;
        Some(Mesh {
            points,
            vertices,
            faces,
            is_open,
            cuts,
        })
    }

    /// A convex form, by its corners, their normals, and its triangles.
    fn envelope(&mut self) -> Option<Surface> {
        let positions = self.list(|left| Some(Vec3::from_array(left.small()?)))?;
        let normals = self.list(|left| Some(Vec3::from_array(left.small()?)))?;
        let triangles = self.list(|left| Some([left.word()?, left.word()?, left.word()?]))?;
        let is_whole = (normals.is_empty() || normals.len() == positions.len())
            && !triangles.is_empty()
            && triangles
                .iter()
                .flatten()
                .all(|&at| (at as usize) < positions.len());
        is_whole.then(|| Surface {
            positions,
            normals,
            triangles,
            ..Surface::default()
        })
    }
}
