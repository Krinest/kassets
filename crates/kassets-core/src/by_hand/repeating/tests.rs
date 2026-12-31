use std::sync::Arc;

use super::*;
use crate::by_hand::Added;
use crate::by_hand::sliding::tests::{Yard, at};
use crate::by_hand::writing::written;
use crate::made_of::MadeWith;

const TEXT: &str = "\
version = 1

[[placed]]
key = \"yard/barrel_k7m2\"
model = \"./barrel.kasset\"
at = [2, 0, 0]
turn = 15
settings = { high = 1.2 }
label = \"By the door\"
id = \"barrel\"
";

fn source(script: &str, settings: &[(&str, Given)], variant: Option<&str>) -> Source {
    let settings = settings.iter();
    Source {
        script: Path::new(script).into(),
        line: None,
        settings: settings
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
        variant: variant.map(str::to_owned),
        file: None,
        id: None,
        part: None,
        detail: Detail::Fine,
        motions: 0,
        made_with: Arc::new(MadeWith::default()),
    }
}

/// A yard with a crate of its script, and a barrel that a hand put down.
struct Made {
    yard: Yard,
    made_of: MadeOf,
}

impl Made {
    fn new() -> Self {
        let mut yard = Yard::new();
        yard.stands.iter_mut().for_each(|it| it.given = None);
        yard.put("crate", Some(0), at([1.0, 0.0, 0.0]), Some([1.0; 3]));
        let barrel = yard.put("barrel_k7m2", Some(0), Place::HERE, Some([0.6; 3]));
        yard.stands[barrel].given.as_mut().unwrap().before.is_added = true;
        let of = |source: usize| -> Option<Arc<[usize]>> { Some(Arc::from([source])) };
        let made_of = MadeOf {
            sources: vec![
                source("/p/yards/yard.kasset", &[], None),
                source(
                    "/p/crate.kasset",
                    &[("wide", Given::Number(0.5)), ("lid", Given::Switch(false))],
                    Some("worn-2k4p"),
                ),
                source("/p/yards/barrel.kasset", &[], None),
            ],
            parts: vec![of(0), None, of(1), of(2)],
            ..MadeOf::default()
        };
        Self { yard, made_of }
    }

    fn repeated(&self, key: &str, count: usize) -> Result<Vec<(String, Gesture)>, String> {
        self.repeated_in(TEXT, key, count)
    }

    fn repeated_in(
        &self,
        text: &str,
        key: &str,
        count: usize,
    ) -> Result<Vec<(String, Gesture)>, String> {
        let placer = self.yard.placer();
        let assembly = Assembly {
            model: &self.yard.model,
            made_of: &self.made_of,
            placer: &placer,
            text,
            from: Path::new("/p/yards"),
        };
        repeated(&assembly, key, count, [0.0, 0.0, -1.1])
    }
}

/// What the text says of these, once they are written in it.
#[track_caller]
fn added(more: &[(String, Gesture)]) -> Vec<(String, Added)> {
    let write = |text: String, (key, gesture): &(String, Gesture)| {
        written(&text, key, gesture).unwrap_or_else(|error| panic!("{error}: {text}"))
    };
    let text = more.iter().fold(TEXT.to_owned(), write);
    let read = read(&text).unwrap();
    assert_eq!(read.wrong, []);
    let found = more.iter().map(|(key, _)| {
        let piece = read.pieces.iter().find(|it| it.key == *key);
        match &piece.expect("one more").does {
            Does::Adds(added) => (key.clone(), Added::clone(added)),
            does => panic!("{does:?}"),
        }
    });
    found.collect()
}

