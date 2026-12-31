//! FBX files read as models. The small files are written by the tests, as text: what is tested can
//! be read here. The binary ones are the demo chair, and what Blender writes by default.

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_6};
use std::fmt::{Display, Write};
use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use kassets_core::facts::Facts;
use kassets_core::glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4};
use kassets_core::model::{
    Channel, Map, Material, Mesh, Surface, TextureSource, Transparency, Wrap,
};
use kassets_core::{
    FindingKind, Folder, Limits, Model, ReadError, ReadErrorKind, Reading, read_model,
};
use tempfile::TempDir;

mod common;

// ---------------------------------------------------------------- a file written as text

/// The axis that goes up, the one to the front, the one to the right, each with its sign.
const Y_UP: [i32; 6] = [1, 1, 2, 1, 0, 1];
const Z_UP: [i32; 6] = [2, 1, 1, -1, 0, 1];
const Y_UP_LEFT_HANDED: [i32; 6] = [1, 1, 2, -1, 0, 1];

/// In the `UnitScaleFactor` of a file: how many centimetres its unit has.
const METRE: f64 = 100.0;

const PLATE: i64 = 1;

struct Fbx {
    creator: &'static str,
    axes: [i32; 6],
    unit: f64,
    objects: String,
    links: String,
}

impl Fbx {
    fn new() -> Self {
        Self {
            creator: "Kassets tests",
            axes: Y_UP,
            unit: METRE,
            objects: String::new(),
            links: String::new(),
        }
    }

    fn object(&mut self, class: &str, id: i64, name: &str, kind: &str, body: &str) -> &mut Self {
        writeln!(
            self.objects,
            "\t{class}: {id}, \"{class}::{name}\", \"{kind}\" {{\n{body}\t}}"
        )
        .unwrap();
        self
    }

    /// A mesh of polygons, that are counter-clockwise when their front is seen.
    fn geometry(
        &mut self,
        id: i64,
        points: &[[f64; 3]],
        polygons: &[&[i64]],
        layers: &str,
    ) -> &mut Self {
        let points: Vec<f64> = points.iter().flatten().copied().collect();
        let mut corners = Vec::new();
        for polygon in polygons {
            let (last, others) = polygon.split_last().unwrap();
            corners.extend(others);
            // The last corner of a polygon is written this way.
            corners.push(-last - 1);
        }
        let body = array("Vertices", &points) + &array("PolygonVertexIndex", &corners) + layers;
        self.object("Geometry", id, "mesh", "Mesh", &body)
    }

    /// An object under another one, or at the root when it is under 0.
    fn model(&mut self, id: i64, parent: i64, name: &str, properties: &str) -> &mut Self {
        self.object("Model", id, name, "Mesh", &props(properties));
        self.link(id, parent)
    }

    fn link(&mut self, child: i64, parent: i64) -> &mut Self {
        writeln!(self.links, "\tC: \"OO\",{child},{parent}").unwrap();
        self
    }

    fn material(&mut self, id: i64, name: &str, shading: &str, properties: &str) -> &mut Self {
        let body = format!("\t\tShadingModel: \"{shading}\"\n") + &props(properties);
        self.object("Material", id, name, "", &body)
    }

    /// A picture in a role of a material.
    fn texture(&mut self, id: i64, relative: &str, material: i64, role: &str) -> &mut Self {
        self.texture_with(id, "", relative, material, role, "")
    }

    fn texture_with(
        &mut self,
        id: i64,
        absolute: &str,
        relative: &str,
        material: i64,
        role: &str,
        properties: &str,
    ) -> &mut Self {
        let paths = format!("\t\tFileName: \"{absolute}\"\n\t\tRelativeFilename: \"{relative}\"\n");
        self.object("Texture", id, "picture", "", &(paths + &props(properties)));
        writeln!(self.links, "\tC: \"OP\",{id},{material}, \"{role}\"").unwrap();
        self
    }

    fn text(&self) -> String {
        let names = ["Up", "Front", "Coord"];
        let mut settings = String::new();
        for (name, axis) in names.iter().zip(self.axes.as_chunks::<2>().0) {
            let [axis, sign] = axis;
            settings += &format!("P: \"{name}Axis\", \"int\", \"Integer\", \"\",{axis}\n");
            settings += &format!("P: \"{name}AxisSign\", \"int\", \"Integer\", \"\",{sign}\n");
        }
        settings += &format!(
            "P: \"UnitScaleFactor\", \"double\", \"Number\", \"\",{}\n",
            self.unit
        );
        format!(
            "; FBX 7.4.0 project file\n\
             FBXHeaderExtension:  {{\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n\
             \tCreator: \"{}\"\n}}\n\
             GlobalSettings:  {{\n\tVersion: 1000\n{}}}\n\
             Objects:  {{\n{}}}\n\
             Connections:  {{\n{}}}\n",
            self.creator,
            props(&settings),
            self.objects,
            self.links
        )
    }

    fn read(&self) -> Reading {
        Bench::new().read(self).unwrap()
    }

    /// Reads a file there is nothing to say about.
    fn model_of(&self) -> Model {
        let reading = self.read();
        assert_eq!(reading.findings, []);
        reading.model
    }
}

fn props(lines: &str) -> String {
    format!("\t\tProperties70:  {{\n{lines}\t\t}}\n")
}

fn vector(name: &str, [x, y, z]: [f64; 3]) -> String {
    format!("P: \"{name}\", \"Vector3D\", \"Vector\", \"A\",{x},{y},{z}\n")
}

fn number(name: &str, value: f64) -> String {
    format!("P: \"{name}\", \"Number\", \"\", \"A\",{value}\n")
}

fn moved(to: [f64; 3]) -> String {
    vector("Lcl Translation", to)
}

fn array(name: &str, values: &[impl Display]) -> String {
    let list: Vec<String> = values.iter().map(ToString::to_string).collect();
    let (count, list) = (list.len(), list.join(","));
    format!("\t\t{name}: *{count} {{\n\t\t\ta: {list}\n\t\t}}\n")
}

/// Values a mesh gives to its corners, its polygons or its vertices.
fn layer(
    kind: &str,
    index: usize,
    name: &str,
    mapping: &str,
    reference: &str,
    list: &str,
) -> String {
    format!(
        "\t\tLayerElement{kind}: {index} {{\n\t\t\tVersion: 101\n\t\t\tName: \"{name}\"\n\
         \t\t\tMappingInformationType: \"{mapping}\"\n\
         \t\t\tReferenceInformationType: \"{reference}\"\n{list}\t\t}}\n"
    )
}

