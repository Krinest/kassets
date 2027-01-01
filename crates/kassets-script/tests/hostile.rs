//! What a script may do to the functions of `ka` to do harm, or by mistake: an error that says what is
//! wrong, in its time and in its memory.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Project, assert_error, holding, made};
use kassets_core::solids::Budget;
use kassets_script::api::{FUNCTIONS, On};
use kassets_script::{Given, Made, ScriptError, ScriptErrorKind};

fn failed(made: Result<Made, ScriptError>, line: u32, what: &str) {
    let error = made.unwrap_err();
    println!("{error}");
    assert_error(&error, ScriptErrorKind::Failed, Some(line), what);
}

fn over(made: Result<Made, ScriptError>, what: &str) {
    let error = made.unwrap_err();
    println!("{error}");
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    assert!(error.what.contains(what), "{what}: {error}");
}

#[test]
fn a_part_in_itself_is_an_error() {
    failed(
        made("local all = {}\nall[1] = all\nreturn ka.part('a', all)"),
        4,
        "thing 1 of the part \"a\" is a list",
    );
    // A part holds what was in the list when it was made.
    let model = made(
        "local all = { ka.box(1, 1, 1) }
        local a = ka.part('a', all)
        all[2] = a
        return ka.part('b', all)",
    );
    assert_eq!(model.unwrap().reading.model.parts.len(), 2);
    failed(
        made("local a = ka.part('a', {})\nfor _ = 1, 200 do a = ka.part('a', { a }) end\nreturn a"),
        3,
        "more than 100 are inside each other",
    );
}

#[test]
fn a_part_that_doubles_ends_with_an_error() {
    over(
        made("local a = ka.point('a')\nfor _ = 1, 64 do a = ka.part('a', { a, a }) end\nreturn a"),
        "parts: 100,000 at most",
    );
    over(
        made(
            "local a = ka.part('a', { ka.box(1, 1, 1, { round = 0.1 }) })
            for _ = 1, 15 do a = ka.part('a', { a, a, a }) end return a",
        ),
        "at most",
    );
}

