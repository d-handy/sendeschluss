//! Runs the simulation of the current match.

use std::time::{Duration, Instant};

use bevy::prelude::*;
#[cfg(test)]
use sim::buildings::BuildingRules;
use sim::buildings::{Building, BuildingId, BuildingKind};
use sim::construction::Site;
use sim::flimmer::FlimmerCell;
#[cfg(test)]
use sim::flimmer::FlimmerRules;
use sim::map::{Cell, Map, Terrain};
use sim::power::Power;
use sim::rules::Rules;
use sim::simulation::{Command, STEPS_PER_SECOND, Shot, Simulation, Target, Unit, UnitId};
use sim::status::ProductStatus;
use sim::training::MAX_ORDERS_PER_KIND;
#[cfg(test)]
use sim::units::UnitRules;
use sim::units::{Side, UnitKind};

use crate::main_menu::Screen;

const SEED: u64 = 1990;

/// The side that the player commands.
pub const PLAYER: Side = Side::Blue;

/// Something that the player can order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Building(BuildingKind),
    Unit(UnitKind),
}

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

    /// The map with its terrain. Buildings that the sides have placed do not change the terrain.
    pub fn map(&self) -> &Map {
        self.simulation.map()
    }

    pub fn units(&self) -> &[Unit] {
        self.simulation.units()
    }

    pub fn buildings(&self) -> &[Building] {
        self.simulation.buildings()
    }

    /// The cells of all Flimmer fields. Their order never changes.
    pub fn flimmer(&self) -> &[FlimmerCell] {
        self.simulation.flimmer()
    }

    /// Amount in a cell of [`Battle::flimmer`] compared to a full one.
    pub fn flimmer_share(&self, index: usize) -> f32 {
        let full = self.simulation.rules().flimmer.amount_per_cell();
        self.flimmer()[index].amount as f32 / full as f32
    }

    pub fn credits(&self, side: Side) -> u32 {
        self.simulation.credits(side)
    }

    /// Power of the player.
    pub fn power(&self) -> Power {
        self.simulation.power(PLAYER)
    }

    /// Speed of the production on a shortage of power.
    pub fn shortage_speed_percent(&self) -> u16 {
        self.simulation.rules().buildings.shortage_speed_percent()
    }

    /// Cost in credits, or 0 for a building that nobody can construct.
    pub fn cost(&self, product: Product) -> u32 {
        let rules = self.simulation.rules();
        match product {
            Product::Building(kind) => rules
                .buildings
                .values(kind)
                .construction()
                .map_or(0, |values| values.price().cost()),
            Product::Unit(kind) => rules.units.values(kind).price().cost(),
        }
    }

    /// What the player can do with the product. A building that nobody can construct is always locked.
    pub fn status(&self, product: Product) -> ProductStatus {
        match product {
            Product::Building(kind) => self
                .simulation
                .building_status(PLAYER, kind)
                .unwrap_or(ProductStatus::Locked),
            Product::Unit(kind) => self.simulation.unit_status(PLAYER, kind),
        }
    }

    /// How many of these the player has ordered and not got yet.
    pub fn ordered(&self, product: Product) -> usize {
        match product {
            Product::Building(kind) => {
                let yard = self.simulation.construction_yard(PLAYER);
                let is_current = yard.current().is_some_and(|current| current.kind == kind);
                usize::from(is_current || yard.ready().contains(&kind))
            }
            Product::Unit(kind) => {
                let training = self.simulation.training(PLAYER);
                training.queue(kind).count(kind)
            }
        }
    }

    /// Orders one of these. Returns `false` if this is not possible at the moment.
    pub fn order_product(&mut self, product: Product) -> bool {
        let status = self.status(product);
        let (is_possible, command) = match product {
            Product::Building(building) => (
                status == ProductStatus::Available,
                Command::Construct {
                    side: PLAYER,
                    building,
                },
            ),
            Product::Unit(unit) => (
                status != ProductStatus::Locked && self.ordered(product) < MAX_ORDERS_PER_KIND,
                Command::Train { side: PLAYER, unit },
            ),
        };
        if is_possible {
            self.orders.push(command);
        }
        is_possible
    }

    /// Gives up the last one of these. Returns `false` if there is none.
    pub fn cancel_product(&mut self, product: Product) -> bool {
        let is_possible = self.ordered(product) > 0;
        if is_possible {
            self.orders.push(match product {
                Product::Building(building) => Command::CancelConstruction {
                    side: PLAYER,
                    building,
                },
                Product::Unit(unit) => Command::CancelTraining { side: PLAYER, unit },
            });
        }
        is_possible
    }

    /// The north-western cell and the site of a building with its middle as close to this point of the map as possible.
    /// `None` if the point is outside the map.
    pub fn site_at(&self, building: BuildingKind, point: Vec2) -> Option<(Cell, Site)> {
        self.cell_at(point)?;
        let (width, height) = building.size();
        let corner = (point - Vec2::new(width.into(), height.into()) / 2.0).round();
        let cell = self.cell_at(corner.max(Vec2::ZERO))?;
        Some((cell, self.simulation.site(PLAYER, building, cell)))
    }

    /// All cells on which the player can build.
    pub fn buildable_cells(&self) -> Vec<Cell> {
        self.simulation.buildable_cells(PLAYER)
    }

    /// Places a building that is ready, see [`Battle::site_at`]. Returns `false` if the site is not valid.
    pub fn place(&mut self, building: BuildingKind, point: Vec2) -> bool {
        let Some((cell, site)) = self.site_at(building, point) else {
            return false;
        };
        let is_valid = site.is_valid();
        if is_valid {
            self.orders.push(Command::Place {
                side: PLAYER,
                building,
                cell,
            });
        }
        is_valid
    }

    /// Cell to which new units of the player from this type of building drive.
    pub fn rally_point(&self, building: BuildingKind) -> Option<Cell> {
        self.simulation.training(PLAYER).rally_point(building)
    }

    pub fn set_rally_point(&mut self, building: BuildingKind, cell: Cell) {
        self.orders.push(Command::SetRallyPoint {
            side: PLAYER,
            building,
            cell,
        });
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

    /// Sends the units to this cell and the cells around it. Hamsters harvest if it belongs to a field, and unload if
    /// it belongs to a refinery of the player.
    pub fn order_move(&mut self, units: &[UnitId], to: Cell) {
        let refinery = self.refinery_at(to);
        let (hamsters, others): (Vec<UnitId>, Vec<UnitId>) =
            units.iter().partition(|&&unit| self.has_work(&[unit], to));

        self.orders
            .extend(hamsters.into_iter().map(|unit| match refinery {
                Some(refinery) => Command::Unload { unit, refinery },
                None => Command::Harvest { unit, cell: to },
            }));
        self.orders.extend(self.simulation.group_move(&others, to));
    }

    /// Whether at least one of the units is a Hamster that harvests or unloads if it is sent to this cell.
    pub fn has_work(&self, units: &[UnitId], cell: Cell) -> bool {
        let terrain = self.map().terrain(cell.x.into(), cell.y.into());
        let is_workplace = terrain == Some(Terrain::Flimmer) || self.refinery_at(cell).is_some();
        is_workplace && units.iter().any(|&unit| self.is_hamster(unit))
    }

    /// The refinery of the player that covers this cell.
    fn refinery_at(&self, cell: Cell) -> Option<BuildingId> {
        let refinery = self.buildings().iter().find(|building| {
            building.side == PLAYER
                && building.kind == BuildingKind::Raffinerie
                && building.cells().any(|covered| covered == cell)
        });
        refinery.map(|building| building.id)
    }

    fn is_hamster(&self, id: UnitId) -> bool {
        let mut units = self.units().iter();
        units.any(|unit| unit.id == id && unit.kind == UnitKind::Hamster)
    }

    pub fn order_attack(&mut self, units: &[UnitId], target: Target) {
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

    /// Health of the building without damage.
    pub fn full_building_health(&self, building: &Building) -> u32 {
        let rules = &self.simulation.rules().buildings;
        rules.values(building.kind).health()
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
    fn hamsters_work_where_other_units_only_drive() {
        let map = Map::from_ron(
            r#"(
                terrain: [
                    "............", "............", "..........**", "..........**", "............",
                    "............", "............", "............",
                ],
                units: [
                    (side: Blue, unit: Hamster, cell: (7, 1)),
                    (side: Blue, unit: Spitzmaus, cell: (7, 6)),
                ],
                buildings: [(side: Blue, building: Raffinerie, cell: (1, 2))],
            )"#,
        )
        .unwrap();
        let (_, rules) = first_match();
        let mut battle = Battle::new(map, rules);
        let [hamster, spitzmaus] = [0, 1].map(UnitId);
        let refinery = battle.simulation.buildings()[0].id;
        let [field, building, ground] = [(10, 3), (4, 4), (7, 4)].map(Cell::from);

        for (to, expected) in [
            (
                field,
                Some(Command::Harvest {
                    unit: hamster,
                    cell: field,
                }),
            ),
            (
                building,
                Some(Command::Unload {
                    unit: hamster,
                    refinery,
                }),
            ),
            (ground, None),
        ] {
            battle.order_move(&[hamster, spitzmaus], to);
            let orders = battle.take_orders();
            assert_eq!(orders.len(), 2, "{to}");
            let moves = |id| {
                let mut orders = orders.iter();
                orders.any(|order| matches!(order, Command::Move { unit, .. } if *unit == id))
            };
            assert!(moves(spitzmaus), "{to}");
            match expected {
                Some(command) => assert!(orders.contains(&command), "{to}"),
                None => assert!(moves(hamster), "{to}"),
            }
        }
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
