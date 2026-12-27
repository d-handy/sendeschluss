//! Choice of targets, pursuit, shots and their damage.

use std::cmp::Reverse;
use std::collections::VecDeque;

use fixed::types::I32F32;

use crate::angle::Angle;
use crate::buildings::Building;
use crate::map::{CELL_SIZE_METRES, Map, Terrain};
use crate::simulation::{Order, Position, STEPS_PER_SECOND, Shot, Target, Unit, UnitId, length};
use crate::units::{Armour, UnitRules, Weapon};

/// Shortest time between two path searches of a unit that follows an enemy.
const CHASE_STEPS: u32 = STEPS_PER_SECOND;

/// An enemy as the unit sees it that attacks it.
#[derive(Clone, Copy)]
struct Enemy {
    target: Target,
    /// Place in the list of the units or of the buildings.
    index: usize,
    /// Where shots hit it. Of a building, this is the point closest to the unit.
    position: Position,
}

/// Lets units carry out their orders. This only decides where they drive, and [`fight`] lets them fire.
pub(crate) fn follow_orders(
    units: &mut [Unit],
    buildings: &[Building],
    rules: &UnitRules,
    path_requests: &mut VecDeque<UnitId>,
) {
    for index in 0..units.len() {
        match units[index].order {
            Some(Order::Attack(target)) => {
                let enemy = find_enemy(units, buildings, index, target);
                chase(&mut units[index], rules, enemy, path_requests);
            }
            Some(Order::AttackMove { to, is_halted }) => {
                let weapon = rules.values(units[index].kind).weapon();
                let is_enemy_near = weapon.is_some_and(|weapon| {
                    let mut enemies = enemies_in_range(units, buildings, index, weapon);
                    enemies.next().is_some()
                });
                let unit = &mut units[index];
                if is_enemy_near {
                    unit.stop();
                    unit.order = Some(Order::AttackMove {
                        to,
                        is_halted: true,
                    });
                } else if is_halted {
                    unit.head_for(to, path_requests);
                    unit.order = Some(Order::AttackMove {
                        to,
                        is_halted: false,
                    });
                } else if !unit.is_moving() {
                    unit.order = None;
                }
            }
            // `harvest` takes care of these.
            Some(Order::AwaitRefinery | Order::Harvest | Order::Unload) | None => {}
        }
    }
}

/// Sends a unit after the enemy that it has been ordered to destroy, and stops it in range.
fn chase(
    unit: &mut Unit,
    rules: &UnitRules,
    enemy: Option<Enemy>,
    path_requests: &mut VecDeque<UnitId>,
) {
    unit.steps_to_chase = unit.steps_to_chase.saturating_sub(1);
    let Some(enemy) = enemy else {
        unit.order = None;
        unit.stop();
        return;
    };
    let weapon = rules.values(unit.kind).weapon();
    if weapon.is_some_and(|weapon| is_in_range(weapon, unit.position, enemy.position)) {
        unit.stop();
        return;
    }
    // A unit that has come to rest too far away has no goal, so it tries again.
    let cell = enemy.position.cell();
    if unit.goal != Some(cell) && unit.steps_to_chase == 0 {
        unit.steps_to_chase = CHASE_STEPS;
        unit.head_for(cell, path_requests);
    }
}

