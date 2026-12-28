//! Building types, their size and the RON format of their values.

use std::cmp::Reverse;
use std::num::NonZeroU16;

use fixed::types::I32F32;
use ron::error::SpannedError;
use serde::Deserialize;

use crate::map::{Cell, StartBuilding, cells_from};
use crate::price::Price;
use crate::simulation::Position;
use crate::units::{Side, UnitKind};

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
pub struct ConstructionValues {
    /// In credits
    cost: NonZeroU16,
    /// Time from the order until the building is ready, if the credits last.
    seconds: NonZeroU16,
    /// The side needs a building of this type, and always a Kommandantur.
    needs: BuildingKind,
}

impl ConstructionValues {
    pub fn price(&self) -> Price {
        Price {
            cost: self.cost,
            seconds: self.seconds,
        }
    }

    pub fn needs(&self) -> BuildingKind {
        self.needs
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingValues {
    health: NonZeroU16,
    /// What the building supplies, or uses if it is negative.
    power: i16,
    /// `None` if nobody can construct the building.
    construction: Option<ConstructionValues>,
}

impl BuildingValues {
    /// Health of an undamaged building.
    pub fn health(&self) -> u32 {
        self.health.get().into()
    }

    /// What the building supplies, or uses if it is negative.
    pub fn power(&self) -> i16 {
        self.power
    }

    pub fn construction(&self) -> Option<&ConstructionValues> {
        self.construction.as_ref()
    }
}

/// The values of every building type. One field per type, so a file that lacks a type does not load.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingRules {
    /// Largest number of free cells between any cell of a new building and the closest building of its side.
    max_gap: NonZeroU16,
    /// Speed of the production while power is short, compared to the normal one.
    shortage_speed_percent: NonZeroU16,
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

    pub(crate) fn max_gap(&self) -> u16 {
        self.max_gap.get()
    }

    pub fn shortage_speed_percent(&self) -> u16 {
        self.shortage_speed_percent.get()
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

    /// Distance from the closest cell of the building in cells. Diagonal neighbours have the distance 1.
    pub(crate) fn distance_to(&self, cell: Cell) -> u16 {
        let (width, height) = self.kind.size();
        let distance =
            |to: u16, start: u16, length: u16| to.abs_diff(to.clamp(start, start + length - 1));
        distance(cell.x, self.cell.x, width).max(distance(cell.y, self.cell.y, height))
    }

    /// The cells beside the building in which a unit can come out, the best ones first. Units prefer the south, where
    /// the player sees them best. Some cells can lie outside the map.
    pub(crate) fn exits(&self, kind: UnitKind) -> Vec<Cell> {
        // Vehicles keep one cell away from buildings.
        let distance = if kind.is_vehicle() { 2 } else { 1 };
        let (width, height) = self.kind.size();
        let around = |start: u16, length| start.saturating_sub(distance)..start + length + distance;
        let mut cells: Vec<_> = around(self.cell.y, height)
            .flat_map(|y| around(self.cell.x, width).map(move |x| Cell { x, y }))
            .filter(|cell| self.distance_to(*cell) == distance)
            .collect();
        let middle = self.cell.x + width / 2;
        cells.sort_by_key(|cell| (Reverse(cell.y), cell.x.abs_diff(middle), cell.x));
        cells
    }

    /// The point on the edge of the building that is closest to a point outside.
    pub fn closest_point(&self, to: Position) -> Position {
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

/// Whether a building of this type stands on this side.
pub(crate) fn has(side: Side, kind: BuildingKind, buildings: &[Building]) -> bool {
    buildings
        .iter()
        .any(|building| building.side == side && building.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "(
        max_gap: 3,
        shortage_speed_percent: 50,
        kommandantur: (health: 1, power: 0, construction: None),
        reaktor: (health: 2, power: 6, construction: Some((cost: 9, seconds: 3, needs: Kommandantur))),
        raffinerie: (health: 3, power: 0, construction: None),
        kaserne: (health: 4, power: 0, construction: None),
        instandsetzungswerk: (health: 5, power: 0, construction: None),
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
    fn distance_counts_from_the_closest_cell() {
        let building = Building {
            id: BuildingId(0),
            side: Side::Blue,
            kind: BuildingKind::Raffinerie,
            cell: Cell { x: 3, y: 5 },
            health: 1,
        };
        // It covers the columns 3 to 6 and the rows 5 to 7.
        for (cell, distance) in [
            ((3, 5), 0),
            ((6, 7), 0),
            ((2, 4), 1),
            ((8, 6), 2),
            ((4, 10), 3),
            ((0, 6), 3),
        ] {
            assert_eq!(building.distance_to(cell.into()), distance, "{cell:?}");
        }
    }

    #[test]
    fn units_come_out_in_the_south_first_and_in_the_north_last() {
        let building = Building {
            id: BuildingId(0),
            side: Side::Blue,
            kind: BuildingKind::Kaserne,
            cell: Cell { x: 3, y: 4 },
            health: 1,
        };
        // It covers the columns 3 to 7 and the rows 4 and 5.
        for (kind, count, first, last) in [
            (UnitKind::Wehrpflichtiger, 18, (5, 6), (8, 3)),
            (UnitKind::Vielfrass, 26, (5, 7), (9, 2)),
        ] {
            let exits = building.exits(kind);
            assert_eq!(exits.len(), count, "{kind:?}");
            assert_eq!(exits[0], Cell::from(first), "{kind:?}");
            assert_eq!(exits[count - 1], Cell::from(last), "{kind:?}");
        }
    }

    #[test]
    fn rejects_missing_types_unknown_types_and_zeros() {
        for (part, replacement, expected) in [
            (
                "kaserne: (health: 4, power: 0, construction: None),",
                "",
                "kaserne",
            ),
            ("max_gap: 3", "max_gap: 0", "zero"),
            (
                "shortage_speed_percent: 50",
                "shortage_speed_percent: 0",
                "zero",
            ),
            ("power: 6, ", "", "power"),
            ("health: 2", "health: 0", "zero"),
            ("cost: 9", "cost: 0", "zero"),
            ("seconds: 3", "seconds: 0", "zero"),
            ("needs: Kommandantur", "needs: Bunker", "Bunker"),
            ("kaserne:", "bunker: (health: 1), kaserne:", "bunker"),
        ] {
            let error = BuildingRules::from_ron(&RULES.replace(part, replacement)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
