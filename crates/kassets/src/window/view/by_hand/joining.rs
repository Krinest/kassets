//! The places that another tool wrote while those of the hand are not saved: both are kept, and what is asked is
//! only of the pieces that both put somewhere.

use std::path::Path;
use std::sync::Arc;

use gpui_kit::{Context, SharedString};
use kassets_core::by_hand::joining::{Joined, joined};

use super::super::{Base, ModelView};
use super::name_of;
use crate::window::parts::last_step;

/// What was joined of the text that both started from, that of the window and that of the disk. None when only a
/// person can choose between them.
pub(super) type Known = ([Arc<str>; 3], Option<Arc<Joined>>);

/// Some pieces, by their names, before what is said of them: in the singular, or not.
fn named(keys: &[String], [of_one, of_several]: [&str; 2]) -> Option<String> {
    let names: Vec<SharedString> = keys.iter().map(|key| last_step(key)).collect();
    Some(match &names[..] {
        [] => return None,
        [one] => format!("{one} {of_one}"),
        [one, other] => format!("{one} and {other} {of_several}"),
        [one, others @ ..] => format!("{one} and {} others {of_several}", others.len()),
    })
}

impl ModelView {
    /// The two texts of the places in one, while the file is another one than what the hand started from.
    fn joined_places(&mut self, file: &Path) -> Option<Arc<Joined>> {
        let draft = self.draft_of(file).filter(|draft| draft.is_disputed());
        let texts = draft.and_then(|draft| match &draft.base {
            Base::Read(base) => {
                let disk = self.text_on_disk(file)?;
                Some([base.clone(), draft.text.clone(), disk.clone()])
            }
            // Only its number is known: nobody can tell who changed what.
            Base::Known(_) => None,
        });
        let Some(texts) = texts else {
            self.by_hand.joined = None;
            return None;
        };
        let known = self.by_hand.joined.as_ref().filter(|(of, _)| {
            let mut both = of.iter().zip(&texts);
            both.all(|(one, other)| Arc::ptr_eq(one, other))
        });
        if let Some((_, known)) = known {
            return known.clone();
        }
        let [base, mine, disk] = &texts;
        let joined = joined(base, mine, disk).map(Arc::new);
        self.by_hand.joined = Some((texts, joined.clone()));
        joined
    }

    /// Before each image: when no piece was put somewhere by both, there is nothing to ask. What the disk has of
    /// the others is taken in one step of the history, and it is said.
    pub(in crate::window::view) fn join_places(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.places_file() else {
            return;
        };
        let joined = self.joined_places(&file);
        let Some(joined) = joined.filter(|joined| joined.both.is_empty()) else {
            return;
        };
        let taken = named(&joined.taken, ["is taken", "are taken"]);
        let taken = taken.unwrap_or_else(|| "no other piece moved".to_owned());
        let name = name_of(&file);
        self.put_joined(&file, &joined.mine, cx);
        let what = format!("{name} changed on the disk: {taken}, yours are kept");
        self.say_by_hand(what, None, cx);
    }

    /// Asks which places stay for the pieces that both put somewhere: what is said of them over the picture.
    pub(super) fn why_disputed(&mut self, file: &Path) -> Option<String> {
        let joined = self.joined_places(file)?;
        let said = ["was placed here and there", "were placed here and there"];
        named(&joined.both, said)
    }

    /// `Keep mine`, or `Take it`: the answer is for the pieces that both put somewhere, and all the rest of both
    /// stays. When that cannot be told, it is for the whole text.
    pub(in crate::window::view) fn answer_places(
        &mut self,
        file: &Path,
        is_mine: bool,
        cx: &mut Context<Self>,
    ) {
        let is_own = self.places_file().is_some_and(|own| own == file);
        let joined = is_own.then(|| self.joined_places(file)).flatten();
        match (joined, is_mine) {
            (Some(joined), true) => self.put_joined(file, &joined.mine, cx),
            (Some(joined), false) => {
                self.give_piece_back(cx);
                self.put_joined(file, &joined.theirs, cx);
            }
            (None, true) => self.keep_mine_of(file, cx),
            (None, false) => {
                self.give_up_places(file, cx);
            }
        }
    }

    /// The places of the model that is shown are these, over the file as it is now: one step of the history.
    fn put_joined(&mut self, file: &Path, text: &str, cx: &mut Context<Self>) {
        let Some(was) = self.text_of(file).cloned() else {
            return;
        };
        let text: Arc<str> = text.into();
        self.keep_mine_of(file, cx);
        if text != was {
            self.trials.place(&was, &text, false);
        }
        self.write_places(&text, cx);
    }
}