/// Lets every unit aim, and fire if its weapon is loaded and points at a target in range. Removes destroyed units
/// and returns the shots. Destroyed buildings stay without health, because their cells have to be opened.
///
/// All shots of a step hit at the same time. Otherwise, the order of the units would decide a duel.
pub(crate) fn fight(
    map: &Map,
    units: &mut Vec<Unit>,
    buildings: &mut [Building],
    rules: &UnitRules,
) -> Vec<Shot> {
    let mut shots = Vec::new();
    let mut unit_damage = vec![0; units.len()];
    let mut building_damage = vec![0; buildings.len()];
    for index in 0..units.len() {
        let unit = &units[index];
        let Some(weapon) = rules.values(unit.kind).weapon() else {
            continue;
        };
        let enemy = choose_enemy(map, units, buildings, rules, index, weapon);
        let aim =
            enemy.map(|enemy| Angle::between(unit.position, enemy.position).unwrap_or(unit.course));
        let turret = unit
            .turret
            .zip(weapon.turret_turn_per_step())
            .map(|(turret, turn)| turret.turned_towards(aim.unwrap_or(unit.course), turn));
        // Units without a turret have to stand to aim.
        let is_aimed = turret.map_or(!unit.is_moving(), |turret| aim == Some(turret));
        let hit = enemy.filter(|enemy| {
            is_aimed && unit.reload_steps <= 1 && is_in_range(weapon, unit.position, enemy.position)
        });
        if let Some(enemy) = hit {
            let damage = match enemy.target {
                Target::Unit(_) => &mut unit_damage[enemy.index],
                Target::Building(_) => &mut building_damage[enemy.index],
            };
            *damage += damage_to(map, units, rules, weapon, enemy);
            shots.push(Shot {
                shooter: unit.id,
                target: enemy.target,
                weapon: weapon.kind,
            });
        }
        let reload_steps = if hit.is_some() {
            weapon.reload_steps.get()
        } else {
            unit.reload_steps.saturating_sub(1)
        };

        let unit = &mut units[index];
        unit.target = enemy.map(|enemy| enemy.target);
        unit.turret = turret;
        unit.reload_steps = reload_steps;
    }
    for (unit, damage) in units.iter_mut().zip(unit_damage) {
        unit.health = unit.health.saturating_sub(damage);
    }
    for (building, damage) in buildings.iter_mut().zip(building_damage) {
        building.health = building.health.saturating_sub(damage);
    }
    units.retain(|unit| unit.health > 0);
    shots
}

/// Damage of one shot to this enemy where it stands now.
fn damage_to(map: &Map, units: &[Unit], rules: &UnitRules, weapon: &Weapon, enemy: Enemy) -> u32 {
    match enemy.target {
        Target::Unit(_) => {
            let cell = enemy.position.cell();
            let is_covered = map.terrain(cell.x.into(), cell.y.into()) == Some(Terrain::Wood);
            let armour = rules.values(units[enemy.index].kind).armour();
            rules.damage(weapon, armour, is_covered)
        }
        Target::Building(_) => rules.damage(weapon, Armour::Building, false),
    }
}

/// Returns the enemy at which the unit aims. It keeps its target as long as that is in range, but turns from
/// a building to every unit that comes into range.
fn choose_enemy(
    map: &Map,
    units: &[Unit],
    buildings: &[Building],
    rules: &UnitRules,
    index: usize,
    weapon: &Weapon,
) -> Option<Enemy> {
    let unit = &units[index];
    if let Some(Order::Attack(target)) = unit.order {
        return find_enemy(units, buildings, index, target);
    }
    if unit.turret.is_none() && unit.is_moving() {
        return None;
    }
    enemies_in_range(units, buildings, index, weapon).min_by_key(|enemy| {
        let (from, to) = (unit.position, enemy.position);
        let (is_building, is_unarmed, id) = match enemy.target {
            Target::Unit(id) => {
                let kind = units[enemy.index].kind;
                (false, rules.values(kind).weapon().is_none(), id.0)
            }
            Target::Building(id) => (true, true, id.0),
        };
        (
            is_building,
            Some(enemy.target) != unit.target,
            is_unarmed,
            Reverse(damage_to(map, units, rules, weapon, *enemy)),
            length(to.x - from.x, to.y - from.y),
            id,
        )
    })
}

/// Enemies that the unit with this index can hit from its position.
fn enemies_in_range<'a>(
    units: &'a [Unit],
    buildings: &'a [Building],
    index: usize,
    weapon: &'a Weapon,
) -> impl Iterator<Item = Enemy> + 'a {
    let unit = &units[index];
    let hostile_units = units
        .iter()
        .enumerate()
        .filter(move |(_, other)| other.side != unit.side)
        .map(|(index, other)| Enemy::from_unit(index, other));
    let hostile_buildings = buildings
        .iter()
        .enumerate()
        .filter(move |(_, building)| building.side != unit.side)
        .map(move |(index, building)| Enemy::from_building(index, building, unit.position));
    hostile_units
        .chain(hostile_buildings)
        .filter(move |enemy| is_in_range(weapon, unit.position, enemy.position))
}

/// Finds a target for the unit with this index, or returns `None` if it no longer exists.
fn find_enemy(
    units: &[Unit],
    buildings: &[Building],
    index: usize,
    target: Target,
) -> Option<Enemy> {
    match target {
        Target::Unit(id) => {
            let place = units.iter().position(|unit| unit.id == id)?;
            Some(Enemy::from_unit(place, &units[place]))
        }
        Target::Building(id) => {
            let place = buildings.iter().position(|building| building.id == id)?;
            let from = units[index].position;
            Some(Enemy::from_building(place, &buildings[place], from))
        }
    }
}

