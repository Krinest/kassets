//! Where the islands of a script lie in its one picture: see docs/one-picture.md.

use kassets_core::glam::{DVec2, Vec2};
use kassets_core::layout::{BLOCK, Island, Layout, MARGIN, Place, Texels, lay};

/// An island of one triangle that covers its rectangle in metres, from `low` to `high`.
fn island(material: &str, low: [f32; 2], high: [f32; 2], texels: Texels) -> Island {
    Island {
        mesh: 0,
        surface: 0,
        triangles: vec![0],
        material: material.to_owned(),
        painted: 0,
        low: Vec2::from(low),
        high: Vec2::from(high),
        texels,
        same: 0,
    }
}

const AT_512: Texels = Texels::ByMetre(512.0);

/// Boards and bars of oak and of steel, some far from the origin, some of a few millimetres.
fn islands() -> Vec<Island> {
    vec![
        island("oak", [0.0, 0.0], [0.5, 0.3], AT_512),
        island("oak", [0.31, -1.2], [0.32, 0.8], AT_512),
        island("oak", [12.37, 4.01], [12.9, 4.02], AT_512),
        island("steel", [-0.033, 0.1], [0.0, 0.17], AT_512),
        island("steel", [0.0, 0.0], [0.004, 0.003], AT_512),
        island("oak", [1.0, 1.0], [1.25, 1.75], AT_512),
        island("steel", [2.0, 0.0], [2.6, 0.05], AT_512),
    ]
}

fn laid(islands: &[Island]) -> Layout {
    lay(islands).unwrap_or_else(|why| panic!("{why}"))
}

/// Where the corners of an island are in the picture, in texels.
fn corners(island: &Island, place: &Place) -> [DVec2; 2] {
    [place.of(island.low), place.of(island.high)]
}

#[test]
fn an_island_lies_on_whole_texels() {
    let islands = islands();
    let layout = laid(&islands);
    for (island, place) in islands.iter().zip(&layout.places) {
        // Its texels are those of its metres, moved by a whole number of them: nothing is between two.
        let moved = DVec2::new(place.moved[0] as f64, place.moved[1] as f64);
        for metres in [island.low, island.high] {
            let texels = metres.as_dvec2() * place.by_metre;
            let error = (place.of(metres) - texels - moved).abs().max_element();
            assert!(error < 1e-9, "{island:?} {place:?}");
        }
        // The texel that holds its first corner starts its rectangle, after its margin.
        for axis in 0..2 {
            let first = (f64::from(island.low[axis]) * place.by_metre).floor() as i64;
            let starts = i64::from(place.at[axis]) + MARGIN;
            assert_eq!(first + place.moved[axis], starts, "{island:?} {place:?}");
        }
        // With its margin, inside its rectangle.
        let [low, high] = corners(island, place);
        let at = DVec2::new(place.at[0].into(), place.at[1].into());
        let size = DVec2::new(place.size[0].into(), place.size[1].into());
        assert!(low.cmpge(at + MARGIN as f64).all(), "{island:?} {place:?}");
        assert!(
            high.cmple(at + size - MARGIN as f64).all(),
            "{island:?} {place:?}"
        );
    }
}

#[test]
fn an_island_is_never_turned() {
    // Long and narrow, then wide and low: a layout that turned islands would lie them down.
    let islands = vec![
        island("oak", [0.0, 0.0], [0.05, 1.5], AT_512),
        island("oak", [0.0, 0.0], [1.5, 0.05], AT_512),
        island("oak", [0.0, 0.0], [0.05, 1.2], AT_512),
    ];
    let layout = laid(&islands);
    for (island, place) in islands.iter().zip(&layout.places) {
        let [low, high] = corners(island, place);
        let along = (island.high - island.low).as_dvec2() * 512.0;
        // The right of its metres is the right of the picture, and their down its down.
        assert!(
            ((high - low) - along).abs().max_element() < 1e-6,
            "{island:?}"
        );
        let tall = island.high.y - island.low.y > island.high.x - island.low.x;
        assert_eq!(tall, place.size[1] > place.size[0], "{island:?}");
    }
}

