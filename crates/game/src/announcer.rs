//! Shows Kniffka's portrait and his message at the bottom left of the battle.

use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::prelude::*;
use bevy::text::LetterSpacing;

use crate::main_menu::{AMBER, CHROME, GLASS, MUTED_TEXT, Screen, text};
use crate::pixel_view::ViewLayout;
use crate::selection::CoversMap;
use crate::texts::{AnnouncerTexts, Texts};

/// Width and height of the portrait file in pixels.
const PORTRAIT_SIZE: f32 = 96.0;

pub struct AnnouncerPlugin;

impl Plugin for AnnouncerPlugin {
    fn build(&self, app: &mut App) {
        // The battle goes on after a look at the menu, so the greeting must not come again.
        app.add_systems(OnEnter(Screen::Battle), greet.run_if(run_once))
            .add_observer(announce)
            .add_systems(Update, remove_old_messages.run_if(in_state(Screen::Battle)));
    }
}

/// Something that Kniffka says. It replaces his last message.
#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announcement {
    Greeting,
    /// The player tried to place a building where it cannot stand.
    InvalidSite,
}

impl Announcement {
    fn seconds(self) -> f32 {
        match self {
            Self::Greeting => 8.0,
            Self::InvalidSite => 4.0,
        }
    }

    fn text(self, texts: &AnnouncerTexts) -> &str {
        match self {
            Self::Greeting => &texts.greeting,
            Self::InvalidSite => &texts.invalid_site,
        }
    }
}

/// Panel with a message. It disappears when the time is up.
#[derive(Component)]
struct Panel(Timer);

fn greet(mut commands: Commands) {
    commands.trigger(Announcement::Greeting);
}

fn announce(
    announcement: On<Announcement>,
    mut commands: Commands,
    panels: Query<Entity, With<Panel>>,
    assets: Res<AssetServer>,
    layout: Res<ViewLayout>,
    texts: Res<Texts>,
) {
    for panel in &panels {
        commands.entity(panel).despawn();
    }
    let portrait = assets
        .load_builder()
        // Smoothing would blur the pixels.
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.sampler = ImageSampler::nearest();
        })
        .load("portraits/kniffka_neutral.png");
    let label = assets.load("fonts/BarlowCondensed-SemiBold.ttf");
    let monitor = assets.load("fonts/VT323-Regular.ttf");
    // The pixels of the portrait are as large as those of the world.
    let portrait_size = px(PORTRAIT_SIZE * layout.units_per_pixel);

    commands.spawn((
        Panel(Timer::from_seconds(announcement.seconds(), TimerMode::Once)),
        DespawnOnExit(Screen::Battle),
        CoversMap,
        GlobalZIndex(1),
        Node {
            position_type: PositionType::Absolute,
            left: px(16),
            bottom: px(16),
            width: px(500),
            padding: UiRect::all(px(12)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            column_gap: px(16),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(CHROME),
        children![
            (
                ImageNode::new(portrait),
                Node {
                    width: portrait_size,
                    height: portrait_size,
                    flex_shrink: 0.0,
                    ..default()
                },
            ),
            (
                Node {
                    // The text wraps in the space beside the portrait.
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    ..default()
                },
                children![
                    (
                        text(&texts.announcer.name, &label, 24.0, MUTED_TEXT),
                        LetterSpacing::Px(1.0),
                    ),
                    text(announcement.text(&texts.announcer), &monitor, 28.0, AMBER),
                ],
            ),
        ],
    ));
}

fn remove_old_messages(
    mut commands: Commands,
    time: Res<Time>,
    mut panels: Query<(Entity, &mut Panel)>,
) {
    for (entity, mut panel) in &mut panels {
        if panel.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::texts::german_texts;

    const PICTURES_PER_SECOND: u32 = 10;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                Duration::from_secs(1) / PICTURES_PER_SECOND,
            ))
            .init_resource::<ViewLayout>()
            .insert_resource(german_texts())
            .init_state::<Screen>()
            .add_plugins(AnnouncerPlugin);
        app
    }

    fn change_to(app: &mut App, screen: Screen) {
        app.insert_resource(NextState::Pending(screen));
        app.update();
    }

    fn wait(app: &mut App, seconds: u32) {
        for _ in 0..seconds * PICTURES_PER_SECOND {
            app.update();
        }
    }

    fn shows_message(app: &mut App) -> bool {
        let mut panels = app.world_mut().query::<&Panel>();
        panels.iter(app.world()).count() == 1
    }

    #[test]
    fn greeting_disappears_after_a_few_seconds() {
        let mut app = app();
        app.update();
        assert!(!shows_message(&mut app));
        change_to(&mut app, Screen::Battle);
        wait(&mut app, 7);
        assert!(shows_message(&mut app));
        wait(&mut app, 2);
        assert!(!shows_message(&mut app));
    }

    #[test]
    fn a_new_message_replaces_the_last_one() {
        let mut app = app();
        change_to(&mut app, Screen::Battle);
        app.world_mut().trigger(Announcement::InvalidSite);
        app.world_mut().flush();
        assert!(shows_message(&mut app));
        let message = german_texts().announcer.invalid_site;
        let mut texts = app.world_mut().query::<&Text>();
        assert!(texts.iter(app.world()).any(|text| text.0 == message));
        wait(&mut app, 5);
        assert!(!shows_message(&mut app));
    }

    #[test]
    fn greeting_comes_only_once() {
        let mut app = app();
        change_to(&mut app, Screen::Battle);
        assert!(shows_message(&mut app));
        change_to(&mut app, Screen::MainMenu);
        assert!(!shows_message(&mut app));
        change_to(&mut app, Screen::Battle);
        assert!(!shows_message(&mut app));
    }
}
