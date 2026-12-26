mod camera;
mod lighting;
mod main_menu;
mod outline;
mod palette;
mod pixel_view;
mod terrain;

use std::error::Error;
use std::fs;

use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use bevy::window::WindowMode;
use sim::map::Map;

use crate::camera::CameraPlugin;
use crate::lighting::LightingPlugin;
use crate::main_menu::MainMenuPlugin;
use crate::outline::OutlinePlugin;
use crate::pixel_view::PixelViewPlugin;
use crate::terrain::TerrainPlugin;

const MAP_PATH: &str = "assets/maps/manoever.ron";

fn main() -> AppExit {
    let map = match load_map() {
        Ok(map) => map,
        Err(error) => {
            eprintln!("cannot load {MAP_PATH}: {error}");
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
            CameraPlugin { map_size },
            PixelViewPlugin,
            LightingPlugin,
            OutlinePlugin,
            TerrainPlugin { map },
            MainMenuPlugin,
        ))
        .run()
}

fn load_map() -> Result<Map, Box<dyn Error>> {
    let text = fs::read_to_string(FileAssetReader::get_base_path().join(MAP_PATH))?;
    Ok(Map::from_ron(&text)?)
}
