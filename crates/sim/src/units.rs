//! Unit types and the RON format of their values.

use std::num::NonZeroU16;

use fixed::types::I32F32;
use ron::error::SpannedError;
use serde::Deserialize;

use crate::simulation::STEPS_PER_SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum UnitKind {
    Hamster,
    Wehrpflichtiger,
    Raketentrupp,
    Spitzmaus,
    Vielfrass,
}

impl UnitKind {
    pub fn is_vehicle(self) -> bool {
        match self {
            Self::Hamster | Self::Spitzmaus | Self::Vielfrass => true,
            Self::Wehrpflichtiger | Self::Raketentrupp => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum Side {
    Blue,
    Red,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitValues {
    speed_cells_per_minute: NonZeroU16,
}

impl UnitValues {
    pub fn speed_cells_per_step(&self) -> I32F32 {
        I32F32::from(self.speed_cells_per_minute.get()) / I32F32::from_num(60 * STEPS_PER_SECOND)
    }
}

/// The values of every unit type. One field per type, so a file that lacks a type does not load.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRules {
    hamster: UnitValues,
    wehrpflichtiger: UnitValues,
    raketentrupp: UnitValues,
    spitzmaus: UnitValues,
    vielfrass: UnitValues,
}

impl UnitRules {
    /// Parses the text of a unit file.
    ///
    /// # Errors
    ///
    /// Returns the position of the mistake if the text is not valid RON, a type is missing or unknown, or a speed is 0.
    pub fn from_ron(text: &str) -> Result<Self, SpannedError> {
        ron::from_str(text)
    }

    pub fn values(&self, kind: UnitKind) -> &UnitValues {
        match kind {
            UnitKind::Hamster => &self.hamster,
            UnitKind::Wehrpflichtiger => &self.wehrpflichtiger,
            UnitKind::Raketentrupp => &self.raketentrupp,
            UnitKind::Spitzmaus => &self.spitzmaus,
            UnitKind::Vielfrass => &self.vielfrass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: &str = "(
    hamster: (speed_cells_per_minute: 1),
    wehrpflichtiger: (speed_cells_per_minute: 2),
    raketentrupp: (speed_cells_per_minute: 3),
    spitzmaus: (speed_cells_per_minute: 180),
    vielfrass: (speed_cells_per_minute: 5),
)";

    #[test]
    fn loads_the_speed_of_every_type() {
        let rules = UnitRules::from_ron(UNITS).unwrap();

        for (kind, cells_per_minute) in [
            (UnitKind::Hamster, 1),
            (UnitKind::Wehrpflichtiger, 2),
            (UnitKind::Raketentrupp, 3),
            (UnitKind::Spitzmaus, 180),
            (UnitKind::Vielfrass, 5),
        ] {
            let per_minute = rules.values(kind).speed_cells_per_step() * I32F32::from_num(1200);
            let error = (per_minute - I32F32::from_num(cells_per_minute)).abs();
            assert!(error < I32F32::lit("0.00001"), "{kind:?}: {per_minute}");
        }
    }

    #[test]
    fn rejects_missing_types_unknown_types_and_standstill() {
        let spitzmaus = "    spitzmaus: (speed_cells_per_minute: 180),\n";
        assert!(UNITS.contains(spitzmaus));

        for (replacement, expected) in [
            ("", "spitzmaus"),
            ("    spitzmaus: (speed_cells_per_minute: 0),\n", "zero"),
            (
                &format!("{spitzmaus}    maulwurf: (speed_cells_per_minute: 9),\n"),
                "maulwurf",
            ),
        ] {
            let error = UnitRules::from_ron(&UNITS.replace(spitzmaus, replacement)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