/// The same normal everywhere.
fn normals(normal: [f64; 3], corners: usize) -> String {
    let list = array("Normals", &normal.repeat(corners));
    layer("Normal", 0, "", "ByPolygonVertex", "Direct", &list)
}

fn uv_set(index: usize, name: &str, uvs: &[[f64; 2]]) -> String {
    let list = array("UV", &uvs.concat());
    layer("UV", index, name, "ByPolygonVertex", "Direct", &list)
}

/// The material of each polygon.
fn material_of(polygons: &[i64]) -> String {
    let list = array("Materials", polygons);
    layer("Material", 0, "", "ByPolygon", "IndexToDirect", &list)
}

const CORNERS: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 2.0, 0.0],
    [0.0, 2.0, 0.0],
];
const SQUARE: &[&[i64]] = &[&[0, 1, 2, 3]];
const UVS: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The mesh of a plate 1 m wide and 2 m high, whose front is towards +Z.
fn plate() -> Fbx {
    let mut fbx = Fbx::new();
    let layers = normals([0.0, 0.0, 1.0], 4) + &uv_set(0, "UVMap", &UVS) + &material_of(&[0]);
    fbx.geometry(PLATE, &CORNERS, SQUARE, &layers);
    fbx
}

/// A plate with a material, number 3.
fn painted(shading: &str, properties: &str) -> Fbx {
    let mut fbx = plate();
    fbx.model(2, 0, "plate", "").link(PLATE, 2);
    fbx.material(3, "paint", shading, properties).link(3, 2);
    fbx
}

// ---------------------------------------------------------------- an opened folder

/// An opened folder with a file beside it that must never be read.
struct Bench {
    around: TempDir,
    folder: Folder,
}

impl Bench {
    fn new() -> Self {
        let around = tempfile::tempdir().unwrap();
        let root = around.path().join("opened");
        fs::create_dir_all(root.join("models")).unwrap();
        fs::write(around.path().join("secret.png"), "secret").unwrap();
        let folder = Folder::open(&root).unwrap();
        Self { around, folder }
    }

    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.folder.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        common::keep_as_seed(&path, bytes.as_ref());
        fs::write(&path, bytes).unwrap();
        path
    }

    fn read_bytes(&self, bytes: &[u8], limits: &Limits) -> Result<Reading, ReadError> {
        let path = self.write("models/model.fbx", bytes);
        read_model(&self.folder, &path, limits)
    }

    fn read(&self, fbx: &Fbx) -> Result<Reading, ReadError> {
        self.read_bytes(fbx.text().as_bytes(), &Limits::default())
    }
}

fn read_file(folder: &str, name: &str) -> Model {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    let path = folder.join(name);
    let folder = Folder::open(&folder).unwrap();
    let reading = read_model(&folder, &path, &Limits::default()).unwrap();
    assert_eq!(reading.findings, []);
    reading.model
}

fn kinds(reading: &Reading) -> Vec<FindingKind> {
    reading.findings.iter().map(|f| f.kind).collect()
}

fn refusal(result: Result<Reading, ReadError>) -> ReadErrorKind {
    result.expect_err("the file is refused").kind
}

// ---------------------------------------------------------------- what is compared

#[track_caller]
fn assert_near(found: Vec3, wanted: impl Into<Vec3>) {
    let wanted = wanted.into();
    assert!(found.abs_diff_eq(wanted, 1e-4), "{found} is not {wanted}");
}

#[track_caller]
fn assert_same_place(found: Mat4, wanted: Mat4) {
    assert!(found.abs_diff_eq(wanted, 1e-4), "{found} is not {wanted}");
}

#[track_caller]
fn assert_bounds(model: &Model, path: &str, min: [f32; 3], max: [f32; 3]) {
    let part = model.part_at(path).expect(path);
    let bounds = model.part_bounds(part).unwrap();
    assert_near(bounds.min, min);
    assert_near(bounds.max, max);
}

fn paths(model: &Model) -> Vec<String> {
    (0..model.parts.len()).map(|p| model.part_path(p)).collect()
}

fn only_surface(model: &Model) -> &Surface {
    let [mesh] = &model.meshes[..] else {
        panic!("{} meshes", model.meshes.len());
    };
    let [surface] = &mesh.surfaces[..] else {
        panic!("{} surfaces", mesh.surfaces.len());
    };
    surface
}

fn only_material(reading: &Reading) -> &Material {
    let [material] = &reading.model.materials[..] else {
        panic!("{} materials", reading.model.materials.len());
    };
    material
}

/// The area of the triangles, and the direction they face together.
fn faced(surface: &Surface) -> (f32, Vec3) {
    let (mut area, mut facing) = (0.0, Vec3::ZERO);
    for triangle in &surface.triangles {
        let [a, b, c] = triangle.map(|v| surface.positions[v as usize]);
        let normal = (b - a).cross(c - a) / 2.0;
        area += normal.length();
        facing += normal;
    }
    (area, facing.normalize_or_zero())
}

// ---------------------------------------------------------------- the demo chair

fn triangles_by_material(model: &Model, mesh: &Mesh) -> BTreeMap<String, usize> {
    let of = |s: &Surface| {
        let name = model.materials[s.material.unwrap()].name.clone();
        (name, s.triangles.len())
    };
    mesh.surfaces.iter().map(of).collect()
}

fn picture(model: &Model, map: &Option<Map>) -> Option<(String, Vec<u8>)> {
    let texture = &model.textures[map.as_ref()?.texture];
    let bytes = match &texture.source {
        TextureSource::Embedded(bytes) => bytes.to_vec(),
        TextureSource::File(path) => fs::read(path).unwrap(),
        TextureSource::Missing(name) => panic!("{name} is missing"),
    };
    Some((texture.name.clone(), bytes))
}

/// The middle of what the corners of the triangles take from the pictures.
fn mean_uv(surface: &Surface) -> DVec2 {
    let corners = surface.triangles.iter().flatten();
    let uvs = corners.map(|&vertex| surface.uv_sets[0][vertex as usize].as_dvec2());
    uvs.sum::<DVec2>() / (surface.triangles.len() * 3) as f64
}

