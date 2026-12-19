//! Advanced voices: wavetable, FM, additive, physical models, granular and sampler.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use crate::dsp::*;
use crate::module::*;

// ------------------------------------------------------------- wavetable

const WT_LEN: usize = 2048;
const WT_FRAMES: usize = 8;
const WT_MIPS: usize = 9;
pub const WT_FRAME_NAMES: [&str; WT_FRAMES] = ["Sine", "Triangle", "Saw", "Square", "Pulse", "Organ", "Vocal", "Glass"];

/// [mip][frame][sample]; mip m keeps harmonics up to 512 >> m.
fn tables() -> &'static Vec<Vec<Vec<f32>>> {
    static T: OnceLock<Vec<Vec<Vec<f32>>>> = OnceLock::new();
    T.get_or_init(|| {
        let spectrum = |frame: usize, h: usize| -> f32 {
            let n = h as f32;
            match frame {
                0 => if h == 1 { 1.0 } else { 0.0 },
                1 => if h % 2 == 1 { (if (h / 2) % 2 == 0 { 1.0 } else { -1.0 }) / (n * n) } else { 0.0 },
                2 => 1.0 / n,
                3 => if h % 2 == 1 { 1.0 / n } else { 0.0 },
                4 => (std::f32::consts::PI * n * 0.2).sin() / n,
                5 => match h { 1 => 1.0, 2 => 0.7, 3 => 0.5, 4 => 0.4, 6 => 0.3, 8 => 0.25, 10 => 0.15, 12 => 0.1, _ => 0.0 },
                6 => {
                    // formant bumps around harmonics 3 and 9
                    let a = (-((n - 3.0) / 1.5).powi(2)).exp() + 0.5 * (-((n - 9.0) / 2.5).powi(2)).exp();
                    a / n.sqrt()
                }
                _ => if h % 3 == 1 { 1.0 / n.powf(0.7) } else { 0.15 / n },
            }
        };
        (0..WT_MIPS)
            .map(|m| {
                let maxh = (512usize >> m).max(1);
                (0..WT_FRAMES)
                    .map(|f| {
                        let mut t = vec![0.0f32; WT_LEN];
                        for h in 1..=maxh {
                            let a = spectrum(f, h);
                            if a == 0.0 {
                                continue;
                            }
                            for (i, s) in t.iter_mut().enumerate() {
                                *s += a * (TAU * h as f32 * i as f32 / WT_LEN as f32).sin();
                            }
                        }
                        let peak = t.iter().fold(0.0f32, |a, &b| a.max(b.abs())).max(1e-6);
                        t.iter_mut().for_each(|s| *s /= peak);
                        t
                    })
                    .collect()
            })
            .collect()
    })
}

pub static WAVETABLE: ModuleDesc = ModuleDesc {
    kind: "wavetable",
    name: "Wavetable",
    category: Category::Voices,
    help: "Morphs smoothly through eight waves (sine, triangle, saw, square, pulse, organ, vocal, glass). Sweep Position with an envelope or LFO. Band-limited at every pitch.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("pos", "Position CV", Signal::Cv), port("fm", "FM", Signal::Audio)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob("octave", "Octave", -4.0, 4.0, 0.0, "oct"),
        knob("tune", "Tune", -12.0, 12.0, 0.0, "st"),
        knob("pos", "Position", 0.0, 1.0, 0.3, ""),
        knob("fm", "FM", 0.0, 2.0, 0.0, ""),
    ],
    make: |sr| {
        tables();
        Box::new(Wavetable { sr, ph: [0.0; MAX_VOICES] })
    },
};

struct Wavetable {
    sr: f32,
    ph: Lane,
}

