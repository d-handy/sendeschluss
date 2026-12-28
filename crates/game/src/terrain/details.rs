//! Stones, bushes, grass and reflector posts. They are only for show, so units pass through them.

use std::f32::consts::TAU;

use bevy::prelude::*;
use sim::map::{Cell, Map, Terrain};
use sim::units::UnitKind;

use super::canal::CanalOutline;
use super::mesh_builder::MeshBuilder;
use super::noise::cell_noise;
use super::roads::Roads;
use super::{TerrainMap, rock_share};
use crate::buildings::DisplayedBuilding;
use crate::pixel_view::PIXELS_PER_CELL;

// Shares of the ground cells
const STONES: f32 = 0.05;
const BUSHES: f32 = 0.07;
const TUFTS: f32 = 0.18;

/// Distance of stones and bushes from the roads in cells.
const ROAD_MARGIN: f32 = 0.7;
/// Wetness up to which the bank of the canal is free.
const DRY: f32 = 0.05;

const POST_SPACING: f32 = 4.0;
/// Distance of the posts from the asphalt in cells.
const POST_DISTANCE: f32 = 0.6;
const POST_HEIGHT: f32 = 0.55;

/// Details up to this distance in cells from a new building disappear. The largest bushes would reach into its walls.
const BUILDING_MARGIN: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Detail {
    Stone,
    Bush,
    Post,
}

/// All details of the map. They share one mesh, because hundreds of single ones would slow down the display.
#[derive(Component)]
pub struct Details(Vec<(Detail, Vec2)>);

impl Details {
    pub fn new(map: &Map, outline: &CanalOutline, roads: &Roads) -> Self {
        Self(place_details(map, outline, roads))
    }

    pub fn mesh(&self, map: &Map) -> Mesh {
        let mut mesh = MeshBuilder::new(map);
        add_details(&mut mesh, &self.0);
        mesh.build()
    }
}

