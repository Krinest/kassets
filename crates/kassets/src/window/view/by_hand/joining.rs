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
        let is_repeated = self.by_hand.is_repeated;
        let known = self.by_hand.joined.as_ref().filter(|(of, joined)| {
            let [base, mine, disk] = [0, 1, 2].map(|at| Arc::ptr_eq(&of[at], &texts[at]));
            // A gesture that goes on moves what its first time did: the same is asked. The answer joins what
            // is there then.
            let is_asked = joined.as_ref().is_none_or(|it| !it.both.is_empty());
            base && disk && (mine || is_repeated && is_asked)
        });
        if let Some((_, known)) = known {
            return known.clone();
        }
        #[cfg(test)]
        {
            self.by_hand.joins += 1;
        }
        let [base, mine, disk] = &texts;
        let joined = joined(base, mine, disk).map(Arc::new);
        self.by_hand.joined = Some((texts, joined.clone()));
        joined
    }

    /// Whether a button holds a piece: the text does not say yet what the hand does with it, so what another
    /// tool wrote waits for the release. One more piece has no place to lose.
    pub(in crate::window::view) fn is_join_awaited(&self) -> bool {
        self.by_hand.held.as_ref().is_some_and(|held| !held.is_new)
    }

    /// Before each image: when no piece was put somewhere by both, there is nothing to ask. What the disk has of
    /// the others is taken, and it is said.
    pub(in crate::window::view) fn join_places(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.places_file().filter(|_| !self.is_join_awaited()) else {
            return;
        };
        let joined = self.joined_places(&file);
        let Some(joined) = joined.filter(|joined| joined.both.is_empty()) else {
            return;
        };
        let taken = named(&joined.taken, ["is as on the disk", "are as on the disk"]);
        let taken = taken.unwrap_or_else(|| "no other piece moved".to_owned());
        let name = name_of(&file);
        let files = self.by_hand.joined.as_ref();
        let files = files.map(|([base, _, disk], _)| [base.clone(), disk.clone()]);
        self.put_joined(&file, true, cx);
        // After a step of the history, it may be joined once more. The same file over another one, as after a
        // save, was written again.
        if files == self.by_hand.joined_said {
            return;
        }
        self.by_hand.joined_said = files;
        let what = format!("{name} changed on the disk: {taken}, yours are kept");
        self.say_by_hand(what, None, cx);
    }

    /// Asks which places stay for the pieces that both put somewhere: what is said of them over the picture, and
    /// over the text. They were looked for [before this image](Self::join_places).
    pub(in crate::window::view) fn why_disputed(&self, file: &Path) -> Option<String> {
        let is_own = self.places_file().is_some_and(|own| own == file);
        let (_, joined) = self.by_hand.joined.as_ref().filter(|_| is_own)?;
        let said = ["was changed here and there", "were changed here and there"];
        named(&joined.as_ref()?.both, said)
    }

    /// `Keep mine`, or `Take it`: the answer is for the pieces that both put somewhere, and all the rest of both
    /// stays. When that cannot be told, it is for the whole text.
    pub(in crate::window::view) fn answer_places(
        &mut self,
        file: &Path,
        is_mine: bool,
        cx: &mut Context<Self>,
    ) {
        if !is_mine {
            self.give_piece_back(cx);
        }
        match (self.asked_places(file), is_mine) {
            (true, _) => self.put_joined(file, is_mine, cx),
            (false, true) => self.keep_mine_of(file, cx),
            (false, false) => {
                self.give_up_places(file, cx);
            }
        }
    }

    /// Joins the places with those of the disk while it is asked which ones stay, for what comes over both.
    pub(super) fn join_mine(&mut self, file: &Path, cx: &mut Context<Self>) {
        if self.asked_places(file) {
            self.put_joined(file, true, cx);
        }
    }

    /// Whether the places of the model that is shown are joined with those of the disk, as they are now.
    fn asked_places(&mut self, file: &Path) -> bool {
        self.by_hand.is_repeated = false;
        let is_own = self.places_file().is_some_and(|own| own == file);
        is_own && self.joined_places(file).is_some()
    }

    /// The places of the model that is shown are those that were just joined, over the file as it is now. That is
    /// no step of the history: its steps have from now on what the other tool did too. To take what the disk has
    /// of the pieces that both changed is one, which gives back what was here.
    fn put_joined(&mut self, file: &Path, is_mine: bool, cx: &mut Context<Self>) {
        let Some(([base, was, disk], Some(joined))) = self.by_hand.joined.clone() else {
            return;
        };
        let mine: Arc<str> = joined.mine.as_str().into();
        self.keep_mine_of(file, cx);
        self.trials
            .join([&was, &mine], [&base, &disk], &joined.both);
        if is_mine {
            return self.write_places(&mine, cx);
        }
        let theirs: Arc<str> = joined.theirs.as_str().into();
        self.trials.place(&mine, &theirs, false);
        self.write_places(&theirs, cx);
    }
}
