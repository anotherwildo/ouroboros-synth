//! Effects. The 18 looper effects come from Ouroboros itself; the synth-only
//! ones (wavefolder, ring modulator, stereo delay) are here.

use crate::dsp::*;
use crate::module::*;
use crate::ouroboros_fx::{FxKind, FxSettings, FxUnit};

const FX_NAMES: [&str; 18] = [
    "Low-pass", "High-pass", "Band-pass", "Isolator", "Phaser", "Flanger", "Chorus", "Tremolo", "Slicer",
    "Delay", "Tape echo", "Reverb", "Beat repeat", "Pitch shift", "Octave", "Distortion", "Lo-fi", "Compressor",
];

pub static LOOPER_FX: ModuleDesc = ModuleDesc {
    kind: "looper_fx",
    name: "Ouroboros FX",
    category: Category::Effects,
    help: "Any of the looper's 18 effects (filters, phaser, flanger, chorus, tremolo, slicer, delay, tape echo, reverb, beat repeat, pitch shift, octave, distortion, lo-fi, compressor), with the same sound as in Ouroboros. Tempo effects follow the clock. A and B are the effect's two knobs.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[
        switch("type", "Effect", &FX_NAMES, 11.0),
        knob("a", "A", 0.0, 1.0, 0.5, ""),
        knob("b", "B", 0.0, 1.0, 0.4, ""),
        knob("mix", "Mix", 0.0, 1.0, 0.4, ""),
    ],
    make: |sr| Box::new(LooperFx { unit: FxUnit::new(sr) }),
};

struct LooperFx {
    unit: FxUnit,
}

impl Module for LooperFx {
    fn process(&mut self, io: &mut Io) {
        let kind = FxKind::ALL[(io.knob(0, 0).round() as usize).min(17)];
        let s = FxSettings { on: true, kind, a: io.knob(1, 0), b: io.knob(2, 0), mix: io.knob(3, 0) };
        let mut l = [io.input(0, 0)];
        let mut r = [io.input_or(1, 0, l[0])];
        self.unit.process(&s, &mut l, &mut r, io.ctx.bpm as f64, io.ctx.beat);
        io.set(0, 0, l[0]);
        io.set(1, 0, r[0]);
    }
}

// ------------------------------------------------------------- wavefolder

pub static FOLDER: ModuleDesc = ModuleDesc {
    kind: "folder",
    name: "Wavefolder",
    category: Category::Effects,
    help: "West-coast wavefolding: as Fold rises, the wave folds back on itself and grows bright overtones. Try a sine or triangle in, and Fold from an envelope.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Audio), port("fold", "Fold CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob("fold", "Fold", 1.0, 10.0, 2.0, ""),
        knob("bias", "Symmetry", -1.0, 1.0, 0.0, ""),
        switch("type", "Type", &["Fold", "Soft clip", "Hard clip", "Rectify"], 0.0),
        knob("mix", "Mix", 0.0, 1.0, 1.0, ""),
    ],
    make: |_| Box::new(Folder { dc: [(0.0, 0.0); MAX_VOICES] }),
};

struct Folder {
    dc: [(f32, f32); MAX_VOICES],
}

impl Module for Folder {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let x = io.input(0, c);
            let g = (io.knob(0, c) + io.input(1, c) * 5.0).clamp(0.5, 20.0);
            let u = x * g + io.knob(1, c);
            let y = match io.knob(2, c).round() as i32 {
                1 => soft_clip(u),
                2 => u.clamp(-1.0, 1.0),
                3 => u.abs() * 2.0 - 1.0,
                _ => {
                    // triangle fold: maps any value back into −1..1
                    let t = (u + 1.0) * 0.25;
                    let f = t - t.floor();
                    4.0 * (f - 0.5).abs() - 1.0
                }
            };
            let (x1, y1) = self.dc[c];
            let o = y - x1 + 0.995 * y1;
            self.dc[c] = (y, o);
            let m = io.knob(3, c);
            io.set(0, c, x * (1.0 - m) + o * m * 0.8);
        }
    }
}

