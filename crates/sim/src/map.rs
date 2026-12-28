//! Terrain maps and their RON format.
//!
//! A map file holds one string per row and one character per cell: `.` is ground, `#` is rock, `~` is water, `=` is a
//! bridge over water, `T` is wood, which only soldiers can enter, and `*` is a field of Flimmer. The optional list
//! `props` places obstacles on the ground, and the optional list `buildings` places buildings there. The optional list
//! `units` places the units that a match starts with. The optional list `attacks` sends some of them on attack moves
//! later in the match. The optional list `roads` describes roads, which are only for show.

use std::error::Error;
use std::fmt;

use ron::error::SpannedError;
use serde::Deserialize;

use crate::buildings::BuildingKind;
use crate::occupancy::are_close;
use crate::units::{Side, UnitKind};

pub const CELL_SIZE_METRES: u32 = 4;

/// Largest allowed width and height of a map.
pub const MAX_SIDE_CELLS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Ground,
    Rock,
    Water,
    Bridge,
    /// Only soldiers can enter it.
    Wood,
    /// All units can enter it, but nothing can be built on it.
    Flimmer,
}

impl Terrain {
    fn from_char(character: char) -> Option<Self> {
        match character {
            '.' => Some(Self::Ground),
            '#' => Some(Self::Rock),
            '~' => Some(Self::Water),
            '=' => Some(Self::Bridge),
            'T' => Some(Self::Wood),
            '*' => Some(Self::Flimmer),
            _ => None,
        }
    }

    fn is_passable(self) -> bool {
        matches!(
            self,
            Self::Ground | Self::Bridge | Self::Wood | Self::Flimmer
        )
    }
}

/// Column and row of a cell, both counted from 0. Map files write it as `(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(from = "(u16, u16)")]
pub struct Cell {
    pub x: u16,
    pub y: u16,
}

impl From<(u16, u16)> for Cell {
    fn from((x, y): (u16, u16)) -> Self {
        Self { x, y }
    }
}

impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartUnit {
    pub side: Side,
    pub unit: UnitKind,
    pub cell: Cell,
}

/// A building that stands on the map when a match starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartBuilding {
    pub side: Side,
    pub building: BuildingKind,
    /// The north-western cell.
    pub cell: Cell,
}

/// An attack move that the map plans for some of its units.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attack {
    /// Time since the start of the match.
    pub after_seconds: u16,
    /// The cells on which the units start.
    pub units: Vec<Cell>,
    pub to: Cell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum RoadKind {
    /// Asphalt, as wide as a bridge of eight cells.
    Motorway,
    /// Narrow and unpaved.
    Track,
}

/// The course of a road. It does not change how units move.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Road {
    pub kind: RoadKind,
    /// Points on the centre line. They are corners of cells: (0, 0) is the corner of the map, not the centre of a cell.
    pub points: Vec<(u16, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum PropKind {
    /// A car, from north to south.
    Wreck,
    /// Three blocks of concrete, from west to east.
    Barrier,
    /// A transmitter mast.
    Mast,
}

impl PropKind {
    /// Number of cells from west to east and from north to south.
    pub fn size(self) -> (u16, u16) {
        match self {
            Self::Wreck => (1, 2),
            Self::Barrier => (3, 1),
            Self::Mast => (3, 3),
        }
    }
}

/// An obstacle on the ground that no unit can enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prop {
    pub kind: PropKind,
    /// The north-western cell.
    pub cell: Cell,
}

impl Prop {
    pub fn cells(self) -> impl Iterator<Item = Cell> {
        cells_from(self.cell, self.kind.size())
    }
}

/// The cells of a rectangle, given by its north-western cell, its width and its height.
pub(crate) fn cells_from(
    Cell { x, y }: Cell,
    (width, height): (u16, u16),
) -> impl Iterator<Item = Cell> {
    (0..height).flat_map(move |dy| {
        (0..width).map(move |dx| Cell {
            x: x.saturating_add(dx),
            y: y.saturating_add(dy),
        })
    })
}

/// A rectangular map. Cell (0, 0) is the first character of the first row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    width: usize,
    cells: Vec<Terrain>,
    // Stored for each cell, because a path search asks for them thousands of times.
    /// Whether a soldier can enter.
    soldier_cells: Vec<bool>,
    /// Whether a vehicle has room.
    vehicle_cells: Vec<bool>,
    props: Vec<Prop>,
    buildings: Vec<StartBuilding>,
    start_units: Vec<StartUnit>,
    attacks: Vec<Attack>,
    roads: Vec<Road>,
    start_credits: u32,
}

