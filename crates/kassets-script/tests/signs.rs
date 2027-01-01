//! An image that a script lays on a shape: a material of its own, over that of the shape, and a
//! sentence when it cannot be laid.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kassets_core::export::painting;
use kassets_core::glam::{Vec2, Vec3};
use kassets_core::layout::{Island, Texels};
use kassets_core::model::{Surface, Transparency};
use kassets_core::pictures;
use kassets_core::solids::Detail;
use kassets_script::{Asked, InPicture, Made, ScriptErrorKind, Shared, Shown};

use common::{Project, assert_error, png, rgba_png};

/// A crate of pine that the lines given are laid on, as `box`.
fn crate_with(lines: &str) -> Project {
    let script = format!(
        "local pine = ka.material('pine', {{ tint = '#c8a165' }})
return ka.model({{ version = 1, make = function()
	local box = ka.box(0.6, 0.4, 0.4):paint(pine)
	{lines}
	return ka.part('crate', {{ box }})
end }})"
    );
    let project = Project::new(&[("main.kasset", &script)]);
    project.write("number.png", &png(32, 16));
    project
}

#[track_caller]
fn made(lines: &str) -> Made {
    let made = crate_with(lines).model("main.kasset");
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn refused(lines: &str, what: &str) {
    match crate_with(lines).model("main.kasset") {
        Ok(_) => panic!("laid: {lines}"),
        Err(error) => assert!(error.what.contains(what), "{what:?}, but {error}"),
    }
}

#[test]
fn a_sign_is_a_material_over_that_of_the_shape() {
    let made = made(
        "box = box:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)
	box = box:sign('./number.png', { 0, 0.2, 0 }, { 0, 1, 0 }, 0.3, { turn = 15 })",
    );
    let model = &made.reading.model;
    let pine = model.materials.iter().find(|it| it.name == "pine").unwrap();
    let signs: Vec<_> = model
        .materials
        .iter()
        .filter(|it| {
            it.base_color_map
                .as_ref()
                .is_some_and(|map| map.uv_set == 1)
        })
        .collect();
    // Both lie on the pine, with the same image: they are one material.
    assert_eq!(signs.len(), 1, "{:?}", model.materials);
    let sign = signs[0];
    assert_eq!(sign.name, "number");
    assert_eq!(sign.roughness, pine.roughness);
    let map = sign.base_color_map.as_ref().unwrap();
    assert_eq!(model.textures[map.texture].name, "number");
}

/// As any other path of a script. A sign laid by a helper has its image beside the helper.
#[test]
fn an_image_is_found_from_the_folder_of_the_script_that_lays_it() {
    let door = "local marks = require('../marks/marks')
return ka.model({ version = 1, make = function()
	local door = ka.box(1, 2, 0.1)
	door = door:sign('./handle.png', { 0, 0, 0.05 }, { 0, 0, 1 }, 0.2)
	return ka.part('door', { marks.numbered(door) })
end })";
    let marks = "return { numbered = function(shape)
	return shape:sign('./number.png', { 0, 0.5, 0.05 }, { 0, 0, 1 }, 0.2)
end }";
    let project = Project::new(&[("doors/door.kasset", door), ("marks/marks.luau", marks)]);
    project.write("doors/handle.png", &png(16, 16));
    project.write("marks/number.png", &png(32, 16));
    let made = project.model("doors/door.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let textures = made.reading.model.textures.iter();
    let mut names: Vec<_> = textures.map(|it| it.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["handle", "number"]);
}

#[test]
fn a_sign_is_refused_with_a_sentence() {
    let lay = |image: &str, width: &str| {
        format!("box = box:sign({image}, {{ 0, 0, 0.2 }}, {{ 0, 0, 1 }}, {width})")
    };
    refused(&lay("'./number.gif'", "0.2"), "is not a PNG or a JPEG");
    refused(
        &lay("'./missing.png'", "0.2"),
        "the image \"./missing.png\"",
    );
    refused(
        &lay("12", "0.2"),
        "the image of :sign is a number: the path of an image, or a material is asked for",
    );
    refused(&lay("'./number.png'", "0"), "width");
    refused(
        "box = box:sign('./number.png', { 0.25, 0, 0.2 }, { 0, 0, 1 }, 0.2)",
        "over an edge",
    );
    refused(
        "box = box:sign('./number.png', { 0, 0, 2 }, { 0, 0, 1 }, 0.2)",
        "from the shape along its way",
    );
    refused(
        "box = box:divided(0.1):warp(function(x, y, z) return x, y, z end)
	box = box:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)",
        "lay the sign first, then :warp",
    );
}

