//! Reads FBX, binary or text, recent or old, through the C library `ufbx`.
//! [`write`](write()) makes one.
//!
//! The library is given bytes and opens no file. It calls nothing of Kassets back, so that no panic
//! can cross it, and what it gives is checked again here: an index that leads nowhere is an error
//! or a finding, never a read out of bounds.
//!
//! No reference it gives is null, as the options that allow it (`connect_broken_elements`,
//! `allow_unsafe`, the names left as they are) are not used.
//!
//! It works in a thread of its own. Some of its loops grow with the square of what they read, and
//! nothing can stop them: past [`Limits::time`] the thread is left to itself, and the file is
//! refused. A panic goes through as if there were no thread.
//!
//! What cannot be shown but leaves the rest right is a finding. What contradicts itself is an
//! error, that names the object or the mesh. An error of the library itself has no place: it only
//! knows the file as a whole.

mod geometry;
mod material;
mod text;
pub(crate) mod write;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::{panic, thread};

use glam::{DMat4, DQuat, DVec3, Vec3};
use ufbx::{
    Allocator, AllocatorOpts, CoordinateAxes, Element, ElementType, ErrorType, FileFormat,
    IndexErrorHandling, InheritMode, LoadOpts, MirrorAxis, Node, PivotHandling, Prop, PropFlags,
    PropType, Scene, SceneRoot, SpaceConversion, WarningType,
};

use self::write::VOLUME;
pub(crate) use self::write::{document, moves};
pub use self::write::{write, write_beside, write_volumes};
use crate::Limits;
use crate::folder::Folder;
use crate::glb::disk::GENERATOR;
use crate::memory::Memory;
use crate::model::{
    DEEPEST, Mesh, Model, Part, RawPart, WRONG_VOLUME, take_volumes, too_deep, tree, volume_of,
};
use crate::report::{About, FindingKind, Findings, Named, Problem, ReadErrorKind, quoted};
use crate::solids::grouped;
use crate::textures::Draft;

/// The library asks for memory by large pieces: a file that needs more of them is a trap.
const MOST_ALLOCATIONS: usize = 1_000_000;

/// How a binary file starts. The others are text.
const BINARY: &[u8] = b"Kaydara FBX Binary";

/// The one of a main thread, whichever thread asks.
const STACK: usize = 8 << 20;

pub(crate) fn read(
    folder: &Folder,
    file: &Path,
    bytes: Vec<u8>,
    limits: &Limits,
) -> Result<Draft, Problem> {
    let time = limits.time;
    let (answer, wait) = mpsc::sync_channel(1);
    let (folder, file, limits) = (folder.clone(), file.to_owned(), limits.clone());
    let work = move || {
        // Nobody listens any more when it took too long.
        let _ = answer.send(read_here(&folder, &file, &bytes, &limits));
    };
    let thread = thread::Builder::new().name("fbx".into()).stack_size(STACK);
    let thread = thread.spawn(work).map_err(|error| {
        let what = format!("the file cannot be read: {error}");
        Problem::new(ReadErrorKind::Unreadable, "", what)
    })?;
    match wait.recv_timeout(time) {
        Ok(read) => read,
        Err(RecvTimeoutError::Timeout) => {
            let what = format!("it takes more than {} seconds to read", time.as_secs_f32());
            Err(Problem::new(ReadErrorKind::TooLarge, "", what))
        }
        Err(RecvTimeoutError::Disconnected) => match thread.join() {
            Err(cause) => panic::resume_unwind(cause),
            Ok(()) => unreachable!("the thread answers before it ends"),
        },
    }
}

fn read_here(
    folder: &Folder,
    file: &Path,
    bytes: &[u8],
    limits: &Limits,
) -> Result<Draft, Problem> {
    let scene = load(bytes, limits).or_else(|problem| {
        // One that is too large would be again.
        let clean = match problem.kind {
            ReadErrorKind::Damaged => text::without_stray_numbers(bytes),
            _ => None,
        };
        clean.map_or(Err(problem), |clean| load(&clean, limits))
    })?;
    if !bytes.starts_with(BINARY) && text::is_cut(bytes) {
        return Err(Problem::damaged("", "the file is cut"));
    }
    let held = scene.metadata.result_memory_used as u64;
    let mut reader = Reader {
        scene: &scene,
        findings: Findings::default(),
        memory: Memory {
            left: limits.memory.saturating_sub(held),
        },
        limits,
        named: Named::default(),
    };
    let from = file.parent().unwrap_or(folder.root());
    let textures = reader.textures(folder, from)?;
    let (materials, bare) = reader.materials(&textures);
    let (parts, meshes) = reader.parts()?;
    reader.report_what_is_not_read();
    let named = reader.named;
    Ok(Draft {
        model: Model {
            parts,
            meshes,
            materials,
            textures: textures.list,
            // Listed even though their curves are not loaded.
            animated: !scene.anim_stacks.is_empty(),
            zones: None,
            dressed: Vec::new(),
        },
        findings: reader.findings,
        lost: textures.lost,
        bare,
        about: Box::new(move |place| named.get(place)),
    })
}

