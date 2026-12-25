//! Ouroboros Synth's engine: a modular synth rack where any output can be
//! patched into any input or knob. No plugin or UI code, so the CLAP/VST3
//! plugin, the standalone app and Ouroboros Studio's Synth room all run it.

pub mod dsp;
pub mod engine;
pub mod maps;
pub mod module;
pub mod modules;
pub mod ouroboros_fx;
pub mod patch;
pub mod presets;

pub use engine::{render, Engine, Event, Transport};
pub use patch::Patch;
