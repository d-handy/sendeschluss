//! Main menu on top of the darkened map, after `docs/design/screens/07-main-menu.jpg`.
//!
//! Sizes are pixels of the 1920 × 1080 design. `UiScale` adapts them to the window.

use bevy::audio::Volume;
use bevy::input_focus::tab_navigation::{
    NavAction, TabGroup, TabIndex, TabNavigation, TabNavigationPlugin,
};
use bevy::input_focus::{AutoFocus, FocusCause, InputFocus};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::{Activate, Button, observe};

const TEXT: Color = Color::srgb_u8(0xE6, 0xEC, 0xF3);
pub const MUTED_TEXT: Color = Color::srgb_u8(0xA9, 0xB4, 0xC0);
const DISABLED_TEXT: Color = Color::srgb_u8(0x5F, 0x69, 0x75);
pub const CHROME: Color = Color::srgb_u8(0xAE, 0xB9, 0xC6);
const DARK_CHROME: Color = Color::srgb_u8(0x4A, 0x54, 0x62);
pub const PHOSPHOR: Color = Color::srgb_u8(0x4D, 0xFF, 0x9A);
pub const AMBER: Color = Color::srgb_u8(0xFF, 0xB6, 0x27);
pub const FLIMMER: Color = Color::srgb_u8(0xFF, 0x3D, 0xCB);
const LASER: Color = Color::srgb_u8(0x5C, 0xE8, 0xFF);
pub const RED: Color = Color::srgb_u8(0xFF, 0x5A, 0x4D);
pub const GLASS: Color = Color::srgba(0.031, 0.043, 0.067, 0.93);
const TITLE_BLUE: Color = Color::srgb_u8(0xA9, 0xC8, 0xFF);
const TITLE_ORANGE: Color = Color::srgb_u8(0xFF, 0xC4, 0x85);

const MARGIN: f32 = 112.0;

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    #[default]
    MainMenu,
    Battle,
}

pub struct MainMenuPlugin;

impl Plugin for MainMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TabNavigationPlugin)
            .init_state::<Screen>()
            .add_systems(OnEnter(Screen::MainMenu), (spawn_menu, start_music))
            .add_systems(
                Update,
                (
                    move_focus_with_arrow_keys,
                    focus_hovered_button,
                    style_buttons,
                )
                    .chain()
                    .run_if(in_state(Screen::MainMenu)),
            )
            .add_systems(Update, return_to_menu.run_if(in_state(Screen::Battle)));
    }
}

#[derive(Component)]
struct MenuButton;

struct Fonts {
    label: Handle<Font>,
    title: Handle<Font>,
    monitor: Handle<Font>,
}

fn spawn_menu(mut commands: Commands, assets: Res<AssetServer>) {
    let fonts = Fonts {
        label: assets.load("fonts/BarlowCondensed-SemiBold.ttf"),
        title: assets.load("fonts/BarlowCondensed-BoldItalic.ttf"),
        monitor: assets.load("fonts/VT323-Regular.ttf"),
    };

    commands.spawn((
        DespawnOnExit(Screen::MainMenu),
        GlobalZIndex(1),
        TabGroup::default(),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        // Darkest behind the text on the left.
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(Color::srgba(0.020, 0.027, 0.039, 0.97), 0),
            ColorStop::percent(Color::srgba(0.020, 0.027, 0.039, 0.88), 35),
            ColorStop::percent(Color::srgba(0.020, 0.027, 0.039, 0.50), 100),
        ])),
        children![
            title_and_buttons(&fonts),
            test_card_monitor(&fonts),
            footer(&fonts),
        ],
    ));
}

fn start_music(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        DespawnOnExit(Screen::MainMenu),
        AudioPlayer::new(assets.load("music/alte_kameraden.ogg")),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.5)),
    ));
}

