//! Moves the camera over the map with the arrow keys and the screen edge.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::main_menu::Screen;
use crate::pixel_view::{CAMERA_PITCH_DEGREES, PIXELS_PER_CELL, VIEW_HEIGHT, VIEW_WIDTH};

const DISTANCE: f32 = 40.0;

/// Map cell in the centre of the view behind the main menu: the left bridge.
const START: Vec2 = Vec2::new(37.0, 47.8);

/// Speed in pixels of the world view per second.
const SPEED: f32 = 600.0;

/// Width of the strip along the window border that moves the camera, in physical pixels.
const EDGE_WIDTH: f32 = 3.0;

// The battle HUD covers this much of the view, in pixels of the world view. The camera goes past the map by the same
// amount, so that the player can see every cell.
const HUD_TOP: f32 = 30.0;
const HUD_RIGHT: f32 = 170.0;
const HUD_BOTTOM: f32 = 63.0;

pub struct CameraPlugin {
    /// Width and height of the map in cells.
    pub map_size: Vec2,
    /// Map cell in the centre of the view when the battle begins.
    pub battle_start: Option<Vec2>,
    /// Whether the player can move the view.
    pub is_movable: bool,
}

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CameraLimits::new(self.map_size))
            .add_systems(Update, confine_cursor);
        if self.is_movable {
            app.add_systems(Update, move_camera.run_if(in_state(Screen::Battle)));
        }
        if let Some(cell) = self.battle_start {
            let look_at_start =
                move |limits: Res<CameraLimits>,
                      camera: Single<(&mut WorldCamera, &mut Transform)>| {
                    let (mut camera, mut transform) = camera.into_inner();
                    camera.centre = limits.clamp(cell * pixels_per_cell());
                    *transform = camera.transform();
                };
            // Only once, so that the view stays in place when the player comes back from the menu.
            app.add_systems(OnEnter(Screen::Battle), look_at_start.run_if(run_once));
        }
    }
}

/// Position of the camera over the map.
#[derive(Component)]
#[require(Transform)]
pub struct WorldCamera {
    /// Centre of the view in pixels of the world view, counted east and south from the corner of the map.
    centre: Vec2,
}

impl WorldCamera {
    pub fn at_start() -> Self {
        Self {
            centre: START * pixels_per_cell(),
        }
    }

    /// Centre of the view. Without rounding, edges would jump between pixels while the camera moves.
    pub fn centre_pixel(&self) -> IVec2 {
        self.centre.round().as_ivec2()
    }

    /// Top left corner of the view, in the same pixels as the centre.
    pub fn corner_pixel(&self) -> IVec2 {
        self.centre_pixel() - IVec2::new(VIEW_WIDTH as i32, VIEW_HEIGHT as i32) / 2
    }

    /// The part of the map that the sidebar does not cover, in cells. It can reach beyond the map.
    pub fn visible_area(&self) -> Rect {
        let corner = self.corner_pixel().as_vec2();
        let size = Vec2::new(VIEW_WIDTH as f32 - HUD_RIGHT, VIEW_HEIGHT as f32);
        Rect::from_corners(
            corner / pixels_per_cell(),
            (corner + size) / pixels_per_cell(),
        )
    }

    /// Moves this point of the map, which is in cells, to the middle of [`Self::visible_area`], as far as the limits
    /// allow it.
    pub fn show(&mut self, point: Vec2, limits: &CameraLimits) {
        let beside_the_middle = Vec2::new(HUD_RIGHT / 2.0, 0.0);
        self.centre = limits.clamp(point * pixels_per_cell() + beside_the_middle);
    }

    pub fn transform(&self) -> Transform {
        let focus = self.centre_pixel().as_vec2() / pixels_per_cell();
        let focus = Vec3::new(focus.x, 0.0, focus.y);
        let pitch = CAMERA_PITCH_DEGREES.to_radians();
        let towards_camera = Vec3::new(0.0, pitch.sin(), pitch.cos());
        Transform::from_translation(focus + towards_camera * DISTANCE).looking_at(focus, Vec3::Y)
    }
}

/// Size of a ground cell on the screen. The pitch shortens it from north to south.
pub fn pixels_per_cell() -> Vec2 {
    PIXELS_PER_CELL as f32 * Vec2::new(1.0, CAMERA_PITCH_DEGREES.to_radians().sin())
}

