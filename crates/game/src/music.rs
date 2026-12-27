//! Plays a march in the menu and two tracks in turn during the battle.

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::main_menu::Screen;
use crate::volume::Volumes;

const MENU_FILE: &str = "music/alte_kameraden.ogg";

/// Track of the battle. All times count from its beginning, in seconds.
struct Track {
    file: &'static str,
    /// Length of the quiet beginning. It plays under the end of the previous track.
    intro: f32,
    /// When the track fades out, before its own quiet end.
    fade_at: f32,
}

/// The battle begins with the track that has the shorter quiet beginning.
const BATTLE_TRACKS: [Track; 2] = [
    Track {
        file: "music/technomania101.ogg",
        intro: 3.0,
        fade_at: 123.0,
    },
    Track {
        file: "music/sassy_sultan.ogg",
        intro: 13.0,
        fade_at: 112.0,
    },
];

const TRACK_FADE_SECONDS: f32 = 2.0;
const SCREEN_FADE_SECONDS: f32 = 1.0;

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::MainMenu), start_menu_music)
            .add_systems(OnEnter(Screen::Battle), start_battle_music)
            .add_systems(OnExit(Screen::MainMenu), fade_out)
            .add_systems(OnExit(Screen::Battle), fade_out)
            .add_systems(Update, (change_tracks, fade, set_volume).chain());
    }
}

#[derive(Component)]
struct Music {
    /// In seconds
    age: f32,
    /// Falls from 1 to 0 while the music fades out.
    level: f32,
    /// Duration of the fade as soon as it has begun.
    fade_seconds: Option<f32>,
    /// Number of the battle track. The march of the menu has none.
    track: Option<usize>,
    /// Whether the next track has already begun.
    has_successor: bool,
}

impl Music {
    fn loudness(&self, volumes: &Volumes) -> Volume {
        Volume::Linear(self.level * f32::from(volumes.music) / 100.0)
    }
}

fn start(
    commands: &mut Commands,
    assets: &AssetServer,
    volumes: &Volumes,
    file: &'static str,
    playback: PlaybackSettings,
    track: Option<usize>,
) {
    let music = Music {
        age: 0.0,
        level: 1.0,
        fade_seconds: None,
        track,
        has_successor: false,
    };
    commands.spawn((
        AudioPlayer::new(assets.load(file)),
        playback.with_volume(music.loudness(volumes)),
        music,
    ));
}

fn start_menu_music(mut commands: Commands, assets: Res<AssetServer>, volumes: Res<Volumes>) {
    let playback = PlaybackSettings::LOOP;
    start(&mut commands, &assets, &volumes, MENU_FILE, playback, None);
}

fn start_battle_music(mut commands: Commands, assets: Res<AssetServer>, volumes: Res<Volumes>) {
    start_track(&mut commands, &assets, &volumes, 0);
}

fn start_track(commands: &mut Commands, assets: &AssetServer, volumes: &Volumes, number: usize) {
    let file = BATTLE_TRACKS[number].file;
    let playback = PlaybackSettings::ONCE;
    start(commands, assets, volumes, file, playback, Some(number));
}

fn fade_out(mut music: Query<&mut Music>) {
    for mut music in &mut music {
        music.fade_seconds = Some(SCREEN_FADE_SECONDS);
        music.track = None;
    }
}

fn change_tracks(
    mut commands: Commands,
    // Playback goes on in real time, even if a slow frame holds the battle back.
    time: Res<Time<Real>>,
    assets: Res<AssetServer>,
    volumes: Res<Volumes>,
    mut music: Query<&mut Music>,
) {
    for mut music in &mut music {
        music.age += time.delta_secs();
        let Some(number) = music.track else {
            continue;
        };
        let next = (number + 1) % BATTLE_TRACKS.len();
        let fade_at = BATTLE_TRACKS[number].fade_at;
        if !music.has_successor && music.age >= fade_at - BATTLE_TRACKS[next].intro {
            start_track(&mut commands, &assets, &volumes, next);
            music.has_successor = true;
        }
        if music.age >= fade_at {
            music.fade_seconds = Some(TRACK_FADE_SECONDS);
        }
    }
}

fn fade(mut commands: Commands, time: Res<Time<Real>>, mut music: Query<(Entity, &mut Music)>) {
    for (entity, mut music) in &mut music {
        if let Some(seconds) = music.fade_seconds {
            music.level -= time.delta_secs() / seconds;
            if music.level <= 0.0 {
                commands.entity(entity).despawn();
            }
        }
    }
}