#[test]
fn the_two_chairs_are_the_same() {
    for name in ["chair", "chair_simple"] {
        let fbx = read_file("../../assets/demo", &format!("{name}.fbx"));
        let glb = read_file("../../assets/demo", &format!("{name}.glb"));

        let sorted = |model: &Model| {
            let mut paths = paths(model);
            paths.sort();
            paths
        };
        assert_eq!(sorted(&fbx), sorted(&glb));
        assert_eq!(fbx.meshes.len(), glb.meshes.len());
        assert_eq!(fbx.triangle_count(), glb.triangle_count());
        for (index, wanted) in glb.parts.iter().enumerate() {
            let path = glb.part_path(index);
            let part = fbx.part_at(&path).unwrap();
            let found = &fbx.parts[part];
            assert_same_place(found.local, wanted.local);
            assert_same_place(found.world, wanted.world);
            let Some(mesh) = wanted.mesh else {
                assert_eq!(found.mesh, None, "{path}");
                continue;
            };
            // To a tenth of a millimetre.
            let bounds = glb.part_bounds(index).unwrap();
            assert_bounds(&fbx, &path, bounds.min.to_array(), bounds.max.to_array());
            let (mesh, found) = (&glb.meshes[mesh], &fbx.meshes[found.mesh.unwrap()]);
            assert_eq!(found.name, mesh.name, "{path}");
            assert_eq!(
                triangles_by_material(&fbx, found),
                triangles_by_material(&glb, mesh),
                "{path}"
            );
            for surface in &found.surfaces {
                let material = &fbx.materials[surface.material.unwrap()].name;
                let same = |s: &&Surface| glb.materials[s.material.unwrap()].name == *material;
                let twin = mesh.surfaces.iter().find(same).unwrap();
                let (area, wanted) = (faced(surface).0, faced(twin).0);
                assert!((area - wanted).abs() < 1e-4, "{path} {material}");
                let (uv, wanted) = (mean_uv(surface), mean_uv(twin));
                assert!(uv.abs_diff_eq(wanted, 1e-4), "{path} {uv} {wanted}");
            }
        }

        assert_eq!(fbx.materials.len(), glb.materials.len());
        for wanted in &glb.materials {
            let found = &fbx.materials[fbx.material_at(&wanted.name).unwrap()];
            assert_near(found.base_color, wanted.base_color);
            assert_near(found.emissive, wanted.emissive);
            assert!((found.metallic - wanted.metallic).abs() < 1e-4);
            assert!((found.roughness - wanted.roughness).abs() < 1e-4);
            assert_eq!(found.normal_scale, wanted.normal_scale);
            assert_eq!(found.transparency, Transparency::Opaque);
            assert_eq!(wanted.transparency, Transparency::Opaque);
            assert_eq!(
                picture(&fbx, &found.base_color_map),
                picture(&glb, &wanted.base_color_map)
            );
            assert_eq!(
                picture(&fbx, &found.normal_map),
                picture(&glb, &wanted.normal_map)
            );
            // The roughness and the metal have a picture each in FBX, and share one in GLB.
            assert_eq!(
                found.roughness_map.is_some(),
                wanted.roughness_map.is_some()
            );
        }
    }
}

#[test]
fn what_blender_writes_by_default_is_read() {
    let model = read_file("tests/files", "blender.fbx");
    assert_eq!(paths(&model), ["cabinet", "cabinet/lid"]);
    // Metres, Y up, and nothing left of the centimetres and of the turn at the root.
    let turn = Quat::from_rotation_y(FRAC_PI_6);
    let wanted = Mat4::from_rotation_translation(turn, Vec3::new(10.0, 0.0, 0.0));
    assert_same_place(model.parts[0].local, wanted);
    let (size, up) = (Vec3::new(-1.0, 0.1, 1.0), Vec3::new(0.0, 3.0, 0.0));
    let wanted = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, up);
    assert_same_place(model.parts[1].local, wanted);
    assert!(model.parts[1].is_mirrored());

    assert_eq!(model.meshes.len(), 1);
    let positions = &only_surface(&model).positions;
    let min = positions.iter().copied().reduce(Vec3::min).unwrap();
    let max = positions.iter().copied().reduce(Vec3::max).unwrap();
    assert_near(min, [-0.5, 0.0, -1.0]);
    assert_near(max, [0.5, 3.0, 1.0]);

    let paint = &model.materials[0];
    assert_near(paint.base_color, [0.2, 0.4, 0.6]);
    assert!((paint.roughness - 0.3).abs() < 1e-4);
    assert!((paint.metallic - 0.25).abs() < 1e-4);
}

#[test]
fn a_binary_and_a_text_fbx_are_both_read() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo/chair_simple.fbx");
    assert!(fs::read(demo).unwrap().starts_with(b"Kaydara FBX Binary"));
    let binary = read_file("../../assets/demo", "chair_simple.fbx");
    assert_eq!(paths(&binary), ["chair_simple"]);

    let mut text = plate();
    text.model(2, 0, "plate", "").link(PLATE, 2);
    let text = text.model_of();
    assert_eq!(paths(&text), ["plate"]);
    assert_eq!(text.triangle_count(), 2);
    assert_bounds(&text, "plate", [0.0; 3], [1.0, 2.0, 0.0]);
    let surface = only_surface(&text);
    assert_eq!(surface.positions.len(), 4);
    assert_eq!(surface.normals, [Vec3::Z; 4]);
    assert_eq!(faced(surface), (2.0, Vec3::Z));
}

// ---------------------------------------------------------------- units and axes

/// A plate, and the same one under it, 3 m higher and 1 m in front.
fn two_plates(fbx: &mut Fbx, root: &str, step: [f64; 3]) {
    fbx.model(2, 0, "low", root).link(PLATE, 2);
    fbx.model(4, 2, "high", &moved(step)).link(PLATE, 4);
}

#[track_caller]
fn assert_two_plates(fbx: &Fbx) {
    let model = fbx.model_of();
    assert_bounds(&model, "low", [0.0; 3], [1.0, 2.0, 0.0]);
    assert_bounds(&model, "low/high", [0.0, 3.0, 1.0], [1.0, 5.0, 1.0]);
    // Neither a size nor a turn is left on the parts.
    assert_same_place(model.parts[0].local, Mat4::IDENTITY);
    let up = Mat4::from_translation(Vec3::new(0.0, 3.0, 1.0));
    assert_same_place(model.parts[1].local, up);
    let surface = only_surface(&model);
    for &normal in &surface.normals {
        assert_near(normal, Vec3::Z);
    }
}

fn plate_of(points: [[f64; 3]; 4], normal: [f64; 3]) -> Fbx {
    let mut fbx = Fbx::new();
    fbx.geometry(PLATE, &points, SQUARE, &normals(normal, 4));
    fbx
}

