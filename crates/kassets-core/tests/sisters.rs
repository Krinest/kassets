//! The textures of a folder: listed, searched, and told which go together. The files here hold no
//! picture: their names are all that is looked at.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::changes::Worn;
use kassets_core::search::Query;
use kassets_core::sisters::{Entry, Group, Textures, beside, name_of};
use kassets_core::{Folder, Role};

use Role::{Colour, Emissive, Height, Metallic, Normal, Occlusion, Opacity, Packed, Roughness};

fn textures(names: &[&str]) -> Textures {
    let mut textures = Textures::default();
    textures.add(names.iter().map(|name| Entry::new(PathBuf::from(name))));
    textures
}

/// What comes with a file, itself included.
fn together(names: &[&str], chosen: &str) -> BTreeMap<Role, PathBuf> {
    textures(names).together(Path::new(chosen))
}

fn files(files: &[(Role, &str)]) -> BTreeMap<Role, PathBuf> {
    let files = files.iter().map(|&(role, name)| (role, name.into()));
    files.collect()
}

/// Whichever of these files is chosen, all of them come, each for what it is.
fn go_together(family: &[(Role, &str)]) {
    let names: Vec<&str> = family.iter().map(|&(_, name)| name).collect();
    for name in &names {
        assert_eq!(together(&names, name), files(family), "{name}");
    }
}

fn is_alone(names: &[&str], chosen: &str) {
    let expected = files(&[(Colour, chosen)]);
    assert_eq!(together(names, chosen), expected, "{chosen}");
}

fn shown(groups: &[Group]) -> Vec<(String, Vec<String>)> {
    let text = |path: &Path| path.to_str().unwrap().to_owned();
    let groups = groups.iter().map(|group| {
        let files = group.files.iter().map(|file| text(file));
        (text(group.folder), files.collect())
    });
    groups.collect()
}

fn group(folder: &str, files: &[&str]) -> (String, Vec<String>) {
    let files = files.iter().map(|&file| file.to_owned());
    (folder.to_owned(), files.collect())
}

/// Everything of a folder, as the window lists it.
fn listed(folder: &Folder) -> Textures {
    let mut textures = Textures::default();
    for some in folder.textures_as_read() {
        let inside = some.files.into_iter().map(|file| {
            let inside = file.strip_prefix(folder.root()).unwrap();
            Entry::new(inside.to_owned())
        });
        textures.add(inside);
    }
    textures
}

// ---------------------------------------------------------------- the list

#[test]
fn the_textures_of_a_folder_are_listed_and_searched() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("opened");
    for path in [
        "opened/lamp.glb",
        "opened/paint.PNG",
        "opened/wood/oak/oak_color.jpg",
        "opened/wood/oak/oak_normal.png",
        "opened/wood/pine.tga",
        "opened/wood/notes.txt",
        // Not read by Kassets.
        "opened/wood/pine.exr",
        "opened/.cache/hidden.png",
        "away/oak.png",
    ] {
        let path = home.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "not a picture").unwrap();
    }
    fs::create_dir(root.join("folder.png")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(home.path().join("away/oak.png"), root.join("oak.png")).unwrap();
        symlink(home.path().join("away"), root.join("linked")).unwrap();
        symlink(home.path().join("away"), root.join("linked.png")).unwrap();
    }
    let folder = Folder::open(&root).unwrap();
    let found = folder.textures();
    assert_eq!(found.files.len(), 4, "{:?}", found.files);
    assert!(found.unread.is_empty() && !found.cut);

    let textures = listed(&folder);
    let oak = ["wood/oak/oak_color.jpg", "wood/oak/oak_normal.png"];
    let expected = [
        group("", &["paint.PNG"]),
        group("wood", &["wood/pine.tga"]),
        group("wood/oak", &oak),
    ];
    assert_eq!(shown(&textures.groups()), expected);

    // By the name first, then by the folder: the folder of the best one comes first.
    let search = |words| shown(&textures.search(&Query::new(words).unwrap()));
    assert_eq!(search("oak NORMAL"), [group("wood/oak", &oak[1..])]);
    let of_wood = [group("wood/oak", &oak), group("wood", &["wood/pine.tga"])];
    assert_eq!(search("wood"), of_wood);
    assert!(search("steel").is_empty());

    // The limits of the models are those of the textures.
    let small = folder.clone().searching_at_most(3, 16).textures();
    assert!(small.cut && small.files.is_empty());
    assert!(folder.searching_at_most(100, 1).textures().cut);
}

#[test]
fn a_texture_listed_twice_is_there_once() {
    let mut textures = textures(&["a/one.png"]);
    textures.add(["a/one.png", "a/two.png"].map(|name| Entry::new(name.into())));
    let expected = [group("a", &["a/one.png", "a/two.png"])];
    assert_eq!(shown(&textures.groups()), expected);
    let found = textures.search(&Query::new("one").unwrap());
    assert_eq!(shown(&found), [group("a", &["a/one.png"])]);
}

