//! Deterministic game rules, independent of Bevy.

// Float results can differ between machines, which would break replays and lockstep multiplayer.
#![deny(clippy::float_arithmetic)]

pub mod angle;
pub mod checksum;
mod combat;
mod group;
pub mod map;
mod occupancy;
mod path;
pub mod random;
pub mod replay;
pub mod simulation;
pub mod units;