impl Module for Wavetable {
    fn process(&mut self, io: &mut Io) {
        let t = tables();
        for c in 0..io.nch {
            let f = hz(io.input(0, c) + io.knob(0, c).round() + io.knob(1, c) / 12.0);
            let dt = (f / self.sr).min(0.45);
            let mut p = self.ph[c] + dt;
            if p >= 1.0 {
                p -= 1.0;
            }
            self.ph[c] = p;
            let mut pp = p + io.input(2, c) * io.knob(3, c);
            pp -= pp.floor();
            let allowed = (0.5 / dt).max(1.0);
            let mip = ((512.0 / allowed).log2().ceil().max(0.0) as usize).min(WT_MIPS - 1);
            let pos = (io.knob(2, c) + io.input(1, c)).clamp(0.0, 1.0) * (WT_FRAMES - 1) as f32;
            let f0 = (pos.floor() as usize).min(WT_FRAMES - 2);
            let fr = pos - f0 as f32;
            let x = pp * WT_LEN as f32;
            let i = x as usize % WT_LEN;
            let j = (i + 1) % WT_LEN;
            let xf = x - x.floor();
            let a = &t[mip][f0];
            let b = &t[mip][f0 + 1];
            let sa = a[i] + (a[j] - a[i]) * xf;
            let sb = b[i] + (b[j] - b[i]) * xf;
            io.set(0, c, (sa + (sb - sa) * fr) * 0.8);
        }
    }
}

// ------------------------------------------------------------- FM

pub static FM4: ModuleDesc = ModuleDesc {
    kind: "fm4",
    name: "FM (4 operators)",
    category: Category::Voices,
    help: "A DX-style four-operator FM voice with eight algorithms. Operator 4 has feedback. The modulators' depth follows a built-in decay envelope (Mod decay, Mod sustain) and the Index input; carriers go to the output.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 6,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("gate", "Gate", Signal::Gate), port("index", "Index CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        switch("alg", "Algorithm", &["4>3>2>1", "(3+4)>2>1", "4>3>1 + 2>1", "4>3, 2>1", "(2+3+4)>1", "4>3 + 2 + 1", "4>(1,2,3)", "Organ (all)"], 0.0),
        knob("r1", "Ratio 1", 0.5, 16.0, 1.0, ""),
        knob("r2", "Ratio 2", 0.5, 16.0, 1.0, ""),
        knob("r3", "Ratio 3", 0.5, 16.0, 2.0, ""),
        knob("r4", "Ratio 4", 0.5, 16.0, 1.0, ""),
        knob("l1", "Level 1", 0.0, 1.0, 1.0, ""),
        knob("l2", "Level 2", 0.0, 1.0, 0.6, ""),
        knob("l3", "Level 3", 0.0, 1.0, 0.4, ""),
        knob("l4", "Level 4", 0.0, 1.0, 0.3, ""),
        knob("fb", "Feedback", 0.0, 1.0, 0.1, ""),
        knob("index", "Index", 0.0, 4.0, 1.5, ""),
        knob_log("decay", "Mod decay", 0.01, 10.0, 0.6, "s"),
        knob("sustain", "Mod sustain", 0.0, 1.0, 0.3, ""),
        switch("snap", "Ratios", &["Free", "Snap to ½"], 1.0),
    ],
    make: |sr| Box::new(Fm4 { sr, ph: [[0.0; 4]; MAX_VOICES], fb: [[0.0; 2]; MAX_VOICES], env: [0.0; MAX_VOICES], edge: [Edge::default(); MAX_VOICES] }),
};

struct Fm4 {
    sr: f32,
    ph: [[f32; 4]; MAX_VOICES],
    fb: [[f32; 2]; MAX_VOICES],
    env: Lane,
    edge: [Edge; MAX_VOICES],
}

/// [algorithm] → (mods[dst] = which ops modulate dst, carriers)
const FM_ALGS: [([[bool; 4]; 4], [bool; 4]); 8] = {
    const F: bool = false;
    const T: bool = true;
    [
        ([[F, T, F, F], [F, F, T, F], [F, F, F, T], [F; 4]], [T, F, F, F]),
        ([[F, T, F, F], [F, F, T, T], [F; 4], [F; 4]], [T, F, F, F]),
        ([[F, T, T, F], [F; 4], [F, F, F, T], [F; 4]], [T, F, F, F]),
        ([[F, T, F, F], [F; 4], [F, F, F, T], [F; 4]], [T, F, T, F]),
        ([[F, T, T, T], [F; 4], [F; 4], [F; 4]], [T, F, F, F]),
        ([[F; 4], [F; 4], [F, F, F, T], [F; 4]], [T, T, T, F]),
        ([[F, F, F, T], [F, F, F, T], [F, F, F, T], [F; 4]], [T, T, T, F]),
        ([[F; 4], [F; 4], [F; 4], [F; 4]], [T, T, T, T]),
    ]
};

