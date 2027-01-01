//! A piece that is sunk in something, and that a hand drags.

use super::more::*;
use super::*;

/// The second crate, 30 cm deep in a slab of 10.
const SUNK: &str = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [-1, -0.3, 1]\n";

/// A plant in its pot, 5 cm deep.
const POT: &str = "\
local pot = require('./yard_crate.kasset')
local plant = require('./yard_plant.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 8):move(0, -0.05, 0) }),
pot:make():named('pot'),
plant:make():move(0, 0.75, 0):named('plant'),
})
end })
";

const PLANT: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('plant', { ka.box(0.1, 0.6, 0.1):move(0, 0.3, 0) })
end })
";

#[gpui_kit::test]
fn a_piece_that_is_sunk_stays_as_deep_while_it_is_dragged(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(SUNK), cx);
    enters(&mut bench);
    let mut was = Vec3::new(-1.0, -0.3, 1.0);
    // In the slab, then in the lid of the next one.
    for there in [Vec3::new(-1.0, -0.3, 2.2), Vec3::new(0.5, 0.5, 1.0)] {
        let ends = [was, there].map(|place| in_window(&bench, place + Vec3::Y * 0.8));
        drags(&mut bench, ends[0], ends[1]);
        let text = unsaved(&bench, &folder).expect("it moved");
        let (at, _) = only_place(&text);
        assert_near(at, there);
        assert_eq!(at[1], f64::from((there.y * 10.0).round()) / 10.0);
        was = there;
    }
    // A key takes it out as before, by as much as it says.
    bench.press("pageup");
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_eq!(only_place(&text).0[1], 0.6);
}

#[gpui_kit::test]
fn a_plant_keeps_its_depth_with_its_pot_and_out_of_it(cx: &mut TestAppContext) {
    let files = [
        ("yard.kasset", POT),
        ("yard_crate.kasset", CRATE),
        ("yard_plant.kasset", PLANT),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    let by = Vec3::new(0.0, 0.0, 1.7);
    drags_low(&mut bench, by, Modifiers::none());
    assert_there(&bench, "pot", by);
    assert_there(&bench, "plant", by.with_y(0.75));
    // By its top, from the pot to the slab.
    let top = Vec3::new(0.0, 1.35, 1.7);
    let ends = [top, top + Vec3::new(0.0, -0.8, 1.4)].map(|place| in_window(&bench, place));
    drags(&mut bench, ends[0], ends[1]);
    assert_there(&bench, "plant", Vec3::new(0.0, -0.05, 3.1));
    assert_there(&bench, "pot", by);
}