#[test]
fn islands_start_and_end_on_blocks_of_four() {
    let islands = islands();
    let layout = laid(&islands);
    assert!(layout.width.is_power_of_two() && layout.height.is_power_of_two());
    let block = BLOCK as u32;
    let mut rectangles: Vec<([u32; 2], [u32; 2])> = Vec::new();
    for place in &layout.places {
        for axis in 0..2 {
            assert_eq!(place.at[axis] % block, 0, "{place:?}");
            assert_eq!(place.size[axis] % block, 0, "{place:?}");
        }
        assert!(place.at[0] + place.size[0] <= layout.width, "{place:?}");
        assert!(place.at[1] + place.size[1] <= layout.height, "{place:?}");
        if !rectangles.contains(&(place.at, place.size)) {
            rectangles.push((place.at, place.size));
        }
    }
    // No two share a texel.
    for (one, (at, size)) in rectangles.iter().enumerate() {
        for (other_at, other_size) in &rectangles[one + 1..] {
            let apart = (0..2).any(|axis| {
                at[axis] + size[axis] <= other_at[axis]
                    || other_at[axis] + other_size[axis] <= at[axis]
            });
            assert!(apart, "{at:?} {size:?} and {other_at:?} {other_size:?}");
        }
    }
}

#[test]
fn the_same_islands_in_another_order_give_the_same_layout() {
    let islands = islands();
    let layout = laid(&islands);
    let mut reversed = islands.clone();
    reversed.reverse();
    let mut again = laid(&reversed);
    again.places.reverse();
    assert_eq!(layout, again);
    // Turned round by three.
    let turned: Vec<Island> = islands
        .iter()
        .cycle()
        .skip(3)
        .take(islands.len())
        .cloned()
        .collect();
    let again = laid(&turned);
    for (at, island) in islands.iter().enumerate() {
        let there = turned.iter().position(|it| it == island).unwrap();
        assert_eq!(layout.places[at], again.places[there], "{island:?}");
    }
}

#[test]
fn an_island_has_its_own_texels_by_metre() {
    let islands = vec![
        island("oak", [0.0, 0.0], [0.5, 0.5], AT_512),
        island("label", [0.0, 0.0], [0.5, 0.5], Texels::ByMetre(100.0)),
        island("label", [0.0, 0.0], [0.5, 0.5], Texels::ByMetre(1000.0)),
    ];
    let layout = laid(&islands);
    let margins = 2 * MARGIN as u32;
    for (island, place, texels) in [(0, 512.0, 256), (1, 100.0, 50), (2, 1000.0, 500)]
        .map(|(at, by_metre, across)| (&islands[at], &layout.places[at], (by_metre, across)))
    {
        let (by_metre, across) = texels;
        assert_eq!(place.by_metre, by_metre, "{island:?}");
        let [low, high] = corners(island, place);
        assert!(
            ((high - low) - DVec2::splat(0.5 * by_metre))
                .abs()
                .max_element()
                < 1e-6
        );
        // Its texels, with its margin, up to blocks of 4.
        let size = (across + margins).div_ceil(4) * 4;
        assert_eq!(place.size, [size; 2], "{island:?}");
    }
}

#[test]
fn a_plain_material_takes_one_block() {
    // From a bolt to a floor of two metres: one colour each.
    let islands = vec![
        island("oak", [0.0, 0.0], [0.5, 0.3], AT_512),
        island("rubber", [0.0, 0.0], [2.0, 1.0], Texels::Plain),
        island("rubber", [5.0, -3.0], [5.003, -2.99], Texels::Plain),
        island("rubber", [0.2, 0.2], [0.2, 0.2], Texels::Plain),
        island("paint", [0.0, 0.0], [0.7, 0.7], Texels::Plain),
    ];
    let layout = laid(&islands);
    let block = |at: usize| (layout.places[at].at, layout.places[at].size);
    let side = (2 * MARGIN + BLOCK) as u32;
    assert_eq!(block(1), block(2));
    assert_eq!(block(1), block(3));
    assert_ne!(block(1), block(4));
    for (at, island) in islands.iter().enumerate().skip(1) {
        let (_, size) = block(at);
        assert_eq!(size, [side; 2], "{island:?}");
    }
    // The two blocks lie beside the oak, in the picture it has alone.
    let oak = laid(&islands[..1]);
    assert_eq!([layout.width, layout.height], [oak.width, oak.height]);
}

