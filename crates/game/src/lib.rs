//! shapefront-game: engine-agnostic game logic (painting, formations, feedback, fight flow, results...)
//! plus, behind the `app` feature, the Bevy front end. All logic here is headless and unit tested; the
//! Bevy layer only renders it and forwards input. Nothing in this crate may change simulation state except
//! through `Sim::spawn` / `Sim::set_order` during setup (the "director never alters sim" rule).
#![forbid(unsafe_code)]

pub mod army;
pub mod brush;
pub mod budget;
pub mod defeat;
pub mod feedback;
pub mod fight;
pub mod formation;
pub mod moments;
pub mod momentum;
pub mod music;
pub mod results;
pub mod synth;

#[cfg(feature = "app")]
pub mod app;
#[cfg(feature = "app")]
pub mod audio;
pub mod battle;
pub mod bots;
pub mod levels;
#[cfg(feature = "app")]
pub mod render;
