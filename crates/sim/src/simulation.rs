//! State of a match and the step that advances it.

use std::collections::VecDeque;

use fixed::types::I32F32;

use crate::angle::Angle;
use crate::buildings::{Building, BuildingId, BuildingKind};
use crate::checksum::checksum;
use crate::combat::{fight, follow_orders};
use crate::construction::{ConstructionYard, Site, buildable_cells};
use crate::flimmer::{FlimmerCell, grow};
use crate::group;
use crate::harvest::{find_dock, find_field, harvest};
use crate::map::{Cell, Map, StartBuilding, StartUnit, Terrain};
use crate::occupancy::{Obstacles, Place, are_close, free_place, new_place};
use crate::path::{find_path, is_path_open};
use crate::power::Power;
use crate::random::Random;
use crate::rules::Rules;
use crate::status::ProductStatus;
use crate::training::Training;
use crate::units::{Side, UnitKind, UnitRules, WeaponKind};

pub const STEPS_PER_SECOND: u32 = 20;

/// Further searches wait for the next step, so that orders to a large group do not hold up the game.
pub const PATH_SEARCHES_PER_STEP: usize = 8;

/// Steps that a unit waits in front of an occupied cell before it searches for another path.
const WAITING_STEPS: u32 = STEPS_PER_SECOND;

/// After this many searches without getting anywhere, a unit no longer expects waiting units to drive on. This ends
/// jams in which units wait for each other.
const PATIENT_SEARCHES: u32 = 5;

/// Steps that a unit drives behind a slower one before it searches for a way past it.
const FOLLOWING_STEPS: u32 = STEPS_PER_SECOND;

/// Cells on the path of a slower unit that an overtaking unit avoids.
const OVERTAKING_CELLS: usize = 6;

/// A point on the map in cells. The centre of cell (0, 0) is (0.5, 0.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: I32F32,
    pub y: I32F32,
}

impl Position {
    pub(crate) fn centre_of(cell: Cell) -> Self {
        let half = I32F32::lit("0.5");
        Self {
            x: I32F32::from(cell.x) + half,
            y: I32F32::from(cell.y) + half,
        }
    }

    pub fn cell(self) -> Cell {
        Cell {
            x: self.x.to_num(),
            y: self.y.to_num(),
        }
    }
}

pub(crate) fn length(x: I32F32, y: I32F32) -> I32F32 {
    let square = |value: I32F32| i128::from(value.to_bits()).pow(2);
    // The root of a sum of squared bit patterns is again a bit pattern with 32 fractional bits.
    I32F32::from_bits((square(x) + square(y)).isqrt() as i64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitId(pub u32);

/// Something that units can attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Unit(UnitId),
    Building(BuildingId),
}

/// What a unit does until it has finished. A plain move needs no order, because the goal of the unit is enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Order {
    /// Destroy this enemy.
    Attack(Target),
    /// Drive to the cell, but halt as long as enemies are in range.
    AttackMove { to: Cell, is_halted: bool },
    /// Start to harvest as soon as the side of the Hamster has a refinery.
    AwaitRefinery,
    /// Harvest Flimmer until the Hamster is full, and then unload it.
    Harvest,
    /// Unload at a refinery, and then harvest again.
    Unload,
}

/// Units that were sent on an attack move together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Group {
    /// Step in which they got the order. It tells this group from earlier ones with the same first unit.
    since: u32,
    first: UnitId,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Unit {
    pub id: UnitId,
    pub side: Side,
    pub kind: UnitKind,
    pub position: Position,
    pub health: u32,
    /// Enemy at which the unit aims.
    pub target: Option<Target>,
    /// Direction of the turret, or `None` if the unit has none.
    pub turret: Option<Angle>,
    /// Direction in which the unit last drove.
    pub(crate) course: Angle,
    pub(crate) order: Option<Order>,
    /// Amount of Flimmer on board. Only Hamsters have a load.
    pub load: u32,
    /// Cell of the field to which a Hamster returns after unloading.
    pub(crate) field: Option<Cell>,
    group: Option<Group>,
    /// Speed on a free road in cells per step. All units of a group drive as fast as the slowest one.
    pub(crate) pace: I32F32,
    /// Steps until the unit may search a new path to the enemy that it follows, or to a field or a refinery.
    pub(crate) steps_to_chase: u32,
    /// Steps until the weapon is loaded.
    pub(crate) reload_steps: u16,
    /// Place where the unit stands, or that it is leaving.
    pub(crate) place: Place,
    /// Place that the unit has reserved and is driving to.
    next: Option<Place>,
    /// Cells that the unit still has to pass after `next`.
    path: VecDeque<Cell>,
    pub(crate) goal: Option<Cell>,
    /// Whether the unit is in the queue for a path search.
    awaits_path: bool,
    /// Steps since the unit was stopped by others.
    waited_steps: u32,
    /// Searches since the unit last reserved a place.
    futile_searches: u32,
    /// Speed of a slower unit ahead, in cells per step.
    speed_limit: Option<I32F32>,
    /// Steps since the unit began to follow slower ones.
    following_steps: u32,
    /// Whether the next path search looks for a way past slower units.
    pub(crate) wants_to_overtake: bool,
}

impl Unit {
    fn new(id: UnitId, start: &StartUnit, rules: &UnitRules) -> Self {
        let place = Place::at_start(start.unit, start.cell);
        let values = rules.values(start.unit);
        // The sides start opposite each other.
        let course = match start.side {
            Side::Blue => Angle::EAST,
            Side::Red => Angle::WEST,
        };
        let has_turret = values
            .weapon()
            .is_some_and(|weapon| weapon.turret_turn_per_step().is_some());
        Self {
            id,
            side: start.side,
            kind: start.unit,
            position: place.position(),
            health: values.health(),
            target: None,
            turret: has_turret.then_some(course),
            course,
            // Hamsters start to work on their own.
            order: (start.unit == UnitKind::Hamster).then_some(Order::AwaitRefinery),
            load: 0,
            field: None,
            group: None,
            pace: values.speed_cells_per_step(),
            steps_to_chase: 0,
            reload_steps: 0,
            place,
            next: None,
            path: VecDeque::new(),
            goal: None,
            awaits_path: false,
            waited_steps: 0,
            futile_searches: 0,
            speed_limit: None,
            following_steps: 0,
            wants_to_overtake: false,
        }
    }

    /// Whether the unit still has to carry out a command, even if it is waiting at the moment.
    pub fn is_moving(&self) -> bool {
        self.goal.is_some()
    }

    /// Forgets the path. A moving unit still drives to its reserved place, because it cannot stand between two cells.
    pub(crate) fn stop(&mut self) {
        self.path.clear();
        self.goal = self.next.map(|place| place.cell);
        self.waited_steps = 0;
        self.futile_searches = 0;
        self.speed_limit = None;
        self.following_steps = 0;
        self.wants_to_overtake = false;
    }

    /// Sends the unit to this cell as soon as its path has been searched.
    pub(crate) fn head_for(&mut self, goal: Cell, path_requests: &mut VecDeque<UnitId>) {
        self.goal = Some(goal);
        self.futile_searches = 0;
        if !self.awaits_path {
            self.awaits_path = true;
            path_requests.push_back(self.id);
        }
    }

    /// Gives a Hamster an order and sends it to this cell. Without a cell, it halts and looks for one later.
    fn start_work(
        &mut self,
        order: Order,
        goal: Option<Cell>,
        path_requests: &mut VecDeque<UnitId>,
    ) {
        self.order = Some(order);
        self.group = None;
        self.steps_to_chase = 0;
        match goal {
            Some(goal) => self.head_for(goal, path_requests),
            None => self.stop(),
        }
    }

