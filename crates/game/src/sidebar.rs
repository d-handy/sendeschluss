//! The bar on the right of the battle: credits, the minimap, power, and tiles to order buildings and units.
//!
//! Sizes are pixels of the 1920 × 1080 design, like those of the main menu.

use std::f32::consts::TAU;

use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::ui_widgets::observe;
use sim::buildings::BuildingKind;
use sim::status::ProductStatus;
use sim::units::UnitKind;

use crate::battle::{Battle, PLAYER, Product};
use crate::main_menu::{
    AMBER, BLUE, CHROME, DARK_CHROME, DISABLED_TEXT, GLASS, MUTED_TEXT, PHOSPHOR, RED, Screen,
    TEXT, text,
};
use crate::minimap::{Minimap, minimap};
use crate::orders::ClickMode;
use crate::pixel_view::ViewLayout;
use crate::selection::CoversMap;
use crate::sounds::PlaySound;
use crate::texts::Texts;

const WIDTH: f32 = 340.0;
/// Size of the tile images in pixels.
const PICTURE_SIZE: Vec2 = Vec2::new(64.0, 48.0);

/// In the order of the tiles. The Kommandantur is missing, because nobody can construct it.
const PRODUCTS: [Product; 9] = [
    Product::Building(BuildingKind::Reaktor),
    Product::Building(BuildingKind::Raffinerie),
    Product::Building(BuildingKind::Kaserne),
    Product::Building(BuildingKind::Instandsetzungswerk),
    Product::Unit(UnitKind::Wehrpflichtiger),
    Product::Unit(UnitKind::Raketentrupp),
    Product::Unit(UnitKind::Hamster),
    Product::Unit(UnitKind::Spitzmaus),
    Product::Unit(UnitKind::Vielfrass),
];

pub struct SidebarPlugin;

impl Plugin for SidebarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OpenTab>()
            .add_systems(OnEnter(Screen::Battle), show_sidebar)
            .add_systems(
                Update,
                (
                    show_open_tab,
                    show_rally_button,
                    update_readouts,
                    update_power_bar,
                    update_tiles,
                )
                    .run_if(in_state(Screen::Battle)),
            );
    }
}

/// The tab whose tiles are visible.
#[derive(Resource, Default)]
pub struct OpenTab(pub Tab);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Buildings,
    Infantry,
    Vehicles,
}

impl Tab {
    /// The type of building whose units have their rally point on this tab.
    pub fn rallying_building(self) -> Option<BuildingKind> {
        match self {
            Self::Buildings => None,
            Self::Infantry => Some(BuildingKind::Kaserne),
            Self::Vehicles => Some(BuildingKind::Instandsetzungswerk),
        }
    }
}

/// Lets the player choose the rally point of the open tab.
#[derive(Component)]
struct RallyButton;

/// Tile of a building or unit that the player can order.
#[derive(Component)]
struct Tile(Product);

#[derive(Component)]
struct Picture(Product);

/// Darkens the part of a picture that is still missing, like the hand of a clock.
#[derive(Component)]
struct Shade(Product);

/// A text that follows the battle.
#[derive(Component, Clone, Copy)]
enum Readout {
    Credits,
    Power,
    Shortage,
    /// Price or progress of a tile.
    Status(Product),
    /// Number of ordered units on a tile.
    Count(Product),
}

/// The part of the power bar that shows the demand.
#[derive(Component)]
struct PowerDemand;

/// Shows on the power bar how much power there is.
#[derive(Component)]
struct PowerSupply;

fn tab_of(product: Product) -> Tab {
    match product {
        Product::Building(_) => Tab::Buildings,
        Product::Unit(kind) if kind.is_vehicle() => Tab::Vehicles,
        Product::Unit(_) => Tab::Infantry,
    }
}