#[test]
fn an_image_too_large_is_refused() {
    let project = crate_with("box = box:sign('./wide.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)");
    project.write("wide.png", &png(8193, 1));
    match project.model("main.kasset") {
        Ok(_) => panic!("laid"),
        Err(error) => assert!(error.what.contains("8,192 on a side at most"), "{error}"),
    }
}

#[test]
fn signs_are_counted_before_they_are_made() {
    let lines = "for _ = 1, 1001 do
		local _ = ka.box(0.1, 0.1, 0.1):sign('./number.png', { 0, 0, 0.05 }, { 0, 0, 1 }, 0.05)
	end";
    refused(lines, "a run lays 1,000 signs at most");
}

#[test]
fn a_sign_hides_what_is_under_it() {
    let script = "local glass = ka.material('glass', { tint = '#c8a165', opacity = 0.4, roughness = 0.2, metallic = 0.5, glow = '#ffcc88' })
return ka.model({ version = 1, make = function()
	local pane = ka.box(0.6, 0.4, 0.4):paint(glass)
	pane = pane:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)
	return ka.part('pane', { pane })
end })";
    let project = Project::new(&[("main.kasset", script)]);
    project.write("number.png", &png(32, 16));
    let made = project.model("main.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let materials = &made.reading.model.materials;
    let glass = materials.iter().find(|it| it.name == "glass").unwrap();
    assert_eq!(glass.transparency, Transparency::Blend);
    let sign = materials.iter().find(|it| it.name == "number").unwrap();
    assert_eq!(sign.transparency, Transparency::Opaque);
    assert_eq!(sign.opacity, 1.0);
    assert!(sign.opacity_map.is_none());
    assert_eq!(sign.transmission, 0.0);
    // What its light is stays that of the surface, and it gives off none.
    assert_eq!(sign.roughness, glass.roughness);
    assert_eq!(sign.metallic, glass.metallic);
    assert_ne!(glass.emissive, Vec3::ZERO);
    assert_eq!(sign.emissive, Vec3::ZERO);
    assert!(sign.emissive_map.is_none());
}

/// The image of the signs laid in one picture, in pixels: each of its own colour and opaque, but the
/// first, which is seen through.
const PIXELS: [u32; 2] = [24, 12];

