//! Roads: smooth courses through the points of the map file, and the colours of their surfaces.

use bevy::prelude::*;
use sim::map::{Map, RoadKind};

use super::noise::smooth_noise;

/// Distance beside a road up to which it is still found, in cells.
const ROADSIDE: f32 = 1.5;
/// Width of the gravel beside a motorway in cells.
const SHOULDER: f32 = 0.35;
/// Length over which a track fades into the ground at its ends, in cells.
const TRACK_FADE: f32 = 2.5;

fn half_width(kind: RoadKind) -> f32 {
    match kind {
        // As wide as the bridges
        RoadKind::Motorway => 4.0,
        RoadKind::Track => 1.3,
    }
}

struct Segment {
    kind: RoadKind,
    from: Vec2,
    to: Vec2,
    /// Length of the road before this segment.
    start: f32,
    /// Length of the whole road.
    road_length: f32,
}

impl Segment {
    fn place_of(&self, point: Vec2) -> RoadPlace {
        let way = self.to - self.from;
        let share = ((point - self.from).dot(way) / way.length_squared()).clamp(0.0, 1.0);
        let along = self.start + share * way.length();
        RoadPlace {
            from_centre: point.distance(self.from + way * share),
            along,
            to_end: along.min(self.road_length - along),
        }
    }
}

/// Where a point lies in relation to a road. All values are in cells.
#[derive(Clone, Copy)]
struct RoadPlace {
    from_centre: f32,
    /// Distance from the start of the road.
    along: f32,
    /// Distance to the closer end of the road.
    to_end: f32,
}

pub struct Roads {
    map_width: usize,
    segments: Vec<Segment>,
    /// Indices of the segments at each cell, so that a point is not compared with all of them.
    at_cell: Vec<Vec<usize>>,
}

impl Roads {
    pub fn new(map: &Map) -> Self {
        let mut segments = Vec::new();
        for road in map.roads() {
            let points: Vec<_> = road
                .points
                .iter()
                .map(|&(x, y)| Vec2::new(x.into(), y.into()))
                .collect();
            let course = smooth_course(&points);
            let road_length = course
                .windows(2)
                .map(|ends| ends[0].distance(ends[1]))
                .sum();
            let mut start = 0.0;
            for ends in course.windows(2) {
                segments.push(Segment {
                    kind: road.kind,
                    from: ends[0],
                    to: ends[1],
                    start,
                    road_length,
                });
                start += ends[0].distance(ends[1]);
            }
        }

        let last_cell = UVec2::new(map.width() as u32, map.height() as u32) - 1;
        let mut at_cell = vec![Vec::new(); map.width() * map.height()];
        for (index, segment) in segments.iter().enumerate() {
            let area = Rect::from_corners(segment.from, segment.to)
                .inflate(half_width(segment.kind) + ROADSIDE);
            // Negative numbers become 0.
            let (min, max) = (area.min.as_uvec2(), area.max.as_uvec2().min(last_cell));
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    at_cell[y as usize * map.width() + x as usize].push(index);
                }
            }
        }
        Self {
            map_width: map.width(),
            segments,
            at_cell,
        }
    }

    /// Place on the closest road of this kind, or `None` if all are far away.
    fn closest(&self, kind: RoadKind, point: Vec2) -> Option<RoadPlace> {
        let cell = point.y as usize * self.map_width + point.x as usize;
        self.at_cell
            .get(cell)?
            .iter()
            .map(|index| &self.segments[*index])
            .filter(|segment| segment.kind == kind)
            .map(|segment| segment.place_of(point))
            .min_by(|a, b| a.from_centre.total_cmp(&b.from_centre))
    }

    /// The kind of road whose surface covers this point.
    pub fn kind_at(&self, point: Vec2) -> Option<RoadKind> {
        [RoadKind::Motorway, RoadKind::Track]
            .into_iter()
            .find(|kind| {
                let place = self.closest(*kind, point);
                place.is_some_and(|place| place.from_centre < half_width(*kind))
            })
    }

    /// Whether the point is at least this far away from the surface of every road. The margin is at most [`ROADSIDE`].
    pub fn are_clear_of(&self, point: Vec2, margin: f32) -> bool {
        [RoadKind::Motorway, RoadKind::Track]
            .into_iter()
            .all(|kind| {
                self.closest(kind, point)
                    .is_none_or(|place| place.from_centre >= half_width(kind) + margin)
            })
    }

    /// Points on both sides of the motorways at this distance from the surface.
    pub fn beside_motorways(&self, spacing: f32, distance: f32) -> Vec<Vec2> {
        let mut points = Vec::new();
        for segment in &self.segments {
            if segment.kind != RoadKind::Motorway {
                continue;
            }
            let length = segment.from.distance(segment.to);
            let direction = (segment.to - segment.from) / length;
            let offset = direction.perp() * (half_width(segment.kind) + distance);
            let mut along = (segment.start / spacing).ceil() * spacing;
            while along < segment.start + length {
                let centre = segment.from + direction * (along - segment.start);
                points.extend([centre + offset, centre - offset]);
                along += spacing;
            }
        }
        points
    }

    /// Colour of the road at this point, or `None` beside the roads.
    pub fn colour_at(&self, point: Vec2, grain: f32) -> Option<Vec3> {
        let motorway = self.closest(RoadKind::Motorway, point);
        motorway
            .and_then(|place| motorway_colour(point, place, grain))
            .or_else(|| {
                let place = self.closest(RoadKind::Track, point)?;
                track_colour(point, place, grain)
            })
    }

    /// Colour of the road on a bridge. A bridge without a road looks as if a motorway ran straight across it.
    pub fn colour_on_bridge(&self, point: Vec2, bridge: Rect) -> Vec3 {
        let place = self.closest(RoadKind::Motorway, point);
        asphalt(
            point,
            place.unwrap_or(RoadPlace {
                from_centre: (point.x - bridge.center().x).abs(),
                along: point.y,
                to_end: f32::INFINITY,
            }),
        )
    }
}

