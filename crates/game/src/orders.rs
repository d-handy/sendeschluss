//! Lets the player send the selected units to a place or against an enemy, place buildings and set rally points.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{CursorIcon, PrimaryWindow, SystemCursorIcon};
use sim::buildings::BuildingKind;
use sim::simulation::Target;
use sim::status::ProductStatus;

use crate::announcer::Announcement;
use crate::battle::{Battle, Product};
use crate::camera::pixels_per_cell;
use crate::main_menu::{PHOSPHOR, RED, Screen};
use crate::overlay::{Overlay, corners, place_overlays};
use crate::pixel_view::PixelView;
use crate::selection::{Frames, MapCursor, Selection, select_units};
use crate::sounds::PlaySound;

const ATTACK_MOVE_KEY: KeyCode = KeyCode::KeyA;
const STOP_KEY: KeyCode = KeyCode::KeyS;

const MARK_SECONDS: f32 = 0.6;
/// Half the side of the mark on the ground in pixels when it appears and before it disappears.
const PLACE_MARK_SIZE: (f32, f32) = (14.0, 5.0);
/// Distance of the mark from the frame of an enemy in pixels when it appears. It closes up to the frame.
const ENEMY_MARK_DISTANCE: f32 = 8.0;

pub struct OrdersPlugin;

impl Plugin for OrdersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClickMode>()
            .add_systems(
                Update,
                (read_keys, give_orders, animate_marks, choose_cursor)
                    .chain()
                    .after(select_units)
                    .before(place_overlays)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(OnExit(Screen::Battle), leave_battle);
    }
}

/// What the next left click on the map does.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClickMode {
    #[default]
    Select,
    /// Sends the selected units on an attack move.
    AttackMove,
    /// Places this building, which is ready.
    Place(BuildingKind),
    /// Sets the rally point for units from this type of building.
    SetRallyPoint(BuildingKind),
}

/// Shows for a moment where an order leads.
#[derive(Component)]
struct OrderMark {
    goal: Goal,
    timer: Timer,
}

#[derive(Clone, Copy)]
enum Goal {
    /// In pixels of the map.
    Place(Vec2),
    Enemy(Target),
}

/// The cursor and what lies below it.
#[derive(SystemParam)]
pub struct Pointer<'w, 's> {
    cursor: MapCursor<'w, 's>,
    frames: Frames<'w, 's>,
}

fn read_keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    selection: Res<Selection>,
    mut battle: ResMut<Battle>,
    mut mode: ResMut<ClickMode>,
) {
    if keys.just_pressed(ATTACK_MOVE_KEY) {
        prepare_attack_move(&battle, &selection, &mut mode);
    }
    if keys.just_pressed(STOP_KEY) {
        stop(&mut commands, &mut battle, &selection, &mut mode);
    }
    let is_possible = match *mode {
        ClickMode::Select | ClickMode::SetRallyPoint(_) => true,
        // The last armed unit may have been destroyed in the meantime.
        ClickMode::AttackMove => battle.has_armed(&selection.units),
        // The same goes for the Kommandantur, and the player may have cancelled the building.
        ClickMode::Place(building) => {
            battle.status(Product::Building(building)) == ProductStatus::Ready
        }
    };
    if keys.just_pressed(KeyCode::Escape) || !is_possible {
        mode.set_if_neq(ClickMode::Select);
    }
}

/// Lets the next click choose the goal of an attack move. Returns `false` if no selected unit has a weapon.
pub fn prepare_attack_move(battle: &Battle, selection: &Selection, mode: &mut ClickMode) -> bool {
    let is_possible = battle.has_armed(&selection.units);
    if is_possible {
        *mode = ClickMode::AttackMove;
    }
    is_possible
}

/// Stops the selected units, and does not wait for the goal of an attack move any more.
pub fn stop(
    commands: &mut Commands,
    battle: &mut Battle,
    selection: &Selection,
    mode: &mut ClickMode,
) {
    if selection.units.is_empty() {
        return;
    }
    commands.trigger(PlaySound::click());
    battle.order_stop(&selection.units);
    if *mode == ClickMode::AttackMove {
        *mode = ClickMode::Select;
    }
}

