//! Path finding with A*.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::map::{Cell, Map};
use crate::occupancy::Obstacles;
use crate::units::UnitKind;

// Whole numbers in the ratio of the side and the diagonal of a cell.
const STRAIGHT_COST: u32 = 10;
const DIAGONAL_COST: u32 = 14;
/// Extra cost of a cell in which other units wait. A way around them may be ten cells longer for each such cell.
const DELAY_COST: u32 = 100;

const DIRECTIONS: [(i16, i16); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// Returns the cells of a shortest path for this type of unit, without `from` and with the goal.
///
/// If `to` cannot be reached, the path leads to the reachable cell that is closest to it. It is empty if the unit is
/// already there.
pub fn find_path(
    map: &Map,
    kind: UnitKind,
    obstacles: &Obstacles,
    from: Cell,
    to: Cell,
) -> Vec<Cell> {
    let index = |cell: Cell| usize::from(cell.y) * map.width() + usize::from(cell.x);
    let is_free = |cell: Cell| map.is_open_to(kind, cell) && !obstacles.is_blocked(index(cell));
    let closest = if is_free(to) {
        0
    } else {
        // Without this limit, every search for an occupied cell would visit the whole map.
        map.cells_row_by_row()
            .filter(|cell| is_free(*cell))
            .map(|cell| distance_squared(cell, to))
            .min()
            .unwrap_or(0)
    };
    let mut costs = vec![u32::MAX; map.width() * map.height()];
    let mut previous = vec![None; costs.len()];
    // Equal estimates are ordered by the remaining cost and then by the cell, so every machine finds the same path.
    let entry = |cell: Cell, cost: u32| {
        let remaining = remaining_cost(cell, to);
        Reverse((cost + remaining, remaining, cell.y, cell.x))
    };

    let mut goal = from;
    let mut open = BinaryHeap::from([entry(from, 0)]);
    costs[index(from)] = 0;
    while let Some(Reverse((estimate, remaining, y, x))) = open.pop() {
        let cell = Cell { x, y };
        let cost = costs[index(cell)];
        if estimate > cost + remaining {
            // A cheaper way to this cell has been found since.
            continue;
        }
        if distance_squared(cell, to) < distance_squared(goal, to) {
            goal = cell;
        }
        if distance_squared(cell, to) <= closest {
            break;
        }
        for direction in DIRECTIONS {
            let Some(next) = neighbour(map, kind, cell, direction) else {
                continue;
            };
            let is_diagonal = next.x != cell.x && next.y != cell.y;
            if obstacles.is_blocked(index(next)) {
                continue;
            }
            let mut next_cost = cost
                + if is_diagonal {
                    DIAGONAL_COST
                } else {
                    STRAIGHT_COST
                };
            if obstacles.is_delayed(index(next)) {
                next_cost += DELAY_COST;
            }
            if next_cost < costs[index(next)] {
                costs[index(next)] = next_cost;
                previous[index(next)] = Some(cell);
                open.push(entry(next, next_cost));
            }
        }
    }

    let mut path = Vec::new();
    let mut cell = goal;
    while let Some(before) = previous[index(cell)] {
        path.push(cell);
        cell = before;
    }
    path.reverse();
    path
}

/// Finds the goal with the shortest way for this type of unit, also `from` itself. Other units do not count.
pub(crate) fn find_closest(
    map: &Map,
    kind: UnitKind,
    from: Cell,
    is_goal: impl Fn(Cell) -> bool,
) -> Option<Cell> {
    let index = |cell: Cell| usize::from(cell.y) * map.width() + usize::from(cell.x);
    let mut costs = vec![u32::MAX; map.width() * map.height()];
    costs[index(from)] = 0;
    // Equal costs are ordered by the cell, so every machine finds the same goal.
    let mut open = BinaryHeap::from([Reverse((0, from.y, from.x))]);
    while let Some(Reverse((cost, y, x))) = open.pop() {
        let cell = Cell { x, y };
        if cost > costs[index(cell)] {
            // A cheaper way to this cell has been found since.
            continue;
        }
        if map.is_open_to(kind, cell) && is_goal(cell) {
            return Some(cell);
        }
        for direction in DIRECTIONS {
            let Some(next) = neighbour(map, kind, cell, direction) else {
                continue;
            };
            let next_cost = cost + remaining_cost(cell, next);
            if next_cost < costs[index(next)] {
                costs[index(next)] = next_cost;
                open.push(Reverse((next_cost, next.y, next.x)));
            }
        }
    }
    None
}

/// Whether a unit can still go along this path, which begins beside `from`. Other units do not count.
pub(crate) fn is_path_open(
    map: &Map,
    kind: UnitKind,
    mut from: Cell,
    path: impl IntoIterator<Item = Cell>,
) -> bool {
    path.into_iter().all(|cell| {
        // The cells are neighbours, so the differences are small.
        let direction = (
            cell.x.wrapping_sub(from.x) as i16,
            cell.y.wrapping_sub(from.y) as i16,
        );
        let next = neighbour(map, kind, from, direction);
        from = cell;
        next == Some(cell)
    })
}

/// Returns the next cell in this direction if a unit can go there without cutting the corner of an obstacle.
fn neighbour(map: &Map, kind: UnitKind, cell: Cell, (dx, dy): (i16, i16)) -> Option<Cell> {
    let x = cell.x.checked_add_signed(dx)?;
    let y = cell.y.checked_add_signed(dy)?;
    let is_open = map.is_open_to(kind, Cell { x, y })
        && map.is_open_to(kind, Cell { x, y: cell.y })
        && map.is_open_to(kind, Cell { x: cell.x, y });
    is_open.then_some(Cell { x, y })
}

/// Cost of the way between two cells without obstacles.
fn remaining_cost(from: Cell, to: Cell) -> u32 {
    let dx = u32::from(from.x.abs_diff(to.x));
    let dy = u32::from(from.y.abs_diff(to.y));
    let diagonal = dx.min(dy);
    diagonal * DIAGONAL_COST + (dx.max(dy) - diagonal) * STRAIGHT_COST
}

pub(crate) fn distance_squared(from: Cell, to: Cell) -> u32 {
    u32::from(from.x.abs_diff(to.x)).pow(2) + u32::from(from.y.abs_diff(to.y)).pow(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(rows: &[&str]) -> Map {
        Map::from_ron(&format!("(terrain: {rows:?})")).unwrap()
    }

    fn path_of(map: &Map, kind: UnitKind, from: Cell, to: Cell) -> Vec<Cell> {
        find_path(map, kind, &Obstacles::none(map, kind), from, to)
    }

    /// Path of a soldier
    fn path(map: &Map, from: (u16, u16), to: (u16, u16)) -> Vec<(u16, u16)> {
        path_of(map, UnitKind::Wehrpflichtiger, from.into(), to.into())
            .into_iter()
            .map(|cell| (cell.x, cell.y))
            .collect()
    }

    #[test]
    fn goes_straight_and_diagonally_over_open_ground() {
        let map = map(&["....", "....", "...."]);

        assert_eq!(path(&map, (0, 1), (3, 1)), [(1, 1), (2, 1), (3, 1)]);
        assert_eq!(path(&map, (0, 0), (2, 2)), [(1, 1), (2, 2)]);
    }

    #[test]
    fn walks_around_rock_and_water_without_cutting_corners() {
        for obstacle in ["#", "~"] {
            let middle = format!(".{}.", obstacle.repeat(2));
            let map = map(&["....", &middle, "...."]);

            assert_eq!(
                path(&map, (1, 0), (1, 2)),
                [(0, 0), (0, 1), (0, 2), (1, 2)],
                "{obstacle}"
            );
        }
    }

    #[test]
    fn path_is_open_until_an_obstacle_or_its_corner_is_in_the_way() {
        let path = [(1, 1), (2, 1), (3, 0)].map(Cell::from);
        for (rows, soldier, vehicle) in [
            (["......", "......", "......"], true, true),
            (["......", "..#...", "......"], false, false),
            // Beside the diagonal step to the last cell
            (["......", "...#..", "......"], false, false),
            (["......", ".....#", "......"], true, true),
            (["......", "......", "....#."], true, false),
        ] {
            let map = map(&rows);
            for (kind, expected) in [
                (UnitKind::Wehrpflichtiger, soldier),
                (UnitKind::Vielfrass, vehicle),
            ] {
                let is_open = is_path_open(&map, kind, (0, 0).into(), path);
                assert_eq!(is_open, expected, "{kind:?} on {rows:?}");
            }
        }
    }

    #[test]
    fn uses_bridges() {
        let map = map(&["....", "~~~=", "...."]);

        assert_eq!(
            path(&map, (0, 0), (0, 2)),
            [
                (1, 0),
                (2, 0),
                (3, 0),
                (3, 1),
                (3, 2),
                (2, 2),
                (1, 2),
                (0, 2)
            ]
        );
    }

    #[test]
    fn goes_to_the_closest_cell_if_the_goal_cannot_be_reached() {
        let map = map(&["....~..", "....~#.", "....~.."]);

        // Behind the water, in the water and on the rock.
        for to in [(6, 1), (4, 1), (5, 1)] {
            assert_eq!(path(&map, (1, 1), to), [(2, 1), (3, 1)], "{to:?}");
        }
        assert!(path(&map, (3, 1), (6, 1)).is_empty());
    }

    #[test]
    fn vehicles_take_the_long_way_if_a_gap_is_too_narrow() {
        // The bridge in the west is one cell wide, the one in the east three cells.
        let map = map(&[
            ".........",
            ".........",
            "~=~~~===~",
            ".........",
            ".........",
        ]);
        let crossing = |kind| {
            let path = path_of(&map, kind, (1, 0).into(), (1, 4).into());
            assert_eq!(path.last(), Some(&Cell { x: 1, y: 4 }), "{kind:?}");
            path.iter().find(|cell| cell.y == 2).map(|cell| cell.x)
        };

        assert_eq!(crossing(UnitKind::Raketentrupp), Some(1));
        assert_eq!(crossing(UnitKind::Spitzmaus), Some(6));
    }

    #[test]
    fn soldiers_walk_through_woods_and_vehicles_drive_around_them() {
        let map = map(&[
            ".........",
            ".........",
            ".........",
            "...TTT...",
            "...TTT...",
            "...TTT...",
        ]);
        let row_in_the_middle = |kind| {
            let path = path_of(&map, kind, Cell { x: 1, y: 4 }, Cell { x: 7, y: 4 });
            assert_eq!(path.last(), Some(&Cell { x: 7, y: 4 }), "{kind:?}");
            path.iter().find(|cell| cell.x == 4).map(|cell| cell.y)
        };

        assert_eq!(row_in_the_middle(UnitKind::Raketentrupp), Some(4));
        assert_eq!(row_in_the_middle(UnitKind::Vielfrass), Some(1));
    }

    #[test]
    fn closest_goal_has_the_shortest_way_and_can_be_reached() {
        let map = map(&["..#...", "..#.#.", "....#."]);
        let closest = |goals: &[(u16, u16)]| {
            find_closest(&map, UnitKind::Wehrpflichtiger, (1, 0).into(), |cell| {
                goals.contains(&(cell.x, cell.y))
            })
        };

        // The way to (3, 0) leads around the rock.
        assert_eq!(closest(&[(3, 0), (0, 2)]), Some((0, 2).into()));
        assert_eq!(closest(&[(3, 0), (2, 0)]), Some((3, 0).into()));
        assert_eq!(closest(&[(1, 0), (0, 0)]), Some((1, 0).into()));
        assert_eq!(closest(&[(2, 0)]), None);
    }

    /// The expected costs come from a separate implementation in Python.
    #[test]
    fn finds_a_shortest_path_between_the_bases_of_the_first_map() {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let (from, to) = (Cell { x: 16, y: 18 }, Cell { x: 111, y: 109 });

        for (kind, expected_cost) in [(UnitKind::Wehrpflichtiger, 1458), (UnitKind::Hamster, 1482)]
        {
            let path = path_of(&map, kind, from, to);
            assert_eq!(path.last(), Some(&to), "{kind:?}");
            let mut cost = 0;
            let mut cell = from;
            for next in path {
                assert!(map.is_open_to(kind, next), "{kind:?}: {next}");
                assert!(
                    next.x.abs_diff(cell.x) <= 1 && next.y.abs_diff(cell.y) <= 1,
                    "{kind:?}: {cell} to {next}"
                );
                cost += remaining_cost(cell, next);
                cell = next;
            }
            assert_eq!(cost, expected_cost, "{kind:?}");
        }
    }
}
