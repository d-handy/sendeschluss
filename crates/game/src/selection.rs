//! Lets the player select units and send them across the map with the mouse and the keys 1 to 9.
//!
//! Positions are pixels of the world view, counted east and south from the corner of the map. So a box that the player
//! drags stays in place on the ground while the camera moves.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use sim::simulation::UnitId;
use sim::units::UnitKind;

use crate::battle::{Battle, PLAYER};
use crate::camera::{WorldCamera, move_camera, pixels_per_cell};
use crate::main_menu::{PHOSPHOR, Screen};
use crate::pixel_view::{PixelView, ViewLayout};
use crate::units::{DisplayedUnit, place_units};

/// Up to this distance in pixels, a drag of the mouse still counts as a click.
const CLICK_TOLERANCE: f32 = 4.0;

/// A click may miss the frame of a unit by this many pixels. Soldiers would be hard to hit otherwise.
const HIT_MARGIN: f32 = 4.0;

/// Length of the lines in the corners of a frame in pixels.
const CORNER_LENGTH: f32 = 6.0;

const GOAL_SECONDS: f32 = 0.6;
/// Half the side of the goal marker in pixels when it appears and before it disappears.
const GOAL_SIZE: (f32, f32) = (14.0, 5.0);

/// The keys of the control groups.
const GROUP_KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

pub struct SelectionPlugin;

impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selection>()
            .init_resource::<Drag>()
            .add_systems(
                Update,
                (
                    forget_destroyed_units,
                    use_groups,
                    select_units,
                    order_units,
                    mark_selection,
                    show_box,
                    animate_goals,
                    place_overlays,
                )
                    .chain()
                    // Otherwise the frames would lag behind the units by one picture.
                    .after(move_camera)
                    .after(place_units)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(OnExit(Screen::Battle), clear_overlays);
    }
}

#[derive(Resource, Default)]
struct Selection {
    units: Vec<UnitId>,
    groups: [Vec<UnitId>; GROUP_KEYS.len()],
}

impl Selection {
    /// Selects the unit under a click. With `extends`, the click adds the unit or removes it.
    fn click(&mut self, hit: Option<UnitId>, extends: bool) {
        if !extends {
            self.units = hit.into_iter().collect();
        } else if let Some(unit) = hit {
            if self.units.contains(&unit) {
                self.units.retain(|selected| *selected != unit);
            } else {
                self.units.push(unit);
            }
        }
    }

    /// Selects the units in a box. With `extends`, the others stay selected.
    fn enclose(&mut self, hits: Vec<UnitId>, extends: bool) {
        if !extends {
            self.units.clear();
        }
        for unit in hits {
            if !self.units.contains(&unit) {
                self.units.push(unit);
            }
        }
    }

    /// Removes all other units from the selection and the groups.
    fn keep(&mut self, units: &[UnitId]) {
        for list in self.groups.iter_mut().chain([&mut self.units]) {
            list.retain(|unit| units.contains(unit));
        }
    }
}

/// Where the player pressed the left mouse button, as long as it is held.
#[derive(Resource, Default)]
struct Drag(Option<Vec2>);

#[derive(SystemParam)]
struct MapCursor<'w, 's> {
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    layout: Res<'w, ViewLayout>,
    camera: Single<'w, 's, &'static WorldCamera>,
}

impl MapCursor<'_, '_> {
    /// `None` if the cursor is outside the window.
    fn position(&self) -> Option<Vec2> {
        let cursor = self.window.physical_cursor_position()?;
        Some(self.camera.corner_pixel().as_vec2() + self.layout.pixel_at(cursor))
    }
}

/// Interface node that covers this area of the map.
#[derive(Component)]
struct Overlay(Rect);

/// Frame around a selected unit.
#[derive(Component)]
struct SelectionMark(UnitId);

#[derive(Component)]
struct DragBox;

/// Marks the place to which the player has sent units.
#[derive(Component)]
struct GoalMark {
    place: Vec2,
    timer: Timer,
}

