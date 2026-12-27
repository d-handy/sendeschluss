//! Plays the sounds of the battle and the interface.

use bevy::audio::Volume;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use crate::camera::{WorldCamera, pixels_per_cell};
use crate::pixel_view::{VIEW_HEIGHT, VIEW_WIDTH};
use crate::volume::Volumes;

/// More sounds from the map at once would only be noise.
const MAX_PLAYING: usize = 24;
const MAX_PLAYING_OF_ONE_KIND: usize = 6;

/// Sounds from the map play up to this share faster or slower, so that steady fire does not sound mechanical.
const SPEED_VARIATION: f32 = 0.05;

pub struct SoundsPlugin;

impl Plugin for SoundsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_sounds)
            .add_observer(play)
            .add_observer(click_on_activation);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Rifle,
    MachineGun,
    Rocket,
    RocketImpact,
    Laser,
    Explosion,
    Collapse,
    Static,
    Click,
}

impl Sound {
    /// In the order of their numbers.
    const ALL: [Self; 9] = [
        Self::Rifle,
        Self::MachineGun,
        Self::Rocket,
        Self::RocketImpact,
        Self::Laser,
        Self::Explosion,
        Self::Collapse,
        Self::Static,
        Self::Click,
    ];

    fn file(self) -> &'static str {
        match self {
            Self::Rifle => "sounds/rifle.wav",
            Self::MachineGun => "sounds/machine_gun.wav",
            Self::Rocket => "sounds/rocket.wav",
            Self::RocketImpact | Self::Explosion => "sounds/explosion.wav",
            Self::Laser => "sounds/laser.wav",
            Self::Collapse => "sounds/collapse.wav",
            Self::Static => "sounds/static.wav",
            Self::Click => "sounds/click.wav",
        }
    }

    /// Loudness compared with the other sounds, from 0 to 1. All files have the same peak.
    fn loudness(self) -> f32 {
        match self {
            Self::MachineGun => 0.25,
            Self::Rifle => 0.3,
            Self::Laser | Self::Static => 0.35,
            Self::Rocket | Self::RocketImpact | Self::Click => 0.4,
            Self::Explosion | Self::Collapse => 0.6,
        }
    }

    /// A faster sound is also higher.
    fn speed(self) -> f32 {
        match self {
            Self::RocketImpact => 1.4,
            _ => 1.0,
        }
    }
}

#[derive(Event, Clone, Copy)]
pub struct PlaySound {
    sound: Sound,
    /// Where the sound comes from. Sounds of the interface have no place.
    place: Option<Vec3>,
}

impl PlaySound {
    pub fn at(sound: Sound, place: Vec3) -> Self {
        Self {
            sound,
            place: Some(place),
        }
    }

    pub fn click() -> Self {
        Self {
            sound: Sound::Click,
            place: None,
        }
    }
}

#[derive(Resource, Default)]
struct SoundFiles([Handle<AudioSource>; Sound::ALL.len()]);

#[derive(Component)]
struct Playing(Sound);

fn load_sounds(mut commands: Commands, assets: Res<AssetServer>) {
    let files = Sound::ALL.map(|sound| assets.load(sound.file()));
    commands.insert_resource(SoundFiles(files));
}

fn play(
    request: On<PlaySound>,
    mut commands: Commands,
    files: Res<SoundFiles>,
    volumes: Res<Volumes>,
    camera: Single<&WorldCamera>,
    playing: Query<&Playing>,
    mut count: Local<u32>,
) {
    let PlaySound { sound, place } = *request;
    let mut loudness = sound.loudness() * f32::from(volumes.effects) / 100.0;
    let mut speed = sound.speed();
    if let Some(place) = place {
        loudness *= audible_share(&camera, place);
        // Multiples of the golden ratio spread evenly without a pattern.
        let variation = (*count as f32 * 0.618).fract() * 2.0 - 1.0;
        speed *= 1.0 + SPEED_VARIATION * variation;
        *count = (*count + 1) % 1000;
        // Clicks always answer the player, however loud the battle is.
        if playing.count() >= MAX_PLAYING {
            return;
        }
    }
    let same = playing.iter().filter(|playing| playing.0 == sound).count();
    if loudness == 0.0 || same >= MAX_PLAYING_OF_ONE_KIND {
        return;
    }
    commands.spawn((
        Playing(sound),
        AudioPlayer::new(files.0[sound as usize].clone()),
        PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(loudness))
            .with_speed(speed),
    ));
}

/// 1 in the view. Outside, sounds fade and fall silent one view width away from its edge.
fn audible_share(camera: &WorldCamera, place: Vec3) -> f32 {
    let corner = camera.corner_pixel().as_vec2();
    let size = Vec2::new(VIEW_WIDTH as f32, VIEW_HEIGHT as f32);
    let place = place.xz() * pixels_per_cell();
    let closest = place.clamp(corner, corner + size);
    (1.0 - place.distance(closest) / size.x).max(0.0)
}

