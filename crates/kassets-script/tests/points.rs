//! The points of a part, and what is placed on them.

mod common;

use std::fs;
use std::path::Path;

use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::made_of::PartKind;
use kassets_core::model::Part;
use kassets_core::{Model, fbx, glb};
use kassets_script::{Asked, Given, Made, ScriptErrorKind};
use tempfile::TempDir;

use common::{Project, assert_error, holds, made};

/// A pipe that says where its end is, whatever its length.
const PIPE: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('long', 1, { min = 0.3, max = 3 }) },
	make = function(s)
		return ka.part('pipe', {
			ka.box(0.04, 0.04, s.long):move(0, 0, s.long / 2),
			ka.point('out'):move(0, 0, s.long),
		})
	end,
})
";

/// A tap that is held by its top: its point is not at its origin, and faces up. Its handle is on its
/// right only.
const TAP: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('tap', {
		ka.box(0.06, 0.1, 0.06),
		ka.part('handle', { ka.box(0.1, 0.02, 0.02) }):move(0.08, 0, 0),
		ka.point('in'):turn('x', -90):move(0, 0.05, 0),
	})
end })
";

/// A model of what is written, beside the pipe and the tap.
fn yard(make: &str) -> Project {
    let script = format!(
        "local pipe = require('./pipe.kasset')
local tap = require('./tap.kasset')
return ka.model({{ version = 1, settings = {{ ka.length('long', 1.2, {{ min = 0.3, max = 3 }}) }}, make = function(s)
{make}
end }})"
    );
    Project::new(&[
        ("yard.kasset", &script),
        ("pipe.kasset", PIPE),
        ("tap.kasset", TAP),
    ])
}

#[track_caller]
fn yard_with(make: &str) -> Made {
    let made = yard(make).model("yard.kasset");
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn part<'a>(model: &'a Model, path: &str) -> &'a Part {
    let at = model.part_at(path);
    &model.parts[at.unwrap_or_else(|| panic!("no {path}"))]
}

#[track_caller]
fn assert_same_place(one: Mat4, other: Mat4, what: &str) {
    assert!(one.abs_diff_eq(other, 1e-5), "{what}: {one} and {other}");
}

/// Whether nothing is left of a turn that was undone, nor of a quarter of one.
fn is_exact(place: Mat4) -> bool {
    let turn = [place.x_axis, place.y_axis, place.z_axis];
    let mut numbers = turn.iter().flat_map(|axis| axis.to_array());
    numbers.all(|v| v == 0.0 || v.abs() == 1.0)
}

const LINE: &str = "\
	local one = pipe:make({ long = s.long }):turn('y', 30):move(0, 0.8, 0)
	local out = one:point('out')
	return ka.part('line', { one, tap:make():onto('in', out):named('tap') })";

#[test]
fn a_piece_is_placed_on_a_point_of_another() {
    let project = yard(LINE);
    for long in [1.2, 0.3, 3.0] {
        let asked = Asked {
            settings: [("long".to_owned(), Given::Number(long))].into(),
            ..Asked::default()
        };
        let (made, _) = project.model_with("yard.kasset", &asked);
        let made = made.unwrap_or_else(|error| panic!("{error}"));
        let model = &made.reading.model;
        let out = part(model, "line/pipe/out").world;
        // The end of a pipe of that length, turned by 30 degrees.
        let end = Vec3::new(0.5, 0.0, 0.75_f32.sqrt()) * long as f32 + Vec3::Y * 0.8;
        assert!(out.w_axis.truncate().distance(end) < 1e-5, "{out}");
        assert_same_place(part(model, "line/tap/in").world, out, "the tap");
    }

    // Without a turn between the two, or with one that is undone, nothing is left of it.
    for (pipe, tap) in [("", ""), ("", ":turn('y', 30)"), (":turn('y', 90)", "")] {
        let made = yard_with(&format!(
            "local plug = ka.part('plug', {{ ka.point('in'):move(0.1, 0.2, 0.3) }}){tap}
            local out = pipe:make(){pipe}:point('out')
            return ka.part('line', {{ plug:onto('in', out) }})"
        ));
        let plug = part(&made.reading.model, "line/plug").local;
        assert!(is_exact(plug), "{pipe} {tap}: {plug}");
        if pipe.is_empty() {
            assert_eq!(plug, Mat4::from_translation(plug.w_axis.truncate()));
        }
    }
    // A thousand pieces, each on the one before.
    let made = made(
        "local rod = ka.part('rod', { ka.point('start'), ka.point('end'):turn('y', 30):move(0, 0, 0.1) })
        local all = { rod:named('rod_1') }
        for i = 2, 1201 do all[i] = rod:onto('start', all[i - 1]:point('end')):named('rod_' .. i) end
        return ka.part('ring', all)",
    );
    let model = made.unwrap_or_else(|error| panic!("{error}")).reading.model;
    // Twelve make a whole turn, a hundred times.
    let last = part(&model, "ring/rod_1201").local;
    assert_same_place(last, Mat4::IDENTITY, "the last one");
}