    /// Whether other units block the way.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waited_steps > 0
    }

    /// Whether the unit still expects that waiting units will drive on.
    pub(crate) fn is_patient(&self) -> bool {
        self.futile_searches < PATIENT_SEARCHES
    }

    /// The cells that a unit has to avoid if it wants to overtake this one.
    pub(crate) fn cells_ahead(&self) -> impl Iterator<Item = Cell> {
        let path = self.path.iter().take(OVERTAKING_CELLS).copied();
        self.places().map(|place| place.cell).chain(path)
    }

    /// The places that no other unit may use.
    pub(crate) fn places(&self) -> impl Iterator<Item = Place> {
        std::iter::once(self.place).chain(self.next)
    }

    /// Moves towards the reserved place. Returns the rest of the distance if the unit arrives there.
    fn approach(&mut self, next: Place, distance: I32F32) -> Option<I32F32> {
        let target = next.position();
        let (dx, dy) = (target.x - self.position.x, target.y - self.position.y);
        let to_target = length(dx, dy);
        self.course = Angle::between(self.position, target).unwrap_or(self.course);
        if to_target > distance {
            self.position.x += dx * distance / to_target;
            self.position.y += dy * distance / to_target;
            return None;
        }
        self.position = target;
        self.place = next;
        self.next = None;
        Some(distance - to_target)
    }
}

/// Returns the speed of the slowest unit that blocks this cell and drives slower than the unit with this index.
fn slower_speed_ahead(units: &[Unit], index: usize, cell: Cell) -> Option<I32F32> {
    let unit = &units[index];
    units
        .iter()
        .filter(|other| other.is_moving() && !other.is_waiting() && other.pace < unit.pace)
        .filter(|other| {
            other
                .places()
                .any(|place| are_close((unit.kind, cell), (other.kind, place.cell)))
        })
        .map(|other| other.pace)
        .min()
}

/// Lets the units of a group drive at the speed of the slowest one that is still alive and has no other order.
fn set_paces(units: &mut [Unit], rules: &UnitRules) {
    let speed = |unit: &Unit| rules.values(unit.kind).speed_cells_per_step();
    let paces: Vec<_> = units
        .iter()
        .map(|unit| {
            let others = units
                .iter()
                .filter(|other| unit.group.is_some() && other.group == unit.group);
            others.map(speed).fold(speed(unit), I32F32::min)
        })
        .collect();
    for (unit, pace) in units.iter_mut().zip(paces) {
        unit.pace = pace;
    }
}

/// Place of the unit in the list, or `None` if it is no Hamster or no longer exists.
fn find_hamster(units: &[Unit], id: UnitId) -> Option<usize> {
    units
        .iter()
        .position(|unit| unit.id == id && unit.kind == UnitKind::Hamster)
}

/// Moves a unit along its path by one step. It enters a cell only after it has reserved a place there.
fn drive(units: &mut [Unit], index: usize) {
    let pace = units[index].pace;
    let mut distance = units[index]
        .speed_limit
        .map_or(pace, |limit| limit.min(pace));
    loop {
        if let Some(next) = units[index].next {
            // Without the rest, units would lose time at every cell.
            match units[index].approach(next, distance) {
                Some(rest) => distance = rest,
                None => return,
            }
        }
        let Some(&cell) = units[index].path.front() else {
            let unit = &mut units[index];
            unit.waited_steps = 0;
            unit.speed_limit = None;
            if !unit.awaits_path {
                unit.goal = None;
            }
            return;
        };
        let Some(place) = free_place(units, index, cell) else {
            let limit = slower_speed_ahead(units, index, cell);
            let unit = &mut units[index];
            unit.speed_limit = limit;
            unit.waited_steps += 1;
            return;
        };
        // Looking one cell further lets the unit slow down before it would have to stop.
        let limit = match units[index].path.get(1) {
            Some(&cell) if free_place(units, index, cell).is_none() => {
                slower_speed_ahead(units, index, cell)
            }
            _ => None,
        };
        let unit = &mut units[index];
        unit.next = Some(place);
        unit.path.pop_front();
        unit.waited_steps = 0;
        unit.futile_searches = 0;
        unit.speed_limit = limit;
        if limit.is_none() {
            unit.following_steps = 0;
        }
    }
}

/// The only way to influence a running match, for players and the computer opponent alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Move {
        unit: UnitId,
        to: Cell,
    },
    /// The unit follows the target until it is in range, and fires until the target is destroyed.
    Attack {
        unit: UnitId,
        target: Target,
    },
    /// The unit drives to the cell, but halts and fires as long as enemies are in range. Unarmed units just drive.
    ///
    /// Units that get this command in the same step with the same `group` stay together: they drive as fast as the
    /// slowest of them. `group` is the first unit of the group.
    AttackMove {
        unit: UnitId,
        to: Cell,
        group: UnitId,
    },
    /// The Hamster harvests at this cell of a field or close to it, and goes on working on its own. If it is full, it
    /// unloads first.
    Harvest {
        unit: UnitId,
        cell: Cell,
    },
    /// The Hamster unloads at this refinery of its side and then goes on harvesting.
    Unload {
        unit: UnitId,
        refinery: BuildingId,
    },
    /// The unit forgets its orders and halts in the next cell. It still fires at enemies in range.
    Stop {
        unit: UnitId,
    },
    /// The side begins to construct this building, if it can.
    Construct {
        side: Side,
        building: BuildingKind,
    },
    /// The side places a building that is ready, if the [`Site`] is valid. A Raffinerie comes with a Hamster.
    Place {
        side: Side,
        building: BuildingKind,
        /// The north-western cell.
        cell: Cell,
    },
    /// The side gives up this building before it is placed, and gets back what it has paid.
    CancelConstruction {
        side: Side,
        building: BuildingKind,
    },
    /// The side orders this unit, if it can.
    Train {
        side: Side,
        unit: UnitKind,
    },
    /// The side gives up the last unit of this type that it has ordered, and gets back what it has paid.
    CancelTraining {
        side: Side,
        unit: UnitKind,
    },
    /// New units from this type of building drive to the cell.
    SetRallyPoint {
        side: Side,
        building: BuildingKind,
        cell: Cell,
    },
}

/// A shot that has hit its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    pub shooter: UnitId,
    pub target: Target,
    pub weapon: WeaponKind,
}

/// Everything that changes during a match. The checksum covers all of it.
#[derive(Clone, Debug, Hash)]
struct State {
    step: u32,
    random: Random,
    units: Vec<Unit>,
    /// Number of the next new unit. Numbers of dead units are not used again.
    next_unit: UnitId,
    buildings: Vec<Building>,
    /// Number of the next new building. Numbers of destroyed buildings are not used again.
    next_building: BuildingId,
    /// New refineries whose Hamster has not found room beside them yet.
    refineries_with_hamster: Vec<BuildingId>,
    /// The cells of all fields, row by row.
    flimmer: Vec<FlimmerCell>,
    /// Credits of each [`Side`].
    credits: [u32; 2],
    /// Construction yard of each [`Side`].
    construction_yards: [ConstructionYard; 2],
    /// Ordered units of each [`Side`].
    training: [Training; 2],
    /// Units that need a path, in the order in which they asked for it.
    path_requests: VecDeque<UnitId>,
}

#[derive(Clone, Debug)]
pub struct Simulation {
    map: Map,
    rules: Rules,
    state: State,
    /// Only for the display. They do not change the match, so they are not part of the state.
    shots: Vec<Shot>,
}

