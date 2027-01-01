//! What is said of a plan. No script runs: the plans are written here, of a yard and of a depot.

use kassets_core::engine::plan::{Left, Needer, Shared, Stopped, Work};

use super::*;

/// The identities of what places others, by their names.
const PLACING: [(&str, &str); 3] = [
    ("yard", "yards/yard"),
    ("depot", "yards/depot"),
    ("gate 3.00 m", "gates/gate#wide=3"),
];

/// An output of the model `source`. `why` is what places it, or nothing for one that is always made.
fn output(id: &str, name: &str, source: &str, why: &[&str], state: State) -> Planned {
    Planned {
        id: id.into(),
        name: name.into(),
        source: source.into(),
        variant: None,
        wanted: match why {
            [] => Wanted::Always,
            _ => Wanted::OnDemand,
        },
        why: match why {
            [] => Why::Always,
            names => Why::PlacedBy(names.iter().map(|name| (*name).to_owned()).collect()),
        },
        needed_by: (why.iter())
            .filter_map(|name| PLACING.iter().find(|(its, _)| its == name))
            .map(|(_, id)| (*id).to_owned())
            .collect(),
        has_choice: true,
        state,
        pieces: None,
        work: Work::default(),
    }
}

fn left(id: &str, name: &str, source: &str, wanted: Wanted) -> Left {
    Left {
        id: id.into(),
        name: name.into(),
        source: source.into(),
        variant: None,
        wanted,
        needed_by: Vec::new(),
    }
}

/// The plan of these outputs alone.
pub fn plan_of(outputs: Vec<Planned>) -> Plan {
    Plan {
        folder: "kassets/build".into(),
        outputs,
        ..Plan::default()
    }
}

/// A yard and a depot that place lamps, slabs and a gate. The lamp and the leaf of the gate changed, and
/// the worn crate is new.
pub fn yards() -> Plan {
    const LAMP: &str = "parts/lamp.kasset";
    const SLAB: &str = "parts/slab.kasset";
    let mut crates = output(
        "parts/crate~worn",
        "crate, worn",
        "parts/crate.kasset",
        &["depot"],
        State::New,
    );
    crates.variant = Some("worn".into());
    let long = "parts/slab#long=8,wide=4";
    let short = "parts/slab#long=6,wide=4";
    Plan {
        left: vec![
            left(
                "parts/crate",
                "crate",
                "parts/crate.kasset",
                Wanted::OnDemand,
            ),
            left(
                "trials/bridge",
                "bridge",
                "trials/bridge.kasset",
                Wanted::Never,
            ),
        ],
        ..plan_of(vec![
            output(
                "parts/lamp",
                "lamp",
                LAMP,
                &["yard", "depot"],
                State::Changed,
            ),
            output(long, "slab 8.00 x 4.00 m", SLAB, &["yard"], State::Same),
            output(short, "slab 6.00 x 4.00 m", SLAB, &["depot"], State::Same),
            output(
                "gates/leaf",
                "leaf",
                "gates/leaf.kasset",
                &["gate 3.00 m"],
                State::Changed,
            ),
            output(
                "gates/gate#wide=3",
                "gate 3.00 m",
                "gates/gate.kasset",
                &["yard"],
                State::Same,
            ),
            crates,
            output("yards/yard", "yard", "yards/yard.kasset", &[], State::Same),
            output(
                "yards/depot",
                "depot",
                "yards/depot.kasset",
                &[],
                State::Same,
            ),
        ])
    }
}

/// The same, where parts of the lamp are lost, and the leaf only has one more.
pub fn of_other_parts() -> Plan {
    let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    let lamp = PartsOf {
        output: "parts/lamp".into(),
        gone: ids(&["pole"]),
        came: ids(&["foot", "arm"]),
        other_pieces: ids(&[""]),
        no_pieces: Vec::new(),
    };
    let leaf = PartsOf {
        output: "gates/leaf".into(),
        gone: Vec::new(),
        came: ids(&["hinge"]),
        other_pieces: Vec::new(),
        no_pieces: Vec::new(),
    };
    Plan {
        parts: vec![lamp, leaf],
        ..yards()
    }
}

