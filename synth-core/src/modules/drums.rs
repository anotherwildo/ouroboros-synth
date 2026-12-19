//! BeatPad's drum engine as a module: the same kits and sounds as BeatPad and
//! Ouroboros's rhythm guide, played from gates in the rack.

use beatpad_core::engine::Engine;
use beatpad_core::model::Project;
use beatpad_core::sounds;

use crate::dsp::Edge;
use crate::module::*;

/// Which BeatPad instrument each trigger input plays.
const INST: [usize; 8] = [0, 1, 2, 4, 5, 6, 8, 9];

pub fn kit_names() -> Vec<String> {
    let mut v: Vec<String> = sounds::BUILTIN_KITS.iter().map(|s| s.to_string()).collect();
    for (n, _) in sounds::saved_kits() {
        if !v.contains(&n) {
            v.push(n);
        }
    }
    v
}

pub static DRUMS: ModuleDesc = ModuleDesc {
    kind: "beatpad",
    name: "BeatPad drums",
    category: Category::Voices,
    help: "BeatPad's drum kits (BeatPad, 808, 909, CR-78, LinnDrum, SR-16 and any kit you saved in BeatPad), played from eight trigger inputs. Pick the kit from the module's menu. Patch a step sequencer, Euclidean rhythms or the Turing machine into it.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 4,
    inputs: &[
        port("kick", "Kick", Signal::Gate),
        port("snare", "Snare", Signal::Gate),
        port("clap", "Clap", Signal::Gate),
        port("ch", "Closed hat", Signal::Gate),
        port("oh", "Open hat", Signal::Gate),
        port("lt", "Low tom", Signal::Gate),
        port("ht", "High tom", Signal::Gate),
        port("crash", "Crash", Signal::Gate),
        port("vel", "Velocity", Signal::Cv),
    ],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[knob("level", "Level", 0.0, 1.5, 0.8, "")],
    make: |sr| Box::new(Drums::new(sr, "TR-808 style")),
};

struct Drums {
    sr: f32,
    engine: Engine,
    edges: [Edge; 8],
}

impl Drums {
    fn new(sr: f32, kit: &str) -> Self {
        let mut p = Project::default();
        if let Some(k) = sounds::builtin_kit(kit).or_else(|| sounds::load_kit(kit)) {
            p.kit = k;
            p.kit_name = kit.into();
        }
        let mut engine = Engine::new(p);
        engine.set_sample_rate(sr as f64);
        Drums { sr, engine, edges: [Edge::default(); 8] }
    }
}

impl Module for Drums {
    fn load(&mut self, data: &serde_json::Value) {
        if let Some(kit) = data.get("kit").and_then(|v| v.as_str()) {
            *self = Drums::new(self.sr, kit);
        }
    }

    fn process(&mut self, io: &mut Io) {
        let vel = (io.input_or(8, 0, 0.8).clamp(0.05, 1.0) * 127.0) as u8;
        for i in 0..8 {
            if self.edges[i].rise(io.input(i, 0)) {
                self.engine.hit(INST[i], vel, 0, None);
            }
        }
        let mut l = [0.0f32];
        let mut r = [0.0f32];
        self.engine.process(&mut l, &mut r, (false, None, io.ctx.bpm as f64), 1.0);
        let lv = io.knob(0, 0);
        io.set(0, 0, l[0] * lv);
        io.set(1, 0, r[0] * lv);
    }
}