fn load(bytes: &[u8], limits: &Limits) -> Result<SceneRoot, Problem> {
    // Half for what the library keeps, half for its work. Zero would mean no limit.
    let half = usize::try_from(limits.memory / 2).unwrap_or(usize::MAX);
    let allocator = || AllocatorOpts {
        memory_limit: half.max(1),
        allocation_limit: MOST_ALLOCATIONS,
        ..own_allocator()
    };
    let options = LoadOpts {
        temp_allocator: allocator(),
        result_allocator: allocator(),
        file_format: FileFormat::Fbx,
        load_external_files: false,
        ignore_animation: true,
        skip_skin_vertices: true,
        skip_mesh_parts: true,
        use_blender_pbr_material: true,
        index_error_handling: IndexErrorHandling::NoIndex,
        // From the hard edges and the smoothing groups when there are some, flat otherwise.
        generate_missing_normals: true,
        node_depth_limit: DEEPEST,
        target_axes: CoordinateAxes::right_handed_y_up(),
        target_unit_meters: 1.0,
        // On the objects at the root, for now: see `space`.
        space_conversion: SpaceConversion::AdjustTransforms,
        handedness_conversion_axis: MirrorAxis::X,
        // The origin of a part is the point it turns around.
        pivot_handling: PivotHandling::AdjustToRotationPivot,
        ..LoadOpts::default()
    };
    ufbx::load_memory(bytes, options).map_err(|error| {
        let problem = refused(&error);
        // The library is told that the file is FBX, so as not to read it as something else.
        if problem.kind != ReadErrorKind::TooLarge && !bytes.is_empty() && !says_fbx(bytes) {
            return Problem::new(ReadErrorKind::NotRead, "", "it is not an FBX file");
        }
        problem
    })
}

/// Every FBX file names its format in its first lines, binary or text.
fn says_fbx(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(1_024)];
    start.windows(3).any(|word| word == b"FBX")
}

/// The one of the C library, that calls nothing of Rust.
fn own_allocator() -> AllocatorOpts {
    AllocatorOpts {
        allocator: Allocator::Libc,
        ..AllocatorOpts::default()
    }
}

fn refused(error: &ufbx::Error) -> Problem {
    let (kind, what) = match error.type_ {
        ErrorType::MemoryLimit | ErrorType::AllocationLimit | ErrorType::OutOfMemory => (
            ReadErrorKind::TooLarge,
            "the model needs more memory than allowed".to_owned(),
        ),
        ErrorType::NodeDepthLimit => (ReadErrorKind::TooLarge, too_deep()),
        ErrorType::UnsupportedVersion => (
            ReadErrorKind::NotRead,
            "this version of FBX is not read".to_owned(),
        ),
        ErrorType::EmptyFile => (ReadErrorKind::Damaged, "the file is empty".to_owned()),
        ErrorType::TruncatedFile => (ReadErrorKind::Damaged, "the file is cut".to_owned()),
        // It has no type of its own.
        _ if &*error.description == "Cyclic node hierarchy" => (
            ReadErrorKind::Damaged,
            "an object of the tree contains itself".to_owned(),
        ),
        _ => (
            ReadErrorKind::Damaged,
            format!("the file is damaged: {}", detail(error)),
        ),
    };
    Problem::new(kind, "", what)
}

/// What the library says of an error: its title, which is often only that it failed, then the check
/// that did not pass and where it is in the library.
fn detail(error: &ufbx::Error) -> String {
    let mut detail = error.description.to_string();
    let info = error.info();
    if !info.is_empty() {
        detail.push_str(&format!(", {}", quoted(info)));
    }
    // The first one is where it failed, the next ones who called it.
    if let Some(frame) = error.stack.first().filter(|_| error.stack_size > 0) {
        let (check, function, line) = (&frame.description, &frame.function, frame.source_line);
        detail.push_str(&format!(" ({check}, in {function}, ufbx.c line {line})"));
    }
    detail
}

