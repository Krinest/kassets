//! What the models place: known from the thumbnails, which keep it with each picture, and never from a
//! script that runs for it. The list folds what an object places under it and says it under the names,
//! the search finds the models by what they place, and the panel says what uses the model it shows.

use gpui_kit::Context;

use super::Library;
use crate::window::choice::How;
use crate::window::view::UsedBy;

impl Library {
    /// What the models place is known of more of them, or is another. The list, the panel and the search
    /// follow it.
    pub(super) fn follow_placed(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.folder().map(|folder| folder.root().to_owned()) else {
            return;
        };
        let placed = self.pictures.as_mut().and_then(|it| it.placed());
        if let Some(placed) = placed {
            let entry = self.column_entry();
            let first = self.rows.chosen().cloned();
            let first = first.filter(|_| self.is_on_the_first());
            self.relist(cx, |rows| {
                let Some(first) = &first else {
                    return rows.set_placed(&root, placed);
                };
                // It may be a piece now: its object does not unfold for it, the first one is chosen.
                rows.choose_none();
                rows.set_placed(&root, placed);
                let index = rows.index_of(first).unwrap_or(0);
                rows.choose(index, How::Alone);
            });
            let is_elsewhere = self.column_entry() != entry;
            if first.is_some() && is_elsewhere && self.rows.chosen_index() != Some(0) {
                self.show(0, How::Alone, cx);
            }
            self.tell_users(cx);
        }
    }

    /// The view is told which models place the one it shows, once it shows the one that is wanted.
    pub(super) fn tell_users(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.wanted().map(|row| row.place.path.clone()) else {
            return;
        };
        // The one that is shown is still the one before.
        let file = self.view.read(cx).shown().map(|model| model.file.clone());
        if file.is_none() || file != self.file_of(&path) {
            return;
        }
        let users = self.rows.users_of(&path).into_iter();
        let used_by = UsedBy {
            users: users
                .map(|row| (row.said(), row.place.path.clone()))
                .collect(),
            unknown: self.rows.unknown(),
        };
        self.view
            .update(cx, |view, cx| view.is_used_by(used_by, cx));
    }
}