/// Catmull-Rom curve through all points, in pieces of about one cell.
fn smooth_course(points: &[Vec2]) -> Vec<Vec2> {
    let last = points.len() - 1;
    let mut course = vec![points[0]];
    for i in 0..last {
        let (from, to) = (points[i], points[i + 1]);
        let before = if i == 0 {
            from * 2.0 - to
        } else {
            points[i - 1]
        };
        let after = if i + 1 == last {
            to * 2.0 - from
        } else {
            points[i + 2]
        };
        let pieces = from.distance(to).ceil();
        for piece in 1..=pieces as u32 {
            let t = piece as f32 / pieces;
            course.push(
                0.5 * (2.0 * from
                    + (to - before) * t
                    + (2.0 * before - 5.0 * from + 4.0 * to - after) * t * t
                    + (3.0 * from - before - 3.0 * to + after) * t * t * t),
            );
        }
    }
    course
}

// The colours follow `tools/placeholders/scene.py`. All colours are sRGB.

/// Colour of weeds in the holes of the asphalt and between the ruts of a track.
const WEEDS: Vec3 = Vec3::new(0.33, 0.35, 0.22);

/// Offset that makes the edge of a road uneven, from -0.25 to 0.25 cells.
fn unevenness(point: Vec2) -> f32 {
    0.5 * (smooth_noise(point.x * 1.3, point.y * 1.3, 11) - 0.5)
}

fn motorway_colour(point: Vec2, place: RoadPlace, grain: f32) -> Option<Vec3> {
    let uneven = unevenness(point);
    let beyond_edge = place.from_centre - half_width(RoadKind::Motorway);
    if beyond_edge > SHOULDER + uneven + 0.2 * (grain - 0.5) {
        return None;
    }
    if beyond_edge > (0.6 * uneven).min(0.0) {
        return Some(Vec3::new(0.38, 0.34, 0.26));
    }
    let is_hole = smooth_noise(point.x * 0.8, point.y * 0.8, 15) > 0.855;
    Some(if is_hole {
        WEEDS
    } else {
        asphalt(point, place)
    })
}

