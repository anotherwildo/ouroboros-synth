//! Oscillators, noise and LFOs.

use crate::dsp::*;
use crate::module::*;

// ------------------------------------------------------------- VCO

pub static VCO: ModuleDesc = ModuleDesc {
    kind: "vco",
    name: "VCO",
    category: Category::Sources,
    help: "An analog-style oscillator with band-limited saw, pulse, triangle, sine and sub outputs. Exponential FM, through-zero-ish linear FM, PWM and hard sync.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[
        port("pitch", "Pitch", Signal::Pitch),
        port("fm", "Exp FM", Signal::Cv),
        port("lfm", "Lin FM", Signal::Audio),
        port("pwm", "PWM", Signal::Cv),
        port("sync", "Sync", Signal::Audio),
    ],
    outputs: &[
        port("saw", "Saw", Signal::Audio),
        port("pulse", "Pulse", Signal::Audio),
        port("tri", "Triangle", Signal::Audio),
        port("sine", "Sine", Signal::Audio),
        port("sub", "Sub", Signal::Audio),
    ],
    knobs: &[
        knob("octave", "Octave", -4.0, 4.0, 0.0, "oct"),
        knob("tune", "Tune", -12.0, 12.0, 0.0, "st"),
        knob("fine", "Fine", -100.0, 100.0, 0.0, "ct"),
        knob("pw", "Pulse width", 0.05, 0.95, 0.5, ""),
        knob("fm", "FM amount", 0.0, 4.0, 1.0, "oct"),
        knob("lfm", "Lin FM", 0.0, 4.0, 0.0, ""),
        knob("drift", "Drift", 0.0, 1.0, 0.1, ""),
    ],
    make: |sr| Box::new(Vco { sr, ph: [0.0; MAX_VOICES], sub: [false; MAX_VOICES], last_sync: [0.0; MAX_VOICES], drift: [0.0; MAX_VOICES], rng: Rng::new(0x1234_5678) }),
};

struct Vco {
    sr: f32,
    ph: Lane,
    sub: [bool; MAX_VOICES],
    last_sync: Lane,
    drift: Lane,
    rng: Rng,
}

impl Module for Vco {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            // slow random drift per voice, like analog oscillators
            let dr = io.knob(6, c);
            self.drift[c] += (self.rng.bi() * 0.02 - self.drift[c]) * 0.0002;
            let pitch = io.input(0, c)
                + io.knob(0, c).round()
                + (io.knob(1, c) + io.knob(2, c) / 100.0) / 12.0
                + io.input(1, c) * io.knob(4, c)
                + self.drift[c] * dr * 0.1;
            let mut f = hz(pitch);
            f += io.input(2, c) * io.knob(5, c) * f;
            let dt = (f / self.sr).clamp(-0.45, 0.45);
            let s = io.input(4, c);
            if io.connected[4] && s > 0.0 && self.last_sync[c] <= 0.0 {
                self.ph[c] = 0.0;
            }
            self.last_sync[c] = s;
            let mut p = self.ph[c] + dt;
            if p >= 1.0 {
                p -= 1.0;
                self.sub[c] = !self.sub[c];
            } else if p < 0.0 {
                p += 1.0;
            }
            self.ph[c] = p;
            let adt = dt.abs().max(1e-6);
            let saw = 2.0 * p - 1.0 - polyblep(p, adt);
            let pw = (io.knob(3, c) + io.input(3, c) * 0.45).clamp(0.03, 0.97);
            let mut pulse = if p < pw { 1.0 } else { -1.0 };
            pulse += polyblep(p, adt) - polyblep((p - pw).rem_euclid(1.0), adt);
            let tri = 1.0 - 4.0 * (p - 0.5).abs();
            let sine = sin01(p);
            let sub = if self.sub[c] { 0.8 } else { -0.8 };
            io.set(0, c, saw * 0.8);
            io.set(1, c, pulse * 0.8);
            io.set(2, c, tri * 0.8);
            io.set(3, c, sine * 0.8);
            io.set(4, c, sub);
        }
    }
}