#[test]
fn a_list_that_is_too_long_is_an_error() {
    let start = Instant::now();
    for make in [
        "return ka.part('a', table.create(6e7, ka.box(1, 1, 1)))",
        "return ka.turned(table.create(1e7, { 1, 1 }))",
        "return ka.skin(table.create(1e7, {}))",
        // One ring, a hundred thousand times.
        "local ring = ka.ring(1, 1, 0, { sides = 10000 }) return ka.skin(table.create(1e5, ring))",
        "return ka.swept({ { 0, 0, 0 }, { 0, 1, 0 } }, { side = { 1, 0, 0 }, width = table.create(1e7, 1), height = 1 })",
    ] {
        over(made(make), "");
    }
    // More than Luau itself puts in a table.
    failed(
        made("return ka.part('a', table.create(1e8, ka.box(1, 1, 1)))"),
        2,
        "table overflow",
    );
    failed(
        made("return ka.part('a', table.create(1e6, ka.box(1, 1, 1)))"),
        2,
        "1,000,000 things: 100,000 at most",
    );
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_list_that_is_no_list_is_an_error() {
    for (things, what) in [
        (
            "{ ka.box(1, 1, 1), seat = ka.box(1, 1, 1) }",
            "it holds something at \"seat\"",
        ),
        ("{ [1] = ka.box(1, 1, 1), [3] = ka.box(1, 1, 1) }", "at 3"),
        ("{ [0] = ka.box(1, 1, 1) }", "at 0"),
        ("{ [1.5] = ka.box(1, 1, 1) }", "at 1.5"),
        ("{ [{}] = 1 }", "at a list"),
    ] {
        failed(made(&format!("return ka.part('a', {things})")), 2, what);
    }
    failed(
        made("return ka.turned({ { 1, 0 }, { 0 / 0, 1 } })"),
        2,
        "ka.turned",
    );
    failed(
        made("return ka.turned({ { 1, 0 }, { 1, math.huge } })"),
        2,
        "ka.turned",
    );
}

#[test]
fn a_metatable_on_the_options_is_refused() {
    for make in [
        "ka.box(1, 1, 1, setmetatable({}, { __index = function() while true do end end }))",
        "ka.box(1, 1, 1, setmetatable({ round = 0.1 }, {}))",
        "ka.part('a', setmetatable({}, { __len = function() return 1e9 end }))",
        "ka.part('a', setmetatable({}, { __iter = function() return next, {} end }))",
        "ka.turned({ setmetatable({ 1, 0 }, {}), { 1, 1 } })",
        "ka.material('a', { texture = setmetatable({}, { __index = {} }) })",
    ] {
        failed(made(&format!("return {make}")), 2, "has a metatable");
    }
    // What is held cannot be opened nor written.
    for (make, what) in [
        ("return setmetatable(ka.box(1, 1, 1), {})", "table expected"),
        ("return rawset(ka.box(1, 1, 1), 'a', 1)", "table expected"),
        ("ka.box = nil", "readonly"),
        ("rawset(ka, 'box', nil)", "readonly"),
        ("ka.box(1, 1, 1).move = nil", "never changed"),
    ] {
        failed(made(make), 2, what);
    }
    let shut = "for _, it in { ka, ka.box(1, 1, 1), ka.point('a'), ka.material('a'), s } do
        assert(getmetatable(it) == false)
    end
    return ka.point('a')";
    made(shut).unwrap();
}

/// Its triangles and its memory are given to the warp while it lasts.
#[test]
fn a_warp_that_calls_what_makes_is_an_error() {
    let inside = "nothing is made inside the function of :warp";
    for call in [
        "ka.box(1, 1, 1)",
        "ka.box(1, 1, 1):warp(function(x, y, z) return x, y, z end)",
        "ka.part('a', {})",
        "ka.material('a')",
        "ka.turned({ { 1, 0 }, { 1, 1 } })",
    ] {
        let warp = format!("ka.box(1, 1, 1):warp(function(x, y, z)\n{call}\nreturn x, y, z end)");
        failed(holding(&warp), 3, inside);
    }
    let script = "local leg = ka.model({ version = 1, make = function() return ka.point('a') end })
        return ka.model({ version = 1, make = function()
            return ka.part('b', { ka.box(1, 1, 1):warp(function(x, y, z)
                leg:make()
                return x, y, z
            end) })
        end })";
    failed(
        Project::new(&[("main.kasset", script)]).model("main.kasset"),
        4,
        inside,
    );
    // Caught, it changes nothing.
    let caught =
        "ka.box(1, 1, 1):warp(function(x, y, z) pcall(ka.box, 1, 1, 1) return x, y, z end)";
    let model = holding(caught).unwrap().reading.model;
    let same = holding("ka.box(1, 1, 1)").unwrap().reading.model;
    assert_eq!(model.bounds(), same.bounds());
}

#[test]
fn a_warp_that_yields_is_an_error() {
    let warp = "ka.box(1, 1, 1):warp(function(x, y, z)\ncoroutine.yield(x)\nreturn x, y, z end)";
    failed(holding(warp), 3, "yield");
    failed(
        made(&format!(
            "return coroutine.wrap(function() return ka.part('a', {{ {warp} }}) end)()"
        )),
        3,
        "yield",
    );
}

#[test]
fn a_warp_that_fails_says_its_line() {
    let warp = |body: &str| {
        holding(&format!(
            "ka.box(1, 1, 1):warp(function(x, y, z)\n{body}\nend)"
        ))
    };
    failed(warp("error('no')"), 3, "no");
    failed(warp("return x.y"), 3, "index");
    for (body, what) in [
        (
            "return x, y",
            "gives back a number, a number, nothing: three numbers",
        ),
        (
            "return 'a', {}, z",
            "gives back a text, a list, a number: three numbers",
        ),
        ("return x, y, 0 / 0", "a number the function gives back"),
        ("return x, math.huge, z", "a number the function gives back"),
        ("return x, 1e300, z", "a number the function gives back"),
        ("", "nothing, nothing, nothing"),
    ] {
        let error = warp(body).unwrap_err();
        println!("{error}");
        assert!(
            error.kind == ScriptErrorKind::Failed && error.what.contains(what),
            "{error}"
        );
        assert_eq!(error.line, Some(2), "{error}");
    }
    failed(
        holding("ka.box(1, 1, 1):warp()"),
        2,
        "is nothing: a function",
    );
}

#[test]
fn a_warp_that_never_ends_is_stopped() {
    for body in [
        "while true do end",
        "while true do pcall(error) end",
        "return pcall(function() while true do end end)",
    ] {
        let script = format!(
            "return ka.model({{ version = 1, make = function()
            return ka.part('a', {{ ka.box(1, 1, 1):warp(function()\n{body}\nend) }}) end }})"
        );
        let mut project = Project::new(&[("main.kasset", &script)]);
        project.limits.time = Duration::from_millis(300);
        let start = Instant::now();
        let error = project.model("main.kasset").unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::TooLong, "{error}");
        assert!(start.elapsed() < Duration::from_millis(1500), "{body}");
    }
}

