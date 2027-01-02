//! Makes the model of `kassets-core` from the part a script gave.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::iter;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::Model;
use kassets_core::Role;
use kassets_core::by_hand::standing::{Before, Given, Stand};
use kassets_core::glam::{Affine2, Vec2, Vec3};
use kassets_core::layout::{Signed, Signs};
use kassets_core::made_of::{End, Ends, MovedByHand};
use kassets_core::matters::{Breakable, Faces, Matter, NotBroken, Painted, cover};
use kassets_core::model::{
    BYTES_A_POINT, Channel, Dressed, Found, MOST_CORNERS, Map, Material, Mesh, NotConvex,
    Part as ModelPart, Ranks, Surface, Texture, TextureSource, Transparency, Volume, VolumeShape,
    Wrap, convex,
};
use kassets_core::solids::{Axis, BrokenPart, Budget, Place, Rope, Solid, sign_of};

use crate::check::Bench;
use crate::error::{Said, ScriptErrorKind};
use crate::instead::Tries;
use crate::library::weighed;
use crate::lines::{Calls, Lead, Shaped};
use crate::points::{self, Side};
use crate::remembered::{LaidFrom, MeshKey, Numbered};
use crate::things::{
    Carried, Content, FileModel, Grafted, Held, Image, Look, Noted, Part, Placed, Shape, Sign,
    Substance,
};
use crate::words::quoted;

/// What led to the shapes of a part, then to each of them in their order.
type Led = (Arc<[Shaped]>, Arc<[Calls]>);

/// The places that all the variants change, and the materials of the parts they are put on with their
/// layers, each time one is placed. Every look at the model goes through them.
const MOST_DRESSED: u64 = 2_000_000;

/// Parts, materials and textures come in the order of the script, each part after the one that holds
/// it. With what led to each part and what is noted of it, in the same order, and the numbers that its
/// materials give the engine, by their keys. `breaks` keeps the shapes of what is broken: see
/// [`Asked::breaks`](crate::Asked::breaks). `tries` makes again the occurrences that something is tried on.
pub fn model(
    root: &Part,
    bench: &Bench,
    breaks: bool,
    tries: Option<&mut Tries>,
) -> Result<Assembled, Said> {
    let mut assembly = Assembly {
        bench,
        tries,
        // Those of the shapes were counted as they were made, and what a model shows is counted with
        // its parts: this is for the copies of them that the model holds. One shape in many parts is
        // as many of them, so they are bounded as what is made, and not as what is shown.
        budget: Budget {
            triangles: bench.most_made,
            ..Budget::default()
        },
        model: Model::default(),
        ranks: Ranks::default(),
        meshes: HashMap::new(),
        numbers: HashMap::new(),
        materials: HashMap::new(),
        signs: HashMap::new(),
        laid: Signs::new(),
        textures: HashMap::new(),
        of_files: HashMap::new(),
        file_ranks: HashMap::new(),
        file_meshes: HashMap::new(),
        pictures_of_files: HashMap::new(),
        inside: Vec::new(),
        names: HashMap::new(),
        leads: Vec::new(),
        noted: Vec::new(),
        stands: Vec::new(),
        shaped: HashMap::new(),
        dressed: Vec::new(),
        volumes: HashMap::new(),
        outlined: 0,
        engines: BTreeMap::new(),
        looks: Vec::new(),
        matters: Vec::new(),
        matters_at: Vec::new(),
        matter_at: HashMap::new(),
        insides: Vec::new(),
        to_break: breaks.then(Vec::new),
        fixings: Vec::new(),
        by_script: HashMap::new(),
        ropes: HashMap::new(),
    };
    // One that gives back the part of another model holds the pieces of that one.
    let gives_its_own = root.given_by.as_ref().is_none_or(|all| all.len() == 1);
    assembly.add(root, None, gives_its_own)?;
    assembly.weigh_variants()?;
    assembly.key_files()?;
    assembly.keep_breakable()?;
    // Those inside were given first, and what holds them was given with them.
    let dressed = assembly.dressed.into_iter().map(|(it, _, _)| it);
    assembly.model.dressed = dressed.rev().collect();
    let signs = assembly.laid;
    // Those of a part come after those of the parts that it holds: they have the order of their points.
    let mut fixings = assembly.fixings;
    fixings.sort_by_key(|it| it.point);
    // Each mesh has one entry, which holds its index.
    let mut numbers = vec![String::new(); assembly.model.meshes.len()];
    for ((number, _), index) in assembly.numbers {
        numbers[index] = number;
    }
    let mut looks = assembly.looks;
    looks.resize(assembly.model.materials.len(), NotedLook::default());
    Ok((
        assembly.model,
        assembly.leads,
        assembly.noted,
        assembly.stands,
        assembly.engines,
        signs,
        looks,
        assembly
            .matters
            .into_iter()
            .zip(assembly.matters_at)
            .collect(),
        fixings,
        numbers,
        assembly.inside,
    ))
}

/// A model, what led to each part, what is noted of each, where each stands, the numbers for the engine,
/// the images laid with `:sign`, by their materials, what is noted of each material, the matters of the
/// parts, each with the script and the line that said it first, what the points hold, the
/// [number](Mesh::number) of each mesh, and
/// [where the textures inside a file come from](crate::Made::inside).
pub type Assembled = (
    Model,
    Vec<Lead>,
    Vec<Noted>,
    Vec<Stand>,
    BTreeMap<String, f32>,
    Signs,
    Vec<NotedLook>,
    Vec<(Matter, Option<(usize, u32)>)>,
    Vec<Fixed>,
    Vec<String>,
    Vec<Option<Inside>>,
);

/// What a point holds, by the ranks of the parts in the model.
pub struct Fixed {
    pub point: usize,
    /// None when a hand took away all that it held.
    pub ends: Option<Ends>,
    /// The script and the line that said it.
    pub at: Option<(usize, u32)>,
    pub by_hand: Option<Box<MovedByHand>>,
}

/// Where a picture that is inside a file that is placed comes from.
#[derive(Clone, Debug)]
pub struct Inside {
    /// The real paths of all that the file was read from, itself first. As long as none of them changes, the
    /// picture is the same.
    pub files: Arc<[PathBuf]>,
    /// The place of its texture in that file.
    pub at: usize,
}

/// What is said of a material, and that the model does not hold.
#[derive(Clone, Default)]
pub struct NotedLook {
    /// The identity that the script wrote for it, when it wrote one.
    pub id: Option<Arc<str>>,
    /// The script and the line that said it first.
    pub at: Option<(usize, u32)>,
    /// The real path of the file that it is from, and the key that it has in that file.
    pub of_file: Option<(Arc<Path>, String)>,
}

