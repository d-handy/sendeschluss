mod lighting;
mod pixel_view;
mod terrain;

use std::error::Error;
use std::fs;

use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use sim::map::Map;

use crate::lighting::LightingPlugin;
use crate::pixel_view::{PixelViewPlugin, VIEW_HEIGHT, VIEW_WIDTH};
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
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Sendeschluss".into(),
                resolution: (VIEW_WIDTH * 2, VIEW_HEIGHT * 2).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((PixelViewPlugin, LightingPlugin, TerrainPlugin { map }))
        .run()
}

fn load_map() -> Result<Map, Box<dyn Error>> {
    let text = fs::read_to_string(FileAssetReader::get_base_path().join(MAP_PATH))?;
    Ok(Map::from_ron(&text)?)
}
