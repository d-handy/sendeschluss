//! Lets the player change the volume of the effects with + and -, and that of the music with Ctrl in addition.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::main_menu::{CHROME, GLASS, PHOSPHOR, text};
use crate::sounds::PlaySound;
use crate::texts::Texts;

const STEP_PERCENT: u8 = 10;
const DISPLAY_SECONDS: f32 = 1.5;

pub struct VolumePlugin;

impl Plugin for VolumePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Volumes>()
            .add_systems(Update, (adjust_volumes, hide_volume));
    }
}

/// In percent
#[derive(Resource)]
pub struct Volumes {
    pub effects: u8,
    pub music: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            effects: 70,
            music: 50,
        }
    }
}

/// Shows a volume for a moment after a change.
#[derive(Component)]
struct VolumeDisplay(Timer);

fn adjust_volumes(
    mut commands: Commands,
    mut inputs: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    assets: Res<AssetServer>,
    texts: Res<Texts>,
    mut volumes: ResMut<Volumes>,
    displays: Query<Entity, With<VolumeDisplay>>,
) {
    let is_music = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let old = if is_music {
        volumes.music
    } else {
        volumes.effects
    };
    let mut percent = old;
    let mut has_input = false;
    for input in inputs.read().filter(|input| input.state.is_pressed()) {
        // The character and not the place of the key, which differs between keyboard layouts.
        let Key::Character(character) = &input.logical_key else {
            continue;
        };
        percent = match character.as_str() {
            "+" => (percent + STEP_PERCENT).min(100),
            "-" => percent.saturating_sub(STEP_PERCENT),
            _ => continue,
        };
        has_input = true;
    }
    if !has_input {
        return;
    }

    for display in &displays {
        commands.entity(display).despawn();
    }
    if is_music {
        show_volume(&mut commands, &assets, &texts.volume.music(percent));
        volumes.music = percent;
    } else {
        show_volume(&mut commands, &assets, &texts.volume.effects(percent));
        volumes.effects = percent;
        if percent != old {
            // Lets the player hear the new volume.
            commands.trigger(PlaySound::click());
        }
    }
}

fn show_volume(commands: &mut Commands, assets: &AssetServer, content: &str) {
    let monitor = assets.load("fonts/VT323-Regular.ttf");
    commands.spawn((
        VolumeDisplay(Timer::from_seconds(DISPLAY_SECONDS, TimerMode::Once)),
        GlobalZIndex(2),
        // Lets clicks through to the buttons and the map.
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            left: px(0),
            right: px(0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            Pickable::IGNORE,
            Node {
                padding: UiRect::axes(px(14), px(8)),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(5)),
                ..default()
            },
            BackgroundColor(GLASS),
            BorderColor::all(CHROME),
            children![(Pickable::IGNORE, text(content, &monitor, 32.0, PHOSPHOR))],
        )],
    ));
}

fn hide_volume(
    mut commands: Commands,
    time: Res<Time>,
    mut displays: Query<(Entity, &mut VolumeDisplay)>,
) {
    for (entity, mut display) in &mut displays {
        if display.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::ButtonState;

    use super::*;
    use crate::texts::german_texts;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Font>()
            .insert_resource(german_texts())
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<KeyboardInput>()
            .add_plugins(VolumePlugin);
        app
    }

    fn type_character(app: &mut App, key_code: KeyCode, character: &str) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Character(character.into()),
            state: ButtonState::Pressed,
            text: Some(character.into()),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    #[test]
    fn plus_and_minus_change_the_volumes_within_their_limits() {
        // On a German keyboard, + is at the place of the right bracket.
        let louder = (KeyCode::BracketRight, "+");
        let quieter = (KeyCode::Slash, "-");
        for (is_music, name) in [(false, "TON"), (true, "MUSIK")] {
            let mut app = app();
            if is_music {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.press(KeyCode::ControlLeft);
            }
            for ((key_code, character), times, expected) in [
                (louder, 6, 100),
                (quieter, 1, 90),
                (quieter, 12, 0),
                (louder, 1, 10),
            ] {
                for _ in 0..times {
                    type_character(&mut app, key_code, character);
                }
                let volumes = app.world().resource::<Volumes>();
                let default = Volumes::default();
                let (effects, music) = if is_music {
                    (default.effects, expected)
                } else {
                    (expected, default.music)
                };
                assert_eq!((volumes.effects, volumes.music), (effects, music));

                let world = app.world_mut();
                let mut texts = world.query::<&Text>();
                let shown: Vec<_> = texts.iter(world).map(|text| text.0.clone()).collect();
                assert_eq!(shown, [format!("{name} {expected} %")]);
            }
        }
    }
}