/// What a part holds in its own model, itself among them.
struct Holds {
    /// A shape that has the matter of the part.
    shape: bool,
    /// Another model, that a script makes.
    model: bool,
    /// It as it stands in the model, when it is not the one that was given: something is tried on it, or on what it
    /// holds.
    instead: Option<Part>,
}

struct Assembly<'a> {
    bench: &'a Bench,
    /// None when nothing is tried on an occurrence.
    tries: Option<&'a mut Tries>,
    budget: Budget,
    model: Model,
    ranks: Ranks,
    /// By what they are made of, and whether it is mirrored: the copies of a part share one.
    meshes: HashMap<(*const Content, bool), usize>,
    /// By their number, and whether they are mirrored: those that are the same to the last bit are one,
    /// whatever made them.
    numbers: HashMap<(String, bool), usize>,
    materials: HashMap<*const Look, usize>,
    /// Those of the signs, by the file of their image and the material they lie on.
    signs: HashMap<(PathBuf, Option<*const Look>), usize>,
    /// What each of them lays, by its index.
    laid: Signs,
    textures: HashMap<PathBuf, usize>,
    /// Those of the files that are placed, by the file and their place in it.
    of_files: HashMap<(*const FileModel, usize), usize>,
    /// The ranks of the materials of the files, in the same way: in the order of the file.
    file_ranks: HashMap<(*const FileModel, usize), usize>,
    /// The meshes of the files, and whether they are mirrored: several nodes of a file may share one.
    file_meshes: HashMap<(*const FileModel, usize, bool), usize>,
    pictures_of_files: HashMap<(*const FileModel, usize), usize>,
    /// Where the textures that are inside a file come from, by their places: those after the last one of
    /// them are not there.
    inside: Vec<Option<Inside>>,
    /// How many materials have each name: those of a file may have the name of another.
    names: HashMap<String, usize>,
    leads: Vec<Lead>,
    noted: Vec<Noted>,
    stands: Vec<Stand>,
    /// What led to the shapes of a part, which its copies share.
    shaped: HashMap<*const Content, Led>,
    /// Those that hold others first. With the file that the part is, when it is one.
    dressed: Vec<(Dressed, Rc<Placed>, Option<Rc<FileModel>>)>,
    /// What the points carry, as the meshes are kept: the copies of a part share one.
    volumes: HashMap<(*const Content, bool), Volume>,
    /// The triangles of the shapes of the volumes that were outlined: see
    /// [`MOST_OUTLINED`](kassets_core::model::MOST_OUTLINED).
    outlined: usize,
    /// What its materials are for the engine, by their keys.
    engines: BTreeMap<String, f32>,
    /// What is noted of each material, by its place: those after the last one of which something is are
    /// not there.
    looks: Vec<NotedLook>,
    /// Those that a part has, in the order they are met, and the place of each.
    matters: Vec<Matter>,
    /// The script and the line that said each first.
    matters_at: Vec<Option<(usize, u32)>>,
    matter_at: HashMap<*const Substance, usize>,
    /// For each of them, the material that it has inside.
    insides: Vec<Option<Rc<Look>>>,
    /// The parts that are broken, each with what it holds and whether it is mirrored. None when nobody asks.
    to_break: Option<Vec<(usize, Rc<Content>, bool)>>,
    fixings: Vec<Fixed>,
    /// Where the script alone puts each piece that a hand moved, in what holds it.
    by_script: HashMap<usize, Place>,
    /// The lines of the ropes, as the meshes are kept: the copies of a part share one.
    ropes: HashMap<(*const Content, bool), Option<Arc<Rope>>>,
}

