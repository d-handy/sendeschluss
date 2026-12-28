//! Training of infantry and construction of vehicles: a side orders units and pays for them one after the other.

use std::collections::VecDeque;

use crate::buildings::{Building, BuildingKind, has};
use crate::map::Cell;
use crate::status::ProductStatus;
use crate::units::{Side, UnitKind, UnitRules};

/// Units of one type that can wait in a queue, including the current one.
pub const MAX_ORDERS_PER_KIND: usize = 9;

/// Units that a side has ordered from one type of building.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TrainingQueue {
    /// The first one is the current one.
    orders: VecDeque<UnitKind>,
    /// Finished steps of the current unit. A step only counts if the side could pay for it.
    steps: u32,
    /// Cell to which new units drive, except for Hamsters.
    rally_point: Option<Cell>,
}

impl TrainingQueue {
    pub fn current(&self) -> Option<UnitKind> {
        self.orders.front().copied()
    }

    /// Finished steps of the current unit.
    pub fn steps(&self) -> u32 {
        self.steps
    }

    /// Number of ordered units of this type, including the current one.
    pub fn count(&self, kind: UnitKind) -> usize {
        self.orders.iter().filter(|order| **order == kind).count()
    }

    /// Pays for one step of the current unit and carries it out. A finished unit holds up the others.
    fn advance(&mut self, rules: &UnitRules, credits: &mut u32) {
        let Some(kind) = self.current() else {
            return;
        };
        let price = rules.values(kind).price();
        if self.steps < price.steps() {
            price.pay_step(&mut self.steps, credits);
        }
    }

    fn cancel(&mut self, kind: UnitKind, rules: &UnitRules) -> u32 {
        let Some(place) = self.orders.iter().rposition(|order| *order == kind) else {
            return 0;
        };
        self.orders.remove(place);
        if place > 0 {
            return 0;
        }
        rules
            .values(kind)
            .price()
            .paid_after(std::mem::take(&mut self.steps))
    }
}

/// The queues of a side. Infantry and vehicles do not wait for each other.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Training {
    infantry: TrainingQueue,
    vehicles: TrainingQueue,
}

impl Training {
    /// The queue for units of this type.
    pub fn queue(&self, kind: UnitKind) -> &TrainingQueue {
        if kind.is_vehicle() {
            &self.vehicles
        } else {
            &self.infantry
        }
    }

    fn queue_mut(&mut self, kind: UnitKind) -> &mut TrainingQueue {
        if kind.is_vehicle() {
            &mut self.vehicles
        } else {
            &mut self.infantry
        }
    }

    /// What the side can do with this type.
    pub(crate) fn status(
        &self,
        kind: UnitKind,
        side: Side,
        buildings: &[Building],
        rules: &UnitRules,
        credits: u32,
    ) -> ProductStatus {
        let queue = self.queue(kind);
        let price = rules.values(kind).price();
        if !has(side, kind.trained_in(), buildings) {
            ProductStatus::Locked
        } else if queue.current() == Some(kind) {
            if queue.steps < price.steps() {
                price.status_after(queue.steps, credits)
            } else {
                ProductStatus::NoRoom
            }
        } else if queue.count(kind) > 0 {
            ProductStatus::Queued
        } else {
            ProductStatus::Available
        }
    }

    /// Adds a unit to its queue. Nothing happens without the building for it, or if too many of its type wait there.
    pub(crate) fn order(&mut self, kind: UnitKind, side: Side, buildings: &[Building]) {
        let queue = self.queue_mut(kind);
        if queue.count(kind) < MAX_ORDERS_PER_KIND && has(side, kind.trained_in(), buildings) {
            queue.orders.push_back(kind);
        }
    }

    /// Continues both queues by one step. A queue rests without its building and while the credits run short.
    pub(crate) fn advance(
        &mut self,
        side: Side,
        buildings: &[Building],
        rules: &UnitRules,
        credits: &mut u32,
    ) {
        for queue in [&mut self.infantry, &mut self.vehicles] {
            let building = queue.current().map(UnitKind::trained_in);
            if building.is_some_and(|building| has(side, building, buildings)) {
                queue.advance(rules, credits);
            }
        }
    }

    /// The finished units that have to leave their building before the next ones can begin.
    pub(crate) fn finished(&self, rules: &UnitRules) -> Vec<UnitKind> {
        [&self.infantry, &self.vehicles]
            .into_iter()
            .filter_map(|queue| {
                let kind = queue.current()?;
                (queue.steps >= rules.values(kind).price().steps()).then_some(kind)
            })
            .collect()
    }

