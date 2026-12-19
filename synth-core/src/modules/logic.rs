//! Logic and randomness.

use crate::dsp::*;
use crate::module::*;

pub static SH: ModuleDesc = ModuleDesc {
    kind: "sh",
    name: "Sample & hold",
    category: Category::Logic,
    help: "Grabs the input's value on each trigger and holds it. With nothing patched in, it samples its own white noise: the classic random-filter sound.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "In", Signal::Cv), port("trig", "Trigger", Signal::Gate)],
    outputs: &[port("out", "Out", Signal::Cv)],
    knobs: &[],
    make: |_| Box::new(Sh { v: [0.0; MAX_VOICES], e: [Edge::default(); MAX_VOICES], rng: Rng::new(42) }),
};

struct Sh {
    v: Lane,
    e: [Edge; MAX_VOICES],
    rng: Rng,
}

impl Module for Sh {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let noise = self.rng.bi();
            if self.e[c].rise(io.input(1, c)) {
                self.v[c] = if io.connected[0] { io.input(0, c) } else { noise };
            }
            io.set(0, c, self.v[c]);
        }
    }
}

pub static RANDOM: ModuleDesc = ModuleDesc {
    kind: "random",
    name: "Random",
    category: Category::Logic,
    help: "New random values at Rate, stepped or gliding smoothly between them. In poly mode each voice gets its own.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[],
    outputs: &[port("stepped", "Stepped", Signal::Cv), port("smooth", "Smooth", Signal::Cv), port("trig", "Trigger", Signal::Gate)],
    knobs: &[knob_log("rate", "Rate", 0.05, 50.0, 2.0, "Hz"), knob("range", "Range", 0.0, 1.0, 1.0, "")],
    make: |sr| Box::new(Random { sr, ph: [0.0; MAX_VOICES], a: [0.0; MAX_VOICES], b: [0.0; MAX_VOICES], rng: Rng::new(8) }),
};

struct Random {
    sr: f32,
    ph: Lane,
    a: Lane,
    b: Lane,
    rng: Rng,
}

impl Module for Random {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let mut t = 0.0;
            self.ph[c] += io.knob(0, c) / self.sr;
            if self.ph[c] >= 1.0 {
                self.ph[c] -= 1.0;
                self.a[c] = self.b[c];
                self.b[c] = self.rng.bi();
                t = 1.0;
            }
            let r = io.knob(1, c);
            let x = self.ph[c];
            let s = x * x * (3.0 - 2.0 * x);
            io.set(0, c, self.b[c] * r);
            io.set(1, c, (self.a[c] + (self.b[c] - self.a[c]) * s) * r);
            io.set(2, c, t);
        }
    }
}

pub static LOGIC: ModuleDesc = ModuleDesc {
    kind: "logic",
    name: "Logic",
    category: Category::Logic,
    help: "AND, OR, XOR and NOT of two gates. Combine rhythms: AND of two Euclidean patterns plays only where both hit.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("a", "A", Signal::Gate), port("b", "B", Signal::Gate)],
    outputs: &[port("and", "AND", Signal::Gate), port("or", "OR", Signal::Gate), port("xor", "XOR", Signal::Gate), port("not", "NOT A", Signal::Gate)],
    knobs: &[],
    make: |_| Box::new(Logic),
};

struct Logic;

impl Module for Logic {
    fn process(&mut self, io: &mut Io) {
        let b = |x: bool| if x { 1.0 } else { 0.0 };
        for c in 0..io.nch {
            let (x, y) = (gate(io.input(0, c)), gate(io.input(1, c)));
            io.set(0, c, b(x && y));
            io.set(1, c, b(x || y));
            io.set(2, c, b(x ^ y));
            io.set(3, c, b(!x));
        }
    }
}

pub static COMPARATOR: ModuleDesc = ModuleDesc {
    kind: "comparator",
    name: "Comparator",
    category: Category::Logic,
    help: "A gate that is high while the input is above Threshold, and a trigger each time it crosses up.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "In", Signal::Cv)],
    outputs: &[port("gate", "Gate", Signal::Gate), port("trig", "Trigger", Signal::Gate)],
    knobs: &[knob("thresh", "Threshold", -1.0, 1.0, 0.0, "")],
    make: |_| Box::new(Comparator { last: [false; MAX_VOICES] }),
};

struct Comparator {
    last: [bool; MAX_VOICES],
}

impl Module for Comparator {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let h = io.input(0, c) > io.knob(0, c);
            io.set(0, c, if h { 1.0 } else { 0.0 });
            io.set(1, c, if h && !self.last[c] { 1.0 } else { 0.0 });
            self.last[c] = h;
        }
    }
}

pub static BERNOULLI: ModuleDesc = ModuleDesc {
    kind: "bernoulli",
    name: "Coin toss",
    category: Category::Logic,
    help: "Sends each incoming gate to A or B at random. Probability sets how often it goes to B. Great for ghost notes and fills.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[port("in", "Gate", Signal::Gate)],
    outputs: &[port("a", "A", Signal::Gate), port("b", "B", Signal::Gate)],
    knobs: &[knob("prob", "Probability", 0.0, 1.0, 0.5, "")],
    make: |_| Box::new(Bernoulli { e: Edge::default(), to_b: false, rng: Rng::new(77) }),
};

struct Bernoulli {
    e: Edge,
    to_b: bool,
    rng: Rng,
}

impl Module for Bernoulli {
    fn process(&mut self, io: &mut Io) {
        let x = io.input(0, 0);
        if self.e.rise(x) {
            self.to_b = self.rng.unit() < io.knob(0, 0);
        }
        let h = gate(x);
        io.set(0, 0, if h && !self.to_b { 1.0 } else { 0.0 });
        io.set(1, 0, if h && self.to_b { 1.0 } else { 0.0 });
    }
}