// ------------------------------------------------------------- supersaw

pub static SUPERSAW: ModuleDesc = ModuleDesc {
    kind: "supersaw",
    name: "Supersaw",
    category: Category::Sources,
    help: "Seven detuned saws for trance leads and huge pads. Detune spreads them, Mix balances the centre saw against the others, Stereo spreads them left and right.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("detune", "Detune CV", Signal::Cv)],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[
        knob("octave", "Octave", -4.0, 4.0, 0.0, "oct"),
        knob("detune", "Detune", 0.0, 1.0, 0.35, ""),
        knob("mix", "Mix", 0.0, 1.0, 0.7, ""),
        knob("stereo", "Stereo", 0.0, 1.0, 0.7, ""),
    ],
    make: |sr| {
        let mut ph = [[0.0f32; 7]; MAX_VOICES];
        let mut r = Rng::new(99);
        for v in ph.iter_mut() {
            for p in v.iter_mut() {
                *p = r.unit();
            }
        }
        Box::new(Supersaw { sr, ph })
    },
};

struct Supersaw {
    sr: f32,
    ph: [[f32; 7]; MAX_VOICES],
}

const SS_DETUNE: [f32; 7] = [0.0, -0.110_023, 0.106_174, -0.062_919, 0.059_766, -0.019_513, 0.017_825];
const SS_PAN: [f32; 7] = [0.0, -1.0, 1.0, -0.6, 0.6, -0.3, 0.3];

impl Module for Supersaw {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let base = hz(io.input(0, c) + io.knob(0, c).round());
            let det = (io.knob(1, c) + io.input(1, c)).clamp(0.0, 1.0);
            let mix = io.knob(2, c);
            let st = io.knob(3, c);
            let (mut l, mut r) = (0.0, 0.0);
            for k in 0..7 {
                let f = base * (1.0 + SS_DETUNE[k] * det * det);
                let dt = (f / self.sr).min(0.45);
                let mut p = self.ph[c][k] + dt;
                if p >= 1.0 {
                    p -= 1.0;
                }
                self.ph[c][k] = p;
                let s = (2.0 * p - 1.0 - polyblep(p, dt)) * if k == 0 { 1.0 - mix * 0.5 } else { mix * 0.45 };
                let pan = SS_PAN[k] * st;
                l += s * (1.0 - pan) * 0.5;
                r += s * (1.0 + pan) * 0.5;
            }
            io.set(0, c, l * 0.6);
            io.set(1, c, r * 0.6);
        }
    }
}

// ------------------------------------------------------------- noise

pub static NOISE: ModuleDesc = ModuleDesc {
    kind: "noise",
    name: "Noise",
    category: Category::Sources,
    help: "White, pink and brown noise, plus slow random wander.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 2,
    inputs: &[],
    outputs: &[
        port("white", "White", Signal::Audio),
        port("pink", "Pink", Signal::Audio),
        port("brown", "Brown", Signal::Audio),
        port("wander", "Wander", Signal::Cv),
    ],
    knobs: &[knob("level", "Level", 0.0, 1.0, 0.7, "")],
    make: |_| Box::new(Noise { rng: Rng::new(0xBEEF), pink: [[0.0; 7]; MAX_VOICES], brown: [0.0; MAX_VOICES], wander: [0.0; MAX_VOICES] }),
};

struct Noise {
    rng: Rng,
    pink: [[f32; 7]; MAX_VOICES],
    brown: Lane,
    wander: Lane,
}