/// The same, all of it written already, whose leaf is never made.
pub fn stopped() -> Plan {
    let mut plan = written(yards());
    plan.outputs.retain(|it| it.id != "gates/leaf");
    plan.stopped.push(Stopped {
        id: "gates/leaf".into(),
        name: "leaf".into(),
        source: "gates/leaf.kasset".into(),
        variant: None,
        needed_by: vec![Needer {
            id: "gates/gate#wide=3".into(),
            name: "gate 3.00 m".into(),
            source: "gates/gate.kasset".into(),
        }],
    });
    plan
}

/// A yard that places so many posts, each an output.
pub fn many(posts: usize) -> Plan {
    let posts = (0..posts).map(|at| {
        let (id, name) = (format!("parts/post#high={at}"), format!("post {at}"));
        output(&id, &name, "parts/post.kasset", &["yard"], State::New)
    });
    let yard = output("yards/yard", "yard", "yards/yard.kasset", &[], State::New);
    plan_of(posts.chain([yard]).collect())
}

/// Each line in a text: a heading with its count, or an output with its reason and its state.
fn said(lines: &[Line]) -> Vec<String> {
    let lines = lines.iter().map(|line| match line {
        Line::Heading { name, count, .. } => format!("{name} {count}"),
        Line::Output { id, why, state, .. } => format!("{id} | {why} | {state}"),
        Line::Parts {
            said,
            is_lost,
            fold,
            ..
        } => {
            let mark = if *is_lost { "! " } else { "" };
            let fold = fold.map(|it| format!(" ({} more, {})", it.more, it.is_open));
            format!("{mark}{said}{}", fold.unwrap_or_default())
        }
    });
    lines.collect()
}

fn goes(note: &Note) -> Vec<String> {
    let rows = note.rows.iter();
    rows.map(|(who, goes)| format!("{who} {goes}")).collect()
}

#[test]
fn the_plan_says_why_each_output_is_there() {
    let plan = yards();
    assert_eq!(summary(&plan), "1 new, 2 changed, 5 the same");
    assert_eq!(count(&plan), "3");
    let folded = [
        "To write 3",
        "parts/crate~worn | Placed by depot | New",
        "parts/lamp | Placed by yard and depot | Changed",
        "gates/leaf | Placed by gate 3.00 m | Changed",
        "The same 5",
        "Not made 2",
        "parts/crate | On demand, and nothing places it | ",
        "trials/bridge | Never made | ",
    ];
    assert_eq!(said(&lines(&plan, false, &HashSet::new())), folded);
    let open = said(&lines(&plan, true, &HashSet::new()));
    assert_eq!(open.len(), folded.len() + 5);
    assert!(open.contains(&"yards/yard | Always | The same".to_owned()));
}

#[test]
fn what_became_of_the_parts_is_under_their_output() {
    let plan = of_other_parts();
    let folded = [
        "To write 3",
        "parts/crate~worn | Placed by depot | New",
        "parts/lamp | Placed by yard and depot | Changed",
        "! pole is gone (3 more, false)",
        "gates/leaf | Placed by gate 3.00 m | Changed",
        // Nothing is lost with it.
        "hinge is new",
        "The same 5",
    ];
    assert_eq!(said(&lines(&plan, false, &HashSet::new()))[..7], folded);
    let lost = format!("! {LOST}.");
    let open = [
        "! pole is gone (3 more, true)",
        "! its root has other pieces",
        lost.as_str(),
        "foot and arm are new",
        "gates/leaf | Placed by gate 3.00 m | Changed",
    ];
    let unfolded = HashSet::from(["parts/lamp".into()]);
    assert_eq!(said(&lines(&plan, false, &unfolded))[3..8], open);
    // It is said there, and not over the lines too.
    assert!(notes(&plan).is_empty());

    // The build that is written says the same of them.
    let built = said(&lines(&written(plan), false, &HashSet::new()));
    assert_eq!(built[2], folded[3]);
    // Without any, there is nothing under an output.
    let all = lines(&yards(), true, &unfolded);
    assert!(!all.iter().any(|line| matches!(line, Line::Parts { .. })));
}