/// Buttons that are disabled do not send this event.
fn click_on_activation(_: On<Activate>, mut commands: Commands) {
    commands.trigger(PlaySound::click());
}

/// Collects the sounds that the systems of a test request.
#[cfg(test)]
pub mod recording {
    use super::*;

    #[derive(Resource, Default)]
    struct Requested(Vec<Sound>);

    pub fn record_sounds(app: &mut App) {
        app.init_resource::<Requested>().add_observer(
            |request: On<PlaySound>, mut requested: ResMut<Requested>| {
                requested.0.push(request.sound);
            },
        );
    }

    /// The sounds since the last call.
    pub fn take_sounds(world: &mut World) -> Vec<Sound> {
        std::mem::take(&mut world.resource_mut::<Requested>().0)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::input_focus::FocusedInput;
    use bevy::ui::InteractionDisabled;
    use bevy::ui_widgets::{Button, ButtonPlugin};

    use super::recording::{record_sounds, take_sounds};
    use super::*;

    /// Without `AudioPlugin`, sounds never end.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .init_resource::<Volumes>()
            .add_plugins(SoundsPlugin);
        app.world_mut().spawn(WorldCamera::at_start());
        app.update();
        app
    }

    fn request(app: &mut App, request: PlaySound) {
        let world = app.world_mut();
        world.trigger(request);
        world.flush();
    }

    fn playing(app: &mut App, sound: Sound) -> usize {
        let mut playing = app.world_mut().query::<&Playing>();
        let playing = playing.iter(app.world());
        playing.filter(|playing| playing.0 == sound).count()
    }

    fn view_centre() -> Vec3 {
        let centre = WorldCamera::at_start().centre_pixel().as_vec2() / pixels_per_cell();
        Vec3::new(centre.x, 0.0, centre.y)
    }

    #[test]
    fn every_sound_has_a_file() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for sound in Sound::ALL {
            assert!(assets.join(sound.file()).is_file(), "{sound:?}");
        }
    }

    #[test]
    fn sounds_fade_outside_the_view() {
        let camera = WorldCamera::at_start();
        let view_width = VIEW_WIDTH as f32 / pixels_per_cell().x;
        for (view_widths_from_centre, expected) in
            [(0.0, 1.0), (0.49, 1.0), (1.0, 0.5), (1.5, 0.0), (3.0, 0.0)]
        {
            for side in [-1.0, 1.0] {
                let place = view_centre() + side * view_widths_from_centre * view_width * Vec3::X;
                let share = audible_share(&camera, place);
                assert!((share - expected).abs() < 0.01, "{place}: {share}");
            }
        }
    }

    #[test]
    fn sounds_too_far_away_do_not_play() {
        let mut app = app();
        let place = view_centre() + 100.0 * Vec3::X;
        request(&mut app, PlaySound::at(Sound::Rifle, place));
        assert_eq!(playing(&mut app, Sound::Rifle), 0);
    }

    #[test]
    fn only_a_few_sounds_play_at_once_but_clicks_always_do() {
        let mut app = app();
        for sound in Sound::ALL {
            if sound == Sound::Click {
                continue;
            }
            for _ in 0..10 {
                request(&mut app, PlaySound::at(sound, view_centre()));
            }
            assert!(playing(&mut app, sound) <= MAX_PLAYING_OF_ONE_KIND);
        }
        assert_eq!(playing(&mut app, Sound::Rifle), MAX_PLAYING_OF_ONE_KIND);
        let all = app
            .world_mut()
            .query::<&Playing>()
            .iter(app.world())
            .count();
        assert_eq!(all, MAX_PLAYING);

        request(&mut app, PlaySound::click());
        assert_eq!(playing(&mut app, Sound::Click), 1);
    }

    #[test]
    fn nothing_plays_at_volume_zero() {
        let mut app = app();
        app.world_mut().resource_mut::<Volumes>().effects = 0;
        request(&mut app, PlaySound::click());
        assert_eq!(playing(&mut app, Sound::Click), 0);
    }

    #[test]
    fn only_enabled_buttons_click() {
        let mut app = App::new();
        app.add_plugins(ButtonPlugin)
            .add_observer(click_on_activation);
        record_sounds(&mut app);
        let world = app.world_mut();
        let window = world.spawn_empty().id();
        let enabled = world.spawn(Button).id();
        let disabled = world.spawn((Button, InteractionDisabled)).id();
        for (button, sounds) in [(enabled, vec![Sound::Click]), (disabled, vec![])] {
            let enter = KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: Key::Enter,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window,
            };
            world.trigger(FocusedInput::new(button, enter, window));
            world.flush();
            assert_eq!(take_sounds(world), sounds);
        }
    }
}
