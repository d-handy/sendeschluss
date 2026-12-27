//! Building types, their size and the RON format of their values.

use std::num::NonZeroU16;

use fixed::types::I32F32;
use ron::error::SpannedError;
use serde::Deserialize;

use crate::map::{Cell, StartBuilding, cells_from};
use crate::simulation::Position;
use crate::units::Side;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum BuildingKind {
    Kommandantur,
    Reaktor,
    Raffinerie,
    Kaserne,
    Instandsetzungswerk,
}

impl BuildingKind {
    /// Number of cells from west to east and from north to south.
    pub fn size(self) -> (u16, u16) {
        match self {
            Self::Kommandantur | Self::Instandsetzungswerk => (5, 3),
            Self::Reaktor => (3, 3),
            Self::Raffinerie => (4, 3),
            Self::Kaserne => (5, 2),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingValues {
    health: NonZeroU16,
}

impl BuildingValues {
    /// Health of an undamaged building.
    pub fn health(&self) -> u32 {
        self.health.get().into()
    }
}

/// The values of every building type. One field per type, so a file that lacks a type does not load.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingRules {
    kommandantur: BuildingValues,
    reaktor: BuildingValues,
    raffinerie: BuildingValues,
    kaserne: BuildingValues,
    instandsetzungswerk: BuildingValues,
}

impl BuildingRules {
    /// Parses the text of a building file.
    ///
    /// # Errors
    ///
    /// Returns the position of the mistake if the text is not valid RON, a type is missing or unknown, or a value is 0.
    pub fn from_ron(text: &str) -> Result<Self, SpannedError> {
        ron::from_str(text)
    }

    pub fn values(&self, kind: BuildingKind) -> &BuildingValues {
        match kind {
            BuildingKind::Kommandantur => &self.kommandantur,
            BuildingKind::Reaktor => &self.reaktor,
            BuildingKind::Raffinerie => &self.raffinerie,
            BuildingKind::Kaserne => &self.kaserne,
            BuildingKind::Instandsetzungswerk => &self.instandsetzungswerk,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BuildingId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Building {
    pub id: BuildingId,
    pub side: Side,
    pub kind: BuildingKind,
    /// The north-western cell.
    pub cell: Cell,
    pub health: u32,
}

impl Building {
    pub(crate) fn new(id: BuildingId, start: &StartBuilding, rules: &BuildingRules) -> Self {
        Self {
            id,
            side: start.side,
            kind: start.building,
            cell: start.cell,
            health: rules.values(start.building).health(),
        }
    }

    pub fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        cells_from(self.cell, self.kind.size())
    }

    /// The point on the edge of the building that is closest to a point outside.
    pub(crate) fn closest_point(&self, to: Position) -> Position {
        let (width, height) = self.kind.size();
        let closest = |to: I32F32, start: u16, length| {
            to.clamp(I32F32::from(start), I32F32::from(start + length))
        };
        Position {
            x: closest(to.x, self.cell.x, width),
            y: closest(to.y, self.cell.y, height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "(
        kommandantur: (health: 1),
        reaktor: (health: 2),
        raffinerie: (health: 3),
        kaserne: (health: 4),
        instandsetzungswerk: (health: 5),
    )";

    #[test]
    fn loads_the_health_of_every_type() {
        let rules = BuildingRules::from_ron(RULES).unwrap();
        for (kind, health) in [
            (BuildingKind::Kommandantur, 1),
            (BuildingKind::Reaktor, 2),
            (BuildingKind::Raffinerie, 3),
            (BuildingKind::Kaserne, 4),
            (BuildingKind::Instandsetzungswerk, 5),
        ] {
            assert_eq!(rules.values(kind).health(), health, "{kind:?}");
        }
    }

    #[test]
    fn rejects_missing_types_unknown_types_and_zeros() {
        let reaktor = "reaktor: (health: 2),";
        for (replacement, expected) in [
            ("", "reaktor"),
            ("reaktor: (health: 0),", "zero"),
            ("reaktor: (health: 2), bunker: (health: 1),", "bunker"),
        ] {
            let error = BuildingRules::from_ron(&RULES.replace(reaktor, replacement)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
