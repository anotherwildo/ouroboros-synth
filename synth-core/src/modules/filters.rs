//! Filters: ladder, state-variable, comb and vowel.

use std::f32::consts::PI;

use crate::dsp::*;
use crate::module::*;

fn cutoff(io: &Io, c: usize, knob: usize, cv: usize, amt_cv: usize, amt_knob: usize) -> f32 {
    let base = io.knob(knob, c);
    let oct = io.input(cv, c) + io.input(amt_cv, c) * io.knob(amt_knob, c);
    (base * oct.clamp(-12.0, 12.0).exp2()).clamp(10.0, 22_000.0)
}

// ------------------------------------------------------------- ladder

pub static LADDER: ModuleDesc = ModuleDesc {
    kind: "ladder",
    name: "Ladder filter",
    category: Category::Filters,
    help: "A Moog-style four-pole ladder that saturates when driven and self-oscillates at full resonance. Cutoff tracks 1 V/oct; the Mod input is scaled by Mod amount (octaves), ideal for an envelope.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[
        port("in", "In", Signal::Audio),
        port("cutoff", "Cutoff (V/oct)", Signal::Pitch),
        port("mod", "Mod", Signal::Cv),
        port("res", "Res CV", Signal::Cv),
    ],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob_log("cutoff", "Cutoff", 20.0, 20_000.0, 1200.0, "Hz"),
        knob("res", "Resonance", 0.0, 1.0, 0.3, ""),
        knob("drive", "Drive", 0.5, 8.0, 1.0, ""),
        knob("mod", "Mod amount", -8.0, 8.0, 3.0, "oct"),
        switch("mode", "Mode", &["LP 24", "LP 12", "BP", "HP 24"], 0.0),
    ],
    make: |sr| Box::new(Ladder { sr, s: [[0.0; 4]; MAX_VOICES] }),
};

struct Ladder {
    sr: f32,
    s: [[f32; 4]; MAX_VOICES],
}

impl Module for Ladder {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let fc = cutoff(io, c, 0, 1, 2, 3).min(self.sr * 0.45);
            let res = (io.knob(1, c) + io.input(3, c)).clamp(0.0, 1.05);
            let k = res * 4.0;
            let drive = io.knob(2, c);
            let x = io.input(0, c) * drive;
            let g = (PI * fc / self.sr).tan();
            let gg = g / (1.0 + g);
            let s = &mut self.s[c];
            // zero-delay feedback estimate, then the stages with soft saturation
            let g4 = gg * gg * gg * gg;
            let sig = s[0] * gg * gg * gg / (1.0 + g) + s[1] * gg * gg / (1.0 + g) + s[2] * gg / (1.0 + g) + s[3] / (1.0 + g);
            let u = soft_clip((x - k * sig) / (1.0 + k * g4));
            let mut y = u;
            let mut outs = [0.0f32; 4];
            for (i, st) in s.iter_mut().enumerate() {
                let v = (y - *st) * gg;
                let o = v + *st;
                *st = o + v;
                y = o;
                outs[i] = o;
            }
            if !y.is_finite() {
                *s = [0.0; 4];
                y = 0.0;
            }
            let out = match io.knob(4, c).round() as i32 {
                1 => outs[1],
                2 => (outs[1] - outs[3]) * 2.0,
                3 => u - 4.0 * outs[0] + 6.0 * outs[1] - 4.0 * outs[2] + outs[3],
                _ => y,
            };
            io.set(0, c, out / drive.sqrt());
        }
    }
}

// ------------------------------------------------------------- SVF

pub static SVF: ModuleDesc = ModuleDesc {
    kind: "svf",
    name: "State-variable filter",
    category: Category::Filters,
    help: "A clean 12 dB filter with low-pass, band-pass, high-pass and notch outputs at once. Good for Oberheim-style sounds, and for filtering modulation too.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[
        port("in", "In", Signal::Audio),
        port("cutoff", "Cutoff (V/oct)", Signal::Pitch),
        port("mod", "Mod", Signal::Cv),
        port("res", "Res CV", Signal::Cv),
    ],
    outputs: &[
        port("lp", "Low-pass", Signal::Audio),
        port("bp", "Band-pass", Signal::Audio),
        port("hp", "High-pass", Signal::Audio),
        port("notch", "Notch", Signal::Audio),
    ],
    knobs: &[
        knob_log("cutoff", "Cutoff", 20.0, 20_000.0, 1500.0, "Hz"),
        knob("res", "Resonance", 0.0, 1.0, 0.2, ""),
        knob("mod", "Mod amount", -8.0, 8.0, 3.0, "oct"),
        knob("drive", "Drive", 0.5, 6.0, 1.0, ""),
    ],
    make: |sr| Box::new(SvfMod { sr, f: [Svf::default(); MAX_VOICES] }),
};