fn title_and_buttons(fonts: &Fonts) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(MARGIN),
            top: px(84),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Start,
            ..default()
        },
        children![
            (
                text(
                    "ECHTZEIT-STRATEGIE · DEUTSCHLAND, SOMMER 1990",
                    &fonts.label,
                    27.0,
                    AMBER
                ),
                LetterSpacing::Px(4.0),
            ),
            title_line("SENDE", TITLE_BLUE, fonts),
            title_line("SCHLUSS", TITLE_ORANGE, fonts),
            (
                text(
                    "Der Feind greift an.\nEin Arbeitskreis wurde gebildet.",
                    &fonts.monitor,
                    32.0,
                    PHOSPHOR,
                ),
                Node {
                    margin: UiRect::new(px(0), px(0), px(52), px(28)),
                    ..default()
                },
            ),
            (
                button("GEFECHT STARTEN", 67.0, 33.0, fonts),
                AutoFocus,
                TabIndex(0),
                observe(|_: On<Activate>, mut screen: ResMut<NextState<Screen>>| {
                    screen.set(Screen::Battle);
                }),
            ),
            (
                button("EINSTELLUNGEN", 58.0, 27.0, fonts),
                InteractionDisabled
            ),
            (
                button("MITWIRKENDE UND LIZENZEN", 58.0, 27.0, fonts),
                InteractionDisabled,
            ),
            (
                button("BEENDEN", 58.0, 27.0, fonts),
                TabIndex(0),
                observe(|_: On<Activate>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                }),
            ),
        ],
    )
}

fn title_line(line: &str, colour: Color, fonts: &Fonts) -> impl Bundle {
    (
        text(line, &fonts.title, 200.0, colour),
        TextShadow {
            offset: Vec2::new(-4.0, 3.0),
            color: FLIMMER,
        },
        Node {
            // The font leaves much room above and below capitals.
            height: px(168),
            margin: UiRect::top(px(-8)),
            ..default()
        },
    )
}