impl Module for Fm4 {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let alg = (io.knob(0, c).round() as usize).min(7);
            let (mods, car) = FM_ALGS[alg];
            let f = hz(io.input(0, c));
            if self.edge[c].rise(io.input(1, c)) {
                self.env[c] = 1.0;
            }
            let sus = io.knob(12, c);
            self.env[c] += (0.0 - self.env[c]) * coef(io.knob(11, c), self.sr);
            let depth = (sus + (1.0 - sus) * self.env[c]) * (io.knob(10, c) + io.input(2, c) * 2.0).max(0.0);
            let snap = io.knob(13, c) > 0.5;
            let mut out_op = [0.0f32; 4];
            let mut sum = 0.0;
            let mut ncar: f32 = 0.0;
            for op in (0..4).rev() {
                let mut r = io.knob(1 + op, c);
                if snap {
                    r = (r * 2.0).round() / 2.0;
                }
                let p = self.ph[c][op] + f * r / self.sr;
                self.ph[c][op] = p - p.floor();
                let mut m = 0.0;
                for src in 0..4 {
                    if mods[op][src] {
                        m += out_op[src];
                    }
                }
                if op == 3 {
                    m += (self.fb[c][0] + self.fb[c][1]) * 0.5 * io.knob(9, c) * 0.6;
                }
                let level = io.knob(5 + op, c);
                let y = sin01(self.ph[c][op] + m) * level;
                if op == 3 {
                    self.fb[c][1] = self.fb[c][0];
                    self.fb[c][0] = y;
                }
                // as a modulator, its output is scaled by the index and envelope
                out_op[op] = if car[op] { y } else { y * depth };
                if car[op] {
                    sum += y;
                    ncar += 1.0;
                }
            }
            io.set(0, c, sum / ncar.max(1.0) * 0.8);
        }
    }
}

// ------------------------------------------------------------- additive

pub static ADDITIVE: ModuleDesc = ModuleDesc {
    kind: "additive",
    name: "Additive",
    category: Category::Voices,
    help: "Up to 32 sine partials. Brightness tilts them, Odd/Even balances the two sets (hollow / full), Stretch makes them inharmonic like bells and pianos.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("bright", "Brightness CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob("partials", "Partials", 1.0, 32.0, 16.0, ""),
        knob("bright", "Brightness", 0.0, 1.0, 0.5, ""),
        knob("oddeven", "Odd/Even", -1.0, 1.0, 0.0, ""),
        knob("stretch", "Stretch", -0.05, 0.1, 0.0, ""),
    ],
    make: |sr| Box::new(Additive { sr, ph: [[0.0; 32]; MAX_VOICES] }),
};

struct Additive {
    sr: f32,
    ph: [[f32; 32]; MAX_VOICES],
}

impl Module for Additive {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let f = hz(io.input(0, c));
            let n = io.knob(0, c).round().clamp(1.0, 32.0) as usize;
            let br = (io.knob(1, c) + io.input(1, c)).clamp(0.0, 1.0);
            let tilt = 2.5 - 2.3 * br;
            let oe = io.knob(2, c);
            let st = io.knob(3, c);
            let mut s = 0.0;
            let mut norm = 0.0;
            for k in 0..n {
                let h = (k + 1) as f32;
                let fk = f * h * (1.0 + st * (h - 1.0)).max(0.1);
                if fk >= self.sr * 0.45 {
                    break;
                }
                let mut a = h.powf(-tilt);
                if k > 0 {
                    a *= if (k + 1) % 2 == 1 { 1.0 + oe.min(0.0) } else { 1.0 - oe.max(0.0) };
                }
                let p = self.ph[c][k] + fk / self.sr;
                self.ph[c][k] = p - p.floor();
                s += a * sin01(self.ph[c][k]);
                norm += a;
            }
            io.set(0, c, s / norm.max(1.0) * 0.9);
        }
    }
}