impl Assembly<'_> {
    /// `parent` is the index of the part this one is in, and `holds_pieces` whether a hand can move an
    /// occurrence that is there: not in the model of another one.
    ///
    /// Gives what it holds that its matter may break.
    fn add(
        &mut self,
        part: &Part,
        parent: Option<usize>,
        holds_pieces: bool,
    ) -> Result<Holds, Said> {
        self.bench.go_on()?;
        // A name of a file has no end, and it is copied for each part.
        self.bench.keep(part.name.len().saturating_mul(2))?;
        let rank = match part.content.rank {
            Some(rank) => rank,
            None => self.ranks.next(parent, &part.name),
        };
        let given = part;
        let again = match self.tries.as_deref_mut() {
            Some(tries) => tries.again(given, (parent, rank), &self.model, self.bench)?,
            None => None,
        };
        let part = again.as_ref().map_or(given, |again| &again.part);
        let holder = parent.map(|parent| &self.stands[parent]);
        let made = given.given_by.as_ref().and_then(|all| all.first());
        let made = made.filter(|_| holds_pieces && holder.is_some());
        let is_piece = made.is_some();
        let stand = Stand {
            given: made.map(|made| {
                let before = given.before.as_deref().copied();
                Box::new(Given {
                    before: before.unwrap_or(Before {
                        place: given.place,
                        is_added: false,
                    }),
                    left: made.place,
                    remade: again.as_ref().map(|again| again.made_at),
                })
            }),
            ..Stand::of(&part.place, holder)
        };
        let mirrored = stand.mirrored;
        let index = self.model.parts.len();
        let before = given.before.as_deref().filter(|before| !before.is_added);
        if let Some(before) = before.filter(|before| before.place != given.place) {
            // With what is tried on it, as it is.
            let place = match &again {
                Some(again) => before.place.instead(&again.made_at[0], &again.made_at[1]),
                None => Some(before.place),
            };
            let place = place.map(|place| Stand::of(&place, holder).local);
            self.by_script.extend(place.map(|place| (index, place)));
        }
        let mesh = self.mesh(&part.content, mirrored)?;
        let volume = self.volume(&part.content, mirrored)?;
        self.model.parts.push(ModelPart {
            name: part.name.to_string(),
            rank,
            parent,
            local: stand.local.matrix(),
            world: stand.world.matrix(),
            mesh,
            volume,
        });
        let own = part.named.iter().chain([&part.content.calls]);
        // One that is made again is called by no line: those of the assembly led to the first.
        let own = own.chain(again.as_ref().map(|_| &given.content.calls));
        let (shapes, each) = self.shaped(&part.content);
        let lead = Lead {
            own: own.cloned().collect(),
            shapes,
            each,
        };
        self.leads.push(lead);
        let rope = self.rope(&part.content, mirrored)?;
        self.stands.push(stand);
        let matter = self.matter(part, parent);
        let not_broken = self.not_broken(part, parent, matter);
        let is_broken = mesh.is_some()
            && not_broken.is_none()
            && matter.is_some_and(|at| self.matters[at].pieces.is_some());
        if let Some(all) = self.to_break.as_mut().filter(|_| is_broken) {
            all.push((index, Rc::clone(&part.content), mirrored));
        }
        self.noted.push(Noted {
            label: part.label.clone(),
            id: part.id.clone(),
            is_point: part.content.is_point,
            role: part.content.role.clone(),
            apart: part.apart,
            matter,
            not_broken,
            breakable: None,
            given_by: part.given_by.clone(),
            mirrored,
            rope,
            gone: Vec::new(),
        });
        self.dress(part, index)?;
        let holds_pieces = holds_pieces && !is_piece;
        let mut holds = Holds {
            shape: mesh.is_some(),
            model: false,
            instead: None,
        };
        let mut holding: Vec<(usize, &Part)> = Vec::new();
        let mut tried: Vec<(usize, Part)> = Vec::new();
        for (at, thing) in part.content.things.iter().enumerate() {
            match thing {
                Held::Part(part) => {
                    let next = self.model.parts.len();
                    let its = self.add(part, Some(index), holds_pieces)?;
                    if part.holds.is_some() {
                        holding.push((next, part));
                    }
                    match part.given_by.as_ref().and_then(|all| all.first()) {
                        // A file is said by itself.
                        Some(given) => holds.model |= given.home.file.is_none(),
                        None => {
                            holds.shape |= its.shape && part.matter.is_none();
                            holds.model |= its.model;
                        }
                    }
                    tried.extend(its.instead.map(|now| (at, now)));
                }
                Held::Gone(gone) => {
                    let rank = self.ranks.next(Some(index), &gone.name);
                    if gone.id.is_some() {
                        // There, and where what the parts came from is said.
                        self.bench.keep(64 + gone.name.len())?;
                        let away = (Rc::clone(&gone.name), rank);
                        self.noted[index].gone.push(away);
                    }
                }
                Held::Shape(_) | Held::Mesh(_) => {}
            }
        }
        let own = matter.filter(|_| part.matter.is_some());
        let is_asked = own.is_some_and(|at| self.matters[at].pieces.is_some());
        if is_asked && holds.model && !holds.shape {
            self.noted[index].not_broken = Some(NotBroken::Placed);
        }
        let now = match tried.is_empty() {
            true => None,
            false => Some(self.with(part, tried)?),
        };
        let around = now.as_ref().map_or(&part.content, |now| &now.content);
        for (at, point) in holding {
            self.fix((point, at), (&part.content, around), index)?;
        }
        holds.instead = now.or_else(|| again.map(|again| again.part));
        Ok(holds)
    }

    /// A part with these in the place of what it was given at the same ranks.
    fn with(&self, part: &Part, tried: Vec<(usize, Part)>) -> Result<Part, Said> {
        let mut things = part.content.things.clone();
        self.bench.keep(things.len() * size_of::<Held>())?;
        for (at, now) in tried {
            things[at] = Held::Part(now);
        }
        let weight = weighed(&part.name, &things, self.bench)?;
        Ok(Part {
            content: Rc::new(part.content.with(things, weight)),
            ..part.clone()
        })
    }

    /// Notes what a point holds, once all that is in the part around it is there: the parts are in the model in the
    /// order that they are found in. That part was `given`, and is `around` with what is tried.
    ///
    /// The places go from one to the other through what is between them, and never through the model: each occurrence
    /// has then the same to the last bit, wherever it is.
    fn fix(
        &mut self,
        (point, at): (&Part, usize),
        (given, around): (&Rc<Content>, &Rc<Content>),
        holder: usize,
    ) -> Result<(), Said> {
        let Some(holding) = &point.holds else {
            return Ok(());
        };
        self.bench.go_on()?;
        self.bench.keep(1_024)?;
        let found = points::ends(around, holding, &point.name, self.bench);
        if let (Err(_), Some(tries), false) = (&found, &self.tries, Rc::ptr_eq(given, around)) {
            let paths = points::changed((given, around), holding, self.bench)?;
            let holder_path = self.model.part_path(holder);
            let paths = paths.iter().map(|path| format!("{holder_path}/{path}"));
            tries.blame_for(&paths.collect::<Vec<_>>(), holder, self.bench);
        }
        let (one, other) = found?;
        let place = self.stands[at].local;
        let end = |under: usize| {
            let part = holder + under;
            let of_part = self.place_in(part, holder);
            let end = End::of(part, &place, &of_part);
            end.ok_or_else(|| Said {
                at: holding.at,
                ..Said::failed(format!(
                    "the {} {} holds {}, which is flattened by what holds it: it has no place there",
                    points::what(holding),
                    quoted(&point.name),
                    quoted(&self.model.parts[part].name)
                ))
            })
        };
        let ends = match (one, other) {
            (Side::There(one), Some(Side::There(other))) => {
                Some(Ends::Between([end(one)?, end(other)?]))
            }
            (Side::There(one), None) => Some(Ends::Anchored(end(one)?)),
            (Side::There(left), Some(Side::Gone { path, is_rope }))
            | (Side::Gone { path, is_rope }, Some(Side::There(left))) => {
                self.bench.keep(path.len())?;
                Some(Ends::Undone {
                    end: end(left)?,
                    gone: path.into(),
                    was_rope: is_rope,
                })
            }
            (Side::Gone { .. }, None | Some(Side::Gone { .. })) => None,
        };
        let by_hand = ends
            .as_ref()
            .and_then(|ends| self.by_hand(ends, at, holder));
        self.fixings.push(Fixed {
            point: at,
            ends,
            at: holding.at,
            by_hand,
        });
        Ok(())
    }

    /// What a hand changed of what a point holds in `holder`, by the pieces that it moved. None when it moved none.
    fn by_hand(&self, ends: &Ends, point: usize, holder: usize) -> Option<Box<MovedByHand>> {
        if self.by_script.is_empty() {
            return None;
        }
        let mut pieces = Vec::new();
        for part in ends.all().iter().map(|end| end.part).chain([point]) {
            let holders = iter::successors(Some(part), |&part| self.model.parts[part].parent);
            let holders = holders.take_while(|&part| part != holder);
            for piece in holders.filter(|part| self.by_script.contains_key(part)) {
                if !pieces.contains(&piece) {
                    pieces.push(piece);
                }
            }
        }
        if pieces.is_empty() {
            return None;
        }
        let place = |part: usize| {
            let local = |part: usize| {
                self.by_script
                    .get(&part)
                    .unwrap_or(&self.stands[part].local)
            };
            self.place_by(part, holder, local)
        };
        let point = place(point);
        let ends = ends.put(|end| End::of(end.part, &point, &place(end.part)))?;
        Some(Box::new(MovedByHand { pieces, ends }))
    }

    /// Where a part is in one that is around it, or that is itself.
    fn place_in(&self, part: usize, around: usize) -> Place {
        self.place_by(part, around, |part| &self.stands[part].local)
    }

    /// The same, when each part is there in what holds it.
    fn place_by<'a>(
        &self,
        part: usize,
        around: usize,
        local: impl Fn(usize) -> &'a Place,
    ) -> Place {
        let (mut place, mut at) = (Place::HERE, part);
        while at != around {
            place = place.inside(local(at));
            match self.model.parts[at].parent {
                Some(parent) => at = parent,
                None => break,
            }
        }
        place
    }

    /// What a part is made of: what it says, or else what the part that holds it is made of. It does not go
    /// down into a model that is placed, a file too: that one is an output of its own for an engine, the same
    /// wherever it is placed. A point and a volume have none.
    fn matter(&mut self, part: &Part, holder: Option<usize>) -> Option<usize> {
        if part.content.is_point || part.content.volume.is_some() {
            return None;
        }
        let Some(said) = &part.matter else {
            let holder = holder.filter(|_| part.given_by.is_none())?;
            return self.noted[holder].matter;
        };
        let next = self.matters.len();
        let at = *self.matter_at.entry(Rc::as_ptr(said)).or_insert(next);
        if at == next {
            self.matters.push(said.matter.clone());
            self.matters_at.push(said.at);
            self.insides.push(said.inside.clone());
        }
        Some(at)
    }

    /// Why a part is not broken into the pieces that its matter asks for, or a file into those of what
    /// holds it.
    fn not_broken(
        &self,
        part: &Part,
        holder: Option<usize>,
        matter: Option<usize>,
    ) -> Option<NotBroken> {
        let is_asked =
            |matter: Option<usize>| matter.is_some_and(|at| self.matters[at].pieces.is_some());
        let given = part.given_by.as_ref().and_then(|all| all.first());
        if given.is_some_and(|given| given.home.file.is_some()) {
            let around = holder.and_then(|holder| self.noted[holder].matter);
            return is_asked(around).then_some(NotBroken::File);
        }
        if !is_asked(matter) {
            return None;
        }
        let shapes = part.content.things.iter().filter_map(|thing| match thing {
            Held::Shape(shape) => Some(shape),
            Held::Part(_) | Held::Mesh(_) | Held::Gone(_) => None,
        });
        // The signs of a shape are cut in its faces: they are none of these.
        let shapes: Vec<&Shape> = shapes.collect();
        match shapes[..] {
            [] => None,
            [shape] if shape.solid.is_rope() => Some(NotBroken::Rope),
            [shape] if shape.solid.is_open() => Some(NotBroken::Open),
            _ if shapes.iter().any(|shape| shape.solid.is_open()) => {
                Some(NotBroken::OneOpen(shapes.len()))
            }
            [shape] => {
                let pieces = matter.and_then(|at| self.matters[at].breaks_into())?;
                let is_whole = shape.solid.stays_whole(pieces);
                is_whole.then(|| NotBroken::too_large(&shape.solid, pieces))
            }
            // Each of them is a piece at least, but for one as small as a bolt.
            _ => {
                let pieces = matter.and_then(|at| self.matters[at].breaks_into())?;
                let solids: Vec<Solid> = shapes.iter().map(|it| it.solid.clone()).collect();
                let go_on = || self.bench.go_on().is_ok();
                let is_one = BrokenPart::stays_in_one(&solids, pieces, &go_on);
                is_one.then_some(NotBroken::Tied(pieces))
            }
        }
    }

    /// Keeps the shapes of the parts that are broken. It comes after all the parts: a material that is only
    /// inside changes the rank of no other one.
    fn keep_breakable(&mut self) -> Result<(), Said> {
        for (index, content, mirrored) in self.to_break.take().into_iter().flatten() {
            self.bench.go_on()?;
            let mut shapes = Vec::new();
            for thing in &content.things {
                let Held::Shape(shape) = thing else {
                    continue;
                };
                self.bench.go_on()?;
                let marks = shape.solid.marks();
                self.bench
                    .keep(size_of::<Painted>() + marks.len() * size_of::<Faces>())?;
                let faces = marks.into_iter().map(|mark| Faces {
                    mark,
                    material: self.material_of(shape, mark),
                    pattern: pattern_on(shape, shape.solid.under(mark)),
                    cover: match sign_on(shape, mark) {
                        Some(Sign::Material(look)) => Some(covering(look)),
                        Some(Sign::Image(_)) | None => None,
                    },
                });
                let faces = faces.collect();
                let paint = shape.paint.as_ref().map(|look| self.material(look));
                shapes.push(Painted {
                    shape: placed(shape, mirrored),
                    faces,
                    paint,
                });
            }
            if shapes.is_empty() {
                continue;
            }
            let matter = self.noted[index].matter;
            let inside = matter.and_then(|at| self.insides[at].clone());
            let breakable = Breakable {
                shapes,
                inside: inside.map(|look| self.material(&look)),
            };
            self.noted[index].breakable = Some(Arc::new(breakable));
        }
        Ok(())
    }

    /// Notes the variants that a part was given with.
    fn dress(&mut self, part: &Part, index: usize) -> Result<(), Said> {
        for given in part.given_by.iter().flat_map(|all| all.iter()) {
            let Some(variant) = &given.variant else {
                continue;
            };
            let Some(changes) = &variant.changes else {
                continue;
            };
            self.bench.keep(128)?;
            let file = given.home.file.as_ref();
            let dressed = Dressed {
                part: index,
                name: given.name.to_string(),
                changes: Arc::clone(changes),
                // Once the materials of the file are all there.
                keys: Arc::from([]),
                holder: file.is_some_and(|it| it.holder),
            };
            let file = file.map(|it| Rc::clone(&it.model));
            self.dressed.push((dressed, Rc::clone(variant), file));
        }
        Ok(())
    }

    /// Refuses variants that change too much. A part has its layers once for each of its materials.
    fn weigh_variants(&self) -> Result<(), Said> {
        if self.dressed.is_empty() {
            return Ok(());
        }
        // What each part shows with all it holds, which comes after it.
        let mut shown = vec![0_u64; self.model.parts.len()];
        for (at, part) in self.model.parts.iter().enumerate().rev() {
            let mesh = part.mesh.map(|mesh| self.model.meshes[mesh].surfaces.len());
            shown[at] += mesh.unwrap_or_default().max(1) as u64;
            if let Some(parent) = part.parent {
                shown[parent] += shown[at];
            }
        }
        let weights = self.dressed.iter();
        let weights = weights.map(|(it, by, _)| {
            let weight = by.places + shown[it.part] * (1 + by.layers);
            (it.part, weight)
        });
        let weights: Vec<(usize, u64)> = weights.collect();
        if weights.iter().map(|(_, weight)| weight).sum::<u64>() > MOST_DRESSED {
            if let Some(tries) = self.tries.as_deref() {
                tries.blame(&weights, MOST_DRESSED, &self.model, self.bench);
            }
            return Err(Said {
                kind: ScriptErrorKind::TooMuchMemory,
                ..Said::failed("the variants that are placed change too many parts")
            });
        }
        Ok(())
    }

    /// The variants of a file name its materials by the keys they have in it. Those of one file are
    /// shared by all its occurrences.
    fn key_files(&mut self) -> Result<(), Said> {
        let mut known: HashMap<*const FileModel, Arc<[(usize, String)]>> = HashMap::new();
        for (dressed, _, file) in &mut self.dressed {
            let Some(file) = file else {
                continue;
            };
            let at = Rc::as_ptr(file);
            if let Some(keys) = known.get(&at) {
                dressed.keys = Arc::clone(keys);
                continue;
            }
            let of_file = self.of_files.iter().filter(|((it, _), _)| *it == at);
            let keys =
                of_file.map(|((_, material), index)| (*index, file.model.material_key(*material)));
            let keys: Arc<[(usize, String)]> = keys.collect();
            let bytes = keys.iter().map(|(_, key)| key.len() + 32).sum::<usize>();
            self.bench.keep(bytes)?;
            known.insert(at, Arc::clone(&keys));
            dressed.keys = keys;
        }
        Ok(())
    }

    /// None when the part has no shape of its own.
    fn mesh(&mut self, content: &Rc<Content>, mirrored: bool) -> Result<Option<usize>, Said> {
        let key = (Rc::as_ptr(content), mirrored);
        if let Some(&known) = self.meshes.get(&key) {
            return Ok(Some(known));
        }
        let grafted = content.things.iter().find_map(|thing| match thing {
            Held::Mesh(grafted) => Some(grafted),
            Held::Shape(_) | Held::Part(_) | Held::Gone(_) => None,
        });
        let of_file = grafted.map(|it| (Rc::as_ptr(&it.file), it.mesh, mirrored));
        if let Some(&known) = of_file.and_then(|it| self.file_meshes.get(&it)) {
            self.meshes.insert(key, known);
            return Ok(Some(known));
        }
        let mesh = match grafted {
            Some(grafted) => Numbered::of(Mesh {
                name: grafted.file.model.meshes[grafted.mesh].name.clone(),
                surfaces: self.grafted(grafted, mirrored)?,
            }),
            None => self.laid_mesh(content, mirrored)?,
        };
        let Some(mesh) = mesh else {
            return Ok(None);
        };
        let next = self.model.meshes.len();
        let index = *self
            .numbers
            .entry((mesh.number.clone(), mirrored))
            .or_insert(next);
        if index == next {
            self.model.meshes.push(Arc::unwrap_or_clone(mesh).mesh);
        }
        self.meshes.insert(key, index);
        if let Some(of_file) = of_file {
            self.file_meshes.insert(of_file, index);
        }
        Ok(Some(index))
    }

    /// The line of the rope that a part draws, in the mirror when its shapes are.
    fn rope(&mut self, content: &Rc<Content>, mirrored: bool) -> Result<Option<Arc<Rope>>, Said> {
        let key = (Rc::as_ptr(content), mirrored);
        if let Some(known) = self.ropes.get(&key) {
            return Ok(known.clone());
        }
        let shape = content.things.iter().find_map(|thing| match thing {
            Held::Shape(shape) if shape.solid.is_rope() => Some(shape),
            Held::Shape(_) | Held::Part(_) | Held::Mesh(_) | Held::Gone(_) => None,
        });
        let rope = shape.and_then(|shape| placed(shape, mirrored).rope());
        if let Some(rope) = &rope {
            self.bench.keep(rope.line.len().saturating_mul(32))?;
        }
        let rope = rope.map(Arc::new);
        self.ropes.insert(key, rope.clone());
        Ok(rope)
    }

    /// What a point carries. A shape is made as those of a mesh are, from what may be made, and a
    /// mirror turns it as it turns them: its triangles still look out. A box is its own mirror.
    fn volume(&mut self, content: &Rc<Content>, mirrored: bool) -> Result<Option<Volume>, Said> {
        let Some(carried) = &content.volume else {
            return Ok(None);
        };
        let key = (Rc::as_ptr(content), mirrored);
        if let Some(known) = self.volumes.get(&key) {
            return Ok(Some(known.clone()));
        }
        self.bench.go_on()?;
        let name = quoted(&content.name);
        let mesh = match carried {
            Carried::Given(given @ Volume::Box(_)) => return Ok(Some(self.keep(key, given))),
            Carried::Given(given @ Volume::Shape(_)) if !mirrored => {
                return Ok(Some(self.keep(key, given)));
            }
            Carried::Given(Volume::Shape(shape)) => {
                let mesh = &shape.mesh;
                let bytes = mesh
                    .surfaces
                    .iter()
                    .map(|it| it.positions.len() * (12 + 12) + it.triangles.len() * 12);
                let bytes = bytes.sum::<usize>() as u64;
                let triangles = mesh.triangle_count() as u64;
                match self.budget.bytes.checked_sub(bytes) {
                    Some(left) if triangles <= self.budget.triangles => {
                        self.budget.bytes = left;
                        self.budget.triangles -= triangles;
                    }
                    _ => {
                        return Err(Said {
                            kind: ScriptErrorKind::TooMuchMemory,
                            ..Said::failed(format!(
                                "the volume {name} of a file makes the model too large"
                            ))
                        });
                    }
                }
                let mut mesh = mesh.clone();
                mesh.surfaces.iter_mut().for_each(mirror);
                mesh
            }
            Carried::Shape { shape, is_convex } => {
                let made = placed(shape, mirrored).surfaces(|_| None, &mut self.budget);
                let made = made.map_err(|refusal| {
                    let said = Said::from(refusal);
                    Said {
                        what: format!("the volume {name}: {}", said.what),
                        ..said
                    }
                })?;
                let mut surfaces = made.into_iter().map(|(_, surface)| surface);
                let mut first = surfaces.next().unwrap_or_default();
                surfaces.for_each(|surface| join(&mut first, surface));
                let mesh = Mesh {
                    name: content.name.to_string(),
                    surfaces: vec![first],
                };
                if *is_convex {
                    self.convex(&mesh, &name)?
                } else {
                    mesh
                }
            }
        };
        let volume = Volume::Shape(Arc::new(VolumeShape::new(mesh, &mut self.outlined)));
        Ok(Some(self.keep(key, &volume)))
    }

    /// The convex form around a shape, made from what may be made: a mirror makes it after the
    /// shape is turned, so that its triangles look out.
    fn convex(&self, mesh: &Mesh, name: &str) -> Result<Mesh, Said> {
        let points = mesh.surfaces.iter().map(|it| it.positions.len() as u64);
        let bytes = points.sum::<u64>().saturating_mul(BYTES_A_POINT);
        if bytes > self.budget.bytes {
            return Err(Said {
                kind: ScriptErrorKind::TooMuchMemory,
                ..Said::failed(format!(
                    "the convex form of the volume {name} needs more memory than allowed"
                ))
            });
        }
        let mut stopped = None;
        let made = convex(mesh, || match self.bench.go_on() {
            Ok(()) => true,
            Err(said) => {
                stopped = Some(said);
                false
            }
        });
        made.map_err(|why| match why {
            NotConvex::Flat => Said::failed(format!(
                "the volume {name} is flat, or nearly: it has no convex form. Give the shape some thickness, or leave out convex"
            )),
            NotConvex::TooManyCorners(count) => Said::failed(format!(
                "the convex form of the volume {name} has {count} corners, and an engine takes {MOST_CORNERS} at most: give the shape fewer sides"
            )),
            NotConvex::Stopped => stopped.take().unwrap_or_else(|| Said::failed("it is stopped")),
        })
    }

    fn keep(&mut self, key: (*const Content, bool), volume: &Volume) -> Volume {
        self.volumes.insert(key, volume.clone());
        volume.clone()
    }

    /// That of the shapes of a part: the one that was laid from the same shapes before, when it is known. None
    /// when the part has none.
    fn laid_mesh(
        &mut self,
        content: &Content,
        mirrored: bool,
    ) -> Result<Option<Arc<Numbered>>, Said> {
        let remembered = self.bench.remembered.as_ref();
        let known = remembered.and_then(|it| Some((it, self.mesh_key(content, mirrored)?)));
        if let Some((remembered, key)) = &known
            && let Some(mesh) = remembered.mesh(key, &mut self.budget)
        {
            return Ok(Some(mesh));
        }
        let before = self.budget.clone();
        let mesh = Numbered::of(Mesh {
            name: content.name.to_string(),
            surfaces: self.surfaces(content, mirrored)?,
        });
        if let (Some((remembered, key)), Some(mesh)) = (known, &mesh) {
            remembered.keep_mesh(key, mesh, (&before, &self.budget));
        }
        Ok(mesh)
    }

    /// All that the mesh of a part is laid from. None when it has no shape, or one that no run finds again.
    fn mesh_key(&mut self, content: &Content, mirrored: bool) -> Option<MeshKey> {
        let mut shapes = Vec::new();
        for thing in &content.things {
            let Held::Shape(shape) = thing else {
                continue;
            };
            // One that is told has no cut and no sign: all its faces are of the mark 0. Its material takes
            // its place in the model here, in the order that laying the shapes gives them.
            shapes.push(LaidFrom {
                told: shape.solid.told()?,
                material: self.material_of(shape, 0),
                pattern: pattern_on(shape, 0).map(f64::to_bits),
            });
        }
        shapes.shrink_to_fit();
        (!shapes.is_empty()).then(|| MeshKey {
            name: content.name.to_string(),
            mirrored,
            shapes,
        })
    }

    /// Those of the shapes of a part, one for each material.
    fn surfaces(&mut self, content: &Content, mirrored: bool) -> Result<Vec<Surface>, Said> {
        let mut surfaces: Vec<Surface> = Vec::new();
        // The faces of a sign have a set of coordinates more than others that its material is on.
        let mut by_material: HashMap<(Option<usize>, usize), usize> = HashMap::new();
        for thing in &content.things {
            let Held::Shape(shape) = thing else {
                continue;
            };
            self.bench.go_on()?;
            let pattern = |mark| pattern_on(shape, mark);
            let made = placed(shape, mirrored).surfaces(pattern, &mut self.budget);
            let made = made.map_err(|refusal| {
                let said = Said::from(refusal);
                let name = quoted(&content.name);
                Said {
                    what: format!("the mesh of the part {name}: {}", said.what),
                    ..said
                }
            })?;
            for (mark, mut surface) in made {
                let material = self.material_of(shape, mark);
                if let Some(Sign::Material(look)) = sign_on(shape, mark) {
                    cover(&mut surface, covering(look));
                }
                let key = (material, surface.uv_sets.len());
                match by_material.get(&key) {
                    Some(&at) => join(&mut surfaces[at], surface),
                    None => {
                        by_material.insert(key, surfaces.len());
                        surfaces.push(Surface {
                            material,
                            ..surface
                        });
                    }
                }
            }
        }
        Ok(surfaces)
    }

    /// Those of a mesh of a file, as it was read. Its copy is counted as a shape is.
    fn grafted(&mut self, grafted: &Grafted, mirrored: bool) -> Result<Vec<Surface>, Said> {
        let file = &grafted.file;
        let mesh = &file.model.meshes[grafted.mesh];
        let triangles = mesh.triangle_count() as u64;
        let bytes = mesh.surfaces.iter().map(|it| {
            let uvs: usize = it.uv_sets.iter().map(Vec::len).sum();
            let points = it.positions.len() * (12 + 12) + it.tangents.len() * 16;
            points + uvs * 8 + it.colours.len() * 16 + it.triangles.len() * 12
        });
        let bytes = bytes.sum::<usize>() as u64;
        match self.budget.bytes.checked_sub(bytes) {
            Some(left) if triangles <= self.budget.triangles => {
                self.budget.bytes = left;
                self.budget.triangles -= triangles;
            }
            _ => {
                let name = quoted(&mesh.name);
                return Err(Said {
                    kind: ScriptErrorKind::TooMuchMemory,
                    ..Said::failed(format!(
                        "the mesh {name} of a file makes the model too large"
                    ))
                });
            }
        }
        let mut surfaces = Vec::with_capacity(mesh.surfaces.len());
        for surface in &mesh.surfaces {
            self.bench.go_on()?;
            let material = surface.material.map(|at| self.file_material(file, at));
            let mut surface = Surface {
                material,
                ..surface.clone()
            };
            if mirrored {
                mirror(&mut surface);
            }
            surfaces.push(surface);
        }
        Ok(surfaces)
    }

    /// A material of a file, named after it.
    fn file_material(&mut self, file: &Rc<FileModel>, at: usize) -> usize {
        let key = (Rc::as_ptr(file), at);
        if let Some(&known) = self.of_files.get(&key) {
            return known;
        }
        if !self.file_ranks.contains_key(&key) {
            self.rank_file(file);
        }
        let source = &file.model.materials[at];
        let name = file_material_name(file, at);
        let rank = match self.file_ranks.get(&key) {
            Some(&rank) => rank,
            None => self.rank_of(&name),
        };
        let mut material = Material {
            rank,
            name,
            ..source.clone()
        };
        for map in [
            &mut material.base_color_map,
            &mut material.opacity_map,
            &mut material.metallic_map,
            &mut material.roughness_map,
            &mut material.normal_map,
            &mut material.occlusion_map,
            &mut material.emissive_map,
        ]
        .into_iter()
        .flatten()
        {
            map.texture = self.file_picture(file, map.texture);
        }
        let index = self.model.materials.len();
        self.model.materials.push(material);
        self.looks.resize(index, NotedLook::default());
        self.looks.push(NotedLook {
            of_file: Some((Arc::clone(&file.path), file.model.material_key(at))),
            ..NotedLook::default()
        });
        self.of_files.insert(key, index);
        index
    }

    /// Ranks the materials that the parts of a file wear, in the order of the file: they keep it among
    /// those of the same name, whichever comes first in the model.
    fn rank_file(&mut self, file: &Rc<FileModel>) {
        let model = &file.model;
        let meshes = model.parts.iter().filter_map(|it| it.mesh);
        let surfaces = meshes.flat_map(|mesh| &model.meshes[mesh].surfaces);
        let worn: BTreeSet<usize> = surfaces.filter_map(|it| it.material).collect();
        for at in worn {
            let rank = self.rank_of(&file_material_name(file, at));
            self.file_ranks.insert((Rc::as_ptr(file), at), rank);
        }
    }

    fn file_picture(&mut self, file: &Rc<FileModel>, at: usize) -> usize {
        let key = (Rc::as_ptr(file), at);
        if let Some(&known) = self.pictures_of_files.get(&key) {
            return known;
        }
        let index = self.model.textures.len();
        let texture = file.model.textures[at].clone();
        if matches!(texture.source, TextureSource::Embedded(_)) {
            self.inside.resize(index, None);
            self.inside.push(Some(Inside {
                files: Arc::clone(&file.files),
                at,
            }));
        }
        self.model.textures.push(texture);
        self.pictures_of_files.insert(key, index);
        index
    }

    /// From 1, among the materials of the same name.
    fn rank_of(&mut self, name: &str) -> usize {
        let count = self.names.entry(name.to_owned()).or_default();
        *count += 1;
        *count
    }

    /// What led to the shapes of a part whose mesh is made, then to each of them in their order: its materials are
    /// known.
    fn shaped(&mut self, content: &Rc<Content>) -> Led {
        let key = Rc::as_ptr(content);
        if let Some((known, each)) = self.shaped.get(&key) {
            return (Arc::clone(known), Arc::clone(each));
        }
        let mut all: Vec<Shaped> = Vec::new();
        let mut each: Vec<Calls> = Vec::new();
        let mut seen = HashSet::new();
        for thing in &content.things {
            let Held::Shape(shape) = thing else {
                continue;
            };
            each.push(Arc::clone(&shape.calls));
            for mark in shape.solid.marks() {
                let material = self.material_of(shape, mark);
                // Those that are alike are one: most shapes of a loop end here.
                if !seen.insert((material, Arc::as_ptr(&shape.calls))) {
                    continue;
                }
                let calls = Arc::clone(&shape.calls);
                match all.iter_mut().find(|it| it.material == material) {
                    Some(known) => known.calls.push(calls),
                    None => all.push(Shaped {
                        material,
                        calls: vec![calls],
                    }),
                }
            }
        }
        let all: Arc<[Shaped]> = all.into();
        let each: Arc<[Calls]> = each.into();
        let both = (Arc::clone(&all), Arc::clone(&each));
        self.shaped.insert(key, both);
        (all, each)
    }

    /// That of the faces of a mark of a shape: of a sign, of a cut, or of the shape.
    fn material_of(&mut self, shape: &Shape, mark: u32) -> Option<usize> {
        let under = look_of(shape, shape.solid.under(mark));
        match sign_on(shape, mark) {
            Some(Sign::Image(image)) => Some(self.sign(image, under)),
            Some(Sign::Material(look)) => {
                let index = self.material(look);
                self.model.materials[index].is_apart = true;
                Some(index)
            }
            None => under.map(|look| self.material(look)),
        }
    }

    /// The material of a sign: the one it lies on, whose colour is the image, on the second set of
    /// coordinates. Without one picture, an image is not mixed with what is under it: its alpha is not
    /// looked at. It hides what is under it, however seen through or glowing that is: what it keeps of
    /// the surface is its relief, roughness and metal.
    fn sign(&mut self, image: &Rc<Image>, under: Option<&Look>) -> usize {
        let key = (image.file.clone(), under.map(std::ptr::from_ref));
        if let Some(&known) = self.signs.get(&key) {
            return known;
        }
        let under_at = under.map(|look| self.material(look));
        let under = match under_at {
            Some(at) => self.model.materials[at].clone(),
            None => Material::default(),
        };
        let name = image.file.file_stem().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let material = Material {
            rank: self.rank_of(&name),
            name,
            base_color: Vec3::ONE,
            base_color_map: Some(Map {
                texture: self.picture(&image.file),
                channel: Channel::Rgb,
                uv_set: 1,
                uv_transform: Affine2::IDENTITY,
                wrap: [Wrap::Clamp; 2],
            }),
            opacity: 1.0,
            opacity_map: None,
            transparency: Transparency::Opaque,
            transmission: 0.0,
            emissive: Vec3::ZERO,
            emissive_map: None,
            is_apart: false,
            ..under
        };
        let index = self.model.materials.len();
        self.model.materials.push(material);
        self.signs.insert(key, index);
        let signed = Signed {
            image: image.file.clone(),
            pixels: image.pixels,
            under: under_at,
        };
        self.laid.insert(index, signed);
        index
    }

    /// The texture of a file, once for all the materials that wear it.
    fn picture(&mut self, file: &Path) -> usize {
        let next = self.model.textures.len();
        let texture = *self.textures.entry(file.to_path_buf()).or_insert(next);
        if texture == next {
            let name = file.file_stem().unwrap_or_default();
            self.model.textures.push(Texture {
                name: name.to_string_lossy().into_owned(),
                source: TextureSource::File(file.to_path_buf()),
                found: Some(Found::Path),
            });
        }
        texture
    }

    fn material(&mut self, look: &Look) -> usize {
        if let Some(&known) = self.materials.get(&std::ptr::from_ref(look)) {
            return known;
        }
        let neutral = Material::default();
        let said = &look.said;
        let has = |role| {
            let packed = said.textures.contains_key(&Role::Packed);
            said.textures.contains_key(&role) || packed && role != Role::Colour
        };
        // A picture gives its whole value.
        let number = |said: Option<f64>, role, else_: f32| match said {
            Some(said) => said as f32,
            None if has(role) => 1.0,
            None => else_,
        };
        let material = Material {
            name: look.name.clone(),
            rank: self.rank_of(&look.name),
            base_color: match said.tint {
                Some(tint) => tint.linear(),
                None if has(Role::Colour) => Vec3::ONE,
                None => neutral.base_color,
            },
            base_color_map: self.map(look, Role::Colour),
            normal_map: self.map(look, Role::Normal),
            roughness: number(said.roughness, Role::Roughness, neutral.roughness),
            roughness_map: self.map(look, Role::Roughness),
            metallic: number(said.metallic, Role::Metallic, neutral.metallic),
            metallic_map: self.map(look, Role::Metallic),
            occlusion_map: self.map(look, Role::Occlusion),
            opacity: said
                .opacity
                .map_or(neutral.opacity, |opacity| opacity as f32),
            // The holes are in the alpha of the picture of the colour, laid as it is.
            opacity_map: said.cutout.and_then(|_| {
                let colour = self.map(look, Role::Colour)?;
                Some(Map {
                    channel: Channel::Alpha,
                    ..colour
                })
            }),
            // The colour of a light is written as a tint is: it is linear in the model.
            emissive: match said.glow {
                Some(glow) => glow.linear() * said.strength.map_or(1.0, |it| it as f32),
                None => neutral.emissive,
            },
            transparency: match (said.opacity, said.cutout) {
                (_, Some(cutout)) => Transparency::Cutout(cutout as f32),
                (Some(_), None) => Transparency::Blend,
                (None, None) => Transparency::Opaque,
            },
            ..neutral
        };
        if let Some(number) = said.engine {
            self.engines.insert(material.key(), number as f32);
        }
        let index = self.model.materials.len();
        self.model.materials.push(material);
        self.materials.insert(std::ptr::from_ref(look), index);
        let id = look.said.id.as_deref().map(Arc::from);
        self.looks.resize(index, NotedLook::default());
        self.looks.push(NotedLook {
            id,
            at: look.at,
            of_file: None,
        });
        index
    }

    /// The picture of a role: its own, or the one where three are packed.
    fn map(&mut self, look: &Look, role: Role) -> Option<Map> {
        let textures = &look.said.textures;
        let own = textures.get(&role).map(|file| (file, false));
        let in_packed = matches!(role, Role::Occlusion | Role::Roughness | Role::Metallic);
        let packed = textures.get(&Role::Packed).filter(|_| in_packed);
        let (file, is_packed) = own.or(packed.map(|file| (file, true)))?;
        let texture = self.picture(file);
        Some(Map {
            texture,
            channel: role.channel(is_packed),
            uv_set: 0,
            uv_transform: Affine2::from_scale(Vec2::splat((1.0 / pattern_of(look)) as f32)),
            wrap: [Wrap::Repeat; 2],
        })
    }
}