#[test]
fn a_loss_with_its_reason_is_not_folded() {
    let mut plan = of_other_parts();
    plan.parts[0].other_pieces.clear();
    plan.parts[0].came.clear();
    let said = said(&lines(&plan, false, &HashSet::new()));
    let lost = format!("! {LOST}.");
    assert_eq!(said[3..5], ["! pole is gone", lost.as_str()]);
}

#[test]
fn many_that_place_an_output_are_counted() {
    let names = |names: &[&str]| list(&names.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>());
    assert_eq!(names(&["a"]), "a");
    assert_eq!(names(&["a", "b", "c"]), "a, b and c");
    assert_eq!(names(&["a", "b", "c", "d"]), "a, b and 2 more");
}

#[test]
fn what_is_written_waits_no_more() {
    let plan = written(yards());
    assert!(plan.is_same() && count(&plan).is_empty());
    assert_eq!(summary(&plan), "8 outputs, all as they were written");
    // There is nothing else to see: they are not folded.
    let lines = lines(&plan, false, &HashSet::new());
    assert_eq!(
        said(&lines)[..2],
        [
            "The same 8",
            "parts/lamp | Placed by yard and depot | The same"
        ]
    );
    assert!(matches!(lines[0], Line::Heading { is_open: None, .. }));
}

#[test]
fn a_model_that_is_never_made_stops_what_needs_it() {
    let plan = stopped();
    assert_eq!(summary(&plan), "Stopped: nothing will be written");
    assert_eq!(count(&plan), "!");
    let notes = notes(&plan);
    assert_eq!(
        notes[0].title,
        "leaf is never made, and gate 3.00 m needs it"
    );
    let stop = notes[0].stop.as_ref().unwrap();
    let leaf = On {
        source: "gates/leaf.kasset".into(),
        variant: None,
    };
    assert_eq!(stop.on, leaf);
    let gate = ("gate 3.00 m".into(), "gates/gate.kasset".to_owned());
    assert_eq!(stop.needer, Some(gate));
    // The panel of the one that is never made says what needs it, and leads there.
    let about = about(&plan, "gates/leaf").unwrap();
    assert_eq!(about.said.unwrap().word, NEVER);
    let to = Link::To {
        name: "gate 3.00 m".into(),
        id: "gates/gate#wide=3".into(),
    };
    assert_eq!(about.links, [Link::Heading("Placed by"), to]);
}

#[test]
fn what_only_a_stopped_model_places_says_so() {
    let mut plan = stopped();
    let mut hinge = left(
        "gates/hinge",
        "hinge",
        "gates/hinge.kasset",
        Wanted::OnDemand,
    );
    let needer = |id: &str, name: &str| Needer {
        id: id.into(),
        name: name.into(),
        source: "gates/leaf.kasset".into(),
    };
    // The second one is not made either: the page has it without its settings.
    hinge.needed_by = vec![
        needer("gates/leaf", "leaf"),
        needer("parts/crate#wide=2", "crate 2.00 m"),
    ];
    plan.left.push(hinge);
    let line =
        "gates/hinge | On demand, and only what is stopped places it: leaf and crate 2.00 m | ";
    let said = said(&lines(&plan, false, &HashSet::new()));
    assert!(said.contains(&line.to_owned()), "{said:?}");
    let to = |name: &'static str, id: &'static str| Link::To {
        name: name.into(),
        id: id.into(),
    };
    assert_eq!(
        about(&plan, "gates/hinge").unwrap().links,
        [
            Link::Heading("Placed by"),
            to("leaf", "gates/leaf"),
            to("crate 2.00 m", "parts/crate"),
        ]
    );
}

