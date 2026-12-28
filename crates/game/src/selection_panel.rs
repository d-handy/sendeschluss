//! Shows the name, role and health of the selected units at the bottom of the battle, and buttons for their orders.
//!
//! Sizes are pixels of the 1920 × 1080 design, like those of the main menu.

use bevy::prelude::*;
use bevy::text::LetterSpacing;
use sim::simulation::Unit;
use sim::units::UnitKind;

use crate::battle::{Battle, Product};
use crate::health_bars::colour_of;
use crate::main_menu::{CHROME, DARK_CHROME, GLASS, MUTED_TEXT, PHOSPHOR, Screen, TEXT, text};
use crate::orders::{ClickMode, prepare_attack_move, stop};
use crate::selection::{CoversMap, Selection, select_units};
use crate::sounds::PlaySound;
use crate::texts::Texts;

/// Together with the margin below, this is not more than the camera leaves free at the bottom.
const HEIGHT: f32 = 110.0;

/// More units share one bar, because single ones would become too narrow.
const MAX_BARS: usize = 20;
const LARGEST_BAR_WIDTH: f32 = 180.0;

/// In the order in which the panel names them.
const KINDS: [UnitKind; 5] = [
    UnitKind::Vielfrass,
    UnitKind::Spitzmaus,
    UnitKind::Raketentrupp,
    UnitKind::Wehrpflichtiger,
    UnitKind::Hamster,
];

pub struct SelectionPanelPlugin;

impl Plugin for SelectionPanelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (show_panel, update_health, highlight_attack_button)
                .chain()
                .after(select_units)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

/// Everything on the panel except for the health. The panel is made anew when it changes.
#[derive(Component, Clone, Debug, PartialEq)]
struct Panel {
    /// Number of the control group that consists of the selected units.
    group: Option<usize>,
    /// The selected types and how many there are of each.
    kinds: Vec<(UnitKind, usize)>,
}

impl Panel {
    fn count(&self) -> usize {
        self.kinds.iter().map(|(_, count)| count).sum()
    }
}

#[derive(Component)]
struct AttackButton;

#[derive(Component)]
struct StopButton;

/// The filled part of a health bar, with its place in the row.
#[derive(Component)]
struct HealthBar(usize);

/// The health of a single unit in numbers.
#[derive(Component)]
struct HealthText;

/// The selected units that are still alive, in the order of [`KINDS`].
fn selected_units<'a>(battle: &'a Battle, selection: &Selection) -> Vec<&'a Unit> {
    let units = battle.units().iter();
    let mut selected: Vec<_> = units
        .filter(|unit| selection.units.contains(&unit.id))
        .collect();
    selected.sort_by_key(|unit| {
        let place = KINDS.iter().position(|kind| *kind == unit.kind);
        (place, unit.id.0)
    });
    selected
}

