//! Mixers, attenuverters, pan, crossfade, the poly splitter and merger, scope and tuner.

use crate::dsp::*;
use crate::module::*;

pub static MIXER: ModuleDesc = ModuleDesc {
    kind: "mixer",
    name: "Mixer",
    category: Category::Utilities,
    help: "Four inputs into one, each with its own level. Also mixes modulation (add an LFO to an envelope).",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in1", "In 1", Signal::Audio), port("in2", "In 2", Signal::Audio), port("in3", "In 3", Signal::Audio), port("in4", "In 4", Signal::Audio)],
    outputs: &[port("out", "Out", Signal::Audio), port("inv", "Inverted", Signal::Audio)],
    knobs: &[
        knob("l1", "Level 1", 0.0, 1.5, 0.8, ""),
        knob("l2", "Level 2", 0.0, 1.5, 0.8, ""),
        knob("l3", "Level 3", 0.0, 1.5, 0.8, ""),
        knob("l4", "Level 4", 0.0, 1.5, 0.8, ""),
        knob("master", "Master", 0.0, 1.5, 1.0, ""),
    ],
    make: |_| Box::new(Mixer),
};

struct Mixer;

impl Module for Mixer {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let mut s = 0.0;
            for i in 0..4 {
                s += io.input(i, c) * io.knob(i, c);
            }
            s *= io.knob(4, c);
            io.set(0, c, s);
            io.set(1, c, -s);
        }
    }
}

pub static ATTENUVERTER: ModuleDesc = ModuleDesc {
    kind: "atten",
    name: "Attenuverter & offset",
    category: Category::Utilities,
    help: "Scales (and flips, below 0) a signal and adds an offset. With nothing patched in it's a constant: a knob you can patch anywhere.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "In", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Cv)],
    knobs: &[knob("amount", "Amount", -2.0, 2.0, 1.0, ""), knob("offset", "Offset", -5.0, 5.0, 0.0, "")],
    make: |_| Box::new(Atten),
};

struct Atten;

impl Module for Atten {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let v = io.input(0, c) * io.knob(0, c) + io.knob(1, c);
            io.set(0, c, v);
        }
    }
}

pub static PAN: ModuleDesc = ModuleDesc {
    kind: "pan",
    name: "Pan",
    category: Category::Utilities,
    help: "Places a mono signal in the stereo field (equal power). In poly mode, Spread fans the voices out left to right.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "In", Signal::Audio), port("pan", "Pan CV", Signal::Cv)],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[knob("pan", "Pan", -1.0, 1.0, 0.0, ""), knob("spread", "Voice spread", 0.0, 1.0, 0.5, "")],
    make: |_| Box::new(Pan),
};

struct Pan;

impl Module for Pan {
    fn process(&mut self, io: &mut Io) {
        let n = io.nch.max(1) as f32;
        for c in 0..io.nch {
            let spread = if io.nch > 1 { (c as f32 / (n - 1.0) * 2.0 - 1.0) * io.knob(1, c) } else { 0.0 };
            let p = (io.knob(0, c) + io.input(1, c) + spread).clamp(-1.0, 1.0);
            let a = (p + 1.0) * std::f32::consts::FRAC_PI_4;
            let x = io.input(0, c);
            io.set(0, c, x * a.cos());
            io.set(1, c, x * a.sin());
        }
    }
}

pub static XFADE: ModuleDesc = ModuleDesc {
    kind: "xfade",
    name: "Crossfade",
    category: Category::Utilities,
    help: "Blends between A and B. Mix 0 is all A, 1 is all B; patch an LFO into Mix CV to morph.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("a", "A", Signal::Audio), port("b", "B", Signal::Audio), port("mix", "Mix CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[knob("mix", "Mix", 0.0, 1.0, 0.5, "")],
    make: |_| Box::new(Xfade),
};

struct Xfade;

impl Module for Xfade {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let m = (io.knob(0, c) + io.input(2, c)).clamp(0.0, 1.0);
            let v = io.input(0, c) * (1.0 - m) + io.input(1, c) * m;
            io.set(0, c, v);
        }
    }
}

pub static SPLIT: ModuleDesc = ModuleDesc {
    kind: "split",
    name: "Poly to mono",
    category: Category::Utilities,
    help: "Takes a poly signal apart: one output per voice (1–8), for sending each voice somewhere different, like separate CV outs.",
    poly: false,
    poly_switchable: false,
    voice_inputs: true,
    width: 2,
    inputs: &[port("in", "Poly in", Signal::Audio)],
    outputs: &[
        port("v1", "Voice 1", Signal::Audio),
        port("v2", "Voice 2", Signal::Audio),
        port("v3", "Voice 3", Signal::Audio),
        port("v4", "Voice 4", Signal::Audio),
        port("v5", "Voice 5", Signal::Audio),
        port("v6", "Voice 6", Signal::Audio),
        port("v7", "Voice 7", Signal::Audio),
        port("v8", "Voice 8", Signal::Audio),
    ],
    knobs: &[],
    make: |_| Box::new(Split),
};

struct Split;

impl Module for Split {
    fn process(&mut self, io: &mut Io) {
        for v in 0..8 {
            let x = io.input(0, v);
            io.set(v, 0, x);
        }
    }
}