pub fn give_orders(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    pointer: Pointer,
    selection: Res<Selection>,
    mut mode: ResMut<ClickMode>,
    mut battle: ResMut<Battle>,
    view: Single<Entity, With<PixelView>>,
) {
    let Some(place) = pointer.cursor.uncovered_position() else {
        return;
    };
    let button = if *mode == ClickMode::Select {
        MouseButton::Right
    } else if mouse.just_pressed(MouseButton::Right) {
        *mode = ClickMode::Select;
        return;
    } else {
        MouseButton::Left
    };
    if !mouse.just_pressed(button) {
        return;
    }
    // The middle of the pixel. Its corner could lie in the next cell.
    let point = (place + 0.5) / pixels_per_cell();
    let is_done = match *mode {
        ClickMode::Select | ClickMode::AttackMove => None,
        ClickMode::Place(building) => {
            let is_placed = battle.place(building, point);
            if !is_placed {
                commands.trigger(Announcement::InvalidSite);
            }
            Some(is_placed)
        }
        ClickMode::SetRallyPoint(building) => {
            let cell = battle.cell_at(point);
            if let Some(cell) = cell {
                battle.set_rally_point(building, cell);
            }
            Some(cell.is_some())
        }
    };
    if let Some(is_done) = is_done {
        // After a click on a wrong place, the player can try another one.
        if is_done {
            *mode = ClickMode::Select;
            commands.trigger(PlaySound::click());
        }
        return;
    }
    if selection.units.is_empty() {
        return;
    }
    let is_attack_move = *mode == ClickMode::AttackMove;
    *mode = ClickMode::Select;

    let (goal, area, colour) = if let Some(enemy) = pointer.frames.enemy_at(place) {
        if !battle.has_armed(&selection.units) {
            return;
        }
        battle.order_attack(&selection.units, enemy);
        (Goal::Enemy(enemy), Rect::default(), RED)
    } else {
        let Some(mut cell) = battle.cell_at(point) else {
            return;
        };
        // A click on a roof means the building and not the ground behind it.
        if let Some(building) = pointer.frames.building_at(place) {
            cell.y = cell.y.max(building.cell.y);
        }
        let area = Rect::from_center_half_size(place, Vec2::splat(PLACE_MARK_SIZE.0));
        if is_attack_move {
            battle.order_attack_move(&selection.units, cell);
            (Goal::Place(place), area, RED)
        } else {
            battle.order_move(&selection.units, cell);
            (Goal::Place(place), area, PHOSPHOR)
        }
    };
    commands.trigger(PlaySound::click());
    commands.spawn((
        OrderMark {
            goal,
            timer: Timer::from_seconds(MARK_SECONDS, TimerMode::Once),
        },
        // `animate_marks` places the mark of an enemy before it is visible.
        Overlay(area),
        corners(pointer.cursor.layout.units_per_pixel, colour),
        ChildOf(*view),
    ));
}

/// The marks close around the goal and then disappear.
fn animate_marks(
    mut commands: Commands,
    time: Res<Time>,
    frames: Frames,
    mut marks: Query<(Entity, &mut OrderMark, &mut Overlay)>,
) {
    for (entity, mut mark, mut overlay) in &mut marks {
        let is_finished = mark.timer.tick(time.delta()).is_finished();
        let fraction = mark.timer.fraction();
        let area = match mark.goal {
            Goal::Place(place) => {
                let half_size = PLACE_MARK_SIZE.0.lerp(PLACE_MARK_SIZE.1, fraction).round();
                Some(Rect::from_center_half_size(place, Vec2::splat(half_size)))
            }
            Goal::Enemy(enemy) => {
                let distance = ENEMY_MARK_DISTANCE.lerp(0.0, fraction).round();
                frames.of(enemy).map(|frame| frame.inflate(distance))
            }
        };
        match area {
            Some(area) if !is_finished => overlay.0 = area,
            _ => commands.entity(entity).despawn(),
        }
    }
}

/// Shows a crosshair if a click would attack, and a cross if it chooses a cell.
fn choose_cursor(
    mut commands: Commands,
    pointer: Pointer,
    selection: Res<Selection>,
    mode: Res<ClickMode>,
    battle: Res<Battle>,
    window: Single<(Entity, Option<&CursorIcon>), With<PrimaryWindow>>,
) {
    let is_over_enemy = || {
        let place = pointer.cursor.uncovered_position();
        place.is_some_and(|place| pointer.frames.enemy_at(place).is_some())
    };
    let icon = match *mode {
        ClickMode::Place(_) | ClickMode::SetRallyPoint(_) => SystemCursorIcon::Cell,
        ClickMode::AttackMove => SystemCursorIcon::Crosshair,
        ClickMode::Select if battle.has_armed(&selection.units) && is_over_enemy() => {
            SystemCursorIcon::Crosshair
        }
        ClickMode::Select => SystemCursorIcon::Default,
    };
    let icon = CursorIcon::System(icon);
    let (window, current) = *window;
    if current != Some(&icon) {
        commands.entity(window).insert(icon);
    }
}

