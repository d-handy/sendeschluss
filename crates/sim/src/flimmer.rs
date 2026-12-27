//! Flimmer that Hamsters harvest and the RON format of its values.
//!
//! Every cell of a field has an amount of its own. It grows back up to its limit but does not spread to other cells.

use std::num::NonZeroU16;

use ron::error::SpannedError;
use serde::Deserialize;

use crate::map::Cell;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlimmerRules {
    amount_per_cell: NonZeroU16,
    growth_steps: NonZeroU16,
    hamster_capacity: NonZeroU16,
    harvest_per_step: NonZeroU16,
    unload_per_step: NonZeroU16,
}

impl FlimmerRules {
    /// Parses the text of a Flimmer file.
    ///
    /// # Errors
    ///
    /// Returns the position of the mistake if the text is not valid RON, a value is missing or unknown, or a value is
    /// 0.
    pub fn from_ron(text: &str) -> Result<Self, SpannedError> {
        ron::from_str(text)
    }

    /// Amount in a cell that nobody has harvested.
    pub fn amount_per_cell(&self) -> u32 {
        self.amount_per_cell.get().into()
    }

    /// Steps in which a cell gains one unit.
    pub fn growth_steps(&self) -> u32 {
        self.growth_steps.get().into()
    }

    /// Largest load of a Hamster.
    pub fn hamster_capacity(&self) -> u32 {
        self.hamster_capacity.get().into()
    }

    /// Amount that a Hamster harvests in one step.
    pub fn harvest_per_step(&self) -> u32 {
        self.harvest_per_step.get().into()
    }

    /// Amount that a Hamster unloads in one step.
    pub fn unload_per_step(&self) -> u32 {
        self.unload_per_step.get().into()
    }
}

/// A cell of a Flimmer field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FlimmerCell {
    pub cell: Cell,
    pub amount: u32,
}

impl FlimmerCell {
    /// Takes at most the wanted amount and returns how much there was.
    pub fn harvest(&mut self, wanted: u32) -> u32 {
        let harvested = wanted.min(self.amount);
        self.amount -= harvested;
        harvested
    }
}

/// Lets all cells grow that are not full. `step` is the number of steps since the start of the match.
pub(crate) fn grow(cells: &mut [FlimmerCell], step: u32, rules: &FlimmerRules) {
    if !step.is_multiple_of(rules.growth_steps()) {
        return;
    }
    for cell in cells {
        cell.amount = (cell.amount + 1).min(rules.amount_per_cell());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Cell = Cell { x: 0, y: 0 };

    const RULES: &str = "(
        amount_per_cell: 10,
        growth_steps: 4,
        hamster_capacity: 20,
        harvest_per_step: 2,
        unload_per_step: 5,
    )";

    fn rules() -> FlimmerRules {
        FlimmerRules::from_ron(RULES).unwrap()
    }

    #[test]
    fn rejects_missing_values_unknown_values_and_zeros() {
        let growth = "growth_steps: 4,";
        for (replacement, expected) in [
            ("", "growth_steps"),
            ("growth_steps: 0,", "zero"),
            ("growth_steps: 4, colour: 1,", "colour"),
        ] {
            let error = FlimmerRules::from_ron(&RULES.replace(growth, replacement)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    #[test]
    fn harvest_takes_no_more_than_there_is() {
        let mut flimmer = FlimmerCell {
            cell: CELL,
            amount: 10,
        };
        assert_eq!(flimmer.harvest(7), 7);
        assert_eq!(flimmer.amount, 3);
        assert_eq!(flimmer.harvest(7), 3);
        assert_eq!(flimmer.harvest(7), 0);
        assert_eq!(flimmer.amount, 0);
    }

    #[test]
    fn cells_grow_at_the_set_pace_until_they_are_full() {
        let mut cells = [0, 9, 10].map(|amount| FlimmerCell { cell: CELL, amount });
        let mut amounts_after = |steps: std::ops::RangeInclusive<u32>| {
            for step in steps {
                grow(&mut cells, step, &rules());
            }
            cells.map(|cell| cell.amount)
        };
        assert_eq!(amounts_after(1..=3), [0, 9, 10]);
        assert_eq!(amounts_after(4..=4), [1, 10, 10]);
        assert_eq!(amounts_after(5..=100), [10, 10, 10]);
    }
}