// ------------------------------------------------------------- plucked string

const STR_LEN: usize = 4096;

pub static STRING: ModuleDesc = ModuleDesc {
    kind: "string",
    name: "Plucked string",
    category: Category::Voices,
    help: "A Karplus-Strong string, plucked by the gate (or by the Excite input: feed it noise, a drum or your guitar). Sustain sets how long it rings, Damping darkens it as it fades.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("gate", "Pluck", Signal::Gate), port("excite", "Excite", Signal::Audio)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob("sustain", "Sustain", 0.0, 1.0, 0.7, ""),
        knob("damp", "Damping", 0.0, 1.0, 0.4, ""),
        knob("bright", "Pluck brightness", 0.0, 1.0, 0.7, ""),
    ],
    make: |sr| Box::new(KString { sr, bufs: vec![Ring::new(STR_LEN); MAX_VOICES], lp: [0.0; MAX_VOICES], burst: [0; MAX_VOICES], burst_lp: [0.0; MAX_VOICES], edge: [Edge::default(); MAX_VOICES], rng: Rng::new(5), dc: [(0.0, 0.0); MAX_VOICES] }),
};

impl Clone for Ring {
    fn clone(&self) -> Self {
        Ring { buf: self.buf.clone(), pos: self.pos }
    }
}

struct KString {
    sr: f32,
    bufs: Vec<Ring>,
    lp: Lane,
    burst: [u32; MAX_VOICES],
    burst_lp: Lane,
    edge: [Edge; MAX_VOICES],
    rng: Rng,
    dc: [(f32, f32); MAX_VOICES],
}

impl Module for KString {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let f = hz(io.input(0, c)).max(20.0);
            let period = (self.sr / f).min((STR_LEN - 4) as f32);
            if self.edge[c].rise(io.input(1, c)) {
                self.burst[c] = period as u32;
            }
            let mut exc = io.input(2, c);
            if self.burst[c] > 0 {
                self.burst[c] -= 1;
                let br = io.knob(2, c);
                let w = self.rng.bi();
                self.burst_lp[c] += (w - self.burst_lp[c]) * (0.05 + 0.95 * br);
                exc += self.burst_lp[c];
            }
            let fb = 0.9 + 0.0999 * io.knob(0, c).powf(0.3);
            let y = self.bufs[c].read(period - 1.0);
            let d = io.knob(1, c);
            self.lp[c] += (y - self.lp[c]) * (1.0 - d * 0.9);
            self.bufs[c].push(exc + self.lp[c] * fb);
            // DC blocker
            let (x1, y1) = self.dc[c];
            let o = y - x1 + 0.995 * y1;
            self.dc[c] = (y, o);
            io.set(0, c, o.clamp(-2.0, 2.0) * 0.7);
        }
    }
}

// ------------------------------------------------------------- modal drum

pub static MODAL: ModuleDesc = ModuleDesc {
    kind: "modal",
    name: "Modal drum",
    category: Category::Voices,
    help: "Six resonating modes struck by a trigger: membranes (kicks, toms), bars (marimba), bells, wood and metal plates. Sweep bends the pitch down after the hit, Snap adds a noise click.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("trig", "Strike", Signal::Gate), port("vel", "Velocity", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        switch("material", "Material", &["Membrane", "Bar", "Bell", "Wood", "Plate"], 0.0),
        knob("tune", "Tune", -36.0, 24.0, -24.0, "st"),
        knob_log("decay", "Decay", 0.02, 8.0, 0.4, "s"),
        knob("tone", "Tone", 0.0, 1.0, 0.4, ""),
        knob("sweep", "Sweep", 0.0, 2.0, 0.6, "oct"),
        knob("snap", "Snap", 0.0, 1.0, 0.2, ""),
    ],
    make: |sr| Box::new(Modal { sr, ph: [[0.0; 6]; MAX_VOICES], amp: [[0.0; 6]; MAX_VOICES], sweep: [0.0; MAX_VOICES], snap: [0.0; MAX_VOICES], edge: [Edge::default(); MAX_VOICES], rng: Rng::new(11) }),
};

