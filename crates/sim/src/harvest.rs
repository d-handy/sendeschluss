//! Hamsters that harvest Flimmer and unload it at the refineries of their side.
//!
//! A Hamster harvests while it stands on a field, and unloads while it stands beside a refinery. In between, this only
//! decides where it drives next.

use std::collections::VecDeque;

use crate::buildings::{Building, BuildingId, BuildingKind};
use crate::flimmer::{FlimmerCell, FlimmerRules};
use crate::map::{Cell, Map};
use crate::occupancy::are_close;
use crate::path::find_closest;
use crate::simulation::{Order, STEPS_PER_SECOND, Unit, UnitId};
use crate::units::Side;

/// Shortest time between two searches of a Hamster for a field or a refinery.
const SEARCH_STEPS: u32 = STEPS_PER_SECOND;

/// Largest distance from a refinery at which a Hamster unloads, in cells. Vehicles keep one cell away from buildings,
/// so they cannot come any closer.
const UNLOADING_DISTANCE: u16 = 2;

/// Lets all Hamsters work that have not been sent elsewhere. Credits count per [`Side`].
pub(crate) fn harvest(
    map: &Map,
    units: &mut [Unit],
    buildings: &[Building],
    flimmer: &mut [FlimmerCell],
    rules: &FlimmerRules,
    credits: &mut [u32; 2],
    path_requests: &mut VecDeque<UnitId>,
) {
    for index in 0..units.len() {
        let unit = &mut units[index];
        let is_harvesting = match unit.order {
            Some(Order::AwaitRefinery) if refineries(buildings, unit.side).next().is_some() => {
                unit.order = Some(Order::Harvest);
                true
            }
            Some(Order::Harvest) => true,
            Some(Order::Unload) => false,
            _ => continue,
        };
        unit.steps_to_chase = unit.steps_to_chase.saturating_sub(1);
        if unit.is_moving() {
            continue;
        }
        let is_at_work = if is_harvesting {
            load(unit, flimmer, rules)
        } else {
            unload(unit, buildings, rules, credits)
        };
        if is_at_work || unit.steps_to_chase > 0 {
            continue;
        }
        unit.steps_to_chase = SEARCH_STEPS;
        let goal = if is_harvesting {
            // The Hamster forgets the field, so that it looks around itself next time if it cannot get there.
            let from = unit.field.take().unwrap_or(unit.place.cell);
            find_field(map, units, index, flimmer, rules, from)
        } else {
            find_dock(map, units, index, buildings, None)
        };
        if let Some(goal) = goal {
            units[index].head_for(goal, path_requests);
        }
    }
}

/// Harvests the cell on which the Hamster stands. Returns `false` if there is no Flimmer.
fn load(unit: &mut Unit, flimmer: &mut [FlimmerCell], rules: &FlimmerRules) -> bool {
    let cell = unit.place.cell;
    let Some(place) = find_flimmer(flimmer, cell) else {
        return false;
    };
    let room = rules.hamster_capacity().saturating_sub(unit.load);
    let harvested = flimmer[place].harvest(rules.harvest_per_step().min(room));
    if harvested == 0 {
        return false;
    }
    unit.load += harvested;
    unit.field = Some(cell);
    if unit.load >= rules.hamster_capacity() {
        unit.order = Some(Order::Unload);
        unit.steps_to_chase = 0;
    }
    true
}

/// Turns a part of the load into credits. Returns `false` if there is no refinery beside the Hamster.
fn unload(
    unit: &mut Unit,
    buildings: &[Building],
    rules: &FlimmerRules,
    credits: &mut [u32; 2],
) -> bool {
    let cell = unit.place.cell;
    if !refineries(buildings, unit.side).any(|refinery| is_dock(refinery, cell)) {
        return false;
    }
    let unloaded = rules.unload_per_step().min(unit.load);
    unit.load -= unloaded;
    credits[unit.side as usize] += unloaded;
    if unit.load == 0 {
        unit.order = Some(Order::Harvest);
        unit.steps_to_chase = 0;
    }
    true
}

/// Finds the cell with the shortest way from `from` that is worth harvesting and that no other unit takes up.
pub(crate) fn find_field(
    map: &Map,
    units: &[Unit],
    index: usize,
    flimmer: &[FlimmerCell],
    rules: &FlimmerRules,
    from: Cell,
) -> Option<Cell> {
    // Less than the harvest of a second is not worth the way. Hamsters would chase after every bit that grows back.
    let least = (rules.harvest_per_step() * STEPS_PER_SECOND).min(rules.amount_per_cell());
    let is_worthwhile = |field: &FlimmerCell| field.amount >= least;
    if !flimmer.iter().any(is_worthwhile) {
        return None;
    }
    find_closest(map, units[index].kind, from, |cell| {
        find_flimmer(flimmer, cell).is_some_and(|place| is_worthwhile(&flimmer[place]))
            && is_free(units, index, cell)
    })
}

