//! Directions on the map, without floating-point arithmetic.

use crate::simulation::Position;

const HALF_TURN: Angle = Angle(0x8000);

/// Arc tangents of 1, 1/2, 1/4 and so on, in the unit of [`Angle`].
const ARC_TANGENTS: [u16; 14] = [
    8192, 4836, 2555, 1297, 651, 326, 163, 81, 41, 20, 10, 5, 3, 1,
];

/// Direction in 65536ths of a full turn, counted clockwise from east as seen from above.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Angle(pub u16);

impl Angle {
    pub(crate) const EAST: Self = Self(0);
    pub(crate) const WEST: Self = HALF_TURN;

    /// Direction from one point to another, or `None` if they are the same. The error is at most 4 units.
    pub(crate) fn between(from: Position, to: Position) -> Option<Self> {
        let mut x = (to.x - from.x).to_bits();
        let mut y = (to.y - from.y).to_bits();
        if x == 0 && y == 0 {
            return None;
        }
        let mut angle = Self::EAST;
        if x < 0 {
            (x, y) = (-x, -y);
            angle = HALF_TURN;
        }
        // CORDIC: turns the vector towards the x axis in ever smaller steps and adds up the angles.
        for (shift, arc_tangent) in ARC_TANGENTS.into_iter().enumerate() {
            if y > 0 {
                (x, y) = (x + (y >> shift), y - (x >> shift));
                angle.0 = angle.0.wrapping_add(arc_tangent);
            } else {
                (x, y) = (x - (y >> shift), y + (x >> shift));
                angle.0 = angle.0.wrapping_sub(arc_tangent);
            }
        }
        Some(angle)
    }

    /// Turns in the shorter direction by at most this many units.
    pub(crate) fn turned_towards(self, target: Self, largest_turn: i32) -> Self {
        // Read as a signed number, the difference is the shorter way.
        let difference = i32::from(target.0.wrapping_sub(self.0) as i16);
        let turn = difference.clamp(-largest_turn, largest_turn);
        Self(self.0.wrapping_add_signed(turn as i16))
    }
}

#[cfg(test)]
mod tests {
    use fixed::types::I32F32;

    use super::*;

    /// The expected values come from the arc tangent in Python.
    #[test]
    fn finds_the_direction_to_every_side() {
        let point = |x: i32, y: i32| Position {
            x: I32F32::from_num(x),
            y: I32F32::from_num(y),
        };
        let from = point(20, 30);
        for (x, y, expected) in [
            (1, 0, 0),
            (3, 4, 9672),
            (0, 1, 16384),
            (-3, 4, 23096),
            (-128, 0, 32768),
            (0, -1, 49152),
        ] {
            let angle = Angle::between(from, point(20 + x, 30 + y)).unwrap();
            let error = (angle.0.wrapping_sub(expected) as i16).unsigned_abs();
            assert!(error <= 4, "({x}, {y}): {angle:?}");
        }
        assert_eq!(Angle::between(from, from), None);
    }

    #[test]
    fn turns_in_the_shorter_direction_and_stops_at_the_target() {
        let (before_east, after_east) = (Angle(65_000), Angle(1000));
        assert_eq!(before_east.turned_towards(after_east, 600), Angle(64));
        assert_eq!(after_east.turned_towards(before_east, 600), Angle(400));
        assert_eq!(before_east.turned_towards(after_east, 2000), after_east);
    }
}