    /// Removes the current unit of this type from its queue, because it has left its building.
    pub(crate) fn release(&mut self, kind: UnitKind) {
        let queue = self.queue_mut(kind);
        queue.orders.pop_front();
        queue.steps = 0;
    }

    /// Cell to which new units from this type of building drive, except for Hamsters.
    pub fn rally_point(&self, building: BuildingKind) -> Option<Cell> {
        match building {
            BuildingKind::Kaserne => self.infantry.rally_point,
            BuildingKind::Instandsetzungswerk => self.vehicles.rally_point,
            BuildingKind::Kommandantur | BuildingKind::Reaktor | BuildingKind::Raffinerie => None,
        }
    }

    /// Nothing happens if units do not come from this type of building.
    pub(crate) fn set_rally_point(&mut self, building: BuildingKind, cell: Cell) {
        match building {
            BuildingKind::Kaserne => self.infantry.rally_point = Some(cell),
            BuildingKind::Instandsetzungswerk => self.vehicles.rally_point = Some(cell),
            BuildingKind::Kommandantur | BuildingKind::Reaktor | BuildingKind::Raffinerie => {}
        }
    }

    /// Gives up the last ordered unit of this type, and returns what the side has paid for it.
    pub(crate) fn cancel(&mut self, kind: UnitKind, rules: &UnitRules) -> u32 {
        self.queue_mut(kind).cancel(kind, rules)
    }
}

#[cfg(test)]
mod tests {
    use super::UnitKind::{Hamster, Raketentrupp, Spitzmaus, Vielfrass, Wehrpflichtiger};
    use super::*;
    use crate::map::Map;
    use crate::rules::rules_of_the_game;
    use crate::simulation::{Command, Simulation, Unit, UnitId};
    use crate::status::Progress;

    const BLUE: Side = Side::Blue;
    const KASERNE: &str = "(side: Blue, building: Kaserne, cell: (0, 0)),";
    const WERK: &str = "(side: Blue, building: Instandsetzungswerk, cell: (0, 4)),";
    const REAKTOR: &str = "(side: Blue, building: Reaktor, cell: (0, 8)),";

    fn simulation(credits: u32, buildings: &[&str]) -> Simulation {
        let map = Map::from_ron(&format!(
            "(terrain: {:?}, credits: {credits}, buildings: [{}])",
            ["................"; 16],
            buildings.concat()
        ))
        .unwrap();
        Simulation::new(map, rules_of_the_game(), 1)
    }

    fn train(unit: UnitKind) -> Command {
        Command::Train { side: BLUE, unit }
    }

    fn cancel(unit: UnitKind) -> Command {
        Command::CancelTraining { side: BLUE, unit }
    }

    fn advance(simulation: &mut Simulation, steps: u32) {
        for _ in 0..steps {
            simulation.advance(&[]);
        }
    }

    fn price_of(simulation: &Simulation, kind: UnitKind) -> crate::price::Price {
        simulation.rules().units.values(kind).price()
    }

    #[test]
    fn unit_takes_its_time_and_costs_its_price() {
        for kind in [Hamster, Wehrpflichtiger, Raketentrupp, Spitzmaus, Vielfrass] {
            let mut simulation = simulation(2000, &[KASERNE, WERK, REAKTOR]);
            let price = price_of(&simulation, kind);
            simulation.advance(&[train(kind)]);
            advance(&mut simulation, price.steps() / 2 - 1);
            assert_eq!(
                simulation.credits(BLUE),
                2000 - price.cost() / 2,
                "{kind:?}"
            );
            advance(&mut simulation, price.steps() / 2);
            assert_eq!(simulation.credits(BLUE), 2000 - price.cost(), "{kind:?}");
        }
    }

    #[test]
    fn two_raketentrupps_cost_less_than_a_vielfrass() {
        let simulation = simulation(0, &[]);
        let cost = |kind| price_of(&simulation, kind).cost();
        assert!(2 * cost(Raketentrupp) < cost(Vielfrass));
    }

    #[test]
    fn units_need_their_building() {
        for (buildings, infantry, vehicles) in [
            (&[][..], 0, 0),
            (&[KASERNE], 1, 0),
            (&[WERK], 0, 1),
            (&["(side: Red, building: Kaserne, cell: (0, 0))"], 0, 0),
        ] {
            let mut simulation = simulation(100, buildings);
            simulation.advance(&[train(Wehrpflichtiger), train(Spitzmaus)]);
            let count = |kind| simulation.training(BLUE).queue(kind).count(kind);
            let counts = (count(Wehrpflichtiger), count(Spitzmaus));
            assert_eq!(counts, (infantry, vehicles), "{buildings:?}");
        }
    }

