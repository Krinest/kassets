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

/// A row of the list, whichever others come and go: a model by its number, and the object it is folded
/// under, by its own. A model that several objects place has a row under each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct At {
    pub number: usize,
    /// None for a row of the first level.
    pub under: Option<usize>,
}

impl At {
    /// The row of a model that is folded under no other.
    pub fn top(number: usize) -> Self {
        Self {
            number,
            under: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct Choice {
    /// The row the keys are on. Its model is always one of those chosen.
    on: Option<At>,
    /// The models, each once whatever the rows it has: it is chosen in all of them.
    all: HashSet<usize>,
    /// Where a choice made with Shift starts from.
    from: Option<At>,
}

impl Choice {
    /// The model the keys are on.
    pub fn on(&self) -> Option<usize> {
        self.on.map(|row| row.number)
    }

    /// The row they are on, which may not be in the list any more.
    pub fn row(&self) -> Option<At> {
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

    /// `sight` gives the rows of the list, in its order: the others are left out of several.
    pub fn choose(&mut self, one: At, how: How, sight: impl FnOnce() -> Vec<At>) {
        match how {
            How::Alone => self.alone(one),
            How::Also => {
                let sight = sight();
                self.all = in_order(&sight, &self.all).map(|row| row.number).collect();
                if self.all.len() > 1 && self.all.remove(&one.number) {
                    if self.on() == Some(one.number) {
                        self.on = self.nearest(one, &sight);
                    }
                } else {
                    self.all.insert(one.number);
                    self.on = Some(one);
                }
                self.from = self.on;
            }
            How::UpTo => {
                let sight = sight();
                let Some(to) = place(one, &sight) else { return };
                let from = self.from.and_then(|from| place(from, &sight));
                let from = from.unwrap_or(to);
                let between = &sight[from.min(to)..=from.max(to)];
                self.all = between.iter().map(|row| row.number).collect();
                self.from = Some(sight[from]);
                self.on = Some(one);
            }
        }
    }

    fn alone(&mut self, one: At) {
        self.all = HashSet::from([one.number]);
        self.on = Some(one);
        self.from = Some(one);
    }

    pub fn choose_all(&mut self, sight: &[At]) {
        if !sight.is_empty() {
            self.all = sight.iter().map(|row| row.number).collect();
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
    pub fn keep(&mut self, sight: &[At]) {
        let left: Vec<At> = in_order(sight, &self.all).collect();
        if left.is_empty() {
            return self.choose_one();
        }
        self.all = left.iter().map(|row| row.number).collect();
        self.stay_in(&left);
    }

    /// The keys stay where they are when they are on one of these models, else go to the first.
    fn stay_in(&mut self, these: &[At]) {
        if !self.on.is_some_and(|on| self.has(on.number)) {
            self.on = these.first().copied();
        }
        if !self.from.is_some_and(|from| self.has(from.number)) {
            self.from = self.on;
        }
    }

    /// The chosen one that is the closest to where `one` is.
    fn nearest(&self, one: At, sight: &[At]) -> Option<At> {
        let at = place(one, sight)?;
        let chosen = sight.iter().enumerate();
        let chosen = chosen.filter(|(_, row)| self.has(row.number));
        let nearest = chosen.min_by_key(|(index, _)| index.abs_diff(at));
        nearest.map(|(_, row)| *row)
    }
}

/// Where a row is, or else the first one of its model: the object it was under may be folded.
fn place(row: At, sight: &[At]) -> Option<usize> {
    let same = sight.iter().position(|one| *one == row);
    same.or_else(|| sight.iter().position(|one| one.number == row.number))
}

fn in_order<'a>(sight: &'a [At], all: &'a HashSet<usize>) -> impl Iterator<Item = At> + 'a {
    let chosen = move |row: &At| all.contains(&row.number);
    sight.iter().copied().filter(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers are not in the order of the list.
    const SIGHT: [usize; 6] = [4, 2, 5, 0, 3, 1];

    fn rows(numbers: &[usize]) -> Vec<At> {
        numbers.iter().copied().map(At::top).collect()
    }

    fn choose(choice: &mut Choice, one: usize, how: How) {
        choice.choose(At::top(one), how, || rows(&SIGHT));
    }

    /// In the order of the list, then the one the keys are on.
    fn said(choice: &Choice) -> (Vec<usize>, Option<usize>) {
        let sight = rows(&SIGHT);
        let all = in_order(&sight, &choice.all).map(|row| row.number);
        (all.collect(), choice.on())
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
        choice.choose_all(&rows(&SIGHT));
        assert_eq!(said(&choice), (SIGHT.to_vec(), Some(4)));
    }

    #[test]
    fn what_is_out_of_sight_is_left_out() {
        let mut choice = Choice::default();
        choose(&mut choice, 2, How::Alone);
        choose(&mut choice, 3, How::UpTo);
        assert_eq!(said(&choice), (vec![2, 5, 0, 3], Some(3)));
        choice.keep(&rows(&[3, 1, 5]));
        assert_eq!(said(&choice), (vec![5, 3], Some(3)));
        // The one the keys are on goes: they are on another one.
        choice.keep(&rows(&[5, 1]));
        assert_eq!(said(&choice), (vec![5], Some(5)));

        choice.choose_all(&rows(&SIGHT));
        choice.keep(&[]);
        assert_eq!(said(&choice), (vec![5], Some(5)));
        // That one is hidden: it is not in what is chosen next.
        choice.choose(At::top(1), How::Also, || rows(&[3, 1]));
        assert_eq!(said(&choice), (vec![1], Some(1)));
        choice.choose(At::top(4), How::Alone, Vec::new);
        choice.choose(At::top(3), How::UpTo, || rows(&[1, 3]));
        assert_eq!(said(&choice), (vec![3], Some(3)));
    }

    #[test]
    fn a_model_of_several_rows_is_chosen_once() {
        // Two objects, 0 and 1, which place 7 both.
        let under = |number, object| At {
            number,
            under: Some(object),
        };
        let sight = [
            At::top(0),
            under(7, 0),
            At::top(1),
            under(6, 1),
            under(7, 1),
        ];
        let mut choice = Choice::default();
        choice.choose(sight[4], How::Alone, Vec::new);
        assert_eq!((choice.row(), choice.count()), (Some(sight[4]), 1));
        // From the row the choice started on, and not from the first one of its model.
        choice.choose(sight[2], How::UpTo, || sight.to_vec());
        assert_eq!((choice.row(), choice.count()), (Some(sight[2]), 3));
        assert!([1, 6, 7].into_iter().all(|one| choice.has(one)));
        choice.choose_all(&sight);
        assert_eq!(choice.count(), 4);
        // It is taken out by any of its rows.
        choice.choose(sight[1], How::Also, || sight.to_vec());
        assert!(!choice.has(7));

        // The object of the row the keys are on is folded: they are on the other row of the model.
        choice.choose(sight[4], How::Alone, Vec::new);
        choice.choose(sight[0], How::UpTo, || sight[..3].to_vec());
        assert_eq!(choice.count(), 2);
    }
}