impl Map {
    /// Parses the text of a map file.
    ///
    /// # Errors
    ///
    /// Returns a [`MapError`] if the text is not valid RON, does not describe a rectangle of known terrain with at most
    /// [`MAX_SIDE_CELLS`] cells per side, places a unit, a building or a prop where it cannot stand, plans an attack
    /// without a unit or a goal on the map, or has a road without a course on the map.
    pub fn from_ron(text: &str) -> Result<Self, MapError> {
        let file: MapFile = ron::from_str(text).map_err(MapError::Syntax)?;

        let height = file.terrain.len();
        let width = file.terrain.first().map_or(0, |row| row.chars().count());
        if width == 0 {
            return Err(MapError::Empty);
        }
        if width > MAX_SIDE_CELLS || height > MAX_SIDE_CELLS {
            return Err(MapError::TooLarge { width, height });
        }

        let mut cells = Vec::with_capacity(width * height);
        for (y, row) in file.terrain.iter().enumerate() {
            let found = row.chars().count();
            if found != width {
                return Err(MapError::UnevenRow {
                    row: y + 1,
                    expected: width,
                    found,
                });
            }
            for (x, character) in row.chars().enumerate() {
                let terrain = Terrain::from_char(character).ok_or(MapError::UnknownTerrain {
                    row: y + 1,
                    column: x + 1,
                    character,
                })?;
                cells.push(terrain);
            }
        }
        let mut map = Self {
            width,
            soldier_cells: cells.iter().map(|terrain| terrain.is_passable()).collect(),
            cells,
            vehicle_cells: Vec::new(),
            props: file.props,
            buildings: file.buildings,
            start_units: file.units,
            attacks: file.attacks,
            roads: file.roads,
            start_credits: file.credits,
        };
        map.place_props()?;
        map.place_buildings()?;
        map.vehicle_cells = map.find_vehicle_cells();
        map.check_start_units()?;
        map.check_attacks()?;
        map.check_roads()?;
        Ok(map)
    }

    /// Closes the cells of the props.
    fn place_props(&mut self) -> Result<(), MapError> {
        for prop in self.props.clone() {
            if !self.close(prop.cells()) {
                return Err(MapError::PropWithoutRoom { prop });
            }
        }
        Ok(())
    }

    /// Closes the cells of the buildings.
    fn place_buildings(&mut self) -> Result<(), MapError> {
        for start in self.buildings.clone() {
            if !self.close(cells_from(start.cell, start.building.size())) {
                return Err(MapError::BuildingWithoutRoom { start });
            }
        }
        Ok(())
    }

    /// Returns `false` if one of the cells is not free ground.
    fn close(&mut self, cells: impl Iterator<Item = Cell>) -> bool {
        for cell in cells {
            if !self.is_free_ground(cell) {
                return false;
            }
            self.soldier_cells[usize::from(cell.y) * self.width + usize::from(cell.x)] = false;
        }
        true
    }

    /// Whether the cell is on the map, and nothing stands on its ground except perhaps units.
    pub(crate) fn is_free_ground(&self, cell: Cell) -> bool {
        self.terrain(cell.x.into(), cell.y.into()) == Some(Terrain::Ground)
            && self.is_passable(cell)
    }

    /// Closes cells of free ground, after a building has been placed on them.
    pub(crate) fn occupy(&mut self, cells: impl Iterator<Item = Cell>) {
        let are_free = self.close(cells);
        debug_assert!(are_free, "the site has been checked");
        self.vehicle_cells = self.find_vehicle_cells();
    }

    /// Opens cells of the ground again, after the building on them has been destroyed.
    pub(crate) fn open(&mut self, cells: impl Iterator<Item = Cell>) {
        for cell in cells {
            self.soldier_cells[usize::from(cell.y) * self.width + usize::from(cell.x)] = true;
        }
        self.vehicle_cells = self.find_vehicle_cells();
    }

    fn find_vehicle_cells(&self) -> Vec<bool> {
        self.cells_row_by_row()
            .map(|cell| self.has_room_for_vehicle(cell.x.into(), cell.y.into()))
            .collect()
    }

    fn check_roads(&self) -> Result<(), MapError> {
        for (road, Road { points, .. }) in (1..).zip(&self.roads) {
            if points.len() < 2 || points.windows(2).any(|ends| ends[0] == ends[1]) {
                return Err(MapError::RoadWithoutLength { road });
            }
            let outside = points
                .iter()
                .find(|(x, y)| usize::from(*x) > self.width() || usize::from(*y) > self.height());
            if let Some(&point) = outside {
                return Err(MapError::RoadOutsideMap { road, point });
            }
        }
        Ok(())
    }

