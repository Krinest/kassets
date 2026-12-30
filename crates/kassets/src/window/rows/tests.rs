use kassets_core::made_of::Placed;

use super::*;

const ROOT: &str = "/workshop";

/// What each script places, as its thumbnail says it.
type Places<'a> = &'a [(&'a str, &'a [(&'a str, u32)])];

fn path(file: &str) -> PathBuf {
    Path::new(ROOT).join(file)
}

/// What is known of these scripts: none of them is one that is not read yet.
fn placing(places: Places) -> HashMap<PathBuf, Placing> {
    let each = places.iter().map(|(file, placed)| {
        let placed = placed.iter().map(|(piece, times)| Placed {
            path: Some(piece.into()),
            name: name_of(Path::new(piece)),
            times: *times,
        });
        let placing = Placing {
            placed: placed.collect(),
            ..Placing::nothing()
        };
        (path(file), placing)
    });
    each.collect()
}

/// A folder of these scripts, whose list is about its objects.
fn objects(places: Places) -> Rows {
    let mut rows = Rows::default();
    let files = places.iter().map(|(file, _)| path(file));
    rows.add(files.map(|file| Row::of(Path::new(ROOT), file)).collect());
    rows.end();
    rows.set_placed(Path::new(ROOT), placing(places));
    rows.look_at(Part::Objects);
    rows
}

/// The rows of the list: `> stool` for an object that is folded, `v stool` for one that is not, then
/// `- leg` for each of its pieces, and the name alone for a model that holds nothing.
fn listed(rows: &Rows) -> Vec<String> {
    let lines = rows.lines();
    let said = lines.iter().map(|line| {
        let name = &rows.of_number(line.at.number).unwrap().name;
        match (line.at.under, line.unfolded) {
            (Some(_), _) => format!("- {name}"),
            (None, Some(true)) => format!("v {name}"),
            (None, Some(false)) => format!("> {name}"),
            (None, None) => name.to_string(),
        }
    });
    said.collect()
}

fn number(rows: &Rows, file: &str) -> usize {
    rows.find(&path(file)).unwrap().number
}

/// The rows that are drawn chosen, by their places, and the one of the keys.
fn chosen(rows: &Rows) -> (Vec<usize>, Option<usize>) {
    let is_chosen = |index: &usize| rows.is_chosen(rows.get(*index).unwrap());
    let all = (0..rows.len()).filter(is_chosen).collect();
    (all, rows.chosen_index())
}

/// A stool and a table that have the same leg, and a bench.
const FURNITURE: Places = &[
    ("bench.kasset", &[]),
    ("leg.kasset", &[]),
    ("seat.kasset", &[]),
    ("stool.kasset", &[("seat.kasset", 1), ("leg.kasset", 3)]),
    ("table.kasset", &[("leg.kasset", 4), ("top.kasset", 1)]),
    ("top.kasset", &[]),
];

#[test]
fn a_piece_is_folded_under_the_object_that_places_it() {
    let mut rows = objects(FURNITURE);
    assert_eq!(listed(&rows), ["bench", "> stool", "> table"]);
    assert_eq!(rows.counts().objects, 3);
    // Every model is still in the other list.
    assert_eq!(rows.counts().models, 6);

    let stool = number(&rows, "stool.kasset");
    rows.fold(stool, true);
    // In the order of its parts, and not by name.
    let unfolded = ["bench", "v stool", "- seat", "- leg", "> table"];
    assert_eq!(listed(&rows), unfolded);
    let lines = rows.lines();
    assert_eq!((lines[2].times, lines[3].times), (1, 3));
    assert_eq!((lines[2].is_last, lines[3].is_last), (false, true));
    // What is unfolded is not one more object.
    assert_eq!(rows.tops().len(), 3);

    rows.look_at(Part::Models);
    let all = ["bench", "leg", "seat", "stool", "table", "top"];
    assert_eq!(listed(&rows), all);
    rows.look_at(Part::Objects);
    assert_eq!(listed(&rows), unfolded);
    rows.fold(stool, false);
    assert_eq!(listed(&rows), ["bench", "> stool", "> table"]);
}

#[test]
fn an_object_shows_one_level() {
    let mut rows = objects(&[
        ("hub.kasset", &[]),
        ("trolley.kasset", &[("wheel.kasset", 4)]),
        ("wheel.kasset", &[("hub.kasset", 1)]),
    ]);
    let trolley = number(&rows, "trolley.kasset");
    rows.fold(trolley, true);
    assert_eq!(listed(&rows), ["v trolley", "- wheel"]);
}

#[test]
fn a_model_of_two_objects_is_chosen_in_all_its_rows() {
    let mut rows = objects(FURNITURE);
    for file in ["stool.kasset", "table.kasset"] {
        let object = number(&rows, file);
        rows.fold(object, true);
    }
    let all = [
        "bench", "v stool", "- seat", "- leg", "v table", "- leg", "- top",
    ];
    assert_eq!(listed(&rows), all);
    assert!(rows.choose(3, How::Alone));
    assert_eq!(chosen(&rows), (vec![3, 5], Some(3)));
    assert_eq!(rows.count_chosen(), 1);
    // The keys go to its other row: it is the same model, whose picture is there.
    assert!(!rows.choose(5, How::Alone));
    assert_eq!(chosen(&rows), (vec![3, 5], Some(5)));
    // Every row has its own key, and keeps it.
    let keys = |rows: &Rows| -> Vec<usize> { rows.lines().iter().map(|line| line.key).collect() };
    let before = keys(&rows);
    assert_eq!(before.iter().collect::<HashSet<_>>().len(), 7);
    rows.search("leg");
    rows.search("");
    assert_eq!(keys(&rows), before);
    assert_eq!(rows.chosen_index(), Some(5));

    // Up to it, from the row the choice started on.
    rows.choose(6, How::UpTo);
    assert_eq!(chosen(&rows), (vec![3, 5, 6], Some(6)));
    assert_eq!(rows.count_chosen(), 2);
    rows.choose_all();
    assert_eq!(rows.count_chosen(), 6);
}

#[test]
fn folding_an_object_chooses_it_when_its_piece_was_chosen() {
    let mut rows = objects(FURNITURE);
    let (stool, table) = (number(&rows, "stool.kasset"), number(&rows, "table.kasset"));
    rows.fold(stool, true);
    rows.fold(table, true);
    rows.choose(5, How::Alone);
    // The same model is under it too, but the keys are elsewhere.
    rows.fold(stool, false);
    assert_eq!(rows.chosen().unwrap().path, path("leg.kasset"));
    assert_eq!(
        listed(&rows),
        ["bench", "> stool", "v table", "- leg", "- top"]
    );
    assert_eq!(chosen(&rows), (vec![3], Some(3)));

    rows.fold(table, false);
    assert_eq!(rows.chosen().unwrap().path, path("table.kasset"));
    assert_eq!(listed(&rows), ["bench", "> stool", "> table"]);
    // Another one than its pieces stays chosen.
    rows.choose(0, How::Alone);
    rows.fold(table, true);
    rows.fold(table, false);
    assert_eq!(rows.chosen().unwrap().path, path("bench.kasset"));
}

#[test]
fn what_is_chosen_stays_in_view() {
    let mut rows = objects(FURNITURE);
    // From elsewhere than the list.
    assert!(rows.choose_path(&path("top.kasset")));
    let unfolded = ["bench", "> stool", "v table", "- leg", "- top"];
    assert_eq!(listed(&rows), unfolded);
    assert_eq!(rows.chosen_index(), Some(4));

    // Once the search is emptied.
    rows.search("seat");
    assert!(rows.choose_path(&path("seat.kasset")));
    rows.search("");
    let both = [
        "bench", "v stool", "- seat", "- leg", "v table", "- leg", "- top",
    ];
    assert_eq!(listed(&rows), both);
    assert_eq!(rows.chosen_index(), Some(2));
}

#[test]
fn a_piece_that_nobody_places_any_more_is_an_object() {
    let mut rows = objects(FURNITURE);
    rows.choose_path(&path("seat.kasset"));
    assert_eq!(rows.chosen_index(), Some(2));
    let mut places = FURNITURE.to_vec();
    places[3].1 = &[("leg.kasset", 3)];
    rows.set_placed(Path::new(ROOT), placing(&places));
    // It is still the chosen one.
    let said = ["bench", "seat", "v stool", "- leg", "> table"];
    assert_eq!(listed(&rows), said);
    assert_eq!(chosen(&rows), (vec![1], Some(1)));

    // The same when what placed it leaves the folder, and back.
    rows.remove(&[path("table.kasset")]);
    assert_eq!(listed(&rows), ["bench", "seat", "v stool", "- leg", "top"]);
    rows.add(vec![Row::of(Path::new(ROOT), path("table.kasset"))]);
    assert_eq!(listed(&rows), said);
}

#[test]
fn a_model_that_says_it_is_standalone_is_an_object_too() {
    let mut placed = placing(FURNITURE);
    placed.get_mut(&path("seat.kasset")).unwrap().standalone = true;
    let mut rows = objects(FURNITURE);
    rows.set_placed(Path::new(ROOT), placed);
    assert_eq!(listed(&rows), ["bench", "seat", "> stool", "> table"]);
    // It is a piece all the same.
    let stool = number(&rows, "stool.kasset");
    rows.fold(stool, true);
    let both = ["bench", "seat", "v stool", "- seat", "- leg", "> table"];
    assert_eq!(listed(&rows), both);
    rows.choose(1, How::Alone);
    assert_eq!(chosen(&rows), (vec![1, 3], Some(1)));
}

#[test]
fn a_category_shows_a_piece_whose_objects_are_elsewhere() {
    let mut rows = objects(FURNITURE);
    // The seat is with the stool. The leg and the top are with the bench.
    let (furniture, parts) = (0, 1);
    let mut categories = vec![Some(furniture); 6];
    for file in ["bench.kasset", "leg.kasset", "top.kasset"] {
        categories[number(&rows, file)] = Some(parts);
    }
    rows.file(&categories, 2, Part::Category(furniture));
    assert_eq!(listed(&rows), ["> stool", "> table"]);
    assert_eq!(rows.counts().categories, [2, 3]);
    let stool = number(&rows, "stool.kasset");
    rows.fold(stool, true);
    // What it holds is whole, whatever the categories.
    assert_eq!(listed(&rows), ["v stool", "- seat", "- leg", "> table"]);

    rows.look_at(Part::Category(parts));
    assert_eq!(listed(&rows), ["bench", "leg", "top"]);
    let within = |rows: &Rows, index: usize| -> Vec<String> {
        let users = rows.placed_in(rows.line(index).unwrap());
        users.iter().map(|row| row.name.to_string()).collect()
    };
    assert!(within(&rows, 0).is_empty());
    assert_eq!(within(&rows, 1), ["stool", "table"]);
    // In the list of every model, nothing says it.
    rows.look_at(Part::Models);
    let leg = rows.index_of(&rows.find(&path("leg.kasset")).unwrap().place);
    assert!(within(&rows, leg.unwrap()).is_empty());
}

/// A yard that places a trolley, whose wheels have a hub.
const YARD: Places = &[
    ("hub.kasset", &[]),
    ("trolley.kasset", &[("wheel.kasset", 4)]),
    ("wheel.kasset", &[("hub.kasset", 1)]),
    ("yard.kasset", &[("trolley.kasset", 2)]),
];

#[test]
fn a_category_has_no_row_for_the_pieces_of_a_model_that_is_placed_elsewhere() {
    let mut rows = objects(YARD);
    let (carts, places) = (0, 1);
    let mut categories = vec![Some(carts); 4];
    categories[number(&rows, "yard.kasset")] = Some(places);
    rows.file(&categories, 2, Part::Category(carts));
    assert_eq!(listed(&rows), ["> trolley"]);
    assert_eq!(rows.counts().categories, [1, 1]);
    // What was looked for leaves, and the category is there again.
    rows.search("wheel");
    assert!(rows.find(&path("wheel.kasset")).is_some() && rows.len() > 1);
    rows.search("");
    assert_eq!(listed(&rows), ["> trolley"]);
}

#[test]
fn a_category_has_no_row_for_a_piece_of_a_piece() {
    let mut placed = placing(YARD);
    let mut rows = objects(YARD);
    let categories = vec![Some(0); 4];
    rows.file(&categories, 1, Part::Category(0));
    assert_eq!(listed(&rows), ["> yard"]);
    // One that says that it is of use alone has its row, and what it holds is under it.
    placed.get_mut(&path("trolley.kasset")).unwrap().standalone = true;
    rows.set_placed(Path::new(ROOT), placed);
    assert_eq!(listed(&rows), ["> trolley", "> yard"]);
}

#[test]
fn what_was_unfolded_may_be_gone() {
    let mut rows = objects(FURNITURE);
    let kept = [
        path("gone.kasset"),
        path("bench.kasset"),
        path("stool.kasset"),
    ];
    rows.set_unfolded(kept.clone());
    let there = ["bench", "v stool", "- seat", "- leg", "> table"];
    assert_eq!(listed(&rows), there);
    // It is unfolded again if it comes back.
    assert!(rows.unfolded().iter().eq(&BTreeSet::from(kept)));
}