#[test]
fn a_plain_material_has_its_margin() {
    let islands = vec![
        island("rubber", [0.0, 0.0], [2.0, 1.0], Texels::Plain),
        island("rubber", [0.37, 0.11], [0.375, 0.12], Texels::Plain),
        island("rubber", [3.0, 3.0], [3.0, 3.0], Texels::Plain),
        island("paint", [0.0, 0.0], [0.7, 0.7], Texels::Plain),
    ];
    let layout = laid(&islands);
    for (island, place) in islands.iter().zip(&layout.places) {
        // Its islands are in the block of 4 x 4 texels, and 4 texels of its colour are all around it.
        let block = DVec2::new(place.at[0].into(), place.at[1].into()) + MARGIN as f64;
        let [low, high] = corners(island, place);
        assert!(low.cmpge(block).all(), "{island:?} {place:?}");
        assert!(
            high.cmple(block + BLOCK as f64).all(),
            "{island:?} {place:?}"
        );
        // And on a surface: it is never one point, as long as it has one.
        let size = island.high - island.low;
        if size.max_element() > 0.0 {
            assert!((high - low).max_element() > 0.25, "{island:?} {place:?}");
        }
    }
}

#[test]
fn an_island_inside_another_of_its_material_lies_there() {
    let islands = vec![
        island("oak", [0.0, 0.0], [1.0, 0.5], AT_512),
        // Inside, and inside that one.
        island("oak", [0.2, 0.1], [0.6, 0.3], AT_512),
        island("oak", [0.3, 0.15], [0.4, 0.2], AT_512),
        // Its edge is that of the first.
        island("oak", [0.9, 0.4], [1.0, 0.5], AT_512),
        // Of another material, at other texels by metre, or out by one texel.
        island("steel", [0.2, 0.1], [0.6, 0.3], AT_512),
        island("oak", [0.2, 0.1], [0.6, 0.3], Texels::ByMetre(256.0)),
        island("oak", [0.5, 0.2], [1.002, 0.3], AT_512),
    ];
    let layout = laid(&islands);
    let place = |at: usize| &layout.places[at];
    for inside in [1, 2, 3] {
        assert_eq!(place(inside).at, place(0).at, "{:?}", islands[inside]);
        assert_eq!(place(inside).size, place(0).size, "{:?}", islands[inside]);
        // The same metres are the same texels.
        assert_eq!(place(inside).moved, place(0).moved, "{:?}", islands[inside]);
    }
    for apart in [4, 5, 6] {
        assert_ne!(place(apart).at, place(0).at, "{:?}", islands[apart]);
    }
    // Whatever the order they come in.
    let mut reversed = islands.clone();
    reversed.reverse();
    let mut again = laid(&reversed);
    again.places.reverse();
    assert_eq!(layout, again);
    // Inside in floats, not in texels: 0.5005 m is in the texel after the last of the first.
    let out = island("oak", [0.1, 0.1], [0.2, 0.5005], AT_512);
    let layout = laid(&[islands[0].clone(), out]);
    assert_ne!(layout.places[1].at, layout.places[0].at);
}

#[test]
fn many_islands_are_laid_without_looking_at_each_pair() {
    // 40,000 boards of oak in a floor, each inside it, and 2,000 of steel side by side, each its own.
    let mut islands = vec![island("oak", [0.0, 0.0], [8.0, 8.0], Texels::ByMetre(64.0))];
    for at in 0..40_000 {
        let [x, y] = [(at % 200) as f32 * 0.04, (at / 200) as f32 * 0.04];
        let low = [x, y];
        islands.push(island(
            "oak",
            low,
            [x + 0.03, y + 0.03],
            Texels::ByMetre(64.0),
        ));
    }
    for at in 0..2_000 {
        let x = at as f32 * 0.5;
        islands.push(island(
            "steel",
            [x, 0.0],
            [x + 0.2, 0.2],
            Texels::ByMetre(64.0),
        ));
    }
    let layout = laid(&islands);
    let floor = layout.places[0].at;
    assert!(layout.places[1..40_001].iter().all(|it| it.at == floor));
    let mut own: Vec<_> = layout.places[40_001..].iter().map(|it| it.at).collect();
    own.sort_unstable();
    own.dedup();
    assert_eq!(own.len(), 2_000);
    let mut reversed = islands.clone();
    reversed.reverse();
    let mut again = laid(&reversed);
    again.places.reverse();
    assert_eq!(layout, again);
}