/// Finds the cell with the shortest way at which the unit can unload, at this refinery or at any of its side.
pub(crate) fn find_dock(
    map: &Map,
    units: &[Unit],
    index: usize,
    buildings: &[Building],
    refinery: Option<BuildingId>,
) -> Option<Cell> {
    let unit = &units[index];
    let refineries: Vec<_> = refineries(buildings, unit.side)
        .filter(|building| refinery.is_none_or(|id| building.id == id))
        .collect();
    if refineries.is_empty() {
        return None;
    }
    find_closest(map, unit.kind, unit.place.cell, |cell| {
        refineries.iter().any(|refinery| is_dock(refinery, cell)) && is_free(units, index, cell)
    })
}

fn refineries(buildings: &[Building], side: Side) -> impl Iterator<Item = &Building> {
    buildings
        .iter()
        .filter(move |building| building.side == side && building.kind == BuildingKind::Raffinerie)
}

fn is_dock(refinery: &Building, cell: Cell) -> bool {
    refinery.distance_to(cell) <= UNLOADING_DISTANCE
}

/// Place of the cell in the list, which is ordered row by row.
fn find_flimmer(flimmer: &[FlimmerCell], cell: Cell) -> Option<usize> {
    flimmer
        .binary_search_by_key(&(cell.y, cell.x), |field| (field.cell.y, field.cell.x))
        .ok()
}

