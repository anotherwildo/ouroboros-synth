//! Every module the rack offers.

pub mod drums;
pub mod effects;
pub mod filters;
pub mod io;
pub mod logic;
pub mod modulation;
pub mod sequencing;
pub mod sources;
pub mod utilities;
pub mod voices;

use crate::module::ModuleDesc;

pub static ALL: &[&ModuleDesc] = &[
    // in & out
    &io::KEYBOARD,
    &io::OUTPUT,
    &io::AUDIO_IN,
    &io::CC_IN,
    &io::MACROS,
    &io::TRANSPORT,
    &io::MIDI_OUT,
    &io::CV_OUT,
    &io::LOOP_SEND,
    // sources
    &sources::VCO,
    &sources::SUPERSAW,
    &sources::NOISE,
    &sources::LFO,
    // advanced voices
    &voices::WAVETABLE,
    &voices::FM4,
    &voices::ADDITIVE,
    &voices::STRING,
    &voices::MODAL,
    &voices::GRANULAR,
    &voices::SAMPLER,
    &drums::DRUMS,
    // filters
    &filters::LADDER,
    &filters::SVF,
    &filters::COMB,
    &filters::FORMANT,
    // modulation
    &modulation::ADSR,
    &modulation::FUNCTION,
    &modulation::VCA,
    &modulation::SLEW,
    &modulation::FOLLOWER,
    // sequencing
    &sequencing::CLOCK,
    &sequencing::STEPSEQ,
    &sequencing::ARP,
    &sequencing::EUCLID,
    &sequencing::CLOCKDIV,
    &sequencing::QUANTIZER,
    &sequencing::TURING,
    // logic
    &logic::SH,
    &logic::RANDOM,
    &logic::LOGIC,
    &logic::COMPARATOR,
    &logic::BERNOULLI,
    // effects
    &effects::LOOPER_FX,
    &effects::DELAY,
    &effects::FOLDER,
    &effects::RINGMOD,
    // utilities
    &utilities::MIXER,
    &utilities::ATTENUVERTER,
    &utilities::PAN,
    &utilities::XFADE,
    &utilities::SPLIT,
    &utilities::MERGE,
    &utilities::SCOPE,
    &utilities::TUNER,
];

pub fn find(kind: &str) -> Option<&'static ModuleDesc> {
    ALL.iter().copied().find(|d| d.kind == kind)
}