fn set_volume(volumes: Res<Volumes>, mut music: Query<(&Music, &mut AudioSink)>) {
    for (music, mut sink) in &mut music {
        sink.set_volume(music.loudness(&volumes));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;

    use super::*;

    const PICTURES_PER_SECOND: u32 = 10;
    const TECHNOMANIA: &str = BATTLE_TRACKS[0].file;
    const SASSY_SULTAN: &str = BATTLE_TRACKS[1].file;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<AudioSource>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                Duration::from_secs(1) / PICTURES_PER_SECOND,
            ))
            .init_resource::<Volumes>()
            .init_state::<Screen>()
            .add_plugins(MusicPlugin);
        app
    }

    fn change_to(app: &mut App, screen: Screen) {
        app.insert_resource(NextState::Pending(screen));
        app.update();
    }

    fn wait(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * PICTURES_PER_SECOND as f32).round() as u32 {
            app.update();
        }
    }

    /// Files that play, from the oldest to the newest.
    fn playing(app: &mut App) -> Vec<String> {
        let mut players = app.world_mut().query::<(&AudioPlayer, &Music)>();
        let mut players: Vec<_> = players.iter(app.world()).collect();
        players.sort_by(|(_, a), (_, b)| b.age.total_cmp(&a.age));
        let files = players.iter().map(|(player, _)| player.0.path());
        files.map(|path| path.unwrap().to_string()).collect()
    }

    #[test]
    fn every_track_has_a_file() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for file in [MENU_FILE, TECHNOMANIA, SASSY_SULTAN] {
            assert!(assets.join(file).is_file(), "{file}");
        }
    }

    #[test]
    fn menu_and_battle_have_their_own_music() {
        let mut app = app();
        app.update();
        assert_eq!(playing(&mut app), [MENU_FILE]);

        change_to(&mut app, Screen::Battle);
        assert_eq!(playing(&mut app), [MENU_FILE, TECHNOMANIA]);
        wait(&mut app, SCREEN_FADE_SECONDS + 0.2);
        assert_eq!(playing(&mut app), [TECHNOMANIA]);

        change_to(&mut app, Screen::MainMenu);
        wait(&mut app, SCREEN_FADE_SECONDS + 0.2);
        assert_eq!(playing(&mut app), [MENU_FILE]);
    }

    #[test]
    fn quick_changes_of_the_screen_leave_one_piece() {
        let mut app = app();
        for screen in [Screen::Battle, Screen::MainMenu, Screen::Battle] {
            change_to(&mut app, screen);
        }
        wait(&mut app, SCREEN_FADE_SECONDS + 0.2);
        assert_eq!(playing(&mut app), [TECHNOMANIA]);
    }

    #[test]
    fn battle_tracks_overlap_and_take_turns() {
        let mut app = app();
        change_to(&mut app, Screen::Battle);
        wait(&mut app, SCREEN_FADE_SECONDS + 0.2);
        for (current, next) in [(0, 1), (1, 0), (0, 1)] {
            let (current, next) = (&BATTLE_TRACKS[current], &BATTLE_TRACKS[next]);
            // Ends as soon as the next track begins.
            for _ in 0..200 * PICTURES_PER_SECOND {
                if playing(&mut app).len() > 1 {
                    break;
                }
                assert_eq!(playing(&mut app), [current.file]);
                app.update();
            }
            // The next one is loud when the current one begins to fade.
            wait(&mut app, next.intro);
            assert_eq!(playing(&mut app), [current.file, next.file]);
            wait(&mut app, TRACK_FADE_SECONDS + 0.3);
            assert_eq!(playing(&mut app), [next.file]);
        }
    }

    #[test]
    fn volume_counts_for_new_and_fading_music() {
        let mut app = app();
        app.world_mut().resource_mut::<Volumes>().music = 80;
        app.update();
        let mut settings = app.world_mut().query::<&PlaybackSettings>();
        let settings = settings.single(app.world()).unwrap();
        assert_eq!(settings.volume, Volume::Linear(0.8));

        let fading = Music {
            age: 5.0,
            level: 0.5,
            fade_seconds: Some(1.0),
            track: None,
            has_successor: false,
        };
        let volumes = app.world().resource::<Volumes>();
        assert_eq!(fading.loudness(volumes), Volume::Linear(0.4));
    }
}