fn pixel(x: u32, y: u32) -> [u8; 4] {
    match (x, y) {
        (0, 0) => [0, 0, 0, 0],
        _ => [(x * 10) as u8, (y * 20) as u8, (100 + x + y) as u8, 255],
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A script that asks for one picture, whose part holds `shape`, which the lines make, of pine.
fn asking_one_picture(lines: &str, pine: &str) -> Project {
    let script = format!(
        "local pine = ka.material('pine', {pine})
return ka.model({{ version = 1, picture = {{ density = 128 }}, make = function()
	{lines}
	return ka.part('crate', {{ shape }})
end }})"
    );
    let project = Project::new(&[("main.kasset", &script)]);
    let [wide, high] = PIXELS;
    project.write("number.png", &rgba_png(wide, high, pixel));
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    project
}

/// A model in its one picture, with the picture of its colours decoded.
struct Painted {
    made: Made,
    shared: Shared,
    in_picture: InPicture,
    size: [u32; 2],
    /// Red, green, blue and alpha, row after row from the top.
    colour: Vec<u8>,
    /// The normals, the same way.
    normals: Vec<u8>,
}

#[track_caller]
fn painted(project: &Project) -> Painted {
    let made = project.model("main.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let wanted = made.picture.expect("the script asks for one picture");
    let run = |asked: &Asked| project.model_with("main.kasset", asked).0;
    let mut shared = Shared::with_models(wanted, &made.sharing, Detail::Fine, run);
    let limits = kassets_core::Limits::default();
    let in_picture = shared.in_picture(Shown::from(&made), "crate", &limits, &|| true);
    let in_picture = in_picture.unwrap_or_else(|why| panic!("{why}"));
    let colour = &in_picture.pictures.colour;
    let header = pictures::header(colour, false).unwrap();
    let size = [header.width, header.height];
    let colour = pictures::decode(colour, &header).unwrap();
    let normals = &in_picture.pictures.normals;
    let normals = pictures::decode(normals, &pictures::header(normals, false).unwrap()).unwrap();
    Painted {
        made,
        shared,
        in_picture,
        size,
        colour,
        normals,
    }
}

/// The places of the corners of the sign, and where they are on its image, from 0 to 1.
fn sign_corners(painted: &Painted) -> Vec<(Vec3, Vec2)> {
    let model = &painted.made.reading.model;
    let mut found = Vec::new();
    for surface in model.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
        if is_sign(&painted.made, surface) {
            let images = &surface.uv_sets[1];
            found.extend(
                surface
                    .positions
                    .iter()
                    .copied()
                    .zip(images.iter().copied()),
            );
        }
    }
    found
}

fn is_sign(made: &Made, surface: &Surface) -> bool {
    let materials = &made.reading.model.materials;
    surface
        .material
        .is_some_and(|at| materials[at].name == "number")
}

/// Where the image of the sign starts in the picture, in texels: each of its corners is there as it is
/// on the image, a pixel to a texel.
#[track_caller]
fn image_at(name: &str, painted: &Painted) -> [i64; 2] {
    let corners = sign_corners(painted);
    let size = Vec2::new(painted.size[0] as f32, painted.size[1] as f32);
    let pixels = Vec2::new(PIXELS[0] as f32, PIXELS[1] as f32);
    let mut origin: Option<Vec2> = None;
    let mut seen = 0;
    let laid = &painted.in_picture.model;
    for surface in laid.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
        if !is_sign(&painted.made, surface) {
            continue;
        }
        for (at, place) in surface.positions.iter().enumerate() {
            let (_, image) = corners
                .iter()
                .find(|(it, _)| it == place)
                .unwrap_or_else(|| panic!("{name}: {place} is not a corner of the sign"));
            let here = surface.uv_sets[0][at] * size - *image * pixels;
            let first = *origin.get_or_insert(here);
            assert!(
                (here - first).abs().max_element() < 0.01,
                "{name}: the image starts at {here} and at {first}"
            );
            seen += 1;
        }
    }
    assert!(seen >= 4, "{name}: {seen} corners");
    let origin = origin.unwrap();
    let whole = origin.round();
    assert!(
        (origin - whole).abs().max_element() < 0.01,
        "{name}: {origin}"
    );
    [whole.x as i64, whole.y as i64]
}

#[track_caller]
fn laid_pixel_for_pixel(name: &str, lines: &str) {
    let project = asking_one_picture(lines, "{ tint = '#c8a165' }");
    let painted = painted(&project);
    let [x0, y0] = image_at(name, &painted);
    let width = i64::from(painted.size[0]);
    let texel = |x: i64, y: i64| {
        let at = ((y0 + y) * width + x0 + x) as usize * 4;
        [0, 1, 2].map(|it| painted.colour[at + it])
    };
    let [wide, high] = PIXELS;
    for y in 0..high {
        for x in 0..wide {
            let [red, green, blue, alpha] = pixel(x, y);
            if alpha == 255 {
                let at = texel(i64::from(x), i64::from(y));
                assert_eq!(at, [red, green, blue], "{name}: the pixel {x}, {y}");
            }
        }
    }
    // Where it is seen through, what is under it shows: the pine of its margin.
    assert_eq!(texel(0, 0), texel(-1, 0), "{name}");
    assert_eq!(texel(-1, 0), texel(-4, -4), "{name}");
}

#[test]
fn an_image_is_laid_pixel_for_pixel() {
    let front = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)
	shape = shape:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.24";
    laid_pixel_for_pixel("straight", &format!("{front})"));
    laid_pixel_for_pixel("turned", &format!("{front}, {{ turn = 30 }})"));
    laid_pixel_for_pixel(
        "round a drum",
        "local shape = ka.turned({ { 0, -0.2 }, { 0.2, -0.2 }, { 0.2, 0.2 }, { 0, 0.2 } }):paint(pine)
	shape = shape:sign('./number.png', { 0, 0.05, 0.2 }, { 0, 0, 1 }, 0.24)",
    );
    let mirrored = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine):move(0.5, 0, 0)
	shape = shape:sign('./number.png', { 0.5, 0, 0.2 }, { 0, 0, 1 }, 0.24):mirror('x')";
    laid_pixel_for_pixel("on a mirrored part", mirrored);
    // Read the right way: from the front, its left is at the left of the image.
    for (name, lines) in [
        ("straight", format!("{front})")),
        ("mirrored", mirrored.to_owned()),
    ] {
        let painted = painted(&asking_one_picture(&lines, "{ tint = '#c8a165' }"));
        let corners = sign_corners(&painted);
        let left = corners
            .iter()
            .min_by(|a, b| a.0.x.total_cmp(&b.0.x))
            .unwrap();
        assert!(left.1.x < 0.01, "{name}: {left:?}");
    }
}