fn is_click(start: Vec2, end: Vec2) -> bool {
    start.distance(end) <= CLICK_TOLERANCE
}

/// Point of the ground on which a unit stands.
fn foot_of(transform: &Transform) -> Vec2 {
    (transform.translation.xz() * pixels_per_cell()).round()
}

/// Area that a unit covers on the screen, whatever its heading.
fn frame_of(kind: UnitKind, foot: Vec2) -> Rect {
    // Taken from the size of the models. They stand on the ground, so most of a model is above its foot.
    let (half_size, height) = match kind {
        UnitKind::Hamster => (Vec2::new(38.0, 30.0), 8.0),
        UnitKind::Vielfrass => (Vec2::new(34.0, 26.0), 8.0),
        UnitKind::Spitzmaus => (Vec2::new(27.0, 22.0), 8.0),
        UnitKind::Wehrpflichtiger | UnitKind::Raketentrupp => (Vec2::new(10.0, 14.0), 9.0),
    };
    Rect::from_center_half_size(foot - Vec2::new(0.0, height), half_size)
}

/// Of several units under the cursor, the one whose centre is closest.
fn unit_at(units: &[(UnitId, Rect)], cursor: Vec2) -> Option<UnitId> {
    units
        .iter()
        .filter(|(_, frame)| frame.inflate(HIT_MARGIN).contains(cursor))
        .min_by(|(_, a), (_, b)| {
            let distance = |frame: &Rect| frame.center().distance_squared(cursor);
            distance(a).total_cmp(&distance(b))
        })
        .map(|(id, _)| *id)
}

/// All units that the box touches. Unlike `Rect::intersect`, this also works for a box without width or height.
fn units_in(units: &[(UnitId, Rect)], area: Rect) -> Vec<UnitId> {
    units
        .iter()
        .filter(|(_, frame)| frame.min.cmple(area.max).all() && area.min.cmple(frame.max).all())
        .map(|(id, _)| *id)
        .collect()
}

fn forget_destroyed_units(displayed: Query<&DisplayedUnit>, mut selection: ResMut<Selection>) {
    let living: Vec<_> = displayed.iter().map(|unit| unit.id).collect();
    selection.keep(&living);
}

fn use_groups(keys: Res<ButtonInput<KeyCode>>, mut selection: ResMut<Selection>) {
    let Some(number) = GROUP_KEYS.iter().position(|key| keys.just_pressed(*key)) else {
        return;
    };
    let selection = &mut *selection;
    let group = &mut selection.groups[number];
    if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
        group.clone_from(&selection.units);
    } else if !group.is_empty() {
        selection.units.clone_from(group);
    }
}

fn select_units(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursor: MapCursor,
    displayed: Query<(&DisplayedUnit, &Transform)>,
    mut drag: ResMut<Drag>,
    mut selection: ResMut<Selection>,
) {
    if mouse.just_pressed(MouseButton::Left) {
        drag.0 = cursor.position();
    }
    if mouse.pressed(MouseButton::Left) {
        return;
    }
    let (Some(start), Some(end)) = (drag.0.take(), cursor.position()) else {
        return;
    };
    let own: Vec<_> = displayed
        .iter()
        .filter(|(unit, _)| unit.side == PLAYER)
        .map(|(unit, transform)| (unit.id, frame_of(unit.kind, foot_of(transform))))
        .collect();
    let extends = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if is_click(start, end) {
        selection.click(unit_at(&own, end), extends);
    } else {
        selection.enclose(units_in(&own, Rect::from_corners(start, end)), extends);
    }
}