/// Allowed positions of the view centre.
#[derive(Resource)]
pub struct CameraLimits(Rect);

impl CameraLimits {
    pub fn new(map_size: Vec2) -> Self {
        let half_view = Vec2::new(VIEW_WIDTH as f32, VIEW_HEIGHT as f32) / 2.0;
        let min = half_view - Vec2::new(0.0, HUD_TOP);
        let max = map_size * pixels_per_cell() - half_view + Vec2::new(HUD_RIGHT, HUD_BOTTOM);
        // A map smaller than the view stays in the middle.
        let middle = (min + max) / 2.0;
        Self(Rect {
            min: min.min(middle),
            max: max.max(middle),
        })
    }

    fn clamp(&self, centre: Vec2) -> Vec2 {
        centre.clamp(self.0.min, self.0.max)
    }
}

/// Keeps the cursor in the window during the battle. Without this, it would leave the screen edge towards a second
/// monitor, and the camera would stop.
fn confine_cursor(
    screen: Res<State<Screen>>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut last_mode: Local<CursorGrabMode>,
) {
    let (window, mut cursor) = window.into_inner();
    let mode = if *screen.get() == Screen::Battle && window.focused {
        CursorGrabMode::Confined
    } else {
        CursorGrabMode::None
    };
    // Bevy resets the options if the system refuses. Comparing with them would try again in every picture.
    if *last_mode != mode {
        *last_mode = mode;
        cursor.grab_mode = mode;
    }
}

pub fn move_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    limits: Res<CameraLimits>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&mut WorldCamera, &mut Transform)>,
) {
    let edge = match window.physical_cursor_position() {
        Some(cursor) if window.focused => edge_direction(cursor, window.physical_size().as_vec2()),
        _ => Vec2::ZERO,
    };
    let direction = (key_direction(&keys) + edge).clamp(Vec2::NEG_ONE, Vec2::ONE);
    if direction == Vec2::ZERO {
        return;
    }
    let (mut camera, mut transform) = camera.into_inner();
    let step = direction.normalize() * SPEED * time.delta_secs();
    camera.centre = limits.clamp(camera.centre + step);
    transform.set_if_neq(camera.transform());
}

fn key_direction(keys: &ButtonInput<KeyCode>) -> Vec2 {
    let axis = |negative, positive| {
        f32::from(u8::from(keys.pressed(positive))) - f32::from(u8::from(keys.pressed(negative)))
    };
    Vec2::new(
        axis(KeyCode::ArrowLeft, KeyCode::ArrowRight),
        axis(KeyCode::ArrowUp, KeyCode::ArrowDown),
    )
}