/// The name of a material of a file, after the file.
fn file_material_name(file: &FileModel, at: usize) -> String {
    match file.model.materials[at].name.as_str() {
        "" => file.stem.clone(),
        name => format!("{name} ({})", file.stem),
    }
}

/// The material of the faces of a mark: those of a cut that was given none are of the shape. That of
/// a sign is the one under it: see [`Assembly::material_of`].
fn look_of(shape: &Shape, mark: u32) -> Option<&Look> {
    let inside = mark
        .checked_sub(1)
        .and_then(|at| shape.insides.get(at as usize));
    inside.map(|look| &**look).or(shape.paint.as_deref())
}

/// What the sign of a mark shows. None for the faces that are of no sign.
fn sign_on(shape: &Shape, mark: u32) -> Option<&Sign> {
    sign_of(mark).and_then(|sign| shape.signs.get(sign))
}

/// The shape as the mesh of its part has it, in a mirror or not.
fn placed(shape: &Shape, mirrored: bool) -> Solid {
    match mirrored {
        true => shape.solid.mirrored(Axis::X),
        false => shape.solid.clone(),
    }
}

/// What [`cover`] takes off for a material: nothing without a picture.
fn covering(look: &Look) -> f32 {
    match look.said.textures.is_empty() {
        true => 1.0,
        false => pattern_of(look) as f32,
    }
}

