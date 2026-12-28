//! Shows the whole map in the sidebar: terrain, Flimmer, buildings, units and the visible part. A click moves the
//! camera.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;
use sim::buildings::Building;
use sim::map::{Map, RoadKind, Terrain};
use sim::simulation::Unit;
use sim::units::Side;

use crate::battle::{Battle, advance_battle};
use crate::camera::{CameraLimits, WorldCamera, move_camera};
use crate::main_menu::{BLUE, CHROME, FLIMMER, RED, Screen, TEXT};
use crate::overlay::place_overlays;
use crate::terrain::roads::Roads;

/// Width and height with the border, in pixels of the design.
const SIZE: f32 = 304.0;
const BORDER: f32 = 2.0;
/// Width and height of the picture. One pixel of it is one pixel of the design.
const PICTURE_SIZE: u32 = (SIZE - 2.0 * BORDER) as u32;

// Sides of the squares for units in pixels of the picture
const VEHICLE_SIZE: f32 = 5.0;
const SOLDIER_SIZE: f32 = 3.0;

// Dark, so that the units stand out
const OUTSIDE: Color = Color::srgb_u8(0x05, 0x07, 0x0A);
const GROUND: Color = Color::srgb_u8(0x10, 0x20, 0x18);
const WOOD: Color = Color::srgb_u8(0x1E, 0x40, 0x28);
const ROCK: Color = Color::srgb_u8(0x55, 0x5A, 0x60);
const WATER: Color = Color::srgb_u8(0x1C, 0x4A, 0x66);
const MOTORWAY: Color = Color::srgb_u8(0x36, 0x3D, 0x47);
const TRACK: Color = Color::srgb_u8(0x30, 0x30, 0x24);

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, paint_terrain)
            .add_systems(
                FixedUpdate,
                paint_battle
                    .after(advance_battle)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(
                Update,
                (steer_camera, frame_visible_area)
                    .chain()
                    .after(move_camera)
                    // Otherwise the overlays would lag behind the map by one picture.
                    .before(place_overlays)
                    .run_if(in_state(Screen::Battle)),
            );
    }
}

#[derive(Resource)]
pub struct Minimap {
    picture: Handle<Image>,
    /// The picture without everything that changes during the battle.
    terrain: Canvas,
}

/// The node that shows the painted picture.
#[derive(Component)]
struct Picture;

/// Marks the part of the map that the player sees.
#[derive(Component)]
struct VisibleArea;

pub fn minimap(minimap: &Minimap) -> impl Bundle {
    (
        Node {
            width: px(SIZE),
            height: px(SIZE),
            flex_shrink: 0.0,
            border: UiRect::all(px(BORDER)),
            border_radius: BorderRadius::all(px(4)),
            align_self: AlignSelf::Center,
            ..default()
        },
        BorderColor::all(CHROME),
        children![(
            Picture,
            ImageNode::new(minimap.picture.clone()),
            Node {
                width: px(PICTURE_SIZE),
                height: px(PICTURE_SIZE),
                ..default()
            },
            children![(
                VisibleArea,
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect::all(px(2)),
                    ..default()
                },
                BorderColor::all(TEXT),
            )],
        )],
    )
}

/// The picture while it is painted. A map that is not square lies in its middle.
#[derive(Clone)]
struct Canvas {
    /// Red, green, blue and opacity of each pixel, row by row
    data: Vec<u8>,
    pixels_per_cell: f32,
    /// Corner of the map in the picture.
    corner: Vec2,
}

impl Canvas {
    fn new(map: &Map) -> Self {
        let map_size = Vec2::new(map.width() as f32, map.height() as f32);
        let picture_size = PICTURE_SIZE as f32;
        let pixels_per_cell = picture_size / map_size.max_element();
        let pixels = (PICTURE_SIZE * PICTURE_SIZE) as usize;
        Self {
            data: OUTSIDE.to_srgba().to_u8_array().repeat(pixels),
            pixels_per_cell,
            corner: (picture_size - map_size * pixels_per_cell) / 2.0,
        }
    }

    /// Place in the picture of a point on the map, which is in cells.
    fn pixel_of(&self, point: Vec2) -> Vec2 {
        self.corner + point * self.pixels_per_cell
    }

    /// Point of the map in cells at this place in the picture. It can lie outside the map.
    fn point_at(&self, pixel: Vec2) -> Vec2 {
        (pixel - self.corner) / self.pixels_per_cell
    }

