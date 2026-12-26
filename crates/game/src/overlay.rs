//! Interface that belongs to places on the map, such as frames and health bars.
//!
//! Positions are pixels of the world view, counted east and south from the corner of the map. So everything stays in
//! place on the ground while the camera moves.

use bevy::prelude::*;

use crate::camera::{WorldCamera, move_camera};
use crate::main_menu::Screen;
use crate::pixel_view::ViewLayout;

/// Length of the lines in the corners of a frame in pixels.
const CORNER_LENGTH: f32 = 6.0;

pub struct OverlayPlugin;

impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            // Otherwise the overlays would lag behind the map by one picture.
            place_overlays
                .after(move_camera)
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(OnExit(Screen::Battle), clear_overlays);
    }
}

/// Interface node that covers this area of the map.
#[derive(Component)]
pub struct Overlay(pub Rect);

pub fn place_overlays(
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

/// Removes everything that would otherwise remain visible behind the menu.
fn clear_overlays(mut commands: Commands, overlays: Query<Entity, With<Overlay>>) {
    for entity in &overlays {
        commands.entity(entity).despawn();
    }
}

/// Lines as wide as one pixel of the world view.
pub fn line_width(units_per_pixel: f32) -> Val {
    // Bevy rounds borders down to whole pixels of the screen. The surplus covers errors in the last digit.
    px(units_per_pixel * 1.01)
}

/// A node with an angle in each of its four corners.
pub fn corners(units_per_pixel: f32, colour: Color) -> impl Bundle {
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
            BorderColor::all(colour),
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