#[test]
fn five_thousand_textures_are_listed_at_once() {
    let home = tempfile::tempdir().unwrap();
    for index in 0..2_500 {
        for role in ["color", "normal"] {
            let name = format!("cloth {index}_{role}.png");
            fs::write(home.path().join(name), "not a picture").unwrap();
        }
    }
    let folder = Folder::open(home.path()).unwrap();
    #[cfg(target_os = "linux")]
    let mut opened = {
        let watch = inotify::Inotify::init().unwrap();
        let mask = inotify::WatchMask::OPEN;
        watch.watches().add(folder.root(), mask).unwrap();
        watch
    };

    let textures = listed(&folder);
    assert_eq!(textures.groups()[0].files.len(), 5_000);
    let found = textures.together(Path::new("cloth 42_color.png"));
    let expected = [
        (Colour, "cloth 42_color.png"),
        (Normal, "cloth 42_normal.png"),
    ];
    assert_eq!(found, files(&expected));

    // The folder was opened, and no picture of it.
    #[cfg(target_os = "linux")]
    {
        let mut buffer = [0; 4096];
        let events = opened.read_events(&mut buffer).unwrap();
        let names: Vec<_> = events.map(|event| event.name.map(PathBuf::from)).collect();
        assert!(
            !names.is_empty() && names.iter().all(Option::is_none),
            "{names:?}"
        );
    }
}

// ---------------------------------------------------------------- what goes together

#[test]
fn the_files_that_go_together_are_told_by_their_names() {
    // Short words, the way of the normal, the size at the end.
    go_together(&[
        (Colour, "a/old_planks_diff_2k.jpg"),
        (Normal, "a/old_planks_nor_gl_2k.png"),
        (Roughness, "a/old_planks_rough_2k.png"),
        (Metallic, "a/old_planks_metal_2k.png"),
        (Occlusion, "a/old_planks_ao_2k.jpg"),
        (Height, "a/old_planks_disp_2k.png"),
    ]);
    // Long words in one, the size and the kind of file before them.
    go_together(&[
        (Colour, "Planks012_1K-JPG_Color.jpg"),
        (Normal, "Planks012_1K-JPG_NormalGL.jpg"),
        (Roughness, "Planks012_1K-JPG_Roughness.jpg"),
        (Metallic, "Planks012_1K-JPG_Metalness.jpg"),
        (Occlusion, "Planks012_1K-JPG_AmbientOcclusion.jpg"),
        (Height, "Planks012_1K-JPG_Displacement.jpg"),
        (Opacity, "Planks012_1K-JPG_Opacity.jpg"),
    ]);
    // An exporter, with the three in one.
    go_together(&[
        (Colour, "T_Bench_Base_Color.png"),
        (Normal, "T_Bench_Normal_OpenGL.png"),
        (Emissive, "T_Bench_Emissive.png"),
        (Packed, "T_Bench_OcclusionRoughnessMetallic.png"),
    ]);
    // Dashes, spaces and capitals, not the same in all.
    go_together(&[
        (Colour, "red-clay-albedo.png"),
        (Normal, "Red Clay-normal-ogl.png"),
        (Roughness, "red_clay_ROUGHNESS.png"),
        (Occlusion, "red-clay-ambient-occlusion.png"),
        (Height, "red-clay-height.png"),
    ]);
    // The way of the whole texture after the size.
    go_together(&[
        (Colour, "Slate_COL_2K_METALNESS.jpg"),
        (Normal, "Slate_NRM_2K_METALNESS.jpg"),
        (Metallic, "Slate_METALNESS_2K_METALNESS.jpg"),
    ]);
    // Tiles of one texture, by their number.
    let tiles = [
        "rug_basecolor.1001.png",
        "rug_basecolor.1002.png",
        "rug_normal.1001.png",
        "rug_normal.1002.png",
    ];
    let second = [(Colour, tiles[1]), (Normal, tiles[3])];
    assert_eq!(together(&tiles, tiles[1]), files(&second));
}