#[test]
fn centimetres_and_metres_give_the_same_size() {
    let front = [0.0, 0.0, 1.0];
    let mut metres = plate_of(CORNERS, front);
    two_plates(&mut metres, "", [0.0, 3.0, 1.0]);
    assert_two_plates(&metres);

    for centimetres in [1.0, 2.54] {
        let units = |v: f64| v * METRE / centimetres;
        let mut small = plate_of(CORNERS.map(|p| p.map(units)), front);
        small.unit = centimetres;
        two_plates(&mut small, "", [0.0, 3.0, 1.0].map(units));
        assert_two_plates(&small);
    }

    // Meshes in metres in a file in centimetres: the object at the root makes up for it.
    let mut mixed = plate_of(CORNERS, front);
    mixed.unit = 1.0;
    two_plates(
        &mut mixed,
        &vector("Lcl Scaling", [100.0; 3]),
        [0.0, 3.0, 1.0],
    );
    assert_two_plates(&mixed);
}

#[test]
fn z_up_and_y_up_stand_the_same_way() {
    let mut y_up = plate_of(CORNERS, [0.0, 0.0, 1.0]);
    two_plates(&mut y_up, "", [0.0, 3.0, 1.0]);
    assert_two_plates(&y_up);

    // The front is towards -Y.
    let lay = |[x, y, z]: [f64; 3]| [x, -z, y];
    let mut z_up = plate_of(CORNERS.map(lay), [0.0, -1.0, 0.0]);
    z_up.axes = Z_UP;
    two_plates(&mut z_up, "", lay([0.0, 3.0, 1.0]));
    assert_two_plates(&z_up);

    // Meshes with Z up in a file with Y up: the object at the root is turned.
    let mut mixed = plate_of(CORNERS.map(lay), [0.0, -1.0, 0.0]);
    let turn = vector("Lcl Rotation", [-90.0, 0.0, 0.0]);
    two_plates(&mut mixed, &turn, lay([0.0, 3.0, 1.0]));
    assert_two_plates(&mixed);
}

#[test]
fn a_left_handed_file_is_not_seen_in_a_mirror() {
    let back = |[x, y, z]: [f64; 3]| [x, y, -z];
    let mut fbx = plate_of(CORNERS.map(back), [0.0, 0.0, -1.0]);
    fbx.axes = Y_UP_LEFT_HANDED;
    two_plates(&mut fbx, "", back([0.0, 3.0, 1.0]));
    assert_two_plates(&fbx);
}

#[test]
fn a_size_given_by_the_author_stays_on_the_part() {
    let mut fbx = plate_of(CORNERS.map(|p| p.map(|v| v * 100.0)), [0.0, 0.0, 1.0]);
    fbx.unit = 1.0;
    fbx.model(2, 0, "plate", &vector("Lcl Scaling", [3.0; 3]));
    fbx.link(PLATE, 2);
    let model = fbx.model_of();
    assert_bounds(&model, "plate", [0.0; 3], [3.0, 6.0, 0.0]);
    assert_same_place(model.parts[0].local, Mat4::from_scale(Vec3::splat(3.0)));
}

#[test]
fn a_volume_is_read_through_turned_axes() {
    // Kassets writes a volume along the axes of its object, in centimetres: in a file whose axes
    // are Z up, the height of the box is along Z and its depth along Y.
    type Lay = fn([f64; 3]) -> [f64; 3];
    let cases: [([i32; 6], Lay, &str); 2] = [
        (Y_UP, |p| p, "40,30,20"),
        (Z_UP, |[x, y, z]| [x, -z, y], "40,20,30"),
    ];
    let centimetres = |p: [f64; 3]| p.map(|v| v * 100.0);
    for (axes, lay, sides) in cases {
        let mut fbx = plate_of(CORNERS.map(|p| centimetres(lay(p))), lay([0.0, 0.0, 1.0]));
        fbx.creator = "Kassets";
        fbx.axes = axes;
        fbx.unit = 1.0;
        fbx.model(2, 0, "shelf", "").link(PLATE, 2);
        let volume = format!("P: \"KassetsVolume\", \"Vector3D\", \"Vector\", \"U\",{sides}\n");
        let body = props(&(moved(centimetres(lay([0.0, 3.0, 1.0]))) + &volume));
        fbx.object("Model", 3, "slot", "Null", &body).link(3, 2);
        let model = fbx.model_of();
        let slot = &model.parts[model.part_at("shelf/slot").expect("the point")];
        assert_near(slot.volume_size().expect("its volume"), [0.4, 0.3, 0.2]);
        let corners = slot.volume_corners().unwrap();
        assert_near(corners[0], [-0.2, 2.85, 0.9]);
        assert_near(corners[7], [0.2, 3.15, 1.1]);
    }
}

// ---------------------------------------------------------------- the place of an object

#[test]
fn the_transform_of_the_geometry_is_not_the_one_of_the_object() {
    let mut fbx = plate();
    let inner = vector("GeometricTranslation", [0.0, 5.0, 0.0])
        + &vector("GeometricScaling", [-1.0, 1.0, 1.0]);
    fbx.model(2, 0, "frame", &(moved([10.0, 0.0, 0.0]) + &inner));
    fbx.link(PLATE, 2);
    fbx.model(4, 2, "door", "").link(PLATE, 4);
    let model = fbx.model_of();
    assert_bounds(&model, "frame", [9.0, 5.0, 0.0], [10.0, 7.0, 0.0]);
    assert_near(model.parts[0].pivot(), [10.0, 0.0, 0.0]);
    // What is under the object does not follow.
    assert_bounds(&model, "frame/door", [10.0, 0.0, 0.0], [11.0, 2.0, 0.0]);
    // The mirror is in the mesh: its triangles still face the way its normals do.
    let mesh = &model.meshes[model.parts[0].mesh.unwrap()];
    assert_eq!(faced(&mesh.surfaces[0]), (2.0, Vec3::Z));
    assert_eq!(mesh.surfaces[0].normals, [Vec3::Z; 4]);
    assert!(!model.parts[0].is_mirrored());
}

