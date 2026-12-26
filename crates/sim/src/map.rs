//! Terrain maps and their RON format.
//!
//! A map file holds one string per row and one character per cell: `.` is ground, `#` is rock, `~` is water and `=` is a
//! bridge over water.

use std::error::Error;
use std::fmt;

use ron::error::SpannedError;
use serde::Deserialize;

pub const CELL_SIZE_METRES: u32 = 4;

/// Largest allowed width and height of a map.
pub const MAX_SIDE_CELLS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Ground,
    Rock,
    Water,
    Bridge,
}

impl Terrain {
    fn from_char(character: char) -> Option<Self> {
        match character {
            '.' => Some(Self::Ground),
            '#' => Some(Self::Rock),
            '~' => Some(Self::Water),
            '=' => Some(Self::Bridge),
            _ => None,
        }
    }
}

/// A rectangular map. Cell (0, 0) is the first character of the first row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    width: usize,
    cells: Vec<Terrain>,
}

impl Map {
    /// Parses the text of a map file.
    ///
    /// # Errors
    ///
    /// Returns a [`MapError`] if the text is not valid RON or does not describe a rectangle of known terrain with at
    /// most [`MAX_SIDE_CELLS`] cells per side.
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
        Ok(Self { width, cells })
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MapFile {
    terrain: Vec<String>,
}

/// Rows and columns count from 1, as in a text editor.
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

    const MANOEVER: &str = include_str!("../../../assets/maps/manoever.ron");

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
    fn names_the_position_of_a_syntax_error() {
        assert_eq!(
            error_message("(\n    terrain: [\n        5,\n    ],\n)"),
            "invalid map file: 2:15-3:9: Expected string"
        );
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
    }
}
