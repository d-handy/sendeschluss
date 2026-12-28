//! Deterministic game rules, independent of Bevy.

// Float results can differ between machines, which would break replays and lockstep multiplayer.
#![deny(clippy::float_arithmetic)]

pub mod angle;
pub mod buildings;
pub mod checksum;
mod combat;
pub mod construction;
pub mod flimmer;
mod group;
mod harvest;
pub mod map;
mod occupancy;
mod path;
pub mod power;
pub mod price;
pub mod random;
pub mod replay;
pub mod rules;
pub mod simulation;
pub mod status;
pub mod training;
pub mod units;