#[test]
fn several_sizes_of_one_texture_are_told_apart() {
    let sizes = [
        "brick_diff_1k.jpg",
        "brick_diff_2k.jpg",
        "brick_nor_gl_1k.png",
        "brick_nor_gl_2048.png",
        "brick_rough_1k.png",
        "brick_ao_1k.png",
        "brick_ao_4k.png",
    ];
    // The roughness is there in one size only; the occlusion in two others, and none is better.
    let of_two = [
        (Colour, "brick_diff_2k.jpg"),
        (Normal, "brick_nor_gl_2048.png"),
        (Roughness, "brick_rough_1k.png"),
    ];
    assert_eq!(together(&sizes, "brick_diff_2k.jpg"), files(&of_two));
    let of_one = [
        (Colour, "brick_diff_1k.jpg"),
        (Normal, "brick_nor_gl_1k.png"),
        (Roughness, "brick_rough_1k.png"),
        (Occlusion, "brick_ao_1k.png"),
    ];
    assert_eq!(together(&sizes, "brick_nor_gl_1k.png"), files(&of_one));

    // The same picture saved twice: the one saved as the one that is chosen.
    let kinds = ["tin_color.jpg", "tin_normal.jpg", "tin_normal.png"];
    let expected = [(Colour, kinds[0]), (Normal, kinds[1])];
    assert_eq!(together(&kinds, kinds[0]), files(&expected));
}

#[test]
fn several_colours_share_the_rest() {
    let names = [
        "felt_col_01_1k.png",
        "felt_col_02_1k.png",
        "felt_color_red.png",
        "felt_nor_gl_1k.png",
        "felt_rough_1k.png",
    ];
    let rest = [(Normal, names[3]), (Roughness, names[4])];
    for colour in &names[..3] {
        let mut expected = files(&rest);
        expected.insert(Colour, colour.into());
        assert_eq!(together(&names, colour), expected);
    }
    // None of the colours is the one of the normal map.
    assert_eq!(together(&names, names[3]), files(&rest));
}

#[test]
fn the_three_in_one_come_only_for_what_is_missing() {
    let names = ["tin_color.png", "tin_arm.png", "tin_rough.png"];
    go_together(&[
        (Colour, names[0]),
        (Packed, names[1]),
        (Roughness, names[2]),
    ]);
    let all = [&names[..], &["tin_ao.png", "tin_metallic.png"]].concat();
    let expected = [
        (Colour, "tin_color.png"),
        (Roughness, "tin_rough.png"),
        (Metallic, "tin_metallic.png"),
        (Occlusion, "tin_ao.png"),
    ];
    assert_eq!(together(&all, "tin_color.png"), files(&expected));
}

#[test]
fn a_name_that_is_not_sure_brings_nothing() {
    // No word that says what they are for.
    is_alone(&["wood.png", "wood_normal.png"], "wood.png");
    is_alone(&["wood_old.png", "wood_normal.png"], "wood_old.png");
    // Words that also name a thing, without the colour of the same texture.
    is_alone(
        &["rock_rough_01.png", "rock_normal.png"],
        "rock_rough_01.png",
    );
    is_alone(&["rusty_metal.png", "rusty_ao.png"], "rusty_metal.png");
    is_alone(&["wall_smooth.png"], "wall_smooth.png");
    is_alone(&["letter_m.png", "letter_n.png"], "letter_n.png");
    // Or with it, when that name is the one of another texture.
    let arm = ["chair_color.png", "chair_arm.png", "chair_arm_normal.png"];
    is_alone(&arm, "chair_arm.png");
    is_alone(&arm, "chair_color.png");

    // Near, and not the same.
    let near = [
        "tile_1_1_color.png",
        "tile_11_normal.png",
        "tile_1_normal.png",
        "tile_1_1_dark_normal.png",
        "other/tile_1_1_normal.png",
    ];
    is_alone(&near, near[0]);
    // The normal map of another variant.
    is_alone(
        &["moss_color_01.png", "moss_normal_02.png"],
        "moss_color_01.png",
    );
    // Two that could be it.
    let two = ["moss_color.png", "moss_normal.png", "moss_nrm.png"];
    is_alone(&two, two[0]);

    // What is known and not read is no sister, and brings those of the same texture.
    let gloss = ["ice_color.png", "ice_gloss.png", "ice_normal_dx.png"];
    for name in gloss {
        assert_eq!(together(&gloss, name), files(&[(Colour, gloss[0])]));
    }
    let nothing = together(&["ice_gloss.png"], "ice_gloss.png");
    assert!(nothing.is_empty() && Worn::inside(&nothing).is_none());

    // A normal map alone is one.
    let expected = files(&[(Normal, "ice_normal.png")]);
    assert_eq!(together(&["ice_normal.png"], "ice_normal.png"), expected);
}

