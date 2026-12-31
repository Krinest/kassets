//! The settings of a script, as a variant or a trial says them: names and values. What the script
//! says of them, their limits among others, is not known here.

/// How many are held: a script has no more.
pub const MOST_CHOICES: usize = 1_000;

/// The bytes of a name, and of a word: a script has none longer.
const LONGEST: usize = 100;

/// The value of a setting.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Number(f64),
    Switch(bool),
    Word(String),
}

impl Given {
    /// Without the digits that nobody chose: a slider gives 0.449999988, and 0.45 was meant. For
    /// what a hand gives, never for what a file says.
    pub fn tidy(self) -> Self {
        match self {
            Self::Number(number) => Self::Number(tidy(number)),
            other => other,
        }
    }

    /// Whether a file can say it, for a setting that a script can have.
    pub(super) fn can_be_kept(&self) -> bool {
        match self {
            Self::Number(number) => number.is_finite(),
            Self::Switch(_) => true,
            Self::Word(word) => {
                (1..=LONGEST).contains(&word.len()) && !word.contains(char::is_control)
            }
        }
    }
}

fn tidy(number: f64) -> f64 {
    if number.fract() == 0.0 {
        // One zero, not two.
        return number + 0.0;
    }
    // A number that went through 32 bits holds seven digits, the last one wrong.
    let is_short = f64::from(number as f32) == number;
    let digits = if is_short { 5 } else { 11 };
    let written = format!("{number:.digits$e}");
    written.parse().unwrap_or(number)
}

/// Whether a script can have a setting of this name.
pub(super) fn is_name(name: &str) -> bool {
    let known = |c: char| c.is_ascii_alphanumeric() || c == '_';
    (1..=LONGEST).contains(&name.len())
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(known)
}

/// The settings that are not as the script says, in the order they are written. Two that say the
/// same in another order are equal.
#[derive(Clone, Debug, Default)]
pub struct Choices(Vec<(String, Given)>);

impl PartialEq for Choices {
    fn eq(&self, other: &Self) -> bool {
        let has = |(name, value): &(String, Given)| other.get(name) == Some(value);
        self.0 == other.0 || (self.0.len() == other.0.len() && self.0.iter().all(has))
    }
}

/// No number that is not one is held.
impl Eq for Choices {}

impl Choices {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn get(&self, name: &str) -> Option<&Given> {
        let mut all = self.0.iter();
        all.find(|(it, _)| it == name).map(|(_, value)| value)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Given)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value))
    }

    /// Gives a setting this value, or takes it away for the script to say it. A new one goes after
    /// those that come before it in `order`, the names of the script: the others do not move. What
    /// no script can have is left out.
    pub fn put(&mut self, name: &str, value: Option<Given>, order: &[&str]) {
        let at = self.0.iter().position(|(it, _)| it == name);
        let Some(value) = value else {
            if let Some(at) = at {
                self.0.remove(at);
            }
            return;
        };
        if !is_name(name) || !value.can_be_kept() {
            return;
        }
        if let Some(at) = at {
            self.0[at].1 = value;
        } else if self.0.len() < MOST_CHOICES {
            let at = self.place_of(name, order);
            self.0.insert(at, (name.to_owned(), value));
        }
    }

    /// Takes out those that have the names of these, and gives them back as they were here.
    pub(super) fn take_out(&mut self, of: &Self) -> Self {
        let (out, stay) = self
            .0
            .drain(..)
            .partition(|(name, _)| of.get(name).is_some());
        self.0 = stay;
        Self(out)
    }

    fn place_of(&self, name: &str, order: &[&str]) -> usize {
        let Some(rank) = order.iter().position(|it| *it == name) else {
            return self.0.len();
        };
        let is_in = |names: &[&str], it: &(String, Given)| names.contains(&it.0.as_str());
        let before = self.0.iter().rposition(|it| is_in(&order[..rank], it));
        let after = || self.0.iter().position(|it| is_in(&order[rank..], it));
        before
            .map(|at| at + 1)
            .or_else(after)
            .unwrap_or(self.0.len())
    }

    /// By name, whatever the order they are written in.
    pub(super) fn sorted(&self) -> Self {
        let mut all = self.0.clone();
        all.sort_by(|(a, _), (b, _)| a.cmp(b));
        Self(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_the_one_that_was_meant() {
        for (given, wanted) in [
            (f64::from(0.45_f32), 0.45),
            (f64::from(0.7_f32 + 0.1_f32), 0.8),
            (0.1 + 0.2, 0.3),
            (0.45, 0.45),
            (0.123_456_789, 0.123_456_789),
            (123_456_789.0, 123_456_789.0),
            (-12.5, -12.5),
        ] {
            assert_eq!(tidy(given), wanted, "{given}");
        }
        assert!(tidy(-0.0).is_sign_positive());
    }
}