    fn check_start_units(&self) -> Result<(), MapError> {
        for (i, StartUnit { unit, cell, .. }) in self.start_units.iter().enumerate() {
            let terrain = self
                .terrain(cell.x.into(), cell.y.into())
                .ok_or(MapError::StartOutsideMap { cell: *cell })?;
            if !terrain.is_passable() {
                return Err(MapError::StartBlocked {
                    cell: *cell,
                    terrain,
                });
            }
            if !self.is_passable(*cell) {
                return Err(MapError::StartOnObstacle { cell: *cell });
            }
            if !self.is_open_to(*unit, *cell) {
                return Err(MapError::StartTooNarrow { cell: *cell });
            }
            if self.start_units[..i]
                .iter()
                .any(|other| other.cell == *cell)
            {
                return Err(MapError::StartOccupied { cell: *cell });
            }
            if self.start_units[..i]
                .iter()
                .any(|other| are_close((*unit, *cell), (other.unit, other.cell)))
            {
                return Err(MapError::StartCrowded { cell: *cell });
            }
        }
        Ok(())
    }

    fn check_attacks(&self) -> Result<(), MapError> {
        for (attack, Attack { units, to, .. }) in (1..).zip(&self.attacks) {
            let has_unit = |cell: &Cell| self.start_units.iter().any(|start| start.cell == *cell);
            if let Some(&cell) = units.iter().find(|cell| !has_unit(cell)) {
                return Err(MapError::AttackWithoutUnit { attack, cell });
            }
            if self.terrain(to.x.into(), to.y.into()).is_none() {
                return Err(MapError::AttackOutsideMap { attack, to: *to });
            }
        }
        Ok(())
    }

    /// Width in cells.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Height in cells.
    pub fn height(&self) -> usize {
        self.cells.len() / self.width
    }

    /// Returns `None` outside the map.
    pub fn terrain(&self, x: usize, y: usize) -> Option<Terrain> {
        if x >= self.width {
            return None;
        }
        self.cells.get(y * self.width + x).copied()
    }

    pub(crate) fn cells_row_by_row(&self) -> impl Iterator<Item = Cell> {
        // A side has at most `MAX_SIDE_CELLS` cells, so the numbers fit.
        let (width, height) = (self.width() as u16, self.height() as u16);
        (0..height).flat_map(move |y| (0..width).map(move |x| Cell { x, y }))
    }

    /// Whether units of this type can enter the cell. Nobody can leave the map.
    pub fn is_open_to(&self, kind: UnitKind, cell: Cell) -> bool {
        let index = usize::from(cell.y) * self.width + usize::from(cell.x);
        self.is_passable(cell) && (!kind.is_vehicle() || self.vehicle_cells[index])
    }

    /// Whether the cell is on the map and soldiers can enter it.
    pub(crate) fn is_passable(&self, cell: Cell) -> bool {
        let (x, y) = (usize::from(cell.x), usize::from(cell.y));
        self.terrain(x, y).is_some() && self.soldier_cells[y * self.width + x]
    }

    /// Vehicles are wider than a cell. They keep one cell away from everything that is closed to them, but
    /// not from the edge of the map.
    fn has_room_for_vehicle(&self, x: usize, y: usize) -> bool {
        (y.saturating_sub(1)..=y + 1)
            .flat_map(|y| (x.saturating_sub(1)..=x + 1).map(move |x| (x, y)))
            .filter_map(|(x, y)| {
                Some((self.terrain(x, y)?, self.soldier_cells[y * self.width + x]))
            })
            .all(|(terrain, is_passable)| is_passable && terrain != Terrain::Wood)
    }

    /// Units that a match starts with.
    pub fn start_units(&self) -> &[StartUnit] {
        &self.start_units
    }

    pub fn attacks(&self) -> &[Attack] {
        &self.attacks
    }

    pub fn props(&self) -> &[Prop] {
        &self.props
    }

    /// Buildings that a match starts with, also those that no longer stand.
    pub fn buildings(&self) -> &[StartBuilding] {
        &self.buildings
    }

    pub fn roads(&self) -> &[Road] {
        &self.roads
    }