#[test]
fn odd_names_are_listed_and_bring_nothing() {
    let long = format!("{}color.png", "_".repeat(200));
    let odd = [
        "_color.png",
        "2k_color.png",
        "color.png",
        "-.png",
        "\u{e9}t\u{e9}_\u{130}.png",
        "a\nb.png",
        "99999999999999999999k_1x1_.png",
        long.as_str(),
    ];
    let all = textures(&odd);
    assert_eq!(all.groups()[0].files.len(), odd.len());
    for name in odd {
        is_alone(&odd, name);
    }
    // One that was never listed is alone too.
    let expected = files(&[(Colour, "gone/away.png")]);
    assert_eq!(all.together(Path::new("gone/away.png")), expected);

    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        // They look the same once what is not UTF-8 is replaced.
        let names: [&[u8]; 2] = [b"\xff_color.png", b"\xfe_normal.png"];
        let names = names.map(|name| PathBuf::from(OsStr::from_bytes(name)));
        let mut all = Textures::default();
        all.add(names.iter().cloned().map(Entry::new));
        assert_eq!(all.groups()[0].files.len(), 2);
        let found = all.together(&names[0]);
        assert_eq!(found, BTreeMap::from([(Colour, names[0].clone())]));
        // A text cannot hold it.
        assert!(Worn::inside(&found).is_none());
    }
}

#[test]
fn a_hundred_thousand_names_made_for_harm_are_told_in_time() {
    let names = (0..100_000_u32).map(|index| {
        // One texture, written in as many ways as there are files.
        let ways = (0..17).map(|bit| if (index >> bit) & 1 == 0 { "_" } else { "-_" });
        let role = ["color", "rough", "arm", "n"][index as usize % 4];
        Entry::new(format!("a{}b_{role}.png", ways.collect::<String>()).into())
    });
    let mut all = Textures::default();
    all.add(names);
    let first = all.groups()[0].files[0].to_owned();
    assert_eq!(all.together(&first).len(), 1);
}

#[test]
fn a_texture_from_elsewhere_brings_its_sisters() {
    let home = tempfile::tempdir().unwrap();
    let place = |name: &str| {
        let path = home.path().join(name);
        fs::write(&path, "not a picture").unwrap();
        path
    };
    let colour = place("oak_color.png");
    let normal = place("oak_normal.png");
    place("oak_rough.exr");
    fs::create_dir(home.path().join("oak_ao.png")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(home.path(), home.path().join("oak_height.png")).unwrap();
    let expected = BTreeMap::from([(Colour, colour.clone()), (Normal, normal)]);
    assert_eq!(beside(&colour), expected);
    assert!(beside(&home.path().join("notes.txt")).is_empty());
    assert!(beside(&home.path().join("gone.png")).is_empty());
}

// ---------------------------------------------------------------- what is chosen at once

#[test]
fn the_files_of_a_texture_are_chosen_at_once() {
    let names = [
        "wood/oak_BaseColor.png",
        "wood/oak_Normal.png",
        "wood/oak_Roughness.png",
        "wood/pine.png",
        "wood/rock_rough.png",
        "wood/rock_rough_color.png",
        // Neither has a colour.
        "metal/steel_normal.png",
        "metal/tin_gloss.png",
        "cloth/felt_col_red.png",
        "cloth/felt_col_blue.png",
        "cloth/felt_nrm.png",
    ];
    let textures = textures(&names);
    let sets = textures.sets();
    let said: Vec<(&str, usize)> = sets
        .iter()
        .map(|set| (set.name.as_str(), set.files.len()))
        .collect();
    let expected = [
        ("felt_blue", 2),
        ("felt_red", 2),
        ("oak", 3),
        ("pine", 1),
        ("rock_rough", 1),
        ("rock_rough", 1),
    ];
    assert_eq!(said, expected);
    // The short way says the same as the long one.
    for set in &sets {
        assert_eq!(set.files, textures.together(&set.file), "{}", set.name);
    }
}

#[test]
fn a_texture_is_named_without_what_it_is_for() {
    for (file, name) in [
        ("T_Bench_Base_Color.png", "T_Bench"),
        ("old_planks_diff_2k.jpg", "old_planks_2k"),
        ("red-clay-albedo.png", "red-clay"),
        ("felt_col_01_1k.png", "felt_01_1k"),
        ("Planks012_1K-JPG_Color.jpg", "Planks012_1K-JPG"),
        ("Slate_COL_2K_METALNESS.jpg", "Slate_2K_METALNESS"),
        ("WoodNormal.png", "WoodNormal"),
        ("color.png", "color"),
        ("wool.rib.png", "wool.rib"),
    ] {
        assert_eq!(name_of(Path::new(file)), name, "{file}");
    }
}

#[test]
fn a_large_folder_is_put_together_without_looking_at_all_of_it_each_time() {
    let kinds = ["color", "normal", "roughness"];
    let names = (0..20_000).flat_map(|at| {
        kinds.map(|kind| Entry::new(PathBuf::from(format!("all/cloth_{at:05}_{kind}.png"))))
    });
    let mut textures = Textures::default();
    textures.add(names);
    // Sixty thousand times sixty thousand names would not end.
    let sets = textures.sets();
    assert_eq!(sets.len(), 20_000);
    assert!(sets.iter().all(|set| set.files.len() == 3));
}