#[test]
fn an_object_turns_around_its_pivot() {
    let pivot = [1.0, 0.0, 0.0];
    let properties = vector("Lcl Rotation", [0.0, 0.0, 90.0])
        + &vector("Lcl Scaling", [2.0; 3])
        + &vector("RotationPivot", pivot)
        + &vector("ScalingPivot", pivot)
        + &vector("RotationOffset", [0.0, 0.0, 3.0]);
    let mut fbx = plate();
    fbx.model(2, 0, "door", &properties).link(PLATE, 2);
    fbx.model(4, 2, "handle", "").link(PLATE, 4);
    let model = fbx.model_of();
    let (min, max) = ([-3.0, -2.0, 3.0], [1.0, 0.0, 3.0]);
    assert_bounds(&model, "door", min, max);
    assert_near(model.parts[0].pivot(), [1.0, 0.0, 3.0]);
    // Its own origin is the one of the file, where the plate has a corner.
    assert_bounds(&model, "door/handle", min, max);
    assert_near(model.parts[1].pivot(), [1.0, -2.0, 3.0]);
}

#[test]
fn a_pivot_in_centimetres_is_at_its_place() {
    let mut fbx = plate_of(CORNERS.map(|p| p.map(|v| v * 100.0)), [0.0, 0.0, 1.0]);
    fbx.unit = 1.0;
    let properties =
        vector("Lcl Rotation", [0.0, 0.0, 90.0]) + &vector("RotationPivot", [100.0, 0.0, 0.0]);
    fbx.model(2, 0, "door", &properties).link(PLATE, 2);
    let model = fbx.model_of();
    assert_near(model.parts[0].pivot(), [1.0, 0.0, 0.0]);
    assert_bounds(&model, "door", [-1.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
}

#[test]
fn a_part_that_ignores_the_size_of_its_parent_keeps_its_own() {
    let mut fbx = plate();
    fbx.model(2, 0, "big", &vector("Lcl Scaling", [2.0; 3]));
    fbx.link(PLATE, 2);
    let alone = "P: \"InheritType\", \"enum\", \"\", \"\",2\n".to_owned();
    fbx.model(4, 2, "small", &(alone + &moved([1.0, 0.0, 0.0])));
    fbx.link(PLATE, 4);
    let model = fbx.model_of();
    assert_bounds(&model, "big", [0.0; 3], [2.0, 4.0, 0.0]);
    assert_bounds(&model, "big/small", [2.0, 0.0, 0.0], [3.0, 2.0, 0.0]);
}

#[test]
fn a_negative_size_is_a_mirror() {
    let mut fbx = plate();
    fbx.model(2, 0, "plate", &vector("Lcl Scaling", [-1.0, 1.0, 1.0]));
    fbx.link(PLATE, 2);
    let model = fbx.model_of();
    assert_bounds(&model, "plate", [-1.0, 0.0, 0.0], [0.0, 2.0, 0.0]);
    assert!(model.parts[0].is_mirrored());
    assert_eq!(faced(only_surface(&model)), (2.0, Vec3::Z));
}

// ---------------------------------------------------------------- objects and meshes

#[test]
fn a_mesh_used_twice_is_kept_once() {
    let mut fbx = plate();
    for (id, x) in [(2, 0.0), (4, 5.0)] {
        fbx.model(id, 0, "plate", &moved([x, 0.0, 0.0]));
        fbx.link(PLATE, id);
    }
    let model = fbx.model_of();
    assert_eq!(model.meshes.len(), 1);
    assert_eq!(model.triangle_count(), 4);
    assert_bounds(&model, "plate#2", [5.0, 0.0, 0.0], [6.0, 2.0, 0.0]);
}

#[test]
fn a_mesh_used_twice_may_have_other_materials() {
    let mut fbx = plate();
    for (id, name) in [(2, "red"), (4, "blue")] {
        fbx.model(id, 0, name, "").link(PLATE, id);
        fbx.material(id + 10, name, "phong", "").link(id + 10, id);
    }
    let model = fbx.model_of();
    assert_eq!(model.meshes.len(), 2);
    for part in &model.parts {
        let surface = &model.meshes[part.mesh.unwrap()].surfaces[0];
        assert_eq!(model.materials[surface.material.unwrap()].name, part.name);
    }
}

#[test]
fn a_mesh_is_cut_by_material() {
    // Four squares side by side.
    let points: Vec<[f64; 3]> = (0..5)
        .flat_map(|x| [[f64::from(x), 0.0, 0.0], [f64::from(x), 1.0, 0.0]])
        .collect();
    let squares: Vec<[i64; 4]> = (0..4)
        .map(|n| [2 * n, 2 * n + 2, 2 * n + 3, 2 * n + 1])
        .collect();
    let squares: Vec<&[i64]> = squares.iter().map(|s| &s[..]).collect();
    // The last one has a material that does not exist: it takes the first.
    let layers = normals([0.0, 0.0, 1.0], 16) + &material_of(&[1, 0, 1, 7]);
    let mut fbx = Fbx::new();
    fbx.geometry(1, &points, &squares, &layers);
    fbx.model(2, 0, "row", "").link(1, 2);
    fbx.material(3, "red", "phong", "").link(3, 2);
    fbx.material(4, "blue", "phong", "").link(4, 2);
    let model = fbx.model_of();
    let surfaces = model.meshes[0].surfaces.iter().map(|surface| {
        let name = surface.material.map(|m| model.materials[m].name.as_str());
        (name, surface.triangles.len(), surface.positions.len())
    });
    let wanted = [(Some("red"), 4, 8), (Some("blue"), 4, 8)];
    assert_eq!(surfaces.collect::<Vec<_>>(), wanted);
}

#[test]
fn a_polygon_that_is_not_convex_is_cut_in_triangles() {
    let mut fbx = Fbx::new();
    let points = [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)];
    let points = points.map(|(x, y)| [f64::from(x), f64::from(y), 0.0]);
    let layers = normals([0.0, 0.0, 1.0], 6);
    fbx.geometry(1, &points, &[&[0, 1, 2, 3, 4, 5]], &layers);
    fbx.model(2, 0, "corner", "").link(1, 2);
    let model = fbx.model_of();
    let surface = only_surface(&model);
    assert_eq!(surface.triangles.len(), 4);
    let (area, facing) = faced(surface);
    assert!((area - 3.0).abs() < 1e-5, "{area}");
    assert_near(facing, Vec3::Z);
}

#[test]
fn a_hidden_object_is_shown_and_said() {
    let mut fbx = plate();
    let hidden = "P: \"Visibility\", \"Visibility\", \"\", \"A\",0\n";
    fbx.model(2, 0, "guide", hidden).link(PLATE, 2);
    let reading = fbx.read();
    assert_eq!(paths(&reading.model), ["guide"]);
    assert_eq!(kinds(&reading), [FindingKind::NotRead]);
    let finding = &reading.findings[0];
    assert_eq!(finding.place, "Model \"guide\"");
    assert_eq!(finding.object.as_deref(), Some("guide"));
    assert_eq!(finding.material, None);

    // Two of one name, each at its place: the words of the file tell none of them.
    fbx.object("Model", 3, "group", "Null", &props(""))
        .link(3, 0);
    fbx.model(4, 3, "guide", hidden).link(PLATE, 4);
    let reading = fbx.read();
    assert!(!reading.findings.is_empty());
    assert!(reading.findings.iter().all(|it| it.object.is_none()));
}

/// The materials of another tool are drawn on both sides: its normals tell.
#[test]
fn an_fbx_turned_over_under_its_normals_is_said() {
    let said = |normal: f64| {
        let mut fbx = plate_of(CORNERS, [0.0, 0.0, normal]);
        fbx.model(2, 0, "plate", "").link(PLATE, 2);
        fbx.material(3, "paint", "Phong", "").link(3, 2);
        let reading = fbx.read();
        let folder = TempDir::new().unwrap();
        let folder = Folder::open(folder.path()).unwrap();
        let facts = Facts::of(Path::new("plate.fbx"), &reading, &folder).unwrap();
        facts.findings
    };
    assert!(said(1.0).is_empty());
    let findings = said(-1.0);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].kind, FindingKind::InsideOut);
    assert_eq!(findings[0].object.as_deref(), Some("plate"));
}

