//! Shots and their damage.

use fixed::types::I32F32;

use crate::map::CELL_SIZE_METRES;
use crate::simulation::{Position, Unit, length};
use crate::units::{UnitRules, Weapon};

/// Lets every unit fire that has a target in range and a loaded weapon, and removes destroyed units.
///
/// All shots of a step hit at the same time. Otherwise, the order of the units would decide a duel.
pub(crate) fn fight(units: &mut Vec<Unit>, rules: &UnitRules) {
    let mut damage = vec![0; units.len()];
    for index in 0..units.len() {
        units[index].reload_steps = units[index].reload_steps.saturating_sub(1);
        let Some(target) = units[index].target else {
            continue;
        };
        let Some(target_index) = units.iter().position(|unit| unit.id == target) else {
            // The target has been destroyed.
            units[index].target = None;
            continue;
        };
        let (unit, target) = (&units[index], &units[target_index]);
        let Some(weapon) = rules.values(unit.kind).weapon() else {
            continue;
        };
        if unit.reload_steps > 0 || !is_in_range(weapon, unit.position, target.position) {
            continue;
        }
        damage[target_index] += rules.damage(weapon, rules.values(target.kind).armour());
        units[index].reload_steps = weapon.reload_steps.get();
    }
    for (unit, damage) in units.iter_mut().zip(damage) {
        unit.health = unit.health.saturating_sub(damage);
    }
    units.retain(|unit| unit.health > 0);
}

