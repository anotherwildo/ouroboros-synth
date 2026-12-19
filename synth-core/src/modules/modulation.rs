//! Envelopes, VCAs, slew and envelope followers.

use crate::dsp::*;
use crate::module::*;

// ------------------------------------------------------------- ADSR

pub static ADSR: ModuleDesc = ModuleDesc {
    kind: "adsr",
    name: "ADSR envelope",
    category: Category::Modulation,
    help: "Attack, decay, sustain, release. Starts on the gate (and again on Retrigger), with velocity scaling and an end-of-cycle trigger.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[port("gate", "Gate", Signal::Gate), port("retrig", "Retrigger", Signal::Gate), port("vel", "Velocity", Signal::Cv)],
    outputs: &[port("env", "Env", Signal::Cv), port("inv", "Inverted", Signal::Cv), port("eoc", "End", Signal::Gate)],
    knobs: &[
        knob_log("a", "Attack", 0.0005, 10.0, 0.005, "s"),
        knob_log("d", "Decay", 0.001, 10.0, 0.3, "s"),
        knob("s", "Sustain", 0.0, 1.0, 0.6, ""),
        knob_log("r", "Release", 0.001, 15.0, 0.4, "s"),
        knob("vel", "Velocity amount", 0.0, 1.0, 0.5, ""),
        switch("curve", "Curve", &["Exponential", "Linear"], 0.0),
    ],
    make: |sr| Box::new(Adsr { sr, st: [0; MAX_VOICES], v: [0.0; MAX_VOICES], g: [Edge::default(); MAX_VOICES], rt: [Edge::default(); MAX_VOICES], eoc: [0; MAX_VOICES] }),
};

struct Adsr {
    sr: f32,
    /// 0 idle, 1 attack, 2 decay/sustain, 3 release
    st: [u8; MAX_VOICES],
    v: Lane,
    g: [Edge; MAX_VOICES],
    rt: [Edge; MAX_VOICES],
    eoc: [u32; MAX_VOICES],
}

impl Module for Adsr {
    fn process(&mut self, io: &mut Io) {
        let sr = self.sr;
        for c in 0..io.nch {
            let gin = io.input(0, c);
            let rise = self.g[c].rise(gin);
            let held = self.g[c].high();
            if rise || (held && self.rt[c].rise(io.input(1, c))) {
                self.st[c] = 1;
            } else if !held && (self.st[c] == 1 || self.st[c] == 2) {
                self.st[c] = 3;
            }
            let lin = io.knob(5, c) > 0.5;
            let (a, d, s, r) = (io.knob(0, c), io.knob(1, c), io.knob(2, c), io.knob(3, c));
            let v = &mut self.v[c];
            match self.st[c] {
                1 => {
                    if lin {
                        *v += 1.0 / (a * sr).max(1.0);
                    } else {
                        *v += (1.3 - *v) * coef(a / 1.2, sr);
                    }
                    if *v >= 1.0 {
                        *v = 1.0;
                        self.st[c] = 2;
                    }
                }
                2 => {
                    if lin {
                        *v = (*v - 1.0 / (d * sr).max(1.0)).max(s);
                    } else {
                        *v += (s - *v) * coef(d / 4.0, sr);
                    }
                }
                3 => {
                    if lin {
                        *v -= 1.0 / (r * sr).max(1.0);
                    } else {
                        *v += (0.0 - *v) * coef(r / 4.0, sr);
                    }
                    if *v <= 1e-4 {
                        *v = 0.0;
                        self.st[c] = 0;
                        self.eoc[c] = (sr * 0.002) as u32;
                    }
                }
                _ => *v = 0.0,
            }
            let va = io.knob(4, c);
            let vel = io.input_or(2, c, 1.0);
            let out = *v * (1.0 - va + va * vel);
            io.set(0, c, out);
            io.set(1, c, 1.0 - out);
            io.set(2, c, if self.eoc[c] > 0 { 1.0 } else { 0.0 });
            self.eoc[c] = self.eoc[c].saturating_sub(1);
        }
    }
}

// ------------------------------------------------------------- function / looping AD

pub static FUNCTION: ModuleDesc = ModuleDesc {
    kind: "function",
    name: "Function (looping AD)",
    category: Category::Modulation,
    help: "A rise-and-fall shape started by a trigger. Turn Loop on and it cycles by itself, from slow LFO to audio rate. Shape bends both slopes.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("trig", "Trigger", Signal::Gate), port("time", "Time CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Cv), port("eoc", "End", Signal::Gate), port("eor", "End of rise", Signal::Gate)],
    knobs: &[
        knob_log("rise", "Rise", 0.0005, 10.0, 0.05, "s"),
        knob_log("fall", "Fall", 0.0005, 10.0, 0.3, "s"),
        knob("shape", "Shape", -1.0, 1.0, 0.0, ""),
        switch("loop", "Loop", &["Off", "On"], 0.0),
    ],
    make: |sr| Box::new(Function { sr, ph: [0.0; MAX_VOICES], st: [0; MAX_VOICES], e: [Edge::default(); MAX_VOICES] }),
};