// ------------------------------------------------------------- ring modulator

pub static RINGMOD: ModuleDesc = ModuleDesc {
    kind: "ringmod",
    name: "Ring modulator",
    category: Category::Effects,
    help: "Multiplies two signals for clangorous, bell-like sum and difference tones. With nothing in Carrier it uses its own sine at Frequency.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Audio), port("car", "Carrier", Signal::Audio), port("pitch", "Carrier pitch", Signal::Pitch)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[knob_log("freq", "Frequency", 1.0, 5000.0, 440.0, "Hz"), knob("mix", "Mix", 0.0, 1.0, 1.0, "")],
    make: |sr| Box::new(RingMod { sr, ph: [0.0; MAX_VOICES] }),
};

struct RingMod {
    sr: f32,
    ph: Lane,
}

impl Module for RingMod {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let car = if io.connected[1] {
                io.input(1, c)
            } else {
                let f = io.knob(0, c) * io.input(2, c).exp2();
                self.ph[c] = (self.ph[c] + f / self.sr).fract();
                sin01(self.ph[c])
            };
            let x = io.input(0, c);
            let m = io.knob(1, c);
            io.set(0, c, x * (1.0 - m) + x * car * m);
        }
    }
}

// ------------------------------------------------------------- stereo delay

pub static DELAY: ModuleDesc = ModuleDesc {
    kind: "delay",
    name: "Stereo delay",
    category: Category::Effects,
    help: "A tempo-synced stereo delay with ping-pong, a filter in the feedback, and a Feedback input for dub-style throws.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 4,
    inputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio), port("fb", "Feedback CV", Signal::Cv)],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[
        switch("div", "Time", &DIVISIONS, 7.0),
        knob("fb", "Feedback", 0.0, 1.0, 0.45, ""),
        knob_log("tone", "Tone", 500.0, 16_000.0, 4000.0, "Hz"),
        switch("pp", "Ping-pong", &["Off", "On"], 1.0),
        knob("mix", "Mix", 0.0, 1.0, 0.35, ""),
    ],
    make: |sr| Box::new(Delay { sr, l: Ring::new((sr * 8.5) as usize), r: Ring::new((sr * 8.5) as usize), lp: [0.0; 2], t: 0.0 }),
};

struct Delay {
    sr: f32,
    l: Ring,
    r: Ring,
    lp: [f32; 2],
    t: f32,
}

impl Module for Delay {
    fn process(&mut self, io: &mut Io) {
        let target = (division(io.knob(0, 0)) * 60.0 / io.ctx.bpm.max(20.0) as f64) as f32 * self.sr;
        let target = target.min(self.sr * 8.0);
        if self.t == 0.0 {
            self.t = target;
        }
        self.t += (target - self.t) * 0.0005;
        let fb = (io.knob(1, 0) + io.input(2, 0)).clamp(0.0, 1.05);
        let a = coef(1.0 / (std::f32::consts::TAU * io.knob(2, 0)), self.sr);
        let xl = io.input(0, 0);
        let xr = io.input_or(1, 0, xl);
        let dl = self.l.read(self.t);
        let dr = self.r.read(self.t);
        self.lp[0] += (dl - self.lp[0]) * a;
        self.lp[1] += (dr - self.lp[1]) * a;
        let pp = io.knob(3, 0) > 0.5;
        if pp {
            self.l.push(soft_clip((xl + xr) * 0.5 + self.lp[1] * fb));
            self.r.push(soft_clip(self.lp[0] * fb));
        } else {
            self.l.push(soft_clip(xl + self.lp[0] * fb));
            self.r.push(soft_clip(xr + self.lp[1] * fb));
        }
        let m = io.knob(4, 0);
        io.set(0, 0, xl * (1.0 - m) + dl * m);
        io.set(1, 0, xr * (1.0 - m) + dr * m);
    }
}