impl Enemy {
    fn from_unit(index: usize, unit: &Unit) -> Self {
        Self {
            target: Target::Unit(unit.id),
            index,
            position: unit.position,
        }
    }

    /// `from` is the position of the unit that attacks.
    fn from_building(index: usize, building: &Building, from: Position) -> Self {
        Self {
            target: Target::Building(building.id),
            index,
            position: building.closest_point(from),
        }
    }
}

fn is_in_range(weapon: &Weapon, from: Position, to: Position) -> bool {
    let range = I32F32::from(weapon.range_metres.get()) / I32F32::from_num(CELL_SIZE_METRES);
    length(to.x - from.x, to.y - from.y) <= range
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::{BuildingId, BuildingKind};
    use crate::map::Cell;
    use crate::rules::{Rules, rules_of_the_game};
    use crate::simulation::{Command, Simulation};
    use crate::units::{Side, UnitKind, WeaponKind};

    use UnitKind::{Hamster, Raketentrupp, Spitzmaus, Vielfrass, Wehrpflichtiger};

    const RULES: &str = include_str!("../../../assets/rules/units.ron");

    fn rules() -> UnitRules {
        UnitRules::from_ron(RULES).unwrap()
    }

    /// A battle on open ground.
    fn battle(units: &[(Side, UnitKind, (u16, u16))]) -> Simulation {
        battle_with(rules(), units)
    }

    fn battle_with(rules: UnitRules, units: &[(Side, UnitKind, (u16, u16))]) -> Simulation {
        battle_on(&["...................."; 10], rules, units)
    }

    fn battle_on(
        rows: &[&str],
        rules: UnitRules,
        units: &[(Side, UnitKind, (u16, u16))],
    ) -> Simulation {
        battle_beside(rows, rules, units, &[])
    }

    /// A battle on open ground with buildings.
    fn siege(
        units: &[(Side, UnitKind, (u16, u16))],
        buildings: &[(Side, BuildingKind, (u16, u16))],
    ) -> Simulation {
        battle_beside(&["...................."; 10], rules(), units, buildings)
    }

    fn battle_beside(
        rows: &[&str],
        rules: UnitRules,
        units: &[(Side, UnitKind, (u16, u16))],
        buildings: &[(Side, BuildingKind, (u16, u16))],
    ) -> Simulation {
        let units: String = units
            .iter()
            .map(|(side, kind, cell)| format!("(side: {side:?}, unit: {kind:?}, cell: {cell:?}),"))
            .collect();
        let buildings: String = buildings
            .iter()
            .map(|(side, kind, cell)| {
                format!("(side: {side:?}, building: {kind:?}, cell: {cell:?}),")
            })
            .collect();
        let map = Map::from_ron(&format!(
            "(terrain: {rows:?}, units: [{units}], buildings: [{buildings}])"
        ))
        .unwrap();
        let rules = Rules {
            units: rules,
            ..rules_of_the_game()
        };
        Simulation::new(map, rules, 1)
    }

    fn attack(unit: u32, target: u32) -> Command {
        Command::Attack {
            unit: UnitId(unit),
            target: Target::Unit(UnitId(target)),
        }
    }

    fn move_to(unit: u32, to: (u16, u16)) -> Command {
        Command::Move {
            unit: UnitId(unit),
            to: to.into(),
        }
    }

    /// Rules in which the enemy has armour and health, but cannot shoot back.
    fn rules_with_unarmed(enemy: UnitKind) -> UnitRules {
        let field = format!("    {}: (", format!("{enemy:?}").to_lowercase());
        let start = RULES.find(&field).unwrap();
        let length = RULES[start..].find("\n    ),").unwrap();
        let (values, _) = RULES[start..start + length].split_once("weapon:").unwrap();
        let rest = &RULES[start + length..];
        UnitRules::from_ron(&format!("{}{values}weapon: None{rest}", &RULES[..start])).unwrap()
    }

    /// The numbers of shots come from a separate calculation in Python.
    #[test]
    fn every_type_destroys_the_others_in_the_expected_time_without_an_order() {
        let targets = [Wehrpflichtiger, Raketentrupp, Spitzmaus, Vielfrass, Hamster];
        for (kind, reload_steps, shots) in [
            (Wehrpflichtiger, 12, [6, 5, 40, 420, 600]),
            (Raketentrupp, 60, [5, 5, 3, 7, 10]),
            (Spitzmaus, 6, [6, 5, 32, 420, 600]),
            (Vielfrass, 50, [4, 4, 2, 6, 8]),
        ] {
            for (target, shots) in targets.into_iter().zip(shots) {
                // Equal units destroy each other at the same time, and the Hamster has no weapon anyway.
                let rules = if target == kind || target == Hamster {
                    rules()
                } else {
                    rules_with_unarmed(target)
                };
                let units = [(Side::Blue, kind, (2, 2)), (Side::Red, target, (5, 2))];
                let mut simulation = battle_with(rules, &units);
                while simulation.units().iter().any(|unit| unit.id == UnitId(1)) {
                    assert!(simulation.step() < 10_000, "{kind:?} against {target:?}");
                    simulation.advance(&[]);
                }
                // The first shot falls in the first step.
                let expected = (shots - 1) * reload_steps + 1;
                assert_eq!(simulation.step(), expected, "{kind:?} against {target:?}");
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
            let damage = |armour: &Armour| rules.damage(weapon, *armour, false);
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
    fn every_armed_vehicle_has_a_unit_that_beats_it() {
        for (winner, count, loser) in [(Raketentrupp, 2, Vielfrass), (Vielfrass, 1, Spitzmaus)] {
            let mut units = vec![(Side::Red, loser, (6, 3))];
            units.extend((0..count).map(|i| (Side::Blue, winner, (2, 2 + 2 * i))));
            let mut simulation = battle(&units);
            let is_undecided = |simulation: &Simulation| {
                let units = simulation.units();
                units.iter().any(|unit| unit.side != units[0].side)
            };
            while is_undecided(&simulation) {
                assert!(simulation.step() < 1000, "{winner:?}");
                simulation.advance(&[]);
            }
            let survivor = simulation.units().first().map(|unit| unit.side);
            assert_eq!(survivor, Some(Side::Blue), "{winner:?}");
        }
    }

    #[test]
    fn woods_halve_the_damage_to_the_soldiers_in_them() {
        for (row, expected) in [
            ("..........", [50, 50]),
            (".....T....", [50, 55]),
            ("..T.......", [55, 50]),
        ] {
            let units = [
                (Side::Blue, Wehrpflichtiger, (2, 0)),
                (Side::Red, Wehrpflichtiger, (5, 0)),
            ];
            let mut simulation = battle_on(&[row], rules(), &units);
            simulation.advance(&[]);
            let health: Vec<_> = simulation.units().iter().map(|unit| unit.health).collect();
            assert_eq!(health, expected, "{row}");
        }
    }

    #[test]
    fn units_prefer_soldiers_without_cover() {
        for (row, expected) in [("..........", 1), ("...T......", 2)] {
            let units = [
                (Side::Blue, Wehrpflichtiger, (1, 0)),
                (Side::Red, Wehrpflichtiger, (3, 0)),
                (Side::Red, Wehrpflichtiger, (5, 0)),
            ];
            let mut simulation = battle_on(&[row], rules(), &units);
            simulation.advance(&[]);
            let target = simulation.units()[0].target;
            assert_eq!(target, Some(Target::Unit(UnitId(expected))), "{row}");
        }
    }

    #[test]
    fn equal_units_destroy_each_other_in_the_same_step() {
        let mut simulation = battle(&[
            (Side::Blue, Vielfrass, (2, 2)),
            (Side::Red, Vielfrass, (6, 2)),
        ]);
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
            simulation.advance(&[]);
            assert_eq!(simulation.units()[1].health < 60, is_hit, "{x}");
        }
    }

    #[test]
    fn units_attack_neither_their_own_side_nor_without_a_weapon() {
        let mut simulation = battle(&[
            (Side::Blue, Spitzmaus, (2, 2)),
            (Side::Blue, Wehrpflichtiger, (5, 2)),
            (Side::Red, Hamster, (16, 8)),
        ]);
        simulation.advance(&[attack(0, 1), attack(2, 0), attack(0, 9)]);
        simulation.advance(&[]);

        for (unit, health) in simulation.units().iter().zip([160, 60, 600]) {
            assert_eq!((unit.health, unit.target), (health, None), "{:?}", unit.id);
            assert!(!unit.is_moving(), "{:?}", unit.id);
        }
    }

    #[test]
    fn units_prefer_armed_enemies_then_most_damage_then_the_closest() {
        for (kind, enemies, expected) in [
            (
                Vielfrass,
                &[
                    (Wehrpflichtiger, (7, 5)),
                    (Hamster, (5, 8)),
                    (Spitzmaus, (9, 8)),
                    (Spitzmaus, (9, 5)),
                ][..],
                4,
            ),
            (
                Wehrpflichtiger,
                &[(Vielfrass, (7, 5)), (Wehrpflichtiger, (9, 5))][..],
                2,
            ),
        ] {
            let mut units = vec![(Side::Blue, kind, (5, 5))];
            units.extend(enemies.iter().map(|(kind, cell)| (Side::Red, *kind, *cell)));
            let mut simulation = battle(&units);
            simulation.advance(&[]);
            assert_eq!(
                simulation.units()[0].target,
                Some(Target::Unit(UnitId(expected)))
            );
        }
    }

    #[test]
    fn unit_keeps_its_target_when_a_better_one_arrives() {
        let mut simulation = battle(&[
            (Side::Blue, Wehrpflichtiger, (2, 2)),
            (Side::Red, Hamster, (5, 2)),
            (Side::Red, Wehrpflichtiger, (8, 2)),
        ]);
        simulation.advance(&[move_to(2, (7, 2))]);
        while simulation.units()[2].is_moving() {
            assert!(simulation.step() < 100);
            simulation.advance(&[]);
        }
        simulation.advance(&[]);

        // The soldier is in range now, because it can hit the unit.
        assert!(simulation.units()[0].health < 60);
        assert_eq!(simulation.units()[0].target, Some(Target::Unit(UnitId(1))));
    }

    #[test]
    fn units_follow_an_enemy_only_after_an_order() {
        let units = [
            (Side::Blue, Vielfrass, (2, 2)),
            (Side::Red, Hamster, (15, 2)),
        ];
        let mut idle = battle(&units);
        for _ in 0..100 {
            idle.advance(&[]);
        }
        assert_eq!(
            idle.units()[0].position,
            Position::centre_of(Cell { x: 2, y: 2 })
        );

        // The enemy flees after the first hit. It arrives before the last one, so the unit has to follow it.
        let mut simulation = battle(&units);
        simulation.advance(&[attack(0, 1)]);
        while simulation.units()[1].health == 600 {
            assert!(simulation.step() < 1000);
            simulation.advance(&[]);
        }
        simulation.advance(&[move_to(1, (19, 9))]);
        while simulation.units().len() == 2 {
            assert!(simulation.step() < 2000);
            simulation.advance(&[]);
        }
        for _ in 0..40 {
            simulation.advance(&[]);
        }
        let unit = &simulation.units()[0];
        assert_eq!((unit.id, unit.order), (UnitId(0), None));
        assert!(!unit.is_moving());
    }

    #[test]
    fn simulation_reports_the_shots_of_the_last_step() {
        let mut simulation = battle(&[
            (Side::Blue, Raketentrupp, (2, 2)),
            (Side::Red, Hamster, (5, 2)),
        ]);
        let shot = Shot {
            shooter: UnitId(0),
            target: Target::Unit(UnitId(1)),
            weapon: WeaponKind::Rocket,
        };
        // The weapon needs 60 steps to reload.
        for step in 0..=60 {
            simulation.advance(&[]);
            let expected = if step % 60 == 0 {
                std::slice::from_ref(&shot)
            } else {
                &[]
            };
            assert_eq!(simulation.shots(), expected, "step {step}");
        }
    }

    #[test]
    fn turret_turns_before_the_first_shot() {
        let mut simulation = battle(&[
            (Side::Blue, Vielfrass, (10, 5)),
            (Side::Red, Hamster, (6, 5)),
        ]);
        // Blue looks east. At 120 degrees per second, half a turn takes 1.5 seconds. The last bit needs a step more.
        for _ in 0..30 {
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units()[1].health, 600);
        simulation.advance(&[]);
        assert_eq!(simulation.units()[1].health, 520);
    }

    #[test]
    fn only_units_with_a_turret_fire_while_they_drive() {
        for (kind, fires) in [(Vielfrass, true), (Spitzmaus, false)] {
            let mut simulation =
                battle(&[(Side::Blue, kind, (1, 5)), (Side::Red, Hamster, (9, 8))]);
            simulation.advance(&[move_to(0, (18, 5))]);
            // Up to here, both have come within range of the enemy.
            while simulation.units()[0].position.x < 10 {
                assert!(simulation.step() < 400);
                simulation.advance(&[]);
            }
            assert!(simulation.units()[0].is_moving());
            assert_eq!(simulation.units()[1].health < 600, fires, "{kind:?}");
        }
    }

    #[test]
    fn attack_order_replaces_a_move() {
        let mut simulation = battle(&[
            (Side::Blue, Spitzmaus, (2, 2)),
            (Side::Red, Hamster, (2, 5)),
        ]);
        simulation.advance(&[move_to(0, (12, 2))]);
        for _ in 0..20 {
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units()[1].health, 600);

        // The enemy is in range, so the unit stops in the next cell instead of driving on.
        simulation.advance(&[attack(0, 1)]);
        for _ in 0..20 {
            simulation.advance(&[]);
        }
        assert!(simulation.units()[1].health < 600);
        let unit = &simulation.units()[0];
        assert!(!unit.is_moving());
        assert!(unit.position.x < 7, "{}", unit.position.x);
        assert_eq!(unit.position, Position::centre_of(unit.position.cell()));
    }

    #[test]
    fn attack_move_halts_for_enemies_in_range_and_then_goes_on() {
        for kind in [Spitzmaus, Vielfrass] {
            let mut simulation = battle(&[
                (Side::Blue, kind, (1, 5)),
                (Side::Red, Wehrpflichtiger, (10, 5)),
            ]);
            let to = Cell { x: 18, y: 5 };
            simulation.advance(&[Command::AttackMove {
                unit: UnitId(0),
                to,
                group: UnitId(0),
            }]);
            while simulation.units().len() == 2 {
                assert!(simulation.step() < 500, "{kind:?}");
                simulation.advance(&[]);
            }
            // The longest range is 6.5 cells, and the unit drives on to the middle of the next cell.
            let unit = &simulation.units()[0];
            assert!(!unit.is_moving(), "{kind:?}");
            assert!(unit.position.x < 6, "{kind:?}: {}", unit.position.x);

            while simulation.units()[0].order.is_some() {
                assert!(simulation.step() < 1500, "{kind:?}");
                simulation.advance(&[]);
            }
            assert_eq!(simulation.units()[0].position, Position::centre_of(to));
        }
    }

    #[test]
    fn unarmed_units_do_not_halt_on_an_attack_move() {
        let mut simulation = battle(&[(Side::Blue, Hamster, (1, 5)), (Side::Red, Hamster, (9, 8))]);
        let to = Cell { x: 18, y: 5 };
        simulation.advance(&[Command::AttackMove {
            unit: UnitId(0),
            to,
            group: UnitId(0),
        }]);
        // 17 cells at 20 steps each
        for _ in 0..340 {
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units()[0].position, Position::centre_of(to));
    }

    #[test]
    fn stop_ends_every_order_in_the_next_cell() {
        let to = Cell { x: 16, y: 2 };
        let unit = UnitId(0);
        for command in [
            move_to(0, (16, 2)),
            attack(0, 1),
            Command::AttackMove {
                unit,
                to,
                group: unit,
            },
        ] {
            let mut simulation = battle(&[
                (Side::Blue, Spitzmaus, (2, 2)),
                (Side::Red, Hamster, (18, 2)),
            ]);
            simulation.advance(&[command]);
            // At 0.15 cells per step, the unit is still on its way to the first cell.
            for _ in 0..4 {
                simulation.advance(&[]);
            }
            simulation.advance(&[Command::Stop { unit }]);
            for _ in 0..20 {
                simulation.advance(&[]);
            }
            let next = Position::centre_of(Cell { x: 3, y: 2 });
            assert_eq!(simulation.units()[0].position, next, "{command:?}");
            assert!(!simulation.units()[0].is_moving(), "{command:?}");
        }
    }

    #[test]
    fn survivors_drive_through_the_cells_of_destroyed_units() {
        let mut simulation = battle(&[
            (Side::Blue, Vielfrass, (2, 2)),
            (Side::Red, Wehrpflichtiger, (6, 2)),
        ]);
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

    #[test]
    fn destroyed_building_opens_its_cells() {
        let run = || {
            let mut simulation = siege(
                &[(Side::Blue, Vielfrass, (2, 5))],
                &[(Side::Red, BuildingKind::Reaktor, (6, 4))],
            );
            let mut checksums = Vec::new();
            while !simulation.buildings().is_empty() {
                assert!(simulation.step() < 10_000);
                simulation.advance(&[]);
                checksums.push(simulation.checksum());
            }
            (simulation, checksums)
        };
        let (mut simulation, checksums) = run();
        assert_eq!(checksums, run().1);
        // The laser does 80 points of damage every 50 steps. The first shot falls in the first step.
        let values = rules_of_the_game().buildings;
        let health = values.values(BuildingKind::Reaktor).health();
        let shots = health.div_ceil(80);
        assert_eq!(simulation.step(), (shots - 1) * 50 + 1);

        let middle = Cell { x: 7, y: 5 };
        simulation.advance(&[move_to(0, (middle.x, middle.y))]);
        for _ in 0..200 {
            simulation.advance(&[]);
        }
        let unit = &simulation.units()[0];
        assert_eq!(
            (unit.position, unit.target),
            (Position::centre_of(middle), None)
        );
    }

    #[test]
    fn range_counts_to_the_closest_edge_of_a_building() {
        // A rifle reaches five cells. The soldier stands a quarter of a cell to the north-west of the centre.
        for (x, y, is_hit) in [(3, 5, true), (2, 5, false), (10, 0, true)] {
            let mut simulation = siege(
                &[(Side::Blue, Wehrpflichtiger, (x, y))],
                &[(Side::Red, BuildingKind::Kommandantur, (8, 5))],
            );
            let undamaged = simulation.buildings()[0].health;
            simulation.advance(&[]);
            let health = simulation.buildings()[0].health;
            assert_eq!(health < undamaged, is_hit, "({x}, {y})");
        }
    }

    #[test]
    fn units_turn_from_a_building_to_an_enemy_that_arrives() {
        let mut simulation = siege(
            &[
                (Side::Blue, Wehrpflichtiger, (3, 5)),
                (Side::Red, Hamster, (14, 1)),
            ],
            &[(Side::Red, BuildingKind::Kaserne, (8, 5))],
        );
        simulation.advance(&[move_to(1, (5, 2))]);
        let building = Target::Building(BuildingId(0));
        assert_eq!(simulation.units()[0].target, Some(building));

        while simulation.units()[0].target == Some(building) {
            assert!(simulation.step() < 400);
            simulation.advance(&[]);
        }
        let hamster = Target::Unit(UnitId(1));
        assert_eq!(simulation.units()[0].target, Some(hamster));
    }

    #[test]
    fn units_drive_to_a_building_and_destroy_it_after_an_order() {
        let order = |number| Command::Attack {
            unit: UnitId(0),
            target: Target::Building(BuildingId(number)),
        };
        let mut simulation = siege(
            &[(Side::Blue, Vielfrass, (1, 1))],
            &[
                (Side::Red, BuildingKind::Reaktor, (15, 5)),
                (Side::Blue, BuildingKind::Kaserne, (8, 8)),
            ],
        );
        // Neither its own building nor an unknown one
        for number in [1, 2] {
            simulation.advance(&[order(number)]);
            assert_eq!(simulation.units()[0].order, None, "{number}");
        }

        simulation.advance(&[order(0)]);
        while simulation.buildings().len() == 2 {
            assert!(simulation.step() < 3000);
            simulation.advance(&[]);
        }
        for _ in 0..40 {
            simulation.advance(&[]);
        }
        let unit = &simulation.units()[0];
        assert_eq!((unit.order, unit.is_moving()), (None, false));
        assert_eq!(simulation.buildings()[0].side, Side::Blue);
    }

    #[test]
    fn attack_move_destroys_buildings_on_its_way() {
        let mut simulation = siege(
            &[(Side::Blue, Vielfrass, (1, 1))],
            &[(Side::Red, BuildingKind::Reaktor, (8, 5))],
        );
        let to = Cell { x: 18, y: 1 };
        simulation.advance(&[Command::AttackMove {
            unit: UnitId(0),
            to,
            group: UnitId(0),
        }]);
        while simulation.units()[0].order.is_some() {
            assert!(simulation.step() < 3000);
            simulation.advance(&[]);
        }
        assert!(simulation.buildings().is_empty());
        assert_eq!(simulation.units()[0].position, Position::centre_of(to));
    }
}
