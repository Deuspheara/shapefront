//! shapefront-sim: deterministic simulation core. No engine (bevy) dependency.
//!
//! Rules: fixed-point math only (no floats), PCG for randomness, fixed iteration order,
//! state hashed every tick for cross-platform comparison.
#![forbid(unsafe_code)]

pub mod fixed_math;
pub mod hash;
pub mod rng;
pub mod spatial;
pub mod units;
pub mod world;

pub use fixed_math::{Fx, Vec2Fx};
pub use hash::StateHasher;
pub use rng::SimRng;
pub use spatial::SpatialHash;
pub use units::Units;
pub use world::{Sim, TICK_HZ};
