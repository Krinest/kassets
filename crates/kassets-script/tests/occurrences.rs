//! What an occurrence was made with: every setting of its script, and where its value comes from.

mod common;

use kassets_core::changes::Given;
use kassets_core::made_of::{Source, ValueFrom};
use kassets_script::Made;

use common::Project;

/// A tray in two groups, whose lid is not read, and that holds a cup that stays in its script.
const TRAY: &str = "\
local cup = ka.model({ version = 1, settings = { ka.length('high', 0.1, { min = 0.05, max = 0.3 }) }, make = function(c)
	return ka.part('cup', { ka.box(0.1, c.high, 0.1) })
end })
return ka.model({
	version = 1,
	settings = {
		ka.length('width', 0.8, { min = 0.4, max = 2, group = 'Size' }),
		ka.length('length', 0.4, { min = 0.2, max = 1, group = 'Size' }),
		ka.choice('wood', 'oak', { 'oak', 'walnut' }, { colours = { oak = '#b98f5d' } }),
		ka.switch('lid', false),
	},
	make = function(s)
		local wood = s.wood
		return ka.part('tray', { ka.box(s.width, 0.02, s.length), cup:make():named('cup') })
	end,
})
";

/// Narrower and longer.
const NARROW: &str = "\
version = 1
name = \"Narrow\"
model = \"tray.kasset\"

[settings]
width = 0.5
length = 0.6
";

/// A tray placed twice, with other values, and a file.
const ROOM: &str = "\
local tray = require('./tray.kasset')
local stool = ka.file('./stool.glb')
return ka.model({ version = 1, make = function()
	return ka.part('room', {
		tray:make({ width = 1.2 }):named('wide'),
		tray:make({ width = 1.5 }):move(2, 0, 0):named('wider'),
		tray:make({ width = 1.2 }, { variant = 'narrow' }):move(4, 0, 0):named('narrow'),
		stool:make():move(6, 0, 0),
	})
end })
";

const STOOL: &[u8] =
    include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb");

fn made() -> Made {
    let project = Project::new(&[
        ("room.kasset", ROOM),
        ("tray.kasset", TRAY),
        ("kassets/variants/narrow.toml", NARROW),
    ]);
    project.write("stool.glb", STOOL);
    let made = project.model("room.kasset");
    made.unwrap_or_else(|error| panic!("{error}"))
}

/// The source of that script and line, given that variant and those settings.
#[track_caller]
fn source<'a>(
    made: &'a Made,
    script: &str,
    line: Option<u32>,
    variant: Option<&str>,
    given: &[(&str, Given)],
) -> &'a Source {
    let given: Vec<(String, Given)> = given
        .iter()
        .map(|(n, v)| (n.to_string(), v.clone()))
        .collect();
    let sources = made.made_of.sources.iter();
    let mut found = sources.filter(|it| {
        it.file.is_none()
            && it.script.ends_with(script)
            && it.line == line
            && it.variant.as_deref() == variant
            && it.settings == given
    });
    let one = found
        .next()
        .unwrap_or_else(|| panic!("{:#?}", made.made_of.sources));
    assert!(found.next().is_none(), "{script} twice");
    one
}

/// Each setting with its value, whether it was read and where the value comes from.
fn made_with(source: &Source) -> Vec<(&str, Given, bool, ValueFrom)> {
    let all = source
        .made_with
        .settings
        .iter()
        .zip(&source.made_with.values);
    let said =
        all.map(|(setting, it)| (setting.name.as_str(), it.value.clone(), it.is_read, it.from));
    said.collect()
}

#[test]
fn an_occurrence_says_the_settings_it_was_not_given() {
    let made = made();
    let width = |width: f64| [("width", Given::Number(width))];
    let wide = source(&made, "tray.kasset", None, None, &width(1.2));
    // In the order and the groups of its script, as its own tab says them.
    let settings = &wide.made_with.settings;
    let groups: Vec<_> = settings.iter().map(|it| it.group.as_deref()).collect();
    assert_eq!(groups, [Some("Size"), Some("Size"), None, None]);
    assert_eq!(settings[2].colours.len(), 1);
    let oak = Given::Word("oak".into());
    assert_eq!(
        made_with(wide),
        [
            ("width", Given::Number(1.2), true, ValueFrom::Given),
            ("length", Given::Number(0.4), true, ValueFrom::Script),
            ("wood", oak.clone(), true, ValueFrom::Script),
            ("lid", Given::Switch(false), false, ValueFrom::Script),
        ]
    );
    // Read again with other values, it says its own.
    let wider = source(&made, "tray.kasset", None, None, &width(1.5));
    assert_eq!(
        made_with(wider)[0],
        ("width", Given::Number(1.5), true, ValueFrom::Given)
    );
    // The settings of one script are held once.
    assert!(std::sync::Arc::ptr_eq(settings, &wider.made_with.settings));

    // The cup is in the tray, and stays in its script: it was given nothing.
    let cup = source(&made, "tray.kasset", Some(1), None, &[]);
    let high = ("high", Given::Number(0.1), true, ValueFrom::Script);
    assert_eq!(made_with(cup), [high]);

    // The room declares none, and a file has none.
    assert_eq!(made_with(source(&made, "room.kasset", None, None, &[])), []);
    let sources = made.made_of.sources.iter();
    let file = sources.filter(|it| it.file.is_some()).collect::<Vec<_>>();
    assert_eq!(file.len(), 1);
    assert_eq!(made_with(file[0]), []);
}

#[test]
fn a_value_says_where_it_comes_from() {
    let made = made();
    let given = [("width", Given::Number(1.2))];
    let narrow = source(&made, "tray.kasset", None, Some("narrow"), &given);
    // What is given beside the variant comes over it.
    assert_eq!(
        made_with(narrow),
        [
            ("width", Given::Number(1.2), true, ValueFrom::Given),
            ("length", Given::Number(0.6), true, ValueFrom::Variant),
            ("wood", Given::Word("oak".into()), true, ValueFrom::Script),
            ("lid", Given::Switch(false), false, ValueFrom::Script),
        ]
    );
}
