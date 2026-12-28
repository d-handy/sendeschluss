//! Health bars above selected units and everything that is damaged.

use bevy::prelude::*;
use sim::simulation::Target;

use crate::battle::Battle;
use crate::main_menu::{AMBER, PHOSPHOR, RED, Screen};
use crate::overlay::{Overlay, place_overlays};
use crate::pixel_view::{PixelView, ViewLayout};
use crate::selection::{Frames, Selection, select_units};
use crate::units::place_units;

const BACKGROUND: Color = Color::srgb_u8(0x08, 0x0B, 0x11);
/// Height in pixels, including an edge of one pixel around the bar.
const HEIGHT: f32 = 4.0;
/// Space between the bar and the frame below it in pixels.
const GAP: f32 = 2.0;

pub struct HealthBarsPlugin;

impl Plugin for HealthBarsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            show_health_bars
                .after(place_units)
                .after(select_units)
                .before(place_overlays)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

/// A bar is made anew when the health changes.
#[derive(Component, Clone, Copy, PartialEq)]
struct HealthBar {
    owner: Target,
    health: u32,
}

fn show_health_bars(
    mut commands: Commands,
    battle: Res<Battle>,
    selection: Res<Selection>,
    layout: Res<ViewLayout>,
    view: Single<Entity, With<PixelView>>,
    frames: Frames,
    mut bars: Query<(Entity, &HealthBar, &mut Overlay)>,
) {
    let mut missing = Vec::new();
    let units = battle.units().iter().map(|unit| {
        let is_selected = selection.units.contains(&unit.id);
        let owner = Target::Unit(unit.id);
        (owner, unit.health, battle.full_health(unit), is_selected)
    });
    let buildings = battle.buildings().iter().map(|building| {
        let full_health = battle.full_building_health(building);
        let owner = Target::Building(building.id);
        (owner, building.health, full_health, false)
    });
    for (owner, health, full_health, is_selected) in units.chain(buildings) {
        if health == full_health && !is_selected {
            continue;
        }
        let Some(frame) = frames.of(owner) else {
            continue;
        };
        let bottom = frame.min.y - GAP;
        let area = Rect::new(frame.min.x, bottom - HEIGHT, frame.max.x, bottom);
        let bar = HealthBar { owner, health };
        missing.push((bar, full_health, area));
    }

    for (entity, bar, mut overlay) in &mut bars {
        let index = missing.iter().position(|(wanted, ..)| wanted == bar);
        // The bars have a fixed size, so they are made anew when the scale changes.
        if let Some(index) = index.filter(|_| !layout.is_changed()) {
            overlay.0 = missing.swap_remove(index).2;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (bar, full_health, area) in missing {
        let share = bar.health as f32 / full_health as f32;
        let pixel = layout.units_per_pixel;
        commands.spawn((
            bar,
            Overlay(area),
            Node::default(),
            BackgroundColor(BACKGROUND),
            ChildOf(*view),
            children![(
                Node {
                    position_type: PositionType::Absolute,
                    left: px(pixel),
                    top: px(pixel),
                    width: px(filled_pixels(share, area.width() - 2.0) * pixel),
                    height: px((HEIGHT - 2.0) * pixel),
                    ..default()
                },
                BackgroundColor(colour_of(share)),
            )],
        ));
    }
}

/// Rounded up, so that the bar of a living unit is never empty.
fn filled_pixels(share: f32, width: f32) -> f32 {
    (share * width).ceil()
}

/// The colours of `docs/design/interface.md`.
pub fn colour_of(share: f32) -> Color {
    if share > 0.5 {
        PHOSPHOR
    } else if share >= 0.25 {
        AMBER
    } else {
        RED
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use sim::buildings::{BuildingId, BuildingKind};
    use sim::map::Map;
    use sim::simulation::UnitId;
    use sim::units::{Side, UnitKind};

    use super::*;
    use crate::battle::{BattlePlugin, advance_battle, rules_of_the_game};
    use crate::buildings::building_at;
    use crate::units::DisplayedUnit;

    fn app(map: &str) -> App {
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<Selection>()
            .init_resource::<ViewLayout>()
            .add_systems(Update, show_health_bars);
        app.world_mut().spawn(PixelView);
        app
    }

    /// Runs one picture and returns what has a bar.
    fn owners_of_bars(world: &mut World) -> Vec<Target> {
        world.run_schedule(Update);
        let mut bars = world.query::<&HealthBar>();
        bars.iter(world).map(|bar| bar.owner).collect()
    }

    #[test]
    fn colour_and_length_show_the_health() {
        for (health, colour, pixels) in [
            (600.0, PHOSPHOR, 60.0),
            (301.0, PHOSPHOR, 31.0),
            (300.0, AMBER, 30.0),
            (150.0, AMBER, 15.0),
            (149.0, RED, 15.0),
            (1.0, RED, 1.0),
        ] {
            let share = health / 600.0;
            assert_eq!(colour_of(share), colour, "{health}");
            assert_eq!(filled_pixels(share, 60.0), pixels, "{health}");
        }
    }

    #[test]
    fn undamaged_units_have_a_bar_only_while_they_are_selected() {
        let mut app = app(include_str!("../../../assets/maps/manoever.ron"));
        let world = app.world_mut();
        for id in [0, 1] {
            let unit = DisplayedUnit {
                id: UnitId(id),
                side: Side::Blue,
                kind: UnitKind::Hamster,
            };
            world.spawn((unit, Transform::default()));
        }

        for selected in [vec![], vec![UnitId(1)], vec![]] {
            world
                .resource_mut::<Selection>()
                .units
                .clone_from(&selected);
            let selected: Vec<_> = selected.into_iter().map(Target::Unit).collect();
            assert_eq!(owners_of_bars(world), selected);
        }
    }

    #[test]
    fn only_damaged_buildings_have_a_bar() {
        let row = format!("{:?},", ".".repeat(20)).repeat(10);
        let mut app = app(&format!(
            "(
                terrain: [{row}],
                units: [(side: Blue, unit: Spitzmaus, cell: (3, 4))],
                buildings: [
                    (side: Red, building: Reaktor, cell: (6, 3)),
                    (side: Blue, building: Reaktor, cell: (15, 3)),
                ],
            )"
        ));
        let world = app.world_mut();
        for (id, side, x) in [(0, Side::Red, 6), (1, Side::Blue, 15)] {
            world.spawn(building_at(id, side, BuildingKind::Reaktor, (x, 3)));
        }
        assert!(owners_of_bars(world).is_empty());

        // Two seconds. The unit fires without an order.
        for _ in 0..40 {
            world.run_system_once(advance_battle).unwrap();
        }
        assert_eq!(owners_of_bars(world), [Target::Building(BuildingId(0))]);
    }
}
