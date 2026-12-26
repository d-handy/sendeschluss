use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use sim::map::Map;

/// Collects flat-shaded triangles. Texture coordinates span the whole map, seen from above.
pub struct MeshBuilder {
    map_size: Vec2,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    colours: Vec<[f32; 4]>,
}

impl MeshBuilder {
    pub fn new(map: &Map) -> Self {
        Self {
            map_size: Vec2::new(map.width() as f32, map.height() as f32),
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            colours: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    #[cfg(test)]
    pub fn normals(&self) -> &[Vec3] {
        &self.normals
    }

    /// Adds a triangle whose visible side faces `facing`.
    pub fn triangle(&mut self, mut points: [Vec3; 3], facing: Vec3, colour: Color) {
        let mut normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        if normal.dot(facing) < 0.0 {
            points.swap(1, 2);
            normal = -normal;
        }
        for point in points {
            self.positions.push(point);
            self.normals.push(normal);
            self.uvs.push(point.xz() / self.map_size);
            self.colours.push(colour.to_linear().to_f32_array());
        }
    }

    /// Adds a convex polygon whose visible side faces `facing`.
    pub fn polygon(&mut self, points: &[Vec3], facing: Vec3, colour: Color) {
        for i in 2..points.len() {
            self.triangle([points[0], points[i - 1], points[i]], facing, colour);
        }
    }

    pub fn quad(&mut self, points: [Vec3; 4], facing: Vec3, colour: Color) {
        self.polygon(&points, facing, colour);
    }

    pub fn cuboid(&mut self, center: Vec3, size: Vec3, colour: Color) {
        let half = size / 2.0;
        self.block(
            center,
            [Vec3::X * half.x, Vec3::Y * half.y, Vec3::Z * half.z],
            colour,
        );
    }

    /// Adds a cuboid in any orientation. `half_edges` lead from the centre to the middle of three sides.
    pub fn block(&mut self, center: Vec3, half_edges: [Vec3; 3], colour: Color) {
        let [x, y, z] = half_edges;
        for (normal, u, v) in [(x, y, z), (y, z, x), (z, x, y)] {
            for facing in [normal, -normal] {
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                self.quad(
                    corners.map(|(a, b)| center + facing + u * a + v * b),
                    facing,
                    colour,
                );
            }
        }
    }

    /// Adds a square bar between two points.
    pub fn beam(&mut self, from: Vec3, to: Vec3, thickness: f32, colour: Color) {
        let half_way = (to - from) / 2.0;
        let (u, v) = half_way.normalize().any_orthonormal_pair();
        let half_edges = [half_way, u * thickness / 2.0, v * thickness / 2.0];
        self.block(from + half_way, half_edges, colour);
    }

    /// Adds a cone with six sides. `phase` turns it around its axis, in radians.
    pub fn cone(&mut self, [base, tip]: [Vec3; 2], radius: f32, phase: f32, colour: Color) {
        const SIDES: usize = 6;
        let axis = (tip - base).normalize();
        let (u, v) = axis.any_orthonormal_pair();
        let outwards = |i: usize| {
            let (sin, cos) = (phase + i as f32 / SIDES as f32 * TAU).sin_cos();
            u * cos + v * sin
        };
        let rim: [Vec3; SIDES] = std::array::from_fn(|i| base + outwards(i) * radius);
        for i in 0..SIDES {
            let next = (i + 1) % SIDES;
            self.triangle(
                [rim[i], rim[next], tip],
                outwards(i) + outwards(next),
                colour,
            );
        }
        self.polygon(&rim, -axis, colour);
    }

    pub fn build(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that all sides face away from the centre.
    fn assert_closed_around(mesh: &MeshBuilder, center: Vec3) {
        assert!(!mesh.positions().is_empty());
        for (position, normal) in mesh.positions().iter().zip(mesh.normals()) {
            assert!(
                (*position - center).dot(*normal) > 0.0,
                "{position}: {normal}"
            );
        }
    }

    #[test]
    fn slanted_shapes_face_outwards() {
        let map = Map::from_ron(r#"(terrain: ["."])"#).unwrap();
        let (from, to) = (Vec3::new(1.0, 0.0, 2.0), Vec3::new(2.0, 3.0, -1.0));

        let mut beam = MeshBuilder::new(&map);
        beam.beam(from, to, 0.2, Color::WHITE);
        assert_closed_around(&beam, from.midpoint(to));

        let mut cone = MeshBuilder::new(&map);
        cone.cone([from, to], 0.5, 0.3, Color::WHITE);
        assert_closed_around(&cone, from.lerp(to, 0.2));
    }
}
