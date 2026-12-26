//! Spreads a group of units at its goal.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::map::{Cell, Map};
use crate::occupancy::Obstacles;
use crate::path::distance_squared;
use crate::simulation::{Unit, UnitId};
use crate::units::UnitKind;

/// Gives each unit of the group a cell of its own, as close to the goal as the others allow. Unknown units are ignored.
///
/// Units that stand still outside the group keep their place. Moving ones do not count, because they will have left.
pub(crate) fn spread(
    map: &Map,
    units: &[Unit],
    group: &[UnitId],
    goal: Cell,
) -> Vec<(UnitId, Cell)> {
    let (mut members, others): (Vec<&Unit>, Vec<&Unit>) =
        units.iter().partition(|unit| group.contains(&unit.id));
    // Vehicles choose first. Soldiers find room beside them, but a single soldier would keep vehicles away.
    members.sort_by_key(|unit| {
        let distance = distance_squared(unit.place.cell, goal);
        (!unit.kind.is_vehicle(), distance, unit.id.0)
    });
    let mut taken: Vec<(UnitKind, Cell)> = others
        .into_iter()
        .filter(|unit| !unit.is_moving())
        .map(|unit| (unit.kind, unit.place.cell))
        .collect();

    let cells = cells_around(map, goal);
    let mut spots = Vec::with_capacity(members.len());
    for unit in members {
        let mut obstacles = Obstacles::none(map, unit.kind);
        for (kind, cell) in &taken {
            obstacles.add_standing(map, *kind, *cell);
        }
        let spot = cells.iter().copied().find(|cell| {
            map.is_open_to(unit.kind, *cell) && !obstacles.is_blocked(index(map, *cell))
        });
        // Without a free cell on the whole map, the unit gets as close as it can.
        let spot = spot.unwrap_or(goal);
        taken.push((unit.kind, spot));
        spots.push((unit.id, spot));
    }
    spots
}

/// All cells that can be reached on foot from the goal, or from the passable cell closest to it. Close cells come
/// first, but those behind water or rock only after the way around. Otherwise a canal would split the group.
fn cells_around(map: &Map, goal: Cell) -> Vec<Cell> {
    let start = map
        .cells_row_by_row()
        .filter(|cell| map.is_passable(*cell))
        .min_by_key(|cell| distance_squared(*cell, goal));
    let Some(start) = start else {
        return Vec::new();
    };
    let entry = |cell: Cell| Reverse((distance_squared(cell, goal), cell.y, cell.x));
    let mut is_known = vec![false; map.width() * map.height()];
    is_known[index(map, start)] = true;
    let mut open = BinaryHeap::from([entry(start)]);
    let mut cells = Vec::new();
    while let Some(Reverse((_, y, x))) = open.pop() {
        cells.push(Cell { x, y });
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                continue;
            };
            let next = Cell { x, y };
            if map.is_passable(next) && !is_known[index(map, next)] {
                is_known[index(map, next)] = true;
                open.push(entry(next));
            }
        }
    }
    cells
}

fn index(map: &Map, cell: Cell) -> usize {
    usize::from(cell.y) * map.width() + usize::from(cell.x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::Simulation;
    use crate::units::UnitRules;

    /// Cells of the first `members` units, ordered by their numbers.
    fn spots(
        rows: &[&str],
        units: &[(UnitKind, (u16, u16))],
        members: u32,
        goal: (u16, u16),
    ) -> Vec<(u16, u16)> {
        let units: String = units
            .iter()
            .map(|(kind, cell)| format!("(side: Blue, unit: {kind:?}, cell: {cell:?}),"))
            .collect();
        let map = Map::from_ron(&format!("(terrain: {rows:?}, units: [{units}])")).unwrap();
        let rules = UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap();
        let simulation = Simulation::new(map.clone(), rules, 1);
        let group: Vec<_> = (0..members).map(UnitId).collect();
        let mut spots = spread(&map, simulation.units(), &group, goal.into());
        spots.sort_by_key(|(id, _)| id.0);
        spots
            .into_iter()
            .map(|(_, cell)| (cell.x, cell.y))
            .collect()
    }

    #[test]
    fn single_unit_goes_exactly_to_the_goal() {
        for kind in [UnitKind::Hamster, UnitKind::Wehrpflichtiger] {
            assert_eq!(
                spots(&["......"; 5], &[(kind, (1, 1))], 1, (4, 3)),
                [(4, 3)]
            );
        }
    }

    #[test]
    fn vehicles_keep_a_free_cell_and_four_soldiers_share_one() {
        let vehicles = [1, 4, 7, 10].map(|x| (UnitKind::Spitzmaus, (x, 1)));
        let soldiers = [1, 3, 5, 7, 9].map(|x| (UnitKind::Wehrpflichtiger, (x, 4)));
        let units = [&vehicles[..], &soldiers].concat();
        let spots = spots(&["............"; 14], &units, 9, (5, 9));

        let apart = |a: (u16, u16), b: (u16, u16)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1));
        let (vehicles, soldiers) = spots.split_at(4);
        assert!(vehicles.contains(&(5, 9)));
        for (i, vehicle) in vehicles.iter().enumerate() {
            for other in vehicles[..i].iter().chain(soldiers) {
                assert!(apart(*vehicle, *other) >= 2, "{spots:?}");
            }
        }
        let first_cell = soldiers.iter().filter(|cell| **cell == soldiers[0]);
        assert_eq!(first_cell.count(), 4, "{spots:?}");
    }

    #[test]
    fn units_outside_the_group_keep_their_place() {
        let units = [(UnitKind::Hamster, (1, 1)), (UnitKind::Vielfrass, (5, 5))];
        assert_eq!(spots(&["..........."; 11], &units, 1, (5, 5)), [(5, 3)]);
    }

    #[test]
    fn goal_on_a_rock_moves_to_the_ground_beside_it() {
        let soldier = [(UnitKind::Wehrpflichtiger, (0, 0))];
        assert_eq!(
            spots(&[".....", ".....", "..#..", "....."], &soldier, 1, (2, 2)),
            [(2, 1)]
        );
    }

    #[test]
    fn vehicles_wait_at_the_edge_of_a_wood_and_soldiers_inside() {
        let units = [
            (UnitKind::Vielfrass, (1, 1)),
            (UnitKind::Wehrpflichtiger, (1, 6)),
        ];
        let rows = ["......TT"; 8];
        assert_eq!(spots(&rows, &units, 2, (7, 3)), [(4, 3), (7, 3)]);
    }

    #[test]
    fn canal_does_not_split_the_group() {
        let ground = "....................";
        let canal = "~~~~~~~~~~~~~~~~~~==";
        let rows = [ground, ground, ground, canal, ground, ground, ground];
        let units = [1, 4, 7, 10, 13, 16].map(|x| (UnitKind::Hamster, (x, 5)));
        let spots = spots(&rows, &units, 6, (5, 1));

        // Without the canal, a cell on the other side would be closer than the last one here.
        assert!(spots.iter().all(|(_, y)| *y < 3), "{spots:?}");
    }
}