    /// Credits with which each side starts.
    pub fn start_credits(&self) -> u32 {
        self.start_credits
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MapFile {
    terrain: Vec<String>,
    #[serde(default)]
    units: Vec<StartUnit>,
    #[serde(default)]
    attacks: Vec<Attack>,
    #[serde(default)]
    props: Vec<Prop>,
    #[serde(default)]
    buildings: Vec<StartBuilding>,
    #[serde(default)]
    roads: Vec<Road>,
    /// Credits with which each side starts.
    #[serde(default)]
    credits: u32,
}

/// Rows, columns, attacks and roads count from 1, as in a text editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapError {
    Syntax(SpannedError),
    Empty,
    TooLarge {
        width: usize,
        height: usize,
    },
    UnevenRow {
        row: usize,
        expected: usize,
        found: usize,
    },
    UnknownTerrain {
        row: usize,
        column: usize,
        character: char,
    },
    StartOutsideMap {
        cell: Cell,
    },
    StartBlocked {
        cell: Cell,
        terrain: Terrain,
    },
    StartOnObstacle {
        cell: Cell,
    },
    StartTooNarrow {
        cell: Cell,
    },
    StartOccupied {
        cell: Cell,
    },
    StartCrowded {
        cell: Cell,
    },
    AttackWithoutUnit {
        attack: usize,
        cell: Cell,
    },
    AttackOutsideMap {
        attack: usize,
        to: Cell,
    },
    PropWithoutRoom {
        prop: Prop,
    },
    BuildingWithoutRoom {
        start: StartBuilding,
    },
    RoadWithoutLength {
        road: usize,
    },
    RoadOutsideMap {
        road: usize,
        point: (u16, u16),
    },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(error) => write!(f, "invalid map file: {error}"),
            Self::Empty => write!(f, "the map has no cells"),
            Self::TooLarge { width, height } => write!(
                f,
                "the map has {width} x {height} cells, the limit is {MAX_SIDE_CELLS} x {MAX_SIDE_CELLS}"
            ),
            Self::UnevenRow {
                row,
                expected,
                found,
            } => write!(f, "row {row}: expected {expected} cells, found {found}"),
            Self::UnknownTerrain {
                row,
                column,
                character,
            } => write!(
                f,
                "row {row}, column {column}: unknown terrain {character:?}"
            ),
            Self::StartOutsideMap { cell } => {
                write!(f, "the start cell {cell} is outside the map")
            }
            Self::StartBlocked { cell, terrain } => {
                write!(f, "the start cell {cell} is blocked: {terrain:?}")
            }
            Self::StartOnObstacle { cell } => {
                write!(
                    f,
                    "the start cell {cell} is blocked by a prop or a building"
                )
            }
            Self::StartTooNarrow { cell } => {
                write!(
                    f,
                    "the start cell {cell} is too close to an obstacle for a vehicle"
                )
            }
            Self::StartOccupied { cell } => {
                write!(f, "two units start on the cell {cell}")
            }
            Self::StartCrowded { cell } => {
                write!(f, "the start cell {cell} is too close to another unit")
            }
            Self::AttackWithoutUnit { attack, cell } => {
                write!(f, "attack {attack}: no unit starts on the cell {cell}")
            }
            Self::AttackOutsideMap { attack, to } => {
                write!(f, "attack {attack}: the goal {to} is outside the map")
            }
            Self::PropWithoutRoom { prop } => {
                let Prop { kind, cell } = prop;
                write!(f, "the {kind:?} at {cell} needs free ground")
            }
            Self::BuildingWithoutRoom { start } => {
                let StartBuilding { building, cell, .. } = start;
                write!(f, "the {building:?} at {cell} needs free ground")
            }
            Self::RoadWithoutLength { road } => {
                write!(
                    f,
                    "road {road} needs at least two points, and neighbours must differ"
                )
            }
            Self::RoadOutsideMap { road, point } => {
                write!(f, "road {road}: the point {point:?} is outside the map")
            }
        }
    }
}

