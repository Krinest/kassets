//! The memory a model may take, counted before it is asked for.

use crate::report::{Problem, ReadErrorKind};

/// What is left of the memory a model may take.
pub struct Memory {
    pub left: u64,
}

impl Memory {
    pub fn take(&mut self, place: &str, count: usize, size: usize) -> Result<(), Problem> {
        let bytes = (count as u64).checked_mul(size as u64);
        match bytes.and_then(|bytes| self.left.checked_sub(bytes)) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(Problem::new(
                ReadErrorKind::TooLarge,
                place,
                "the model needs more memory than allowed",
            )),
        }
    }
}
