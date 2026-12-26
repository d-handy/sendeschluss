//! State of a match and the step that advances it.

use fixed::types::I32F32;

use crate::checksum::checksum;
use crate::map::Map;
use crate::random::Random;

pub const STEPS_PER_SECOND: u32 = 20;

/// Two cells per second. Applies to every unit until the unit types bring their own speed.
const SPEED_CELLS_PER_STEP: I32F32 = I32F32::lit("0.1");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub x: u16,
    pub y: u16,
}

/// A point on the map in cells. The centre of cell (0, 0) is (0.5, 0.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: I32F32,
    pub y: I32F32,
}

impl Position {
    fn centre_of(cell: Cell) -> Self {
        let half = I32F32::lit("0.5");
        Self {
            x: I32F32::from(cell.x) + half,
            y: I32F32::from(cell.y) + half,
        }
    }

    fn moved_towards(self, target: Self, step: I32F32) -> Self {
        let (dx, dy) = (target.x - self.x, target.y - self.y);
        let distance = length(dx, dy);
        if distance <= step {
            return target;
        }
        Self {
            x: self.x + dx * step / distance,
            y: self.y + dy * step / distance,
        }
    }
}

fn length(x: I32F32, y: I32F32) -> I32F32 {
    let square = |value: I32F32| i128::from(value.to_bits()).pow(2);
    // The root of a sum of squared bit patterns is again a bit pattern with 32 fractional bits.
    I32F32::from_bits((square(x) + square(y)).isqrt() as i64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Unit {
    pub id: UnitId,
    pub position: Position,
    pub target: Option<Position>,
}

/// The only way to influence a running match, for players and the computer opponent alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Move { unit: UnitId, to: Cell },
}

/// Everything that changes during a match. The checksum covers all of it.
#[derive(Clone, Debug, Hash)]
struct State {
    step: u32,
    random: Random,
    units: Vec<Unit>,
}

#[derive(Clone, Debug)]
pub struct Simulation {
    map: Map,
    state: State,
}

impl Simulation {
    /// Places one unit on each start cell and numbers them in this order, starting at 0.
    pub fn new(map: Map, seed: u64, start_cells: &[Cell]) -> Self {
        let units = (0..)
            .zip(start_cells)
            .map(|(id, cell)| Unit {
                id: UnitId(id),
                position: Position::centre_of(*cell),
                target: None,
            })
            .collect();
        Self {
            map,
            state: State {
                step: 0,
                random: Random::new(seed),
                units,
            },
        }
    }

    /// Applies the commands in the given order and then advances the match by one step.
    pub fn advance(&mut self, commands: &[Command]) {
        for command in commands {
            self.apply(*command);
        }
        for unit in &mut self.state.units {
            if let Some(target) = unit.target {
                unit.position = unit.position.moved_towards(target, SPEED_CELLS_PER_STEP);
                if unit.position == target {
                    unit.target = None;
                }
            }
        }
        self.state.step += 1;
    }

    /// Ignores commands to units that no longer exist, because a unit can die between the click and this step.
    fn apply(&mut self, command: Command) {
        match command {
            Command::Move { unit, to } => {
                if self.map.terrain(to.x.into(), to.y.into()).is_none() {
                    return;
                }
                if let Some(unit) = self.state.units.iter_mut().find(|u| u.id == unit) {
                    unit.target = Some(Position::centre_of(to));
                }
            }
        }
    }

    /// Number of steps since the start of the match.
    pub fn step(&self) -> u32 {
        self.state.step
    }

    pub fn units(&self) -> &[Unit] {
        &self.state.units
    }

    /// Checksum of everything that changes during a match. The map is not part of it.
    pub fn checksum(&self) -> u64 {
        checksum(&self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Cell = Cell { x: 1, y: 1 };

    fn simulation() -> Simulation {
        let map = Map::from_ron(
            r#"(terrain: ["........", "........", "........", "........", "........", "........"])"#,
        )
        .unwrap();
        Simulation::new(map, 1, &[START])
    }

    fn move_to(x: u16, y: u16) -> Command {
        Command::Move {
            unit: UnitId(0),
            to: Cell { x, y },
        }
    }

    #[test]
    fn unit_covers_the_same_distance_in_every_direction() {
        // A 3-4-5 triangle, so the exact position after one step is known.
        for (x, y, dx, dy) in [(4, 5, "0.06", "0.08"), (6, 1, "0.1", "0")] {
            let mut simulation = simulation();
            simulation.advance(&[move_to(x, y)]);

            let position = simulation.units()[0].position;
            let start = Position::centre_of(START);
            let tolerance = I32F32::lit("0.000001");
            assert!((position.x - start.x - I32F32::lit(dx)).abs() < tolerance);
            assert!((position.y - start.y - I32F32::lit(dy)).abs() < tolerance);
        }
    }

    #[test]
    fn unit_stops_exactly_at_its_target() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(4, 5)]);
        // Five cells at two cells per second take 50 steps. One more allows for rounding.
        for _ in 0..50 {
            simulation.advance(&[]);
        }

        let unit = &simulation.units()[0];
        assert_eq!(unit.position, Position::centre_of(Cell { x: 4, y: 5 }));
        assert_eq!(unit.target, None);
    }

    #[test]
    fn last_command_to_a_unit_wins() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(4, 5), move_to(1, 4)]);

        let target = Position::centre_of(Cell { x: 1, y: 4 });
        assert_eq!(simulation.units()[0].target, Some(target));
    }

    #[test]
    fn ignores_unknown_units_and_targets_outside_the_map() {
        let mut simulation = simulation();
        let unknown_unit = Command::Move {
            unit: UnitId(1),
            to: Cell { x: 4, y: 5 },
        };
        simulation.advance(&[unknown_unit, move_to(8, 0), move_to(0, 6)]);

        assert_eq!(simulation.units()[0].target, None);
    }

    #[test]
    fn length_does_not_overflow_on_the_largest_map() {
        let side = I32F32::from(128_u16);
        let diagonal = length(side, -side);
        assert!((diagonal - I32F32::lit("181.019336")).abs() < I32F32::lit("0.000001"));
    }
}
