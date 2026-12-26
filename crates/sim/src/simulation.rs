//! State of a match and the step that advances it.

use std::collections::VecDeque;

use fixed::types::I32F32;

use crate::checksum::checksum;
use crate::map::{Cell, Map};
use crate::path::find_path;
use crate::random::Random;
use crate::units::{Side, UnitKind, UnitRules};

pub const STEPS_PER_SECOND: u32 = 20;

/// Further searches wait for the next step, so that orders to a large group do not hold up the game.
pub const PATH_SEARCHES_PER_STEP: usize = 8;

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

    pub fn cell(self) -> Cell {
        Cell {
            x: self.x.to_num(),
            y: self.y.to_num(),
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
    pub side: Side,
    pub kind: UnitKind,
    pub position: Position,
    /// Cells that the unit still has to pass, the next one first.
    path: VecDeque<Cell>,
}

impl Unit {
    pub fn is_moving(&self) -> bool {
        !self.path.is_empty()
    }

    /// Moves along the path by a distance in cells.
    fn drive(&mut self, mut distance: I32F32) {
        while let Some(&next) = self.path.front() {
            let target = Position::centre_of(next);
            let (dx, dy) = (target.x - self.position.x, target.y - self.position.y);
            let to_target = length(dx, dy);
            if to_target > distance {
                self.position.x += dx * distance / to_target;
                self.position.y += dy * distance / to_target;
                return;
            }
            self.position = target;
            self.path.pop_front();
            // Without the rest, units would lose time at every cell.
            distance -= to_target;
        }
    }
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
    /// Units that wait for a path to a cell, in the order of their commands.
    path_requests: VecDeque<(UnitId, Cell)>,
}

#[derive(Clone, Debug)]
pub struct Simulation {
    map: Map,
    rules: UnitRules,
    state: State,
}

impl Simulation {
    /// Places the start units of the map and numbers them in this order, starting at 0.
    pub fn new(map: Map, rules: UnitRules, seed: u64) -> Self {
        let units = (0..)
            .zip(map.start_units())
            .map(|(id, start)| Unit {
                id: UnitId(id),
                side: start.side,
                kind: start.unit,
                position: Position::centre_of(start.cell),
                path: VecDeque::new(),
            })
            .collect();
        Self {
            map,
            rules,
            state: State {
                step: 0,
                random: Random::new(seed),
                units,
                path_requests: VecDeque::new(),
            },
        }
    }

    /// Applies the commands in the given order and then advances the match by one step.
    pub fn advance(&mut self, commands: &[Command]) {
        for command in commands {
            self.apply(*command);
        }
        self.search_paths();
        for unit in &mut self.state.units {
            unit.drive(self.rules.values(unit.kind).speed_cells_per_step());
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
                if !self.state.units.iter().any(|u| u.id == unit) {
                    return;
                }
                let requests = &mut self.state.path_requests;
                // A new command to a waiting unit keeps its place in the queue.
                match requests.iter_mut().find(|(waiting, _)| *waiting == unit) {
                    Some((_, goal)) => *goal = to,
                    None => requests.push_back((unit, to)),
                }
            }
        }
    }

    fn search_paths(&mut self) {
        for _ in 0..PATH_SEARCHES_PER_STEP {
            let Some((id, goal)) = self.state.path_requests.pop_front() else {
                return;
            };
            let Some(unit) = self.state.units.iter_mut().find(|unit| unit.id == id) else {
                continue;
            };
            // A moving unit first reaches the next cell, because paths lead from centre to centre.
            unit.path.truncate(1);
            let start = unit.path.front().copied();
            let start = start.unwrap_or(unit.position.cell());
            unit.path
                .extend(find_path(&self.map, unit.kind, start, goal));
        }
    }

    /// Number of steps since the start of the match.
    pub fn step(&self) -> u32 {
        self.state.step
    }

    pub fn units(&self) -> &[Unit] {
        &self.state.units
    }

    /// Checksum of everything that changes during a match. The map and the unit rules are not part of it.
    pub fn checksum(&self) -> u64 {
        checksum(&self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Cell = Cell { x: 1, y: 1 };

    /// The unit with the number 0 moves two cells per second, the one with the number 1 half as fast.
    fn simulation() -> Simulation {
        let map = Map::from_ron(
            r#"(
                terrain: ["........", "........", "........", "........", "........", "........"],
                units: [
                    (side: Blue, unit: Spitzmaus, cell: (1, 1)),
                    (side: Red, unit: Hamster, cell: (1, 2)),
                ],
            )"#,
        )
        .unwrap();
        let rules = UnitRules::from_ron(
            "(
                hamster: (speed_cells_per_minute: 60),
                wehrpflichtiger: (speed_cells_per_minute: 1),
                raketentrupp: (speed_cells_per_minute: 1),
                spitzmaus: (speed_cells_per_minute: 120),
                vielfrass: (speed_cells_per_minute: 1),
            )",
        )
        .unwrap();
        Simulation::new(map, rules, 1)
    }

    fn move_to(x: u16, y: u16) -> Command {
        Command::Move {
            unit: UnitId(0),
            to: Cell { x, y },
        }
    }

    #[test]
    fn unit_covers_the_same_distance_in_every_direction() {
        for (x, y, dx, dy) in [(5, 5, "0.0707107", "0.0707107"), (6, 1, "0.1", "0")] {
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
        // Three diagonal cells and a straight one are 5.24 cells. At 0.1 cells per step, they take 53 steps.
        for _ in 1..52 {
            simulation.advance(&[]);
        }
        assert!(simulation.units()[0].is_moving());
        simulation.advance(&[]);

        let unit = &simulation.units()[0];
        assert_eq!(unit.position, Position::centre_of(Cell { x: 4, y: 5 }));
        assert!(!unit.is_moving());
    }

    #[test]
    fn turns_off_at_the_next_cell_after_a_new_command() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(6, 1)]);
        simulation.advance(&[move_to(2, 4)]);
        for _ in 2..15 {
            simulation.advance(&[]);
        }

        // One cell to the east and half a cell to the south.
        let position = simulation.units()[0].position;
        let tolerance = I32F32::lit("0.000001");
        assert!((position.x - I32F32::lit("2.5")).abs() < tolerance);
        assert!((position.y - I32F32::lit("2")).abs() < tolerance);
    }

    #[test]
    fn searches_only_a_limited_number_of_paths_per_step() {
        const UNITS: u16 = 10;
        let row = ".".repeat(UNITS.into());
        let units: String = (0..UNITS)
            .map(|x| format!("(side: Blue, unit: Spitzmaus, cell: ({x}, 0)),"))
            .collect();
        let map = Map::from_ron(&format!(
            "(terrain: [{row:?}, {row:?}, {row:?}], units: [{units}])"
        ))
        .unwrap();
        let mut simulation = Simulation::new(map, simulation().rules, 1);
        let commands: Vec<_> = (0..UNITS)
            .map(|x| Command::Move {
                unit: UnitId(x.into()),
                to: Cell { x, y: 2 },
            })
            .collect();
        let moving = |simulation: &Simulation| {
            let units = simulation.units().iter();
            units.filter(|unit| unit.is_moving()).count()
        };

        simulation.advance(&commands);
        assert_eq!(moving(&simulation), PATH_SEARCHES_PER_STEP);
        simulation.advance(&[]);
        assert_eq!(moving(&simulation), usize::from(UNITS));
    }

    #[test]
    fn last_command_to_a_unit_wins() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(4, 5), move_to(1, 4)]);

        assert_eq!(
            simulation.units()[0].path.back(),
            Some(&Cell { x: 1, y: 4 })
        );
    }

    #[test]
    fn ignores_unknown_units_and_targets_outside_the_map() {
        let mut simulation = simulation();
        let unknown_unit = Command::Move {
            unit: UnitId(2),
            to: Cell { x: 4, y: 5 },
        };
        simulation.advance(&[unknown_unit, move_to(8, 0), move_to(0, 6)]);

        assert!(!simulation.units().iter().any(Unit::is_moving));
    }

    #[test]
    fn each_type_moves_at_its_own_speed() {
        let mut simulation = simulation();
        let slow_move = Command::Move {
            unit: UnitId(1),
            to: Cell { x: 6, y: 2 },
        };
        simulation.advance(&[move_to(6, 1), slow_move]);

        let [fast, slow] = [0, 1].map(|i| simulation.units()[i].position.x - I32F32::lit("1.5"));
        let tolerance = I32F32::lit("0.000001");
        assert!((fast - I32F32::lit("0.1")).abs() < tolerance);
        assert!((slow - I32F32::lit("0.05")).abs() < tolerance);
    }

    #[test]
    fn every_type_starts_at_its_cell_of_the_first_map() {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap();
        let start_units = map.start_units().to_vec();
        let simulation = Simulation::new(map, rules, 1);

        assert_eq!(simulation.units().len(), start_units.len());
        for (unit, start) in simulation.units().iter().zip(&start_units) {
            assert_eq!((unit.side, unit.kind), (start.side, start.unit));
            assert_eq!(unit.position, Position::centre_of(start.cell));
        }
        for kind in [
            UnitKind::Hamster,
            UnitKind::Wehrpflichtiger,
            UnitKind::Raketentrupp,
            UnitKind::Spitzmaus,
            UnitKind::Vielfrass,
        ] {
            assert!(
                start_units.iter().any(|start| start.unit == kind),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn length_does_not_overflow_on_the_largest_map() {
        let side = I32F32::from(128_u16);
        let diagonal = length(side, -side);
        assert!((diagonal - I32F32::lit("181.019336")).abs() < I32F32::lit("0.000001"));
    }
}