impl Simulation {
    /// Places the start units and the buildings of the map and numbers each kind in this order, starting at 0. All
    /// Flimmer fields are full.
    pub fn new(map: Map, rules: Rules, seed: u64) -> Self {
        let units: Vec<_> = (0..)
            .zip(map.start_units())
            .map(|(id, start)| Unit::new(UnitId(id), start, &rules.units))
            .collect();
        let buildings: Vec<_> = (0..)
            .zip(map.buildings())
            .map(|(id, start)| Building::new(BuildingId(id), start, &rules.buildings))
            .collect();
        // Units and buildings fit on a map, so the numbers do not overflow.
        let next_unit = UnitId(units.len() as u32);
        let next_building = BuildingId(buildings.len() as u32);
        let flimmer = map
            .cells_row_by_row()
            .filter(|cell| map.terrain(cell.x.into(), cell.y.into()) == Some(Terrain::Flimmer))
            .map(|cell| FlimmerCell {
                cell,
                amount: rules.flimmer.amount_per_cell(),
            })
            .collect();
        let credits = [map.start_credits(); 2];
        Self {
            map,
            rules,
            state: State {
                step: 0,
                random: Random::new(seed),
                units,
                next_unit,
                buildings,
                next_building,
                refineries_with_hamster: Vec::new(),
                flimmer,
                credits,
                construction_yards: Default::default(),
                training: Default::default(),
                path_requests: VecDeque::new(),
            },
            shots: Vec::new(),
        }
    }

    /// Applies the commands in the given order and then advances the match by one step.
    pub fn advance(&mut self, commands: &[Command]) {
        for command in commands {
            self.apply(*command);
        }
        follow_orders(
            &mut self.state.units,
            &self.state.buildings,
            &self.rules.units,
            &mut self.state.path_requests,
        );
        harvest(
            &self.map,
            &mut self.state.units,
            &self.state.buildings,
            &mut self.state.flimmer,
            &self.rules.flimmer,
            &mut self.state.credits,
            &mut self.state.path_requests,
        );
        self.produce();
        self.bring_out_new_units();
        set_paces(&mut self.state.units, &self.rules.units);
        self.search_paths();
        for index in 0..self.state.units.len() {
            let unit = &mut self.state.units[index];
            if unit.speed_limit.is_some() && !unit.is_waiting() {
                unit.following_steps += 1;
                if unit.following_steps >= FOLLOWING_STEPS && !unit.awaits_path {
                    unit.awaits_path = true;
                    unit.wants_to_overtake = true;
                    unit.following_steps = 0;
                    self.state.path_requests.push_back(unit.id);
                }
            }
            drive(&mut self.state.units, index);
            let unit = &mut self.state.units[index];
            if unit.waited_steps >= WAITING_STEPS && !unit.awaits_path {
                unit.awaits_path = true;
                unit.futile_searches += 1;
                self.state.path_requests.push_back(unit.id);
            }
        }
        self.shots = fight(
            &self.map,
            &mut self.state.units,
            &mut self.state.buildings,
            &self.rules.units,
        );
        self.remove_ruins();
        self.state.step += 1;
        grow(
            &mut self.state.flimmer,
            self.state.step,
            &self.rules.flimmer,
        );
    }

    /// Continues the construction and the training of both sides.
    fn produce(&mut self) {
        for side in [Side::Blue, Side::Red] {
            if !self
                .power(side)
                .lets_produce(self.state.step, &self.rules.buildings)
            {
                continue;
            }
            self.state.construction_yards[side as usize].advance(
                side,
                &self.state.buildings,
                &self.rules.buildings,
                &mut self.state.credits[side as usize],
            );
            self.state.training[side as usize].advance(
                side,
                &self.state.buildings,
                &self.rules.units,
                &mut self.state.credits[side as usize],
            );
        }
    }

    /// Lets finished units and the Hamsters of new refineries appear on the map, if there is room.
    fn bring_out_new_units(&mut self) {
        for side in [Side::Blue, Side::Red] {
            for kind in self.state.training[side as usize].finished(&self.rules.units) {
                let exit = self
                    .state
                    .buildings
                    .iter()
                    .filter(|building| building.side == side && building.kind == kind.trained_in())
                    .find_map(|building| self.find_exit(kind, building));
                let Some(unit) = exit else {
                    continue;
                };
                let id = self.add_unit(unit);
                self.state.training[side as usize].release(kind);
                let rally_point = self.training(side).rally_point(kind.trained_in());
                if let Some(cell) = rally_point
                    && kind != UnitKind::Hamster
                {
                    for command in self.group_move(&[id], cell) {
                        self.apply(command);
                    }
                }
            }
        }
        for id in std::mem::take(&mut self.state.refineries_with_hamster) {
            let mut buildings = self.state.buildings.iter();
            let Some(refinery) = buildings.find(|building| building.id == id) else {
                continue;
            };
            match self.find_exit(UnitKind::Hamster, refinery) {
                Some(hamster) => {
                    self.add_unit(hamster);
                }
                None => self.state.refineries_with_hamster.push(id),
            }
        }
    }

    /// Creates a unit on the best free cell beside the building, or `None` if there is none.
    fn find_exit(&self, kind: UnitKind, building: &Building) -> Option<Unit> {
        let exits = building.exits(kind);
        let place = exits
            .into_iter()
            .filter(|cell| self.map.is_open_to(kind, *cell))
            .find_map(|cell| new_place(&self.state.units, kind, cell))?;
        let start = StartUnit {
            side: building.side,
            unit: kind,
            cell: place.cell,
        };
        let mut unit = Unit::new(self.state.next_unit, &start, &self.rules.units);
        unit.place = place;
        unit.position = place.position();
        Some(unit)
    }

    fn add_unit(&mut self, unit: Unit) -> UnitId {
        let id = unit.id;
        self.state.next_unit = UnitId(id.0 + 1);
        self.state.units.push(unit);
        id
    }

    /// Places a building that is ready. Units whose way leads through it search for another one.
    fn place(&mut self, side: Side, building: BuildingKind, cell: Cell) {
        let yard = &self.state.construction_yards[side as usize];
        if !yard.can_place(building, side, &self.state.buildings)
            || !self.site(side, building, cell).is_valid()
        {
            return;
        }
        self.state.construction_yards[side as usize].release(building);
        let id = self.state.next_building;
        self.state.next_building = BuildingId(id.0 + 1);
        let start = StartBuilding {
            side,
            building,
            cell,
        };
        let building = Building::new(id, &start, &self.rules.buildings);
        self.map.occupy(building.cells());
        if building.kind == BuildingKind::Raffinerie {
            self.state.refineries_with_hamster.push(id);
        }
        self.state.buildings.push(building);

        for unit in &mut self.state.units {
            let from = unit.next.unwrap_or(unit.place).cell;
            let is_open = is_path_open(&self.map, unit.kind, from, unit.path.iter().copied());
            if let Some(goal) = unit.goal
                && !is_open
            {
                // The search can take several steps, and until then the unit must not go on.
                unit.path.clear();
                unit.head_for(goal, &mut self.state.path_requests);
            }
        }
    }

    /// Removes destroyed buildings and lets units drive through their cells.
    fn remove_ruins(&mut self) {
        for ruin in self.state.buildings.extract_if(.., |b| b.health == 0) {
            self.map.open(ruin.cells());
        }
    }

    /// Commands that send several units to a common goal, each to a cell of its own.
    pub fn group_move(&self, units: &[UnitId], to: Cell) -> Vec<Command> {
        group::spread(&self.map, &self.state.units, units, to)
            .into_iter()
            .map(|(unit, to)| Command::Move { unit, to })
            .collect()
    }

    /// Like [`Simulation::group_move`], but the units stay together and attack the enemies on their way.
    pub fn group_attack_move(&self, units: &[UnitId], to: Cell) -> Vec<Command> {
        let spots = group::spread(&self.map, &self.state.units, units, to);
        let Some(&(group, _)) = spots.first() else {
            return Vec::new();
        };
        spots
            .into_iter()
            .map(|(unit, to)| Command::AttackMove { unit, to, group })
            .collect()
    }