#[test]
fn a_warp_that_keeps_its_arguments_does_no_harm() {
    let model = made(
        "local kept, me = {}, nil
        local shape = ka.box(1, 1, 1)
        local warped = shape:warp(function(...)
            table.insert(kept, { ... })
            me = shape
            return ...
        end)
        kept[1][1] = 1e9
        return ka.part('a', { warped, me })",
    );
    let bounds = model.unwrap().reading.model.bounds().unwrap();
    assert_eq!(bounds.size().to_array(), [1.0; 3]);
}

#[test]
fn a_name_that_a_path_cannot_hold_is_refused() {
    for (name, why) in [
        ("''", "it is empty"),
        ("'  '", "it is empty"),
        ("'a/b'", "a name has no \"/\", \"#\" nor \"~\""),
        ("'leg#2'", "a name has no"),
        ("'~0'", "a name has no"),
        ("'a\\nb'", "one line"),
        ("'a\\0'", "one line"),
        ("'\\27[31m'", "one line"),
        ("string.rep('a', 101)", "longer than 100"),
        ("string.rep('a', 1e7)", "too long"),
        ("'\\xff'", "not UTF-8"),
        ("1", "is a number: a name"),
        ("nil", "is nothing: a name"),
    ] {
        for make in [
            format!("return ka.part({name}, {{}})"),
            format!("return ka.point({name})"),
            format!("return ka.point('a'):named({name})"),
            format!("return ka.material({name})"),
        ] {
            failed(made(&make), 2, why);
        }
    }
    let model = made("return ka.point('pied avant, à gauche')")
        .unwrap()
        .reading
        .model;
    assert_eq!(model.part_path(0), "pied avant, à gauche");
}

#[test]
fn a_part_in_two_places_is_two_parts() {
    let model = made(
        "local leg = ka.part('leg', { ka.box(1, 1, 1), ka.point('foot') })
        return ka.part('a', { leg, ka.part('b', { leg:move(1, 0, 0), leg }), leg })",
    );
    let model = model.unwrap().reading.model;
    let all: Vec<_> = (0..model.parts.len())
        .map(|it| model.part_path(it))
        .collect();
    let wanted = [
        "a",
        "a/leg",
        "a/leg/foot",
        "a/b",
        "a/b/leg",
        "a/b/leg/foot",
        "a/b/leg#2",
        "a/b/leg#2/foot",
        "a/leg#2",
        "a/leg#2/foot",
    ];
    assert_eq!(all, wanted);
    assert_eq!(model.meshes.len(), 1);
}

