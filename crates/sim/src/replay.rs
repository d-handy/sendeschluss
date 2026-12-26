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
    use crate::map::{Cell, Map};
    use crate::random::Random;
    use crate::simulation::{Simulation, UnitId};
    use crate::units::UnitRules;

    const MANOEVER: &str = include_str!("../../../assets/maps/manoever.ron");
    const TRAINING_GROUND: &str = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
    const UNIT_RULES: &str = include_str!("../../../assets/rules/units.ron");
    const STEPS: u32 = 1000;
    /// Number of units that `manoever.ron` places.
    const UNITS: u64 = 10;

    /// A command to a random unit in every fifth step. Every fourth command is an attack.
    fn example() -> Replay {
        let mut replay = Replay::new(1990);
        let mut random = Random::new(7);
        let mut below = |limit: u64| random.next_u64() % limit;
        for step in (0..STEPS).step_by(5) {
            let unit = UnitId(below(UNITS) as u32);
            let command = if step % 20 == 15 {
                Command::Attack {
                    unit,
                    target: UnitId(below(UNITS) as u32),
                }
            } else {
                Command::Move {
                    unit,
                    to: Cell {
                        x: below(128) as u16,
                        y: below(128) as u16,
                    },
                }
            };
            replay.record(step, command);
        }
        replay
    }

    /// Checksum after each step.
    fn checksums(replay: &Replay) -> Vec<u64> {
        let map = Map::from_ron(MANOEVER).unwrap();
        let rules = UnitRules::from_ron(UNIT_RULES).unwrap();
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
            let rules = UnitRules::from_ron(UNIT_RULES).unwrap();
            let mut simulation = Simulation::new(map, rules, 1990);
            let count = simulation.units().len();
            // Each of the ten own units attacks one of the five targets on the firing range.
            let commands: Vec<_> = (0..10)
                .map(|unit| Command::Attack {
                    unit: UnitId(unit),
                    target: UnitId(10 + unit % 5),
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
