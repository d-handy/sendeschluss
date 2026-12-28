//! Construction of buildings: a side orders one, pays for it bit by bit and places it when it is ready.

use crate::buildings::{Building, BuildingKind, BuildingRules, has};
use crate::map::{Cell, Map, cells_from};
use crate::occupancy::are_close;
use crate::simulation::Unit;
use crate::status::ProductStatus;
use crate::units::Side;

/// Free cells that stay between all buildings, so that soldiers get through.
const MIN_GAP: u16 = 1;

/// The building that a side is constructing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Construction {
    pub kind: BuildingKind,
    /// Finished steps. A step only counts if the side could pay for it.
    pub steps: u32,
}

/// Everything that a side has ordered and not placed yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ConstructionYard {
    current: Option<Construction>,
    /// At most one of each type.
    ready: Vec<BuildingKind>,
}

impl ConstructionYard {
    pub fn current(&self) -> Option<Construction> {
        self.current
    }

    /// Buildings that wait for a place.
    pub fn ready(&self) -> &[BuildingKind] {
        &self.ready
    }

    /// Begins with a building. Nothing happens while the side is constructing another one, if the same one is ready,
    /// or if the side lacks a building that it needs for it.
    pub(crate) fn begin(
        &mut self,
        kind: BuildingKind,
        side: Side,
        buildings: &[Building],
        rules: &BuildingRules,
    ) {
        let Some(values) = rules.values(kind).construction() else {
            return;
        };
        if self.current.is_none()
            && !self.ready.contains(&kind)
            && has(side, BuildingKind::Kommandantur, buildings)
            && has(side, values.needs(), buildings)
        {
            self.current = Some(Construction { kind, steps: 0 });
        }
    }

    /// Pays for one step and carries it out. The work rests without a Kommandantur and while the credits run short.
    pub(crate) fn advance(
        &mut self,
        side: Side,
        buildings: &[Building],
        rules: &BuildingRules,
        credits: &mut u32,
    ) {
        let Some(current) = &mut self.current else {
            return;
        };
        let Some(values) = rules.values(current.kind).construction() else {
            return;
        };
        if !has(side, BuildingKind::Kommandantur, buildings) {
            return;
        }
        let price = values.price();
        price.pay_step(&mut current.steps, credits);
        if current.steps == price.steps() {
            self.ready.push(current.kind);
            self.current = None;
        }
    }

    /// What the side can do with this type. `None` if nobody can construct it.
    pub(crate) fn status(
        &self,
        kind: BuildingKind,
        side: Side,
        buildings: &[Building],
        rules: &BuildingRules,
        credits: u32,
    ) -> Option<ProductStatus> {
        let values = rules.values(kind).construction()?;
        let status = if !has(side, BuildingKind::Kommandantur, buildings) {
            ProductStatus::Locked
        } else if self.ready.contains(&kind) {
            ProductStatus::Ready
        } else if let Some(current) = self.current.filter(|current| current.kind == kind) {
            values.price().status_after(current.steps, credits)
        } else if !has(side, values.needs(), buildings) {
            ProductStatus::Locked
        } else if self.current.is_some() {
            ProductStatus::Busy
        } else {
            ProductStatus::Available
        };
        Some(status)
    }

    /// Whether the building waits for a place. Without a Kommandantur, the side cannot place it.
    pub(crate) fn can_place(&self, kind: BuildingKind, side: Side, buildings: &[Building]) -> bool {
        self.ready.contains(&kind) && has(side, BuildingKind::Kommandantur, buildings)
    }

    /// Hands over a building that has got its place.
    pub(crate) fn release(&mut self, kind: BuildingKind) {
        self.ready.retain(|ready| *ready != kind);
    }

    /// Gives up a building that is not placed yet, and returns what the side has paid for it.
    pub(crate) fn cancel(&mut self, kind: BuildingKind, rules: &BuildingRules) -> u32 {
        let Some(values) = rules.values(kind).construction() else {
            return 0;
        };
        if let Some(place) = self.ready.iter().position(|ready| *ready == kind) {
            self.ready.remove(place);
            return values.price().cost();
        }
        let current = self.current.take_if(|current| current.kind == kind);
        current.map_or(0, |current| values.price().paid_after(current.steps))
    }
}

/// What speaks against a building at a certain place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    /// Cells of the building on which this side cannot build, row by row. Some can lie outside the map.
    pub blocked: Vec<Cell>,
}