#[test]
fn a_part_that_is_given_back_without_end_does_not_note_all_that_gave_it() {
    let made = made(
        "local kept = ka.point('a')
        local same = ka.model({
            version = 1,
            settings = { ka.whole('at', 0) },
            make = function() return kept end,
        })
        for i = 1, 20000 do kept = same:make({ at = i }) end
        return ka.part('all', { kept, kept })",
    );
    let made_of = made.unwrap().made_of;
    let [Some(all), Some(one), Some(other)] = &made_of.parts[..] else {
        panic!("{:?}", made_of.parts)
    };
    assert_eq!((all.len(), one.len()), (1, 50));
    // The copies share the list, and the last one to give it comes first.
    assert!(Arc::ptr_eq(one, other));
    assert_eq!(made_of.sources.len(), 51);
    let last = &made_of.sources[one[0]];
    assert_eq!(last.settings, [("at".to_owned(), Given::Number(20_000.0))]);
}

/// Nothing that is kept out of Luau is without a limit, caught or not.
#[test]
fn what_is_made_without_end_is_stopped() {
    for (make, kinds) in [
        (
            "while true do ka.box(1, 1, 1, { round = 0.1 }) end",
            &[ScriptErrorKind::TooMuchMemory][..],
        ),
        (
            "while true do ka.point('a') end",
            &[ScriptErrorKind::TooMuchMemory],
        ),
        (
            "local at = 0 while true do at += 1 ka.material('m' .. at) end",
            &[ScriptErrorKind::TooMuchMemory],
        ),
        (
            "while true do ka.length('a', 1, { min = 0, max = 2 }) end",
            &[ScriptErrorKind::TooMuchMemory],
        ),
        (
            "while true do ka.model({ version = 1, make = error }) end",
            &[ScriptErrorKind::Failed],
        ),
        (
            "while true do ka.ring(1, 1, 1, { sides = 10000 }) end",
            &[ScriptErrorKind::TooLong],
        ),
        (
            "while true do pcall(ka.box, 1, 1, 1) end",
            &[ScriptErrorKind::TooLong],
        ),
        (
            "local a = ka.box(1, 1, 1) while true do a = a:move(0, 0, 0) end",
            &[ScriptErrorKind::TooLong],
        ),
    ] {
        let script = format!("return ka.model({{ version = 1, make = function()\n{make}\nend }})");
        let mut project = Project::new(&[("main.kasset", &script)]);
        project.limits.shapes = Budget {
            triangles: 100_000,
            bytes: 32 << 20,
            ..Budget::default()
        };
        project.limits.time = Duration::from_secs(3);
        let start = Instant::now();
        let error = project.model("main.kasset").unwrap_err();
        println!("{:?} {error}", start.elapsed());
        assert!(kinds.contains(&error.kind), "{make}: {error}");
        assert!(start.elapsed() < Duration::from_millis(4500), "{make}");
    }
}

