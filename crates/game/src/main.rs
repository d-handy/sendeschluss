use bevy::prelude::*;

fn main() -> AppExit {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Sendeschluss".into(),
                ..default()
            }),
            ..default()
        }))
        .run()
}