fn edge_direction(cursor: Vec2, window: Vec2) -> Vec2 {
    let axis = |position: f32, size: f32| {
        if position < EDGE_WIDTH {
            -1.0
        } else if position >= size - EDGE_WIDTH {
            1.0
        } else {
            0.0
        }
    };
    Vec2::new(axis(cursor.x, window.x), axis(cursor.y, window.y))
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;

    use super::*;

    const MAP_SIZE: Vec2 = Vec2::new(128.0, 128.0);

    /// Position of a ground point in the view, in pixels from the top left corner.
    fn on_screen(camera: &WorldCamera, cell: Vec2) -> Vec2 {
        let point = Vec3::new(cell.x, 0.0, cell.y);
        let point = camera
            .transform()
            .to_matrix()
            .inverse()
            .transform_point3(point);
        Vec2::new(VIEW_WIDTH as f32 / 2.0, VIEW_HEIGHT as f32 / 2.0)
            + Vec2::new(point.x, -point.y) * PIXELS_PER_CELL as f32
    }

    #[test]
    fn moves_the_picture_by_whole_pixels() {
        let still = on_screen(&WorldCamera::at_start(), START);
        for step in [0.3, 0.8, 7.45, 300.6] {
            let mut camera = WorldCamera::at_start();
            camera.centre += Vec2::splat(step);
            let moved = on_screen(&camera, START) - still;
            assert!(
                moved.distance(moved.round()) < 0.01,
                "step {step} moves the picture by {moved}"
            );
        }
    }

    #[test]
    fn corner_pixel_leads_from_the_map_to_the_view() {
        let mut camera = WorldCamera::at_start();
        camera.centre += Vec2::new(123.4, -56.7);
        for cell in [START, Vec2::new(40.5, 45.25)] {
            let position = cell * pixels_per_cell() - camera.corner_pixel().as_vec2();
            let expected = on_screen(&camera, cell);
            assert!(
                position.distance(expected) < 0.01,
                "cell {cell} is at {position}, expected {expected}"
            );
        }
    }

    #[test]
    fn visible_area_ends_at_the_sidebar() {
        let camera = WorldCamera::at_start();
        let area = camera.visible_area();
        for (cell, expected) in [
            (area.min, Vec2::ZERO),
            (
                area.max,
                Vec2::new(VIEW_WIDTH as f32 - HUD_RIGHT, VIEW_HEIGHT as f32),
            ),
        ] {
            let position = on_screen(&camera, cell);
            assert!(
                position.distance(expected) < 0.01,
                "{cell} is at {position}"
            );
        }
    }

    #[test]
    fn shows_a_point_in_the_middle_beside_the_sidebar() {
        let limits = CameraLimits::new(MAP_SIZE);
        let mut camera = WorldCamera::at_start();
        let point = Vec2::new(64.3, 80.2);
        camera.show(point, &limits);
        let middle = camera.visible_area().center();
        assert!(middle.distance(point) < 0.05, "{middle}");

        camera.show(Vec2::ZERO, &limits);
        assert_eq!(camera.centre, limits.0.min);
    }

    #[test]
    fn shows_every_corner_of_the_map_beside_the_hud() {
        let limits = CameraLimits::new(MAP_SIZE);
        let free = Rect::new(
            0.0,
            HUD_TOP,
            VIEW_WIDTH as f32 - HUD_RIGHT,
            VIEW_HEIGHT as f32 - HUD_BOTTOM,
        );
        for (corner, expected) in [
            (Vec2::ZERO, free.min),
            (MAP_SIZE, free.max),
            (MAP_SIZE.with_y(0.0), Vec2::new(free.max.x, free.min.y)),
            (MAP_SIZE.with_x(0.0), Vec2::new(free.min.x, free.max.y)),
        ] {
            let camera = WorldCamera {
                centre: limits.clamp((corner - MAP_SIZE / 2.0) * 1000.0),
            };
            let position = on_screen(&camera, corner);
            assert!(
                position.distance(expected) < 1.0,
                "corner {corner} is at {position}, expected {expected}"
            );
        }
    }

    #[test]
    fn cursor_stays_in_the_window_only_during_the_battle() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<Screen>()
            .add_systems(Update, confine_cursor);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let mut mode_on = |screen, focused| {
            app.insert_resource(NextState::Pending(screen));
            let mut entity = app.world_mut().entity_mut(window);
            entity.get_mut::<Window>().unwrap().focused = focused;
            app.update();
            let options = app.world().get::<CursorOptions>(window).unwrap();
            options.grab_mode
        };

        assert_eq!(mode_on(Screen::MainMenu, true), CursorGrabMode::None);
        assert_eq!(mode_on(Screen::Battle, true), CursorGrabMode::Confined);
        // Another program is in front.
        assert_eq!(mode_on(Screen::Battle, false), CursorGrabMode::None);
        assert_eq!(mode_on(Screen::Battle, true), CursorGrabMode::Confined);
        assert_eq!(mode_on(Screen::MainMenu, true), CursorGrabMode::None);
    }

    #[test]
    fn keeps_a_small_map_in_place() {
        let limits = CameraLimits::new(Vec2::splat(4.0));
        assert_eq!(limits.clamp(Vec2::ZERO), limits.clamp(Vec2::splat(9999.0)));
    }

    #[test]
    fn only_the_window_border_moves_the_camera() {
        let window = Vec2::new(1920.0, 1080.0);
        for (cursor, direction) in [
            ((0.0, 500.0), (-1.0, 0.0)),
            ((1919.0, 500.0), (1.0, 0.0)),
            ((900.0, 0.0), (0.0, -1.0)),
            ((1919.0, 1079.0), (1.0, 1.0)),
            ((900.0, 500.0), (0.0, 0.0)),
            ((3.0, 1076.0), (0.0, 0.0)),
        ] {
            assert_eq!(
                edge_direction(cursor.into(), window),
                direction.into(),
                "cursor at {cursor:?}"
            );
        }
    }
}