    /// Commands for the attacks that the map plans for the next step.
    pub fn planned_attacks(&self) -> Vec<Command> {
        self.map
            .attacks()
            .iter()
            .filter(|attack| u32::from(attack.after_seconds) * STEPS_PER_SECOND == self.state.step)
            .flat_map(|attack| {
                // Like in `new`, the number of a unit is its place in the map file.
                let units: Vec<_> = (0..)
                    .map(UnitId)
                    .zip(self.map.start_units())
                    .filter(|(_, start)| attack.units.contains(&start.cell))
                    .map(|(id, _)| id)
                    .collect();
                self.group_attack_move(&units, attack.to)
            })
            .collect()
    }

    /// Ignores commands to units that no longer exist, because a unit can die between the click and this step.
    fn apply(&mut self, command: Command) {
        match command {
            Command::Move { unit, to } | Command::AttackMove { unit, to, .. } => {
                if self.map.terrain(to.x.into(), to.y.into()).is_none() {
                    return;
                }
                let Some(unit) = self.state.units.iter_mut().find(|u| u.id == unit) else {
                    return;
                };
                let is_armed = self.rules.units.values(unit.kind).weapon().is_some();
                unit.group = match command {
                    Command::AttackMove { group, .. } => Some(Group {
                        since: self.state.step,
                        first: group,
                    }),
                    _ => None,
                };
                unit.order = (unit.group.is_some() && is_armed).then_some(Order::AttackMove {
                    to,
                    is_halted: false,
                });
                unit.head_for(to, &mut self.state.path_requests);
            }
            Command::Attack { unit, target } => {
                let State {
                    units, buildings, ..
                } = &mut self.state;
                let target_side = match target {
                    Target::Unit(id) => units.iter().find(|u| u.id == id).map(|u| u.side),
                    Target::Building(id) => buildings.iter().find(|b| b.id == id).map(|b| b.side),
                };
                let Some(target_side) = target_side else {
                    return;
                };
                let Some(unit) = units.iter_mut().find(|u| u.id == unit) else {
                    return;
                };
                if unit.side == target_side || self.rules.units.values(unit.kind).weapon().is_none()
                {
                    return;
                }
                unit.order = Some(Order::Attack(target));
                unit.group = None;
                unit.steps_to_chase = 0;
            }
            Command::Harvest { unit, cell } => {
                let State {
                    units,
                    buildings,
                    flimmer,
                    path_requests,
                    ..
                } = &mut self.state;
                let Some(index) = find_hamster(units, unit) else {
                    return;
                };
                if self.map.terrain(cell.x.into(), cell.y.into()) != Some(Terrain::Flimmer) {
                    return;
                }
                let rules = &self.rules.flimmer;
                let field = find_field(&self.map, units, index, flimmer, rules, cell);
                let field = field.unwrap_or(cell);
                let (order, goal) = if units[index].load < rules.hamster_capacity() {
                    (Order::Harvest, Some(field))
                } else {
                    let dock = find_dock(&self.map, units, index, buildings, None);
                    (Order::Unload, dock)
                };
                units[index].field = Some(field);
                units[index].start_work(order, goal, path_requests);
            }
            Command::Unload { unit, refinery } => {
                let State {
                    units,
                    buildings,
                    path_requests,
                    ..
                } = &mut self.state;
                let Some(index) = find_hamster(units, unit) else {
                    return;
                };
                let is_own_refinery = buildings.iter().any(|building| {
                    building.id == refinery
                        && building.side == units[index].side
                        && building.kind == BuildingKind::Raffinerie
                });
                if !is_own_refinery {
                    return;
                }
                let dock = find_dock(&self.map, units, index, buildings, Some(refinery));
                units[index].start_work(Order::Unload, dock, path_requests);
            }
            Command::Stop { unit } => {
                if let Some(unit) = self.state.units.iter_mut().find(|u| u.id == unit) {
                    unit.order = None;
                    unit.group = None;
                    unit.stop();
                }
            }
            Command::Construct { side, building } => {
                let rules = &self.rules.buildings;
                let yard = &mut self.state.construction_yards[side as usize];
                yard.begin(building, side, &self.state.buildings, rules);
            }
            Command::Place {
                side,
                building,
                cell,
            } => self.place(side, building, cell),
            Command::CancelConstruction { side, building } => {
                let yard = &mut self.state.construction_yards[side as usize];
                let refund = yard.cancel(building, &self.rules.buildings);
                self.state.credits[side as usize] += refund;
            }
            Command::Train { side, unit } => {
                self.state.training[side as usize].order(unit, side, &self.state.buildings);
            }
            Command::SetRallyPoint {
                side,
                building,
                cell,
            } => {
                if self.map.terrain(cell.x.into(), cell.y.into()).is_some() {
                    self.state.training[side as usize].set_rally_point(building, cell);
                }
            }
            Command::CancelTraining { side, unit } => {
                let refund = self.state.training[side as usize].cancel(unit, &self.rules.units);
                self.state.credits[side as usize] += refund;
            }
        }
    }

    fn search_paths(&mut self) {
        for _ in 0..PATH_SEARCHES_PER_STEP {
            let Some(id) = self.state.path_requests.pop_front() else {
                return;
            };
            let units = &mut self.state.units;
            let Some(index) = units.iter().position(|unit| unit.id == id) else {
                continue;
            };
            let obstacles = Obstacles::for_unit(&self.map, units, index);
            let unit = &mut units[index];
            unit.awaits_path = false;
            unit.wants_to_overtake = false;
            unit.waited_steps = 0;
            if let Some(goal) = unit.goal {
                // A moving unit first reaches its reserved place.
                let start = unit.next.unwrap_or(unit.place).cell;
                unit.path = find_path(&self.map, unit.kind, &obstacles, start, goal).into();
            }
        }
    }

    /// Number of steps since the start of the match.
    pub fn step(&self) -> u32 {
        self.state.step
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn units(&self) -> &[Unit] {
        &self.state.units
    }

    pub fn buildings(&self) -> &[Building] {
        &self.state.buildings
    }

    /// The cells of all Flimmer fields, also the empty ones, row by row.
    pub fn flimmer(&self) -> &[FlimmerCell] {
        &self.state.flimmer
    }

    pub fn credits(&self, side: Side) -> u32 {
        self.state.credits[side as usize]
    }

    pub fn power(&self, side: Side) -> Power {
        Power::of(side, &self.state.buildings, &self.rules.buildings)
    }

    /// Buildings that this side has ordered and not placed yet.
    pub fn construction_yard(&self, side: Side) -> &ConstructionYard {
        &self.state.construction_yards[side as usize]
    }

    /// What this side can do with a type of building. `None` if nobody can construct it.
    pub fn building_status(&self, side: Side, kind: BuildingKind) -> Option<ProductStatus> {
        self.construction_yard(side).status(
            kind,
            side,
            &self.state.buildings,
            &self.rules.buildings,
            self.credits(side),
        )
    }

    /// What this side can do with a type of unit.
    pub fn unit_status(&self, side: Side, kind: UnitKind) -> ProductStatus {
        self.training(side).status(
            kind,
            side,
            &self.state.buildings,
            &self.rules.units,
            self.credits(side),
        )
    }

    /// Units that this side has ordered.
    pub fn training(&self, side: Side) -> &Training {
        &self.state.training[side as usize]
    }

    /// Checks whether this side could place a building with this north-western cell. It need not be ready.
    pub fn site(&self, side: Side, building: BuildingKind, cell: Cell) -> Site {
        Site::check(
            (side, building, cell),
            &self.map,
            &self.state.units,
            &self.state.buildings,
            &self.rules.buildings,
        )
    }

    /// All cells on which this side can build. A building can stand where it covers no others.
    pub fn buildable_cells(&self, side: Side) -> Vec<Cell> {
        buildable_cells(
            side,
            &self.map,
            &self.state.units,
            &self.state.buildings,
            &self.rules.buildings,
        )
    }

    /// Shots of the last step. Units and buildings that they have destroyed no longer exist.
    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }

    /// Checksum of everything that changes during a match. The map and the rules are not part of it.
    pub fn checksum(&self) -> u64 {
        checksum(&self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::rules_of_the_game;
    use crate::units::rules_text;

    const START: Cell = Cell { x: 1, y: 1 };

    /// The unit with the number 0 moves two cells per second, the one with the number 1 half as fast.
    fn simulation() -> Simulation {
        let map = Map::from_ron(
            r#"(
                terrain: [
                    "............", "............", "............", "............", "............",
                    "............", "............", "............", "............", "............",
                ],
                units: [
                    (side: Blue, unit: Spitzmaus, cell: (1, 1)),
                    (side: Red, unit: Hamster, cell: (1, 8)),
                ],
            )"#,
        )
        .unwrap();
        let rules = Rules {
            units: UnitRules::from_ron(&rules_text([60, 1, 1, 120, 1])).unwrap(),
            ..rules_of_the_game()
        };
        Simulation::new(map, rules, 1)
    }

    fn move_to(x: u16, y: u16) -> Command {
        Command::Move {
            unit: UnitId(0),
            to: Cell { x, y },
        }
    }

    #[test]
    fn unit_covers_the_same_distance_in_every_direction() {
        for (x, y, dx, dy) in [(5, 5, "0.0707107", "0.0707107"), (6, 1, "0.1", "0")] {
            let mut simulation = simulation();
            simulation.advance(&[move_to(x, y)]);

            let position = simulation.units()[0].position;
            let start = Position::centre_of(START);
            let tolerance = I32F32::lit("0.000001");
            assert!((position.x - start.x - I32F32::lit(dx)).abs() < tolerance);
            assert!((position.y - start.y - I32F32::lit(dy)).abs() < tolerance);
        }
    }

    #[test]
    fn unit_stops_exactly_at_its_target() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(4, 5)]);
        // Three diagonal cells and a straight one are 5.24 cells. At 0.1 cells per step, they take 53 steps.
        for _ in 1..52 {
            simulation.advance(&[]);
        }
        assert!(simulation.units()[0].is_moving());
        simulation.advance(&[]);

        let unit = &simulation.units()[0];
        assert_eq!(unit.position, Position::centre_of(Cell { x: 4, y: 5 }));
        assert!(!unit.is_moving());
    }

    #[test]
    fn turns_off_at_the_next_cell_after_a_new_command() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(6, 1)]);
        simulation.advance(&[move_to(2, 4)]);
        for _ in 2..15 {
            simulation.advance(&[]);
        }

        // One cell to the east and half a cell to the south.
        let position = simulation.units()[0].position;
        let tolerance = I32F32::lit("0.000001");
        assert!((position.x - I32F32::lit("2.5")).abs() < tolerance);
        assert!((position.y - I32F32::lit("2")).abs() < tolerance);
    }

    #[test]
    fn searches_only_a_limited_number_of_paths_per_step() {
        const UNITS: u16 = 10;
        let row = ".".repeat(UNITS.into());
        let units: String = (0..UNITS)
            .map(|x| format!("(side: Blue, unit: Wehrpflichtiger, cell: ({x}, 0)),"))
            .collect();
        let map = Map::from_ron(&format!(
            "(terrain: [{row:?}, {row:?}, {row:?}], units: [{units}])"
        ))
        .unwrap();
        let mut simulation = Simulation::new(map, simulation().rules, 1);
        let commands: Vec<_> = (0..UNITS)
            .map(|x| Command::Move {
                unit: UnitId(x.into()),
                to: Cell { x, y: 2 },
            })
            .collect();
        let start = simulation.units().to_vec();
        let moved = |simulation: &Simulation| {
            let pairs = simulation.units().iter().zip(&start);
            pairs
                .filter(|(unit, start)| unit.position != start.position)
                .count()
        };

        simulation.advance(&commands);
        assert_eq!(moved(&simulation), PATH_SEARCHES_PER_STEP);
        simulation.advance(&[]);
        assert_eq!(moved(&simulation), usize::from(UNITS));
    }

    #[test]
    fn last_command_to_a_unit_wins() {
        let mut simulation = simulation();
        simulation.advance(&[move_to(4, 5), move_to(1, 4)]);

        assert_eq!(simulation.units()[0].goal, Some(Cell { x: 1, y: 4 }));
    }

    #[test]
    fn ignores_unknown_units_and_targets_outside_the_map() {
        let mut simulation = simulation();
        let unknown_unit = Command::Move {
            unit: UnitId(2),
            to: Cell { x: 4, y: 5 },
        };
        simulation.advance(&[unknown_unit, move_to(12, 0), move_to(0, 10)]);

        assert!(!simulation.units().iter().any(Unit::is_moving));
    }

    #[test]
    fn each_type_moves_at_its_own_speed() {
        let mut simulation = simulation();
        let slow_move = Command::Move {
            unit: UnitId(1),
            to: Cell { x: 6, y: 8 },
        };
        simulation.advance(&[move_to(6, 1), slow_move]);

        let [fast, slow] = [0, 1].map(|i| simulation.units()[i].position.x - I32F32::lit("1.5"));
        let tolerance = I32F32::lit("0.000001");
        assert!((fast - I32F32::lit("0.1")).abs() < tolerance);
        assert!((slow - I32F32::lit("0.05")).abs() < tolerance);
    }

    #[test]
    fn every_type_starts_at_its_cell_of_the_first_map() {
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = rules_of_the_game();
        let start_units = map.start_units().to_vec();
        let simulation = Simulation::new(map, rules, 1);

        assert_eq!(simulation.units().len(), start_units.len());
        for (unit, start) in simulation.units().iter().zip(&start_units) {
            assert_eq!((unit.side, unit.kind), (start.side, start.unit));
            assert_eq!(unit.position.cell(), start.cell);
        }
        for kind in [
            UnitKind::Hamster,
            UnitKind::Wehrpflichtiger,
            UnitKind::Raketentrupp,
            UnitKind::Spitzmaus,
            UnitKind::Vielfrass,
        ] {
            assert!(
                start_units.iter().any(|start| start.unit == kind),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn map_sends_its_units_on_an_attack_move_at_the_planned_time() {
        let map = Map::from_ron(
            r#"(
                terrain: ["..............", "..............", ".............."],
                units: [
                    (side: Blue, unit: Wehrpflichtiger, cell: (1, 1)),
                    (side: Red, unit: Wehrpflichtiger, cell: (12, 0)),
                    (side: Red, unit: Wehrpflichtiger, cell: (12, 2)),
                ],
                attacks: [(after_seconds: 2, units: [(12, 2)], to: (9, 2))],
            )"#,
        )
        .unwrap();
        let rules = rules_of_the_game();
        let mut simulation = Simulation::new(map, rules, 1);
        let attack = Command::AttackMove {
            unit: UnitId(2),
            to: Cell { x: 9, y: 2 },
            group: UnitId(2),
        };
        for step in 0..60 {
            let expected = if step == 40 { vec![attack] } else { Vec::new() };
            assert_eq!(simulation.planned_attacks(), expected, "step {step}");
            simulation.advance(&[]);
        }
    }

    /// A fast unit and a Raketentrupp that drive to the east on rows of their own.
    fn pair(fast: UnitKind) -> Simulation {
        let row = ".".repeat(40);
        let units = [(fast, (1, 1)), (UnitKind::Raketentrupp, (1, 4))];
        simulation_with(&[row.as_str(); 6], &units)
    }

    fn attack_together() -> [Command; 2] {
        [(0, 1), (1, 4)].map(|(unit, y)| Command::AttackMove {
            unit: UnitId(unit),
            to: Cell { x: 30, y },
            group: UnitId(0),
        })
    }

    #[test]
    fn group_stays_together_only_on_an_attack_move() {
        for fast in [UnitKind::Spitzmaus, UnitKind::Hamster] {
            let lead_after_200_steps = |commands: [Command; 2]| {
                let mut simulation = pair(fast);
                simulation.advance(&commands);
                for _ in 1..200 {
                    simulation.advance(&[]);
                }
                let [fast, slow] = [0, 1].map(|i| simulation.units()[i].position.x);
                // The Raketentrupp drives six cells in this time.
                assert!(slow > 5, "{slow}");
                fast - slow
            };
            let moves = [order(0, (30, 1)), order(1, (30, 4))];
            assert!(lead_after_200_steps(attack_together()) < 1, "{fast:?}");
            assert!(lead_after_200_steps(moves) > 3, "{fast:?}");
        }
    }

    #[test]
    fn group_drives_faster_without_its_slowest_unit() {
        let leave: [fn(&mut Simulation); 3] = [
            |simulation| simulation.advance(&[Command::Stop { unit: UnitId(1) }]),
            |simulation| simulation.advance(&[order(1, (1, 4))]),
            |simulation| simulation.state.units.truncate(1),
        ];
        let driven_in_40_steps = |simulation: &mut Simulation| {
            let before = simulation.units()[0].position.x;
            for _ in 0..40 {
                simulation.advance(&[]);
            }
            simulation.units()[0].position.x - before
        };
        for (case, leave) in leave.into_iter().enumerate() {
            let mut simulation = pair(UnitKind::Spitzmaus);
            simulation.advance(&attack_together());
            assert!(driven_in_40_steps(&mut simulation) < 2, "case {case}");
            leave(&mut simulation);
            assert!(driven_in_40_steps(&mut simulation) > 5, "case {case}");
        }
    }

    /// A blue unit to the west of a building.
    fn beside_a_building(kind: UnitKind, building: &str) -> Simulation {
        let map = Map::from_ron(&format!(
            r#"(
                terrain: {:?},
                units: [(side: Blue, unit: {kind:?}, cell: (1, 5))],
                buildings: [{building}],
            )"#,
            ["............."; 11]
        ))
        .unwrap();
        Simulation::new(map, rules_of_the_game(), 1)
    }

    #[test]
    fn units_drive_around_buildings() {
        let reaktor = "(side: Red, building: Reaktor, cell: (5, 4))";
        for (kind, gap) in [(UnitKind::Wehrpflichtiger, 0), (UnitKind::Vielfrass, 1)] {
            let mut simulation = beside_a_building(kind, reaktor);
            let goal = Cell { x: 11, y: 5 };
            simulation.advance(&[move_to(goal.x, goal.y)]);
            for _ in 0..30 * STEPS_PER_SECOND {
                simulation.advance(&[]);
                let Cell { x, y } = simulation.units()[0].position.cell();
                let is_too_close =
                    (5 - gap..8 + gap).contains(&x) && (4 - gap..7 + gap).contains(&y);
                assert!(!is_too_close, "{kind:?} at ({x}, {y})");
            }
            assert_eq!(simulation.units()[0].position.cell(), goal, "{kind:?}");
        }
    }

    #[test]
    fn buildings_start_undamaged_and_count_for_the_checksum() {
        let kind = UnitKind::Wehrpflichtiger;
        let simulation = beside_a_building(kind, "(side: Red, building: Kaserne, cell: (5, 4))");
        let building = Building {
            id: BuildingId(0),
            side: Side::Red,
            kind: BuildingKind::Kaserne,
            cell: Cell { x: 5, y: 4 },
            health: rules_of_the_game()
                .buildings
                .values(BuildingKind::Kaserne)
                .health(),
        };
        assert_eq!(simulation.buildings(), [building]);

        let other = beside_a_building(kind, "(side: Blue, building: Kaserne, cell: (5, 4))");
        assert_ne!(simulation.checksum(), other.checksum());
    }

    #[test]
    fn harvested_flimmer_grows_back_but_does_not_spread() {
        let mut simulation = simulation_with(&["*..", "..*"], &[]);
        let full = simulation.rules().flimmer.amount_per_cell();
        let growth_steps = simulation.rules().flimmer.growth_steps();
        let fields = |simulation: &Simulation| -> Vec<_> {
            let cells = simulation.flimmer().iter();
            cells
                .map(|flimmer| ((flimmer.cell.x, flimmer.cell.y), flimmer.amount))
                .collect()
        };
        assert_eq!(fields(&simulation), [((0, 0), full), ((2, 1), full)]);

        let untouched = simulation.checksum();
        assert_eq!(simulation.state.flimmer[1].harvest(full), full);
        assert_eq!(fields(&simulation), [((0, 0), full), ((2, 1), 0)]);
        assert_ne!(simulation.checksum(), untouched);

        for _ in 0..3 * growth_steps {
            simulation.advance(&[]);
        }
        assert_eq!(fields(&simulation), [((0, 0), full), ((2, 1), 3)]);
        for _ in 0..full * growth_steps {
            simulation.advance(&[]);
        }
        assert_eq!(fields(&simulation), [((0, 0), full), ((2, 1), full)]);
    }

    #[test]
    fn units_that_are_sent_together_form_one_group() {
        let simulation = pair(UnitKind::Spitzmaus);
        let commands = simulation.group_attack_move(&[UnitId(0), UnitId(1)], Cell { x: 30, y: 1 });
        assert_eq!(commands.len(), 2);
        for command in commands {
            assert!(
                matches!(command, Command::AttackMove { group, .. } if group == UnitId(0)),
                "{command:?}"
            );
        }
        assert!(simulation.group_attack_move(&[], START).is_empty());
    }

    const PLACE_REAKTOR: Command = Command::Place {
        side: Side::Blue,
        building: BuildingKind::Reaktor,
        cell: Cell { x: 8, y: 9 },
    };

    fn construct_reaktor(simulation: &mut Simulation) {
        let (side, building) = (Side::Blue, BuildingKind::Reaktor);
        simulation.advance(&[Command::Construct { side, building }]);
        while simulation.construction_yard(side).ready().is_empty() {
            assert!(simulation.construction_yard(side).current().is_some());
            simulation.advance(&[]);
        }
    }

    /// A blue base with a Reaktor that is ready. [`PLACE_REAKTOR`] puts it on the cells (8, 9) to (10, 11).
    fn with_a_ready_reaktor(units: &[(UnitKind, (u16, u16))]) -> Simulation {
        let units: String = units
            .iter()
            .map(|(kind, cell)| format!("(side: Blue, unit: {kind:?}, cell: {cell:?}),"))
            .collect();
        let map = Map::from_ron(&format!(
            "(
                terrain: {:?},
                credits: 5000,
                units: [{units}],
                buildings: [(side: Blue, building: Kommandantur, cell: (2, 9))],
            )",
            ["...................."; 21]
        ))
        .unwrap();
        let mut simulation = Simulation::new(map, rules_of_the_game(), 1);
        construct_reaktor(&mut simulation);
        simulation
    }

    #[test]
    fn placed_building_is_undamaged_and_leaves_the_yard() {
        let mut simulation = with_a_ready_reaktor(&[]);
        let too_far = Command::Place {
            side: Side::Blue,
            building: BuildingKind::Reaktor,
            cell: Cell { x: 15, y: 9 },
        };
        simulation.advance(&[too_far]);
        assert_eq!(simulation.buildings().len(), 1);

        simulation.advance(&[PLACE_REAKTOR, PLACE_REAKTOR]);
        let (side, kind) = (Side::Blue, BuildingKind::Reaktor);
        let expected = Building {
            id: BuildingId(1),
            side,
            kind,
            cell: Cell { x: 8, y: 9 },
            health: simulation.rules().buildings.values(kind).health(),
        };
        assert_eq!(simulation.buildings()[1..], [expected]);
        assert!(simulation.construction_yard(side).ready().is_empty());
        assert!(!simulation.map().is_passable(Cell { x: 10, y: 11 }));
    }

    #[test]
    fn numbers_of_destroyed_buildings_are_not_used_again() {
        let mut simulation = with_a_ready_reaktor(&[]);
        simulation.advance(&[PLACE_REAKTOR]);
        simulation.state.buildings[1].health = 0;
        simulation.advance(&[]);
        assert_eq!(simulation.buildings().len(), 1);

        construct_reaktor(&mut simulation);
        simulation.advance(&[PLACE_REAKTOR]);
        assert_eq!(simulation.buildings()[1].id, BuildingId(2));
    }

    /// A blue base whose Raffinerie is ready. The Flimmer lies in the south.
    fn with_a_ready_raffinerie() -> Simulation {
        let open = "....................";
        let rows = [&[open; 15][..], &["....****............"; 2], &[open; 4]].concat();
        let map = Map::from_ron(&format!(
            "(
                terrain: {rows:?},
                credits: 5000,
                buildings: [
                    (side: Blue, building: Kommandantur, cell: (2, 4)),
                    (side: Blue, building: Reaktor, cell: (2, 0)),
                ],
            )"
        ))
        .unwrap();
        let mut simulation = Simulation::new(map, rules_of_the_game(), 1);
        let (side, building) = (Side::Blue, BuildingKind::Raffinerie);
        simulation.advance(&[Command::Construct { side, building }]);
        while simulation.construction_yard(side).ready().is_empty() {
            assert!(simulation.construction_yard(side).current().is_some());
            simulation.advance(&[]);
        }
        simulation
    }

    const PLACE_RAFFINERIE: Command = Command::Place {
        side: Side::Blue,
        building: BuildingKind::Raffinerie,
        cell: Cell { x: 8, y: 4 },
    };

    #[test]
    fn placed_raffinerie_comes_with_one_hamster_that_starts_to_work() {
        let mut simulation = with_a_ready_raffinerie();
        simulation.advance(&[PLACE_RAFFINERIE]);
        assert_eq!(simulation.units().len(), 1);
        let hamster = &simulation.units()[0];
        assert_eq!(
            (hamster.side, hamster.kind),
            (Side::Blue, UnitKind::Hamster)
        );

        let credits = simulation.credits(Side::Blue);
        for _ in 0..3000 {
            simulation.advance(&[]);
        }
        assert_eq!(simulation.units().len(), 1);
        assert!(simulation.credits(Side::Blue) > credits);
    }

    #[test]
    fn numbers_of_dead_units_are_not_used_again() {
        let mut simulation = with_a_ready_raffinerie();
        simulation.advance(&[PLACE_RAFFINERIE]);
        assert_eq!(simulation.units()[0].id, UnitId(0));
        simulation.state.units.clear();
        let refinery = simulation.buildings()[2].id;
        simulation.state.refineries_with_hamster.push(refinery);
        simulation.advance(&[]);
        assert_eq!(simulation.units()[0].id, UnitId(1));
    }

    /// Fails if a unit stands on a cell that is closed to it, or if its path leads there.
    fn assert_open_paths(simulation: &Simulation) {
        for unit in simulation.units() {
            let from = unit.next.unwrap_or(unit.place).cell;
            let is_open = simulation.map.is_open_to(unit.kind, from)
                && is_path_open(&simulation.map, unit.kind, from, unit.path.iter().copied());
            assert!(is_open, "step {}: {:?}", simulation.step(), unit.id);
        }
    }

    #[test]
    fn units_drive_around_a_building_that_is_placed_on_their_way() {
        for (kind, distance) in [(UnitKind::Wehrpflichtiger, 1), (UnitKind::Vielfrass, 2)] {
            for (steps, goal) in [(1, (9, 17)), (40, (9, 17)), (40, (9, 10))] {
                let mut simulation = with_a_ready_reaktor(&[(kind, (9, 3))]);
                simulation.advance(&[order(0, goal)]);
                for _ in 1..steps {
                    simulation.advance(&[]);
                }
                simulation.advance(&[PLACE_REAKTOR]);
                assert_eq!(simulation.buildings().len(), 2, "{kind:?}");
                for _ in 0..1000 {
                    assert_open_paths(&simulation);
                    simulation.advance(&[]);
                }

                let unit = &simulation.units()[0];
                assert!(!unit.is_moving(), "{kind:?}");
                let cell = unit.position.cell();
                if goal == (9, 17) {
                    assert_eq!(cell, Cell::from(goal), "{kind:?}");
                } else {
                    // The goal is under the building now.
                    let reaktor = &simulation.buildings()[1];
                    assert_eq!(reaktor.distance_to(cell), distance, "{kind:?}");
                }
            }
        }
    }

    #[test]
    fn units_wait_for_a_new_path_if_a_building_blocks_many_of_them() {
        let starts: Vec<_> = (1..=4)
            .flat_map(|y| (8..=10).map(move |x| (UnitKind::Wehrpflichtiger, (x, y))))
            .collect();
        assert!(starts.len() > PATH_SEARCHES_PER_STEP);
        let mut simulation = with_a_ready_reaktor(&starts);
        let goals: Vec<_> = starts.iter().map(|(_, (x, y))| (*x, y + 14)).collect();
        let orders: Vec<_> = (0..).zip(&goals).map(|(i, goal)| order(i, *goal)).collect();
        simulation.advance(&orders);
        simulation.advance(&[]);
        simulation.advance(&[PLACE_REAKTOR]);
        assert_eq!(simulation.buildings().len(), 2);
        assert!(simulation.units().iter().any(|unit| unit.awaits_path));
        assert_open_paths(&simulation);

        assert_eq!(cells_after(&mut simulation, &[], 2000), goals);
    }

    fn simulation_with(rows: &[&str], units: &[(UnitKind, (u16, u16))]) -> Simulation {
        let units: String = units
            .iter()
            .map(|(kind, cell)| format!("(side: Blue, unit: {kind:?}, cell: {cell:?}),"))
            .collect();
        let map = Map::from_ron(&format!("(terrain: {rows:?}, units: [{units}])")).unwrap();
        let rules = rules_of_the_game();
        Simulation::new(map, rules, 1)
    }

    fn order(unit: u32, to: (u16, u16)) -> Command {
        Command::Move {
            unit: UnitId(unit),
            to: to.into(),
        }
    }

    /// Runs until every unit stands and returns their cells.
    fn cells_after(
        simulation: &mut Simulation,
        commands: &[Command],
        limit: u32,
    ) -> Vec<(u16, u16)> {
        simulation.advance(commands);
        for _ in 1..limit {
            if !simulation.units().iter().any(Unit::is_moving) {
                break;
            }
            simulation.advance(&[]);
        }
        assert!(!simulation.units().iter().any(Unit::is_moving));
        let units = simulation.units().iter();
        units
            .map(|unit| unit.position.cell())
            .map(|cell| (cell.x, cell.y))
            .collect()
    }

    #[test]
    fn four_soldiers_share_a_cell_and_the_fifth_stops_beside_it() {
        let soldiers = [(1, 1), (3, 1), (5, 1), (7, 1), (9, 1)];
        let mut simulation = simulation_with(
            &["..........."; 8],
            &soldiers.map(|cell| (UnitKind::Wehrpflichtiger, cell)),
        );
        let commands = [0, 1, 2, 3, 4].map(|unit| order(unit, (5, 5)));
        let cells = cells_after(&mut simulation, &commands, 400);

        let (inside, outside): (Vec<_>, Vec<_>) =
            cells.into_iter().partition(|cell| *cell == (5, 5));
        assert_eq!(inside.len(), 4);
        assert_eq!(outside[0].0.abs_diff(5) + outside[0].1.abs_diff(5), 1);
    }

    #[test]
    fn group_comes_to_rest_in_the_cells_of_its_orders() {
        let units = [
            (UnitKind::Hamster, (1, 1)),
            (UnitKind::Spitzmaus, (4, 1)),
            (UnitKind::Vielfrass, (7, 1)),
            (UnitKind::Wehrpflichtiger, (1, 4)),
            (UnitKind::Raketentrupp, (4, 4)),
        ];
        let mut simulation = simulation_with(&["...................."; 16], &units);
        let group = [0, 1, 2, 3, 4].map(UnitId);
        let commands = simulation.group_move(&group, Cell { x: 13, y: 10 });
        let cells = cells_after(&mut simulation, &commands, 1500);

        assert_eq!(commands.len(), units.len());
        for command in commands {
            let Command::Move { unit, to } = command else {
                panic!("{command:?} is no move");
            };
            assert_eq!(cells[unit.0 as usize], (to.x, to.y), "{unit:?}");
        }
    }

    #[test]
    fn vehicles_drive_around_a_standing_vehicle() {
        let mut simulation = simulation_with(
            &["............"; 7],
            &[(UnitKind::Spitzmaus, (1, 3)), (UnitKind::Hamster, (5, 3))],
        );

        let cells = cells_after(&mut simulation, &[order(0, (10, 3))], 100);
        assert_eq!(cells, [(10, 3), (5, 3)]);
    }

    #[test]
    fn vehicles_that_meet_pass_each_other_if_there_is_room() {
        let spitzmaus = |cell| (UnitKind::Spitzmaus, cell);
        let commands = [order(0, (10, 3)), order(1, (1, 3))];

        let mut open = simulation_with(
            &["............"; 7],
            &[spitzmaus((1, 3)), spitzmaus((10, 3))],
        );
        let cells = cells_after(&mut open, &commands, 200);
        assert_eq!(cells, [(10, 3), (1, 3)]);

        // Vehicles keep away from the rocks, so only the middle row of the lane is open to them.
        let rock = "############";
        let lane = "............";
        let mut narrow = simulation_with(
            &[rock, rock, lane, lane, lane, rock],
            &[spitzmaus((1, 3)), spitzmaus((10, 3))],
        );
        let cells = cells_after(&mut narrow, &commands, 300);
        assert!(cells[0].0 < cells[1].0, "{cells:?}");
    }

    #[test]
    fn fast_unit_follows_a_slow_one_without_stopping_at_every_cell() {
        // Vehicles have only the middle row of this lane, so there is no way past.
        let rock = "#".repeat(50);
        let lane = ".".repeat(50);
        let mut simulation = simulation_with(
            &[&rock, &lane, &lane, &lane, &rock],
            &[(UnitKind::Spitzmaus, (1, 2)), (UnitKind::Hamster, (4, 2))],
        );
        simulation.advance(&[order(1, (47, 2)), order(0, (44, 2))]);

        let mut stops = 0;
        let mut was_standing = false;
        while simulation.units()[0].is_moving() {
            assert!(simulation.step() < 1000);
            let before = simulation.units()[0].position;
            simulation.advance(&[]);
            let fast = &simulation.units()[0];
            let is_standing = fast.position == before;
            stops += u32::from(is_standing && !was_standing);
            was_standing = is_standing;
        }
        assert!(stops <= 2, "{stops} stops");
    }

    #[test]
    fn fast_unit_overtakes_a_slow_one_if_there_is_room() {
        let row = ".".repeat(50);
        let mut simulation = simulation_with(
            &[row.as_str(); 11],
            &[(UnitKind::Spitzmaus, (1, 5)), (UnitKind::Hamster, (4, 5))],
        );
        simulation.advance(&[order(1, (45, 5)), order(0, (48, 5))]);
        // Alone, the fast unit needs 313 steps. Behind the slow one, it would need about 900.
        for _ in 0..450 {
            simulation.advance(&[]);
            assert_room(&simulation);
        }

        let [fast, slow] = [0, 1].map(|i| &simulation.units()[i]);
        assert_eq!(fast.position.cell(), Cell { x: 48, y: 5 });
        assert!(slow.is_moving());
    }

    /// Vehicles need a free cell around them, and at most four soldiers fit into a cell.
    fn assert_room(simulation: &Simulation) {
        let units = simulation.units();
        for (i, unit) in units.iter().enumerate() {
            for (other, place) in units[..i]
                .iter()
                .flat_map(|other| other.places().map(move |place| (other, place)))
            {
                for own in unit.places() {
                    let apart = own.cell.x.abs_diff(place.cell.x);
                    let apart = apart.max(own.cell.y.abs_diff(place.cell.y));
                    let is_free = if unit.kind.is_vehicle() || other.kind.is_vehicle() {
                        apart >= 2
                    } else {
                        // Each soldier has its own quarter, and a cell has only four.
                        own != place
                    };
                    let step = simulation.step();
                    assert!(is_free, "step {step}: {:?} and {:?}", unit.id, other.id);
                }
            }
        }
    }

    #[test]
    fn crowded_units_keep_their_distance_and_come_to_rest() {
        const UNITS: u16 = 20;
        const KINDS: [UnitKind; 5] = [
            UnitKind::Hamster,
            UnitKind::Wehrpflichtiger,
            UnitKind::Raketentrupp,
            UnitKind::Spitzmaus,
            UnitKind::Vielfrass,
        ];
        let open = "........................";
        let rock = "...........##...........";
        let bridges = "~~~~~~~=====~~~~~~~====~";
        let rows = [&[open; 8][..], &[rock; 2], &[bridges; 3], &[open; 9]].concat();
        let units: Vec<_> = (0..UNITS)
            .map(|i| {
                let kind = KINDS[usize::from(i) % KINDS.len()];
                (kind, (1 + i % 7 * 3, 1 + i / 7 * 2))
            })
            .collect();

        for seed in 0..4 {
            let mut simulation = simulation_with(&rows, &units);
            let mut random = Random::new(seed);
            let mut below = |limit: u64| random.next_u64() % limit;
            for step in 0..1500 {
                let command = (step % 10 == 0).then(|| {
                    let unit = below(UNITS.into()) as u32;
                    order(unit, (below(24) as u16, below(22) as u16))
                });
                simulation.advance(command.as_slice());
                assert_room(&simulation);
            }
            for _ in 0..4000 {
                simulation.advance(&[]);
                assert_room(&simulation);
            }
            let restless = simulation.units().iter().filter(|unit| unit.is_moving());
            assert_eq!(restless.count(), 0, "seed {seed}");
        }
    }

    #[test]
    fn length_does_not_overflow_on_the_largest_map() {
        let side = I32F32::from(128_u16);
        let diagonal = length(side, -side);
        assert!((diagonal - I32F32::lit("181.019336")).abs() < I32F32::lit("0.000001"));
    }
}