/// The length of the pattern that the faces of a mark are laid with. None without a picture: their
/// coordinates are metres, as they are.
fn pattern_on(shape: &Shape, mark: u32) -> Option<f64> {
    let look = look_of(shape, mark);
    let look = look.filter(|look| !look.said.textures.is_empty());
    look.map(pattern_of)
}

/// How long the pictures of a material are, in metres.
fn pattern_of(look: &Look) -> f64 {
    look.said.pattern.unwrap_or(1.0)
}

fn join(to: &mut Surface, from: Surface) {
    let first = to.positions.len() as u32;
    to.positions.extend(from.positions);
    to.normals.extend(from.normals);
    for (to, from) in to.uv_sets.iter_mut().zip(from.uv_sets) {
        to.extend(from);
    }
    let triangles = from.triangles.into_iter();
    to.triangles
        .extend(triangles.map(|triangle| triangle.map(|index| index + first)));
}

/// As in a mirror across X: the corners of the triangles turn the other way.
fn mirror(surface: &mut Surface) {
    for point in &mut surface.positions {
        point.x = -point.x;
    }
    for normal in &mut surface.normals {
        normal.x = -normal.x;
    }
    // The bitangent is mirrored too: the cross product of two mirrored vectors is turned round.
    for tangent in &mut surface.tangents {
        tangent.x = -tangent.x;
        tangent.w = -tangent.w;
    }
    for triangle in &mut surface.triangles {
        triangle.swap(1, 2);
    }
}