/// Removes the details on which a new building stands. They would stick out of it.
pub fn clear_building_sites(
    map: Res<TerrainMap>,
    new_buildings: Query<&DisplayedBuilding, Added<DisplayedBuilding>>,
    details: Single<(&mut Details, &mut Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if new_buildings.is_empty() {
        return;
    }
    let (mut details, mut mesh) = details.into_inner();
    let count = details.0.len();
    for building in &new_buildings {
        let site = building.footprint().inflate(BUILDING_MARGIN);
        details.0.retain(|(_, place)| !site.contains(*place));
    }
    if details.0.len() < count {
        mesh.0 = meshes.add(details.mesh(&map.0));
    }
}

fn add_details(mesh: &mut MeshBuilder, details: &[(Detail, Vec2)]) {
    for &(detail, place) in details {
        let random = cell_noise(place.x as i32, place.y as i32, 26);
        match detail {
            Detail::Stone => {
                let grey = 0.42 + 0.10 * random;
                let colour = Color::srgb(grey * 1.04, grey, grey * 0.94);
                add_lump(mesh, place, 0.15 + 0.07 * random, 0.16, colour);
            }
            Detail::Bush => {
                let colour = Color::srgb(0.17, 0.25 + 0.06 * random, 0.14);
                let radius = 0.22 + 0.06 * random;
                add_lump(mesh, place, radius, 0.36, colour);
                let beside = Vec2::from_angle(random * TAU) * radius;
                add_lump(mesh, place + beside, 0.7 * radius, 0.24, colour);
            }
            Detail::Post => {
                let part = |height: f32| Vec3::new(place.x, height, place.y);
                mesh.cuboid(
                    part(POST_HEIGHT / 2.0),
                    Vec3::new(0.09, POST_HEIGHT, 0.09),
                    Color::srgb(0.75, 0.74, 0.70),
                );
                mesh.cuboid(
                    part(POST_HEIGHT * 0.75),
                    Vec3::new(0.11, 0.11, 0.11),
                    Color::srgb(0.12, 0.12, 0.13),
                );
            }
        }
    }
}

fn place_details(map: &Map, outline: &CanalOutline, roads: &Roads) -> Vec<(Detail, Vec2)> {
    let is_free = |point: Vec2| {
        let cell = point.floor().as_ivec2();
        let (Ok(x), Ok(y)) = (u16::try_from(cell.x), u16::try_from(cell.y)) else {
            return false;
        };
        map.terrain(x.into(), y.into()) == Some(Terrain::Ground)
            // Soldiers can cross all of the ground except for obstacles and buildings.
            && map.is_open_to(UnitKind::Wehrpflichtiger, Cell { x, y })
            && rock_share(map, point) == 0.0
            && outline.wetness(point) < DRY
    };
    let mut details = Vec::new();
    for y in 0..map.height() as i32 {
        for x in 0..map.width() as i32 {
            let detail = match cell_noise(x, y, 21) {
                random if random < STONES => Detail::Stone,
                random if random < STONES + BUSHES => Detail::Bush,
                _ => continue,
            };
            let in_cell = Vec2::new(cell_noise(x, y, 22), cell_noise(x, y, 23));
            let point = Vec2::new(x as f32, y as f32) + 0.2 + 0.6 * in_cell;
            if is_free(point) && roads.are_clear_of(point, ROAD_MARGIN) {
                details.push((detail, point));
            }
        }
    }
    let posts = roads.beside_motorways(POST_SPACING, POST_DISTANCE);
    details.extend(
        posts
            .into_iter()
            // Where a track joins the motorway, there is no post. Rounding must not remove the others.
            .filter(|point| is_free(*point) && roads.are_clear_of(*point, POST_DISTANCE - 0.05))
            .map(|point| (Detail::Post, point)),
    );
    details
}

/// Adds a low shape with five irregular sides and a flat top.
fn add_lump(mesh: &mut MeshBuilder, place: Vec2, radius: f32, height: f32, colour: Color) {
    const SIDES: usize = 5;
    let seed = (place * PIXELS_PER_CELL as f32).as_ivec2();
    let ring = |radius: f32, height: f32| -> [Vec3; SIDES] {
        std::array::from_fn(|i| {
            let random = cell_noise(seed.x + i as i32, seed.y, 27);
            let angle = (i as f32 + 0.5 * random) / SIDES as f32 * TAU;
            let point = place + Vec2::from_angle(angle) * radius * (0.8 + 0.4 * random);
            Vec3::new(point.x, height, point.y)
        })
    };
    let (foot, top) = (ring(radius, 0.0), ring(radius * 0.55, height));
    for i in 0..SIDES {
        let next = (i + 1) % SIDES;
        let outwards = (foot[i] + foot[next]) / 2.0 - Vec3::new(place.x, 0.0, place.y);
        mesh.quad([foot[i], foot[next], top[next], top[i]], outwards, colour);
    }
    mesh.polygon(&top, Vec3::Y, colour);
}

/// Whether a blade of a grass tuft covers this point of the ground.
pub fn is_blade(point: Vec2) -> bool {
    let (x, y) = (point.x as i32, point.y as i32);
    if cell_noise(x, y, 28) >= TUFTS {
        return false;
    }
    let in_cell = point.fract();
    (0..6).any(|blade| {
        let random = |seed| cell_noise(x * 8 + blade, y, seed);
        // In the middle of the cell, because a blade must not reach into the next one.
        let foot = Vec2::new(0.35 + 0.3 * random(24), 0.5 + 0.2 * random(25));
        let to_right = in_cell.x - foot.x;
        let upwards = foot.y - in_cell.y;
        (0.0..1.0 / PIXELS_PER_CELL as f32).contains(&to_right) && (0.0..0.16).contains(&upwards)
    })
}

#[cfg(test)]
mod tests {
    use sim::buildings::BuildingKind;
    use sim::units::Side;

    use super::*;
    use crate::buildings::building_at;

    #[test]
    fn details_of_the_first_map_keep_roads_canal_and_rock_free() {
        let map = Map::from_ron(include_str!("../../../../assets/maps/manoever.ron")).unwrap();
        let roads = Roads::new(&map);
        let details = place_details(&map, &CanalOutline::new(&map), &roads);

        for kind in [Detail::Stone, Detail::Bush, Detail::Post] {
            assert!(
                details.iter().any(|(detail, _)| *detail == kind),
                "{kind:?}"
            );
        }
        for (detail, place) in details {
            let terrain = map.terrain(place.x as usize, place.y as usize);
            assert_eq!(terrain, Some(Terrain::Ground), "{detail:?} at {place}");
            assert!(roads.are_clear_of(place, 0.5), "{detail:?} at {place}");
            let is_on_prop = map
                .props()
                .iter()
                .flat_map(|prop| prop.cells())
                .any(|cell| Vec2::new(cell.x.into(), cell.y.into()) == place.floor());
            assert!(!is_on_prop, "{detail:?} at {place}");
        }
    }

    #[test]
    fn details_keep_buildings_free() {
        let row = format!("{:?},", ".".repeat(20)).repeat(20);
        let details = |buildings: &str| {
            let map = Map::from_ron(&format!("(terrain: [{row}], buildings: [{buildings}])"));
            let map = map.unwrap();
            place_details(&map, &CanalOutline::new(&map), &Roads::new(&map))
        };
        let in_the_west = |details: &[(Detail, Vec2)]| {
            let places = details.iter().map(|(_, place)| place);
            places.filter(|place| place.x < 5.0).count()
        };
        assert!(in_the_west(&details("")) > 0);

        let buildings: String = (0..20)
            .step_by(2)
            .map(|y| format!("(side: Blue, building: Kaserne, cell: (0, {y})),"))
            .collect();
        assert_eq!(in_the_west(&details(&buildings)), 0);
    }

    #[test]
    fn new_buildings_clear_their_site() {
        let row = format!("{:?},", ".".repeat(20)).repeat(20);
        let map = Map::from_ron(&format!("(terrain: [{row}])")).unwrap();
        let details = Details::new(&map, &CanalOutline::new(&map), &Roads::new(&map));
        let before = details.0.clone();

        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .insert_resource(TerrainMap(map))
            .add_systems(Update, clear_building_sites);
        let world = app.world_mut();
        let entity = world.spawn((details, Mesh3d::default())).id();
        world.run_schedule(Update);
        assert_eq!(world.get::<Details>(entity).unwrap().0, before);
        assert_eq!(world.resource::<Assets<Mesh>>().len(), 0);

        // Covers the cells (4, 5) to (8, 7).
        let kommandantur = BuildingKind::Kommandantur;
        world.spawn(building_at(0, Side::Blue, kommandantur, (4, 5)));
        world.run_schedule(Update);
        let site = Rect::new(3.75, 4.75, 9.25, 8.25);
        let (covered, free): (Vec<_>, Vec<_>) = before
            .into_iter()
            .partition(|(_, place)| site.contains(*place));
        assert!(!covered.is_empty());
        assert_eq!(world.get::<Details>(entity).unwrap().0, free);
        let mesh = world.get::<Mesh3d>(entity).unwrap();
        assert!(world.resource::<Assets<Mesh>>().contains(&mesh.0));
    }

    #[test]
    fn lump_stands_on_the_ground_around_its_place() {
        let map = Map::from_ron(r#"(terrain: ["..", ".."])"#).unwrap();
        let mut mesh = MeshBuilder::new(&map);
        let place = Vec2::new(1.0, 1.0);
        add_lump(&mut mesh, place, 0.2, 0.3, Color::WHITE);

        for (position, normal) in mesh.positions().iter().zip(mesh.normals()) {
            assert!(position.xz().distance(place) <= 0.25, "{position}");
            assert!((0.0..=0.3).contains(&position.y), "{position}");
            // The camera sees every side from above or from the south, never from below.
            assert!(normal.y > 0.0, "{normal}");
        }
    }
}