fn order_units(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: MapCursor,
    selection: Res<Selection>,
    mut battle: ResMut<Battle>,
    view: Single<Entity, With<PixelView>>,
) {
    if !mouse.just_pressed(MouseButton::Right) || selection.units.is_empty() {
        return;
    }
    let Some(place) = cursor.position() else {
        return;
    };
    // The middle of the pixel. Its corner could lie in the next cell.
    let Some(cell) = battle.cell_at((place + 0.5) / pixels_per_cell()) else {
        return;
    };
    battle.order_move(&selection.units, cell);
    commands.spawn((
        GoalMark {
            place,
            timer: Timer::from_seconds(GOAL_SECONDS, TimerMode::Once),
        },
        Overlay(Rect::from_center_half_size(place, Vec2::splat(GOAL_SIZE.0))),
        corners(cursor.layout.units_per_pixel),
        ChildOf(*view),
    ));
}

/// Keeps one frame around each selected unit.
fn mark_selection(
    mut commands: Commands,
    selection: Res<Selection>,
    layout: Res<ViewLayout>,
    view: Single<Entity, With<PixelView>>,
    displayed: Query<(&DisplayedUnit, &Transform)>,
    mut marks: Query<(Entity, &SelectionMark, &mut Overlay)>,
) {
    let frame = |id: UnitId| {
        let (unit, transform) = displayed.iter().find(|(unit, _)| unit.id == id)?;
        Some(frame_of(unit.kind, foot_of(transform)))
    };
    let mut marked = Vec::new();
    for (entity, mark, mut overlay) in &mut marks {
        // The lines in the corners have a fixed size, so frames are made anew when the scale changes.
        let is_current = !layout.is_changed() && selection.units.contains(&mark.0);
        if let Some(area) = frame(mark.0).filter(|_| is_current) {
            overlay.0 = area;
            marked.push(mark.0);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for unit in selection.units.iter().filter(|unit| !marked.contains(unit)) {
        if let Some(area) = frame(*unit) {
            commands.spawn((
                SelectionMark(*unit),
                Overlay(area),
                corners(layout.units_per_pixel),
                ChildOf(*view),
            ));
        }
    }
}

fn show_box(
    mut commands: Commands,
    drag: Res<Drag>,
    cursor: MapCursor,
    view: Single<Entity, With<PixelView>>,
    mut shown: Query<(Entity, &mut Overlay), With<DragBox>>,
) {
    let area = match (drag.0, cursor.position()) {
        (Some(start), Some(end)) if !is_click(start, end) => Some(Rect::from_corners(start, end)),
        _ => None,
    };
    match (area, shown.single_mut()) {
        (Some(area), Ok((_, mut overlay))) => overlay.0 = area,
        (Some(area), Err(_)) => {
            commands.spawn((
                DragBox,
                Overlay(area),
                Node {
                    border: UiRect::all(line_width(cursor.layout.units_per_pixel)),
                    ..default()
                },
                BorderColor::all(PHOSPHOR),
                BackgroundColor(PHOSPHOR.with_alpha(0.08)),
                ChildOf(*view),
            ));
        }
        (None, Ok((entity, _))) => commands.entity(entity).despawn(),
        (None, Err(_)) => {}
    }
}

/// The marker closes around the goal and then disappears.
fn animate_goals(
    mut commands: Commands,
    time: Res<Time>,
    mut goals: Query<(Entity, &mut GoalMark, &mut Overlay)>,
) {
    for (entity, mut goal, mut overlay) in &mut goals {
        if goal.timer.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
        let half_size = GOAL_SIZE.0.lerp(GOAL_SIZE.1, goal.timer.fraction()).round();
        overlay.0 = Rect::from_center_half_size(goal.place, Vec2::splat(half_size));
    }
}

fn place_overlays(
    layout: Res<ViewLayout>,
    camera: Single<&WorldCamera>,
    mut overlays: Query<(&Overlay, &mut Node)>,
) {
    let corner = camera.corner_pixel().as_vec2();
    for (overlay, mut node) in &mut overlays {
        let position = (overlay.0.min - corner) * layout.units_per_pixel;
        let size = overlay.0.size() * layout.units_per_pixel;
        let placed = Node {
            position_type: PositionType::Absolute,
            left: px(position.x),
            top: px(position.y),
            width: px(size.x),
            height: px(size.y),
            ..node.clone()
        };
        node.set_if_neq(placed);
    }
}

/// Removes everything that would otherwise remain visible behind the menu. The selection itself stays.
fn clear_overlays(
    mut commands: Commands,
    mut drag: ResMut<Drag>,
    overlays: Query<Entity, With<Overlay>>,
) {
    drag.0 = None;
    for entity in &overlays {
        commands.entity(entity).despawn();
    }
}

/// Lines as wide as one pixel of the world view.
fn line_width(units_per_pixel: f32) -> Val {
    // Bevy rounds borders down to whole pixels of the screen. The surplus covers errors in the last digit.
    px(units_per_pixel * 1.01)
}

/// A node with an angle in each of its four corners.
fn corners(units_per_pixel: f32) -> impl Bundle {
    let line = line_width(units_per_pixel);
    let length = px(CORNER_LENGTH * units_per_pixel);
    let corner = |inset: UiRect, border: UiRect| {
        (
            Node {
                position_type: PositionType::Absolute,
                left: inset.left,
                right: inset.right,
                top: inset.top,
                bottom: inset.bottom,
                width: length,
                height: length,
                border,
                ..default()
            },
            BorderColor::all(PHOSPHOR),
        )
    };
    let free = UiRect::all(Val::Auto);
    let (left, right) = (free.with_left(px(0)), free.with_right(px(0)));
    let (left_line, right_line) = (UiRect::left(line), UiRect::right(line));
    (
        Node::default(),
        children![
            corner(left.with_top(px(0)), left_line.with_top(line)),
            corner(right.with_top(px(0)), right_line.with_top(line)),
            corner(left.with_bottom(px(0)), left_line.with_bottom(line)),
            corner(right.with_bottom(px(0)), right_line.with_bottom(line)),
        ],
    )
}

#[cfg(test)]
mod tests {
    use bevy::math::DVec2;
    use sim::units::Side;

    use super::*;

    const NEAR: UnitId = UnitId(0);
    const FAR: UnitId = UnitId(1);
    const ENEMY: UnitId = UnitId(2);
    const NOBODY: [UnitId; 0] = [];

    #[test]
    fn click_selects_the_closest_unit_and_boxes_all_that_they_touch() {
        let soldier = |id, x| (id, frame_of(UnitKind::Wehrpflichtiger, Vec2::new(x, 100.0)));
        let units = [soldier(NEAR, 100.0), soldier(FAR, 116.0)];

        // The frames of soldiers in the same cell overlap at the margin.
        assert_eq!(unit_at(&units, Vec2::new(107.0, 95.0)), Some(NEAR));
        assert_eq!(unit_at(&units, Vec2::new(109.0, 95.0)), Some(FAR));
        assert_eq!(unit_at(&units, Vec2::new(150.0, 95.0)), None);

        let line = |x| Rect::from_corners(Vec2::new(x, 95.0), Vec2::new(50.0, 95.0));
        assert_eq!(units_in(&units, line(80.0)), NOBODY);
        assert_eq!(units_in(&units, line(95.0)), [NEAR]);
        assert_eq!(units_in(&units, line(120.0)), [NEAR, FAR]);
    }

    /// An app with two own soldiers and one of the enemy, ten cells apart in this order.
    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ViewLayout>()
            .init_resource::<Selection>()
            .init_resource::<Drag>()
            .add_systems(
                Update,
                (forget_destroyed_units, use_groups, select_units).chain(),
            );
        let world = app.world_mut();
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn(WorldCamera::at_start());
        let first_cell = Vec2::new(27.0, 47.0);
        for (id, side) in [(NEAR, Side::Blue), (FAR, Side::Blue), (ENEMY, Side::Red)] {
            world.spawn((
                DisplayedUnit {
                    id,
                    side,
                    kind: UnitKind::Wehrpflichtiger,
                },
                Transform::from_xyz(first_cell.x + 10.0 * id.0 as f32, 0.0, first_cell.y),
            ));
        }
        app
    }

    /// Cursor position over a unit of the app.
    fn over(unit: UnitId) -> Vec2 {
        let cell = Vec2::new(27.0 + 10.0 * unit.0 as f32, 47.0);
        let corner = WorldCamera::at_start().corner_pixel().as_vec2();
        cell * pixels_per_cell() - corner - Vec2::new(0.0, 9.0)
    }

    fn drag(app: &mut App, from: Vec2, to: Vec2) -> Vec<UnitId> {
        let world = app.world_mut();
        for (cursor, is_pressed) in [(from, true), (to, false)] {
            let mut windows = world.query::<&mut Window>();
            let mut window = windows.single_mut(world).unwrap();
            window.set_physical_cursor_position(Some(DVec2::new(cursor.x.into(), cursor.y.into())));
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            if is_pressed {
                mouse.press(MouseButton::Left);
            } else {
                mouse.release(MouseButton::Left);
            }
            world.run_schedule(Update);
        }
        world.resource::<Selection>().units.clone()
    }

    fn click(app: &mut App, position: Vec2) -> Vec<UnitId> {
        drag(app, position, position)
    }

    fn hold(app: &mut App, key: KeyCode) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(key);
    }

    #[test]
    fn mouse_selects_only_own_units() {
        let mut app = app();
        assert_eq!(click(&mut app, over(NEAR)), [NEAR]);
        assert_eq!(click(&mut app, over(FAR)), [FAR]);
        assert_eq!(click(&mut app, over(ENEMY)), NOBODY);

        let everything = (over(NEAR) - 30.0, over(ENEMY) + 30.0);
        assert_eq!(drag(&mut app, everything.0, everything.1), [NEAR, FAR]);
        let ground = over(NEAR) + Vec2::new(100.0, 0.0);
        assert_eq!(click(&mut app, ground), NOBODY);
    }

    #[test]
    fn shift_adds_and_removes_units() {
        let mut app = app();
        hold(&mut app, KeyCode::ShiftLeft);
        assert_eq!(click(&mut app, over(NEAR)), [NEAR]);
        assert_eq!(click(&mut app, over(FAR)), [NEAR, FAR]);
        assert_eq!(click(&mut app, over(NEAR)), [FAR]);
        // A click that misses changes nothing.
        assert_eq!(click(&mut app, over(ENEMY)), [FAR]);
        let around_near = (over(NEAR) - 30.0, over(NEAR) + 30.0);
        assert_eq!(drag(&mut app, around_near.0, around_near.1), [FAR, NEAR]);
    }

    #[test]
    fn number_keys_recall_a_stored_group() {
        let mut app = app();
        let press = |app: &mut App, pressed: &[KeyCode]| {
            for key in pressed {
                hold(app, *key);
            }
            app.world_mut().run_schedule(Update);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            app.world().resource::<Selection>().units.clone()
        };

        click(&mut app, over(NEAR));
        press(&mut app, &[KeyCode::ControlLeft, KeyCode::Digit9]);
        click(&mut app, over(FAR));
        assert_eq!(press(&mut app, &[KeyCode::Digit9]), [NEAR]);
        // A key without a group changes nothing.
        assert_eq!(press(&mut app, &[KeyCode::Digit1]), [NEAR]);
    }
    #[test]
    fn destroyed_units_leave_the_selection_and_the_groups() {
        let mut app = app();
        let world = app.world_mut();
        let mut selection = world.resource_mut::<Selection>();
        selection.units = vec![NEAR, FAR];
        selection.groups[4] = vec![FAR, NEAR];
        let mut displayed = world.query::<(Entity, &DisplayedUnit)>();
        let (destroyed, _) = displayed
            .iter(world)
            .find(|(_, unit)| unit.id == FAR)
            .unwrap();
        world.despawn(destroyed);
        world.run_schedule(Update);

        let selection = world.resource::<Selection>();
        assert_eq!(selection.units, [NEAR]);
        assert_eq!(selection.groups[4], [NEAR]);
    }
}
