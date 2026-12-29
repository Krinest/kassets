//! An image that a script lays on a shape: a material of its own, over that of the shape, and a
//! sentence when it cannot be laid.

mod common;

use kassets_core::glam::Vec3;
use kassets_core::model::Transparency;
use kassets_script::Made;

use common::{Project, png};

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
    let project = Project::new(&[("main.luau", &script)]);
    project.write("number.png", &png(32, 16));
    project
}

#[track_caller]
fn made(lines: &str) -> Made {
    let made = crate_with(lines).model("main.luau");
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn refused(lines: &str, what: &str) {
    match crate_with(lines).model("main.luau") {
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
    let project = Project::new(&[("doors/door.luau", door), ("marks/marks.luau", marks)]);
    project.write("doors/handle.png", &png(16, 16));
    project.write("marks/number.png", &png(32, 16));
    let made = project.model("doors/door.luau");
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
    refused(&lay("pine", "0.2"), "image");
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
    match project.model("main.luau") {
        Ok(_) => panic!("laid"),
        Err(error) => assert!(error.what.contains("8192 on a side at most"), "{error}"),
    }
}

#[test]
fn signs_are_counted_before_they_are_made() {
    let lines = "for _ = 1, 1001 do
		local _ = ka.box(0.1, 0.1, 0.1):sign('./number.png', { 0, 0, 0.05 }, { 0, 0, 1 }, 0.05)
	end";
    refused(lines, "a run lays 1000 signs at most");
}

#[test]
fn a_sign_hides_what_is_under_it() {
    let script = "local glass = ka.material('glass', { tint = '#c8a165', opacity = 0.4, roughness = 0.2, metallic = 0.5, glow = '#ffcc88' })
return ka.model({ version = 1, make = function()
	local pane = ka.box(0.6, 0.4, 0.4):paint(glass)
	pane = pane:sign('./number.png', { 0, 0, 0.2 }, { 0, 0, 1 }, 0.2)
	return ka.part('pane', { pane })
end })";
    let project = Project::new(&[("main.luau", script)]);
    project.write("number.png", &png(32, 16));
    let made = project.model("main.luau");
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