    fn set(&mut self, column: u32, row: u32, colour: Color) {
        let start = ((row * PICTURE_SIZE + column) * 4) as usize;
        self.data[start..start + 4].copy_from_slice(&colour.to_srgba().to_u8_array());
    }

    /// Fills an area of the picture. Parts of it can lie outside.
    fn fill(&mut self, area: Rect, colour: Color) {
        // Negative numbers become 0.
        let (min, max) = (area.min.round().as_uvec2(), area.max.round().as_uvec2());
        for row in min.y..max.y.min(PICTURE_SIZE) {
            for column in min.x..max.x.min(PICTURE_SIZE) {
                self.set(column, row, colour);
            }
        }
    }

    /// Fills an area of the map, which is in cells.
    fn fill_cells(&mut self, area: Rect, colour: Color) {
        let area = Rect::from_corners(self.pixel_of(area.min), self.pixel_of(area.max));
        self.fill(area, colour);
    }

    fn add_terrain(&mut self, map: &Map) {
        let roads = Roads::new(map);
        for row in 0..PICTURE_SIZE {
            for column in 0..PICTURE_SIZE {
                let point = self.point_at(Vec2::new(column as f32, row as f32) + 0.5);
                if point.min_element() < 0.0 {
                    continue;
                }
                let Some(terrain) = map.terrain(point.x as usize, point.y as usize) else {
                    continue;
                };
                let colour = match (terrain, roads.kind_at(point)) {
                    (Terrain::Water, _) => WATER,
                    (Terrain::Rock, _) => ROCK,
                    (Terrain::Wood, _) => WOOD,
                    (Terrain::Bridge, _) | (_, Some(RoadKind::Motorway)) => MOTORWAY,
                    (_, Some(RoadKind::Track)) => TRACK,
                    (Terrain::Ground | Terrain::Flimmer, None) => GROUND,
                };
                self.set(column, row, colour);
            }
        }
    }

    fn add_flimmer(&mut self, battle: &Battle) {
        for (index, field) in battle.flimmer().iter().enumerate() {
            let corner = Vec2::new(field.cell.x.into(), field.cell.y.into());
            let colour = GROUND.mix(&FLIMMER, battle.flimmer_share(index));
            self.fill_cells(Rect::from_corners(corner, corner + 1.0), colour);
        }
    }

    fn add_building(&mut self, building: &Building) {
        let (width, height) = building.kind.size();
        let corner = Vec2::new(building.cell.x.into(), building.cell.y.into());
        let area = Rect::from_corners(corner, corner + Vec2::new(width.into(), height.into()));
        self.fill_cells(area, colour_of(building.side));
    }

    fn add_unit(&mut self, unit: &Unit) {
        let size = if unit.kind.is_vehicle() {
            VEHICLE_SIZE
        } else {
            SOLDIER_SIZE
        };
        let place = Vec2::new(unit.position.x.to_num(), unit.position.y.to_num());
        let corner = (self.pixel_of(place) - size / 2.0).round();
        let area = Rect::from_corners(corner, corner + size);
        self.fill(area, colour_of(unit.side));
    }
}

fn colour_of(side: Side) -> Color {
    match side {
        Side::Blue => BLUE,
        Side::Red => RED,
    }
}