#[test]
fn parts_without_a_name_or_with_the_same_one_are_told_apart() {
    let mut fbx = plate();
    for (id, name) in [(2, "leg"), (3, ""), (4, "leg"), (5, "leg.001"), (6, "")] {
        fbx.model(id, 0, name, "").link(PLATE, id);
    }
    let mut paths = paths(&fbx.model_of());
    paths.sort();
    assert_eq!(paths, ["#1", "#2", "leg", "leg#2", "leg.001"]);
}

#[test]
fn what_shows_nothing_is_not_a_part() {
    let mut fbx = plate();
    fbx.object("Model", 2, "group", "Null", &props(""))
        .link(2, 0);
    fbx.object("Model", 3, "target", "Null", &props(""))
        .link(3, 2);
    fbx.model(4, 2, "plate", "").link(PLATE, 4);
    assert_eq!(paths(&fbx.model_of()), ["group", "group/plate"]);
}

// ---------------------------------------------------------------- normals

/// Two squares that meet at a right angle.
fn fold(layers: &str) -> Fbx {
    let mut fbx = Fbx::new();
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, -1.0],
        [1.0, 1.0, -1.0],
    ];
    fbx.geometry(1, &points, &[&[0, 1, 2, 3], &[3, 2, 5, 4]], layers);
    fbx.model(2, 0, "fold", "").link(1, 2);
    fbx
}

#[test]
fn an_fbx_without_normals_is_lit() {
    let reading = fold("").read();
    assert_eq!(kinds(&reading), [FindingKind::NoNormals]);
    assert_eq!(reading.findings[0].place, "Geometry \"mesh\"");
    let surface = only_surface(&reading.model);
    // Each square is flat: the corners they share have two normals.
    assert_eq!(surface.positions.len(), 8);
    for triangle in &surface.triangles {
        let [a, b, c] = triangle.map(|v| surface.positions[v as usize]);
        let plane = (b - a).cross(c - a).normalize();
        for vertex in triangle {
            assert_near(surface.normals[*vertex as usize], plane);
        }
    }
}

#[test]
fn without_normals_the_smoothing_groups_say_where_it_is_round() {
    let list = array("Smoothing", &[1, 1]);
    let groups = layer("Smoothing", 0, "", "ByPolygon", "Direct", &list);
    let reading = fold(&groups).read();
    assert_eq!(kinds(&reading), [FindingKind::NoNormals]);
    let surface = only_surface(&reading.model);
    assert_eq!(surface.positions.len(), 6);
    for (position, normal) in surface.positions.iter().zip(&surface.normals) {
        if position.y == 1.0 && position.z == 0.0 {
            assert_near(*normal, [0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2]);
        }
    }
}

#[test]
fn the_normals_of_the_file_win_over_its_smoothing_groups() {
    let list = array("Smoothing", &[1, 1]);
    let groups = layer("Smoothing", 0, "", "ByPolygon", "Direct", &list);
    let model = fold(&(normals([0.0, 0.0, 1.0], 8) + &groups)).model_of();
    assert_eq!(only_surface(&model).normals, [Vec3::Z; 6]);
}

// ---------------------------------------------------------------- texture coordinates

#[test]
fn every_set_of_texture_coordinates_is_kept_and_v_goes_down() {
    let mut fbx = Fbx::new();
    let half = UVS.map(|uv| uv.map(|v| v / 2.0));
    let layers =
        normals([0.0, 0.0, 1.0], 4) + &uv_set(0, "first", &UVS) + &uv_set(1, "second", &half);
    fbx.geometry(1, &CORNERS, SQUARE, &layers);
    fbx.model(2, 0, "plate", "").link(1, 2);
    fbx.material(3, "paint", "phong", "").link(3, 2);
    let second = "P: \"UVSet\", \"KString\", \"\", \"\", \"second\"\n";
    fbx.texture_with(4, "", "wood.png", 3, "DiffuseColor", second);
    let reading = fbx.read();
    let surface = only_surface(&reading.model);
    assert_eq!(surface.uv_sets.len(), 2);
    for (vertex, position) in surface.positions.iter().enumerate() {
        // The upper left corner of the plate is the one of the picture.
        let wanted = Vec2::new(position.x, 1.0 - position.y / 2.0);
        assert_eq!(surface.uv_sets[0][vertex], wanted);
        let wanted = Vec2::new(position.x / 2.0, 1.0 - position.y / 4.0);
        assert_eq!(surface.uv_sets[1][vertex], wanted);
    }
    let map = only_material(&reading).base_color_map.as_ref().unwrap();
    assert_eq!(map.uv_set, 1);
}

