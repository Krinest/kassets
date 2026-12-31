//! What is tried on one piece of an assembly: other settings, and another variant of its model.

use std::mem;

use super::Choices;

/// What is tried on one piece, over what the assembly gave it. What is not said stays as the assembly says
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceTried {
    pub settings: Choices,
    pub variant: TriedVariant,
}

/// The variant that a piece is seen with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TriedVariant {
    /// The one that the assembly gave it, when it gave one: nothing is tried.
    #[default]
    AsPlaced,
    /// None: the model as its script writes it, whatever the assembly gave.
    Without,
    /// This one, by the name of its file without `.toml`.
    Named(String),
}

impl PieceTried {
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.variant == TriedVariant::AsPlaced
    }

    /// How many things are tried: each setting, and the variant.
    pub fn len(&self) -> usize {
        self.settings.len() + usize::from(self.variant != TriedVariant::AsPlaced)
    }

    /// Takes out what this one says too, by the names alone, and gives it back as it was here.
    pub(super) fn take_out(&mut self, of: &Self) -> Self {
        let is_said = of.variant != TriedVariant::AsPlaced;
        Self {
            settings: self.settings.take_out(&of.settings),
            variant: match is_said {
                true => mem::take(&mut self.variant),
                false => TriedVariant::AsPlaced,
            },
        }
    }

    /// Adds what is not said here, and gives back what is said otherwise.
    pub(super) fn take(&mut self, given: Self) -> Self {
        let mut rest = Self::default();
        for (name, value) in given.settings.iter() {
            if self.settings.get(name).is_none() {
                self.settings.put(name, Some(value.clone()), &[]);
            }
            if self.settings.get(name) != Some(value) {
                rest.settings.put(name, Some(value.clone()), &[]);
            }
        }
        if self.variant == TriedVariant::AsPlaced {
            self.variant = given.variant;
        } else if self.variant != given.variant {
            rest.variant = given.variant;
        }
        rest
    }
}

impl From<Choices> for PieceTried {
    fn from(settings: Choices) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }
}

impl From<TriedVariant> for PieceTried {
    fn from(variant: TriedVariant) -> Self {
        Self {
            variant,
            ..Self::default()
        }
    }
}