/// The texels of the rectangles of pine, of the colour, whatever their places.
fn pine_texels(painted: &Painted) -> Vec<Vec<u8>> {
    let picture = &painted.shared.picture;
    let layout = picture.layout.as_ref().unwrap();
    let width = painted.size[0] as usize;
    let mut found = BTreeMap::new();
    for (island, place) in picture.islands.iter().zip(&layout.places) {
        if island.material != "pine" {
            continue;
        }
        let [x0, y0] = place.at.map(|it| it as usize);
        let [wide, tall] = place.size.map(|it| it as usize);
        let rows = (y0..y0 + tall).flat_map(|y| {
            let at = (y * width + x0) * 4;
            painted.colour[at..at + wide * 4].to_vec()
        });
        found.insert(place.at, (place.size, rows.collect::<Vec<u8>>()));
    }
    let mut found: Vec<Vec<u8>> = found
        .into_values()
        .map(|([wide, tall], mut rows)| {
            rows.extend(wide.to_le_bytes());
            rows.extend(tall.to_le_bytes());
            rows
        })
        .collect();
    found.sort();
    found
}

/// In one picture: the texels of the surface around a sign are those it has without it.
#[test]
fn nothing_changes_around_a_sign() {
    let pine = "{ texture = { color = './textures/fabric_basecolor.png' }, pattern = 0.3 }";
    let plain = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)";
    let signed = format!(
        "{plain}
	shape = shape:sign('./number.png', {{ 0, 0, 0.2 }}, {{ 0, 0, 1 }}, 0.24)"
    );
    let plain = painted(&asking_one_picture(plain, pine));
    let signed = painted(&asking_one_picture(&signed, pine));
    let before = pine_texels(&plain);
    assert!(!before.is_empty());
    assert_eq!(pine_texels(&signed), before);
}

/// How many islands the signs of the script as written have.
fn sign_islands(painted: &Painted) -> usize {
    let picture = &painted.shared.picture;
    let islands = picture.islands[picture.shown.clone()].iter();
    let signs = islands.filter(|it| matches!(it.texels, Texels::ByPixel(_)));
    signs.count()
}

/// A picture of the normals of pine that bends it the same way all over, along no axis.
const TILTED: [u8; 4] = [230, 90, 200, 255];

/// How the normal painted under the middle of each triangle on the face that looks along `out`, `far`
/// from the middle, bends it, in the space of the shape: red along the picture there and green up it, as
/// an engine reads it. Of the sign, then of the pine.
fn bent_on_face(painted: &Painted, out: Vec3, far: f32) -> [Vec<Vec3>; 2] {
    let size = Vec2::new(painted.size[0] as f32, painted.size[1] as f32);
    let width = painted.size[0] as usize;
    let mut found = [Vec::new(), Vec::new()];
    let laid = &painted.in_picture.model;
    for surface in laid.meshes.iter().flat_map(|mesh| &mesh.surfaces) {
        let which = usize::from(!is_sign(&painted.made, surface));
        for &triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|at| surface.positions[at as usize]);
            let [ta, tb, tc] = triangle.map(|at| surface.uv_sets[0][at as usize] * size);
            let (one, other) = (b - a, c - a);
            let normal = one.cross(other);
            let is_on = normal.length() > 1e-6
                && normal.normalize().dot(out).abs() > 0.999
                && (a.dot(out) - far).abs() < 1e-4;
            let ([du1, dv1], [du2, dv2]) = ((tb - ta).to_array(), (tc - ta).to_array());
            let twice = du1 * dv2 - du2 * dv1;
            // A sliver along the outline says little.
            if !is_on || twice.abs() < 4.0 {
                continue;
            }
            // Where the place moves on the shape when it moves along the picture, then down it.
            let along = (one * dv2 - other * dv1) / twice;
            let down = (other * du1 - one * du2) / twice;
            let middle = (ta + tb + tc) / 3.0;
            let at = (middle.y as usize * width + middle.x as usize) * 4;
            let [red, green] =
                [0, 1].map(|it| f32::from(painted.normals[at + it]) / 255.0 * 2.0 - 1.0);
            found[which].push(along.normalize() * red - down.normalize() * green);
        }
    }
    found
}