    #[test]
    fn infantry_and_vehicles_do_not_wait_for_each_other() {
        let mut simulation = simulation(2000, &[KASERNE, WERK, REAKTOR]);
        simulation.advance(&[
            train(Raketentrupp),
            train(Wehrpflichtiger),
            train(Spitzmaus),
        ]);
        advance(&mut simulation, 20);
        let training = simulation.training(BLUE);
        let (infantry, vehicles) = (training.queue(Raketentrupp), training.queue(Spitzmaus));
        assert_eq!(
            (infantry.current(), infantry.steps()),
            (Some(Raketentrupp), 21)
        );
        assert_eq!(
            (vehicles.current(), vehicles.steps()),
            (Some(Spitzmaus), 21)
        );
        assert_eq!(infantry.count(Wehrpflichtiger), 1);
        assert_eq!(
            simulation.unit_status(BLUE, Wehrpflichtiger),
            ProductStatus::Queued
        );
    }

    #[test]
    fn queue_holds_nine_units_of_each_type() {
        let mut simulation = simulation(0, &[KASERNE]);
        simulation.advance(&[train(Wehrpflichtiger); 12]);
        simulation.advance(&[train(Raketentrupp)]);
        let queue = simulation.training(BLUE).queue(Wehrpflichtiger);
        assert_eq!(queue.count(Wehrpflichtiger), MAX_ORDERS_PER_KIND);
        assert_eq!(queue.count(Raketentrupp), 1);
    }

    #[test]
    fn training_rests_without_credits_or_building() {
        let mut poor = simulation(10, &[KASERNE, REAKTOR]);
        poor.advance(&[train(Wehrpflichtiger)]);
        advance(&mut poor, 100);
        // The Wehrpflichtiger costs one credit per step.
        let steps = |simulation: &Simulation| simulation.training(BLUE).queue(Raketentrupp).steps();
        assert_eq!((steps(&poor), poor.credits(BLUE)), (10, 0));
        let halted = ProductStatus::OutOfCredits(Progress {
            steps: 10,
            total: 100,
        });
        assert_eq!(poor.unit_status(BLUE, Wehrpflichtiger), halted);
        assert_eq!(
            poor.unit_status(BLUE, Raketentrupp),
            ProductStatus::Available
        );
        assert_eq!(poor.unit_status(BLUE, Spitzmaus), ProductStatus::Locked);

        let rules = rules_of_the_game().units;
        let mut training = poor.training(BLUE).clone();
        let mut credits = 100;
        training.advance(BLUE, &[], &rules, &mut credits);
        assert_eq!((&training, credits), (poor.training(BLUE), 100));
        training.advance(BLUE, poor.buildings(), &rules, &mut credits);
        assert_eq!((training.queue(Raketentrupp).steps(), credits), (11, 99));
    }

    #[test]
    fn training_slows_down_while_power_is_short() {
        let mut simulation = simulation(2000, &[KASERNE, WERK]);
        simulation.advance(&[train(Wehrpflichtiger), train(Spitzmaus)]);
        advance(&mut simulation, 39);
        let training = simulation.training(BLUE);
        let steps = [Wehrpflichtiger, Spitzmaus].map(|kind| training.queue(kind).steps());
        assert_eq!(steps, [20, 20]);
    }

    /// Orders these units one after the other and lets them come to rest.
    fn units_after_training(simulation: &mut Simulation, kinds: &[UnitKind]) -> Vec<(u16, u16)> {
        for kind in kinds {
            simulation.advance(&[train(*kind)]);
        }
        let expected = simulation.units().len() + kinds.len();
        for _ in 0..4000 {
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units().len(), expected);
        assert!(!simulation.units().iter().any(Unit::is_moving));
        let cells = simulation.units().iter().map(|unit| unit.position.cell());
        cells.map(|cell| (cell.x, cell.y)).collect()
    }

    #[test]
    fn units_appear_beside_their_building_and_the_queue_goes_on() {
        let mut simulation = simulation(2000, &[KASERNE, WERK, REAKTOR]);
        let steps = price_of(&simulation, Wehrpflichtiger).steps();
        simulation.advance(&[train(Wehrpflichtiger), train(Raketentrupp)]);
        advance(&mut simulation, steps - 2);
        assert!(simulation.units().is_empty());
        advance(&mut simulation, 1);
        let unit = &simulation.units()[0];
        assert_eq!((unit.side, unit.kind), (BLUE, Wehrpflichtiger));
        assert_eq!(
            simulation.buildings()[0].distance_to(unit.position.cell()),
            1
        );
        assert_eq!(
            unit.health,
            simulation.rules().units.values(Wehrpflichtiger).health()
        );

        let queue = simulation.training(BLUE).queue(Raketentrupp);
        assert_eq!((queue.current(), queue.steps()), (Some(Raketentrupp), 0));
    }