const MODES: [[f32; 6]; 5] = [
    [1.0, 1.59, 2.14, 2.30, 2.65, 2.92],
    [1.0, 2.756, 5.404, 8.933, 13.344, 18.64],
    [1.0, 2.0, 2.4, 3.0, 4.5, 5.33],
    [1.0, 2.57, 4.9, 6.3, 8.1, 9.8],
    [1.0, 1.73, 2.33, 2.88, 3.6, 4.15],
];

struct Modal {
    sr: f32,
    ph: [[f32; 6]; MAX_VOICES],
    amp: [[f32; 6]; MAX_VOICES],
    sweep: Lane,
    snap: Lane,
    edge: [Edge; MAX_VOICES],
    rng: Rng,
}

impl Module for Modal {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let mat = (io.knob(0, c).round() as usize).min(4);
            let tone = io.knob(3, c);
            if self.edge[c].rise(io.input(1, c)) {
                let vel = io.input_or(2, c, 1.0).clamp(0.05, 1.0);
                for k in 0..6 {
                    self.amp[c][k] = vel * (1.0 - (1.0 - tone) * k as f32 / 6.0).max(0.02) / (1.0 + k as f32 * 0.3);
                    self.ph[c][k] = 0.0;
                }
                self.sweep[c] = 1.0;
                self.snap[c] = vel;
            }
            let decay = io.knob(2, c);
            self.sweep[c] *= 1.0 - coef(0.03, self.sr);
            let f = hz(io.input(0, c) + io.knob(1, c) / 12.0 + self.sweep[c] * io.knob(4, c));
            let mut s = 0.0;
            for k in 0..6 {
                let fk = f * MODES[mat][k];
                if fk > self.sr * 0.45 {
                    continue;
                }
                let p = self.ph[c][k] + fk / self.sr;
                self.ph[c][k] = p - p.floor();
                // higher modes die faster
                let d = decay / (1.0 + k as f32 * (0.8 - tone * 0.6));
                self.amp[c][k] *= 1.0 - coef(d, self.sr);
                s += sin01(self.ph[c][k]) * self.amp[c][k];
            }
            self.snap[c] *= 1.0 - coef(0.004, self.sr);
            s += self.rng.bi() * self.snap[c] * io.knob(5, c) * 0.6;
            io.set(0, c, s * 0.8);
        }
    }
}

// ------------------------------------------------------------- granular

const GR_SECONDS: f32 = 4.0;
const GR_MAX: usize = 48;

pub static GRANULAR: ModuleDesc = ModuleDesc {
    kind: "granular",
    name: "Granular",
    category: Category::Voices,
    help: "Sprays short grains from a 4-second buffer. The buffer records the Audio input (freeze it with the Freeze gate) or holds a WAV you load; with neither it uses a built-in pad. Position, size, density, spread and pitch shape the cloud.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 5,
    inputs: &[
        port("in", "Audio", Signal::Audio),
        port("freeze", "Freeze", Signal::Gate),
        port("pitch", "Pitch", Signal::Pitch),
        port("pos", "Position CV", Signal::Cv),
        port("trig", "Grain trigger", Signal::Gate),
    ],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[
        knob("pos", "Position", 0.0, 1.0, 0.3, ""),
        knob_log("size", "Grain size", 0.01, 0.5, 0.12, "s"),
        knob_log("density", "Density", 1.0, 100.0, 20.0, "/s"),
        knob("spread", "Spread", 0.0, 1.0, 0.2, ""),
        knob("pitch", "Pitch", -24.0, 24.0, 0.0, "st"),
        knob("jitter", "Pitch jitter", 0.0, 12.0, 0.0, "st"),
        knob("stereo", "Stereo", 0.0, 1.0, 0.6, ""),
        knob("reverse", "Reverse", 0.0, 1.0, 0.0, ""),
    ],
    make: |sr| Box::new(Granular::new(sr)),
};