struct Reader<'a> {
    scene: &'a Scene,
    findings: Findings,
    memory: Memory,
    limits: &'a Limits,
    /// The materials, the objects that are parts, and the meshes, each at the first part it is on.
    named: Named,
}

/// What makes a mesh of the model: one of the file, moved in its object, with its materials.
#[derive(PartialEq, Eq, Hash)]
struct MeshKey {
    mesh: u32,
    geometry: [u64; 16],
    materials: Vec<u32>,
}

impl Reader<'_> {
    /// The tree of the objects, and the meshes they use.
    fn parts(&mut self) -> Result<(Vec<Part>, Vec<Mesh>), Problem> {
        let scene = self.scene;
        let space = space(scene);
        let back = space.inverse();
        let mut raw = Vec::new();
        // The object each part comes from, for the errors.
        let mut origin: Vec<&Node> = Vec::new();
        let mut meshes: Vec<Mesh> = Vec::new();
        let mut known = HashMap::new();
        let mut triangles = 0_u64;
        // The objects whose mesh is a volume.
        let mut marked = Vec::new();

        // The last one is the next: the children are pushed backwards.
        let mut next: Vec<(&Node, Option<usize>)> = Vec::new();
        next.extend(scene.root_node.children.iter().rev().map(|n| (&**n, None)));
        while let Some((node, parent)) = next.pop() {
            let here = place("Model", &node.element);
            self.report_node(node, &here);
            let mesh = match node.mesh.as_deref() {
                Some(mesh) => {
                    triangles = triangles.saturating_add(mesh.num_triangles as u64);
                    self.check_triangles(triangles, &here)?;
                    // Its place in the object, that the objects under it do not follow.
                    let geometry = space * matrix(&node.geometry_to_node);
                    let materials = if node.materials.is_empty() {
                        &mesh.materials
                    } else {
                        &node.materials
                    };
                    let materials: Vec<u32> =
                        materials.iter().map(|m| m.element.typed_id).collect();
                    let key = MeshKey {
                        mesh: mesh.element.typed_id,
                        geometry: geometry.to_cols_array().map(f64::to_bits),
                        materials,
                    };
                    let index = match known.get(&key) {
                        Some(&index) => index,
                        None => {
                            meshes.push(self.mesh(mesh, &geometry, &key.materials)?);
                            known.insert(key, meshes.len() - 1);
                            meshes.len() - 1
                        }
                    };
                    Some(index)
                }
                None => None,
            };
            let (volume, is_volume) = self.volume(node, &here, &space);
            let part = raw.len();
            if is_volume {
                marked.push(part);
            }
            raw.push(RawPart {
                name: node.element.name.to_string(),
                parent,
                local: local(node, &space, &back).as_mat4(),
                mesh,
                hidden: false,
                volume,
            });
            origin.push(node);
            next.extend(node.children.iter().rev().map(|n| (&**n, Some(part))));
        }
        // As in a file that is cut before it says which object has which mesh.
        if meshes.is_empty() && !scene.meshes.is_empty() {
            let what = "the meshes of the file are on no object: they are not shown";
            self.findings.add(FindingKind::Damaged, "Geometry", what);
        }
        // What shows nothing in a file of Kassets was a part when it was written.
        let (mut parts, part_of) = tree(raw, is_ours(scene)).map_err(|part| {
            let what = "its place is not a number, or is far too large";
            Problem::damaged(place("Model", &origin[part].element), what)
        })?;
        take_volumes(&mut parts, &mut meshes, &part_of, &marked, &mut self.memory)?;
        for (node, part) in origin.into_iter().zip(part_of) {
            let Some(part) = part else { continue };
            let mut name = |kind, element: &Element| {
                let id = element.element_id;
                self.named.add(place(kind, element), id, About::Part(part));
            };
            name("Model", &node.element);
            if let Some(mesh) = node.mesh.as_deref() {
                name("Geometry", &mesh.element);
            }
        }
        Ok((parts, meshes))
    }

    /// The box that an object carries, when it says one that is right, in the space of its part, and
    /// whether its mesh is a volume.
    fn volume(&mut self, node: &Node, place: &str, space: &DMat4) -> (Option<Vec3>, bool) {
        let Some(said) = node.element.props.find_prop(VOLUME) else {
            return (None, false);
        };
        // The mark of a mesh is a switch that is on: a number that is 1 is none, as in a GLB.
        let is_mark = said.type_ == PropType::Boolean && said.value_int == 1;
        if !node.children.is_empty() || (node.mesh.is_some() && !is_mark) {
            let what = "a volume on an object that shows a mesh or holds others is left out: a \
                        volume is a point";
            self.findings.add(FindingKind::NotRead, place, what);
            return (None, false);
        }
        if is_mark && node.mesh.is_some() {
            return (None, true);
        }
        (self.sides(said, place, space), false)
    }

    fn sides(&mut self, said: &Prop, place: &str, space: &DMat4) -> Option<Vec3> {
        let is_three = said.flags.has_any(PropFlags::VALUE_VEC3);
        let value = &said.value_vec4;
        let sides = DVec3::new(value.x, value.y, value.z);
        let is_right = is_three && sides.is_finite() && sides.cmpgt(DVec3::ZERO).all();
        // Along the axes of the object, in the unit of the file, as its shapes: the space of the
        // parts may turn them.
        let turned = space.transform_vector3(sides).abs();
        let volume = volume_of(turned.to_array()).filter(|_| is_right);
        if volume.is_none() {
            self.findings.add(FindingKind::Damaged, place, WRONG_VOLUME);
        }
        volume
    }

    fn check_triangles(&self, count: u64, place: &str) -> Result<(), Problem> {
        let most = self.limits.triangles;
        if count > most {
            let what = format!("the model has more than {} triangles", grouped(most));
            return Err(Problem::new(ReadErrorKind::TooLarge, place, what));
        }
        Ok(())
    }

    fn report_node(&mut self, node: &Node, place: &str) {
        let mut not_read = |what: &str| self.findings.add(FindingKind::NotRead, place, what);
        if !node.visible {
            not_read("an object hidden in the file is shown");
        }
        let mut meshes = 0;
        for attribute in &node.all_attribs {
            match attribute.type_ {
                ElementType::Mesh => meshes += 1,
                ElementType::LineCurve
                | ElementType::NurbsCurve
                | ElementType::NurbsSurface
                | ElementType::NurbsTrimSurface
                | ElementType::ProceduralGeometry => {
                    not_read("curves and surfaces that are not polygons are left out");
                }
                ElementType::LodGroup => {
                    not_read("the levels of detail of an object are all shown");
                }
                _ => {}
            }
        }
        if meshes > 1 {
            not_read("only one of the meshes of an object is shown");
        }
        if let Some(mesh) = node.mesh.as_deref() {
            if !mesh.skin_deformers.is_empty() {
                not_read("the skeleton is not read: the mesh is shown as it was modelled");
            }
            if !mesh.blend_deformers.is_empty() {
                not_read("the shapes a mesh can take (morph targets) are not read");
            }
            if !mesh.cache_deformers.is_empty() {
                not_read("a mesh moved by another file is shown as it was modelled");
            }
        }
    }

    fn report_what_is_not_read(&mut self) {
        let scene = self.scene;
        // Those that Kassets wrote are the movements of a script, which is where they are read.
        if !scene.anim_curves.is_empty() && !is_ours(scene) {
            let what = "animations are not read";
            // The word glTF uses: whoever sorts the findings asks for one.
            self.findings.add(FindingKind::NotRead, "animations", what);
        }
        for warning in &scene.metadata.warnings {
            let (kind, what) = match warning.type_ {
                WarningType::UnsupportedVersion => {
                    let what = "this version of FBX is not known: some of it may be missing";
                    (FindingKind::NotRead, what)
                }
                WarningType::MissingPolygonMapping => {
                    let what = "values of a mesh are laid out in a way that is not read";
                    (FindingKind::NotRead, what)
                }
                WarningType::TruncatedArray | WarningType::MissingGeometryData => {
                    (FindingKind::Damaged, "values of a mesh are missing")
                }
                WarningType::BadUnicode => {
                    let what = "a name holds characters that are not valid";
                    (FindingKind::Damaged, what)
                }
                WarningType::BadBase64Content => (
                    FindingKind::Damaged,
                    "a picture inside the model is damaged",
                ),
                WarningType::BadElementConnectedToRoot => {
                    let what = "something is at the root of the file that should not be";
                    (FindingKind::Damaged, what)
                }
                // Nothing is missing because of the others.
                _ => continue,
            };
            let element = scene.elements.get(warning.element_id as usize);
            let place = element.map(|element| place("Object", element));
            self.findings.add(kind, place.unwrap_or_default(), what);
        }
    }
}