#[test]
fn a_repeat_gives_each_its_key() {
    let made = Made::new();
    let more = added(&made.repeated("yard/crate", 3).unwrap());
    let keys: HashSet<&str> = more.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(keys.len(), 3, "{keys:?}");
    assert!(keys.iter().all(|key| key.starts_with("yard/crate_")));
    let mut settings = Choices::default();
    settings.put("wide", Some(Given::Number(0.5)), &[]);
    settings.put("lid", Some(Given::Switch(false)), &[]);
    for ((_, added), z) in more.into_iter().zip([-1.1, -2.2, -3.3]) {
        let expected = Added {
            model: "../crate.kasset".to_owned(),
            at: Some([1.0, 0.0, z]),
            turn: 0.0,
            settings: settings.clone(),
            variant: Some("worn-2k4p".to_owned()),
            label: None,
            id: None,
        };
        assert_eq!(added, expected);
    }

    // One that a hand put down is as its table says, but for what is its own.
    let more = added(&made.repeated("yard/barrel_k7m2", 1).unwrap());
    let (key, barrel) = &more[0];
    assert!(key.starts_with("yard/barrel_") && key != "yard/barrel_k7m2");
    assert_eq!(barrel.model, "./barrel.kasset");
    assert_eq!((barrel.at, barrel.turn), (Some([2.0, 0.0, -1.1]), 15.0));
    assert_eq!(barrel.settings.get("high"), Some(&Given::Number(1.2)));
    assert_eq!((&barrel.label, &barrel.id), (&None, &None));
}

#[test]
fn a_piece_that_a_text_cannot_say_is_not_repeated() {
    let mut made = Made::new();
    let said = |made: &Made, key: &str, count: usize| made.repeated(key, count).unwrap_err();
    assert_eq!(
        said(&made, "yard/slab", 1),
        "slab is not a piece that a hand places"
    );
    assert_eq!(
        said(&made, "yard/crate", MOST_PIECES),
        "the text of the places would have 10,001 pieces: 10,000 at most"
    );
    // The run that read the text did not make it.
    let gone = format!("{TEXT}\n[[placed]]\nkey = \"yard/crate_9\"\ngone = true\n");
    let why = made.repeated_in(&gone, "yard/crate_9", 1).unwrap_err();
    assert_eq!(why, "crate_9 is taken away");
    made.made_of.sources[1].line = Some(5);
    let why = said(&made, "yard/crate", 1);
    assert!(why.starts_with("the model of crate stays in"), "{why}");
    // One that a coroutine makes, and that wrote an `id`: only its script says that it stays there.
    made.made_of.sources[1].line = None;
    made.made_of.sources[1].script = made.made_of.sources[0].script.clone();
    let why = said(&made, "yard/crate", 1);
    assert!(why.starts_with("the model of crate stays in"), "{why}");
}

#[test]
fn a_piece_that_is_lighter_than_what_places_it_says_so() {
    let mut made = Made::new();
    made.made_of.sources[1].detail = Detail::Light;
    let more = added(&made.repeated("yard/crate", 1).unwrap());
    let light = Given::Word("light".to_owned());
    assert_eq!(more[0].1.settings.get(DETAIL), Some(&light));
    // The same as around it: it has it without a word.
    made.made_of.sources[0].detail = Detail::Light;
    let more = added(&made.repeated("yard/crate", 1).unwrap());
    assert_eq!(more[0].1.settings.get(DETAIL), None);
}

#[test]
fn a_group_is_repeated_as_a_whole() {
    let made = Made::new();
    let placer = made.yard.placer();
    let assembly = Assembly {
        model: &made.yard.model,
        made_of: &made.made_of,
        placer: &placer,
        text: TEXT,
        from: Path::new("/p/yards"),
    };
    let way = [0.0, 0.0, 3.0];
    let group = ["yard/crate", "yard/barrel_k7m2"].map(|key| (key.to_owned(), way));
    let more = added(&repeated_all(&assembly, &group, 2).unwrap());
    let there: Vec<_> = more.iter().map(|(_, it)| (&*it.model, it.at)).collect();
    let (of_crate, barrel) = ("../crate.kasset", "./barrel.kasset");
    let expected = [
        (of_crate, Some([1.0, 0.0, 3.0])),
        (barrel, Some([2.0, 0.0, 3.0])),
        (of_crate, Some([1.0, 0.0, 6.0])),
        (barrel, Some([2.0, 0.0, 6.0])),
    ];
    assert_eq!(there, expected);
    let keys: HashSet<&String> = more.iter().map(|(key, _)| key).collect();
    assert_eq!(keys.len(), 4);
    // One of them that cannot be repeated leaves them all.
    let group = ["yard/crate", "yard/slab"].map(|key| (key.to_owned(), way));
    assert!(repeated_all(&assembly, &group, 1).is_err());
    let why = repeated_all(&assembly, &group[..1], MOST_PIECES).unwrap_err();
    assert!(why.ends_with("10,000 at most"), "{why}");
}