#[test]
fn the_point_of_a_part_follows_where_it_is_placed() {
    let made = yard_with(
        "local one = pipe:make({ long = 1 })
        local before = one:point('out')
        local rack = ka.part('rack', { one:turn('x', 90):move(0, 1, 0):named('left'), one:named('right') })
        rack = rack:turn('z', 30):move(1, 2, 3)
        return ka.part('yard', {
            before,
            one:move(5, 0, 0):point('out'):named('moved'),
            one:mirror('z'):move(0, 0, -1):point('out'):named('mirrored'),
            rack:point('left/out'):named('inside'),
            rack,
        })",
    );
    let model = &made.reading.model;
    // It keeps its name, and stays where it was read.
    let at = |path: &str| part(model, path).world;
    let end = Mat4::from_translation(Vec3::Z);
    assert_eq!(at("yard/out"), end);
    assert_eq!(
        at("yard/moved"),
        Mat4::from_translation(Vec3::new(5.0, 0.0, 1.0))
    );
    let inside = model.part_at("yard/inside").unwrap();
    assert_same_place(
        model.parts[inside].world,
        at("yard/rack/left/out"),
        "the path",
    );
    assert_eq!(made.made_of.kind_of(model, inside), PartKind::Point);
    // Its +Z and its +Y are mirrored, and the third axis follows: X is turned, and no mirror is left.
    let half = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
    let mirrored = Mat4::from_rotation_translation(half, Vec3::Z * -2.0);
    assert_same_place(at("yard/mirrored"), mirrored, "the mirror");

    // What is placed on the point of a mirrored part is no mirror, and one that is stays one.
    let made = yard_with(
        "local one = pipe:make()
        local out, over = one:mirror('x'):point('out'), one:point('out')
        return ka.part('yard', {
            tap:make():named('plain'),
            tap:make():onto('in', out):named('on_a_mirror'),
            tap:make():mirror('x'):named('mirror'),
            tap:make():mirror('x'):turn('y', 40):onto('in', over):named('mirror_on'),
            tap:make():mirror('z'):onto('in', out:mirror('y')):named('mirror_on_a_mirror'),
        })",
    );
    let model = &made.reading.model;
    let mesh = |tap: &str| part(model, &format!("yard/{tap}")).mesh.expect("a mesh");
    let is_mirror = |tap: &str| {
        let tap = model.part_at(&format!("yard/{tap}")).unwrap();
        made.made_of.is_in_a_mirror(tap)
    };
    assert_eq!(mesh("on_a_mirror"), mesh("plain"));
    assert!(!is_mirror("on_a_mirror"));
    for tap in ["mirror_on", "mirror_on_a_mirror"] {
        assert_eq!(mesh(tap), mesh("mirror"), "{tap}");
        assert!(is_mirror(tap), "{tap}");
    }
    let end = part(model, "yard/mirror_on/in").world.w_axis.truncate();
    assert!(end.distance(Vec3::Z) < 1e-5, "{end}");

    holds(
        "local at = ka.part('pipe', { ka.point('out'):move(1, 2, 3) }):move(0, 0, 1):point('out'):xyz()
        return #at == 3 and at[1] == 1 and at[2] == 2 and at[3] == 4",
    );
}