/// Where something is, in the words of the file: `Model "seat"`.
fn place(kind: &str, element: &Element) -> String {
    if element.name.is_empty() {
        format!("{kind} number {}", element.typed_id)
    } else {
        format!("{kind} {}", quoted(&element.name))
    }
}

/// From the space of an object to the one of its parent, once both are changed by `space`.
fn local(node: &Node, space: &DMat4, back: &DMat4) -> DMat4 {
    let Some(parent) = node.parent.as_deref().filter(|parent| !parent.is_root) else {
        return matrix(&node.node_to_world) * *back;
    };
    let mut local = matrix(&node.node_to_parent);
    if node.inherit_mode != InheritMode::Normal {
        // It does not follow the size of its parent as a matrix would: its place in the world says
        // where it is.
        let parent = matrix(&parent.node_to_world);
        if parent.determinant() != 0.0 {
            local = parent.inverse() * matrix(&node.node_to_world);
        }
    }
    *space * local * *back
}

/// From the space the file gives to its objects and meshes to the one of the parts: metres, Y up.
///
/// The axes and the unit of a file are put on the objects at the root, which are then right in the
/// world, but keep a size of 0.01 or a turn of 90 degrees that nobody gave them. The same change on
/// every object and every mesh takes it away, and moves nothing. What it has to be depends on the
/// tool: most model in the axes and the unit the file declares; Blender models in metres with Z up
/// whatever it declares, and turns and sizes the objects at the root. So the file is asked: the
/// change is the one that leaves the least on those objects. A file of Kassets is as it declares, and
/// is not asked: a part that is turned or large was made so.
fn space(scene: &Scene) -> DMat4 {
    let declared = scene.metadata.root_rotation;
    let declared = DQuat::from_xyzw(declared.x, declared.y, declared.z, declared.w);
    let unit = scene.metadata.root_scale;
    let up = declared.inverse() * DVec3::Y;

    let is_ours = is_ours(scene);
    let shown = objects_that_lead_to_a_mesh(scene);
    let (mut upright, mut sized) = (0_i64, 0_i64);
    for node in &scene.root_node.children {
        if is_ours || !shown.contains(&node.element.typed_id) {
            continue;
        }
        let world = matrix(&node.node_to_world);
        let height = |axis: DVec3| world.transform_vector3(axis).normalize_or_zero().y;
        upright += votes(height(DVec3::Z) > height(up) + 1e-6);
        let size = world.determinant().abs().cbrt();
        if size > 0.0 && size.is_finite() && unit > 0.0 {
            sized += votes(size.ln().abs() + 1e-6 < (size / unit).ln().abs());
        }
    }
    let turn = if upright > 0 {
        DQuat::from_rotation_x(-std::f64::consts::FRAC_PI_2)
    } else {
        declared
    };
    let scale = if sized > 0 || unit <= 0.0 { 1.0 } else { unit };
    DMat4::from_scale_rotation_translation(DVec3::splat(scale), turn, DVec3::ZERO)
}

fn is_ours(scene: &Scene) -> bool {
    scene.metadata.creator == GENERATOR
}

fn votes(yes: bool) -> i64 {
    if yes { 1 } else { -1 }
}

fn objects_that_lead_to_a_mesh(scene: &Scene) -> HashSet<u32> {
    let mut found = HashSet::new();
    for node in scene.nodes.iter().filter(|node| node.mesh.is_some()) {
        let mut at = Some(&**node);
        while let Some(node) = at {
            // Those above are known already.
            if !found.insert(node.element.typed_id) {
                break;
            }
            at = node.parent.as_deref();
        }
    }
    found
}

fn matrix(m: &ufbx::Matrix) -> DMat4 {
    DMat4::from_cols_array(&[
        m.m00, m.m10, m.m20, 0.0, //
        m.m01, m.m11, m.m21, 0.0, //
        m.m02, m.m12, m.m22, 0.0, //
        m.m03, m.m13, m.m23, 1.0,
    ])
}