impl Error for MapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::distance_squared;
    use crate::units::UnitRules;

    const MANOEVER: &str = include_str!("../../../assets/maps/manoever.ron");
    const TRAINING_GROUND: &str = include_str!("../../../assets/maps/truppenuebungsplatz.ron");

    const TEST_SKIRMISH: &str = include_str!("../../../assets/maps/testgefecht.ron");
    const PERFORMANCE_TEST: &str = include_str!("../../../assets/maps/leistungstest.ron");

    fn error_message(text: &str) -> String {
        Map::from_ron(text).unwrap_err().to_string()
    }

    #[test]
    fn reads_every_terrain_at_its_position() {
        let map = Map::from_ron(r##"(terrain: [".#~", "~=."])"##).unwrap();

        assert_eq!((map.width(), map.height()), (3, 2));
        assert_eq!(map.terrain(0, 0), Some(Terrain::Ground));
        assert_eq!(map.terrain(1, 0), Some(Terrain::Rock));
        assert_eq!(map.terrain(2, 0), Some(Terrain::Water));
        assert_eq!(map.terrain(0, 1), Some(Terrain::Water));
        assert_eq!(map.terrain(1, 1), Some(Terrain::Bridge));
    }

    #[test]
    fn has_no_terrain_outside_the_map() {
        let map = Map::from_ron(r#"(terrain: ["..", ".."])"#).unwrap();

        assert_eq!(map.terrain(2, 0), None);
        assert_eq!(map.terrain(0, 2), None);
    }

    #[test]
    fn names_row_and_column_of_unknown_terrain() {
        assert_eq!(
            error_message(r#"(terrain: ["...", ".x."])"#),
            "row 2, column 2: unknown terrain 'x'"
        );
    }

    #[test]
    fn names_the_row_with_the_wrong_length() {
        assert_eq!(
            error_message(r#"(terrain: ["...", "...", ".."])"#),
            "row 3: expected 3 cells, found 2"
        );
    }

    #[test]
    fn rejects_maps_without_cells() {
        assert_eq!(Map::from_ron("(terrain: [])"), Err(MapError::Empty));
        assert_eq!(Map::from_ron(r#"(terrain: [""])"#), Err(MapError::Empty));
    }

    #[test]
    fn limits_both_sides() {
        let map_text = |width: usize, height: usize| {
            let row = format!("{:?},", ".".repeat(width));
            format!("(terrain: [{}])", row.repeat(height))
        };

        assert!(Map::from_ron(&map_text(MAX_SIDE_CELLS, MAX_SIDE_CELLS)).is_ok());
        for (width, height) in [(MAX_SIDE_CELLS + 1, 1), (1, MAX_SIDE_CELLS + 1)] {
            assert_eq!(
                Map::from_ron(&map_text(width, height)),
                Err(MapError::TooLarge { width, height })
            );
        }
    }

    #[test]
    fn rejects_start_cells_where_a_unit_cannot_stand() {
        let map_text = |cells: &[&str]| {
            let units: String = cells
                .iter()
                .map(|cell| format!("(side: Red, unit: Raketentrupp, cell: {cell}),"))
                .collect();
            format!(r##"(terrain: [".#~="], units: [{units}])"##)
        };

        assert!(Map::from_ron(&map_text(&["(0, 0)", "(3, 0)"])).is_ok());
        for (cells, expected) in [
            (
                ["(3, 0)", "(4, 0)"],
                "the start cell (4, 0) is outside the map",
            ),
            (
                ["(3, 0)", "(0, 1)"],
                "the start cell (0, 1) is outside the map",
            ),
            (
                ["(3, 0)", "(1, 0)"],
                "the start cell (1, 0) is blocked: Rock",
            ),
            (
                ["(3, 0)", "(2, 0)"],
                "the start cell (2, 0) is blocked: Water",
            ),
            (["(3, 0)", "(3, 0)"], "two units start on the cell (3, 0)"),
        ] {
            assert_eq!(error_message(&map_text(&cells)), expected);
        }
    }

    #[test]
    fn vehicles_keep_one_cell_away_from_rock_and_water() {
        for obstacle in ["#", "~"] {
            let row = format!("...{obstacle}");
            let map = Map::from_ron(&format!(r#"(terrain: ["....", "....", {row:?}])"#)).unwrap();
            let open_cells = |kind| {
                let cells = (0..3).flat_map(|y| (0..4).map(move |x| Cell { x, y }));
                cells.filter(|cell| map.is_open_to(kind, *cell)).count()
            };

            assert_eq!(open_cells(UnitKind::Wehrpflichtiger), 11);
            // The obstacle in the corner also closes the three cells beside it.
            assert_eq!(open_cells(UnitKind::Hamster), 8);
        }
    }

    #[test]
    fn only_soldiers_enter_woods() {
        let map = Map::from_ron(r#"(terrain: ["....", "....", "...T"])"#).unwrap();
        let wood = Cell { x: 3, y: 2 };
        let beside = Cell { x: 2, y: 2 };

        assert!(map.is_open_to(UnitKind::Wehrpflichtiger, wood));
        assert!(!map.is_open_to(UnitKind::Hamster, wood));
        assert!(!map.is_open_to(UnitKind::Hamster, beside));
        assert!(map.is_open_to(UnitKind::Hamster, Cell { x: 1, y: 2 }));
    }

    #[test]
    fn all_units_enter_flimmer_but_nothing_is_built_on_it() {
        let rows = r#"terrain: ["***", "***", "***"]"#;
        let map = Map::from_ron(&format!("({rows})")).unwrap();
        let cell = Cell { x: 1, y: 1 };

        assert_eq!(map.terrain(1, 1), Some(Terrain::Flimmer));
        assert!(map.is_open_to(UnitKind::Wehrpflichtiger, cell));
        assert!(map.is_open_to(UnitKind::Hamster, cell));
        assert_eq!(
            error_message(&format!(
                "({rows}, buildings: [(side: Blue, building: Reaktor, cell: (0, 0))])"
            )),
            "the Reaktor at (0, 0) needs free ground"
        );
    }

    #[test]
    fn props_block_all_their_cells() {
        let map = Map::from_ron(
            r#"(
                terrain: ["......", "......", "......", "......"],
                props: [(kind: Wreck, cell: (0, 0)), (kind: Barrier, cell: (3, 3))],
            )"#,
        )
        .unwrap();
        let closed_to = |kind| -> Vec<_> {
            let cells = map.cells_row_by_row();
            cells
                .filter(|cell| !map.is_open_to(kind, *cell))
                .map(|cell| (cell.x, cell.y))
                .collect()
        };

        let blocked = [(0, 0), (0, 1), (3, 3), (4, 3), (5, 3)];
        assert_eq!(closed_to(UnitKind::Raketentrupp), blocked);
        // Three rows of two cells around the wreck, and two rows of four cells around the barrier
        assert_eq!(closed_to(UnitKind::Vielfrass).len(), 14);
    }

    #[test]
    fn rejects_props_without_free_ground_and_units_on_them() {
        let map_text = |cells: &[&str], start| {
            let props: String = cells
                .iter()
                .map(|cell| format!("(kind: Barrier, cell: {cell}),"))
                .collect();
            format!(
                r##"(
                    terrain: [".......", ".....T#"],
                    props: [{props}],
                    units: [(side: Red, unit: Raketentrupp, cell: {start})],
                )"##
            )
        };

        assert!(Map::from_ron(&map_text(&["(0, 0)", "(3, 0)", "(2, 1)"], "(5, 1)")).is_ok());
        for (cells, start, expected) in [
            (
                &["(5, 0)"][..],
                "(0, 0)",
                "the Barrier at (5, 0) needs free ground",
            ),
            (
                &["(3, 1)"][..],
                "(0, 0)",
                "the Barrier at (3, 1) needs free ground",
            ),
            (
                &["(2, 0)", "(4, 0)"][..],
                "(0, 0)",
                "the Barrier at (4, 0) needs free ground",
            ),
            (
                &["(2, 0)"][..],
                "(3, 0)",
                "the start cell (3, 0) is blocked by a prop or a building",
            ),
        ] {
            assert_eq!(error_message(&map_text(cells, start)), expected);
        }
    }

    #[test]
    fn buildings_block_all_their_cells_and_need_free_ground() {
        let map_text = |buildings: &str, start| {
            format!(
                r##"(
                    terrain: {:?},
                    props: [(kind: Wreck, cell: (8, 0))],
                    buildings: [{buildings}],
                    units: [(side: Red, unit: Wehrpflichtiger, cell: {start})],
                )"##,
                [".........", ".........", ".........", ".......~."]
            )
        };
        let kaserne = |cell| format!("(side: Red, building: Kaserne, cell: {cell}),");
        let free = "(0, 3)";

        let map = Map::from_ron(&map_text(&kaserne("(1, 0)"), free)).unwrap();
        let closed: Vec<_> = map
            .cells_row_by_row()
            .filter(|cell| !map.is_passable(*cell))
            .map(|cell| (cell.x, cell.y))
            .collect();
        let row = |y| (1..=5).map(move |x| (x, y)).chain([(8, y)]);
        let expected: Vec<_> = row(0).chain(row(1)).chain([(7, 3)]).collect();
        assert_eq!(closed, expected);

        let twice = kaserne("(0, 0)") + &kaserne("(1, 1)");
        for (buildings, start, expected) in [
            // On the wreck, on the water, beyond the edge and on each other
            (
                kaserne("(4, 0)"),
                free,
                "the Kaserne at (4, 0) needs free ground",
            ),
            (
                kaserne("(3, 2)"),
                free,
                "the Kaserne at (3, 2) needs free ground",
            ),
            (
                kaserne("(5, 1)"),
                free,
                "the Kaserne at (5, 1) needs free ground",
            ),
            (twice, free, "the Kaserne at (1, 1) needs free ground"),
            (
                kaserne("(1, 0)"),
                "(3, 1)",
                "the start cell (3, 1) is blocked by a prop or a building",
            ),
        ] {
            assert_eq!(error_message(&map_text(&buildings, start)), expected);
        }
    }

    #[test]
    fn rejects_vehicles_that_start_beside_an_obstacle() {
        let map_text = |unit| {
            format!(r##"(terrain: ["..#"], units: [(side: Red, unit: {unit}, cell: (1, 0))])"##)
        };

        assert!(Map::from_ron(&map_text("Wehrpflichtiger")).is_ok());
        assert_eq!(
            error_message(&map_text("Vielfrass")),
            "the start cell (1, 0) is too close to an obstacle for a vehicle"
        );
    }

    #[test]
    fn rejects_units_that_start_too_close_to_a_vehicle() {
        let map_text = |other, x| {
            format!(
                r#"(terrain: ["..."], units: [
                    (side: Red, unit: Raketentrupp, cell: (0, 0)),
                    (side: Red, unit: {other}, cell: ({x}, 0)),
                ])"#
            )
        };

        assert!(Map::from_ron(&map_text("Wehrpflichtiger", 1)).is_ok());
        assert!(Map::from_ron(&map_text("Hamster", 2)).is_ok());
        assert_eq!(
            error_message(&map_text("Hamster", 1)),
            "the start cell (1, 0) is too close to another unit"
        );
    }

    #[test]
    fn rejects_attacks_without_a_unit_or_a_goal_on_the_map() {
        let map_text = |attack| {
            format!(
                r#"(terrain: ["...", "..."],
                    units: [(side: Red, unit: Wehrpflichtiger, cell: (2, 1))],
                    attacks: [
                        (after_seconds: 5, units: [(2, 1)], to: (0, 0)),
                        (after_seconds: 9, {attack}),
                    ],
                )"#
            )
        };

        let map = Map::from_ron(&map_text("units: [(2, 1)], to: (0, 1)")).unwrap();
        assert_eq!(map.attacks()[1].to, Cell { x: 0, y: 1 });
        for (attack, expected) in [
            (
                "units: [(2, 1), (1, 1)], to: (0, 1)",
                "attack 2: no unit starts on the cell (1, 1)",
            ),
            (
                "units: [(2, 1)], to: (0, 2)",
                "attack 2: the goal (0, 2) is outside the map",
            ),
        ] {
            assert_eq!(error_message(&map_text(attack)), expected);
        }
    }

    #[test]
    fn test_skirmish_is_fair_and_only_red_has_planned_attacks() {
        let map = Map::from_ron(TEST_SKIRMISH).unwrap();
        for y in 0..map.height() {
            for x in 0..map.width() {
                let opposite = map.terrain(map.width() - 1 - x, y);
                assert_eq!(map.terrain(x, y), opposite, "cell ({x}, {y})");
            }
        }

        let army = |side: Side| map.start_units().iter().filter(move |u| u.side == side);
        assert_eq!(army(Side::Blue).count(), army(Side::Red).count());
        for blue in army(Side::Blue) {
            let opposite = Cell {
                x: map.width() as u16 - 1 - blue.cell.x,
                ..blue.cell
            };
            assert!(
                army(Side::Red).any(|red| red.unit == blue.unit && red.cell == opposite),
                "{blue:?}"
            );
        }

        assert!(!map.attacks().is_empty());
        for cell in map.attacks().iter().flat_map(|attack| &attack.units) {
            assert!(army(Side::Red).any(|red| red.cell == *cell), "{cell}");
        }
    }

    #[test]
    fn performance_test_sends_100_red_units_against_100_blue_ones() {
        let map = Map::from_ron(PERFORMANCE_TEST).unwrap();
        let army = |side: Side| map.start_units().iter().filter(move |u| u.side == side);
        assert_eq!(army(Side::Blue).count(), 100);
        assert_eq!(army(Side::Red).count(), 100);
        assert_eq!(map.attacks().len(), 1);
        for red in army(Side::Red) {
            assert!(map.attacks()[0].units.contains(&red.cell), "{red:?}");
        }
    }

    #[test]
    fn rejects_roads_without_a_course_on_the_map() {
        let map_text = |points| {
            format!(
                r#"(terrain: ["...", "..."], roads: [
                    (kind: Track, points: [(0, 0), (3, 2)]),
                    (kind: Motorway, points: {points}),
                ])"#
            )
        };

        let map = Map::from_ron(&map_text("[(3, 0), (0, 2)]")).unwrap();
        assert_eq!(map.roads()[1].points, [(3, 0), (0, 2)]);
        let without_length = "road 2 needs at least two points, and neighbours must differ";
        for (points, expected) in [
            ("[(1, 1)]", without_length),
            ("[(1, 1), (1, 1)]", without_length),
            (
                "[(1, 1), (4, 1)]",
                "road 2: the point (4, 1) is outside the map",
            ),
            (
                "[(1, 3), (1, 1)]",
                "road 2: the point (1, 3) is outside the map",
            ),
        ] {
            assert_eq!(error_message(&map_text(points)), expected);
        }
    }

    #[test]
    fn names_the_position_of_a_syntax_error() {
        assert_eq!(
            error_message("(\n    terrain: [\n        5,\n    ],\n)"),
            "invalid map file: 2:15-3:9: Expected string"
        );
    }

    #[test]
    fn units_reach_every_open_cell_of_the_maps() {
        for (name, text) in [
            ("manoever", MANOEVER),
            ("truppenuebungsplatz", TRAINING_GROUND),
            ("testgefecht", TEST_SKIRMISH),
            ("leistungstest", PERFORMANCE_TEST),
        ] {
            let map = Map::from_ron(text).unwrap();
            for kind in [UnitKind::Wehrpflichtiger, UnitKind::Vielfrass] {
                let mut unreached: Vec<_> = map
                    .cells_row_by_row()
                    .map(|cell| map.is_open_to(kind, cell))
                    .collect();
                let mut found = vec![map.start_units()[0].cell];
                while let Some(Cell { x, y }) = found.pop() {
                    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                        let (Some(x), Some(y)) =
                            (x.checked_add_signed(dx), y.checked_add_signed(dy))
                        else {
                            continue;
                        };
                        let cell = Cell { x, y };
                        let index = usize::from(y) * map.width() + usize::from(x);
                        if map.is_open_to(kind, cell) && unreached[index] {
                            unreached[index] = false;
                            found.push(cell);
                        }
                    }
                }
                let cut_off = unreached.iter().filter(|is_unreached| **is_unreached);
                assert_eq!(cut_off.count(), 0, "{name}, {kind:?}");
            }
        }
    }

    #[test]
    fn training_ground_has_every_type_and_starts_out_of_range() {
        use UnitKind::{Hamster, Raketentrupp, Spitzmaus, Vielfrass, Wehrpflichtiger};

        let map = Map::from_ron(TRAINING_GROUND).unwrap();
        let rules = UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap();
        let army = |side: Side| map.start_units().iter().filter(move |u| u.side == side);
        let kinds = [Hamster, Wehrpflichtiger, Raketentrupp, Spitzmaus, Vielfrass];
        for side in [Side::Blue, Side::Red] {
            for kind in kinds {
                assert!(army(side).any(|u| u.unit == kind), "{side:?} {kind:?}");
            }
        }

        let longest_range = kinds
            .into_iter()
            .filter_map(|kind| rules.values(kind).weapon())
            .map(|weapon| u32::from(weapon.range_metres.get()))
            .max()
            .unwrap();
        // One cell more, because soldiers do not stand in the centre of their cell.
        let safe_cells = longest_range.div_ceil(CELL_SIZE_METRES) + 1;
        for blue in army(Side::Blue) {
            for red in army(Side::Red) {
                let distance_squared = distance_squared(blue.cell, red.cell);
                assert!(distance_squared > safe_cells.pow(2), "{blue:?}, {red:?}");
            }
        }
    }

    #[test]
    fn manoever_is_fair_to_both_sides() {
        let map = Map::from_ron(MANOEVER).unwrap();
        assert_eq!((map.width(), map.height()), (128, 128));

        for y in 0..map.height() {
            for x in 0..map.width() {
                let opposite = map.terrain(map.width() - 1 - x, map.height() - 1 - y);
                assert_eq!(map.terrain(x, y), opposite, "cell ({x}, {y})");
            }
        }

        let army = |side: Side| map.start_units().iter().filter(move |u| u.side == side);
        assert_eq!(army(Side::Blue).count(), army(Side::Red).count());
        for blue in army(Side::Blue) {
            let opposite = Cell {
                x: 127 - blue.cell.x,
                y: 127 - blue.cell.y,
            };
            assert!(
                army(Side::Red).any(|red| red.unit == blue.unit && red.cell == opposite),
                "{blue:?}"
            );
        }

        for prop in map.props() {
            let (width, height) = prop.kind.size();
            let opposite = Prop {
                kind: prop.kind,
                cell: Cell {
                    x: 128 - prop.cell.x - width,
                    y: 128 - prop.cell.y - height,
                },
            };
            assert!(map.props().contains(&opposite), "{prop:?}");
        }

        for road in map.roads() {
            let opposite = Road {
                kind: road.kind,
                points: road
                    .points
                    .iter()
                    .map(|&(x, y)| (128 - x, 128 - y))
                    .collect(),
            };
            assert!(map.roads().contains(&opposite), "{road:?}");
        }
    }
}
