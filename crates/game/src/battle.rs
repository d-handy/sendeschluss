//! Runs the simulation of the current match.

use bevy::prelude::*;
use sim::map::{Cell, Map};
use sim::simulation::{Command, STEPS_PER_SECOND, Simulation, Unit, UnitId};
use sim::units::{Side, UnitRules};

use crate::main_menu::Screen;

const SEED: u64 = 1990;

/// Way of the tour to the east and south in cells. It leads around a rock and across the western bridge.
const TOUR: (u16, u16) = (14, 44);

pub struct BattlePlugin {
    pub map: Map,
    pub rules: UnitRules,
}

impl Plugin for BattlePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(f64::from(STEPS_PER_SECOND)))
            .insert_resource(Battle::new(self.map.clone(), self.rules.clone()))
            .add_systems(FixedUpdate, advance_battle.run_if(in_state(Screen::Battle)));
    }
}

#[derive(Resource)]
pub struct Battle {
    simulation: Simulation,
    /// Units of the player and their start cells, for the tour.
    tourists: Vec<(UnitId, Cell)>,
}

impl Battle {
    fn new(map: Map, rules: UnitRules) -> Self {
        let start_units = map.start_units().to_vec();
        let simulation = Simulation::new(map, rules, SEED);
        let tourists = simulation
            .units()
            .iter()
            .zip(start_units)
            .filter(|(unit, _)| unit.side == Side::Blue)
            .map(|(unit, start)| (unit.id, start.cell))
            .collect();
        Self {
            simulation,
            tourists,
        }
    }

    pub fn units(&self) -> &[Unit] {
        self.simulation.units()
    }

    /// Sends the units of the player across the bridge and back. Stands in for the orders of the player until #13.
    fn tour_commands(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        for unit in self.units().iter().filter(|unit| !unit.is_moving()) {
            let Some((_, start)) = self.tourists.iter().find(|(id, _)| *id == unit.id) else {
                continue;
            };
            let to = if unit.position.cell() == *start {
                Cell {
                    x: start.x + TOUR.0,
                    y: start.y + TOUR.1,
                }
            } else {
                *start
            };
            commands.push(Command::Move { unit: unit.id, to });
        }
        commands
    }
}

pub fn advance_battle(mut battle: ResMut<Battle>) {
    let commands = battle.tour_commands();
    battle.simulation.advance(&commands);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;

    use super::*;

    #[test]
    fn runs_20_steps_per_second_and_only_during_the_battle() {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<Screen>()
            .add_plugins(BattlePlugin { map, rules })
            // 100 pictures per second
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                10,
            )));
        let mut steps_in_one_second = |screen| {
            app.insert_resource(NextState::Pending(screen));
            app.update();
            let before = app.world().resource::<Battle>().simulation.step();
            for _ in 0..100 {
                app.update();
            }
            app.world().resource::<Battle>().simulation.step() - before
        };

        assert_eq!(steps_in_one_second(Screen::MainMenu), 0);
        assert_eq!(steps_in_one_second(Screen::Battle), 20);
        assert_eq!(steps_in_one_second(Screen::MainMenu), 0);
    }
}