struct Function {
    sr: f32,
    ph: Lane,
    st: [u8; MAX_VOICES],
    e: [Edge; MAX_VOICES],
}

impl Module for Function {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            if self.e[c].rise(io.input(0, c)) || (self.st[c] == 0 && io.knob(3, c) > 0.5) {
                self.st[c] = 1;
                if self.ph[c] <= 0.0 {
                    self.ph[c] = 0.0;
                }
            }
            let tscale = (-io.input(1, c)).exp2();
            let mut eoc = 0.0;
            let mut eor = 0.0;
            match self.st[c] {
                1 => {
                    self.ph[c] += 1.0 / (io.knob(0, c) * tscale * self.sr).max(1.0);
                    if self.ph[c] >= 1.0 {
                        self.ph[c] = 1.0;
                        self.st[c] = 2;
                        eor = 1.0;
                    }
                }
                2 => {
                    self.ph[c] -= 1.0 / (io.knob(1, c) * tscale * self.sr).max(1.0);
                    if self.ph[c] <= 0.0 {
                        self.ph[c] = 0.0;
                        self.st[c] = 0;
                        eoc = 1.0;
                    }
                }
                _ => {}
            }
            let sh = io.knob(2, c);
            let x = self.ph[c];
            let y = if sh >= 0.0 { x.powf(1.0 + sh * 3.0) } else { 1.0 - (1.0 - x).powf(1.0 - sh * 3.0) };
            io.set(0, c, y);
            io.set(1, c, eoc);
            io.set(2, c, eor);
        }
    }
}

// ------------------------------------------------------------- VCA

pub static VCA: ModuleDesc = ModuleDesc {
    kind: "vca",
    name: "VCA",
    category: Category::Modulation,
    help: "Sets the level of a signal from a control voltage (usually an envelope). With nothing in CV, Gain alone sets the level.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "In", Signal::Audio), port("cv", "CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[knob("gain", "Gain", 0.0, 2.0, 1.0, ""), switch("resp", "Response", &["Linear", "Exponential"], 0.0)],
    make: |_| Box::new(Vca),
};

struct Vca;

impl Module for Vca {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let mut cv = io.input_or(1, c, 1.0).max(0.0);
            if io.knob(1, c) > 0.5 {
                cv *= cv;
            }
            let v = io.input(0, c) * cv * io.knob(0, c);
            io.set(0, c, v);
        }
    }
}

// ------------------------------------------------------------- slew

pub static SLEW: ModuleDesc = ModuleDesc {
    kind: "slew",
    name: "Slew (glide)",
    category: Category::Modulation,
    help: "Smooths a signal: separate rise and fall times. Put it on Pitch for portamento, or on a stepped sequence for smooth curves.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "In", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Cv)],
    knobs: &[knob_log("rise", "Rise", 0.0005, 5.0, 0.1, "s"), knob_log("fall", "Fall", 0.0005, 5.0, 0.1, "s")],
    make: |sr| Box::new(Slew { sr, v: [0.0; MAX_VOICES] }),
};

struct Slew {
    sr: f32,
    v: Lane,
}

impl Module for Slew {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let x = io.input(0, c);
            let t = if x > self.v[c] { io.knob(0, c) } else { io.knob(1, c) };
            self.v[c] += (x - self.v[c]) * coef(t / 3.0, self.sr);
            io.set(0, c, self.v[c]);
        }
    }
}

// ------------------------------------------------------------- envelope follower

pub static FOLLOWER: ModuleDesc = ModuleDesc {
    kind: "follower",
    name: "Envelope follower",
    category: Category::Modulation,
    help: "Turns the loudness of any audio into a control signal, and a gate when it passes the threshold. Make a filter open as you pick harder on the guitar.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Audio)],
    outputs: &[port("env", "Env", Signal::Cv), port("gate", "Gate", Signal::Gate)],
    knobs: &[
        knob_log("attack", "Attack", 0.0005, 1.0, 0.005, "s"),
        knob_log("release", "Release", 0.005, 3.0, 0.15, "s"),
        knob("gain", "Gain", 0.0, 10.0, 2.0, ""),
        knob("thresh", "Threshold", 0.0, 1.0, 0.2, ""),
    ],
    make: |sr| Box::new(Follower { sr, v: [0.0; MAX_VOICES] }),
};

struct Follower {
    sr: f32,
    v: Lane,
}

impl Module for Follower {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let x = io.input(0, c).abs() * io.knob(2, c);
            let t = if x > self.v[c] { io.knob(0, c) } else { io.knob(1, c) };
            self.v[c] += (x - self.v[c]) * coef(t, self.sr);
            let e = self.v[c].min(1.5);
            io.set(0, c, e);
            io.set(1, c, if e > io.knob(3, c) { 1.0 } else { 0.0 });
        }
    }
}