pub static MERGE: ModuleDesc = ModuleDesc {
    kind: "merge",
    name: "Mono to poly",
    category: Category::Utilities,
    help: "Builds a poly signal from separate mono ones: input 1 becomes voice 1, and so on.",
    poly: true,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[
        port("v1", "Voice 1", Signal::Audio),
        port("v2", "Voice 2", Signal::Audio),
        port("v3", "Voice 3", Signal::Audio),
        port("v4", "Voice 4", Signal::Audio),
        port("v5", "Voice 5", Signal::Audio),
        port("v6", "Voice 6", Signal::Audio),
        port("v7", "Voice 7", Signal::Audio),
        port("v8", "Voice 8", Signal::Audio),
    ],
    outputs: &[port("out", "Poly out", Signal::Audio)],
    knobs: &[],
    make: |_| Box::new(Merge),
};

struct Merge;

impl Module for Merge {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let x = if c < 8 { io.input(c, c) } else { 0.0 };
            io.set(0, c, x);
        }
    }
}

// ------------------------------------------------------------- scope

const SCOPE_N: usize = 256;

pub static SCOPE: ModuleDesc = ModuleDesc {
    kind: "scope",
    name: "Scope",
    category: Category::Utilities,
    help: "Draws two signals so you can see what a patch is doing. Time sets how much it shows; it triggers on rising zero crossings of input 1.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 4,
    inputs: &[port("a", "In 1", Signal::Audio), port("b", "In 2", Signal::Audio)],
    outputs: &[port("a", "Thru 1", Signal::Audio), port("b", "Thru 2", Signal::Audio)],
    knobs: &[knob_log("time", "Time", 0.002, 2.0, 0.02, "s")],
    make: |sr| Box::new(Scope { sr, a: [0.0; SCOPE_N], b: [0.0; SCOPE_N], shown_a: [0.0; SCOPE_N], shown_b: [0.0; SCOPE_N], i: SCOPE_N, acc: 0.0, last: 0.0, wait: 0 }),
};

struct Scope {
    sr: f32,
    a: [f32; SCOPE_N],
    b: [f32; SCOPE_N],
    shown_a: [f32; SCOPE_N],
    shown_b: [f32; SCOPE_N],
    i: usize,
    acc: f32,
    last: f32,
    wait: u32,
}

impl Module for Scope {
    fn process(&mut self, io: &mut Io) {
        let (x, y) = (io.input(0, 0), io.input(1, 0));
        io.set(0, 0, x);
        io.set(1, 0, y);
        let per = (io.knob(0, 0) * self.sr / SCOPE_N as f32).max(1.0);
        if self.i >= SCOPE_N {
            // wait for a rising zero crossing (or give up after a while)
            self.wait += 1;
            if (self.last <= 0.0 && x > 0.0) || self.wait as f32 > self.sr * 0.1 {
                self.i = 0;
                self.acc = 0.0;
                self.wait = 0;
            }
        } else {
            self.acc += 1.0;
            if self.acc >= per {
                self.acc -= per;
                self.a[self.i] = x;
                self.b[self.i] = y;
                self.i += 1;
                if self.i == SCOPE_N {
                    self.shown_a = self.a;
                    self.shown_b = self.b;
                }
            }
        }
        self.last = x;
    }
    fn display(&self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.shown_a);
        out.extend_from_slice(&self.shown_b);
    }
}

// ------------------------------------------------------------- tuner

pub static TUNER: ModuleDesc = ModuleDesc {
    kind: "tuner",
    name: "Tuner",
    category: Category::Utilities,
    help: "Shows the note and how many cents sharp or flat the input is. Use it to tune oscillators, the string model, or your Eurorack's CV calibration.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Audio)],
    outputs: &[port("pitch", "Pitch", Signal::Pitch)],
    knobs: &[],
    make: |sr| Box::new(Tuner { sr, last: 0.0, since: 0.0, periods: [0.0; 8], k: 0, hz: 0.0, lp: 0.0 }),
};

struct Tuner {
    sr: f32,
    last: f32,
    since: f32,
    periods: [f32; 8],
    k: usize,
    hz: f32,
    lp: f32,
}

impl Module for Tuner {
    fn process(&mut self, io: &mut Io) {
        // zero-crossing period, after a gentle low-pass, averaged
        let x = io.input(0, 0);
        self.lp += (x - self.lp) * 0.2;
        self.since += 1.0;
        if self.last <= 0.0 && self.lp > 0.0 && self.since > 8.0 {
            let frac = self.last / (self.last - self.lp);
            let p = self.since - 1.0 + frac;
            self.periods[self.k % 8] = p;
            self.k += 1;
            self.since = 1.0 - frac;
            let mut v = self.periods;
            v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let med = (v[3] + v[4]) * 0.5;
            if med > 0.0 {
                self.hz = self.sr / med;
            }
        }
        self.last = self.lp;
        let pitch = if self.hz > 0.0 { (self.hz / C4).log2() } else { 0.0 };
        io.set(0, 0, pitch);
    }
    fn display(&self, out: &mut Vec<f32>) {
        out.push(self.hz);
    }
}