/// The relief under a sign is that of the surface: its normals are turned with the image, and bend the
/// light as they do around it.
#[test]
fn the_relief_under_a_sign_turns_with_it() {
    let pine = "{ tint = '#c8a165', texture = { normal = './tilted.png' } }";
    let front = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)
	shape = shape:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.24";
    let down = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)
	shape = shape:sign('./number.png', { 0, -0.2, 0 }, { 0, -1, 0 }, 0.24)";
    let mirrored = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine):move(0.5, 0, 0)
	shape = shape:sign('./number.png', { 0.5, 0, 0.2 }, { 0, 0, 1 }, 0.24):mirror('x')";
    let cases = [
        ("straight", format!("{front})"), Vec3::Z),
        (
            "turned by 90",
            format!("{front}, {{ turn = 90 }})"),
            Vec3::Z,
        ),
        ("on a face that looks down", down.to_owned(), Vec3::NEG_Y),
        ("on a mirrored part", mirrored.to_owned(), Vec3::Z),
    ];
    for (name, lines, out) in cases {
        let project = asking_one_picture(&lines, pine);
        project.write("tilted.png", &rgba_png(4, 4, |_, _| TILTED));
        let painted = painted(&project);
        let [signed, around] = bent_on_face(&painted, out, 0.2);
        assert!(
            !signed.is_empty() && !around.is_empty(),
            "{name}: {} and {}",
            signed.len(),
            around.len()
        );
        let first = around[0];
        assert!(first.length() > 0.5, "{name}: {first}");
        for bent in signed.iter().chain(&around) {
            assert!(
                (*bent - first).length() < 0.03,
                "{name}: {bent}, not {first}"
            );
        }
        // Its margin is read along the image too.
        let picture = &painted.shared.picture;
        let is_signed = |it: &Island| matches!(it.texels, Texels::ByPixel(_));
        let at = picture.islands.iter().position(is_signed);
        let place = &picture.layout.as_ref().unwrap().places[at.unwrap()];
        let texel = |x: i64, y: i64| {
            let at = (y * i64::from(painted.size[0]) + x) as usize * 4;
            [0, 1, 2].map(|it| painted.normals[at + it])
        };
        let [x0, y0] = place.at.map(i64::from);
        let [x1, y1] = place.moved;
        assert_eq!(texel(x0 + 1, y0 + 1), texel(x1 + 2, y1 + 2), "{name}");
    }
}

/// The faces of a sign may have corners of their own at one place: around the axis of a lid, or after
/// `:warp`. It is still one piece of its image.
#[test]
fn a_sign_on_a_lid_is_one_island() {
    let lid = "local shape = ka.turned({ { 0, -0.2 }, { 0.2, -0.2 }, { 0.2, 0.2 }, { 0, 0.2 } }, { sides = 64 }):paint(pine)
	shape = shape:sign('./number.png', { 0, 0.2, 0 }, { 0, 1, 0 }, 0.24)";
    let warped = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine):divided(0.05)
	shape = shape:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.24)
	shape = shape:warp(function(x, y, z) return x, y, z + 0.1 * x * x end)";
    for (name, lines) in [("on a lid", lid), ("warped", warped)] {
        let painted = painted(&asking_one_picture(lines, "{ tint = '#c8a165' }"));
        assert_eq!(sign_islands(&painted), 1, "{name}");
        laid_pixel_for_pixel(name, lines);
    }
    // Two signs side by side stay two.
    let two = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)
	shape = shape:sign('./number.png', { -0.12, 0, 0.2 }, { 0, 0, 1 }, 0.24)
	shape = shape:sign('./number.png', { 0.12, 0, 0.2 }, { 0, 0, 1 }, 0.24)";
    let painted = painted(&asking_one_picture(two, "{ tint = '#c8a165' }"));
    assert_eq!(sign_islands(&painted), 2);
}

