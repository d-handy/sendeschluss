//! Which cells the units take up.
//!
//! A cell holds four soldiers or one vehicle. Vehicles are larger than a cell, so all cells around them stay free.

use fixed::types::I32F32;

use crate::map::{Cell, Map};
use crate::simulation::{Position, Unit};
use crate::units::UnitKind;

const SOLDIERS_PER_CELL: u8 = 4;

/// Where a unit stands in a cell: soldiers in one of its quarters, vehicles in the centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Place {
    pub cell: Cell,
    quarter: Option<u8>,
}

impl Place {
    pub fn at_start(kind: UnitKind, cell: Cell) -> Self {
        Self {
            cell,
            quarter: (!kind.is_vehicle()).then_some(0),
        }
    }

    pub fn position(self) -> Position {
        let mut position = Position::centre_of(self.cell);
        if let Some(quarter) = self.quarter {
            let to_side = |is_far: bool| {
                if is_far {
                    I32F32::lit("0.25")
                } else {
                    I32F32::lit("-0.25")
                }
            };
            position.x += to_side(quarter & 1 != 0);
            position.y += to_side(quarter & 2 != 0);
        }
        position
    }
}

/// Whether two units in these cells are in each other's way. Soldiers are so only in the same cell.
pub(crate) fn are_close(a: (UnitKind, Cell), b: (UnitKind, Cell)) -> bool {
    let cells_apart = a.1.x.abs_diff(b.1.x).max(a.1.y.abs_diff(b.1.y));
    cells_apart <= clearance(a.0, b.0)
}

fn clearance(a: UnitKind, b: UnitKind) -> u16 {
    u16::from(a.is_vehicle() || b.is_vehicle())
}

/// Share of a cell that a unit needs, in soldiers.
fn space(kind: UnitKind) -> u8 {
    if kind.is_vehicle() {
        SOLDIERS_PER_CELL
    } else {
        1
    }
}

/// Finds a place in the cell for the unit with this index, or `None` if other units are in the way.
pub(crate) fn free_place(units: &[Unit], index: usize, cell: Cell) -> Option<Place> {
    let unit = &units[index];
    let others = units.iter().enumerate().filter(|(i, _)| *i != index);
    let others = others.map(|(_, other)| other);
    // Soldiers keep their quarter if they can. They would weave otherwise.
    find_place(others, unit.kind, unit.place.quarter, cell)
}

/// Finds a place in the cell for a unit that is not on the map yet, or `None` if other units are in the way.
pub(crate) fn new_place(units: &[Unit], kind: UnitKind, cell: Cell) -> Option<Place> {
    find_place(
        units.iter(),
        kind,
        Place::at_start(kind, cell).quarter,
        cell,
    )
}

/// `quarter` is the one that the unit prefers, or `None` for vehicles.
fn find_place<'a>(
    others: impl Iterator<Item = &'a Unit>,
    kind: UnitKind,
    quarter: Option<u8>,
    cell: Cell,
) -> Option<Place> {
    let mut used = space(kind);
    let mut is_taken = [false; SOLDIERS_PER_CELL as usize];
    for other in others {
        for place in other.places() {
            if !are_close((kind, cell), (other.kind, place.cell)) {
                continue;
            }
            used = used.saturating_add(space(other.kind));
            if let Some(quarter) = place.quarter {
                is_taken[usize::from(quarter)] = true;
            }
        }
    }
    if used > SOLDIERS_PER_CELL {
        return None;
    }
    let quarter = quarter.map(|own| {
        let mut quarters = std::iter::once(own).chain(0..SOLDIERS_PER_CELL);
        quarters
            .find(|quarter| !is_taken[usize::from(*quarter)])
            .expect("three other soldiers leave a quarter free")
    });
    Some(Place { cell, quarter })
}

/// Other units on the map, as a path search for one unit sees them. Driving units do not count, because they will have
/// left. The exception are slower units that the unit wants to overtake.
pub(crate) struct Obstacles {
    /// Type of the unit that searches.
    kind: UnitKind,
    /// Space that is taken up in each cell, in soldiers.
    standing: Vec<u8>,
    /// The same for units that wait or that are to be overtaken. They only make a cell unattractive.
    waiting: Vec<u8>,
    /// Space that may be taken up in a cell that the unit enters.
    allowed: u8,
}

impl Obstacles {
    pub fn none(map: &Map, kind: UnitKind) -> Self {
        let empty = vec![0; map.width() * map.height()];
        Self {
            kind,
            standing: empty.clone(),
            waiting: empty,
            allowed: SOLDIERS_PER_CELL - space(kind),
        }
    }

    pub fn for_unit(map: &Map, units: &[Unit], index: usize) -> Self {
        let unit = &units[index];
        let mut obstacles = Self::none(map, unit.kind);
        for (i, other) in units.iter().enumerate() {
            if i == index {
                continue;
            }
            let reach = clearance(unit.kind, other.kind).into();
            let space = space(other.kind);
            if !other.is_moving() || (other.is_waiting() && !unit.is_patient()) {
                obstacles.add_standing(map, other.kind, other.place.cell);
            } else if other.is_waiting() {
                fill(&mut obstacles.waiting, map, other.place.cell, reach, space);
            } else if unit.wants_to_overtake && other.pace < unit.pace {
                for cell in other.cells_ahead() {
                    fill(&mut obstacles.waiting, map, cell, reach, SOLDIERS_PER_CELL);
                }
            }
        }
        obstacles
    }

    /// Adds a unit of this type that stays in the cell.
    pub fn add_standing(&mut self, map: &Map, kind: UnitKind, cell: Cell) {
        let reach = clearance(self.kind, kind).into();
        fill(&mut self.standing, map, cell, reach, space(kind));
    }

    /// Whether the unit cannot enter the cell. Cells count row by row.
    pub fn is_blocked(&self, cell_index: usize) -> bool {
        self.standing[cell_index] > self.allowed
    }

    /// Whether the unit has to wait for others in this cell.
    pub fn is_delayed(&self, cell_index: usize) -> bool {
        self.standing[cell_index].saturating_add(self.waiting[cell_index]) > self.allowed
    }
}

/// Adds the space of a unit to all cells within its reach.
fn fill(layer: &mut [u8], map: &Map, centre: Cell, reach: usize, space: u8) {
    let (x, y) = (usize::from(centre.x), usize::from(centre.y));
    for y in y.saturating_sub(reach)..=(y + reach).min(map.height() - 1) {
        for x in x.saturating_sub(reach)..=(x + reach).min(map.width() - 1) {
            let taken = &mut layer[y * map.width() + x];
            *taken = taken.saturating_add(space);
        }
    }
}