#[test]
fn two_faces_look_at_each_other() {
    let made = yard_with(
        "local crate = ka.part('crate', { ka.box(1, 1, 1), ka.point('front'):move(0, 0.2, 0.5) })
        local front = crate:point('front')
        return ka.part('yard', {
            crate,
            crate:onto('front', front, { facing = true }):named('other'),
            crate:onto('front', front, { facing = false }):named('same'),
        })",
    );
    let model = &made.reading.model;
    let (one, other) = (
        part(model, "yard/crate/front").world,
        part(model, "yard/other/front").world,
    );
    assert_eq!(other.w_axis, one.w_axis);
    assert_eq!((other.z_axis, other.y_axis), (-one.z_axis, one.y_axis));
    // Half a turn, to the last bit.
    assert!(is_exact(part(model, "yard/other").local));
    let bounds = model.part_bounds(model.part_at("yard/other").unwrap());
    let bounds = bounds.unwrap();
    assert!((bounds.min.z - 0.5).abs() < 1e-6 && (bounds.max.z - 1.5).abs() < 1e-6);
    assert_eq!(part(model, "yard/same").local, Mat4::IDENTITY);
}

#[test]
fn a_piece_is_turned_around_the_point_it_goes_to() {
    // The +Y of the hook lies along the +X of the model, away from its origin.
    let made = yard_with(
        "local wall = ka.part('wall', { ka.point('hook'):turn('z', -90):move(3, 1, 0) })
        local lamp = ka.part('lamp', { ka.box(0.2, 0.2, 0.2), ka.point('top'):move(0, 0.1, 0.3) })
        local hook = wall:point('hook')
        return ka.part('yard', {
            wall,
            lamp:onto('top', hook):named('plain'),
            lamp:onto('top', hook, { turn = 0 }):named('none'),
            lamp:onto('top', hook, { turn = 30 }):named('turned'),
            lamp:onto('top', hook, { turn = 30, facing = true }):named('both'),
        })",
    );
    let model = &made.reading.model;
    let hook = part(model, "yard/wall/hook").world;
    for (name, degrees) in [("plain", 0.0_f32), ("turned", 30.0), ("both", 210.0)] {
        let top = part(model, &format!("yard/{name}/top")).world;
        let turn = Mat4::from_rotation_y(degrees.to_radians());
        assert_same_place(top, hook * turn, name);
    }
    let [plain, none] = ["plain", "none"].map(|it| part(model, &format!("yard/{it}")).local);
    assert_eq!(plain, none);
}