impl Site {
    pub fn is_valid(&self) -> bool {
        self.blocked.is_empty()
    }

    /// Checks the place for a building of this side with this north-western cell.
    pub(crate) fn check(
        (side, kind, cell): (Side, BuildingKind, Cell),
        map: &Map,
        units: &[Unit],
        buildings: &[Building],
        rules: &BuildingRules,
    ) -> Self {
        let mut blocked: Vec<_> = cells_from(cell, kind.size()).collect();
        blocked.retain(|cell| {
            !is_in_reach(*cell, side, buildings, rules) || !is_free(*cell, map, units, buildings)
        });
        Self { blocked }
    }
}

/// All cells on which this side can build, row by row.
pub(crate) fn buildable_cells(
    side: Side,
    map: &Map,
    units: &[Unit],
    buildings: &[Building],
    rules: &BuildingRules,
) -> Vec<Cell> {
    let size = (map.width() as u16, map.height() as u16);
    cells_from(Cell { x: 0, y: 0 }, size)
        .filter(|cell| {
            is_in_reach(*cell, side, buildings, rules) && is_free(*cell, map, units, buildings)
        })
        .collect()
}

/// Free cells between the building and this cell. Neighbours have the distance 1, but no free cell between them.
fn gap_to(building: &Building, cell: Cell) -> u16 {
    building.distance_to(cell).saturating_sub(1)
}

fn is_in_reach(cell: Cell, side: Side, buildings: &[Building], rules: &BuildingRules) -> bool {
    let mut own = buildings.iter().filter(|building| building.side == side);
    own.any(|building| gap_to(building, cell) <= rules.max_gap())
}

