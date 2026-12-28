//! Power supply of a side. On a shortage, its production slows down.

use crate::buildings::{Building, BuildingRules};
use crate::units::Side;

/// What the buildings of a side supply and use together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    pub supply: u32,
    pub demand: u32,
}

impl Power {
    pub(crate) fn of(side: Side, buildings: &[Building], rules: &BuildingRules) -> Self {
        let mut power = Self {
            supply: 0,
            demand: 0,
        };
        for building in buildings.iter().filter(|building| building.side == side) {
            let value = rules.values(building.kind).power();
            let sum = if value > 0 {
                &mut power.supply
            } else {
                &mut power.demand
            };
            *sum += u32::from(value.unsigned_abs());
        }
        power
    }

    pub fn is_short(self) -> bool {
        self.demand > self.supply
    }

    /// Whether production goes on in this step of the match. On a shortage, it skips steps at even intervals.
    pub(crate) fn lets_produce(self, step: u32, rules: &BuildingRules) -> bool {
        let produced_before = |step: u64| step * u64::from(rules.shortage_speed_percent()) / 100;
        !self.is_short() || produced_before(u64::from(step) + 1) > produced_before(step.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::BuildingKind::{
        self, Instandsetzungswerk, Kaserne, Kommandantur, Raffinerie, Reaktor,
    };
    use crate::map::{Cell, Map};
    use crate::rules::{Rules, rules_of_the_game};
    use crate::simulation::{Command, Simulation};

    const BLUE: Side = Side::Blue;
    const RED: Side = Side::Red;
    const CREDITS: u32 = 10;

    /// The Reaktor costs 10 credits and takes 40 steps at full speed. With it, the others may use up to 100.
    fn rules(shortage_speed_percent: u32) -> Rules {
        let buildings = BuildingRules::from_ron(&format!(
            "(
                max_gap: 3,
                shortage_speed_percent: {shortage_speed_percent},
                kommandantur: (health: 1, power: 0, construction: None),
                reaktor: (
                    health: 1,
                    power: 100,
                    construction: Some((cost: 10, seconds: 2, needs: Kommandantur)),
                ),
                raffinerie: (health: 1, power: -60, construction: None),
                kaserne: (health: 1, power: -40, construction: None),
                instandsetzungswerk: (health: 1, power: -1, construction: None),
            )"
        ))
        .unwrap();
        Rules {
            buildings,
            ..rules_of_the_game()
        }
    }

    /// The buildings stand below each other in the west of an open map.
    fn simulation(percent: u32, buildings: &[(Side, BuildingKind)]) -> Simulation {
        let buildings: String = (0..)
            .step_by(4)
            .zip(buildings)
            .map(|(y, (side, kind))| {
                format!("(side: {side:?}, building: {kind:?}, cell: (0, {y})),")
            })
            .collect();
        let map = Map::from_ron(&format!(
            "(terrain: {:?}, credits: {CREDITS}, buildings: [{buildings}])",
            ["............"; 24]
        ))
        .unwrap();
        Simulation::new(map, rules(percent), 1)
    }

    /// Constructs a blue Reaktor and returns the number of steps until it is ready.
    fn construct_reaktor(simulation: &mut Simulation) -> u32 {
        let before = simulation.step();
        simulation.advance(&[Command::Construct {
            side: BLUE,
            building: Reaktor,
        }]);
        while simulation.construction_yard(BLUE).ready().is_empty() {
            assert!(simulation.construction_yard(BLUE).current().is_some());
            simulation.advance(&[]);
        }
        simulation.step() - before
    }

    #[test]
    fn construction_takes_longer_while_power_is_short_but_costs_the_same() {
        let base = [
            (BLUE, Kommandantur),
            (BLUE, Reaktor),
            (BLUE, Raffinerie),
            (BLUE, Kaserne),
            (BLUE, Instandsetzungswerk),
        ];
        let without_reaktor = [(BLUE, Kommandantur), (BLUE, Kaserne)];
        for (percent, buildings, steps) in [
            // The demand is exactly as high as the supply.
            (50, &base[..4], 40),
            (50, &base[..], 80),
            (25, &base[..], 160),
            (50, &base[..1], 40),
            (50, &without_reaktor[..], 80),
        ] {
            let mut simulation = simulation(percent, buildings);
            let taken = construct_reaktor(&mut simulation);
            assert_eq!(taken, steps, "{percent} % with {buildings:?}");
            assert_eq!(simulation.credits(BLUE), 0);
        }
    }

    #[test]
    fn sides_do_not_share_their_power() {
        let simulation = simulation(
            50,
            &[
                (BLUE, Kommandantur),
                (BLUE, Kaserne),
                (RED, Reaktor),
                (RED, Raffinerie),
            ],
        );
        let power = |supply, demand| Power { supply, demand };
        assert_eq!(simulation.power(BLUE), power(0, 40));
        assert_eq!(simulation.power(RED), power(100, 60));
    }

    #[test]
    fn losing_a_reaktor_causes_a_shortage_and_a_new_one_ends_it() {
        let mut simulation = simulation(
            50,
            &[(BLUE, Kommandantur), (BLUE, Reaktor), (BLUE, Raffinerie)],
        );
        assert!(!simulation.power(BLUE).is_short());
        let mut rest = simulation.buildings().to_vec();
        rest.retain(|building| building.kind != Reaktor);
        assert!(Power::of(BLUE, &rest, &simulation.rules().buildings).is_short());

        construct_reaktor(&mut simulation);
        let supply = simulation.power(BLUE).supply;
        assert_eq!(supply, 100, "a building in the yard supplies nothing");
        simulation.advance(&[Command::Place {
            side: BLUE,
            building: Reaktor,
            cell: Cell { x: 6, y: 0 },
        }]);
        assert_eq!(simulation.power(BLUE).supply, 200);
    }
}