#[derive(Clone, Copy, Default)]
struct Grain {
    on: bool,
    pos: f32,
    rate: f32,
    age: f32,
    len: f32,
    pan: f32,
}

struct Granular {
    sr: f32,
    buf: Vec<f32>,
    w: usize,
    loaded: bool,
    grains: [Grain; GR_MAX],
    acc: f32,
    rng: Rng,
    trig: Edge,
}

impl Granular {
    fn new(sr: f32) -> Self {
        let n = (sr * GR_SECONDS) as usize;
        // built-in source: a soft chord pad, so it makes sound straight away
        let mut buf = vec![0.0f32; n];
        for (i, s) in buf.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let env = (t * 3.0).min(1.0) * ((GR_SECONDS - t) * 3.0).min(1.0);
            *s = env
                * 0.25
                * [220.0, 277.18, 329.63, 440.0]
                    .iter()
                    .map(|f| (TAU * f * t).sin() + 0.3 * (TAU * f * 2.003 * t).sin())
                    .sum::<f32>();
        }
        Granular { sr, buf, w: 0, loaded: false, grains: [Grain::default(); GR_MAX], acc: 0.0, rng: Rng::new(3), trig: Edge::default() }
    }

    fn read(&self, pos: f32) -> f32 {
        let n = self.buf.len();
        let p = pos.rem_euclid(n as f32);
        let i = p as usize % n;
        let j = (i + 1) % n;
        let f = p - p.floor();
        self.buf[i] + (self.buf[j] - self.buf[i]) * f
    }
}

impl Module for Granular {
    fn load(&mut self, data: &serde_json::Value) {
        if let Some(path) = data.get("sample").and_then(|v| v.as_str()) {
            if let Ok((s, rate)) = load_wav(path) {
                let step = rate / self.sr;
                let n = self.buf.len();
                for i in 0..n {
                    let x = i as f32 * step;
                    self.buf[i] = s.get(x as usize).copied().unwrap_or(0.0);
                }
                self.loaded = true;
            }
        }
    }

    fn process(&mut self, io: &mut Io) {
        let n = self.buf.len();
        let recording = io.connected[0] && !self.loaded && !gate(io.input(1, 0));
        if recording {
            self.w = (self.w + 1) % n;
            self.buf[self.w] = io.input(0, 0);
        }
        let density = io.knob(2, 0);
        self.acc += density / self.sr;
        let mut spawn = false;
        if io.connected[4] {
            spawn = self.trig.rise(io.input(4, 0));
        } else if self.acc >= 1.0 {
            self.acc -= 1.0;
            spawn = true;
        }
        if spawn {
            if let Some(g) = self.grains.iter_mut().find(|g| !g.on) {
                let pos = (io.knob(0, 0) + io.input(3, 0)).clamp(0.0, 1.0);
                let spread = io.knob(3, 0) * (self.rng.bi());
                let len = io.knob(1, 0) * self.sr;
                let base = if recording { self.w as f32 - len * 2.0 - pos * (n as f32 * 0.9) } else { pos * n as f32 };
                let semis = io.knob(4, 0) + io.input(2, 0) * 12.0 + self.rng.bi() * io.knob(5, 0);
                let mut rate = (semis / 12.0).exp2();
                if self.rng.unit() < io.knob(7, 0) {
                    rate = -rate;
                }
                *g = Grain { on: true, pos: base + spread * n as f32 * 0.25, rate, age: 0.0, len, pan: self.rng.bi() * io.knob(6, 0) };
            }
        }
        let (mut l, mut r) = (0.0, 0.0);
        let mut active = 0.0;
        for gi in 0..GR_MAX {
            let g = self.grains[gi];
            if !g.on {
                continue;
            }
            let s = self.read(g.pos) * hann(g.age / g.len);
            l += s * (1.0 - g.pan) * 0.5;
            r += s * (1.0 + g.pan) * 0.5;
            active += 1.0;
            let g = &mut self.grains[gi];
            g.pos += g.rate;
            g.age += 1.0;
            if g.age >= g.len {
                g.on = false;
            }
        }
        let norm = 1.0 / (1.0 + active * 0.15);
        io.set(0, 0, l * norm * 1.5);
        io.set(1, 0, r * norm * 1.5);
    }
}

