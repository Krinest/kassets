//! What the panel says of the look of what is chosen, or of the whole model: all that goes through its
//! pieces, which are many in an assembly. It is found once, and found again when what it is made from is
//! another one: the pieces, or what they look like.

use std::rc::Rc;

use kassets_core::changes::{LayerId, Tint};

use crate::window::parts::{KeptParts, Looked, Material};
use crate::window::trials::{SeenAs, Stack, Trials, Values, Wearing};

/// A material of the look, with its colour as it is now.
pub type Coloured = (Material, Option<Tint>);

/// What the rest is made from.
type Basis = (Rc<Looked>, Option<SeenAs>);

/// What the controls show of the material, or of one of its layers.
type Shown = (Option<LayerId>, Option<Values>, Option<Wearing>);

#[derive(Default)]
pub struct KeptLook {
    /// It is held, so that nothing else is ever taken for it.
    of: Option<Basis>,
    stack: Option<Stack>,
    values: Option<Shown>,
    materials: Option<Rc<[Coloured]>>,
    /// How many times one of the three was found.
    #[cfg(test)]
    pub found: usize,
}

impl KeptLook {
    /// Forgets all when it is made from something else.
    fn follow(&mut self, parts: &KeptParts, trials: &Trials) -> Rc<Looked> {
        let (looked, seen) = (parts.looked().clone(), trials.seen_as());
        let is_it = |(of, was): &Basis| Rc::ptr_eq(of, &looked) && *was == seen;
        if !self.of.as_ref().is_some_and(is_it) {
            *self = Self {
                of: Some((looked.clone(), seen)),
                #[cfg(test)]
                found: self.found,
                ..Self::default()
            };
        }
        looked
    }

    /// See [`Trials::stack`].
    pub fn stack(&mut self, parts: &KeptParts, trials: &Trials) -> &Stack {
        let looked = self.follow(parts, trials);
        self.stack.get_or_insert_with(|| {
            #[cfg(test)]
            {
                self.found += 1;
            }
            trials.stack(&looked.targets, &looked.pieces)
        })
    }

    /// See [`Trials::values`] and [`Trials::wearing`].
    pub fn values(
        &mut self,
        (parts, trials): (&KeptParts, &Trials),
        on: Option<LayerId>,
    ) -> (Option<Values>, Option<Wearing>) {
        let looked = self.follow(parts, trials);
        let known = self.values.take().filter(|(of, ..)| *of == on);
        let known = known.unwrap_or_else(|| {
            #[cfg(test)]
            {
                self.found += 1;
            }
            let pieces = &looked.pieces;
            (on, trials.values(pieces, on), trials.wearing(pieces, on))
        });
        let (_, values, wearing) = self.values.insert(known);
        (*values, wearing.clone())
    }

    /// See [`Parts::worn`](crate::window::parts::Parts::worn).
    pub fn materials(&mut self, parts: &KeptParts, trials: &Trials) -> Rc<[Coloured]> {
        self.follow(parts, trials);
        let materials = self.materials.get_or_insert_with(|| {
            #[cfg(test)]
            {
                self.found += 1;
            }
            let coloured = |material: Material| {
                let values = trials.values(&material.pieces, None);
                (material, values.map(|values| values.tint.value))
            };
            parts.worn().into_iter().map(coloured).collect()
        });
        materials.clone()
    }
}