fn leave_battle(
    mut commands: Commands,
    mut mode: ResMut<ClickMode>,
    window: Single<Entity, With<PrimaryWindow>>,
) {
    *mode = ClickMode::Select;
    commands.entity(*window).insert(CursorIcon::default());
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::math::DVec2;
    use sim::buildings::BuildingId;
    use sim::map::{Cell, Map};
    use sim::simulation::{Command, UnitId};
    use sim::units::{Side, UnitKind};

    use super::*;
    use crate::battle::{BattlePlugin, advance_battle, rules_of_the_game};
    use crate::buildings::building_at;
    use crate::camera::WorldCamera;
    use crate::pixel_view::ViewLayout;
    use crate::selection::CoversMap;
    use crate::sounds::Sound;
    use crate::sounds::recording::{record_sounds, take_sounds};
    use crate::units::DisplayedUnit;

    // Numbers of units on the training ground
    const HAMSTER: UnitId = UnitId(0);
    const SPITZMAUS: UnitId = UnitId(2);
    const ENEMY: UnitId = UnitId(10);

    const NO_ORDERS: [Command; 0] = [];

    const GROUND: Vec2 = Vec2::new(31.5, 47.5);
    /// Where the enemy appears in these tests.
    const ENEMY_PLACE: Vec2 = Vec2::new(37.5, 47.5);

    fn app(selected: &[UnitId]) -> App {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        app_on(map, selected)
    }

    fn app_on(map: &str, selected: &[UnitId]) -> App {
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ViewLayout>()
            .init_resource::<Selection>()
            .init_resource::<ClickMode>()
            .add_systems(Update, (read_keys, give_orders, choose_cursor).chain());
        let world = app.world_mut();
        world.resource_mut::<Selection>().units = selected.to_vec();
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn(WorldCamera::at_start());
        world.spawn(PixelView);
        world.spawn((
            DisplayedUnit {
                id: ENEMY,
                side: Side::Red,
                kind: UnitKind::Wehrpflichtiger,
            },
            Transform::from_xyz(ENEMY_PLACE.x, 0.0, ENEMY_PLACE.y),
        ));
        app
    }

    /// Runs one picture and returns the orders that it has given.
    fn update(app: &mut App) -> Vec<Command> {
        let world = app.world_mut();
        world.run_schedule(Update);
        world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        world.resource_mut::<Battle>().take_orders()
    }

    fn press(app: &mut App, key: KeyCode) -> Vec<Command> {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(key);
        update(app)
    }

    fn click(app: &mut App, button: MouseButton, place: Vec2) -> Vec<Command> {
        let world = app.world_mut();
        let corner = WorldCamera::at_start().corner_pixel().as_vec2();
        let cursor = place * pixels_per_cell() - corner;
        let mut windows = world.query::<&mut Window>();
        let mut window = windows.single_mut(world).unwrap();
        window.set_physical_cursor_position(Some(DVec2::new(cursor.x.into(), cursor.y.into())));
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        update(app)
    }

    fn shows_crosshair(app: &mut App) -> bool {
        let world = app.world_mut();
        let mut icons = world.query::<&CursorIcon>();
        *icons.single(world).unwrap() == CursorIcon::System(SystemCursorIcon::Crosshair)
    }

    #[test]
    fn right_click_attacks_enemies_and_moves_everywhere_else() {
        let mut app = app(&[HAMSTER, SPITZMAUS]);
        let orders = click(&mut app, MouseButton::Right, GROUND);
        assert_eq!(orders.len(), 2);
        assert!(
            orders
                .iter()
                .all(|order| matches!(order, Command::Move { .. }))
        );
        assert!(!shows_crosshair(&mut app));

        let orders = click(&mut app, MouseButton::Right, ENEMY_PLACE);
        assert!(orders.contains(&Command::Attack {
            unit: SPITZMAUS,
            target: Target::Unit(ENEMY)
        }));
        assert!(shows_crosshair(&mut app));
    }

    #[test]
    fn right_click_attacks_buildings_of_the_enemy_but_units_first() {
        let mut app = app(&[SPITZMAUS]);
        let kaserne = building_at(7, Side::Red, BuildingKind::Kaserne, (36, 46));
        app.world_mut().spawn(kaserne);
        // The enemy stands in front of the building.
        for (place, target) in [
            (Vec2::new(40.5, 47.5), Target::Building(BuildingId(7))),
            (ENEMY_PLACE, Target::Unit(ENEMY)),
        ] {
            let orders = click(&mut app, MouseButton::Right, place);
            let unit = SPITZMAUS;
            assert_eq!(orders, [Command::Attack { unit, target }]);
            assert!(shows_crosshair(&mut app));
        }
    }

    #[test]
    fn right_click_on_the_roof_of_an_own_building_means_the_building() {
        let mut app = app(&[SPITZMAUS]);
        let roof = GROUND - Vec2::Y;
        let to_cell = |y| {
            let to = Cell { x: 31, y };
            [Command::Move {
                unit: SPITZMAUS,
                to,
            }]
        };
        assert_eq!(click(&mut app, MouseButton::Right, roof), to_cell(46));

        let refinery = building_at(0, Side::Blue, BuildingKind::Raffinerie, (30, 47));
        app.world_mut().spawn(refinery);
        assert_eq!(click(&mut app, MouseButton::Right, roof), to_cell(47));
        assert!(!shows_crosshair(&mut app));
    }

    #[test]
    fn clicks_on_the_interface_give_no_orders() {
        let mut app = app(&[SPITZMAUS]);
        let corner = WorldCamera::at_start().corner_pixel().as_vec2();
        app.world_mut().spawn((
            CoversMap,
            ComputedNode {
                size: Vec2::splat(40.0),
                ..default()
            },
            UiGlobalTransform::from_translation(ENEMY_PLACE * pixels_per_cell() - corner),
        ));
        assert_eq!(click(&mut app, MouseButton::Right, ENEMY_PLACE), NO_ORDERS);
        assert!(!shows_crosshair(&mut app));

        press(&mut app, ATTACK_MOVE_KEY);
        assert_eq!(click(&mut app, MouseButton::Left, ENEMY_PLACE), NO_ORDERS);
        // The attack move still waits for a click on the map.
        assert_eq!(click(&mut app, MouseButton::Left, GROUND).len(), 1);
    }

    #[test]
    fn attack_move_needs_the_key_and_a_left_click() {
        let mut app = app(&[SPITZMAUS]);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);

        press(&mut app, ATTACK_MOVE_KEY);
        assert!(shows_crosshair(&mut app));
        let orders = click(&mut app, MouseButton::Left, GROUND);
        assert!(
            matches!(orders[..], [Command::AttackMove { unit, .. }] if unit == SPITZMAUS),
            "{orders:?}"
        );
        // The key counts for one click only.
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
    }

    #[test]
    fn right_click_and_escape_cancel_the_attack_move() {
        let mut app = app(&[SPITZMAUS]);
        press(&mut app, ATTACK_MOVE_KEY);
        assert_eq!(click(&mut app, MouseButton::Right, GROUND), NO_ORDERS);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);

        press(&mut app, ATTACK_MOVE_KEY);
        press(&mut app, KeyCode::Escape);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
    }

    #[test]
    fn unarmed_units_do_not_attack() {
        let mut app = app(&[HAMSTER]);
        assert_eq!(click(&mut app, MouseButton::Right, ENEMY_PLACE), NO_ORDERS);
        assert!(!shows_crosshair(&mut app));
        press(&mut app, ATTACK_MOVE_KEY);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
    }

    #[test]
    fn stop_key_stops_all_selected_units() {
        let mut app = app(&[HAMSTER, SPITZMAUS]);
        assert_eq!(
            press(&mut app, STOP_KEY),
            [HAMSTER, SPITZMAUS].map(|unit| Command::Stop { unit })
        );
    }

    /// A base with a Reaktor that is ready. The Kommandantur covers the cells (34, 46) to (38, 48).
    fn app_with_a_ready_reaktor() -> App {
        let row = ".".repeat(64);
        let map = format!(
            "(
                terrain: {:?},
                credits: 5000,
                units: [(side: Blue, unit: Spitzmaus, cell: (24, 40))],
                buildings: [(side: Blue, building: Kommandantur, cell: (34, 46))],
            )",
            vec![row; 64]
        );
        let mut app = app_on(&map, &[UnitId(0)]);
        let world = app.world_mut();
        let reaktor = Product::Building(BuildingKind::Reaktor);
        assert!(world.resource_mut::<Battle>().order_product(reaktor));
        for _ in 0..300 {
            world.run_system_once(advance_battle).unwrap();
        }
        assert_eq!(
            world.resource::<Battle>().status(reaktor),
            ProductStatus::Ready
        );
        app
    }

    #[derive(Resource, Default)]
    struct Announcements(Vec<Announcement>);

    const PLACE_REAKTOR: ClickMode = ClickMode::Place(BuildingKind::Reaktor);

    #[test]
    fn left_click_places_a_ready_building_around_the_cursor() {
        let mut app = app_with_a_ready_reaktor();
        record_sounds(&mut app);
        app.init_resource::<Announcements>().add_observer(
            |announcement: On<Announcement>, mut announcements: ResMut<Announcements>| {
                announcements.0.push(*announcement);
            },
        );
        app.insert_resource(PLACE_REAKTOR);
        // The Kommandantur stands there, so the building still waits for another click.
        let occupied = Vec2::new(35.5, 47.5);
        assert_eq!(click(&mut app, MouseButton::Left, occupied), NO_ORDERS);
        assert!(take_sounds(app.world_mut()).is_empty());
        assert_eq!(*app.world().resource::<ClickMode>(), PLACE_REAKTOR);

        let expected = Command::Place {
            side: Side::Blue,
            building: BuildingKind::Reaktor,
            cell: Cell { x: 30, y: 46 },
        };
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), [expected]);
        assert_eq!(take_sounds(app.world_mut()), [Sound::Click]);
        let announcements = &app.world().resource::<Announcements>().0;
        assert_eq!(*announcements, [Announcement::InvalidSite]);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
    }

    #[test]
    fn right_click_and_escape_keep_the_building_for_later() {
        let mut app = app_with_a_ready_reaktor();
        app.insert_resource(PLACE_REAKTOR);
        // The selected unit does not drive there.
        assert_eq!(click(&mut app, MouseButton::Right, GROUND), NO_ORDERS);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);

        app.insert_resource(PLACE_REAKTOR);
        press(&mut app, KeyCode::Escape);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
        let reaktor = Product::Building(BuildingKind::Reaktor);
        let battle = app.world().resource::<Battle>();
        assert_eq!(battle.status(reaktor), ProductStatus::Ready);
    }

    #[test]
    fn placing_ends_when_the_building_is_cancelled() {
        let mut app = app_with_a_ready_reaktor();
        app.insert_resource(PLACE_REAKTOR);
        let world = app.world_mut();
        let reaktor = Product::Building(BuildingKind::Reaktor);
        assert!(world.resource_mut::<Battle>().cancel_product(reaktor));
        world.run_system_once(advance_battle).unwrap();
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::Select);
    }

    #[test]
    fn left_click_sets_the_rally_point() {
        let mut app = app(&[SPITZMAUS]);
        let building = BuildingKind::Kaserne;
        app.insert_resource(ClickMode::SetRallyPoint(building));
        // Also on an enemy, because the click is no attack.
        let expected = Command::SetRallyPoint {
            side: Side::Blue,
            building,
            cell: Cell { x: 37, y: 47 },
        };
        assert_eq!(click(&mut app, MouseButton::Left, ENEMY_PLACE), [expected]);
        assert_eq!(click(&mut app, MouseButton::Left, GROUND), NO_ORDERS);
    }

    #[test]
    fn only_orders_click() {
        for (selected, sounds) in [(vec![SPITZMAUS], vec![Sound::Click]), (vec![], vec![])] {
            let mut app = app(&selected);
            record_sounds(&mut app);
            click(&mut app, MouseButton::Right, GROUND);
            assert_eq!(take_sounds(app.world_mut()), sounds);
            click(&mut app, MouseButton::Left, GROUND);
            assert!(take_sounds(app.world_mut()).is_empty());
            press(&mut app, STOP_KEY);
            assert_eq!(take_sounds(app.world_mut()), sounds);
        }
    }
}