fn button(label: &str, height: f32, font_size: f32, fonts: &Fonts) -> impl Bundle {
    (
        MenuButton,
        Button,
        Hovered::default(),
        Node {
            width: px(480),
            height: px(height),
            margin: UiRect::bottom(px(10)),
            padding: UiRect::horizontal(px(24)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(DARK_CHROME),
        children![(
            text(label, &fonts.label, font_size, TEXT),
            LetterSpacing::Px(1.5),
        )],
    )
}

fn test_card_monitor(fonts: &Fonts) -> impl Bundle {
    let colour_bars = [TEXT, AMBER, LASER, PHOSPHOR, FLIMMER, RED];
    let grey_bars = [0.95, 0.75, 0.55, 0.38, 0.2, 0.03].map(|grey| Color::srgb(grey, grey, grey));
    (
        Node {
            position_type: PositionType::Absolute,
            right: px(96),
            bottom: px(116),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::End,
            row_gap: px(14),
            ..default()
        },
        children![
            (
                Node {
                    width: px(458),
                    height: px(380),
                    padding: UiRect::all(px(16)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(24)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
                BackgroundColor(GLASS.with_alpha(1.0)),
                BorderColor::all(CHROME),
                BoxShadow::new(FLIMMER.with_alpha(0.2), px(0), px(0), px(0), px(24)),
                children![
                    (
                        Node {
                            width: px(300),
                            height: px(300),
                            border: UiRect::all(px(3)),
                            border_radius: BorderRadius::MAX,
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            row_gap: px(8),
                            ..default()
                        },
                        BorderColor::all(TEXT),
                        children![
                            bars(colour_bars, 56.0),
                            (
                                text("SENDESCHLUSS", &fonts.label, 38.0, TEXT),
                                LetterSpacing::Px(4.0),
                            ),
                            bars(grey_bars, 40.0),
                            text("23:59:49", &fonts.monitor, 28.0, PHOSPHOR),
                        ],
                    ),
                    (
                        text("KANAL 1 · KEIN PROGRAMM", &fonts.label, 19.0, MUTED_TEXT),
                        LetterSpacing::Px(2.0),
                    ),
                ],
            ),
            text(
                "Kniffka: Bitte wählen Sie. Die Auswahl wird protokolliert.",
                &fonts.monitor,
                25.0,
                AMBER,
            ),
        ],
    )
}

fn bars(colours: [Color; 6], height: f32) -> impl Bundle {
    let bar = |colour| {
        (
            Node {
                width: px(35),
                height: px(height),
                ..default()
            },
            BackgroundColor(colour),
        )
    };
    let [a, b, c, d, e, f] = colours;
    (
        Node::default(),
        children![bar(a), bar(b), bar(c), bar(d), bar(e), bar(f)],
    )
}

fn footer(fonts: &Fonts) -> impl Bundle {
    let version = concat!(
        "VERSION ",
        env!("CARGO_PKG_VERSION"),
        " · EIN GEFECHT, EINE KARTE"
    );
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(MARGIN),
            right: px(96),
            bottom: px(36),
            padding: UiRect::top(px(16)),
            border: UiRect::top(px(1)),
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        BorderColor::all(DARK_CHROME),
        children![
            (
                text(version, &fonts.label, 19.0, MUTED_TEXT),
                LetterSpacing::Px(1.5),
            ),
            (
                text("ALLE ORTE SIND ERFUNDEN", &fonts.label, 19.0, MUTED_TEXT),
                LetterSpacing::Px(1.5),
            ),
        ],
    )
}

pub fn text(content: &str, font: &Handle<Font>, size: f32, colour: Color) -> impl Bundle + use<> {
    (
        Text::new(content),
        TextFont::from(font).with_font_size(size),
        TextColor(colour),
    )
}

fn move_focus_with_arrow_keys(
    keys: Res<ButtonInput<KeyCode>>,
    navigation: TabNavigation,
    mut focus: ResMut<InputFocus>,
) {
    let action = if keys.just_pressed(KeyCode::ArrowDown) {
        NavAction::Next
    } else if keys.just_pressed(KeyCode::ArrowUp) {
        NavAction::Previous
    } else {
        return;
    };
    if let Ok(button) = navigation.navigate(&focus, action) {
        focus.set(button, FocusCause::Navigated);
    }
}

/// Keeps a single highlight, whether the player uses the mouse or the keyboard.
fn focus_hovered_button(
    buttons: Query<(Entity, Ref<Hovered>), With<TabIndex>>,
    mut focus: ResMut<InputFocus>,
) {
    for (button, hovered) in &buttons {
        if hovered.is_changed() && hovered.get() {
            focus.set(button, FocusCause::Navigated);
        }
    }
}

fn style_buttons(
    focus: Res<InputFocus>,
    mut buttons: Query<
        (
            Entity,
            &Children,
            Has<InteractionDisabled>,
            &mut BorderColor,
        ),
        With<MenuButton>,
    >,
    mut labels: Query<&mut TextColor>,
) {
    for (button, children, disabled, mut border) in &mut buttons {
        let (edge, label) = if disabled {
            (DARK_CHROME.with_alpha(0.4), DISABLED_TEXT)
        } else if focus.get() == Some(button) {
            (PHOSPHOR, PHOSPHOR)
        } else {
            (DARK_CHROME, TEXT)
        };
        border.set_if_neq(BorderColor::all(edge));
        for child in children {
            if let Ok(mut colour) = labels.get_mut(*child) {
                colour.set_if_neq(TextColor(label));
            }
        }
    }
}

/// Stands in for the pause menu, so that the player can leave the fullscreen battle.
fn return_to_menu(keys: Res<ButtonInput<KeyCode>>, mut screen: ResMut<NextState<Screen>>) {
    if keys.just_pressed(KeyCode::F10) {
        screen.set(Screen::MainMenu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;

    #[test]
    fn music_plays_only_in_the_menu() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<AudioSource>()
            .init_state::<Screen>()
            .add_systems(OnEnter(Screen::MainMenu), start_music);
        let mut players_on = |screen| {
            app.insert_resource(NextState::Pending(screen));
            app.update();
            let mut players = app.world_mut().query::<&AudioPlayer>();
            players.iter(app.world()).count()
        };

        assert_eq!(players_on(Screen::MainMenu), 1);
        assert_eq!(players_on(Screen::Battle), 0);
        assert_eq!(players_on(Screen::MainMenu), 1);
    }
}