/// Whether no other unit stands there or is on its way there.
fn is_free(units: &[Unit], index: usize, cell: Cell) -> bool {
    let kind = units[index].kind;
    units.iter().enumerate().all(|(i, other)| {
        let taken = other.goal.unwrap_or(other.place.cell);
        i == index || !are_close((kind, cell), (other.kind, taken))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::rules_of_the_game;
    use crate::simulation::{Command, Simulation};

    const HAMSTER: UnitId = UnitId(0);
    const REFINERY: &str = "(side: Blue, building: Raffinerie, cell: (1, 3))";

    /// Blue Hamsters on a map with these buildings.
    fn simulation(rows: &[&str], hamsters: &[(u16, u16)], buildings: &str) -> Simulation {
        let units: String = hamsters
            .iter()
            .map(|cell| format!("(side: Blue, unit: Hamster, cell: {cell:?}),"))
            .collect();
        let map = Map::from_ron(&format!(
            "(terrain: {rows:?}, units: [{units}], buildings: [{buildings}])"
        ))
        .unwrap();
        Simulation::new(map, rules_of_the_game(), 1)
    }

    /// A field in the east of a map that has room for a refinery in the west.
    fn field_in_the_east() -> [&'static str; 9] {
        let ground = "....................";
        let field = "..............***...";
        [
            ground, ground, ground, field, field, field, ground, ground, ground,
        ]
    }

    fn capacity() -> u32 {
        rules_of_the_game().flimmer.hamster_capacity()
    }

    fn run_until(simulation: &mut Simulation, limit: u32, is_done: impl Fn(&Simulation) -> bool) {
        let end = simulation.step() + limit;
        while !is_done(simulation) {
            assert!(simulation.step() < end, "{:?}", simulation.units());
            simulation.advance(&[]);
        }
    }

    fn advance(simulation: &mut Simulation, steps: u32) {
        for _ in 0..steps {
            simulation.advance(&[]);
        }
    }

    #[test]
    fn hamster_harvests_unloads_and_returns_without_orders() {
        let mut simulation = simulation(&field_in_the_east(), &[(8, 4)], REFINERY);
        for delivery in 1..=3 {
            run_until(&mut simulation, 1500, |simulation| {
                simulation.units()[0].load == capacity()
            });
            assert_eq!(simulation.credits(Side::Blue), (delivery - 1) * capacity());
            run_until(&mut simulation, 1500, |simulation| {
                simulation.units()[0].load == 0
            });
            assert_eq!(simulation.credits(Side::Blue), delivery * capacity());
        }
        assert_eq!(simulation.credits(Side::Red), 0);
    }

    #[test]
    fn hamsters_share_a_field_and_a_refinery() {
        let mut simulation = simulation(&field_in_the_east(), &[(8, 2), (8, 6)], REFINERY);
        run_until(&mut simulation, 6000, |simulation| {
            simulation.credits(Side::Blue) >= 4 * capacity()
        });
    }

    #[test]
    fn hamster_waits_after_a_stop_until_it_is_sent_to_a_field() {
        let mut simulation = simulation(&field_in_the_east(), &[(8, 4)], REFINERY);
        for order in [
            Command::Stop { unit: HAMSTER },
            Command::Move {
                unit: HAMSTER,
                to: Cell { x: 8, y: 7 },
            },
        ] {
            simulation.advance(&[order]);
            advance(&mut simulation, 300);
            assert!(!simulation.units()[0].is_moving(), "{order:?}");
            assert_eq!(simulation.units()[0].load, 0, "{order:?}");
        }

        simulation.advance(&[Command::Harvest {
            unit: HAMSTER,
            cell: Cell { x: 15, y: 4 },
        }]);
        run_until(&mut simulation, 1500, |simulation| {
            simulation.credits(Side::Blue) == capacity()
        });
    }

    #[test]
    fn hamster_returns_to_the_field_to_which_it_was_sent() {
        let ground = "..............................";
        let fields = "..........***............***..";
        let rows = [
            ground, ground, ground, fields, fields, fields, ground, ground, ground,
        ];
        let mut simulation = simulation(&rows, &[(8, 7)], REFINERY);
        simulation.advance(&[Command::Harvest {
            unit: HAMSTER,
            cell: Cell { x: 26, y: 4 },
        }]);
        for _ in 0..2 {
            run_until(&mut simulation, 2500, |simulation| {
                simulation.units()[0].load == capacity()
            });
            assert!(simulation.units()[0].position.cell().x >= 25);
            run_until(&mut simulation, 2500, |simulation| {
                simulation.units()[0].load == 0
            });
        }
    }

    #[test]
    fn hamster_delivers_a_part_of_its_load_on_command() {
        let mut simulation = simulation(&field_in_the_east(), &[(8, 4)], REFINERY);
        run_until(&mut simulation, 1500, |simulation| {
            simulation.units()[0].load >= 100
        });
        let load = simulation.units()[0].load;
        simulation.advance(&[Command::Unload {
            unit: HAMSTER,
            refinery: BuildingId(0),
        }]);
        run_until(&mut simulation, 1500, |simulation| {
            simulation.units()[0].load == 0
        });
        assert_eq!(simulation.credits(Side::Blue), load);
    }

    #[test]
    fn hamster_does_not_start_without_a_refinery_of_its_side() {
        let hostile = REFINERY.replace("Blue", "Red");
        for buildings in ["", &hostile] {
            // One Hamster stands beside the field, the other one on it.
            let hamsters = [(8, 4), (15, 4)];
            let mut simulation = simulation(&field_in_the_east(), &hamsters, buildings);
            advance(&mut simulation, 300);
            for (hamster, cell) in simulation.units().iter().zip(hamsters) {
                assert_eq!(hamster.position.cell(), Cell::from(cell), "{buildings}");
                assert_eq!(hamster.load, 0, "{buildings}");
            }
        }
    }

    #[test]
    fn full_hamster_waits_without_a_refinery_of_its_side() {
        let hostile = REFINERY.replace("Blue", "Red");
        for buildings in ["", &hostile] {
            let mut simulation = simulation(&field_in_the_east(), &[(8, 4)], buildings);
            simulation.advance(&[Command::Harvest {
                unit: HAMSTER,
                cell: Cell { x: 15, y: 4 },
            }]);
            advance(&mut simulation, 1500);
            let hamster = &simulation.units()[0];
            assert_eq!(hamster.load, capacity(), "{buildings}");
            assert!(!hamster.is_moving(), "{buildings}");
            for side in [Side::Blue, Side::Red] {
                assert_eq!(simulation.credits(side), 0, "{buildings}");
            }
        }
    }

    #[test]
    fn hamster_waits_until_an_empty_field_has_grown_back() {
        let ground = "....................";
        let mut rows = [ground; 9];
        rows[4] = "..............*.....";
        let mut simulation = simulation(&rows, &[(8, 4)], REFINERY);
        run_until(&mut simulation, 1500, |simulation| {
            simulation.credits(Side::Blue) == capacity()
        });
        // The only cell needs five minutes to grow back.
        advance(&mut simulation, 1500);
        assert_eq!(simulation.credits(Side::Blue), capacity());
        run_until(&mut simulation, 8000, |simulation| {
            simulation.credits(Side::Blue) == 2 * capacity()
        });
    }

    #[test]
    fn ignores_harvest_orders_that_make_no_sense() {
        let hostile = "(side: Red, building: Raffinerie, cell: (1, 3))";
        let mut simulation = simulation(&field_in_the_east(), &[(8, 4)], hostile);
        simulation.advance(&[Command::Stop { unit: HAMSTER }]);
        simulation.advance(&[
            Command::Harvest {
                unit: HAMSTER,
                cell: Cell { x: 8, y: 7 },
            },
            Command::Harvest {
                unit: UnitId(7),
                cell: Cell { x: 15, y: 4 },
            },
            Command::Unload {
                unit: HAMSTER,
                refinery: BuildingId(0),
            },
            Command::Unload {
                unit: HAMSTER,
                refinery: BuildingId(7),
            },
        ]);
        assert!(!simulation.units()[0].is_moving());
    }
}