/// Whatever it is given, a function answers with a value or with a sentence.
#[test]
fn any_value_given_to_any_function_is_answered() {
    let mut calls = String::new();
    for function in FUNCTIONS {
        let on = match function.on {
            On::Ka => &["ka"][..],
            On::Shape => &["shape"],
            On::Part => &["part"],
            On::Both => &["shape", "part"],
            On::Model => &["leg"],
        };
        for on in on {
            let (name, own) = (function.name, function.on == On::Ka);
            calls.push_str(&format!(
                "{{ {on}.{name}, {} }},\n",
                if own { "nil" } else { on }
            ));
        }
    }
    let script = format!(
        "local leg = ka.model({{ version = 1, make = function() return ka.point('a') end }})
        return ka.model({{ version = 1, make = function(s)
            local shape, part = ka.box(1, 1, 1), ka.point('a')
            local itself = {{}}
            itself[1] = itself
            local values = {{ false, true, 0, -1, 0.5, 1e300, 0 / 0, math.huge, '', 'a', 'x', '\\0', {{}}, {{ 1 }},
                {{ {{ 1, 0 }}, {{ 1, 1 }} }}, itself, ka, s, shape, part, leg, ka.material('a'), error, vector.one,
                buffer.create(8), coroutine.create(error), {{ round = {{}} }}, {{ min = 1, max = 0 }} }}
            local function check(fine, value)
                assert(fine or type(value) ~= 'string' or #value > 0)
            end
            for _, call in {{\n{calls}}} do
                local does, on = call[1], call[2]
                local function try(...)
                    check(pcall(does, ...))
                    if on then check(pcall(does, on, ...)) end
                end
                try()
                for _, a in values do
                    try(a)
                    for _, b in values do
                        try(a, b)
                        try(1, a, b)
                        try('a', a, b)
                        try(1, 1, 1, a, b)
                        try(a, b, a, b, a, b, a, b)
                    end
                end
            end
            return part
        end }})"
    );
    let mut project = Project::new(&[("main.kasset", &script)]);
    project.limits.time = Duration::from_secs(60);
    if let Err(error) = project.model("main.kasset") {
        // The limits hold for what is caught too.
        assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    }
}

/// One script that calls each function as it is meant to: what the fuzzing starts from.
#[test]
fn a_script_that_calls_each_function() {
    let script = "local stool = ka.file('./stool.glb')
    local leg = ka.model({
        version = 1,
        settings = {
            ka.length('high', 0.4, { min = 0.1, max = 1, group = 'Size', note = 'From the floor' }),
            ka.angle('lean', 5, { min = 0, max = 20 }),
            ka.number('soft', 3, { min = 2, max = 8 }),
            ka.whole('sides', 6, { min = 3 }),
            ka.switch('foot', true),
            ka.choice('form', 'round', { 'round', 'square' }),
        },
        motions = { ka.motion('raise', 'high', 0.4, 1, { seconds = 2 }) },
        make = function(s)
            local wood = ka.material('wood', { tint = '#8a5a3c', roughness = 0.5, metallic = 0, pattern = 0.2 })
            local things = {
                ka.turned({ { 0.02, 0 }, { 0.02, s.high, 0.005 }, { 0, s.high } }, { sides = s.sides }):paint(wood),
                ka.box(0.1, 0.02, 0.1, { round = 0.004 }):sign('./mark.png', { 0, 0.01, 0 }, { 0, 1, 0 }, 0.04):divided(0.05):lay({ at = { 0.05, 0.01, 0.05 }, turn = 90 }):cut({ 0.02, 0, 0 }, { 1, 0, 0.2 }, { inside = wood }):turn('x', s.lean):move(ka.random(1, 'seat', 0, 0.01), s.high, 0),
                ka.swept({ { 0, 0, 0 }, { 0, 0.1, 0, 0.02 }, { 0.1, 0.1, 0 } },
                    { side = { 0, 0, 1 }, width = { 0.01, 0.02, 0.01 }, height = 0.01, round = 0.002, ends = 0.002 }),
                ka.extruded({ { 0, 0, 0 }, { 0, 0, 0.1 }, { 0.1, 0, 0.1 }, { 0.1, 0, 0 } }, 0.01, { round = 0.002 }),
                ka.skin({ ka.ring(0.1, 0.1, 0, { soft = s.soft }), ka.ring(0.05, 0.1, 0.1, { taper = 0.1 }) }, { open = 'end', flip = false })
                    :warp(function(x, y, z) return x, y + x * x, z end):mirror('x'),
            }
            if s.foot then table.insert(things, ka.point('foot'):anchors()) end
            table.insert(things, ka.volume('reach', 0.3, s.high, 0.3):move(0, s.high / 2, 0))
            table.insert(things, ka.part('cord', { ka.rope({ { 0, s.high, 0 }, { 0.1, s.high, 0 } }, { width = 0.005, length = 0.12 }) }))
            local iron = ka.matter('iron', { pieces = 0.2, inside = ka.material('raw'), seed = 3 })
            return ka.part(s.form, things, { matter = iron })
        end,
    })
    return ka.model({
        version = 1,
        make = function(s)
            local one = leg:make({ high = 0.5, detail = 'light' })
            return ka.part('table', {
                one, one:mirror('z'):named('other'), one:turn('y', 90):move(1, 0, 0), stool:make():named('stool'),
                one:onto('foot', ka.point('there'):move(one:point('foot'):xyz()[1] + 2, 0, 0), { facing = true }):named('third'),
                one:point('foot'):named('bolt'):holds('other', 'third'),
            })
        end,
    })";
    for function in FUNCTIONS {
        let before = if function.on == On::Ka { "ka." } else { ":" };
        let called = format!("{before}{}(", function.name);
        assert!(script.contains(&called), "{called}");
    }
    let project = Project::new(&[("main.kasset", script)]);
    project.write(
        "stool.glb",
        include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb"),
    );
    project.write("mark.png", &common::png(8, 4));
    let model = project.model("main.kasset");
    let model = model
        .unwrap_or_else(|error| panic!("{error}"))
        .reading
        .model;
    // Each leg holds its foot, its reach and its cord, a bolt is beside them, and the stool has a seat and four legs.
    assert_eq!(model.parts.len(), 18 + 6);
}

#[test]
fn a_label_that_is_not_one_line_to_read_is_refused() {
    let long = "\"label\" of :named is one line of 300 letters at most";
    for (label, why) in [
        ("''", "\"label\" of :named is \"\": it is empty"),
        ("'  '", "\"label\" of :named is \"  \": it is empty"),
        ("'a\\nb'", long),
        ("'a\\0'", long),
        ("'\\27[31m'", long),
        ("string.rep('é', 301)", long),
        ("string.rep('a', 1e7)", "too long"),
        ("'\\xff'", "not UTF-8"),
        ("1", "\"label\" of :named is a number: a text is asked for"),
    ] {
        let make = format!("return ka.point('a'):named('b', {{ label = {label} }})");
        failed(made(&make), 2, why);
    }
    // What a name may not have is right there.
    for label in ["string.rep('é', 300)", "'Lampe n° 2 / entrée #~'"] {
        let make = format!("return ka.point('a'):named('b', {{ label = {label} }})");
        let made = made(&make);
        assert!(made.is_ok(), "{label}: {:?}", made.err());
    }
}

/// A thousand names take 1 MB, and the labels of 900 bytes beside them as much again.
#[test]
fn the_labels_count_in_the_memory_of_a_run() {
    let run = |options: &str| {
        let script = format!(
            "return ka.model({{ version = 1, make = function()
                local a = ka.point('a')
                for _ = 1, 1000 do a:named('b', {options}) end
                return a
            end }})"
        );
        let mut project = Project::new(&[("main.kasset", &script)]);
        project.limits.shapes = Budget {
            bytes: 1_500_000,
            ..Budget::default()
        };
        project.model("main.kasset")
    };
    assert!(run("nil").is_ok());
    let label = "{ label = string.rep('灯', 300) }";
    over(run(label), "more memory than allowed");
}

#[test]
fn what_is_made_past_the_limit_is_said_to_be_made() {
    let script = "return ka.model({ version = 1, make = function()
        for _ = 1, 100 do ka.box(1, 1, 1) end
        return ka.point('a')
    end })";
    let mut project = Project::new(&[("main.kasset", script)]);
    project.limits.shapes.triangles = 100;
    over(project.model("main.kasset"), "it would make");
}

/// A shape that is put in another part is written again there: that is no mesh shown twice.
#[test]
fn a_shape_in_many_parts_is_made_for_each_of_them() {
    let script = "return ka.model({ version = 1, make = function()
        local box, lamps = ka.box(1, 1, 1), {}
        for at = 1, 100 do lamps[at] = ka.part('lamp', { box:move(at, 0, 0) }) end
        return ka.part('lamps', lamps)
    end })";
    let mut project = Project::new(&[("main.kasset", script)]);
    project.limits.shapes.triangles = 600;
    over(
        project.model("main.kasset"),
        "the mesh of the part \"lamp\": it would make 12 triangles",
    );
}
