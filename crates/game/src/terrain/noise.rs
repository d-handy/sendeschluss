//! Repeatable random values, ported from `tools/placeholders/engine.py`.

/// Random value from 0 to 1 that depends only on the cell and the seed.
pub fn cell_noise(x: i32, y: i32, seed: u32) -> f32 {
    let mut hash = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
    ((hash ^ (hash >> 16)) & 0xFFFF) as f32 / 65_535.0
}

/// Random value from 0 to 1 that changes smoothly between the cells.
pub fn smooth_noise(x: f32, y: f32, seed: u32) -> f32 {
    let (cell_x, cell_y) = (x.floor() as i32, y.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - x.floor()), ease(y - y.floor()));
    let row =
        |y: i32| cell_noise(cell_x, y, seed) * (1.0 - tx) + cell_noise(cell_x + 1, y, seed) * tx;
    row(cell_y) * (1.0 - ty) + row(cell_y + 1) * ty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_design_renderer() {
        // Expected values from hashgrid and vnoise in tools/placeholders/engine.py
        for ((x, y, seed), expected) in [
            ((0, 0, 1), 0.555383),
            ((17, 42, 5), 0.640543),
            ((-3, 8, 2), 0.649027),
        ] {
            assert!((cell_noise(x, y, seed) - expected).abs() < 1e-5);
        }
        for ((x, y, seed), expected) in [
            ((1.25, 2.5, 1), 0.100306),
            ((40.9, 7.3, 2), 0.706111),
            ((-0.4, 3.75, 6), 0.232099),
        ] {
            assert!((smooth_noise(x, y, seed) - expected).abs() < 1e-4);
        }
    }
}
