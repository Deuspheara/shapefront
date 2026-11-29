//! shapefront-sim: deterministic simulation core. No engine (bevy) dependency.
//!
//! Rules: fixed-point math only (no floats), PCG for randomness, fixed iteration order,
//! state hashed every tick for cross-platform comparison.
#![forbid(unsafe_code)]

pub mod fixed_math;
pub mod flow;
pub mod hash;
pub mod projectiles;
pub mod rng;
pub mod rules;
pub mod scenarios;
pub mod spatial;
pub mod units;
pub mod world;

pub use fixed_math::{Fx, Vec2Fx};
pub use flow::FlowField;
pub use hash::StateHasher;
pub use projectiles::Projectiles;
pub use rng::SimRng;
pub use rules::{Ruleset, UnitDef};
pub use spatial::SpatialHash;
pub use units::Units;
pub use world::{Order, Sim, TICK_HZ, WORLD_SIZE};