    #[test]
    fn new_units_drive_to_the_rally_point_of_their_building() {
        let mut simulation = simulation(9000, &[KASERNE, WERK, REAKTOR]);
        let set = |building, cell: (u16, u16)| Command::SetRallyPoint {
            side: BLUE,
            building,
            cell: cell.into(),
        };
        simulation.advance(&[
            set(BuildingKind::Kaserne, (13, 3)),
            set(BuildingKind::Instandsetzungswerk, (13, 10)),
            // Outside the map, so the points above stay.
            set(BuildingKind::Kaserne, (99, 3)),
        ]);
        let kinds = [Wehrpflichtiger, Raketentrupp, Spitzmaus, Vielfrass];
        let cells = units_after_training(&mut simulation, &kinds);
        for (unit, cell) in simulation.units().iter().zip(cells) {
            let goal: (u16, u16) = if unit.kind.is_vehicle() {
                (13, 10)
            } else {
                (13, 3)
            };
            let distance = goal.0.abs_diff(cell.0).max(goal.1.abs_diff(cell.1));
            assert!(distance <= 2, "{:?} at {cell:?}", unit.kind);
        }
    }

    #[test]
    fn hamsters_ignore_the_rally_point() {
        let mut simulation = simulation(9000, &[WERK, REAKTOR]);
        simulation.advance(&[Command::SetRallyPoint {
            side: BLUE,
            building: BuildingKind::Instandsetzungswerk,
            cell: (13, 13).into(),
        }]);
        let cells = units_after_training(&mut simulation, &[Hamster]);
        assert_eq!(simulation.buildings()[0].distance_to(cells[0].into()), 2);
    }

    #[test]
    fn finished_unit_waits_until_there_is_room() {
        // Vehicles can only come out on the cells (0, 4), (1, 4) and (2, 4), because of the rocks.
        let map = |units: &str| {
            Map::from_ron(&format!(
                "(
                    terrain: {:?},
                    credits: 9000,
                    units: [{units}],
                    buildings: [(side: Blue, building: Instandsetzungswerk, cell: (0, 0))],
                )",
                [
                    "......####",
                    "......####",
                    "......####",
                    "....######",
                    "....######",
                    "....######",
                    "....######",
                    "....######"
                ]
            ))
            .unwrap()
        };
        let soldier = "(side: Blue, unit: Wehrpflichtiger, cell: (1, 4)),";
        let mut simulation = Simulation::new(map(soldier), rules_of_the_game(), 1);
        simulation.advance(&[train(Spitzmaus), train(Spitzmaus)]);
        advance(&mut simulation, 1000);
        // The soldier blocks the cells around it.
        let count = |simulation: &Simulation| simulation.units().len();
        let queue =
            |simulation: &Simulation| simulation.training(BLUE).queue(Spitzmaus).count(Spitzmaus);
        assert_eq!((count(&simulation), queue(&simulation)), (1, 2));
        assert_eq!(
            simulation.unit_status(BLUE, Spitzmaus),
            ProductStatus::NoRoom
        );

        simulation.advance(&[Command::Move {
            unit: UnitId(0),
            to: (3, 7).into(),
        }]);
        advance(&mut simulation, 200);
        assert_eq!((count(&simulation), queue(&simulation)), (2, 1));
    }

    #[test]
    fn cancelling_takes_the_last_unit_and_returns_what_was_paid() {
        let mut simulation = simulation(1000, &[KASERNE, REAKTOR]);
        let orders = [Wehrpflichtiger, Raketentrupp, Wehrpflichtiger].map(train);
        simulation.advance(&orders);
        advance(&mut simulation, 49);
        assert_eq!(simulation.credits(BLUE), 950);

        // The waiting one goes first, and nobody has paid for it yet. The work on the current one goes on.
        simulation.advance(&[cancel(Wehrpflichtiger)]);
        let queue = simulation.training(BLUE).queue(Wehrpflichtiger);
        assert_eq!(
            (queue.current(), queue.steps()),
            (Some(Wehrpflichtiger), 51)
        );
        assert_eq!(queue.count(Wehrpflichtiger), 1);

        simulation.advance(&[cancel(Wehrpflichtiger), cancel(Raketentrupp)]);
        assert_eq!(simulation.credits(BLUE), 1000);
        assert_eq!(*simulation.training(BLUE), Training::default());

        simulation.advance(&[cancel(Wehrpflichtiger)]);
        assert_eq!(simulation.credits(BLUE), 1000);
    }
}