fn paint_terrain(mut commands: Commands, battle: Res<Battle>, mut images: ResMut<Assets<Image>>) {
    let mut terrain = Canvas::new(battle.map());
    terrain.add_terrain(battle.map());
    let mut picture = Image::new(
        Extent3d {
            width: PICTURE_SIZE,
            height: PICTURE_SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        terrain.data.clone(),
        TextureFormat::Rgba8UnormSrgb,
        // The battle is painted into it again and again.
        RenderAssetUsages::default(),
    );
    picture.sampler = ImageSampler::nearest();
    commands.insert_resource(Minimap {
        picture: images.add(picture),
        terrain,
    });
}

/// Paints everything that changes. A node for each unit and each cell with Flimmer would cost more time.
fn paint_battle(battle: Res<Battle>, minimap: Res<Minimap>, mut images: ResMut<Assets<Image>>) {
    let Some(mut picture) = images.get_mut(&minimap.picture) else {
        return;
    };
    let mut canvas = minimap.terrain.clone();
    canvas.add_flimmer(&battle);
    for building in battle.buildings() {
        canvas.add_building(building);
    }
    for unit in battle.units() {
        canvas.add_unit(unit);
    }
    picture.data = Some(canvas.data);
}

/// Moves the camera to the point under the cursor, from a click on the minimap until the player releases the button.
fn steer_camera(
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    limits: Res<CameraLimits>,
    minimap: Res<Minimap>,
    picture: Single<(&ComputedNode, &UiGlobalTransform), With<Picture>>,
    camera: Single<(&mut WorldCamera, &mut Transform)>,
    mut is_steering: Local<bool>,
) {
    if !mouse.pressed(MouseButton::Left) {
        *is_steering = false;
        return;
    }
    let Some(cursor) = window.physical_cursor_position() else {
        return;
    };
    let (node, place) = *picture;
    if mouse.just_pressed(MouseButton::Left) {
        *is_steering = node.contains_point(*place, cursor);
    }
    if !*is_steering {
        return;
    }
    let share = (cursor - place.translation) / node.size + 0.5;
    let point = minimap.terrain.point_at(share * PICTURE_SIZE as f32);
    let (mut camera, mut transform) = camera.into_inner();
    camera.show(point, &limits);
    transform.set_if_neq(camera.transform());
}

fn frame_visible_area(
    minimap: Res<Minimap>,
    camera: Single<&WorldCamera>,
    mut frame: Single<&mut Node, With<VisibleArea>>,
) {
    let area = camera.visible_area();
    let corner = |point| {
        let pixel = minimap.terrain.pixel_of(point).round();
        // The view reaches a little beyond the map.
        pixel.clamp(Vec2::ZERO, Vec2::splat(PICTURE_SIZE as f32))
    };
    let area = Rect::from_corners(corner(area.min), corner(area.max));
    let placed = Node {
        left: px(area.min.x),
        top: px(area.min.y),
        width: px(area.width()),
        height: px(area.height()),
        ..frame.clone()
    };
    frame.set_if_neq(placed);
}

#[cfg(test)]
mod tests {
    use bevy::math::DVec2;

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};

    fn colour_at(picture: &[u8], column: u32, row: u32) -> [u8; 4] {
        let start = ((row * PICTURE_SIZE + column) * 4) as usize;
        picture[start..start + 4].try_into().unwrap()
    }

    fn bytes(colour: Color) -> [u8; 4] {
        colour.to_srgba().to_u8_array()
    }

    /// The minimap of a map with 10 × 10 cells, so each has 30 × 30 pixels.
    fn painted(content: &str) -> Vec<u8> {
        let map = Map::from_ron(&format!("({content})")).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins(BattlePlugin { map, rules })
            .init_resource::<Assets<Image>>()
            .add_systems(Update, (paint_terrain, paint_battle).chain());
        let world = app.world_mut();
        world.run_schedule(Update);
        let picture = world.resource::<Minimap>().picture.clone();
        let images = world.resource::<Assets<Image>>();
        images.get(&picture).unwrap().data.clone().unwrap()
    }

    #[test]
    fn colours_show_the_terrain() {
        let open = r#"".........."#.to_owned() + "\",";
        let picture = painted(&format!(
            "terrain: [\"#~=T*.....\", {}], roads: [(kind: Track, points: [(0, 6), (10, 6)])]",
            open.repeat(9)
        ));
        for (cell, colour) in [
            ((0, 0), ROCK),
            ((1, 0), WATER),
            ((2, 0), MOTORWAY),
            ((3, 0), WOOD),
            ((4, 0), FLIMMER),
            ((5, 0), GROUND),
            ((5, 5), TRACK),
            ((5, 9), GROUND),
        ] {
            let (column, row) = (cell.0 * 30 + 15, cell.1 * 30 + 15);
            assert_eq!(colour_at(&picture, column, row), bytes(colour), "{cell:?}");
        }
    }

    #[test]
    fn colours_show_the_side_of_units_and_buildings() {
        let picture = painted(&format!(
            "terrain: {:?},
            units: [
                (side: Blue, unit: Spitzmaus, cell: (1, 1)),
                (side: Red, unit: Wehrpflichtiger, cell: (8, 1)),
            ],
            buildings: [(side: Red, building: Reaktor, cell: (4, 6))]",
            [".........."; 10]
        ));
        let colour = |column, row| colour_at(&picture, column, row);
        // Soldiers do not stand in the middle of their cell.
        let count_in_cell = |x: u32, y: u32, side| {
            let pixels = (0..900).map(|i| colour(x * 30 + i % 30, y * 30 + i / 30));
            pixels.filter(|pixel| *pixel == bytes(side)).count()
        };
        assert_eq!(count_in_cell(1, 1, BLUE), 25);
        assert_eq!(count_in_cell(8, 1, RED), 9);
        // The building covers the cells (4, 6) to (6, 8).
        assert_eq!(colour(120, 180), bytes(RED));
        assert_eq!(colour(209, 269), bytes(RED));
        assert_eq!(colour(119, 180), bytes(GROUND));
        assert_eq!(colour(210, 269), bytes(GROUND));
    }

    #[test]
    fn narrow_map_lies_in_the_middle() {
        let picture = painted(&format!("terrain: {:?}", ["....."; 10]));
        for (column, colour) in [(74, OUTSIDE), (75, GROUND), (224, GROUND), (225, OUTSIDE)] {
            assert_eq!(colour_at(&picture, column, 150), bytes(colour), "{column}");
        }
    }

    #[test]
    fn camera_follows_the_mouse_after_a_click_on_the_minimap() {
        let map = Map::from_ron(&format!("(terrain: {:?})", vec![".".repeat(100); 100])).unwrap();
        let mut app = App::new();
        app.insert_resource(Minimap {
            picture: Handle::default(),
            terrain: Canvas::new(&map),
        })
        .insert_resource(CameraLimits::new(Vec2::splat(100.0)))
        .init_resource::<ButtonInput<MouseButton>>()
        .add_systems(Update, steer_camera);
        let world = app.world_mut();
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn(WorldCamera::at_start());
        // Six physical pixels per cell. The corner lies at (100, 50).
        world.spawn((
            Picture,
            ComputedNode {
                size: Vec2::splat(600.0),
                ..default()
            },
            UiGlobalTransform::from_translation(Vec2::new(400.0, 350.0)),
        ));
        let mut middle_with = |button: Option<MouseButton>, cursor: DVec2| {
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            match button {
                Some(button) => mouse.press(button),
                None => mouse.release_all(),
            }
            let mut windows = world.query::<&mut Window>();
            let mut window = windows.single_mut(world).unwrap();
            window.set_physical_cursor_position(Some(cursor));
            world.run_schedule(Update);
            let mut cameras = world.query::<&WorldCamera>();
            cameras.single(world).unwrap().visible_area().center()
        };
        let is_close = |middle: Vec2, x, y| middle.distance(Vec2::new(x, y)) < 0.05;
        let (left, right) = (Some(MouseButton::Left), Some(MouseButton::Right));
        let (first, second) = (DVec2::new(400.0, 350.0), DVec2::new(460.0, 290.0));

        let start = middle_with(None, first);
        assert_eq!(middle_with(right, first), start);
        assert_eq!(middle_with(None, first), start);
        // A drag that begins beside the minimap, for example a box on the map
        assert_eq!(middle_with(left, DVec2::new(50.0, 350.0)), start);
        assert_eq!(middle_with(left, first), start);
        assert_eq!(middle_with(None, first), start);

        assert!(is_close(middle_with(left, first), 50.0, 50.0));
        assert!(is_close(middle_with(left, second), 60.0, 40.0));
        assert!(is_close(middle_with(None, first), 60.0, 40.0));
    }

    #[test]
    fn frame_surrounds_the_visible_area() {
        let map = Map::from_ron(&format!("(terrain: {:?})", vec![".".repeat(100); 100])).unwrap();
        let mut app = App::new();
        app.insert_resource(Minimap {
            picture: Handle::default(),
            terrain: Canvas::new(&map),
        })
        .add_systems(Update, frame_visible_area);
        let world = app.world_mut();
        let camera = WorldCamera::at_start();
        let area = camera.visible_area();
        world.spawn(camera);
        let frame = world.spawn((VisibleArea, Node::default())).id();
        world.run_schedule(Update);

        // Three pixels per cell
        let node = world.get::<Node>(frame).unwrap();
        assert_eq!(node.left, px((area.min.x * 3.0).round()));
        assert_eq!(node.top, px((area.min.y * 3.0).round()));
        assert!(matches!(node.width, Val::Px(width) if (width - area.width() * 3.0).abs() <= 1.0));
        assert!(
            matches!(node.height, Val::Px(height) if (height - area.height() * 3.0).abs() <= 1.0)
        );
    }
}
