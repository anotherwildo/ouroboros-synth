//! The standalone app. Audio and MIDI go through JACK (PipeWire provides it on
//! Fedora); connect keyboards and controllers to it in qpwgraph or MIDI Bridge.

use nih_plug::prelude::*;

fn main() {
    ouroboros_synth::STANDALONE.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut args: Vec<String> = std::env::args().collect();
    // hear the default input on the Audio in module unless told otherwise
    if !args.iter().any(|a| a.starts_with("--connect-jack-inputs")) && !args.iter().any(|a| a == "--help" || a == "-h") {
        args.push("--connect-jack-inputs".into());
        args.push("system:capture_1,system:capture_2".into());
    }
    nih_export_standalone_with_args::<ouroboros_synth::OuroborosSynth, _>(args);
}