#[test]
fn a_piece_placed_on_a_point_is_still_an_occurrence() {
    let project = yard(
        "local out = pipe:make({ long = 2 }):point('out')
        return ka.part('yard', {
            tap:make():move(3, 0, 0):named('moved'),
            tap:make():onto('in', out):named('placed', { label = 'By the wall' }),
        })",
    );
    let made = project.model("yard.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let model = &made.reading.model;
    let [moved, placed] =
        ["moved", "placed"].map(|it| model.part_at(&format!("yard/{it}")).unwrap());
    assert_eq!(made.made_of.kind_of(model, placed), PartKind::Occurrence);
    // The same model, of the same key, and one mesh for the two.
    assert_eq!(made.made_of.parts[placed], made.made_of.parts[moved]);
    let source = made.made_of.parts[placed].as_ref().expect("a source")[0];
    let root = project.folder().root().to_owned();
    assert_eq!(made.made_of.sources[source].key(&root), "tap");
    assert_eq!(model.parts[placed].mesh, model.parts[moved].mesh);
    assert_eq!(made.made_of.labels[placed].as_deref(), Some("By the wall"));
}

/// Files of Kassets, in a project that says that they are twice as large: a point has the place of that
/// size, and what is placed on it keeps its own.
#[test]
fn a_point_of_a_placed_file_is_read() {
    let post = made(
        "return ka.part('post', {
            ka.box(0.1, 2, 0.1),
            ka.part('arm', { ka.box(0.5, 0.1, 0.1), ka.point('hook'):turn('y', 90):move(0.25, 0, 0) }):move(0.3, 1, 0),
            ka.part('foot', { ka.point('hook') }):move(0, -1, 0),
        })",
    );
    let post = post.unwrap_or_else(|error| panic!("{error}")).reading.model;
    for name in ["post.glb", "post.fbx"] {
        let project = Project::new(&[(
            "yard.kasset",
            &format!(
                "local post = ka.file('./{name}')
return ka.model({{ version = 1, make = function()
	local one = post:make():turn('y', 90):move(3, 0, 0)
	local lamp = ka.part('lamp', {{ ka.box(0.2, 0.2, 0.2), ka.point('top'):move(0, 0.1, 0) }})
	return ka.part('yard', {{ one, lamp:onto('top', one:point('arm/hook')) }})
end }})"
            ),
        )]);
        project.write(
            "kassets.toml",
            format!("[scale]\n\"{name}\" = 2\n").as_bytes(),
        );
        write(&post, project.folder().root(), name);
        let made = project.model("yard.kasset");
        let model = made
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .reading
            .model;
        let hook = part(&model, "yard/post/arm/hook").world;
        let top = part(&model, "yard/lamp/top").world;
        let [hook_at, top_at] = [hook, top].map(|it| it.w_axis.truncate());
        assert!(
            hook_at.distance(Vec3::new(3.0, 2.0, -1.1)) < 1e-4,
            "{name}: {hook_at}"
        );
        assert!(top_at.distance(hook_at) < 1e-4, "{name}: {top_at}");
        let faces = hook.z_axis.truncate().normalize();
        assert!(
            top.z_axis.truncate().distance(faces) < 1e-4,
            "{name}: {top}"
        );
    }
}

fn write(model: &Model, home: &Path, name: &str) -> Vec<u8> {
    let path = home.join(name);
    if name.ends_with(".glb") {
        glb::write(model, &path, &glb::Options::default()).unwrap_or_else(|e| panic!("{e}"));
    } else {
        fbx::write(model, &path, false).unwrap_or_else(|e| panic!("{e}"));
    }
    fs::read(&path).unwrap()
}

