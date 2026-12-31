//! The parts with what the panel asks of them at each image: found once, and kept until something of them
//! may change.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use kassets_core::changes::Target;
use kassets_render::PieceKey;

use super::{Parts, Said};

/// [`Parts`], with the rows of the list, what is said of what is chosen and what the look is of. All follow
/// from the parts alone, which nothing changes but through [`DerefMut`]: that is where they are forgotten,
/// whatever is done there.
#[derive(Default)]
pub struct KeptParts {
    parts: Parts,
    rows: OnceCell<Rc<Rows>>,
    said: OnceCell<Option<Said>>,
    looked: OnceCell<Rc<Looked>>,
    /// How many times each of the three was found.
    #[cfg(test)]
    made: std::cell::Cell<[usize; 3]>,
}

/// What the look is of.
pub struct Looked {
    /// See [`Parts::looked`].
    pub pieces: Vec<PieceKey>,
    /// See [`Parts::look_targets`].
    pub targets: Vec<Target>,
    /// How many parts these pieces are of.
    pub parts: usize,
    /// See [`Parts::reached_everywhere`].
    pub everywhere: usize,
}

/// The list, as it is drawn: what is out of sight is in it, and is not laid out.
pub struct Rows {
    pub all: Vec<Row>,
    /// They are those that are found, without what holds them.
    pub is_found: bool,
    /// The parts that are chosen, listed or not.
    pub chosen: HashSet<usize>,
    /// The place in the list of the one that the keys are on.
    pub on: Option<usize>,
}

#[derive(Clone, Copy)]
pub struct Row {
    pub part: usize,
    pub level: usize,
    /// None for one that does not fold.
    pub unfolded: Option<bool>,
}

impl Rows {
    /// Whether what a row holds is not under it: the row then says it.
    pub fn is_shut(&self, row: Row) -> bool {
        self.is_found || row.unfolded == Some(false)
    }
}

impl KeptParts {
    /// The rows of the list. They are those of this moment for whoever holds them.
    pub fn rows(&self) -> &Rc<Rows> {
        self.rows.get_or_init(|| {
            #[cfg(test)]
            self.count(0);
            let parts = &self.parts;
            let row = |part: usize| Row {
                part,
                level: parts.tree.get(part).map_or(1, |it| it.level),
                unfolded: parts.unfolded(part),
            };
            let all: Vec<Row> = parts.rows().into_iter().map(row).collect();
            let on = parts.on();
            Rc::new(Rows {
                on: on.and_then(|on| all.iter().position(|row| row.part == on)),
                all,
                is_found: parts.found.is_some(),
                chosen: parts.chosen.iter().copied().collect(),
            })
        })
    }

    /// See [`Parts::said`].
    pub fn said(&self) -> Option<Said> {
        let said = self.said.get_or_init(|| {
            #[cfg(test)]
            self.count(1);
            self.parts.said()
        });
        said.clone()
    }

    /// See [`Looked`].
    pub fn looked(&self) -> &Rc<Looked> {
        self.looked.get_or_init(|| {
            #[cfg(test)]
            self.count(2);
            let pieces = self.parts.looked();
            let parts: HashSet<usize> = pieces.iter().map(|piece| piece.part).collect();
            Rc::new(Looked {
                parts: parts.len(),
                pieces,
                targets: self.parts.look_targets(),
                everywhere: self.parts.reached_everywhere(),
            })
        })
    }

    #[cfg(test)]
    fn count(&self, which: usize) {
        let mut made = self.made.get();
        made[which] += 1;
        self.made.set(made);
    }

    /// How many times the rows were found, what is said of what is chosen, and what the look is of.
    #[cfg(test)]
    pub fn made(&self) -> [usize; 3] {
        self.made.get()
    }
}

impl Deref for KeptParts {
    type Target = Parts;

    fn deref(&self) -> &Parts {
        &self.parts
    }
}

impl DerefMut for KeptParts {
    fn deref_mut(&mut self) -> &mut Parts {
        self.rows.take();
        self.said.take();
        self.looked.take();
        &mut self.parts
    }
}