impl Module for Noise {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let lv = io.knob(0, c);
            let w = self.rng.bi();
            let b = &mut self.pink[c];
            b[0] = 0.99886 * b[0] + w * 0.0555179;
            b[1] = 0.99332 * b[1] + w * 0.0750759;
            b[2] = 0.96900 * b[2] + w * 0.1538520;
            b[3] = 0.86650 * b[3] + w * 0.3104856;
            b[4] = 0.55000 * b[4] + w * 0.5329522;
            b[5] = -0.7616 * b[5] - w * 0.0168980;
            let pink = (b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362) * 0.11;
            b[6] = w * 0.115926;
            self.brown[c] = (self.brown[c] + w * 0.02) * 0.998;
            self.wander[c] = (self.wander[c] + w * 0.0005).clamp(-1.0, 1.0);
            io.set(0, c, w * lv);
            io.set(1, c, pink * lv);
            io.set(2, c, self.brown[c] * 3.0 * lv);
            io.set(3, c, self.wander[c]);
        }
    }
}

// ------------------------------------------------------------- LFO

pub static LFO: ModuleDesc = ModuleDesc {
    kind: "lfo",
    name: "LFO",
    category: Category::Sources,
    help: "A low-frequency oscillator, free or locked to the tempo. In poly mode every voice gets its own LFO, started on the note when Key reset is on.",
    poly: false,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("rate", "Rate CV", Signal::Cv), port("reset", "Reset", Signal::Gate)],
    outputs: &[
        port("sine", "Sine", Signal::Cv),
        port("tri", "Triangle", Signal::Cv),
        port("saw", "Saw", Signal::Cv),
        port("square", "Square", Signal::Cv),
        port("sh", "Random", Signal::Cv),
    ],
    knobs: &[
        knob_log("rate", "Rate", 0.01, 40.0, 1.0, "Hz"),
        switch("sync", "Sync", &["Free", "Tempo"], 0.0),
        switch("div", "Division", &DIVISIONS, 4.0),
        switch("polarity", "Polarity", &["Bipolar", "Unipolar"], 0.0),
        knob("phase", "Phase", 0.0, 1.0, 0.0, ""),
        switch("keyreset", "Key reset", &["Off", "On"], 0.0),
    ],
    make: |sr| Box::new(Lfo { sr, ph: [0.0; MAX_VOICES], sh: [0.0; MAX_VOICES], rng: Rng::new(77), edge: [Edge::default(); MAX_VOICES] }),
};

struct Lfo {
    sr: f32,
    ph: Lane,
    sh: Lane,
    rng: Rng,
    edge: [Edge; MAX_VOICES],
}

impl Module for Lfo {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let synced = io.knob(1, c) > 0.5;
            let mut p;
            if synced && io.ctx.playing {
                let beats = division(io.knob(2, c));
                p = ((io.ctx.beat / beats).fract() as f32 + io.knob(4, c)).fract();
                let prev = self.ph[c];
                if p < prev {
                    self.sh[c] = self.rng.bi();
                }
            } else {
                let rate = if synced {
                    (io.ctx.bpm / 60.0) / division(io.knob(2, c)) as f32
                } else {
                    io.knob(0, c) * io.input(0, c).exp2()
                };
                p = self.ph[c] + rate / self.sr;
                if p >= 1.0 {
                    p -= 1.0;
                    self.sh[c] = self.rng.bi();
                }
            }
            let key = io.knob(5, c) > 0.5 && io.ctx.voices.voices[c].trig;
            if self.edge[c].rise(io.input(1, c)) || key {
                p = io.knob(4, c);
            }
            self.ph[c] = p;
            let uni = io.knob(3, c) > 0.5;
            let f = |x: f32| if uni { x * 0.5 + 0.5 } else { x };
            io.set(0, c, f(sin01(p)));
            io.set(1, c, f(1.0 - 4.0 * (p - 0.5).abs()));
            io.set(2, c, f(2.0 * p - 1.0));
            io.set(3, c, f(if p < 0.5 { 1.0 } else { -1.0 }));
            io.set(4, c, f(self.sh[c]));
        }
    }
}
