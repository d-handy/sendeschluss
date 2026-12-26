//! Deterministic game rules, independent of Bevy.

// Float results can differ between machines, which would break replays and lockstep multiplayer.
#![deny(clippy::float_arithmetic)]

pub mod map;
