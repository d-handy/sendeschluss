mod animation;
mod announcer;
mod battle;
mod buildings;
mod camera;
mod cursors;
mod destruction;
mod effects;
mod flimmer;
mod health_bars;
mod lighting;
mod main_menu;
mod measurement;
mod minimap;
mod music;
mod orders;
mod outline;
mod overlay;
mod palette;
mod pixel_view;
mod placement;
mod rally_point;
mod selection;
mod selection_panel;
mod sidebar;
mod sounds;
mod terrain;
mod texts;
mod units;
mod volume;

use std::env;
use std::fmt::Display;
use std::fs;

use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use bevy::window::{PresentMode, WindowMode};
use sim::buildings::BuildingRules;
use sim::flimmer::FlimmerRules;
use sim::map::Map;
use sim::rules::Rules;
use sim::units::UnitRules;

use crate::animation::AnimationPlugin;
use crate::announcer::AnnouncerPlugin;
use crate::battle::{BattlePlugin, PLAYER};
use crate::buildings::BuildingsPlugin;
use crate::camera::CameraPlugin;
use crate::cursors::CursorsPlugin;
use crate::destruction::DestructionPlugin;
use crate::effects::EffectsPlugin;
use crate::flimmer::FlimmerPlugin;
use crate::health_bars::HealthBarsPlugin;
use crate::lighting::LightingPlugin;
use crate::main_menu::MainMenuPlugin;
use crate::measurement::MeasurementPlugin;
use crate::minimap::MinimapPlugin;
use crate::music::MusicPlugin;
use crate::orders::OrdersPlugin;
use crate::outline::OutlinePlugin;
use crate::overlay::OverlayPlugin;
use crate::pixel_view::PixelViewPlugin;
use crate::placement::PlacementPlugin;
use crate::rally_point::RallyPointPlugin;
use crate::selection::SelectionPlugin;
use crate::selection_panel::SelectionPanelPlugin;
use crate::sidebar::SidebarPlugin;
use crate::sounds::SoundsPlugin;
use crate::terrain::TerrainPlugin;
use crate::texts::Texts;
use crate::units::UnitsPlugin;
use crate::volume::VolumePlugin;

/// Name of the map file that is loaded if the command line names none.
const DEFAULT_MAP: &str = "manoever";
const UNIT_RULES_PATH: &str = "assets/rules/units.ron";
const BUILDING_RULES_PATH: &str = "assets/rules/buildings.ron";
const FLIMMER_RULES_PATH: &str = "assets/rules/flimmer.ron";
const TEXTS_PATH: &str = "assets/texts/de.ron";
/// Argument that measures the frame rate on the map instead of starting a match.
const MEASURE_FLAG: &str = "--measure";

#[derive(Debug, PartialEq)]
struct Options {
    map_name: String,
    is_measuring: bool,
}

impl Options {
    fn parse(arguments: impl Iterator<Item = String>) -> Self {
        let (flags, names): (Vec<_>, Vec<_>) =
            arguments.partition(|argument| argument == MEASURE_FLAG);
        Self {
            map_name: names
                .into_iter()
                .next()
                .unwrap_or_else(|| DEFAULT_MAP.into()),
            is_measuring: !flags.is_empty(),
        }
    }
}

fn main() -> AppExit {
    let options = Options::parse(env::args().skip(1));
    let loaded = load_match(&options.map_name)
        .and_then(|(map, rules)| Ok((map, rules, load(TEXTS_PATH, Texts::from_ron)?)));
    let (map, rules, texts) = match loaded {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("{error}");
            return AppExit::error();
        }
    };
    let map_size = Vec2::new(map.width() as f32, map.height() as f32);
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: texts.window_title.clone(),
            mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
            present_mode: if options.is_measuring {
                PresentMode::AutoNoVsync
            } else {
                PresentMode::default()
            },
            ..default()
        }),
        ..default()
    }))
    .insert_resource(texts)
    .add_plugins((
        CameraPlugin {
            map_size,
            battle_start: centre_of_own_units(&map),
            is_movable: !options.is_measuring,
        },
        PixelViewPlugin,
        LightingPlugin,
        OutlinePlugin,
        TerrainPlugin { map: map.clone() },
        BattlePlugin { map, rules },
        UnitsPlugin,
        BuildingsPlugin,
        FlimmerPlugin,
        AnimationPlugin,
        EffectsPlugin,
        DestructionPlugin,
    ))
    // Bevy accepts at most 15 plugins at once.
    .add_plugins((
        SelectionPlugin,
        SelectionPanelPlugin,
        OrdersPlugin,
        CursorsPlugin,
        HealthBarsPlugin,
        OverlayPlugin,
        AnnouncerPlugin,
        SidebarPlugin,
        MinimapPlugin,
        RallyPointPlugin,
        PlacementPlugin,
        MainMenuPlugin,
        VolumePlugin,
        SoundsPlugin,
        MusicPlugin,
    ));
    if options.is_measuring {
        app.add_plugins(MeasurementPlugin {
            map_name: options.map_name,
        });
    }
    app.run()
}

fn load_match(map_name: &str) -> Result<(Map, Rules), String> {
    Ok((
        load(&format!("assets/maps/{map_name}.ron"), Map::from_ron)?,
        Rules {
            units: load(UNIT_RULES_PATH, UnitRules::from_ron)?,
            buildings: load(BUILDING_RULES_PATH, BuildingRules::from_ron)?,
            flimmer: load(FLIMMER_RULES_PATH, FlimmerRules::from_ron)?,
        },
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
    fn reads_the_map_and_the_measuring_mode_from_the_command_line() {
        for (arguments, map_name, is_measuring) in [
            (vec![], DEFAULT_MAP, false),
            (vec!["testgefecht"], "testgefecht", false),
            (vec!["--measure"], DEFAULT_MAP, true),
            (vec!["leistungstest", "--measure"], "leistungstest", true),
            (vec!["--measure", "leistungstest"], "leistungstest", true),
        ] {
            let options = Options::parse(arguments.iter().map(ToString::to_string));
            let expected = Options {
                map_name: map_name.into(),
                is_measuring,
            };
            assert_eq!(options, expected, "{arguments:?}");
        }
    }

    #[test]
    fn loads_maps_by_the_name_of_their_file() {
        for name in [
            DEFAULT_MAP,
            "truppenuebungsplatz",
            "testgefecht",
            "leistungstest",
        ] {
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
