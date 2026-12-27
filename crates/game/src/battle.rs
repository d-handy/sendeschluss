//! Runs the simulation of the current match.

use std::time::{Duration, Instant};

use bevy::prelude::*;
#[cfg(test)]
use sim::buildings::BuildingRules;
#[cfg(test)]
use sim::flimmer::FlimmerRules;
use sim::map::{Cell, Map};
use sim::rules::Rules;
use sim::simulation::{Command, STEPS_PER_SECOND, Shot, Simulation, Target, Unit, UnitId};
use sim::units::Side;
#[cfg(test)]
use sim::units::UnitRules;

use crate::main_menu::Screen;

const SEED: u64 = 1990;

/// The side that the player commands.
pub const PLAYER: Side = Side::Blue;

pub struct BattlePlugin {
    pub map: Map,
    pub rules: Rules,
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
    /// Orders since the last step, from the player and from the map.
    orders: Vec<Command>,
    step_duration: Duration,
}

impl Battle {
    fn new(map: Map, rules: Rules) -> Self {
        Self {
            simulation: Simulation::new(map, rules, SEED),
            orders: Vec::new(),
            step_duration: Duration::ZERO,
        }
    }

    pub fn units(&self) -> &[Unit] {
        self.simulation.units()
    }

    /// Shots of the last step.
    pub fn shots(&self) -> &[Shot] {
        self.simulation.shots()
    }

    /// Time that the computer needed for the last step.
    pub fn step_duration(&self) -> Duration {
        self.step_duration
    }

    /// The cell at this point of the map, in cells, or `None` beyond the edge of the map.
    pub fn cell_at(&self, point: Vec2) -> Option<Cell> {
        let point = point.floor().as_ivec2();
        let cell = Cell {
            x: u16::try_from(point.x).ok()?,
            y: u16::try_from(point.y).ok()?,
        };
        let terrain = self.simulation.map().terrain(cell.x.into(), cell.y.into());
        terrain.map(|_| cell)
    }

    /// Sends the units to this cell and the cells around it.
    pub fn order_move(&mut self, units: &[UnitId], to: Cell) {
        self.orders.extend(self.simulation.group_move(units, to));
    }

    pub fn order_attack(&mut self, units: &[UnitId], target: UnitId) {
        let target = Target::Unit(target);
        let orders = units.iter().map(|&unit| Command::Attack { unit, target });
        self.orders.extend(orders);
    }

    /// Like [`Battle::order_move`], but the units attack the enemies on their way.
    pub fn order_attack_move(&mut self, units: &[UnitId], to: Cell) {
        self.orders
            .extend(self.simulation.group_attack_move(units, to));
    }

    pub fn order_stop(&mut self, units: &[UnitId]) {
        self.orders
            .extend(units.iter().map(|&unit| Command::Stop { unit }));
    }

    /// Whether at least one of the units has a weapon.
    pub fn has_armed(&self, units: &[UnitId]) -> bool {
        let rules = &self.simulation.rules().units;
        self.units()
            .iter()
            .any(|unit| units.contains(&unit.id) && rules.values(unit.kind).weapon().is_some())
    }

    /// Health of the unit without damage.
    pub fn full_health(&self, unit: &Unit) -> u32 {
        self.simulation.rules().units.values(unit.kind).health()
    }

    #[cfg(test)]
    pub fn take_orders(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.orders)
    }

    fn advance(&mut self) {
        let start = Instant::now();
        self.orders.extend(self.simulation.planned_attacks());
        self.simulation.advance(&self.orders);
        self.orders.clear();
        self.step_duration = start.elapsed();
    }
}

pub fn advance_battle(mut battle: ResMut<Battle>) {
    battle.advance();
}

/// The rules in `assets/rules`.
#[cfg(test)]
pub fn rules_of_the_game() -> Rules {
    Rules {
        units: UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap(),
        buildings: BuildingRules::from_ron(include_str!("../../../assets/rules/buildings.ron"))
            .unwrap(),
        flimmer: FlimmerRules::from_ron(include_str!("../../../assets/rules/flimmer.ron")).unwrap(),
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;

    use super::*;

    fn first_match() -> (Map, Rules) {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = rules_of_the_game();
        (map, rules)
    }

    #[test]
    fn next_step_carries_out_an_order_once() {
        let (map, rules) = first_match();
        let mut battle = Battle::new(map, rules);
        let unit = battle.units()[0].clone();
        let cell = unit.position.cell();
        battle.order_move(
            &[unit.id],
            Cell {
                x: cell.x + 2,
                y: cell.y,
            },
        );
        assert!(!battle.units()[0].is_moving());

        battle.advance();
        assert!(battle.units()[0].is_moving());
        assert!(battle.orders.is_empty());
    }

    #[test]
    fn enemies_attack_when_the_map_plans_it() {
        let map = Map::from_ron(include_str!("../../../assets/maps/testgefecht.ron")).unwrap();
        let (_, rules) = first_match();
        let first_attack = map.attacks()[0].clone();
        let mut battle = Battle::new(map, rules);
        let moving = |battle: &Battle| battle.units().iter().filter(|u| u.is_moving()).count();

        for _ in 0..u32::from(first_attack.after_seconds) * STEPS_PER_SECOND {
            battle.advance();
        }
        assert_eq!(moving(&battle), 0);
        battle.advance();
        assert_eq!(moving(&battle), first_attack.units.len());
    }

    #[test]
    fn finds_cells_only_on_the_map() {
        let (map, rules) = first_match();
        let battle = Battle::new(map, rules);
        for (point, cell) in [
            ((0.0, 0.9), Some((0, 0))),
            ((127.9, 3.5), Some((127, 3))),
            ((-0.1, 5.0), None),
            ((5.0, 128.0), None),
        ] {
            assert_eq!(battle.cell_at(point.into()), cell.map(Cell::from));
        }
    }

    #[test]
    fn runs_20_steps_per_second_and_only_during_the_battle() {
        let (map, rules) = first_match();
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
