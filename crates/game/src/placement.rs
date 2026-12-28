//! Marks where the player can place a building that is ready.

use bevy::prelude::*;
use sim::map::Cell;

use crate::battle::Battle;
use crate::camera::pixels_per_cell;
use crate::main_menu::{PHOSPHOR, RED, Screen};
use crate::orders::{ClickMode, give_orders};
use crate::overlay::{Overlay, place_overlays};
use crate::pixel_view::PixelView;
use crate::selection::MapCursor;

pub struct PlacementPlugin;

impl Plugin for PlacementPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            mark_cells
                .after(give_orders)
                .before(place_overlays)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct MarkedCell {
    cell: Cell,
    mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    /// The player can build here.
    Buildable,
    /// Like [`Mark::Buildable`], and the building under the cursor would cover this cell.
    Allowed,
    /// The building under the cursor would cover this cell, but the player cannot build here.
    Blocked,
}

impl Mark {
    fn colour(self) -> Color {
        match self {
            Self::Buildable => PHOSPHOR.with_alpha(0.12),
            Self::Allowed => PHOSPHOR.with_alpha(0.45),
            Self::Blocked => RED.with_alpha(0.5),
        }
    }
}

fn mark_cells(
    mut commands: Commands,
    battle: Res<Battle>,
    mode: Res<ClickMode>,
    cursor: MapCursor,
    view: Single<Entity, With<PixelView>>,
    marked: Query<(Entity, &MarkedCell)>,
    mut buildable: Local<Vec<Cell>>,
) {
    let mut missing = Vec::new();
    if let ClickMode::Place(building) = *mode {
        // Units can move onto the cells or away from them in every step of the simulation.
        if battle.is_changed() || mode.is_changed() {
            *buildable = battle.buildable_cells();
        }
        let site = cursor.uncovered_position().and_then(|place| {
            // The middle of the pixel, like for the click.
            battle.site_at(building, (place + 0.5) / pixels_per_cell())
        });
        if let Some((corner, site)) = site {
            let (width, height) = building.size();
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                let cell = Cell {
                    x: corner.x + x,
                    y: corner.y + y,
                };
                let mark = if site.blocked.contains(&cell) {
                    Mark::Blocked
                } else {
                    Mark::Allowed
                };
                missing.push(MarkedCell { cell, mark });
            }
        }
        let covered = missing.len();
        for &cell in &*buildable {
            if missing[..covered].iter().all(|marked| marked.cell != cell) {
                let mark = Mark::Buildable;
                missing.push(MarkedCell { cell, mark });
            }
        }
    }

    for (entity, shown) in &marked {
        if let Some(index) = missing.iter().position(|wanted| wanted == shown) {
            missing.swap_remove(index);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for cell in missing {
        commands.spawn((
            cell,
            Overlay(area_of(cell.cell)),
            Node::default(),
            BackgroundColor(cell.mark.colour()),
            // Below the frames and health bars
            ZIndex(-1),
            ChildOf(*view),
        ));
    }
}

/// Area of a cell in pixels of the map. One pixel stays free, so that the cells form a grid.
fn area_of(cell: Cell) -> Rect {
    let corner = Vec2::new(cell.x.into(), cell.y.into());
    Rect::from_corners(
        (corner * pixels_per_cell()).round(),
        ((corner + 1.0) * pixels_per_cell()).round() - 1.0,
    )
}

#[cfg(test)]
mod tests {
    use bevy::window::PrimaryWindow;
    use sim::buildings::BuildingKind;
    use sim::map::Map;

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};
    use crate::camera::WorldCamera;
    use crate::pixel_view::ViewLayout;

    /// The Kommandantur covers the cells (34, 46) to (38, 48), and a soldier stands on (31, 47).
    fn app() -> App {
        let row = ".".repeat(64);
        let map = Map::from_ron(&format!(
            "(
                terrain: {:?},
                units: [(side: Blue, unit: Wehrpflichtiger, cell: (31, 47))],
                buildings: [(side: Blue, building: Kommandantur, cell: (34, 46))],
            )",
            vec![row; 64]
        ))
        .unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<ViewLayout>()
            .init_resource::<ClickMode>()
            .add_systems(Update, mark_cells);
        let world = app.world_mut();
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn(WorldCamera::at_start());
        world.spawn(PixelView);
        app
    }

    /// The marked cells while the cursor points at this place of the map, in cells.
    fn marks(app: &mut App, mode: ClickMode, place: Vec2) -> Vec<MarkedCell> {
        let world = app.world_mut();
        world.insert_resource(mode);
        let corner = WorldCamera::at_start().corner_pixel().as_vec2();
        let cursor = place * pixels_per_cell() - corner;
        let mut windows = world.query::<&mut Window>();
        let mut window = windows.single_mut(world).unwrap();
        window.set_physical_cursor_position(Some(cursor.as_dvec2()));
        world.run_schedule(Update);
        let mut marked = world.query::<&MarkedCell>();
        marked.iter(world).copied().collect()
    }

    fn cells_with(marks: &[MarkedCell], mark: Mark) -> Vec<(u16, u16)> {
        let marks = marks.iter().filter(|marked| marked.mark == mark);
        let mut cells: Vec<_> = marks.map(|marked| (marked.cell.x, marked.cell.y)).collect();
        cells.sort_unstable();
        cells
    }

    const PLACE_REAKTOR: ClickMode = ClickMode::Place(BuildingKind::Reaktor);

    #[test]
    fn colours_show_which_cells_block_the_building() {
        let mut app = app();
        let beside_the_soldier = marks(&mut app, PLACE_REAKTOR, Vec2::new(31.5, 47.5));
        assert_eq!(cells_with(&beside_the_soldier, Mark::Blocked), [(31, 47)]);
        assert_eq!(cells_with(&beside_the_soldier, Mark::Allowed).len(), 8);

        let north = marks(&mut app, PLACE_REAKTOR, Vec2::new(36.5, 43.5));
        assert!(cells_with(&north, Mark::Blocked).is_empty());
        assert_eq!(cells_with(&north, Mark::Allowed).len(), 9);

        // All cells are free, but the western ones are too far away from the base.
        let at_the_edge = marks(&mut app, PLACE_REAKTOR, Vec2::new(28.5, 47.5));
        let too_far = [(27, 46), (27, 47), (27, 48)];
        assert_eq!(cells_with(&at_the_edge, Mark::Blocked), too_far);
        assert_eq!(cells_with(&at_the_edge, Mark::Allowed).len(), 6);
    }

    #[test]
    fn buildable_cells_are_marked_only_while_placing() {
        let mut app = app();
        let place = Vec2::new(24.5, 47.5);
        let placing = marks(&mut app, PLACE_REAKTOR, place);
        let buildable = cells_with(&placing, Mark::Buildable);
        assert!(buildable.contains(&(28, 47)));
        // The soldier, the gap beside the building and a cell out of reach
        for cell in [(31, 47), (33, 47), (27, 47)] {
            assert!(!buildable.contains(&cell), "{cell:?}");
        }
        for mode in [
            ClickMode::Select,
            ClickMode::SetRallyPoint(BuildingKind::Kaserne),
        ] {
            assert!(marks(&mut app, mode, place).is_empty());
        }
    }
}
