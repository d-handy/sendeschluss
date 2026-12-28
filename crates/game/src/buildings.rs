//! Shows the buildings of the simulation.

use bevy::prelude::*;
use sim::buildings::{Building, BuildingId, BuildingKind};
use sim::map::Cell;
use sim::units::Side;

use crate::battle::{Battle, advance_battle};
use crate::camera::pixels_per_cell;
use crate::main_menu::Screen;
use crate::units::TeamColour;

/// Distance of most walls from the edge of the covered cells. Shots end there.
const WALL_DISTANCE: f32 = 0.3;
/// Height at which shots hit the walls, in cells.
const HIT_HEIGHT: f32 = 0.5;

pub struct BuildingsPlugin;

impl Plugin for BuildingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_buildings).add_systems(
            FixedUpdate,
            (spawn_buildings, follow_buildings)
                .after(advance_battle)
                .run_if(in_state(Screen::Battle)),
        );
    }
}

#[derive(Component, Clone, Copy)]
pub struct DisplayedBuilding {
    pub id: BuildingId,
    pub side: Side,
    kind: BuildingKind,
    /// The north-western cell.
    pub cell: Cell,
}

/// Marks a building that the simulation has removed. Nobody can attack it any more.
#[derive(Component, Default)]
pub struct Collapsing {
    /// Seconds since then
    pub seconds: f32,
    /// Number of explosions so far
    pub explosions: u32,
}

impl DisplayedBuilding {
    fn new(building: &Building) -> Self {
        Self {
            id: building.id,
            side: building.side,
            kind: building.kind,
            cell: building.cell,
        }
    }

    /// The covered cells on the ground. The models have their origin in the centre.
    pub fn footprint(&self) -> Rect {
        let (width, height) = self.kind.size();
        let corner = Vec2::new(self.cell.x.into(), self.cell.y.into());
        Rect::from_corners(corner, corner + Vec2::new(width.into(), height.into()))
    }

    /// Area that the building covers on the screen, in pixels of the map.
    pub fn frame(&self) -> Rect {
        // By how much the main body of the model appears above its cells. Masts and chimneys do not count.
        let rise = match self.kind {
            BuildingKind::Kommandantur => 48.0,
            BuildingKind::Raffinerie => 32.0,
            BuildingKind::Kaserne => 26.0,
            BuildingKind::Reaktor | BuildingKind::Instandsetzungswerk => 22.0,
        };
        let footprint = self.footprint();
        let corner = (footprint.min * pixels_per_cell()).round();
        Rect::from_corners(
            corner - Vec2::new(0.0, rise),
            (footprint.max * pixels_per_cell()).round(),
        )
    }

    /// Point of the walls that is closest to a weapon outside.
    pub fn hit_point(&self, muzzle: Vec3) -> Vec3 {
        let walls = self.footprint().inflate(-WALL_DISTANCE);
        let point = muzzle.xz().clamp(walls.min, walls.max);
        Vec3::new(point.x, HIT_HEIGHT, point.y)
    }
}

fn model_path(kind: BuildingKind) -> &'static str {
    match kind {
        BuildingKind::Kommandantur => "models/buildings/kommandantur.glb",
        BuildingKind::Reaktor => "models/buildings/reaktor.glb",
        BuildingKind::Raffinerie => "models/buildings/raffinerie.glb",
        BuildingKind::Kaserne => "models/buildings/kaserne.glb",
        BuildingKind::Instandsetzungswerk => "models/buildings/instandsetzungswerk.glb",
    }
}

/// Shows the buildings of the map and those that a side has placed since the last step.
fn spawn_buildings(
    mut commands: Commands,
    battle: Res<Battle>,
    assets: Res<AssetServer>,
    displayed: Query<&DisplayedBuilding>,
) {
    for building in battle.buildings() {
        if displayed.iter().any(|shown| shown.id == building.id) {
            continue;
        }
        let model = GltfAssetLabel::Scene(0).from_asset(model_path(building.kind));
        let displayed = DisplayedBuilding::new(building);
        let centre = displayed.footprint().center();
        commands.spawn((
            displayed,
            TeamColour(building.side),
            WorldAssetRoot(assets.load(model)),
            Transform::from_xyz(centre.x, 0.0, centre.y),
        ));
    }
}

/// Marks the destroyed buildings.
fn follow_buildings(
    mut commands: Commands,
    battle: Res<Battle>,
    displayed: Query<(Entity, &DisplayedBuilding), Without<Collapsing>>,
) {
    for (entity, shown) in &displayed {
        let mut standing = battle.buildings().iter();
        if !standing.any(|building| building.id == shown.id) {
            commands.entity(entity).insert(Collapsing::default());
        }
    }
}

