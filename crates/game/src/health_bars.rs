//! Health bars above damaged and selected units.

use bevy::prelude::*;
use sim::simulation::UnitId;

use crate::battle::Battle;
use crate::main_menu::{AMBER, PHOSPHOR, RED, Screen};
use crate::overlay::{Overlay, place_overlays};
use crate::pixel_view::{PixelView, ViewLayout};
use crate::selection::{Selection, foot_of, frame_of, select_units};
use crate::units::{DisplayedUnit, place_units};

const BACKGROUND: Color = Color::srgb_u8(0x08, 0x0B, 0x11);
/// Height in pixels, including an edge of one pixel around the bar.
const HEIGHT: f32 = 4.0;
/// Space between the bar and the frame of the unit in pixels.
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

/// A bar is made anew when the health of its unit changes.
#[derive(Component, Clone, Copy, PartialEq)]
struct HealthBar {
    unit: UnitId,
    health: u32,
}

fn show_health_bars(
    mut commands: Commands,
    battle: Res<Battle>,
    selection: Res<Selection>,
    layout: Res<ViewLayout>,
    view: Single<Entity, With<PixelView>>,
    displayed: Query<(&DisplayedUnit, &Transform)>,
    mut bars: Query<(Entity, &HealthBar, &mut Overlay)>,
) {
    let mut missing = Vec::new();
    for unit in battle.units() {
        let full_health = battle.full_health(unit);
        if unit.health == full_health && !selection.units.contains(&unit.id) {
            continue;
        }
        let Some((_, transform)) = displayed.iter().find(|(shown, _)| shown.id == unit.id) else {
            continue;
        };
        let frame = frame_of(unit.kind, foot_of(transform));
        let bottom = frame.min.y - GAP;
        let area = Rect::new(frame.min.x, bottom - HEIGHT, frame.max.x, bottom);
        let bar = HealthBar {
            unit: unit.id,
            health: unit.health,
        };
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
fn colour_of(share: f32) -> Color {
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
    use sim::map::Map;
    use sim::units::{Side, UnitKind, UnitRules};

    use super::*;
    use crate::battle::BattlePlugin;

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
        let map = Map::from_ron(include_str!("../../../assets/maps/manoever.ron")).unwrap();
        let rules = UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<Selection>()
            .init_resource::<ViewLayout>()
            .add_systems(Update, show_health_bars);
        let world = app.world_mut();
        world.spawn(PixelView);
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
            world.run_schedule(Update);
            let mut bars = world.query::<&HealthBar>();
            let shown: Vec<_> = bars.iter(world).map(|bar| bar.unit).collect();
            assert_eq!(shown, selected);
        }
    }
}