fn is_free(cell: Cell, map: &Map, units: &[Unit], buildings: &[Building]) -> bool {
    map.is_free_ground(cell)
        && buildings.iter().all(|building| gap_to(building, cell) >= MIN_GAP)
        // A vehicle right beside the building could not leave its cell any more.
        && !units.iter().any(|unit| {
            let mut places = unit.places();
            places.any(|place| are_close((unit.kind, place.cell), (unit.kind, cell)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::BuildingId;
    use crate::map::StartBuilding;
    use crate::rules::rules_of_the_game;
    use crate::simulation::{Command, Simulation, UnitId};
    use crate::status::Progress;

    const ALL: [BuildingKind; 5] = [
        BuildingKind::Kommandantur,
        BuildingKind::Reaktor,
        BuildingKind::Raffinerie,
        BuildingKind::Kaserne,
        BuildingKind::Instandsetzungswerk,
    ];

    /// The Reaktor costs 10 credits and takes 40 steps.
    fn rules() -> BuildingRules {
        BuildingRules::from_ron(
            "(
                max_gap: 3,
                shortage_speed_percent: 50,
                kommandantur: (health: 1, power: 0, construction: None),
                reaktor: (health: 1, power: 0, construction: Some((cost: 10, seconds: 2, needs: Kommandantur))),
                raffinerie: (health: 1, power: 0, construction: Some((cost: 7, seconds: 1, needs: Reaktor))),
                kaserne: (health: 1, power: 0, construction: Some((cost: 7, seconds: 1, needs: Reaktor))),
                instandsetzungswerk: (
                    health: 1,
                    power: 0,
                    construction: Some((cost: 7, seconds: 1, needs: Raffinerie)),
                ),
            )",
        )
        .unwrap()
    }

    fn base(side: Side, kinds: &[BuildingKind]) -> Vec<Building> {
        let rules = rules();
        (0..)
            .zip(kinds)
            .map(|(id, &building)| {
                let cell = (0, 0).into();
                let start = StartBuilding {
                    side,
                    building,
                    cell,
                };
                Building::new(BuildingId(id), &start, &rules)
            })
            .collect()
    }

    fn advance(yard: &mut ConstructionYard, base: &[Building], credits: &mut u32, steps: u32) {
        for _ in 0..steps {
            yard.advance(Side::Blue, base, &rules(), credits);
        }
    }

    /// Constructs a Reaktor for some steps, with a Kommandantur.
    fn reaktor_after(steps: u32, credits: &mut u32) -> (ConstructionYard, Vec<Building>) {
        let base = base(Side::Blue, &[BuildingKind::Kommandantur]);
        let mut yard = ConstructionYard::default();
        yard.begin(BuildingKind::Reaktor, Side::Blue, &base, &rules());
        advance(&mut yard, &base, credits, steps);
        (yard, base)
    }

    #[test]
    fn construction_takes_its_time_and_costs_its_price() {
        for (steps, credits, ready) in [
            (0, 15, vec![]),
            (3, 15, vec![]),
            (4, 14, vec![]),
            (20, 10, vec![]),
            (39, 6, vec![]),
            (40, 5, vec![BuildingKind::Reaktor]),
            (100, 5, vec![BuildingKind::Reaktor]),
        ] {
            let mut left = 15;
            let (yard, _) = reaktor_after(steps, &mut left);
            assert_eq!((left, yard.ready()), (credits, &ready[..]), "{steps} steps");
            assert_eq!(yard.current().is_none(), !ready.is_empty());
        }
    }

    #[test]
    fn construction_rests_without_credits_and_goes_on_later() {
        let mut credits = 5;
        let (mut yard, base) = reaktor_after(100, &mut credits);
        // The next credit would be due in step 24.
        assert_eq!(yard.current().map(|current| current.steps), Some(23));
        assert_eq!(credits, 0);

        credits = 8;
        advance(&mut yard, &base, &mut credits, 17);
        assert_eq!(yard.ready(), [BuildingKind::Reaktor]);
        assert_eq!(credits, 3);
    }

    #[test]
    fn construction_rests_without_a_kommandantur() {
        let mut credits = 10;
        let (mut yard, _) = reaktor_after(8, &mut credits);
        let before = (yard.clone(), credits);
        let enemy = base(Side::Red, &[BuildingKind::Kommandantur]);
        advance(&mut yard, &enemy, &mut credits, 50);
        assert_eq!((yard, credits), before);
    }

    #[test]
    fn status_shows_what_the_side_can_do() {
        use ProductStatus::{Available, Busy, InWork, Locked, OutOfCredits, Ready};
        let all_types = |yard: &ConstructionYard, buildings: &[Building], credits| {
            ALL.map(|kind| yard.status(kind, Side::Blue, buildings, &rules(), credits))
        };
        let progress = |steps| Progress { steps, total: 40 };

        let with_reaktor = base(
            Side::Blue,
            &[BuildingKind::Kommandantur, BuildingKind::Reaktor],
        );
        let (yard, base) = reaktor_after(8, &mut 10);
        // The next credit is due in step 12.
        let in_work = [
            None,
            Some(InWork(progress(8))),
            Some(Locked),
            Some(Locked),
            Some(Locked),
        ];
        assert_eq!(all_types(&yard, &base, 0), in_work);
        let (yard, _) = reaktor_after(23, &mut 5);
        let halted = Some(OutOfCredits(progress(23)));
        assert_eq!(all_types(&yard, &base, 0)[1], halted);

        let (yard, _) = reaktor_after(40, &mut 10);
        let ready = [None, Some(Ready), Some(Locked), Some(Locked), Some(Locked)];
        assert_eq!(all_types(&yard, &base, 0), ready);
        assert_eq!(all_types(&yard, &[], 0)[1], Some(Locked));

        let mut yard = ConstructionYard::default();
        let idle = [
            None,
            Some(Available),
            Some(Available),
            Some(Available),
            Some(Locked),
        ];
        assert_eq!(all_types(&yard, &with_reaktor, 0), idle);
        yard.begin(BuildingKind::Kaserne, Side::Blue, &with_reaktor, &rules());
        let one_begun = all_types(&yard, &with_reaktor, 9);
        assert_eq!(one_begun[1..3], [Some(Busy), Some(Busy)]);
        assert!(matches!(one_begun[3], Some(InWork(_))));
    }

    #[test]
    fn cancelling_returns_everything_that_was_paid() {
        for steps in [0, 25, 40] {
            let mut credits = 10;
            let (mut yard, _) = reaktor_after(steps, &mut credits);
            assert_eq!(yard.cancel(BuildingKind::Kaserne, &rules()), 0);
            assert_eq!(credits + yard.cancel(BuildingKind::Reaktor, &rules()), 10);
            assert_eq!(yard, ConstructionYard::default());
        }
    }

    #[test]
    fn every_type_needs_its_buildings() {
        use BuildingKind::{Instandsetzungswerk, Kaserne, Kommandantur, Raffinerie, Reaktor};
        for (standing, possible) in [
            (vec![], vec![]),
            (vec![Kommandantur], vec![Reaktor]),
            (
                vec![Kommandantur, Reaktor],
                vec![Reaktor, Raffinerie, Kaserne],
            ),
            (
                vec![Kommandantur, Raffinerie],
                vec![Reaktor, Instandsetzungswerk],
            ),
            (vec![Reaktor, Raffinerie], vec![]),
        ] {
            let base = base(Side::Blue, &standing);
            let begins = |side, kind| {
                let mut yard = ConstructionYard::default();
                yard.begin(kind, side, &base, &rules_of_the_game().buildings);
                yard.current().is_some()
            };
            let begun: Vec<_> = ALL
                .into_iter()
                .filter(|kind| begins(Side::Blue, *kind))
                .collect();
            assert_eq!(begun, possible, "{standing:?}");
            assert!(!ALL.into_iter().any(|kind| begins(Side::Red, kind)));
        }
    }

    #[test]
    fn one_building_at_a_time_and_ready_ones_do_not_block_others() {
        let base = base(
            Side::Blue,
            &[BuildingKind::Kommandantur, BuildingKind::Reaktor],
        );
        let mut yard = ConstructionYard::default();
        let begin = |yard: &mut ConstructionYard, kind| {
            yard.begin(kind, Side::Blue, &base, &rules());
            yard.current().map(|current| current.kind)
        };
        let (kaserne, reaktor) = (BuildingKind::Kaserne, BuildingKind::Reaktor);
        assert_eq!(begin(&mut yard, kaserne), Some(kaserne));
        assert_eq!(begin(&mut yard, reaktor), Some(kaserne));

        advance(&mut yard, &base, &mut 100, 20);
        assert_eq!(yard.ready(), [kaserne]);
        assert_eq!(begin(&mut yard, kaserne), None);
        assert_eq!(begin(&mut yard, reaktor), Some(reaktor));
    }

    #[test]
    fn placing_needs_a_ready_building_and_a_kommandantur() {
        let reaktor = BuildingKind::Reaktor;
        for (steps, is_ready) in [(39, false), (40, true)] {
            let (mut yard, base) = reaktor_after(steps, &mut 10);
            assert_eq!(yard.can_place(reaktor, Side::Blue, &base), is_ready);
            assert!(!yard.can_place(BuildingKind::Kaserne, Side::Blue, &base));
            assert!(!yard.can_place(reaktor, Side::Blue, &[]));

            yard.release(reaktor);
            assert!(!yard.can_place(reaktor, Side::Blue, &base));
        }
    }

    #[test]
    fn only_free_ground_of_the_map_is_free() {
        let map = Map::from_ron(
            r##"(
                terrain: ["#~=....", "T*.....", "......."],
                props: [(kind: Wreck, cell: (2, 1))],
            )"##,
        )
        .unwrap();
        for (cell, blocked) in [
            (
                (0, 0),
                vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1), (2, 2)],
            ),
            ((3, 0), vec![]),
            // The map ends in the east and in the south.
            ((5, 1), vec![(7, 1), (7, 2), (5, 3), (6, 3), (7, 3)]),
        ] {
            let mut cells: Vec<_> = cells_from(cell.into(), (3, 3)).collect();
            cells.retain(|cell| !is_free(*cell, &map, &[], &[]));
            let blocked: Vec<_> = blocked.into_iter().map(Cell::from).collect();
            assert_eq!(cells, blocked, "{cell:?}");
        }
    }

    /// A blue Kommandantur on the cells (10, 10) to (14, 12) of an open map.
    fn beside_a_kommandantur(units: &str) -> Simulation {
        let map = Map::from_ron(&format!(
            "(
                terrain: {:?},
                units: [{units}],
                buildings: [(side: Blue, building: Kommandantur, cell: (10, 10))],
            )",
            ["........................"; 24]
        ))
        .unwrap();
        Simulation::new(map, rules_of_the_game(), 1)
    }

    #[test]
    fn whole_building_stands_one_to_five_free_cells_from_the_base() {
        let simulation = beside_a_kommandantur("");
        for (cell, blocked) in [
            ((15, 10), vec![(15, 10), (15, 11), (15, 12)]),
            ((16, 10), vec![]),
            ((18, 10), vec![]),
            ((19, 10), vec![(21, 10), (21, 11), (21, 12)]),
            ((15, 13), vec![(15, 13)]),
            ((18, 16), vec![]),
            (
                (19, 17),
                vec![(21, 17), (21, 18), (19, 19), (20, 19), (21, 19)],
            ),
            ((4, 10), vec![]),
            ((3, 10), vec![(3, 10), (3, 11), (3, 12)]),
        ] {
            let blocked: Vec<_> = blocked.into_iter().map(Cell::from).collect();
            let site = simulation.site(Side::Blue, BuildingKind::Reaktor, cell.into());
            assert_eq!(site.is_valid(), blocked.is_empty(), "{cell:?}");
            assert_eq!(site.blocked, blocked, "{cell:?}");
        }

        let enemy = simulation.site(Side::Red, BuildingKind::Reaktor, (16, 10).into());
        assert_eq!(enemy.blocked.len(), 9);
    }

    #[test]
    fn units_block_the_cells_that_they_need() {
        for (unit, cell, blocked) in [
            ("Wehrpflichtiger", (17, 11), vec![(17, 11)]),
            ("Wehrpflichtiger", (19, 11), vec![]),
            ("Vielfrass", (19, 11), vec![(18, 10), (18, 11), (18, 12)]),
            ("Vielfrass", (20, 11), vec![]),
        ] {
            let units = format!("(side: Red, unit: {unit}, cell: {cell:?})");
            let simulation = beside_a_kommandantur(&units);
            let site = simulation.site(Side::Blue, BuildingKind::Reaktor, (16, 10).into());
            let blocked: Vec<_> = blocked.into_iter().map(Cell::from).collect();
            assert_eq!(site.blocked, blocked, "{unit} at {cell:?}");
        }
    }

    #[test]
    fn buildable_cells_surround_the_base() {
        let simulation =
            beside_a_kommandantur("(side: Red, unit: Wehrpflichtiger, cell: (17, 11))");
        let buildable = simulation.buildable_cells(Side::Blue);
        // The base with a margin of six cells, without the building, its neighbours and the soldier.
        assert_eq!(buildable.len(), 17 * 15 - 7 * 5 - 1);
        for (cell, is_buildable) in [
            ((16, 11), true),
            ((17, 11), false),
            ((20, 11), true),
            ((21, 11), false),
            ((15, 11), false),
            ((4, 4), true),
            ((3, 4), false),
        ] {
            assert_eq!(buildable.contains(&cell.into()), is_buildable, "{cell:?}");
        }
        assert!(simulation.buildable_cells(Side::Red).is_empty());
    }

    #[test]
    fn units_block_the_cell_that_they_are_driving_to() {
        let mut simulation =
            beside_a_kommandantur("(side: Blue, unit: Wehrpflichtiger, cell: (15, 11))");
        simulation.advance(&[Command::Move {
            unit: UnitId(0),
            to: (20, 11).into(),
        }]);
        assert_eq!(simulation.units()[0].position.cell(), Cell { x: 15, y: 11 });
        let site = simulation.site(Side::Blue, BuildingKind::Reaktor, (16, 10).into());
        assert_eq!(site.blocked, [Cell { x: 16, y: 11 }]);
    }

    #[test]
    fn commands_construct_and_cancel_for_their_side_only() {
        let map = Map::from_ron(&format!(
            "(
                terrain: {:?},
                credits: 1000,
                buildings: [
                    (side: Blue, building: Kommandantur, cell: (0, 0)),
                    (side: Red, building: Kommandantur, cell: (0, 5)),
                ],
            )",
            ["........"; 8]
        ))
        .unwrap();
        let mut simulation = Simulation::new(map, rules_of_the_game(), 1);
        let credits =
            |simulation: &Simulation| [Side::Blue, Side::Red].map(|side| simulation.credits(side));
        assert_eq!(credits(&simulation), [1000, 1000]);

        let (side, building) = (Side::Blue, BuildingKind::Reaktor);
        let idle = simulation.clone();
        simulation.advance(&[Command::Construct { side, building }]);
        for _ in 0..100 {
            simulation.advance(&[]);
        }
        assert!(simulation.credits(side) < 1000);
        assert_eq!(simulation.credits(Side::Red), 1000);
        let red = simulation.construction_yard(Side::Red);
        assert_eq!(*red, ConstructionYard::default());

        simulation.advance(&[Command::CancelConstruction { side, building }]);
        assert_eq!(credits(&simulation), [1000, 1000]);
        assert_eq!(
            simulation.construction_yard(side),
            idle.construction_yard(side)
        );
    }
}