/// A building for tests, with its north-western cell.
#[cfg(test)]
pub fn building_at(id: u32, side: Side, kind: BuildingKind, cell: (u16, u16)) -> DisplayedBuilding {
    DisplayedBuilding {
        id: BuildingId(id),
        side,
        kind,
        cell: cell.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use sim::map::Map;

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};
    use crate::units::TEAM_MATERIAL;

    const KINDS: [BuildingKind; 5] = [
        BuildingKind::Kommandantur,
        BuildingKind::Reaktor,
        BuildingKind::Raffinerie,
        BuildingKind::Kaserne,
        BuildingKind::Instandsetzungswerk,
    ];

    /// The binary model file as text. Its description is JSON.
    fn model(kind: BuildingKind) -> String {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let bytes = fs::read(assets.join(model_path(kind))).unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The points that a model lists under `key`, which is `min` or `max`, for each of its surfaces.
    fn corners(model: &str, key: &str) -> Vec<Vec3> {
        model
            .split(&format!("\"{key}\":["))
            .skip(1)
            .map(|rest| {
                let (numbers, _) = rest.split_once(']').unwrap();
                let numbers: Vec<f32> = numbers.split(',').map(|n| n.parse().unwrap()).collect();
                Vec3::from_slice(&numbers)
            })
            .collect()
    }

    #[test]
    fn every_building_type_has_a_model_with_a_team_material() {
        for kind in KINDS {
            let name = format!("\"name\":\"{TEAM_MATERIAL}\"");
            assert!(model(kind).contains(&name), "{kind:?}");
        }
    }

    #[test]
    fn models_cover_their_cells_and_nothing_beyond() {
        const TOLERANCE: f32 = 1e-4;
        for kind in KINDS {
            let model = model(kind);
            // Otherwise the corners would not count from the origin of the model.
            assert!(!model.contains("\"translation\""), "{kind:?}");
            let lowest = corners(&model, "min").into_iter().reduce(Vec3::min);
            let highest = corners(&model, "max").into_iter().reduce(Vec3::max);
            let (lowest, highest) = (lowest.unwrap(), highest.unwrap());

            let (width, height) = kind.size();
            let half = Vec2::new(width.into(), height.into()) / 2.0;
            assert!(lowest.xz().distance(-half) < TOLERANCE, "{kind:?}");
            assert!(highest.xz().distance(half) < TOLERANCE, "{kind:?}");
            assert!(lowest.y.abs() < TOLERANCE, "{kind:?}");
        }
    }

    #[test]
    fn frame_covers_the_cells_and_the_building_above_them() {
        let refinery = building_at(0, Side::Blue, BuildingKind::Raffinerie, (10, 20));
        assert_eq!(refinery.footprint(), Rect::new(10.0, 20.0, 14.0, 23.0));
        let frame = refinery.frame();
        let south_east = (Vec2::new(14.0, 23.0) * pixels_per_cell()).round();
        assert_eq!(frame.max, south_east);
        assert_eq!(frame.min.x, 320.0);
        assert!(frame.min.y < 20.0 * pixels_per_cell().y - 20.0, "{frame:?}");
    }

    #[test]
    fn shots_hit_the_closest_wall() {
        let refinery = building_at(0, Side::Blue, BuildingKind::Raffinerie, (10, 20));
        for (muzzle, hit) in [
            ((5.0, 21.0), (10.3, 21.0)),
            ((12.0, 30.0), (12.0, 22.7)),
            ((20.0, 10.0), (13.7, 20.3)),
        ] {
            let point = refinery.hit_point(Vec3::new(muzzle.0, 0.8, muzzle.1));
            let expected = Vec3::new(hit.0, HIT_HEIGHT, hit.1);
            assert!(point.distance(expected) < 1e-4, "{point}");
        }
    }

    #[test]
    fn spawns_only_buildings_that_are_not_displayed_yet() {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<WorldAsset>()
            .add_plugins(BattlePlugin { map, rules })
            .add_systems(Update, spawn_buildings);
        let world = app.world_mut();
        // The first building of the map. The others are missing, as if a side had just placed them.
        world.spawn(building_at(
            0,
            Side::Blue,
            BuildingKind::Raffinerie,
            (1, 25),
        ));
        for _ in 0..2 {
            world.run_schedule(Update);
        }

        let mut shown: Vec<_> = world
            .query::<&DisplayedBuilding>()
            .iter(world)
            .map(|building| building.id.0)
            .collect();
        shown.sort_unstable();
        let count = world.resource::<Battle>().buildings().len() as u32;
        assert_eq!(shown, (0..count).collect::<Vec<_>>());
    }

    #[test]
    fn marks_buildings_that_the_simulation_no_longer_has() {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .add_systems(Update, follow_buildings);
        let world = app.world_mut();
        let [standing, destroyed] = [0, 99].map(|id| {
            let building = building_at(id, Side::Blue, BuildingKind::Raffinerie, (1, 25));
            world.spawn(building).id()
        });
        world.run_schedule(Update);

        assert!(!world.entity(standing).contains::<Collapsing>());
        assert!(world.entity(destroyed).contains::<Collapsing>());
    }
}