/// With the 4 texels of its margin on each side, an image fits in one picture at 8,184 pixels on a side.
#[test]
fn an_image_too_large_for_one_picture_is_refused() {
    let lines = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)
	shape = shape:sign('./wide.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.24)";
    let project = asking_one_picture(lines, "{ tint = '#c8a165' }");
    project.write("wide.png", &png(8185, 4));
    match project.model("main.kasset") {
        Ok(_) => panic!("laid"),
        Err(error) => assert!(
            error
                .what
                .contains("8,184 on a side at most in one picture"),
            "{error}"
        ),
    }
    project.write("wide.png", &png(8184, 4));
    if let Err(error) = project.model("main.kasset") {
        panic!("{error}");
    }
    // Without one picture, it is as large as one picture.
    let project = crate_with("box = box:sign('./wide.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)");
    project.write("wide.png", &png(8192, 4));
    if let Err(error) = project.model("main.kasset") {
        panic!("{error}");
    }
}

/// An image that is no more the one the script laid is said and left out, however large it became.
#[test]
fn an_image_replaced_by_a_huge_one_is_said() {
    let lines = "local shape = ka.box(0.6, 0.4, 0.4):paint(pine)
	shape = shape:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.24)";
    let project = asking_one_picture(lines, "{ tint = '#c8a165' }");
    let made = project.model("main.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let wanted = made.picture.expect("the script asks for one picture");
    let run = |asked: &Asked| project.model_with("main.kasset", asked).0;
    let mut shared = Shared::with_models(wanted, &made.sharing, Detail::Fine, run);
    // Its pixels would take more than the memory of the export.
    project.write("number.png", &png(4096, 4096));
    let limits = kassets_core::Limits {
        memory: 32 << 20,
        ..kassets_core::Limits::default()
    };
    let in_picture = shared.in_picture(Shown::from(&made), "crate", &limits, &|| true);
    let in_picture = in_picture.unwrap_or_else(|why| panic!("{why}"));
    let said = in_picture.said.join("\n");
    assert!(
        said.contains("it changed since the script laid it"),
        "{said}"
    );
}

/// What is drawn of a sign of one picture: an image without alpha hides all that is under it, and
/// nothing is painted for it.
#[test]
fn an_opaque_sign_of_one_picture_is_drawn_as_it_is() {
    let script = "local pine = ka.material('pine', { tint = '#c8a165' })
return ka.model({ version = 1, picture = { density = 64 }, make = function()
	local box = ka.box(0.6, 0.4, 0.4):paint(pine)
	box = box:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)
	return ka.part('crate', { box })
end })";
    let half = rgba_png(32, 16, |x, _| [200, 0, 0, if x < 16 { 255 } else { 0 }]);
    for (image, painted) in [(png(32, 16), 0), (half, 1)] {
        let project = Project::new(&[("main.kasset", script)]);
        project.write("number.png", &image);
        let made = project.model("main.kasset");
        let made = made.unwrap_or_else(|error| panic!("{error}"));
        let model = &made.reading.model;
        let limits = kassets_core::Limits::default();
        let over = painting::signs_over(model, &made.signs, made.picture.unwrap(), &limits);
        assert_eq!(over.len(), painted);
    }
}

/// The least and the most of some places.
fn extent(spots: &[Vec2]) -> [Vec2; 2] {
    let least = spots.iter().copied().reduce(Vec2::min).unwrap();
    let most = spots.iter().copied().reduce(Vec2::max).unwrap();
    [least, most]
}

/// The surfaces of a model that wear the material `name`.
fn wearing<'a>(made: &'a Made, name: &str) -> Vec<&'a Surface> {
    let model = &made.reading.model;
    let surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    let is_it = |it: &&Surface| {
        it.material
            .is_some_and(|at| model.materials[at].name == name)
    };
    surfaces.filter(is_it).collect()
}