fn is_in_range(weapon: &Weapon, from: Position, to: Position) -> bool {
    let range = I32F32::from(weapon.range_metres.get()) / I32F32::from_num(CELL_SIZE_METRES);
    length(to.x - from.x, to.y - from.y) <= range
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Cell, Map};
    use crate::simulation::{Command, Simulation, UnitId};
    use crate::units::{Armour, Side, UnitKind};

    use UnitKind::{Hamster, Raketentrupp, Spitzmaus, Vielfrass, Wehrpflichtiger};

    fn rules() -> UnitRules {
        UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap()
    }

    /// A battle on open ground.
    fn battle(units: &[(Side, UnitKind, (u16, u16))]) -> Simulation {
        let units: String = units
            .iter()
            .map(|(side, kind, cell)| format!("(side: {side:?}, unit: {kind:?}, cell: {cell:?}),"))
            .collect();
        let rows = ["...................."; 10];
        let map = Map::from_ron(&format!("(terrain: {rows:?}, units: [{units}])")).unwrap();
        Simulation::new(map, rules(), 1)
    }

    fn attack(unit: u32, target: u32) -> Command {
        Command::Attack {
            unit: UnitId(unit),
            target: UnitId(target),
        }
    }

    fn move_to(unit: u32, to: (u16, u16)) -> Command {
        Command::Move {
            unit: UnitId(unit),
            to: to.into(),
        }
    }

    fn ids(simulation: &Simulation) -> Vec<u32> {
        simulation.units().iter().map(|unit| unit.id.0).collect()
    }

    /// The numbers of shots come from a separate calculation in Python.
    #[test]
    fn every_type_needs_the_expected_time_to_destroy_the_others() {
        let targets = [Wehrpflichtiger, Raketentrupp, Spitzmaus, Vielfrass, Hamster];
        for (kind, reload_steps, shots) in [
            (Wehrpflichtiger, 12, [6, 5, 40, 420, 600]),
            (Raketentrupp, 60, [5, 5, 3, 7, 10]),
            (Spitzmaus, 6, [6, 5, 32, 420, 600]),
            (Vielfrass, 50, [3, 2, 2, 6, 8]),
        ] {
            for (target, shots) in targets.into_iter().zip(shots) {
                let mut simulation =
                    battle(&[(Side::Blue, kind, (2, 2)), (Side::Red, target, (5, 2))]);
                simulation.advance(&[attack(0, 1)]);
                while simulation.units().len() == 2 {
                    assert!(simulation.step() < 10_000, "{kind:?} against {target:?}");
                    simulation.advance(&[]);
                }
                // The first shot falls in the first step.
                let expected = (shots - 1) * reload_steps + 1;
                assert_eq!(simulation.step(), expected, "{kind:?} against {target:?}");
                assert_eq!(ids(&simulation), [0]);
            }
        }
    }

    /// The strengths of the table in `docs/concept.md`.
    #[test]
    fn units_do_most_damage_to_what_they_are_strong_against() {
        use Armour::{Building, Heavy, Infantry, Light};

        let rules = rules();
        for (kind, strong_against, others) in [
            (
                Wehrpflichtiger,
                &[Infantry][..],
                &[Light, Heavy, Building][..],
            ),
            (Raketentrupp, &[Light, Heavy][..], &[Infantry, Building][..]),
            (Spitzmaus, &[Infantry][..], &[Light, Heavy, Building][..]),
            (Vielfrass, &[Light, Heavy, Building][..], &[Infantry][..]),
        ] {
            let weapon = rules.values(kind).weapon().unwrap();
            let damage = |armour: &Armour| rules.damage(weapon, *armour);
            let least = strong_against.iter().map(damage).min();
            let most = others.iter().map(damage).max();
            assert!(least > most, "{kind:?}: {least:?} and {most:?}");
        }
        for (kind, armour) in [
            (Wehrpflichtiger, Infantry),
            (Raketentrupp, Infantry),
            (Spitzmaus, Light),
            (Vielfrass, Heavy),
            (Hamster, Heavy),
        ] {
            assert_eq!(rules.values(kind).armour(), armour, "{kind:?}");
        }
    }

    #[test]
    fn equal_units_destroy_each_other_in_the_same_step() {
        let mut simulation = battle(&[
            (Side::Blue, Vielfrass, (2, 2)),
            (Side::Red, Vielfrass, (6, 2)),
        ]);
        simulation.advance(&[attack(0, 1), attack(1, 0)]);
        while simulation.units().len() == 2 {
            assert!(simulation.step() < 1000);
            simulation.advance(&[]);
        }
        assert!(simulation.units().is_empty());
    }

    #[test]
    fn weapons_reach_exactly_as_far_as_their_range() {
        // A rifle reaches 20 m, which are five cells.
        for (x, is_hit) in [(7, true), (8, false)] {
            let mut simulation = battle(&[
                (Side::Blue, Wehrpflichtiger, (2, 2)),
                (Side::Red, Wehrpflichtiger, (x, 2)),
            ]);
            simulation.advance(&[attack(0, 1)]);
            assert_eq!(simulation.units()[1].health < 60, is_hit, "{x}");
        }
    }

    #[test]
    fn units_attack_neither_their_own_side_nor_without_a_weapon() {
        let mut simulation = battle(&[
            (Side::Blue, Spitzmaus, (2, 2)),
            (Side::Blue, Wehrpflichtiger, (5, 2)),
            (Side::Red, Hamster, (2, 5)),
        ]);
        simulation.advance(&[attack(0, 1), attack(2, 0), attack(0, 9)]);
        simulation.advance(&[]);

        for (unit, health) in simulation.units().iter().zip([160, 60, 600]) {
            assert_eq!((unit.health, unit.target), (health, None), "{:?}", unit.id);
        }
    }

    #[test]
    fn new_orders_replace_the_last_one() {
        let mut simulation = battle(&[
            (Side::Blue, Spitzmaus, (2, 2)),
            (Side::Red, Hamster, (2, 5)),
        ]);
        simulation.advance(&[attack(0, 1)]);
        let health = simulation.units()[1].health;
        assert!(health < 600);

        simulation.advance(&[move_to(0, (12, 2))]);
        for _ in 0..20 {
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units()[1].health, health);

        // The unit stops in the next cell instead of driving on.
        simulation.advance(&[attack(0, 1)]);
        for _ in 0..20 {
            simulation.advance(&[]);
        }
        let unit = &simulation.units()[0];
        assert!(!unit.is_moving());
        assert!(unit.position.x < 7, "{}", unit.position.x);
        assert_eq!(unit.position, Position::centre_of(unit.position.cell()));
    }

    #[test]
    fn survivors_drive_through_the_cells_of_destroyed_units() {
        let mut simulation = battle(&[
            (Side::Blue, Vielfrass, (2, 2)),
            (Side::Red, Wehrpflichtiger, (6, 2)),
        ]);
        simulation.advance(&[attack(0, 1)]);
        while simulation.units().len() == 2 {
            assert!(simulation.step() < 1000);
            simulation.advance(&[]);
        }
        simulation.advance(&[move_to(0, (6, 2))]);
        while simulation.units()[0].is_moving() {
            assert!(simulation.step() < 1000);
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units()[0].position.cell(), Cell { x: 6, y: 2 });
    }
}
