//! An image that a script lays on a shape: a material of its own, over that of the shape, and a
//! sentence when it cannot be laid.

mod common;

use kassets_script::Made;

use common::Project;

/// A PNG of that many pixels, all black: only what it begins with is read here.
fn png(width: u32, height: u32) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn chunk(file: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        file.extend((data.len() as u32).to_be_bytes());
        let start = file.len();
        file.extend(kind);
        file.extend(data);
        let crc = crc(&file[start..]);
        file.extend(crc.to_be_bytes());
    }
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    // Eight bits of grey, as it is simplest.
    header.extend([8, 0, 0, 0, 0]);
    chunk(&mut file, b"IHDR", &header);
    // Rows of nothing, kept in one block that is not packed.
    let row = width as usize + 1;
    let raw = vec![0_u8; row * height as usize];
    let mut packed = vec![0x78, 0x01];
    for (index, block) in raw.chunks(0xffff).enumerate() {
        let last = (index + 1) * 0xffff >= raw.len();
        packed.push(u8::from(last));
        let length = block.len() as u16;
        packed.extend(length.to_le_bytes());
        packed.extend((!length).to_le_bytes());
        packed.extend(block);
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    packed.extend(((b << 16) | a).to_be_bytes());
    chunk(&mut file, b"IDAT", &packed);
    chunk(&mut file, b"IEND", &[]);
    file
}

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