/// What changes from one door to the next is in no model: they show one mesh, with the material that the
/// script names, whose picture the faces of the sign have the whole of.
#[test]
fn a_sign_with_its_own_material_keeps_the_model_shared() {
    let door = "local number = ka.material('number', { roughness = 0.4 })
return ka.model({ version = 1, make = function()
	local door = ka.box(1, 2, 0.04)
	door = door:sign(number, { 0, 0.5, 0.02 }, { 0, 0, 1 }, 0.2, { height = 0.1 })
	return ka.part('door', { door })
end })";
    let yard = "local door = require('./door.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('yard', {
		door:make({}):named('west'),
		door:make({}):move(2, 0, 0):named('east'),
	})
end })";
    let project = Project::new(&[("yard.kasset", yard), ("door.kasset", door)]);
    let made = project.model("yard.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let model = &made.reading.model;
    let shown: Vec<_> = model.parts.iter().filter_map(|part| part.mesh).collect();
    assert_eq!(shown, [0, 0]);
    // It lays no image, and is the material of the script, as it is said.
    assert!(made.signs.is_empty());
    assert_eq!(model.materials.len(), 1, "{:?}", model.materials);
    assert_eq!(model.materials[0].key(), "number");
    assert_eq!(model.materials[0].roughness, 0.4);
    let signs = wearing(&made, "number");
    assert_eq!(signs.len(), 1);
    let [image, metres] = &signs[0].uv_sets[..] else {
        panic!("{} sets", signs[0].uv_sets.len());
    };
    let [least, most] = extent(image);
    assert!(least.abs_diff_eq(Vec2::ZERO, 1e-4), "{least}");
    assert!(most.abs_diff_eq(Vec2::ONE, 1e-4), "{most}");
    let [least, most] = extent(metres);
    let size = most - least;
    assert!(size.abs_diff_eq(Vec2::new(0.2, 0.1), 1e-4), "{size}");
}

/// The rest of the shape may wear the material of its sign: it is there in metres, by the pattern.
#[test]
fn a_material_on_a_sign_and_beside_it_is_laid_both_ways() {
    let project = crate_with(
        "local plate = ka.material('plate', { texture = { color = './number.png' }, pattern = 0.5 })
	box = box:paint(plate):sign(plate, { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2, { height = 0.1 })",
    );
    let made = project.model("main.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let model = &made.reading.model;
    assert_eq!(model.materials.len(), 1, "{:?}", model.materials);
    let map = model.materials[0].base_color_map.as_ref().unwrap();
    let mut seen = [false; 2];
    for surface in wearing(&made, "plate") {
        for set in &surface.uv_sets {
            assert_eq!(set.len(), surface.positions.len());
        }
        let on_picture = surface.uv_sets[map.uv_set].iter();
        let on_picture = on_picture.map(|spot| map.uv_transform.transform_point2(*spot));
        let [least, most] = extent(&on_picture.collect::<Vec<_>>());
        let is_sign = surface.uv_sets.len() > 1;
        seen[usize::from(is_sign)] = true;
        if is_sign {
            assert!(least.abs_diff_eq(Vec2::ZERO, 1e-4), "{least}");
            assert!(most.abs_diff_eq(Vec2::ONE, 1e-4), "{most}");
        } else {
            // The front alone is 0.6 m wide, and the pattern 0.5 m.
            assert!(most.x - least.x > 1.1, "{least} {most}");
        }
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn a_sign_with_a_material_and_no_height_is_refused() {
    let lay = |shown: &str, options: &str| {
        let line = format!("box = box:sign({shown}, {{ 0, 0, 0.2 }}, {{ 0, 0, 1 }}, 0.2{options})");
        match crate_with(&line).model("main.kasset") {
            Ok(_) => panic!("laid: {line}"),
            Err(error) => error,
        }
    };
    let failed = ScriptErrorKind::Failed;
    let what = ":sign: a material has no image to read the height from";
    assert_error(&lay("pine", ""), failed, Some(4), what);
    assert_error(&lay("pine", ", { turn = 15 }"), failed, Some(4), what);
    // An image has its own: another one would stretch it.
    let what = ":sign: the height is that of the image";
    let error = lay("'./number.png'", ", { height = 0.1 }");
    assert_error(&error, failed, Some(4), what);
}
