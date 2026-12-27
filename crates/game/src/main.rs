mod animation;
mod battle;
mod camera;
mod destruction;
mod effects;
mod health_bars;
mod lighting;
mod main_menu;
mod orders;
mod outline;
mod overlay;
mod palette;
mod pixel_view;
mod selection;
mod terrain;
mod units;

use std::env;
use std::fmt::Display;
use std::fs;

use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use bevy::window::WindowMode;
use sim::map::Map;
use sim::units::UnitRules;

use crate::animation::AnimationPlugin;
use crate::battle::{BattlePlugin, PLAYER};
use crate::camera::CameraPlugin;
use crate::destruction::DestructionPlugin;
use crate::effects::EffectsPlugin;
use crate::health_bars::HealthBarsPlugin;
use crate::lighting::LightingPlugin;
use crate::main_menu::MainMenuPlugin;
use crate::orders::OrdersPlugin;
use crate::outline::OutlinePlugin;
use crate::overlay::OverlayPlugin;
use crate::pixel_view::PixelViewPlugin;
use crate::selection::SelectionPlugin;
use crate::terrain::TerrainPlugin;
use crate::units::UnitsPlugin;

/// Name of the map file that is loaded if the command line names none.
const DEFAULT_MAP: &str = "manoever";
const UNIT_RULES_PATH: &str = "assets/rules/units.ron";

fn main() -> AppExit {
    let map_name = env::args().nth(1);
    let (map, rules) = match load_match(map_name.as_deref().unwrap_or(DEFAULT_MAP)) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("{error}");
            return AppExit::error();
        }
    };
    let map_size = Vec2::new(map.width() as f32, map.height() as f32);
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Sendeschluss".into(),
                mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            CameraPlugin {
                map_size,
                battle_start: centre_of_own_units(&map),
            },
            PixelViewPlugin,
            LightingPlugin,
            OutlinePlugin,
            TerrainPlugin { map: map.clone() },
            BattlePlugin { map, rules },
            UnitsPlugin,
            AnimationPlugin,
            EffectsPlugin,
            DestructionPlugin,
            SelectionPlugin,
            OrdersPlugin,
            HealthBarsPlugin,
            OverlayPlugin,
            MainMenuPlugin,
        ))
        .run()
}

fn load_match(map_name: &str) -> Result<(Map, UnitRules), String> {
    Ok((
        load(&format!("assets/maps/{map_name}.ron"), Map::from_ron)?,
        load(UNIT_RULES_PATH, UnitRules::from_ron)?,
    ))
}

fn load<T, E: Display>(path: &str, parse: fn(&str) -> Result<T, E>) -> Result<T, String> {
    let text = fs::read_to_string(FileAssetReader::get_base_path().join(path))
        .map_err(|error| format!("cannot load {path}: {error}"))?;
    parse(&text).map_err(|error| format!("cannot load {path}: {error}"))
}

/// Centre of the area in which the player starts, in cells.
fn centre_of_own_units(map: &Map) -> Option<Vec2> {
    map.start_units()
        .iter()
        .filter(|start| start.side == PLAYER)
        .map(|start| Vec2::new(start.cell.x.into(), start.cell.y.into()) + 0.5)
        .map(|centre| Rect::from_corners(centre, centre))
        .reduce(|area, unit| area.union(unit))
        .map(|area| area.center())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_maps_by_the_name_of_their_file() {
        for name in [DEFAULT_MAP, "truppenuebungsplatz", "testgefecht"] {
            if let Err(error) = load_match(name) {
                panic!("{error}");
            }
        }
        let error = load_match("mondbasis").unwrap_err();
        assert!(
            error.starts_with("cannot load assets/maps/mondbasis.ron: "),
            "{error}"
        );
    }
}
