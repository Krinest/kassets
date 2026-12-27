//! What the models place: known from the thumbnails, which keep it with each picture, and never from a
//! script that runs for it. The list says it under the names, the column has the models that place
//! others, the search finds them by what they place, and the panel says what uses the model it shows.

use gpui_kit::Context;

use super::Library;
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
            self.relist(cx, |rows| rows.set_placed(&root, placed));
            self.leave_no_assembly(cx);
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