#[test]
fn with_no_model_asked_for_nothing_is_said_to_be_written() {
    let plan = Plan {
        left: yards().left,
        ..plan_of(Vec::new())
    };
    let said = "No model is asked for: nothing will be written";
    assert_eq!(summary(&plan), said);
    assert!(count(&plan).is_empty() && !plan.is_same());
}

#[test]
fn what_is_said_of_the_outputs_may_change_alone() {
    let mut plan = written(yards());
    plan.is_index_same = false;
    let said = "8 the same, what is said of them changed";
    assert_eq!((summary(&plan).as_str(), plan.is_same()), (said, false));
}

#[test]
fn a_word_taken_back_from_a_folder_leaves_where_the_project_is() {
    let project = tempfile::tempdir().unwrap();
    let (rules, parts) = (
        project.path().join("kassets.toml"),
        project.path().join("parts"),
    );
    std::fs::create_dir(&parts).unwrap();
    std::fs::write(parts.join("lamp.kasset"), "").unwrap();
    std::fs::write(&rules, "").unwrap();
    // The window is opened on the folder of the parts.
    let opened = Folder::open(&parts).unwrap();
    let lamp = On {
        source: "parts/lamp.kasset".into(),
        variant: None,
    };
    want(&opened, &lamp, ALWAYS).unwrap();
    assert!(std::fs::read_to_string(&rules).unwrap().contains("always"));
    want(&opened, &lamp, ON_DEMAND).unwrap();
    assert_eq!(std::fs::read_to_string(&rules).unwrap(), "");
}

#[test]
fn two_that_part_and_two_that_become_one_are_said() {
    let mut plan = yards();
    let high = "parts/lamp#high=3";
    plan.shared.push(Shared {
        before: vec!["parts/lamp".into()],
        now: vec!["parts/lamp".into(), high.into()],
        who: vec![
            ("yards/yard".into(), "parts/lamp".into()),
            ("yards/depot".into(), high.into()),
        ],
    });
    plan.shared.push(Shared {
        before: vec!["parts/lamp".into(), high.into()],
        now: vec!["parts/lamp".into()],
        who: vec![("yards/depot".into(), "parts/lamp".into())],
    });
    let notes = notes(&plan);
    let [parted, one] = &notes[..] else {
        panic!("{notes:?}")
    };
    assert_eq!(parted.title, "lamp was one, and is now two");
    let depot =
        "depot goes to parts/lamp#high=3: what was added to lamp in the engine does not follow";
    assert_eq!(goes(parted), ["yard stays on parts/lamp", depot]);
    assert_eq!(one.title, "lamp and lamp#high=3 are now one");
    assert_eq!(goes(one), ["depot is on parts/lamp now"]);
    let lost = "What was added to parts/lamp#high=3 in the engine does not follow.";
    assert_eq!(one.text.as_deref(), Some(lost));
    // Neither stops anything.
    assert!(notes.iter().all(|note| note.stop.is_none()));
    assert_eq!(count(&plan), "3");
}

#[test]
fn what_nobody_asks_for_any_more_is_said() {
    let mut plan = written(yards());
    plan.gone = vec!["parts/slab#long=12,wide=4".into(), "trials/bridge".into()];
    plan.is_index_same = false;
    assert_eq!(summary(&plan), "8 the same, 2 no longer asked for");
    assert!(!plan.is_same());
    let said = said(&lines(&plan, false, &HashSet::new()));
    let first = "parts/slab#long=12,wide=4 | Leaves the build. Its files in the engine stay | Not \
                 asked for";
    assert_eq!(said[..2], ["No longer asked for 2", first]);
    // It is there once.
    let bridges = said.iter().filter(|line| line.starts_with("trials/bridge"));
    assert_eq!(bridges.count(), 1);

    let slab = about(&plan, "parts/slab#long=12,wide=4").unwrap();
    assert_eq!(slab.name, "slab#long=12,wide=4");
    assert!(
        slab.in_the_engine
            .unwrap()
            .contains("never takes them away")
    );
    // Its word is the one of the slab, which the project has still.
    assert_eq!(slab.said.unwrap().on.source, "parts/slab.kasset");
}

