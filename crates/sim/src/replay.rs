//! A match stored as its seed and commands.

use std::collections::BTreeMap;

use crate::simulation::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub seed: u64,
    commands: BTreeMap<u32, Vec<Command>>,
}

impl Replay {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            commands: BTreeMap::new(),
        }
    }

    /// Adds a command after all others of the same step.
    pub fn record(&mut self, step: u32, command: Command) {
        self.commands.entry(step).or_default().push(command);
    }

    /// Commands for one step in the order in which they were recorded.
    pub fn commands_at(&self, step: u32) -> &[Command] {
        self.commands.get(&step).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::BuildingKind;
    use crate::map::{Cell, Map};
    use crate::random::Random;
    use crate::rules::rules_of_the_game;
    use crate::simulation::{Simulation, Target, UnitId};
    use crate::units::Side;

    const MANOEVER: &str = include_str!("../../../assets/maps/manoever.ron");
    const TRAINING_GROUND: &str = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
    const STEPS: u32 = 1000;
    /// Number of units that `manoever.ron` places.
    const UNITS: u64 = 10;

    /// A command to a random unit in every fifth step. Some are attacks, attack moves and stops.
    fn example() -> Replay {
        let mut replay = Replay::new(1990);
        let mut random = Random::new(7);
        let mut below = |limit: u64| random.next_u64() % limit;
        for step in (0..STEPS).step_by(5) {
            let unit = UnitId(below(UNITS) as u32);
            let to = Cell {
                x: below(128) as u16,
                y: below(128) as u16,
            };
            let command = match step % 40 {
                5 => Command::AttackMove {
                    unit,
                    to,
                    group: unit,
                },
                15 => Command::Attack {
                    unit,
                    target: Target::Unit(UnitId(below(UNITS) as u32)),
                },
                25 => Command::Stop { unit },
                _ => Command::Move { unit, to },
            };
            replay.record(step, command);
        }
        replay
    }

    /// Checksum after each step.
    fn checksums(replay: &Replay) -> Vec<u64> {
        let map = Map::from_ron(MANOEVER).unwrap();
        let rules = rules_of_the_game();
        let mut simulation = Simulation::new(map, rules, replay.seed);
        assert_eq!(simulation.units().len() as u64, UNITS);
        (0..STEPS)
            .map(|step| {
                assert_eq!(simulation.step(), step);
                simulation.advance(replay.commands_at(step));
                simulation.checksum()
            })
            .collect()
    }

    #[test]
    fn same_commands_give_the_same_checksum_after_every_step() {
        assert_eq!(checksums(&example()), checksums(&example()));
    }

    #[test]
    fn same_battle_gives_the_same_checksum_after_every_step() {
        let fight = || {
            let map = Map::from_ron(TRAINING_GROUND).unwrap();
            let rules = rules_of_the_game();
            let mut simulation = Simulation::new(map, rules, 1990);
            let count = simulation.units().len();
            // Of every type, one unit attacks a target on the firing range, and one drives there.
            let commands: Vec<_> = (0..10)
                .map(|number| {
                    let unit = UnitId(number);
                    if number % 2 == 0 {
                        Command::Attack {
                            unit,
                            target: Target::Unit(UnitId(10 + number % 5)),
                        }
                    } else {
                        Command::AttackMove {
                            unit,
                            to: Cell { x: 14, y: 56 },
                            group: UnitId(1),
                        }
                    }
                })
                .collect();
            simulation.advance(&commands);
            let checksums: Vec<_> = (1..STEPS)
                .map(|_| {
                    simulation.advance(&[]);
                    simulation.checksum()
                })
                .collect();
            assert!(simulation.units().len() < count);
            checksums
        };
        assert_eq!(fight(), fight());
    }

    #[test]
    fn same_construction_gives_the_same_checksum_after_every_step() {
        let construct = || {
            let map = Map::from_ron(TRAINING_GROUND).unwrap();
            let mut simulation = Simulation::new(map, rules_of_the_game(), 1990);
            let count = simulation.buildings().len();
            let (side, building) = (Side::Blue, BuildingKind::Reaktor);
            let mut replay = Replay::new(1990);
            replay.record(0, Command::Construct { side, building });
            let cell = Cell { x: 33, y: 25 };
            let place = Command::Place {
                side,
                building,
                cell,
            };
            // The base starts with a shortage of power, so the Reaktor takes 600 steps.
            replay.record(650, place);
            let checksums: Vec<_> = (0..750)
                .map(|step| {
                    simulation.advance(replay.commands_at(step));
                    simulation.checksum()
                })
                .collect();
            assert_eq!(simulation.buildings().len(), count + 1);
            checksums
        };
        assert_eq!(construct(), construct());
    }

    #[test]
    fn checksums_differ_from_the_step_of_an_extra_command() {
        let mut changed = example();
        changed.record(
            501,
            Command::Move {
                unit: UnitId(0),
                to: Cell { x: 0, y: 0 },
            },
        );

        let (original, changed) = (checksums(&example()), checksums(&changed));
        assert_eq!(original[..501], changed[..501]);
        assert_ne!(original[501], changed[501]);
    }

    #[test]
    fn seed_changes_the_checksum() {
        let mut other_seed = example();
        other_seed.seed += 1;
        assert_ne!(checksums(&example())[0], checksums(&other_seed)[0]);
    }
}
