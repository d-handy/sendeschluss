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
        for (normal, u, v) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::Z, Vec3::X, Vec3::Y),
        ] {
            for facing in [normal, -normal] {
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                self.quad(
                    corners.map(|(a, b)| center + (facing + u * a + v * b) * size / 2.0),
                    facing,
                    colour,
                );
            }
        }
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
