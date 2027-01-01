//! Shows with the mouse cursor what a click on the map does.

use bevy::prelude::*;
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};

use crate::battle::Battle;
use crate::main_menu::Screen;
use crate::orders::{ClickMode, Pointer, give_orders, point_of};
use crate::selection::Selection;

pub struct CursorsPlugin;

impl Plugin for CursorsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorImages>().add_systems(
            Update,
            (
                (|| Cursor::Pointer)
                    .pipe(show_cursor)
                    .run_if(in_state(Screen::MainMenu)),
                choose_cursor
                    .pipe(show_cursor)
                    .after(give_orders)
                    .run_if(in_state(Screen::Battle)),
            ),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cursor {
    Pointer,
    Move,
    Attack,
    /// Harvest or unload.
    Harvest,
    /// The click has no effect.
    Impossible,
}

impl Cursor {
    const ALL: [Self; 5] = [
        Self::Pointer,
        Self::Move,
        Self::Attack,
        Self::Harvest,
        Self::Impossible,
    ];

    fn path(self) -> &'static str {
        match self {
            Self::Pointer => "cursors/pointer.png",
            Self::Move => "cursors/move.png",
            Self::Attack => "cursors/attack.png",
            Self::Harvest => "cursors/harvest.png",
            Self::Impossible => "cursors/impossible.png",
        }
    }

    /// The pixel of the image that points at the map.
    fn hotspot(self) -> (u16, u16) {
        match self {
            Self::Pointer => (2, 2),
            Self::Move | Self::Attack | Self::Harvest | Self::Impossible => (15, 15),
        }
    }
}

/// In the order of [`Cursor::ALL`].
#[derive(Resource)]
struct CursorImages([Handle<Image>; Cursor::ALL.len()]);

impl FromWorld for CursorImages {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self(Cursor::ALL.map(|cursor| assets.load(cursor.path())))
    }
}

/// Follows the same rules as [`give_orders`].
fn choose_cursor(
    pointer: Pointer,
    selection: Res<Selection>,
    mode: Res<ClickMode>,
    battle: Res<Battle>,
) -> Cursor {
    let Some(place) = pointer.cursor.uncovered_position() else {
        return Cursor::Pointer;
    };
    let units = &selection.units;
    match *mode {
        ClickMode::Place(building) => {
            let site = battle.site_at(building, point_of(place));
            if site.is_some_and(|(_, site)| site.is_valid()) {
                Cursor::Pointer
            } else {
                Cursor::Impossible
            }
        }
        ClickMode::SetRallyPoint(_) => match battle.cell_at(point_of(place)) {
            Some(_) => Cursor::Move,
            None => Cursor::Impossible,
        },
        ClickMode::Select if units.is_empty() => Cursor::Pointer,
        ClickMode::Select | ClickMode::AttackMove => {
            if pointer.frames.enemy_at(place).is_some() {
                return if battle.has_armed(units) {
                    Cursor::Attack
                } else {
                    Cursor::Impossible
                };
            }
            match pointer.goal_cell(&battle, place) {
                None => Cursor::Impossible,
                Some(_) if *mode == ClickMode::AttackMove => Cursor::Attack,
                Some(cell) if battle.has_work(units, cell) => Cursor::Harvest,
                Some(_) => Cursor::Move,
            }
        }
    }
}