fn picture_path(product: Product) -> &'static str {
    match product {
        Product::Building(BuildingKind::Kommandantur) => {
            unreachable!("nobody can construct a Kommandantur")
        }
        Product::Building(BuildingKind::Reaktor) => "tiles/reaktor.png",
        Product::Building(BuildingKind::Raffinerie) => "tiles/raffinerie.png",
        Product::Building(BuildingKind::Kaserne) => "tiles/kaserne.png",
        Product::Building(BuildingKind::Instandsetzungswerk) => "tiles/instandsetzungswerk.png",
        Product::Unit(UnitKind::Hamster) => "tiles/hamster.png",
        Product::Unit(UnitKind::Wehrpflichtiger) => "tiles/wehrpflichtiger.png",
        Product::Unit(UnitKind::Raketentrupp) => "tiles/raketentrupp.png",
        Product::Unit(UnitKind::Spitzmaus) => "tiles/spitzmaus.png",
        Product::Unit(UnitKind::Vielfrass) => "tiles/vielfrass.png",
    }
}

struct Fonts {
    label: Handle<Font>,
    monitor: Handle<Font>,
}

fn show_sidebar(
    mut commands: Commands,
    assets: Res<AssetServer>,
    layout: Res<ViewLayout>,
    texts: Res<Texts>,
    map: Res<Minimap>,
) {
    let fonts = Fonts {
        label: assets.load("fonts/BarlowCondensed-SemiBold.ttf"),
        monitor: assets.load("fonts/VT323-Regular.ttf"),
    };
    commands
        .spawn((
            DespawnOnExit(Screen::Battle),
            CoversMap,
            GlobalZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                right: px(0),
                top: px(0),
                bottom: px(0),
                width: px(WIDTH),
                padding: UiRect::axes(px(12), px(14)),
                border: UiRect::left(px(2)),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                ..default()
            },
            BackgroundColor(GLASS),
            BorderColor::all(CHROME),
            children![
                header(&fonts, &texts),
                account(&fonts, &texts),
                minimap(&map),
                power(&fonts, &texts),
                tabs(&fonts, &texts),
            ],
        ))
        .with_children(|sidebar| {
            sidebar
                .spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(12),
                    row_gap: px(12),
                    ..default()
                })
                .with_children(|tiles| {
                    for product in PRODUCTS {
                        let picture = assets
                            .load_builder()
                            // Smoothing would blur the pixels.
                            .with_settings(|settings: &mut ImageLoaderSettings| {
                                settings.sampler = ImageSampler::nearest();
                            })
                            .load(picture_path(product));
                        // The pixels of the picture are as large as those of the world.
                        let size = PICTURE_SIZE * layout.units_per_pixel;
                        tiles
                            .spawn(tile(product, picture, size, &fonts, &texts))
                            .observe(press_tile);
                    }
                });
            sidebar
                .spawn(rally_button(&fonts, &texts))
                .observe(choose_rally_point);
        });
}

fn header(fonts: &Fonts, texts: &Texts) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(10),
            ..default()
        },
        children![
            (
                Node {
                    width: px(14),
                    height: px(14),
                    ..default()
                },
                BackgroundColor(BLUE),
            ),
            (
                text(&texts.sidebar.team, &fonts.label, 26.0, TEXT),
                LetterSpacing::Px(1.0),
            ),
        ],
    )
}

fn account(fonts: &Fonts, texts: &Texts) -> impl Bundle {
    (
        Node {
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BorderColor::all(CHROME),
        children![
            (
                text(&texts.account.title, &fonts.label, 20.0, MUTED_TEXT),
                LetterSpacing::Px(1.0),
            ),
            (Readout::Credits, text("", &fonts.monitor, 44.0, PHOSPHOR)),
        ],
    )
}

fn power(fonts: &Fonts, texts: &Texts) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            ..default()
        },
        children![
            (
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
                children![
                    (
                        text(&texts.power.title, &fonts.label, 20.0, MUTED_TEXT),
                        LetterSpacing::Px(1.0),
                    ),
                    (Readout::Power, text("", &fonts.monitor, 28.0, PHOSPHOR)),
                ],
            ),
            (
                Node {
                    height: px(14),
                    ..default()
                },
                BackgroundColor(DARK_CHROME.with_alpha(0.4)),
                children![
                    (
                        PowerDemand,
                        Node {
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(PHOSPHOR),
                    ),
                    (
                        PowerSupply,
                        Node {
                            position_type: PositionType::Absolute,
                            height: percent(100),
                            width: px(3),
                            // Otherwise the mark would lie beside the bar if the whole supply is in use.
                            margin: UiRect::left(px(-3)),
                            ..default()
                        },
                        BackgroundColor(TEXT),
                    ),
                ],
            ),
            (
                Readout::Shortage,
                text("", &fonts.monitor, 24.0, AMBER),
                // Keeps the tiles in place while there is no text.
                Node {
                    height: px(24),
                    ..default()
                },
            ),
        ],
    )
}