#[test]
fn the_first_colours_of_the_corners_are_read_and_mended() {
    let colours = |index: usize, values: &[[f64; 4]], order: &[i64]| {
        let list = array("Colors", &values.concat()) + &array("ColorIndex", order);
        let (mapping, reference) = ("ByPolygonVertex", "IndexToDirect");
        layer("Color", index, "Col", mapping, reference, &list)
    };
    let plate = |layers: &str| {
        let mut fbx = Fbx::new();
        let layers = normals([0.0, 0.0, 1.0], 4) + layers;
        fbx.geometry(1, &CORNERS, SQUARE, &layers);
        fbx.model(2, 0, "plate", "").link(1, 2);
        fbx.read()
    };
    // The third corner asks for a colour that is not there.
    let first = colours(
        0,
        &[[0.5, 1.0, 0.0, 0.25], [2.0, 0.0, 0.0, 1.0]],
        &[0, 1, 9, 0],
    );
    let second = colours(1, &[[0.0, 0.0, 1.0, 1.0]], &[0, 0, 0, 0]);
    let reading = plate(&(first + &second));
    let expected = [
        FindingKind::NotRead,
        FindingKind::Damaged,
        FindingKind::Damaged,
    ];
    assert_eq!(kinds(&reading), expected);
    let surface = only_surface(&reading.model);
    assert_eq!(surface.colours.len(), surface.positions.len());
    for (position, colour) in surface.positions.iter().zip(&surface.colours) {
        let wanted = match (position.x > 0.5, position.y > 1.0) {
            // The colour is in sRGB, and the opacity is a number.
            (false, _) => Vec4::new(0.214_041_14, 1.0, 0.0, 0.25),
            (true, false) => Vec4::new(1.0, 0.0, 0.0, 1.0),
            (true, true) => Vec4::ONE,
        };
        assert!(colour.abs_diff_eq(wanted, 1e-6), "{position}: {colour}");
    }

    // One that is white everywhere says nothing.
    let reading = plate(&colours(0, &[[1.0; 4]], &[0; 4]));
    assert_eq!(reading.findings, []);
    assert!(only_surface(&reading.model).colours.is_empty());
}

#[test]
fn a_picture_is_placed_and_repeated_as_the_file_says() {
    let mut fbx = painted("phong", "");
    let place = vector("Translation", [0.25, 0.0, 0.0])
        + &vector("Scaling", [0.5, 0.5, 1.0])
        + "P: \"WrapModeU\", \"enum\", \"\", \"\",1\n";
    fbx.texture_with(4, "", "wood.png", 3, "DiffuseColor", &place);
    let reading = fbx.read();
    let map = only_material(&reading).base_color_map.as_ref().unwrap();
    assert_eq!(map.wrap, [Wrap::Clamp, Wrap::Repeat]);
    // The picture is half as large, from a quarter of the width and from the bottom.
    let to_picture = |u, v| map.uv_transform.transform_point2(Vec2::new(u, v));
    assert!(to_picture(0.25, 1.0).abs_diff_eq(Vec2::new(0.0, 1.0), 1e-6));
    assert!(to_picture(0.75, 0.5).abs_diff_eq(Vec2::new(1.0, 0.0), 1e-6));
}

// ---------------------------------------------------------------- pictures

#[test]
fn a_texture_is_found_by_its_relative_path() {
    let bench = Bench::new();
    let wood = bench.write("textures/wood.png", "wood");
    let mut fbx = painted("phong", "");
    let absolute = "C:\\work\\textures\\wood.png";
    let relative = "..\\textures\\wood.png";
    fbx.texture_with(4, absolute, relative, 3, "DiffuseColor", "");
    // The same picture again, in another role: it is one texture.
    fbx.texture_with(5, absolute, relative, 3, "NormalMap", "");
    let reading = bench.read(&fbx).unwrap();
    assert_eq!(reading.findings, []);
    let [texture] = &reading.model.textures[..] else {
        panic!("{:?}", reading.model.textures);
    };
    assert_eq!(texture.name, "wood");
    assert_eq!(texture.source, TextureSource::File(wood));
    let material = only_material(&reading);
    let map = material.base_color_map.as_ref().unwrap();
    assert_eq!((map.texture, map.channel), (0, Channel::Rgb));
    assert_eq!(material.normal_map.as_ref().unwrap().texture, 0);
}

#[test]
fn a_texture_inside_the_model_is_read() {
    let mut fbx = painted("phong", "");
    let path = "C:\\work\\wood.png";
    fbx.texture_with(4, path, path, 3, "DiffuseColor", "");
    let content = STANDARD.encode(b"\x89PNG not really");
    let body = format!(
        "\t\tType: \"Clip\"\n\t\tFilename: \"{path}\"\n\t\tContent: ,\n\t\t\"{content}\"\n"
    );
    fbx.object("Video", 5, "wood", "Clip", &body).link(5, 4);
    let model = fbx.model_of();
    let wanted = TextureSource::Embedded(b"\x89PNG not really".to_vec().into());
    assert_eq!(model.textures[0].source, wanted);
}

#[test]
fn a_texture_that_is_not_there_keeps_its_name() {
    let mut fbx = painted("phong", "");
    fbx.texture(4, "textures\\wood.png", 3, "DiffuseColor");
    let reading = fbx.read();
    let wanted = TextureSource::Missing("textures\\wood.png".to_owned());
    assert_eq!(reading.model.textures[0].source, wanted);
    assert_eq!(kinds(&reading), [FindingKind::NotFound]);
}

#[test]
fn nothing_outside_the_folder_is_read_nor_shown_whole() {
    let bench = Bench::new();
    let secret = fs::canonicalize(bench.around.path().join("secret.png")).unwrap();
    let secret = secret.to_str().unwrap();
    for written in [
        "D:\\somebody\\work\\wood.png",
        "/srv/somebody/work/wood.png",
        "..\\..\\secret.png",
        secret,
        "http://somebody.example/work/wood.png",
    ] {
        let mut fbx = painted("phong", "");
        fbx.texture_with(4, written, written, 3, "DiffuseColor", "");
        let reading = bench.read(&fbx).unwrap();
        let wanted = TextureSource::Missing(written.to_owned());
        assert_eq!(reading.model.textures[0].source, wanted);
        assert_eq!(kinds(&reading), [FindingKind::Outside], "{written}");
        let what = &reading.findings[0].what;
        assert!(what.contains(".png"), "{what}");
        assert!(!what.contains("somebody"), "{what}");
        assert_eq!(reading.model.triangle_count(), 2);
    }
}

// ---------------------------------------------------------------- materials

