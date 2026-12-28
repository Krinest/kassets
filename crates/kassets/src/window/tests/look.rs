//! The look of what is chosen: what it changes is said before anything is changed, and it can be
//! narrowed to one of its materials without choosing anything else.

use gpui_kit::Modifiers;
use kassets_core::changes::{Changes, Said, Settings, Share, Target};

use super::changes::{changes, click_row};
use super::parts::*;
use super::textures::label;
use super::*;

/// The boxes in a window high enough for the look of a part to be whole under the list, with the
/// panel there.
fn open_high(cx: &mut TestAppContext) -> (Entity<ModelView>, VisualTestContext) {
    let (_, view, mut cx) = open_boxes(cx);
    cx.simulate_resize(around(1500.0, 800.0));
    settle(&mut cx);
    let is_there = cx.update(|window, _| window.try_find(("part", 0_usize)).is_some());
    if !is_there {
        cx.simulate_keystrokes("p");
        settle(&mut cx);
    }
    (view, cx)
}

/// What a control says of its value.
fn value(id: &'static str, cx: &mut VisualTestContext) -> String {
    let value = |window: &mut Window| window.find(id).value().map(str::to_owned);
    cx.update(|window, _| value(window)).unwrap_or_default()
}

fn wood_of(object: &str) -> Target {
    Target::MaterialOf {
        object: object.into(),
        material: "Wood".into(),
    }
}

fn half_metal() -> Settings {
    Settings {
        metallic: Some(Said::To(Share::new(0.5).unwrap())),
        ..Settings::default()
    }
}

#[gpui_kit::test]
fn the_look_says_how_many_materials_it_changes(cx: &mut TestAppContext) {
    let (_, mut cx) = open_high(cx);
    // The left box holds the core: two materials, on two parts.
    click_row(LEFT, &mut cx);
    assert_eq!(label("look-reach", &mut cx), "All 2 materials");
    assert_eq!(
        label("look-reach-said", &mut cx),
        "What is changed here goes to all 2 materials, on 2 parts."
    );
    // A part of one material says it by the row of its stack, and no more.
    click_row(RIGHT, &mut cx);
    assert!(!has("look-reach", &mut cx));
    assert!(!has("look-reach-said", &mut cx));
    assert_eq!(label("layer-material", &mut cx), "Wood");
}

#[gpui_kit::test]
fn one_material_is_chosen_from_the_look_of_an_object(cx: &mut TestAppContext) {
    let (view, mut cx) = open_high(cx);
    click_row(LEFT, &mut cx);
    let before = chosen(&view, &cx);
    click("look-reach", &mut cx);
    click("look-reach-Wood", &mut cx);
    // What is chosen stays, in the list and in the picture: only the look is narrowed.
    assert_eq!(chosen(&view, &cx), before);
    assert_eq!(label("look-reach", &mut cx), "Wood");
    assert_eq!(
        label("look-reach-said", &mut cx),
        "Only Wood is changed, on 1 part."
    );
    click("part-metal-track", &mut cx);
    let mut expected = Changes::default();
    expected.put(wood_of("frame/left"), half_metal());
    assert_eq!(changes(&view, &cx), expected);

    // And back as easily.
    click("look-reach", &mut cx);
    click("look-reach-all-materials", &mut cx);
    assert_eq!(label("look-reach", &mut cx), "All 2 materials");
    assert_eq!(chosen(&view, &cx), before);
}

#[gpui_kit::test]
fn mixed_says_the_values_it_stands_for(cx: &mut TestAppContext) {
    let (_, mut cx) = open_high(cx);
    click_row(RIGHT, &mut cx);
    click("part-metal-track", &mut cx);
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::none()
    };
    cx.update(|window, cx| window.click_with_modifiers(("part", LEFT_WOOD), ctrl, cx));
    settle(&mut cx);
    // From which value to which, read before the hand is on it, and what a value given there does.
    assert_eq!(value("part-metal-track", &mut cx), "0–50 %");
    assert_eq!(
        label("look-mixed-said", &mut cx),
        "0–50 % says that they are not alike. A value given there goes to all 2."
    );
}