fn tabs(fonts: &Fonts, texts: &Texts) -> impl Bundle {
    let tab = |tab: Tab, label: &str| {
        (
            tab,
            Node {
                flex_grow: 1.0,
                height: px(40),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(4)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(DARK_CHROME),
            children![text(label, &fonts.label, 20.0, TEXT)],
            observe(open_tab),
        )
    };
    (
        Node {
            column_gap: px(8),
            ..default()
        },
        children![
            tab(Tab::Buildings, &texts.sidebar.buildings),
            tab(Tab::Infantry, &texts.sidebar.infantry),
            tab(Tab::Vehicles, &texts.sidebar.vehicles),
        ],
    )
}

fn rally_button(fonts: &Fonts, texts: &Texts) -> impl Bundle {
    (
        RallyButton,
        Node {
            // At the bottom of the bar
            margin: UiRect::top(auto()),
            height: px(44),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(4)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BorderColor::all(DARK_CHROME),
        children![text(&texts.sidebar.rally_point, &fonts.label, 22.0, TEXT)],
    )
}

fn tile(
    product: Product,
    picture: Handle<Image>,
    picture_size: Vec2,
    fonts: &Fonts,
    texts: &Texts,
) -> impl Bundle {
    (
        Tile(product),
        Node {
            width: px(150),
            padding: UiRect::vertical(px(8)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(4)),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
        BorderColor::all(CHROME),
        children![
            (
                Picture(product),
                ImageNode::new(picture),
                Node {
                    width: px(picture_size.x),
                    height: px(picture_size.y),
                    ..default()
                },
                children![
                    (
                        Shade(product),
                        Node {
                            position_type: PositionType::Absolute,
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundGradient::default(),
                    ),
                    (
                        Readout::Count(product),
                        text("", &fonts.monitor, 32.0, AMBER),
                        TextShadow {
                            offset: Vec2::splat(2.0),
                            color: Color::BLACK,
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            top: px(0),
                            right: px(6),
                            ..default()
                        },
                    ),
                ],
            ),
            text(texts.products.name(product), &fonts.label, 20.0, TEXT),
            (
                Readout::Status(product),
                text("", &fonts.monitor, 24.0, TEXT)
            ),
        ],
    )
}

fn open_tab(
    press: On<PointerPress>,
    tabs: Query<&Tab>,
    mut open: ResMut<OpenTab>,
    mut mode: ResMut<ClickMode>,
) {
    if press.button == PointerButton::Primary
        && let Ok(tab) = tabs.get(press.entity)
    {
        open.0 = *tab;
        if matches!(*mode, ClickMode::SetRallyPoint(_)) {
            *mode = ClickMode::Select;
        }
    }
}

fn choose_rally_point(
    press: On<PointerPress>,
    mut commands: Commands,
    open: Res<OpenTab>,
    mut mode: ResMut<ClickMode>,
) {
    if press.button == PointerButton::Primary
        && let Some(building) = open.0.rallying_building()
    {
        *mode = ClickMode::SetRallyPoint(building);
        commands.trigger(PlaySound::click());
    }
}

fn show_rally_button(
    open: Res<OpenTab>,
    mode: Res<ClickMode>,
    button: Single<(&mut Node, &mut BorderColor), With<RallyButton>>,
) {
    let (mut node, mut border) = button.into_inner();
    let display = if open.0.rallying_building().is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let edge = if matches!(*mode, ClickMode::SetRallyPoint(_)) {
        PHOSPHOR
    } else {
        DARK_CHROME
    };
    border.set_if_neq(BorderColor::all(edge));
}

/// The left button orders or lets the player choose a place for a building that is ready. The right one cancels.
fn press_tile(
    press: On<PointerPress>,
    mut commands: Commands,
    tiles: Query<&Tile>,
    mut battle: ResMut<Battle>,
    mut mode: ResMut<ClickMode>,
) {
    let Ok(Tile(product)) = tiles.get(press.entity) else {
        return;
    };
    let is_accepted = match press.button {
        PointerButton::Primary => match *product {
            Product::Building(kind) if battle.status(*product) == ProductStatus::Ready => {
                *mode = ClickMode::Place(kind);
                true
            }
            _ => battle.order_product(*product),
        },
        PointerButton::Secondary => battle.cancel_product(*product),
        PointerButton::Middle => false,
    };
    if is_accepted {
        commands.trigger(PlaySound::click());
    }
}

fn show_open_tab(
    open: Res<OpenTab>,
    mut tabs: Query<(&Tab, &mut BorderColor)>,
    mut tiles: Query<(&Tile, &mut Node)>,
) {
    for (tab, mut border) in &mut tabs {
        let colour = if *tab == open.0 {
            PHOSPHOR
        } else {
            DARK_CHROME
        };
        border.set_if_neq(BorderColor::all(colour));
    }
    for (tile, mut node) in &mut tiles {
        let display = if tab_of(tile.0) == open.0 {
            Display::Flex
        } else {
            Display::None
        };
        // Bevy arranges the interface again after every write access.
        if node.display != display {
            node.display = display;
        }
    }
}

fn update_readouts(
    battle: Res<Battle>,
    texts: Res<Texts>,
    mut readouts: Query<(&Readout, &mut Text, &mut TextColor)>,
) {
    for (readout, mut text, mut colour) in &mut readouts {
        let (content, new_colour) = match *readout {
            Readout::Credits => {
                let credits = battle.credits(PLAYER);
                let colour = if credits == 0 { RED } else { PHOSPHOR };
                (texts.account.balance(&with_dots(credits)), colour)
            }
            Readout::Power => {
                let power = battle.power();
                let colour = if power.is_short() { AMBER } else { PHOSPHOR };
                (texts.power.balance(power.demand, power.supply), colour)
            }
            Readout::Shortage if battle.power().is_short() => {
                (texts.power.shortage(battle.shortage_speed_percent()), AMBER)
            }
            Readout::Shortage => (String::new(), AMBER),
            Readout::Status(product) => status_text(product, &battle, &texts),
            Readout::Count(product) => match battle.ordered(product) {
                0 | 1 => (String::new(), AMBER),
                count => (count.to_string(), AMBER),
            },
        };
        text.set_if_neq(Text(content));
        colour.set_if_neq(TextColor(new_colour));
    }
}

fn status_text(product: Product, battle: &Battle, texts: &Texts) -> (String, Color) {
    let price = || texts.account.balance(&with_dots(battle.cost(product)));
    let texts = &texts.sidebar;
    let status = battle.status(product);
    let content = match status {
        ProductStatus::Locked => texts.locked.clone(),
        ProductStatus::Available | ProductStatus::Busy => price(),
        ProductStatus::Queued => texts.queued.clone(),
        ProductStatus::InWork(progress) => texts.in_work(progress.steps * 100 / progress.total),
        ProductStatus::OutOfCredits(_) => texts.out_of_credits.clone(),
        ProductStatus::NoRoom => texts.no_room.clone(),
        ProductStatus::Ready => texts.ready.clone(),
    };
    let colour = match status {
        ProductStatus::Locked => DISABLED_TEXT,
        ProductStatus::Busy => MUTED_TEXT,
        ProductStatus::Available => TEXT,
        ProductStatus::Ready => PHOSPHOR,
        ProductStatus::Queued
        | ProductStatus::InWork(_)
        | ProductStatus::OutOfCredits(_)
        | ProductStatus::NoRoom => AMBER,
    };
    (content, colour)
}

fn update_power_bar(
    battle: Res<Battle>,
    demand: Single<(&mut Node, &mut BackgroundColor), With<PowerDemand>>,
    mut supply: Single<&mut Node, (With<PowerSupply>, Without<PowerDemand>)>,
) {
    let power = battle.power();
    // The larger one fills the bar.
    let full = power.demand.max(power.supply).max(1) as f32;
    let share = |value: u32| percent(100.0 * value as f32 / full);
    let (mut node, mut colour) = demand.into_inner();
    if node.width != share(power.demand) {
        node.width = share(power.demand);
    }
    if supply.left != share(power.supply) {
        supply.left = share(power.supply);
    }
    let bar = if power.is_short() { AMBER } else { PHOSPHOR };
    colour.set_if_neq(BackgroundColor(bar));
}

fn update_tiles(
    battle: Res<Battle>,
    mut tiles: Query<(&Tile, &mut BorderColor)>,
    mut pictures: Query<(&Picture, &mut ImageNode)>,
    mut shades: Query<(&Shade, &mut BackgroundGradient)>,
) {
    for (tile, mut border) in &mut tiles {
        let edge = match battle.status(tile.0) {
            ProductStatus::Locked => DARK_CHROME.with_alpha(0.4),
            ProductStatus::Busy => DARK_CHROME,
            ProductStatus::Available => CHROME,
            ProductStatus::Ready => PHOSPHOR,
            _ => AMBER,
        };
        border.set_if_neq(BorderColor::all(edge));
    }
    for (picture, mut image) in &mut pictures {
        let tint = if battle.status(picture.0) == ProductStatus::Locked {
            Color::srgb(0.3, 0.3, 0.3)
        } else {
            Color::WHITE
        };
        if image.color != tint {
            image.color = tint;
        }
    }
    for (shade, mut gradient) in &mut shades {
        let missing = match battle.status(shade.0) {
            ProductStatus::InWork(progress) | ProductStatus::OutOfCredits(progress) => {
                clock_shade(progress.steps as f32 / progress.total as f32)
            }
            _ => BackgroundGradient::default(),
        };
        gradient.set_if_neq(missing);
    }
}

/// Leaves the finished share free, clockwise from the top.
fn clock_shade(finished: f32) -> BackgroundGradient {
    let dark = Color::srgba(0.0, 0.0, 0.0, 0.65);
    let hand = finished * TAU;
    BackgroundGradient::from(ConicGradient::new(
        UiPosition::CENTER,
        vec![
            AngularColorStop::new(dark.with_alpha(0.0), 0.0),
            AngularColorStop::new(dark.with_alpha(0.0), hand),
            AngularColorStop::new(dark, hand),
            AngularColorStop::new(dark, TAU),
        ],
    ))
}

/// With a dot between the thousands, as usual in German.
fn with_dots(credits: u32) -> String {
    let digits = credits.to_string();
    let mut amount = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            amount.push('.');
        }
        amount.push(digit);
    }
    amount
}

/// Presses a mouse button on this node of the interface.
#[cfg(test)]
pub fn press_node(app: &mut App, entity: Entity, button: PointerButton) {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::backend::HitData;
    use bevy::picking::pointer::{Location, PointerId};

    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 1,
            height: 1,
        },
        position: Vec2::ZERO,
    };
    app.world_mut().trigger(PointerPress {
        entity,
        pointer: Pointer::new(PointerId::Mouse, location),
        button,
        hit: HitData::new(entity, 0.0, None, None),
        count: 1,
    });
    app.world_mut().flush();
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sim::map::Map;
    use sim::simulation::Command;

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};
    use crate::camera::CameraLimits;
    use crate::minimap::MinimapPlugin;
    use crate::sounds::recording::{record_sounds, take_sounds};
    use crate::texts::german_texts;

    const REAKTOR: Product = Product::Building(BuildingKind::Reaktor);
    const KASERNE: Product = Product::Building(BuildingKind::Kaserne);
    const SOLDIER: Product = Product::Unit(UnitKind::Wehrpflichtiger);

    #[test]
    fn dots_separate_the_thousands() {
        for (credits, expected) in [
            (0, "0"),
            (999, "999"),
            (3275, "3.275"),
            (100_000, "100.000"),
            (1_234_567, "1.234.567"),
        ] {
            assert_eq!(with_dots(credits), expected);
        }
    }

    #[test]
    fn every_product_has_a_picture_and_a_name() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let texts = german_texts();
        for product in PRODUCTS {
            assert!(assets.join(picture_path(product)).is_file(), "{product:?}");
            assert!(!texts.products.name(product).is_empty(), "{product:?}");
        }
    }

    /// The battle on the training ground, with four steps of the simulation per picture.
    fn battle() -> App {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<Font>()
            .init_asset::<Image>()
            .init_resource::<ViewLayout>()
            .init_resource::<ClickMode>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(CameraLimits::new(Vec2::splat(64.0)))
            .insert_resource(german_texts())
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                200,
            )))
            .init_state::<Screen>()
            .add_plugins((BattlePlugin { map, rules }, MinimapPlugin, SidebarPlugin));
        record_sounds(&mut app);
        // The game starts with the menu, too. The minimap is painted meanwhile.
        app.update();
        app.insert_resource(NextState::Pending(Screen::Battle));
        app.update();
        app
    }

    fn shown(app: &mut App, is_wanted: impl Fn(&Readout) -> bool) -> Vec<String> {
        let mut readouts = app.world_mut().query::<(&Readout, &Text)>();
        let readouts = readouts.iter(app.world());
        readouts
            .filter(|(readout, _)| is_wanted(readout))
            .map(|(_, text)| text.0.clone())
            .collect()
    }

    fn status(app: &mut App, product: Product) -> String {
        let shown = shown(
            app,
            |readout| matches!(readout, Readout::Status(shown) if *shown == product),
        );
        let [status] = &shown[..] else {
            panic!("{product:?} shows {shown:?}");
        };
        status.clone()
    }

    fn press_product(app: &mut App, product: Product, button: PointerButton) {
        let mut tiles = app.world_mut().query::<(Entity, &Tile)>();
        let mut tiles = tiles.iter(app.world());
        let (tile, _) = tiles.find(|(_, tile)| tile.0 == product).unwrap();
        press_node(app, tile, button);
    }

    #[test]
    fn account_shows_the_harvest_and_only_during_the_battle() {
        let mut app = battle();
        let is_account = |readout: &Readout| matches!(readout, Readout::Credits);
        assert_eq!(shown(&mut app, is_account), ["5.000 DM"]);

        // The Hamsters harvest and unload without an order. This takes less than two minutes.
        let credits = |app: &App| app.world().resource::<Battle>().credits(PLAYER);
        let start = credits(&app);
        for _ in 0..600 {
            if credits(&app) > start {
                break;
            }
            app.update();
        }
        assert!(credits(&app) > start);
        let expected = with_dots(credits(&app)) + " DM";
        assert_eq!(shown(&mut app, is_account), [expected]);

        app.insert_resource(NextState::Pending(Screen::MainMenu));
        app.update();
        assert!(shown(&mut app, |_| true).is_empty());
    }

    #[test]
    fn power_shows_the_shortage_of_the_training_ground() {
        let mut app = battle();
        let is_power = |readout: &Readout| matches!(readout, Readout::Power | Readout::Shortage);
        let mut texts = shown(&mut app, is_power);
        texts.sort_unstable();
        assert_eq!(texts, ["110 / 100", "UNTERDECKUNG · BAUTEMPO 50 %"]);

        let world = app.world_mut();
        let demand = world
            .query_filtered::<&Node, With<PowerDemand>>()
            .single(world);
        assert_eq!(demand.unwrap().width, percent(100));
        let supply = world
            .query_filtered::<&Node, With<PowerSupply>>()
            .single(world);
        let Val::Percent(supply) = supply.unwrap().left else {
            panic!("the mark has no place on the bar");
        };
        assert!((supply - 90.91).abs() < 0.01, "{supply}");
    }

    #[test]
    fn left_button_orders_and_right_button_cancels() {
        let mut app = battle();
        assert_eq!(status(&mut app, REAKTOR), "800 DM");
        press_product(&mut app, REAKTOR, PointerButton::Primary);
        // While one building is under construction, the next one has to wait.
        app.update();
        press_product(&mut app, KASERNE, PointerButton::Primary);
        assert_eq!(take_sounds(app.world_mut()).len(), 1);
        for _ in 0..20 {
            app.update();
        }
        // 84 steps with half the speed, of 300
        let progress = status(&mut app, REAKTOR);
        assert!(
            ["IN BAU 13 %", "IN BAU 14 %"].contains(&&progress[..]),
            "{progress}"
        );
        assert_eq!(status(&mut app, KASERNE), "600 DM");

        press_product(&mut app, REAKTOR, PointerButton::Secondary);
        press_product(&mut app, KASERNE, PointerButton::Secondary);
        assert_eq!(take_sounds(app.world_mut()).len(), 1);
        app.update();
        assert_eq!(status(&mut app, REAKTOR), "800 DM");
        assert_eq!(app.world().resource::<Battle>().credits(PLAYER), 5000);
    }

    #[test]
    fn click_on_a_ready_building_starts_to_place_it() {
        let mut app = battle();
        press_product(&mut app, REAKTOR, PointerButton::Primary);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::Select);
        // 600 steps because of the shortage of power
        for _ in 0..151 {
            app.update();
        }
        assert_eq!(status(&mut app, REAKTOR), "PLATZIEREN");
        press_product(&mut app, REAKTOR, PointerButton::Primary);
        let expected = ClickMode::Place(BuildingKind::Reaktor);
        assert_eq!(*app.world().resource::<ClickMode>(), expected);
    }

    #[test]
    fn rally_button_belongs_to_the_tabs_of_the_units() {
        let mut app = battle();
        for (tab, building) in [
            (Tab::Buildings, None),
            (Tab::Infantry, Some(BuildingKind::Kaserne)),
            (Tab::Vehicles, Some(BuildingKind::Instandsetzungswerk)),
        ] {
            app.insert_resource(ClickMode::Select);
            app.world_mut().resource_mut::<OpenTab>().0 = tab;
            app.update();
            let mut buttons = app
                .world_mut()
                .query_filtered::<(Entity, &Node), With<RallyButton>>();
            let (button, node) = buttons.single(app.world()).unwrap();
            assert_eq!(node.display != Display::None, building.is_some(), "{tab:?}");
            press_node(&mut app, button, PointerButton::Primary);
            let expected = building.map_or(ClickMode::Select, ClickMode::SetRallyPoint);
            assert_eq!(*app.world().resource::<ClickMode>(), expected, "{tab:?}");
        }
    }

    #[test]
    fn tile_counts_the_ordered_units() {
        let mut app = battle();
        for _ in 0..3 {
            press_product(&mut app, SOLDIER, PointerButton::Primary);
        }
        let expected = Command::Train {
            side: PLAYER,
            unit: UnitKind::Wehrpflichtiger,
        };
        let mut battle = app.world_mut().resource_mut::<Battle>();
        let orders = battle.take_orders();
        assert_eq!(orders, [expected; 3]);
        for _ in orders {
            assert!(battle.order_product(SOLDIER));
        }
        app.update();
        let is_count = |readout: &Readout| matches!(readout, Readout::Count(_));
        let mut counts = shown(&mut app, is_count);
        counts.retain(|count| !count.is_empty());
        assert_eq!(counts, ["3"]);
    }

    #[test]
    fn only_the_tiles_of_the_open_tab_are_visible() {
        let mut app = battle();
        let visible = |app: &mut App| -> Vec<Product> {
            let mut tiles = app.world_mut().query::<(&Tile, &Node)>();
            let tiles = tiles.iter(app.world());
            tiles
                .filter(|(_, node)| node.display != Display::None)
                .map(|(tile, _)| tile.0)
                .collect()
        };
        assert_eq!(visible(&mut app), PRODUCTS[..4]);
        for (tab, products) in [
            (Tab::Infantry, &PRODUCTS[4..6]),
            (Tab::Vehicles, &PRODUCTS[6..]),
            (Tab::Buildings, &PRODUCTS[..4]),
        ] {
            let mut tabs = app.world_mut().query::<(Entity, &Tab)>();
            let mut tabs = tabs.iter(app.world());
            let (entity, _) = tabs.find(|(_, shown)| **shown == tab).unwrap();
            press_node(&mut app, entity, PointerButton::Primary);
            app.update();
            assert_eq!(visible(&mut app), products, "{tab:?}");
        }
    }
}