// ------------------------------------------------------------- sampler

pub static SAMPLER: ModuleDesc = ModuleDesc {
    kind: "sampler",
    name: "Sampler",
    category: Category::Voices,
    help: "Plays a WAV file across the keyboard (load it from the module's menu). Root sets which note plays it at its own pitch; Start and Loop set where it plays from. With no file it plays a built-in electric piano tone.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 4,
    inputs: &[port("pitch", "Pitch", Signal::Pitch), port("gate", "Gate", Signal::Gate), port("start", "Start CV", Signal::Cv)],
    outputs: &[port("out", "Out", Signal::Audio)],
    knobs: &[
        knob("root", "Root note", 24.0, 96.0, 60.0, ""),
        knob("start", "Start", 0.0, 0.95, 0.0, ""),
        switch("loop", "Loop", &["One shot", "Loop"], 0.0),
        knob("loopstart", "Loop start", 0.0, 0.95, 0.3, ""),
        switch("mode", "Release", &["Play out", "Stop on release"], 0.0),
    ],
    make: |sr| Box::new(Sampler::new(sr)),
};

struct Sampler {
    sr: f32,
    data: Vec<f32>,
    rate: f32,
    pos: [f32; MAX_VOICES],
    on: [bool; MAX_VOICES],
    fade: Lane,
    edge: [Edge; MAX_VOICES],
}

impl Sampler {
    fn new(sr: f32) -> Self {
        // built-in: a two-second electric-piano-like tone at C4
        let n = (sr * 2.0) as usize;
        let f = C4;
        let data = (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let e = (-t * 2.2).exp();
                let bell = (-t * 9.0).exp();
                0.6 * e * ((TAU * f * t).sin() + 0.25 * bell * (TAU * f * 7.0 * t + (TAU * f * t).sin()).sin()) + 0.1 * e * (TAU * f * 2.0 * t).sin()
            })
            .collect();
        Sampler { sr, data, rate: sr, pos: [0.0; MAX_VOICES], on: [false; MAX_VOICES], fade: [1.0; MAX_VOICES], edge: [Edge::default(); MAX_VOICES] }
    }
}

impl Module for Sampler {
    fn load(&mut self, data: &serde_json::Value) {
        if let Some(path) = data.get("sample").and_then(|v| v.as_str()) {
            if let Ok((s, rate)) = load_wav(path) {
                if !s.is_empty() {
                    self.data = s;
                    self.rate = rate;
                }
            }
        }
    }

    fn process(&mut self, io: &mut Io) {
        let n = self.data.len() as f32;
        for c in 0..io.nch {
            let g = io.input(1, c);
            if self.edge[c].rise(g) {
                self.on[c] = true;
                self.fade[c] = 1.0;
                self.pos[c] = (io.knob(1, c) + io.input(2, c)).clamp(0.0, 0.99) * n;
            }
            if !self.on[c] {
                io.set(0, c, 0.0);
                continue;
            }
            if io.knob(4, c) > 0.5 && !self.edge[c].high() {
                self.fade[c] *= 1.0 - coef(0.02, self.sr);
                if self.fade[c] < 1e-4 {
                    self.on[c] = false;
                }
            }
            let semis = io.input(0, c) * 12.0 + 60.0 - io.knob(0, c);
            let step = (semis / 12.0).exp2() * self.rate / self.sr;
            let p = self.pos[c];
            let i = p as usize;
            let s = if i + 1 < self.data.len() {
                let f = p - i as f32;
                self.data[i] + (self.data[i + 1] - self.data[i]) * f
            } else {
                0.0
            };
            let mut np = p + step;
            if np >= n - 1.0 {
                if io.knob(2, c) > 0.5 {
                    np = io.knob(3, c) * n;
                } else {
                    self.on[c] = false;
                }
            }
            self.pos[c] = np;
            io.set(0, c, s * self.fade[c]);
        }
    }
}
