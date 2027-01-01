//! The bar under the picture, and the menu at its end for what it has no room for.

use super::breaking::{ON, yard};
use super::by_hand::tabs_to;
use super::openers::has_keys;
use super::*;

/// What the bar offers and may have no room for, by the ids of their buttons, in its order.
const OFFERED: [&str; 7] = [
    "place-mode",
    "see-pieces",
    "points",
    "sizes",
    "inside",
    "turn-light",
    "centre",
];

impl Bench {
    /// How many of these there are in the window.
    fn how_many(&mut self, id: &str) -> usize {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find_all(id).len())
    }

    /// What its menu has, by the ids of the buttons they stand for. Nothing when it is not there.
    fn in_menu(&mut self) -> Vec<&'static str> {
        if !self.sees("bar-more") {
            return Vec::new();
        }
        self.click("bar-more");
        let mut lines = Vec::new();
        for id in OFFERED {
            for _ in 0..self.how_many(&format!("bar-more-{id}")) {
                lines.push(id);
            }
        }
        self.press("escape");
        lines
    }

    fn is_checked(&mut self, id: &str) -> Option<bool> {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).checked())
    }
}

#[gpui_kit::test]
fn what_the_bar_has_no_room_for_is_in_its_menu(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    // In its tab, the picture is as wide as the window.
    for width in (330..=1300).step_by(20) {
        bench.resize(width as f32, 900.0);
        let in_menu = bench.in_menu();
        for id in OFFERED {
            let times = bench.how_many(id) + in_menu.iter().filter(|it| **it == id).count();
            assert_eq!(times, 1, "{width}: {id}, {in_menu:?}");
        }
    }
}

#[gpui_kit::test]
fn the_menu_of_the_bar_has_only_the_command_when_all_fits(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    for id in OFFERED {
        assert!(bench.sees(id), "{id}");
    }
    assert!(bench.in_menu().is_empty());
    bench.click("bar-more");
    assert!(bench.sees("bar-more-copy-command"));
    bench.press("escape");
    // What has no room comes into it, and goes with the room.
    bench.resize(540.0, 900.0);
    assert!(bench.sees("bar-more") && !bench.sees("points"));
    bench.resize(1500.0, 900.0);
    assert!(bench.in_menu().is_empty() && bench.sees("points"));
}

#[gpui_kit::test]
fn the_menu_of_the_bar_is_used_by_the_keyboard(cx: &mut TestAppContext) {
    let (mut bench, _) = yard(ON, cx);
    bench.resize(400.0, 900.0);
    tabs_to(&mut bench, "bar-more");
    bench.press("enter");
    assert_eq!(bench.expanded("bar-more"), Some(true));
    // In the order of the bar: `Place`, the pieces, then the points.
    bench.press("down");
    bench.press("down");
    bench.press("enter");
    assert_ne!(bench.expanded("bar-more"), Some(true));
    assert!(has_keys(&mut bench, "bar-more"));
    // They are on, and the menu says so.
    bench.press("space");
    assert_eq!(bench.expanded("bar-more"), Some(true));
    assert_eq!(bench.is_checked("bar-more-points"), Some(true));
    assert_eq!(bench.is_checked("bar-more-see-pieces"), Some(false));
    bench.press("escape");
    assert_ne!(bench.expanded("bar-more"), Some(true));
    assert!(has_keys(&mut bench, "bar-more"));
}