struct SvfMod {
    sr: f32,
    f: [Svf; MAX_VOICES],
}

impl Module for SvfMod {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let fc = cutoff(io, c, 0, 1, 2, 2);
            let res = (io.knob(1, c) + io.input(3, c)).clamp(0.0, 0.995);
            let q = 0.5 / (1.0 - res).max(0.005);
            let d = io.knob(3, c);
            let x = if d > 1.01 { soft_clip(io.input(0, c) * d) } else { io.input(0, c) };
            let o = self.f[c].run(x, fc, q, self.sr);
            io.set(0, c, o.lp);
            io.set(1, c, o.bp);
            io.set(2, c, o.hp);
            io.set(3, c, o.lp + o.hp);
        }
    }
}

// ------------------------------------------------------------- comb

pub static COMB: ModuleDesc = ModuleDesc {
    kind: "comb",
    name: "Comb filter",
    category: Category::Filters,
    help: "A tuned comb: patch the keyboard's Pitch into Tune to make noise or drums sing at the note. Negative feedback sounds hollow (odd harmonics), positive sounds metallic.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Audio), port("pitch", "Tune (V/oct)", Signal::Pitch)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob_log("freq", "Frequency", 20.0, 5000.0, 261.6, "Hz"),
        knob("fb", "Feedback", -0.99, 0.99, 0.8, ""),
        knob("damp", "Damping", 0.0, 1.0, 0.2, ""),
        knob("mix", "Mix", 0.0, 1.0, 1.0, ""),
    ],
    make: |sr| Box::new(Comb { sr, d: (0..MAX_VOICES).map(|_| Ring::new((sr / 15.0) as usize)).collect(), lp: [0.0; MAX_VOICES] }),
};

struct Comb {
    sr: f32,
    d: Vec<Ring>,
    lp: Lane,
}

impl Module for Comb {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let f = (io.knob(0, c) * io.input(1, c).clamp(-8.0, 8.0).exp2()).clamp(15.0, 10_000.0);
            let delay = self.sr / f;
            let y = self.d[c].read(delay - 1.0);
            self.lp[c] += (y - self.lp[c]) * (1.0 - io.knob(2, c) * 0.95);
            let x = io.input(0, c);
            self.d[c].push((x + self.lp[c] * io.knob(1, c)).clamp(-4.0, 4.0));
            let m = io.knob(3, c);
            io.set(0, c, x * (1.0 - m) + y * m);
        }
    }
}

// ------------------------------------------------------------- formant

pub static FORMANT: ModuleDesc = ModuleDesc {
    kind: "formant",
    name: "Vowel filter",
    category: Category::Filters,
    help: "Three band-pass filters set to vowel formants. Sweep Vowel from A through E, I, O to U for talking synths and wah.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Audio), port("vowel", "Vowel CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob("vowel", "Vowel (A–U)", 0.0, 4.0, 0.0, ""),
        knob("q", "Sharpness", 1.0, 20.0, 8.0, ""),
        knob("shift", "Shift", -12.0, 12.0, 0.0, "st"),
    ],
    make: |sr| Box::new(Formant { sr, f: [[Svf::default(); 3]; MAX_VOICES] }),
};

const VOWELS: [[f32; 3]; 5] = [
    [730.0, 1090.0, 2440.0],
    [530.0, 1840.0, 2480.0],
    [270.0, 2290.0, 3010.0],
    [570.0, 840.0, 2410.0],
    [300.0, 870.0, 2240.0],
];

struct Formant {
    sr: f32,
    f: [[Svf; 3]; MAX_VOICES],
}

impl Module for Formant {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let v = (io.knob(0, c) + io.input(1, c) * 4.0).clamp(0.0, 4.0);
            let i = (v.floor() as usize).min(3);
            let fr = v - i as f32;
            let shift = (io.knob(2, c) / 12.0).exp2();
            let q = io.knob(1, c);
            let x = io.input(0, c);
            let mut y = 0.0;
            for k in 0..3 {
                let f = (VOWELS[i][k] + (VOWELS[i + 1][k] - VOWELS[i][k]) * fr) * shift;
                let o = self.f[c][k].run(x, f, q, self.sr);
                y += o.bp * [1.0, 0.6, 0.35][k];
            }
            io.set(0, c, y * 1.5);
        }
    }
}
