//! Obstacles that stand on the ground: wrecks, concrete barriers and transmitter masts.

use bevy::prelude::*;
use sim::map::{Map, Prop, PropKind};

use super::mesh_builder::MeshBuilder;
use super::noise::cell_noise;

const MAST_HEIGHT: f32 = 9.0;
/// Heights at which the mast has a ring of braces, from the foot to the top.
const MAST_RINGS: [f32; 7] = [0.0, 1.5, 3.0, 4.5, 6.0, 7.5, MAST_HEIGHT];
const ANTENNA_HEIGHT: f32 = 1.4;

pub fn add_props(mesh: &mut MeshBuilder, map: &Map) {
    for prop in map.props() {
        match prop.kind {
            PropKind::Wreck => add_wreck(mesh, *prop),
            PropKind::Barrier => add_barrier(mesh, *prop),
            PropKind::Mast => add_mast(mesh, *prop),
        }
    }
}

/// Positions of the red lights on all masts.
pub fn mast_lights(map: &Map) -> Vec<Vec3> {
    map.props()
        .iter()
        .filter(|prop| prop.kind == PropKind::Mast)
        .flat_map(|prop| {
            let centre = centre_of(*prop);
            [3.0, 6.0, MAST_HEIGHT + ANTENNA_HEIGHT].map(|height| centre + Vec3::Y * height)
        })
        .collect()
}

/// Point on the ground in the middle of the cells.
fn centre_of(prop: Prop) -> Vec3 {
    let (width, height) = prop.kind.size();
    Vec3::new(
        f32::from(prop.cell.x) + f32::from(width) / 2.0,
        0.0,
        f32::from(prop.cell.y) + f32::from(height) / 2.0,
    )
}

fn random_of(prop: Prop, seed: u32) -> f32 {
    cell_noise(prop.cell.x.into(), prop.cell.y.into(), seed)
}

/// A small car without wheels and windows.
fn add_wreck(mesh: &mut MeshBuilder, prop: Prop) {
    let colours = [(0.50, 0.20, 0.16), (0.75, 0.72, 0.55), (0.35, 0.48, 0.55)];
    let (red, green, blue) = colours[(random_of(prop, 41) * 2.99) as usize];
    let paint = Color::srgb(red, green, blue);
    let rust = Color::srgb(0.33, 0.20, 0.13);
    let burnt = Color::srgb(0.10, 0.10, 0.11);

    let turn = Quat::from_rotation_y(0.3 * (random_of(prop, 42) - 0.5));
    let centre = centre_of(prop);
    let mut part = |place: Vec3, size: Vec3, colour: Color| {
        let half_edges = [
            Vec3::X * size.x / 2.0,
            Vec3::Y * size.y / 2.0,
            Vec3::Z * size.z / 2.0,
        ];
        mesh.block(
            centre + turn * place,
            half_edges.map(|edge| turn * edge),
            colour,
        );
    };
    let at = Vec3::new;
    // Without wheels, the body lies on its axles.
    for z in [-0.55, 0.55] {
        part(at(0.0, 0.07, z), at(0.72, 0.14, 0.18), burnt);
    }
    part(at(0.0, 0.27, 0.0), at(0.82, 0.28, 1.76), paint);
    part(at(0.0, 0.42, -0.62), at(0.70, 0.04, 0.44), rust);
    part(at(0.0, 0.50, 0.12), at(0.70, 0.20, 0.92), burnt);
    part(at(0.0, 0.63, 0.14), at(0.72, 0.07, 0.78), paint);
}

/// Three blocks that are no longer quite in line.
fn add_barrier(mesh: &mut MeshBuilder, prop: Prop) {
    let concrete = Color::srgb(0.62, 0.63, 0.62);
    let dark_concrete = Color::srgb(0.50, 0.51, 0.51);
    for i in 0..3_u8 {
        let shift = 0.24 * (random_of(prop, 43 + u32::from(i)) - 0.5);
        let foot = centre_of(prop) + Vec3::new(f32::from(i) - 1.0, 0.0, shift);
        mesh.cuboid(
            foot + Vec3::Y * 0.09,
            Vec3::new(0.94, 0.18, 0.46),
            dark_concrete,
        );
        mesh.cuboid(foot + Vec3::Y * 0.34, Vec3::new(0.94, 0.32, 0.24), concrete);
    }
}

/// A lattice mast in red and white on a concrete slab.
fn add_mast(mesh: &mut MeshBuilder, prop: Prop) {
    let concrete = Color::srgb(0.58, 0.59, 0.58);
    let steel = Color::srgb(0.32, 0.34, 0.37);
    let white = Color::srgb(0.86, 0.86, 0.84);
    let red = Color::srgb(0.85, 0.22, 0.18);

    let foot = centre_of(prop);
    mesh.cuboid(foot + Vec3::Y * 0.1, Vec3::new(2.8, 0.2, 2.8), concrete);
    let ring = |height: f32| {
        let half_width = 0.8 - 0.7 * height / MAST_HEIGHT;
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, z)| foot + Vec3::new(x * half_width, height, z * half_width))
    };
    for (i, heights) in MAST_RINGS.windows(2).enumerate() {
        let colour = if i % 2 == 0 { red } else { white };
        let (below, above) = (ring(heights[0]), ring(heights[1]));
        for corner in 0..4 {
            let next = (corner + 1) % 4;
            mesh.beam(below[corner], above[corner], 0.10, colour);
            mesh.beam(above[corner], above[next], 0.07, colour);
            mesh.beam(below[corner], above[next], 0.06, colour);
        }
    }
    let top = foot + Vec3::Y * MAST_HEIGHT;
    mesh.beam(top, top + Vec3::Y * ANTENNA_HEIGHT, 0.12, steel);
    // The dish points to the south-west, where the camera sees its front.
    let dish = foot + Vec3::new(-0.3, 5.2, 0.3);
    let forwards = Vec3::new(-0.45, 0.1, 0.45);
    mesh.cone([dish + forwards, dish], 0.5, 0.0, white);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_stay_within_their_cells_near_the_ground() {
        for kind in ["Wreck", "Barrier", "Mast"] {
            let map = Map::from_ron(&format!(
                r#"(
                    terrain: [".....", ".....", ".....", ".....", "....."],
                    props: [(kind: {kind}, cell: (1, 1))],
                )"#
            ))
            .unwrap();
            let mut mesh = MeshBuilder::new(&map);
            add_props(&mut mesh, &map);

            let (width, height) = map.props()[0].kind.size();
            let area = Rect::new(1.0, 1.0, 1.0 + f32::from(width), 1.0 + f32::from(height));
            assert!(!mesh.positions().is_empty());
            for position in mesh.positions().iter().filter(|position| position.y < 1.0) {
                assert!(
                    area.inflate(0.1).contains(position.xz()),
                    "{kind}: {position}"
                );
            }
        }
    }
}