#[test]
fn an_old_material_is_read_as_it_is_written() {
    let old = vector("DiffuseColor", [0.8, 0.4, 0.2])
        + &number("DiffuseFactor", 0.5)
        + &number("Shininess", 25.0)
        + &vector("EmissiveColor", [1.0, 0.5, 0.0])
        + &number("EmissiveFactor", 2.0)
        + &vector("TransparentColor", [1.0; 3])
        + &number("TransparencyFactor", 0.25);
    let mut fbx = painted("phong", &old);
    fbx.texture(4, "wood.png", 3, "DiffuseColor");
    fbx.texture(5, "bump.png", 3, "Bump");
    let reading = fbx.read();
    let material = only_material(&reading);
    assert_eq!(material.name, "paint");
    // The grey under a picture counts: only the file knows whether it is meant.
    assert_near(material.base_color, [0.4, 0.2, 0.1]);
    assert!(material.base_color_map.is_some());
    assert!((material.roughness - 0.5).abs() < 1e-6);
    assert_eq!(material.metallic, 0.0);
    assert_near(material.emissive, [2.0, 1.0, 0.0]);
    assert_eq!(material.opacity, 0.75);
    assert_eq!(material.transparency, Transparency::Blend);
    assert!(material.double_sided);
    // A height is not a direction.
    assert_eq!(material.normal_map, None);
    let wanted = "the picture of \"Bump\" is not read";
    assert!(reading.findings.iter().any(|f| f.what == wanted));
}

#[test]
fn a_material_through_which_everything_would_be_seen_is_opaque() {
    let nothing = vector("TransparentColor", [1.0; 3]) + &number("TransparencyFactor", 1.0);
    let reading = painted("lambert", &nothing).read();
    assert_eq!(only_material(&reading).opacity, 1.0);
    assert_eq!(only_material(&reading).transparency, Transparency::Opaque);
    assert_eq!(kinds(&reading), [FindingKind::Damaged]);

    let reading = painted("lambert", &(nothing + &number("Opacity", 0.5))).read();
    assert_eq!(only_material(&reading).opacity, 0.5);
    assert_eq!(reading.findings, []);
}

#[test]
fn in_a_file_of_blender_a_picture_replaces_the_value() {
    let grey = vector("DiffuseColor", [0.8; 3])
        + &number("Shininess", 25.0)
        + &number("ReflectionFactor", 0.5)
        + &number("BumpFactor", 0.5);
    let mut fbx = painted("Phong", &grey);
    fbx.creator = "Blender (stable FBX IO) - 4.2.0 - 5.12.0";
    fbx.texture(4, "wood.png", 3, "DiffuseColor");
    fbx.texture(5, "wood_roughness.png", 3, "Shininess");
    fbx.texture(6, "wood_normal.png", 3, "NormalMap");
    fbx.texture(7, "wood.png", 3, "TransparencyFactor");
    let reading = fbx.read();
    let material = only_material(&reading);
    assert_eq!(material.base_color, Vec3::ONE);
    assert_eq!(material.roughness, 1.0);
    let channel = |map: &Option<Map>| map.as_ref().map(|map| map.channel);
    assert_eq!(channel(&material.roughness_map), Some(Channel::Red));
    // No picture of the metal: the value counts.
    assert_eq!(material.metallic, 0.5);
    assert_eq!(material.metallic_map, None);
    assert_eq!(channel(&material.normal_map), Some(Channel::Rgb));
    assert_eq!(material.normal_scale, 0.5);
    // The picture of the colour again: its alpha.
    assert_eq!(channel(&material.opacity_map), Some(Channel::Alpha));
    assert_eq!(material.transparency, Transparency::Blend);
}

// ---------------------------------------------------------------- what is refused

#[test]
fn a_vertex_that_does_not_exist_is_refused() {
    let mut fbx = Fbx::new();
    fbx.geometry(1, &CORNERS, &[&[0, 1, 9]], "");
    fbx.model(2, 0, "plate", "").link(1, 2);
    assert_eq!(refusal(Bench::new().read(&fbx)), ReadErrorKind::Damaged);
}

#[test]
fn an_index_that_leads_nowhere_is_said() {
    let list = array("UV", &UVS.concat()) + &array("UVIndex", &[0, 1, 99, -1]);
    let uvs = layer("UV", 0, "", "ByPolygonVertex", "IndexToDirect", &list);
    let mut fbx = Fbx::new();
    let layers = normals([0.0, 0.0, 1.0], 4) + &uvs;
    fbx.geometry(1, &CORNERS, SQUARE, &layers);
    fbx.model(2, 0, "plate", "").link(1, 2);
    let reading = fbx.read();
    assert_eq!(kinds(&reading), [FindingKind::Damaged]);
    let uvs = &only_surface(&reading.model).uv_sets[0];
    assert!(uvs.iter().all(|uv| uv.is_finite()));
}

#[test]
fn a_model_over_the_limits_is_refused() {
    let mut fbx = plate();
    for id in 2..6 {
        fbx.model(id, 0, "plate", "").link(PLATE, id);
    }
    let read = |limits: Limits| Bench::new().read_bytes(fbx.text().as_bytes(), &limits);
    let limits = Limits {
        triangles: 7,
        ..Limits::default()
    };
    let error = read(limits).unwrap_err();
    assert_eq!(error.kind, ReadErrorKind::TooLarge);
    assert_eq!(error.place, "Model \"plate\"");
    let limits = Limits {
        memory: 10_000,
        ..Limits::default()
    };
    assert_eq!(refusal(read(limits)), ReadErrorKind::TooLarge);
}

#[test]
fn objects_too_deep_are_refused() {
    let mut fbx = plate();
    fbx.model(2, 0, "step", "");
    for id in 3..1_200 {
        fbx.model(id, id - 1, "step", "");
    }
    assert_eq!(refusal(Bench::new().read(&fbx)), ReadErrorKind::TooLarge);
}

#[test]
fn a_file_that_is_not_fbx_is_refused() {
    let read = |bytes: &[u8]| Bench::new().read_bytes(bytes, &Limits::default());
    assert_eq!(refusal(read(b"\x89PNG\r\n")), ReadErrorKind::NotRead);
    let longer = [&b"\x89PNG\r\n"[..], &[0; 200]].concat();
    assert_eq!(refusal(read(&longer)), ReadErrorKind::NotRead);
    assert_eq!(refusal(read(b"")), ReadErrorKind::Damaged);
    // One that is cut is still an FBX file.
    let cut = &plate().text().into_bytes()[..400];
    assert!(cut.windows(3).any(|word| word == b"FBX"));
    assert_eq!(refusal(read(cut)), ReadErrorKind::Damaged);
}
