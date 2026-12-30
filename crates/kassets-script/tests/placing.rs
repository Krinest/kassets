//! What a model places itself, as the list of the window says it.

mod common;

use std::path::PathBuf;

use kassets_core::made_of::Placed;
use kassets_script::{Asked, Given};

use common::Project;

/// A wheel, which has a hub of its own script.
const WHEEL: &str = "\
local hub = require('./hub.kasset')
return ka.model({
	version = 1,
	settings = { ka.switch('wide', false) },
	make = function(s)
		local tyre = ka.part('tyre', { ka.box(s.wide and 0.2 or 0.1, 0.3, 0.3) })
		return ka.part('wheel', { tyre, hub:make():named('hub') })
	end,
})
";

const HUB: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('hub', { ka.box(0.05, 0.1, 0.1) })
end })
";

const PALLET: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('pallet', { ka.box(1.2, 0.15, 0.8) })
end })
";

/// Four wheels, one of them wide, a handle that stays in its script, and a pallet when it is asked for.
const TROLLEY: &str = "\
local wheel = require('./parts/wheel.kasset')
local pallet = require('./pallet.kasset')
local handle = ka.model({ version = 1, make = function()
	return ka.part('handle', { ka.box(0.5, 0.05, 0.05) })
end })
return ka.model({
	version = 1,
	settings = { ka.switch('pallet', false) },
	make = function(s)
		local one = wheel:make()
		local parts = {
			ka.part('deck', { ka.box(1, 0.05, 0.6):move(0, 0.2, 0) }),
			one:move(-0.4, 0, -0.25):named('wheel_1'),
			one:move(0.4, 0, -0.25):named('wheel_2'),
			one:move(-0.4, 0, 0.25):named('wheel_3'),
			wheel:make({ wide = true }):move(0.4, 0, 0.25):named('wheel_4'),
			handle:make():move(0, 0.8, 0.3),
		}
		if s.pallet then
			table.insert(parts, pallet:make():move(0, 0.25, 0))
		end
		return ka.part('trolley', parts)
	end,
})
";

fn yard() -> Project {
    Project::new(&[
        ("trolley.kasset", TROLLEY),
        ("parts/wheel.kasset", WHEEL),
        ("parts/hub.kasset", HUB),
        ("pallet.kasset", PALLET),
    ])
}

/// What the trolley places, with these settings.
fn placed(project: &Project, asked: &Asked) -> Vec<Placed> {
    let (made, _) = project.model_with("trolley.kasset", asked);
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let root = project.folder().root().to_owned();
    made.made_of.placed(&made.reading.model, &root)
}

#[test]
fn a_model_says_what_it_places_itself() {
    let project = yard();
    let placed = placed(&project, &Asked::default());
    assert_eq!(placed.len(), 2, "{placed:?}");
    // Whatever their settings, the wheels are one model, and the hubs they hold are theirs.
    assert_eq!(
        placed[0],
        Placed {
            path: Some(PathBuf::from("parts/wheel.kasset")),
            name: "wheel".to_owned(),
            times: 4,
        }
    );
    // A model that stays in its script is said by its line, and leads to no file.
    assert_eq!((placed[1].path.as_ref(), placed[1].times), (None, 1));
    assert!(placed[1].name.starts_with("trolley:"), "{}", placed[1].name);
    let wheel = self::placed_by(&project, "parts/wheel.kasset");
    assert_eq!(wheel.len(), 1, "{wheel:?}");
    assert_eq!(wheel[0].name, "hub");
    assert!(self::placed_by(&project, "parts/hub.kasset").is_empty());
}

#[test]
fn a_source_that_is_off_is_not_said() {
    let project = yard();
    let off = placed(&project, &Asked::default());
    assert!(off.iter().all(|it| it.name != "pallet"), "{off:?}");

    let asked = Asked {
        settings: [("pallet".to_owned(), Given::Switch(true))].into(),
        ..Asked::default()
    };
    let on = placed(&project, &asked);
    let pallet = on.iter().find(|it| it.name == "pallet");
    let pallet = pallet.unwrap_or_else(|| panic!("{on:?}"));
    assert_eq!(pallet.path, Some(PathBuf::from("pallet.kasset")));
}

fn placed_by(project: &Project, name: &str) -> Vec<Placed> {
    let made = project
        .model(name)
        .unwrap_or_else(|error| panic!("{error}"));
    let root = project.folder().root().to_owned();
    made.made_of.placed(&made.reading.model, &root)
}
