//! Marks the rally point of the open tab with a flag.

use bevy::prelude::*;
use sim::map::Cell;

use crate::battle::Battle;
use crate::camera::pixels_per_cell;
use crate::main_menu::{CHROME, PHOSPHOR, Screen};
use crate::overlay::{Overlay, place_overlays};
use crate::pixel_view::{PixelView, ViewLayout};
use crate::sidebar::OpenTab;

/// Size of the flag in pixels of the map. The foot of the pole stands in the middle of the cell.
const FLAG_SIZE: Vec2 = Vec2::new(14.0, 24.0);
const POLE_WIDTH: f32 = 2.0;
const CLOTH_HEIGHT: f32 = 9.0;

pub struct RallyPointPlugin;

impl Plugin for RallyPointPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            show_rally_point
                .before(place_overlays)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

#[derive(Component)]
struct Flag(Cell);

fn show_rally_point(
    mut commands: Commands,
    battle: Res<Battle>,
    open: Res<OpenTab>,
    layout: Res<ViewLayout>,
    view: Single<Entity, With<PixelView>>,
    flags: Query<(Entity, &Flag)>,
) {
    let building = open.0.rallying_building();
    let wanted = building.and_then(|building| battle.rally_point(building));
    let mut is_shown = false;
    for (entity, flag) in &flags {
        // The parts have a fixed size, so the flag is made anew when the scale changes.
        if Some(flag.0) == wanted && !layout.is_changed() {
            is_shown = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if let Some(cell) = wanted.filter(|_| !is_shown) {
        let foot = (Vec2::new(cell.x.into(), cell.y.into()) + 0.5) * pixels_per_cell();
        let corner = (foot - Vec2::new(0.0, FLAG_SIZE.y)).round();
        commands.spawn((
            Flag(cell),
            Overlay(Rect::from_corners(corner, corner + FLAG_SIZE)),
            flag(layout.units_per_pixel),
            ChildOf(*view),
        ));
    }
}

fn flag(units_per_pixel: f32) -> impl Bundle {
    let part = |width: f32, height: f32, colour| {
        (
            Node {
                width: px(width * units_per_pixel),
                height: px(height * units_per_pixel),
                ..default()
            },
            BackgroundColor(colour),
        )
    };
    (
        Node::default(),
        children![
            part(POLE_WIDTH, FLAG_SIZE.y, CHROME),
            part(FLAG_SIZE.x - POLE_WIDTH, CLOTH_HEIGHT, PHOSPHOR),
        ],
    )
}

#[cfg(test)]
mod tests {
    use sim::buildings::BuildingKind;
    use sim::map::Map;

    use super::*;
    use crate::battle::{BattlePlugin, advance_battle, rules_of_the_game};
    use crate::sidebar::Tab;

    #[test]
    fn flag_stands_at_the_rally_point_of_the_open_tab() {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<OpenTab>()
            .init_resource::<ViewLayout>()
            .add_systems(Update, (advance_battle, show_rally_point).chain());
        let world = app.world_mut();
        world.spawn(PixelView);
        let mut flags = |tab, rally_point: Option<(u16, u16)>| {
            world.resource_mut::<OpenTab>().0 = tab;
            if let Some(cell) = rally_point {
                let mut battle = world.resource_mut::<Battle>();
                battle.set_rally_point(BuildingKind::Kaserne, cell.into());
            }
            world.run_schedule(Update);
            let mut flags = world.query::<&Flag>();
            flags.iter(world).map(|flag| flag.0).collect::<Vec<_>>()
        };

        let (first, second) = (Cell { x: 30, y: 31 }, Cell { x: 12, y: 40 });
        assert!(flags(Tab::Infantry, None).is_empty());
        assert_eq!(flags(Tab::Infantry, Some((30, 31))), [first]);
        assert_eq!(flags(Tab::Infantry, None), [first]);
        assert_eq!(flags(Tab::Infantry, Some((12, 40))), [second]);
        assert!(flags(Tab::Vehicles, None).is_empty());
        assert!(flags(Tab::Buildings, None).is_empty());
        assert_eq!(flags(Tab::Infantry, None), [second]);
    }
}