fn show_cursor(
    In(cursor): In<Cursor>,
    mut commands: Commands,
    handles: Res<CursorImages>,
    images: Res<Assets<Image>>,
    window: Single<(Entity, Option<&CursorIcon>), With<PrimaryWindow>>,
) {
    let handle = &handles.0[cursor as usize];
    // Bevy logs a warning in every frame in which the image of the cursor is not loaded yet.
    if !images.contains(handle) {
        return;
    }
    let icon = CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
        handle: handle.clone(),
        hotspot: cursor.hotspot(),
        ..default()
    }));
    let (window, current) = *window;
    if current != Some(&icon) {
        commands.entity(window).insert(icon);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use bevy::asset::RenderAssetUsages;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    use bevy::render::render_resource::TextureFormat;
    use sim::buildings::BuildingKind;
    use sim::simulation::{Command, UnitId};
    use sim::units::Side;

    use super::*;
    use crate::buildings::building_at;
    use crate::camera::{WorldCamera, pixels_per_cell};
    use crate::orders::testing::{
        ENEMY_PLACE, GROUND, app_on, app_with_a_ready_reaktor, click, point_at,
    };
    use crate::selection::CoversMap;

    const HAMSTER: UnitId = UnitId(0);
    const SPITZMAUS: UnitId = UnitId(1);

    const FLIMMER: Vec2 = Vec2::new(28.5, 44.5);
    const ROCK: Vec2 = Vec2::new(34.5, 44.5);
    const REFINERY: Vec2 = Vec2::new(31.5, 41.5);
    const OUTSIDE: Vec2 = Vec2::new(31.5, 50.5);

    /// The map ends below [`GROUND`], so that the cursor can leave it.
    fn app(selected: &[UnitId]) -> App {
        let mut rows = vec![".".repeat(64); 50];
        rows[44].replace_range(28..29, "*");
        rows[44].replace_range(34..35, "#");
        let map = format!(
            "(
                terrain: {rows:?},
                units: [
                    (side: Blue, unit: Hamster, cell: (24, 40)),
                    (side: Blue, unit: Spitzmaus, cell: (24, 46)),
                ],
                buildings: [(side: Blue, building: Raffinerie, cell: (30, 40))],
            )"
        );
        let mut app = app_on(&map, selected);
        let refinery = building_at(0, Side::Blue, BuildingKind::Raffinerie, (30, 40));
        app.world_mut().spawn(refinery);
        app
    }

    fn cursor_at(app: &mut App, place: Vec2) -> Cursor {
        point_at(app, place);
        app.world_mut().run_system_once(choose_cursor).unwrap()
    }

    /// The cursor that announces these orders.
    fn cursor_of(orders: &[Command]) -> Cursor {
        let cursors: Vec<_> = orders
            .iter()
            .map(|order| match order {
                Command::Move { .. } | Command::SetRallyPoint { .. } => Cursor::Move,
                Command::Attack { .. } | Command::AttackMove { .. } => Cursor::Attack,
                Command::Harvest { .. } | Command::Unload { .. } => Cursor::Harvest,
                Command::Place { .. } => Cursor::Pointer,
                _ => panic!("unexpected {order:?}"),
            })
            .collect();
        // In a mixed group, the other units drive to the Flimmer while the Hamsters harvest.
        let harvest = cursors.iter().find(|cursor| **cursor == Cursor::Harvest);
        let cursor = harvest.or(cursors.first());
        cursor.copied().unwrap_or(Cursor::Impossible)
    }

    #[test]
    fn cursor_announces_what_the_click_does() {
        let both = [HAMSTER, SPITZMAUS];
        let rally_point = ClickMode::SetRallyPoint(BuildingKind::Kaserne);
        for (selected, mode, place, expected) in [
            (&both[..], ClickMode::Select, GROUND, Cursor::Move),
            // The units drive to the closest cell that they can reach.
            (&both, ClickMode::Select, ROCK, Cursor::Move),
            (&both, ClickMode::Select, FLIMMER, Cursor::Harvest),
            (&both, ClickMode::Select, REFINERY, Cursor::Harvest),
            (&both, ClickMode::Select, ENEMY_PLACE, Cursor::Attack),
            (&both, ClickMode::Select, OUTSIDE, Cursor::Impossible),
            (&[SPITZMAUS], ClickMode::Select, FLIMMER, Cursor::Move),
            (&[SPITZMAUS], ClickMode::Select, REFINERY, Cursor::Move),
            (
                &[HAMSTER],
                ClickMode::Select,
                ENEMY_PLACE,
                Cursor::Impossible,
            ),
            (&both, ClickMode::AttackMove, GROUND, Cursor::Attack),
            (&both, ClickMode::AttackMove, FLIMMER, Cursor::Attack),
            (&both, ClickMode::AttackMove, ENEMY_PLACE, Cursor::Attack),
            (&both, ClickMode::AttackMove, OUTSIDE, Cursor::Impossible),
            (&[], rally_point, GROUND, Cursor::Move),
            (&both, rally_point, ENEMY_PLACE, Cursor::Move),
            (&both, rally_point, OUTSIDE, Cursor::Impossible),
        ] {
            let case = format!("{selected:?}, {mode:?}, {place}");
            let mut app = app(selected);
            app.insert_resource(mode);
            assert_eq!(cursor_at(&mut app, place), expected, "{case}");
            let button = if mode == ClickMode::Select {
                MouseButton::Right
            } else {
                MouseButton::Left
            };
            let orders = click(&mut app, button, place);
            assert_eq!(cursor_of(&orders), expected, "{case}: {orders:?}");
        }
    }

    #[test]
    fn cursor_shows_where_a_building_can_stand() {
        let occupied = Vec2::new(35.5, 47.5);
        for (place, expected) in [(GROUND, Cursor::Pointer), (occupied, Cursor::Impossible)] {
            let mut app = app_with_a_ready_reaktor();
            app.insert_resource(ClickMode::Place(BuildingKind::Reaktor));
            assert_eq!(cursor_at(&mut app, place), expected);
            let orders = click(&mut app, MouseButton::Left, place);
            assert_eq!(cursor_of(&orders), expected);
        }
    }

    #[test]
    fn normal_pointer_without_a_selection_and_over_the_interface() {
        for place in [GROUND, FLIMMER, ENEMY_PLACE] {
            assert_eq!(cursor_at(&mut app(&[]), place), Cursor::Pointer);
        }

        let mut app = app(&[SPITZMAUS]);
        let corner = WorldCamera::at_start().corner_pixel().as_vec2();
        app.world_mut().spawn((
            CoversMap,
            ComputedNode {
                size: Vec2::splat(40.0),
                ..default()
            },
            UiGlobalTransform::from_translation(ENEMY_PLACE * pixels_per_cell() - corner),
        ));
        for mode in [ClickMode::Select, ClickMode::AttackMove] {
            app.insert_resource(mode);
            assert_eq!(cursor_at(&mut app, ENEMY_PLACE), Cursor::Pointer);
        }
    }

    #[test]
    fn cursor_changes_as_soon_as_its_image_is_loaded() {
        let mut world = World::new();
        let images = Assets::<Image>::default();
        let handles = Cursor::ALL.map(|_| images.reserve_handle());
        let attack = handles[2].clone();
        world.insert_resource(images);
        world.insert_resource(CursorImages(handles));
        let window = world.spawn((Window::default(), PrimaryWindow)).id();
        let show = |world: &mut World| {
            world
                .run_system_once_with(show_cursor, Cursor::Attack)
                .unwrap();
            match world.get::<CursorIcon>(window) {
                Some(CursorIcon::Custom(CustomCursor::Image(cursor))) => {
                    Some(cursor.handle.clone())
                }
                _ => None,
            }
        };
        assert_eq!(show(&mut world), None);

        let mut images = world.resource_mut::<Assets<Image>>();
        images.insert(&attack, Image::default()).unwrap();
        assert_eq!(show(&mut world), Some(attack));
    }

    #[test]
    fn images_have_a_format_that_bevy_accepts_for_cursors() {
        for cursor in Cursor::ALL {
            let path = format!("../../assets/{}", cursor.path());
            let image = Image::from_buffer(
                &fs::read(&path).unwrap(),
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::Default,
                RenderAssetUsages::default(),
            )
            .unwrap();
            assert_eq!(
                image.texture_descriptor.format,
                TextureFormat::Rgba8UnormSrgb,
                "{path}"
            );
            let (x, y) = cursor.hotspot();
            let colour = image.get_color_at(x.into(), y.into()).unwrap();
            assert_eq!(colour.alpha(), 1.0, "{path} is empty at its hotspot");
        }
    }
}