#[test]
fn a_word_is_said_of_a_model_whatever_its_settings_and_of_a_variant_alone() {
    let plan = yards();
    let slab = about(&plan, "parts/slab#long=8,wide=4").unwrap();
    assert_eq!(slab.said.unwrap().whole.as_deref(), Some("slab"));
    let worn = about(&plan, "parts/crate~worn").unwrap().said.unwrap();
    assert_eq!(
        (worn.on.variant.as_deref(), worn.whole),
        (Some("worn"), None)
    );
    let whole = about(&plan, "parts/crate").unwrap().said.unwrap();
    assert_eq!(whole.on.variant, None);
}

#[test]
fn what_places_an_output_and_what_it_places_lead_to_each_other() {
    let mut plan = yards();
    let to = |name: &str, id: &str| Link::To {
        name: name.to_owned().into(),
        id: id.to_owned().into(),
    };
    let lamp = about(&plan, "parts/lamp").unwrap();
    let (yard, depot) = (to("yard", "yards/yard"), to("depot", "yards/depot"));
    assert_eq!(lamp.links, [Link::Heading("Placed by"), yard, depot]);
    let yard = about(&plan, "yards/yard").unwrap();
    assert_eq!(
        yard.links[..2],
        [Link::Heading("Places"), to("lamp", "parts/lamp")]
    );
    assert_eq!(yard.links.len(), 4);

    // One that is asked for by itself says what places it too.
    plan.outputs[0].why = Why::Always;
    let lamp = &lines(&plan, false, &HashSet::new())[2];
    let Line::Output { why, .. } = lamp else {
        panic!("{lamp:?}")
    };
    assert_eq!(why, "Always, and placed by yard and depot");
}

#[test]
fn a_word_that_cannot_be_said_says_why() {
    let mut plan = yards();
    let limit = |plan: &Plan, id: &str| about(plan, id).unwrap().said.unwrap().limit;
    assert_eq!(limit(&plan, "parts/lamp"), None);
    plan.outputs[0].has_choice = false;
    assert_eq!(limit(&plan, "parts/lamp"), Some(Limit::NoWord));
    let bench = left(
        "parts/bench.glb",
        "bench",
        "parts/bench.glb",
        Wanted::OnDemand,
    );
    plan.left.push(bench);
    assert_eq!(limit(&plan, "parts/bench.glb"), Some(Limit::NotAlways));
}

#[test]
fn a_file_that_is_missing_from_the_build_is_said() {
    let mut plan = written(yards());
    plan.damaged = vec!["pictures/oak.png".into()];
    let said = "8 the same, 1 file of the build missing or damaged";
    assert_eq!((summary(&plan).as_str(), plan.is_same()), (said, false));
    assert!(written(plan).is_same());
}

#[test]
fn what_changed_or_is_lost_beside_the_outputs_is_said() {
    let mut plan = written(yards());
    plan.worn = vec!["oak".into()];
    plan.is_index_same = false;
    plan.lost = vec!["yard.kasset: its numbers for the engine are not in a build".into()];
    let said = "8 the same, 1 material or picture changed";
    assert_eq!((summary(&plan).as_str(), plan.is_same()), (said, false));
    let notes = notes(&plan);
    let lost = "yard.kasset: its numbers for the engine are not in a build.";
    assert_eq!(notes[0].text.as_deref(), Some(lost));
    assert_eq!(notes[0].stop, None);
}