fn show_panel(
    mut commands: Commands,
    battle: Res<Battle>,
    selection: Res<Selection>,
    assets: Res<AssetServer>,
    texts: Res<Texts>,
    shown: Query<(Entity, &Panel)>,
) {
    let units = selected_units(&battle, &selection);
    let count_of = |kind| units.iter().filter(|unit| unit.kind == kind).count();
    let counts = KINDS.map(|kind| (kind, count_of(kind)));
    let wanted = (!units.is_empty()).then(|| Panel {
        group: selection.group(),
        kinds: counts.into_iter().filter(|(_, count)| *count > 0).collect(),
    });
    let mut is_shown = false;
    for (entity, panel) in &shown {
        if Some(panel) == wanted.as_ref() {
            is_shown = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if let Some(panel) = wanted.filter(|_| !is_shown) {
        let is_armed = battle.has_armed(&selection.units);
        spawn_panel(&mut commands, panel, is_armed, &assets, &texts);
    }
}

fn spawn_panel(
    commands: &mut Commands,
    panel: Panel,
    is_armed: bool,
    assets: &AssetServer,
    texts: &Texts,
) {
    let label = assets.load("fonts/BarlowCondensed-SemiBold.ttf");
    let monitor = assets.load("fonts/VT323-Regular.ttf");
    let count = panel.count();
    let numbered = |(kind, count): (UnitKind, usize)| {
        let name = texts.products.name(Product::Unit(kind));
        texts.selection.numbered(count, name)
    };
    let (title, description) = match panel.kinds[..] {
        [(kind, 1)] => (
            texts.products.name(Product::Unit(kind)).to_owned(),
            texts.roles.role(kind).to_owned(),
        ),
        [kind] => (numbered(kind), texts.roles.role(kind.0).to_owned()),
        _ => (
            texts.selection.mixed(count),
            panel
                .kinds
                .iter()
                .copied()
                .map(numbered)
                .collect::<Vec<_>>()
                .join("   "),
        ),
    };
    let group = panel.group;

    commands
        .spawn((
            panel,
            DespawnOnExit(Screen::Battle),
            CoversMap,
            GlobalZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                // Between the announcer and the sidebar
                left: px(532),
                right: px(356),
                bottom: px(16),
                height: px(HEIGHT),
                padding: UiRect::axes(px(14), px(10)),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(5)),
                column_gap: px(14),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(GLASS),
            BorderColor::all(CHROME),
        ))
        .with_children(|parts| {
            if let Some(number) = group {
                parts.spawn((
                    Node {
                        width: px(40),
                        height: px(40),
                        flex_shrink: 0.0,
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(4)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(PHOSPHOR),
                    children![text(&number.to_string(), &monitor, 32.0, PHOSPHOR)],
                ));
            }
            parts
                .spawn(Node {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: px(3),
                    ..default()
                })
                .with_children(|rows| {
                    rows.spawn(Node {
                        height: px(34),
                        column_gap: px(10),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|line| {
                        line.spawn((
                            text(&title, &label, 28.0, TEXT),
                            LetterSpacing::Px(1.0),
                            Node {
                                // The buttons stand on the right.
                                margin: UiRect::right(auto()),
                                ..default()
                            },
                        ));
                        if is_armed {
                            line.spawn((
                                AttackButton,
                                button(&texts.selection.attack_move, &label),
                            ))
                            .observe(press_attack_move);
                        }
                        line.spawn((StopButton, button(&texts.selection.stop, &label)))
                            .observe(press_stop);
                    });
                    rows.spawn(text(&description, &label, 20.0, MUTED_TEXT));
                    rows.spawn(Node {
                        height: px(18),
                        column_gap: px(6),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|bars| {
                        for place in 0..bars_for(count) {
                            bars.spawn(health_bar(place));
                        }
                        if count == 1 {
                            bars.spawn((HealthText, text("", &monitor, 24.0, TEXT)));
                        }
                    });
                });
        });
}

fn button(label: &str, font: &Handle<Font>) -> impl Bundle {
    (
        Node {
            height: px(32),
            padding: UiRect::horizontal(px(12)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(4)),
            align_items: AlignItems::Center,
            ..default()
        },
        BorderColor::all(DARK_CHROME),
        children![text(label, font, 20.0, TEXT)],
    )
}

fn press_attack_move(
    press: On<PointerPress>,
    mut commands: Commands,
    battle: Res<Battle>,
    selection: Res<Selection>,
    mut mode: ResMut<ClickMode>,
) {
    if press.button == PointerButton::Primary && prepare_attack_move(&battle, &selection, &mut mode)
    {
        commands.trigger(PlaySound::click());
    }
}

fn press_stop(
    press: On<PointerPress>,
    mut commands: Commands,
    mut battle: ResMut<Battle>,
    selection: Res<Selection>,
    mut mode: ResMut<ClickMode>,
) {
    if press.button == PointerButton::Primary {
        stop(&mut commands, &mut battle, &selection, &mut mode);
    }
}

/// Shows that the attack move waits for a click on its goal.
fn highlight_attack_button(
    mode: Res<ClickMode>,
    mut buttons: Query<&mut BorderColor, With<AttackButton>>,
) {
    let edge = if *mode == ClickMode::AttackMove {
        PHOSPHOR
    } else {
        DARK_CHROME
    };
    for mut border in &mut buttons {
        border.set_if_neq(BorderColor::all(edge));
    }
}

fn bars_for(units: usize) -> usize {
    if units > MAX_BARS { 1 } else { units }
}

fn health_bar(place: usize) -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            max_width: px(LARGEST_BAR_WIDTH),
            height: px(12),
            ..default()
        },
        BackgroundColor(DARK_CHROME.with_alpha(0.4)),
        children![(
            HealthBar(place),
            Node {
                height: percent(100),
                ..default()
            },
            BackgroundColor::default(),
        )],
    )
}

fn update_health(
    battle: Res<Battle>,
    selection: Res<Selection>,
    texts: Res<Texts>,
    mut bars: Query<(&HealthBar, &mut Node, &mut BackgroundColor)>,
    mut readouts: Query<&mut Text, With<HealthText>>,
) {
    let units = selected_units(&battle, &selection);
    let health: Vec<_> = units
        .iter()
        .map(|unit| (unit.health, battle.full_health(unit)))
        .collect();
    let health = if bars_for(health.len()) == health.len() {
        health
    } else {
        let sum = |(a, b): (u32, u32), (health, full): (u32, u32)| (a + health, b + full);
        vec![health.into_iter().fold((0, 0), sum)]
    };
    // Rounded up, so that the bar of a living unit is never empty.
    let percent_of = |(health, full): (u32, u32)| (health * 100).div_ceil(full);
    for (bar, mut node, mut colour) in &mut bars {
        let Some(&(health, full)) = health.get(bar.0) else {
            continue;
        };
        let width = percent(percent_of((health, full)) as f32);
        // Bevy arranges the interface again after every write access.
        if node.width != width {
            node.width = width;
        }
        colour.set_if_neq(BackgroundColor(colour_of(health as f32 / full as f32)));
    }
    if let [health] = health[..] {
        for mut readout in &mut readouts {
            readout.set_if_neq(Text(texts.selection.health(percent_of(health))));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;
    use sim::map::Map;
    use sim::simulation::{Command, UnitId};

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};
    use crate::sidebar::press_node;
    use crate::sounds::Sound;
    use crate::sounds::recording::{record_sounds, take_sounds};
    use crate::texts::german_texts;

    // Numbers of units on the training ground
    const HAMSTER: UnitId = UnitId(0);
    const SPITZMAUS: UnitId = UnitId(2);
    const OTHER_SPITZMAUS: UnitId = UnitId(3);
    const SOLDIER: UnitId = UnitId(6);

    fn app(map: &str) -> App {
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<Font>()
            .init_resource::<Selection>()
            .init_resource::<ClickMode>()
            .insert_resource(german_texts())
            .insert_state(Screen::Battle)
            .add_plugins(BattlePlugin { map, rules })
            .add_systems(
                Update,
                (show_panel, update_health, highlight_attack_button).chain(),
            );
        app
    }

    fn training_ground() -> App {
        app(include_str!("../../../assets/maps/truppenuebungsplatz.ron"))
    }

    /// Selects the units and returns the texts on the panel from top to bottom, without those of the buttons.
    fn texts_for(app: &mut App, units: &[UnitId]) -> Vec<String> {
        app.world_mut().resource_mut::<Selection>().units = units.to_vec();
        app.update();
        let world = app.world_mut();
        let mut panels = world.query_filtered::<Entity, With<Panel>>();
        let Some(panel) = panels.iter(world).next() else {
            return Vec::new();
        };
        let mut children = world.query::<&Children>();
        let children = children.query(world);
        let below = children.iter_descendants_depth_first(panel);
        let texts = world.resource::<Texts>();
        let labels = [&texts.selection.attack_move, &texts.selection.stop];
        below
            .filter_map(|entity| world.get::<Text>(entity))
            .map(|text| text.0.clone())
            .filter(|text| !labels.contains(&text))
            .collect()
    }

    fn bars(app: &mut App) -> Vec<Val> {
        let mut bars = app.world_mut().query::<(&HealthBar, &Node)>();
        let bars = bars.iter(app.world());
        bars.map(|(_, node)| node.width).collect()
    }

    #[test]
    fn single_unit_shows_its_role_and_health() {
        let mut app = training_ground();
        assert!(texts_for(&mut app, &[]).is_empty());
        let role = german_texts().roles.role(UnitKind::Spitzmaus).to_owned();
        assert_eq!(
            texts_for(&mut app, &[SPITZMAUS]),
            ["SPITZMAUS", &role, "TP 100 %"]
        );
        assert_eq!(bars(&mut app), [percent(100)]);
        assert!(texts_for(&mut app, &[]).is_empty());
    }

    #[test]
    fn groups_show_how_many_units_of_each_type_there_are() {
        let mut app = training_ground();
        let role = german_texts().roles.role(UnitKind::Spitzmaus).to_owned();
        assert_eq!(
            texts_for(&mut app, &[OTHER_SPITZMAUS, SPITZMAUS]),
            ["2 × SPITZMAUS", &role]
        );
        assert_eq!(bars(&mut app).len(), 2);
        assert_eq!(
            texts_for(&mut app, &[HAMSTER, SOLDIER, OTHER_SPITZMAUS, SPITZMAUS]),
            [
                "4 EINHEITEN",
                "2 × SPITZMAUS   1 × WEHRPFLICHTIGER   1 × HAMSTER"
            ]
        );
        assert_eq!(bars(&mut app).len(), 4);
    }

    fn press<B: Component>(app: &mut App, button: PointerButton) {
        let world = app.world_mut();
        let entity = world
            .query_filtered::<Entity, With<B>>()
            .single(world)
            .unwrap();
        press_node(app, entity, button);
    }

    #[test]
    fn buttons_give_the_orders_of_the_keys() {
        let mut app = training_ground();
        record_sounds(&mut app);
        texts_for(&mut app, &[HAMSTER, SPITZMAUS]);
        press::<AttackButton>(&mut app, PointerButton::Secondary);
        press::<StopButton>(&mut app, PointerButton::Secondary);
        assert!(take_sounds(app.world_mut()).is_empty());

        press::<AttackButton>(&mut app, PointerButton::Primary);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::AttackMove);
        assert_eq!(take_sounds(app.world_mut()), [Sound::Click]);

        press::<StopButton>(&mut app, PointerButton::Primary);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::Select);
        assert_eq!(take_sounds(app.world_mut()), [Sound::Click]);
        assert_eq!(
            app.world_mut().resource_mut::<Battle>().take_orders(),
            [HAMSTER, SPITZMAUS].map(|unit| Command::Stop { unit })
        );
    }

    #[test]
    fn unarmed_units_have_no_button_for_attacks() {
        let mut app = training_ground();
        let mut count = |units: &[UnitId]| {
            texts_for(&mut app, units);
            let world = app.world_mut();
            let attack = world.query::<&AttackButton>().iter(world).count();
            (attack, world.query::<&StopButton>().iter(world).count())
        };
        assert_eq!(count(&[HAMSTER]), (0, 1));
        assert_eq!(count(&[HAMSTER, SPITZMAUS]), (1, 1));
    }

    #[test]
    fn many_units_share_one_bar() {
        let units: String = (0..21)
            .map(|x| format!("(side: Blue, unit: Wehrpflichtiger, cell: ({x}, 0)),"))
            .collect();
        let row = ".".repeat(21);
        let mut app = app(&format!("(terrain: [{row:?}], units: [{units}])"));
        let all: Vec<_> = (0..21).map(UnitId).collect();
        texts_for(&mut app, &all[..20]);
        assert_eq!(bars(&mut app).len(), 20);
        texts_for(&mut app, &all);
        assert_eq!(bars(&mut app), [percent(100)]);
    }
}