#[test]
fn a_point_that_is_not_there_says_the_nearest_name() {
    let rack = "local tap = ka.part('tap', { ka.point('in'), ka.point('out') })
        local rack = ka.part('rack', { tap:named('left'), tap:named('right'), ka.point('out') })
        return ka.part('yard', { ";
    for (read, why) in [
        (
            "tap:point('outt')",
            "the part \"tap\" has no point \"outt\": \"out\"?",
        ),
        (
            "tap:point('valve')",
            "the part \"tap\" has no point \"valve\": there are \"in\", \"out\"",
        ),
        (
            "rack:point('left/inn')",
            "the part \"rack\" has no point \"left/inn\": \"left/in\"?",
        ),
        (
            "rack:point('in')",
            "the part \"rack\" has 2 points \"in\": the path tells which, as \"left/in\" or \"right/in\"",
        ),
        // It is there, and holds others.
        ("rack:point('left')", "has no point \"left\""),
        (
            "ka.point('in'):point('in')",
            "has no point \"in\": there is none",
        ),
        (
            "tap:onto('on', tap:point('out'))",
            "has no point \"on\": \"in\"?",
        ),
    ] {
        let error = made(&format!("{rack}{read} }})")).unwrap_err();
        assert_error(&error, ScriptErrorKind::Failed, Some(4), why);
    }
    // The path of the one that the rack holds itself is its name.
    let there = made(&format!(
        "{rack}rack:point('out'), rack:point('right/out') }})"
    ));
    assert!(there.is_ok(), "{:?}", there.err());

    // Two of one name in one part are told by their ranks, as in the paths of the model.
    let second = made(
        "local twice = ka.part('twice', { ka.point('in'), ka.point('in'):move(1, 0, 0) })
        return ka.part('yard', { twice:point('in#2') })",
    );
    let model = second
        .unwrap_or_else(|error| panic!("{error}"))
        .reading
        .model;
    assert_eq!(model.parts[1].pivot(), Vec3::X);

    // The name alone, or a path that ends with it, could mean either.
    let twice = "local twice = ka.part('twice', { ka.point('in'), ka.point('in'):move(1, 0, 0) })
        local rack = ka.part('rack', { twice })
        return ka.part('yard', { ";
    for (read, part, written) in [
        ("twice:point('in')", "twice", "in"),
        ("rack:point('twice/in')", "rack", "twice/in"),
        ("twice:onto('in', ka.point('there'))", "twice", "in"),
    ] {
        let error = made(&format!("{twice}{read} }})")).unwrap_err();
        let why = format!(
            "the part \"{part}\" has 2 points \"{written}\": only their order tells them apart, give each a name of its own"
        );
        assert_error(&error, ScriptErrorKind::Failed, Some(4), &why);
    }

    // One that these settings take away.
    let pipe = PIPE.replace(
        "ka.point('out'):move(0, 0, s.long)",
        "ka.point(s.long > 2 and 'end' or 'out'):move(0, 0, s.long)",
    );
    let project = yard(LINE);
    project.write("pipe.kasset", pipe.as_bytes());
    assert!(project.model("yard.kasset").is_ok());
    let asked = Asked {
        settings: [("long".to_owned(), Given::Number(2.5))].into(),
        ..Asked::default()
    };
    let error = project.model_with("yard.kasset", &asked).0.unwrap_err();
    let why = "the part \"pipe\" has no point \"out\": there are \"end\"";
    assert_error(&error, ScriptErrorKind::Failed, Some(5), why);
}

/// The points that a script reads leave nothing in what it makes, and a piece that is placed on one is
/// that of the same numbers written by hand.
#[test]
fn a_script_without_onto_gives_the_same_bytes() {
    let by_hand = "\
	local one = pipe:make({ long = s.long }):move(0, 0.8, 0)
	return ka.part('line', { one, tap:make():turn('x', 90):move(0, 0.8, s.long - 0.05):named('tap') })";
    let read = by_hand.replace(
        "\treturn",
        "\tlocal _ = one:point('out'):move(1, 0, 0):xyz()\n\treturn",
    );
    let placed = "\
	local one = pipe:make({ long = s.long }):move(0, 0.8, 0)
	return ka.part('line', { one, tap:make():onto('in', one:point('out')):named('tap') })";
    let of = |make: &str| {
        let home = TempDir::new().unwrap();
        let project = yard(make);
        let made = project.model("yard.kasset");
        let made = made.unwrap_or_else(|error| panic!("{error}"));
        let root = project.folder().root().to_owned();
        let sources = made.made_of.sources.iter();
        let keys: Vec<String> = sources.map(|it| it.key(&root)).collect();
        let bytes = ["line.glb", "line.fbx"].map(|it| write(&made.reading.model, home.path(), it));
        (keys, bytes)
    };
    let expected = of(by_hand);
    assert!(of(&read) == expected, "the points that are read");
    assert!(of(placed) == expected, "the piece that is placed");
}

/// Ten thousand of ten thousand: each is found without a look at the others.
#[test]
fn ten_thousand_points_are_read_in_time() {
    let made = made(
        "local all = {}
        for i = 1, 10000 do all[i] = ka.part('tap_' .. i, { ka.point('in'):move(i, 0, 0) }) end
        local rack, far = ka.part('rack', all), 0
        for i = 1, 10000 do far += rack:point('tap_' .. i .. '/in'):xyz()[1] end
        assert(far == 50005000)
        return rack",
    );
    assert!(made.is_ok(), "{:?}", made.err());
}
