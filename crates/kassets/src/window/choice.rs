//! What is chosen in a list: one model, or several. A plain value, which knows the models by their
//! numbers and nothing of a window.

use std::collections::HashSet;

use gpui_kit::Modifiers;

/// How a model is chosen, by the mouse or by the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// In place of what was chosen.
    Alone,
    /// With what was chosen, or taken out of it.
    Also,
    /// With all those between it and the one the choice starts from.
    UpTo,
}

impl How {
    pub fn held(keys: Modifiers) -> Self {
        if keys.shift {
            Self::UpTo
        } else if keys.control {
            Self::Also
        } else {
            Self::Alone
        }
    }
}

#[derive(Clone, Default)]
pub struct Choice {
    /// The one the keys are on. It is always one of those chosen.
    on: Option<usize>,
    all: HashSet<usize>,
    /// Where a choice made with Shift starts from.
    from: Option<usize>,
}

impl Choice {
    pub fn on(&self) -> Option<usize> {
        self.on
    }

    pub fn count(&self) -> usize {
        self.all.len()
    }

    pub fn has(&self, one: usize) -> bool {
        self.all.contains(&one)
    }

    pub fn numbers(&self) -> impl Iterator<Item = usize> + '_ {
        self.all.iter().copied()
    }

    /// `sight` gives those of the list, in its order: the others are left out of several.
    pub fn choose(&mut self, one: usize, how: How, sight: impl FnOnce() -> Vec<usize>) {
        match how {
            How::Alone => self.alone(one),
            How::Also => {
                let sight = sight();
                self.all = in_order(&sight, &self.all).collect();
                if self.all.len() > 1 && self.all.remove(&one) {
                    if self.on == Some(one) {
                        self.on = self.nearest(one, &sight);
                    }
                } else {
                    self.all.insert(one);
                    self.on = Some(one);
                }
                self.from = self.on;
            }
            How::UpTo => {
                let sight = sight();
                let at = |number: usize| sight.iter().position(|one| *one == number);
                let Some(to) = at(one) else { return };
                let from = self.from.and_then(at).unwrap_or(to);
                let between = &sight[from.min(to)..=from.max(to)];
                self.all = between.iter().copied().collect();
                self.from = Some(sight[from]);
                self.on = Some(one);
            }
        }
    }

    fn alone(&mut self, one: usize) {
        self.all = HashSet::from([one]);
        self.on = Some(one);
        self.from = Some(one);
    }

    pub fn choose_all(&mut self, sight: &[usize]) {
        if !sight.is_empty() {
            self.all = sight.iter().copied().collect();
            self.stay_in(sight);
        }
    }

    /// Comes back to the one the keys are on.
    pub fn choose_one(&mut self) {
        if let Some(on) = self.on {
            self.alone(on);
        }
    }

    /// Of several, only those in sight stay chosen. When none is, the one the keys are on is alone
    /// again, as one that is no longer found is.
    pub fn keep(&mut self, sight: &[usize]) {
        let left: Vec<usize> = in_order(sight, &self.all).collect();
        if left.is_empty() {
            return self.choose_one();
        }
        self.all = left.iter().copied().collect();
        self.stay_in(&left);
    }

    /// The keys stay where they are when it is one of these, else go to the first.
    fn stay_in(&mut self, these: &[usize]) {
        if !self.on.is_some_and(|on| self.has(on)) {
            self.on = these.first().copied();
        }
        if !self.from.is_some_and(|from| self.has(from)) {
            self.from = self.on;
        }
    }

    /// The chosen one that is the closest to where `one` is.
    fn nearest(&self, one: usize, sight: &[usize]) -> Option<usize> {
        let at = sight.iter().position(|number| *number == one)?;
        let chosen = sight.iter().enumerate().filter(|(_, one)| self.has(**one));
        let nearest = chosen.min_by_key(|(index, _)| index.abs_diff(at));
        nearest.map(|(_, one)| *one)
    }
}

fn in_order<'a>(sight: &'a [usize], all: &'a HashSet<usize>) -> impl Iterator<Item = usize> + 'a {
    sight.iter().copied().filter(move |one| all.contains(one))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers are not in the order of the list.
    const SIGHT: [usize; 6] = [4, 2, 5, 0, 3, 1];

    fn choose(choice: &mut Choice, one: usize, how: How) {
        choice.choose(one, how, || SIGHT.to_vec());
    }

    /// In the order of the list, then the one the keys are on.
    fn said(choice: &Choice) -> (Vec<usize>, Option<usize>) {
        let all = in_order(&SIGHT, &choice.all).collect();
        (all, choice.on())
    }

    #[test]
    fn ctrl_adds_one_or_takes_it_out() {
        let mut choice = Choice::default();
        choose(&mut choice, 4, How::Also);
        assert_eq!(said(&choice), (vec![4], Some(4)));
        choose(&mut choice, 0, How::Also);
        choose(&mut choice, 1, How::Also);
        assert_eq!(said(&choice), (vec![4, 0, 1], Some(1)));
        // Another than the one the keys are on, which does not move.
        choose(&mut choice, 4, How::Also);
        assert_eq!(said(&choice), (vec![0, 1], Some(1)));
        choose(&mut choice, 2, How::Also);
        choose(&mut choice, 2, How::Also);
        assert_eq!(said(&choice), (vec![0, 1], Some(0)));
        // There is always one.
        choose(&mut choice, 1, How::Also);
        choose(&mut choice, 0, How::Also);
        assert_eq!(said(&choice), (vec![0], Some(0)));
        choose(&mut choice, 5, How::Alone);
        assert_eq!(said(&choice), (vec![5], Some(5)));
    }

    #[test]
    fn shift_goes_from_where_the_choice_started() {
        let mut choice = Choice::default();
        choose(&mut choice, 5, How::Alone);
        choose(&mut choice, 3, How::UpTo);
        assert_eq!(said(&choice), (vec![5, 0, 3], Some(3)));
        choose(&mut choice, 0, How::UpTo);
        assert_eq!(said(&choice), (vec![5, 0], Some(0)));
        choose(&mut choice, 4, How::UpTo);
        assert_eq!(said(&choice), (vec![4, 2, 5], Some(4)));
        choice.choose_one();
        assert_eq!(said(&choice), (vec![4], Some(4)));
        choice.choose_all(&SIGHT);
        assert_eq!(said(&choice), (SIGHT.to_vec(), Some(4)));
    }

    #[test]
    fn what_is_out_of_sight_is_left_out() {
        let mut choice = Choice::default();
        choose(&mut choice, 2, How::Alone);
        choose(&mut choice, 3, How::UpTo);
        assert_eq!(said(&choice), (vec![2, 5, 0, 3], Some(3)));
        choice.keep(&[3, 1, 5]);
        assert_eq!(said(&choice), (vec![5, 3], Some(3)));
        // The one the keys are on goes: they are on another one.
        choice.keep(&[5, 1]);
        assert_eq!(said(&choice), (vec![5], Some(5)));

        choice.choose_all(&SIGHT);
        choice.keep(&[]);
        assert_eq!(said(&choice), (vec![5], Some(5)));
        // That one is hidden: it is not in what is chosen next.
        choice.choose(1, How::Also, || vec![3, 1]);
        assert_eq!(said(&choice), (vec![1], Some(1)));
        choice.choose(4, How::Alone, Vec::new);
        choice.choose(3, How::UpTo, || vec![1, 3]);
        assert_eq!(said(&choice), (vec![3], Some(3)));
    }
}