/// Old asphalt with cracks, joints and worn lines.
fn asphalt(point: Vec2, place: RoadPlace) -> Vec3 {
    let is_near = |line: f32, width: f32| (place.from_centre - line).abs() < width;
    let is_dash = is_near(2.0, 0.07) && place.along.rem_euclid(2.6) < 1.4;
    let is_line = is_near(0.0, 0.12) || is_near(3.7, 0.06) || is_dash;
    let is_worn = smooth_noise(point.x * 1.5, point.y * 1.5, 17) < 0.3;
    if is_line && !is_worn {
        return Vec3::new(0.70, 0.70, 0.66);
    }
    let colour =
        Vec3::new(0.21, 0.22, 0.25) * (0.88 + 0.26 * smooth_noise(point.x * 2.6, point.y * 2.6, 3));
    let is_joint = place.along.rem_euclid(3.0) < 0.1;
    let is_crack = (smooth_noise(point.x * 1.7, point.y * 1.7, 9) - 0.5).abs() < 0.018;
    if is_joint || is_crack {
        colour * 0.58
    } else {
        colour
    }
}

/// Two ruts in the earth with weeds between them.
fn track_colour(point: Vec2, place: RoadPlace, grain: f32) -> Option<Vec3> {
    let uneven = unevenness(point) + 0.12 * (grain - 0.5);
    let fade = (place.to_end / TRACK_FADE).min(1.0);
    if place.from_centre > (half_width(RoadKind::Track) + uneven) * fade {
        return None;
    }
    let has_weeds = smooth_noise(point.x * 1.1, point.y * 1.1, 14) > 0.42;
    Some(if has_weeds && place.from_centre < 0.25 + 0.5 * uneven {
        WEEDS
    } else if (place.from_centre - 0.62).abs() < 0.2 + 0.2 * uneven {
        Vec3::new(0.31, 0.26, 0.19)
    } else {
        Vec3::new(0.42, 0.35, 0.25) * (0.9 + 0.2 * smooth_noise(point.x * 2.0, point.y * 2.0, 12))
    })
}

#[cfg(test)]
mod tests {
    use sim::map::Terrain;

    use super::super::{deck, find_bridges};
    use super::*;

    const MANOEVER: &str = include_str!("../../../../assets/maps/manoever.ron");
    const TRAINING_GROUND: &str = include_str!("../../../../assets/maps/truppenuebungsplatz.ron");

    #[test]
    fn course_leads_through_every_point() {
        let points = [
            Vec2::new(3.0, 0.0),
            Vec2::new(3.0, 8.0),
            Vec2::new(9.0, 12.0),
        ];
        let course = smooth_course(&points);

        for point in points {
            assert!(course.iter().any(|place| place.distance(point) < 1e-4));
        }
        for ends in course.windows(2) {
            assert!(ends[0].distance(ends[1]) < 1.5, "{ends:?}");
        }
    }

    #[test]
    fn roads_cross_water_only_on_bridges_and_avoid_rock() {
        for (name, text) in [
            ("manoever", MANOEVER),
            ("truppenuebungsplatz", TRAINING_GROUND),
        ] {
            let map = Map::from_ron(text).unwrap();
            let roads = Roads::new(&map);
            for y in 0..map.height() {
                for x in 0..map.width() {
                    if matches!(map.terrain(x, y), Some(Terrain::Rock | Terrain::Water)) {
                        let centre = Vec2::new(x as f32, y as f32) + 0.5;
                        assert!(roads.are_clear_of(centre, 0.0), "{name}, cell ({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn motorways_of_the_first_map_run_straight_across_the_bridges() {
        let map = Map::from_ron(MANOEVER).unwrap();
        let roads = Roads::new(&map);
        for bridge in find_bridges(&map) {
            let deck = deck(bridge);
            for y in [deck.min.y, bridge.center().y, deck.max.y] {
                let point = Vec2::new(bridge.center().x, y);
                let place = roads.closest(RoadKind::Motorway, point).unwrap();
                assert!(place.from_centre < 0.01, "{point}");
            }
        }
    }

    #[test]
    fn posts_stand_beside_the_motorway() {
        let map = Map::from_ron(
            r#"(
                terrain: ["....................", "....................", "...................."],
                roads: [(kind: Motorway, points: [(10, 0), (10, 3)])],
            )"#,
        )
        .unwrap();
        let points = Roads::new(&map).beside_motorways(2.0, 0.5);

        let mut expected = [(5.5, 0.0), (14.5, 0.0), (5.5, 2.0), (14.5, 2.0)].map(Vec2::from);
        for point in points {
            let place = expected
                .iter_mut()
                .find(|place| place.distance(point) < 1e-3);
            // Each place is used once.
            *place.unwrap() = Vec2::INFINITY;
        }
        assert_eq!(expected, [Vec2::INFINITY; 4]);
    }
}
