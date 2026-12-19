//! Clocks and sequencers, locked to the host's (or Ouroboros's) tempo.

use serde::{Deserialize, Serialize};

use crate::dsp::*;
use crate::module::*;

// ------------------------------------------------------------- clock

pub static CLOCK: ModuleDesc = ModuleDesc {
    kind: "clock",
    name: "Clock",
    category: Category::Sequencing,
    help: "Gates on every division of the beat, locked to the tempo and position of your DAW or Ouroboros (and to the internal clock when nothing is playing). Swing delays every other step.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[],
    outputs: &[port("clock", "Clock", Signal::Gate), port("reset", "Reset", Signal::Gate), port("run", "Run", Signal::Gate), port("bar", "Bar", Signal::Gate)],
    knobs: &[
        switch("div", "Division", &DIVISIONS, 8.0),
        knob("swing", "Swing", 0.0, 0.75, 0.0, ""),
        knob("gate", "Gate length", 0.05, 0.95, 0.5, ""),
    ],
    make: |_| Box::new(Clock),
};

struct Clock;

/// Where a clock with this division and swing stands: (step index, high).
pub fn clock_at(beat: f64, div: f64, swing: f64, gate_len: f64) -> (i64, bool) {
    let pair = div * 2.0;
    let pi = (beat / pair).floor();
    let t = beat - pi * pair;
    let second = div * (1.0 + swing);
    let (idx, start, len) = if t < second { (pi as i64 * 2, 0.0, second) } else { (pi as i64 * 2 + 1, second, pair - second) };
    (idx, t - start < len * gate_len)
}

impl Module for Clock {
    fn process(&mut self, io: &mut Io) {
        let div = division(io.knob(0, 0));
        let (_, high) = clock_at(io.ctx.beat, div, io.knob(1, 0) as f64, io.knob(2, 0) as f64);
        let bar_high = (io.ctx.beat / 4.0).fract() < 0.05;
        io.set(0, 0, if high { 1.0 } else { 0.0 });
        io.set(1, 0, if io.ctx.started { 1.0 } else { 0.0 });
        io.set(2, 0, if io.ctx.playing { 1.0 } else { 0.0 });
        io.set(3, 0, if bar_high { 1.0 } else { 0.0 });
    }
}

// ------------------------------------------------------------- step sequencer

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Step {
    /// Semitones from C4.
    pub note: i32,
    pub on: bool,
    #[serde(default)]
    pub accent: bool,
    #[serde(default)]
    pub tie: bool,
}

pub fn default_steps() -> Vec<Step> {
    // a small bassline so it plays something straight away
    let notes = [0, 0, 12, 0, 3, 0, 7, 10, 0, 0, 12, 0, 5, 3, 7, -2];
    let on = [true, false, true, true, true, false, true, true, true, false, true, true, true, true, false, true];
    notes.iter().zip(on).enumerate().map(|(i, (&n, o))| Step { note: n, on: o, accent: i % 4 == 0, tie: false }).collect()
}

pub static STEPSEQ: ModuleDesc = ModuleDesc {
    kind: "stepseq",
    name: "Step sequencer",
    category: Category::Sequencing,
    help: "Sixteen steps of note, on/off, accent and tie, edited on the module. Runs from the Clock input, or by itself at Division when nothing is patched. Transpose follows the keyboard if you patch its Pitch in.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 8,
    inputs: &[port("clock", "Clock", Signal::Gate), port("reset", "Reset", Signal::Gate), port("transpose", "Transpose", Signal::Pitch)],
    outputs: &[port("pitch", "Pitch", Signal::Pitch), port("gate", "Gate", Signal::Gate), port("accent", "Accent", Signal::Cv), port("trig", "Trigger", Signal::Gate)],
    knobs: &[
        knob("length", "Length", 1.0, 16.0, 16.0, ""),
        switch("dir", "Direction", &["Forward", "Backward", "Ping-pong", "Random"], 0.0),
        knob("gate", "Gate length", 0.05, 1.0, 0.5, ""),
        knob("transpose", "Transpose", -24.0, 24.0, 0.0, "st"),
        switch("div", "Division", &DIVISIONS, 8.0),
    ],
    make: |_| Box::new(StepSeq { steps: default_steps(), pos: 0, dir: 1, edge: Edge::default(), reset: Edge::default(), since: 0, period: 4800, last_idx: i64::MIN, trig: 0, rng: Rng::new(9), cur: 0 }),
};

struct StepSeq {
    steps: Vec<Step>,
    pos: usize,
    dir: i32,
    edge: Edge,
    reset: Edge,
    since: u32,
    period: u32,
    last_idx: i64,
    trig: u32,
    rng: Rng,
    cur: usize,
}

impl StepSeq {
    fn advance(&mut self, len: usize, mode: i32) {
        let len = len.max(1);
        match mode {
            1 => self.pos = (self.pos + len - 1) % len,
            2 => {
                if len == 1 {
                    self.pos = 0;
                } else {
                    let next = self.pos as i32 + self.dir;
                    if next < 0 || next >= len as i32 {
                        self.dir = -self.dir;
                    }
                    self.pos = (self.pos as i32 + self.dir).clamp(0, len as i32 - 1) as usize;
                }
            }
            3 => self.pos = (self.rng.next() as usize) % len,
            _ => self.pos = (self.pos + 1) % len,
        }
    }
}

impl Module for StepSeq {
    fn load(&mut self, data: &serde_json::Value) {
        if let Some(s) = data.get("steps").and_then(|v| serde_json::from_value::<Vec<Step>>(v.clone()).ok()) {
            if !s.is_empty() {
                self.steps = s;
                self.steps.resize(16, Step { note: 0, on: false, accent: false, tie: false });
            }
        }
    }

    fn process(&mut self, io: &mut Io) {
        let len = (io.knob(0, 0).round() as usize).clamp(1, 16);
        let mode = io.knob(1, 0).round() as i32;
        let mut stepped = false;
        if self.reset.rise(io.input(1, 0)) || io.ctx.started {
            self.pos = len - 1; // the next clock plays step 1
            if mode == 1 {
                self.pos = 0;
            }
        }
        let high;
        if io.connected[0] {
            let rose = self.edge.rise(io.input(0, 0));
            if rose {
                self.period = self.since.max(1);
                self.since = 0;
                stepped = true;
            }
            self.since = self.since.saturating_add(1);
            high = (self.since as f32) < self.period as f32 * io.knob(2, 0);
        } else {
            let div = division(io.knob(4, 0));
            let (idx, _) = clock_at(io.ctx.beat, div, 0.0, 0.5);
            if idx != self.last_idx {
                self.last_idx = idx;
                stepped = true;
                self.period = (div * 60.0 / io.ctx.bpm.max(1.0) as f64 * io.ctx.sr as f64) as u32;
                self.since = 0;
            }
            self.since = self.since.saturating_add(1);
            high = (self.since as f32) < self.period as f32 * io.knob(2, 0);
        }
        if stepped {
            self.advance(len, mode);
            self.cur = self.pos;
            if self.steps[self.cur].on && !(self.steps[(self.cur + len - 1) % len].tie && self.steps[(self.cur + len - 1) % len].on) {
                self.trig = (io.ctx.sr * 0.002) as u32;
            }
        }
        let s = self.steps[self.cur.min(self.steps.len() - 1)];
        let tie_next = s.tie && self.steps[(self.cur + 1) % len].on;
        let g = s.on && (high || tie_next);
        io.set(0, 0, (s.note as f32 + io.knob(3, 0)) / 12.0 + io.input(2, 0));
        io.set(1, 0, if g { 1.0 } else { 0.0 });
        io.set(2, 0, if s.accent { 1.0 } else { 0.5 });
        io.set(3, 0, if self.trig > 0 { 1.0 } else { 0.0 });
        self.trig = self.trig.saturating_sub(1);
    }

    fn display(&self, out: &mut Vec<f32>) {
        out.push(self.cur as f32);
    }
}

// ------------------------------------------------------------- arpeggiator

pub static ARP: ModuleDesc = ModuleDesc {
    kind: "arp",
    name: "Arpeggiator",
    category: Category::Sequencing,
    help: "Plays the keys you hold one at a time, up, down, both ways, in the order played, or at random, across 1–4 octaves. Patch its Pitch and Gate into a mono voice (or set the patch to Mono).",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 4,
    inputs: &[port("clock", "Clock", Signal::Gate)],
    outputs: &[port("pitch", "Pitch", Signal::Pitch), port("gate", "Gate", Signal::Gate), port("trig", "Trigger", Signal::Gate), port("vel", "Velocity", Signal::Cv)],
    knobs: &[
        switch("mode", "Mode", &["Up", "Down", "Up & down", "As played", "Random", "Chord"], 0.0),
        knob("octaves", "Octaves", 1.0, 4.0, 1.0, ""),
        switch("div", "Division", &DIVISIONS, 8.0),
        knob("gate", "Gate length", 0.05, 1.0, 0.6, ""),
        switch("latch", "Latch", &["Off", "On"], 0.0),
    ],
    make: |_| Box::new(Arp { notes: Vec::with_capacity(512), base: Vec::with_capacity(128), latched: Vec::with_capacity(128), idx: 0, last_idx: i64::MIN, since: 0, period: 4800, edge: Edge::default(), pitch: 0.0, vel: 0.8, trig: 0, rng: Rng::new(21), dirdown: false, playing: false }),
};

struct Arp {
    notes: Vec<u8>,
    base: Vec<u8>,
    latched: Vec<u8>,
    idx: usize,
    last_idx: i64,
    since: u32,
    period: u32,
    edge: Edge,
    pitch: f32,
    vel: f32,
    trig: u32,
    rng: Rng,
    dirdown: bool,
    playing: bool,
}

impl Module for Arp {
    fn process(&mut self, io: &mut Io) {
        let vs = io.ctx.voices;
        let latch = io.knob(4, 0) > 0.5;
        if latch {
            if !vs.held.is_empty() {
                // a new chord replaces the latched one when all keys were up
                if !self.playing || vs.held.iter().any(|n| !self.latched.contains(n)) {
                    if !self.playing {
                        self.latched.clear();
                    }
                    for &n in &vs.held {
                        if !self.latched.contains(&n) && self.latched.len() < 128 {
                            self.latched.push(n);
                        }
                    }
                }
                self.playing = true;
            } else {
                self.playing = false;
            }
        } else {
            self.latched.clear();
            self.latched.extend_from_slice(&vs.held);
        }
        let mode = io.knob(0, 0).round() as i32;
        let octs = io.knob(1, 0).round().clamp(1.0, 4.0) as u8;
        // build the note order (no allocation: both buffers have room)
        self.base.clear();
        self.base.extend_from_slice(&self.latched);
        if mode != 3 {
            self.base.sort_unstable();
        }
        self.notes.clear();
        for o in 0..octs {
            for i in 0..self.base.len() {
                let n = self.base[i];
                self.notes.push(n.saturating_add(12 * o).min(127));
            }
        }
        let mut stepped = false;
        if io.connected[0] {
            if self.edge.rise(io.input(0, 0)) {
                self.period = self.since.max(1);
                self.since = 0;
                stepped = true;
            }
        } else {
            let div = division(io.knob(2, 0));
            let (idx, _) = clock_at(io.ctx.beat, div, 0.0, 0.5);
            if idx != self.last_idx {
                self.last_idx = idx;
                stepped = true;
                self.period = (div * 60.0 / io.ctx.bpm.max(1.0) as f64 * io.ctx.sr as f64) as u32;
                self.since = 0;
            }
        }
        self.since = self.since.saturating_add(1);
        let n = self.notes.len();
        if stepped && n > 0 {
            match mode {
                1 => self.idx = if self.idx == 0 || self.idx > n { n - 1 } else { self.idx - 1 },
                2 => {
                    if n > 1 {
                        if self.dirdown {
                            if self.idx == 0 { self.dirdown = false; self.idx = 1; } else { self.idx -= 1; }
                        } else if self.idx + 1 >= n {
                            self.dirdown = true;
                            self.idx = n - 2;
                        } else {
                            self.idx += 1;
                        }
                    } else {
                        self.idx = 0;
                    }
                }
                4 => self.idx = self.rng.next() as usize % n,
                5 => self.idx = 0,
                _ => self.idx = (self.idx + 1) % n,
            }
            self.idx = self.idx.min(n - 1);
            let note = self.notes[self.idx];
            self.pitch = (note as f32 - 60.0) / 12.0;
            self.vel = vs.held_vel[(note % 128) as usize].max(0.3);
            self.trig = (io.ctx.sr * 0.002) as u32;
        }
        let high = n > 0 && (self.since as f32) < self.period as f32 * io.knob(3, 0);
        io.set(0, 0, self.pitch);
        io.set(1, 0, if high { 1.0 } else { 0.0 });
        io.set(2, 0, if self.trig > 0 && n > 0 { 1.0 } else { 0.0 });
        io.set(3, 0, self.vel);
        self.trig = self.trig.saturating_sub(1);
    }
}

// ------------------------------------------------------------- Euclidean

pub static EUCLID: ModuleDesc = ModuleDesc {
    kind: "euclid",
    name: "Euclidean rhythm",
    category: Category::Sequencing,
    help: "Spreads Hits as evenly as possible over Steps (3 in 8 is the tresillo, 5 in 8 the cinquillo). Rotate shifts the pattern. Passes the clock through on the hits.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[port("clock", "Clock", Signal::Gate), port("reset", "Reset", Signal::Gate)],
    outputs: &[port("gate", "Hits", Signal::Gate), port("rest", "Rests", Signal::Gate)],
    knobs: &[
        knob("steps", "Steps", 1.0, 32.0, 8.0, ""),
        knob("hits", "Hits", 0.0, 32.0, 3.0, ""),
        knob("rotate", "Rotate", 0.0, 31.0, 0.0, ""),
    ],
    make: |_| Box::new(Euclid { pos: 0, e: Edge::default(), r: Edge::default() }),
};

struct Euclid {
    pos: usize,
    e: Edge,
    r: Edge,
}

pub fn euclid_hit(steps: usize, hits: usize, i: usize) -> bool {
    if steps == 0 || hits == 0 {
        return false;
    }
    let hits = hits.min(steps);
    (i * hits) % steps < hits
}

impl Module for Euclid {
    fn process(&mut self, io: &mut Io) {
        let steps = io.knob(0, 0).round().max(1.0) as usize;
        let hits = io.knob(1, 0).round().max(0.0) as usize;
        let rot = io.knob(2, 0).round() as usize;
        if self.r.rise(io.input(1, 0)) {
            self.pos = steps - 1;
        }
        let clk = io.input(0, 0);
        if self.e.rise(clk) {
            self.pos = (self.pos + 1) % steps;
        }
        let hit = euclid_hit(steps, hits, (self.pos + steps - rot % steps) % steps);
        let high = gate(clk);
        io.set(0, 0, if hit && high { 1.0 } else { 0.0 });
        io.set(1, 0, if !hit && high { 1.0 } else { 0.0 });
    }
}

// ------------------------------------------------------------- clock divider

pub static CLOCKDIV: ModuleDesc = ModuleDesc {
    kind: "clockdiv",
    name: "Clock divider",
    category: Category::Sequencing,
    help: "Divides a clock by 2, 3, 4, 5, 8 and 16.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[port("clock", "Clock", Signal::Gate), port("reset", "Reset", Signal::Gate)],
    outputs: &[
        port("d2", "÷2", Signal::Gate),
        port("d3", "÷3", Signal::Gate),
        port("d4", "÷4", Signal::Gate),
        port("d5", "÷5", Signal::Gate),
        port("d8", "÷8", Signal::Gate),
        port("d16", "÷16", Signal::Gate),
    ],
    knobs: &[],
    make: |_| Box::new(ClockDiv { n: 0, e: Edge::default(), r: Edge::default() }),
};

struct ClockDiv {
    n: u64,
    e: Edge,
    r: Edge,
}

impl Module for ClockDiv {
    fn process(&mut self, io: &mut Io) {
        if self.r.rise(io.input(1, 0)) {
            self.n = 0;
        }
        let clk = io.input(0, 0);
        if self.e.rise(clk) {
            self.n += 1;
        }
        let high = gate(clk);
        for (i, d) in [2u64, 3, 4, 5, 8, 16].iter().enumerate() {
            // high for the first clock of each group
            let on = high && (self.n.wrapping_sub(1)) % d == 0;
            io.set(i, 0, if on { 1.0 } else { 0.0 });
        }
    }
}

// ------------------------------------------------------------- quantizer

pub const SCALES: [&str; 10] = ["Chromatic", "Major", "Minor", "Dorian", "Mixolydian", "Pentatonic major", "Pentatonic minor", "Blues", "Harmonic minor", "Whole tone"];
const SCALE_STEPS: [&[i32]; 10] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 3, 5, 7, 9, 10],
    &[0, 2, 4, 5, 7, 9, 10],
    &[0, 2, 4, 7, 9],
    &[0, 3, 5, 7, 10],
    &[0, 3, 5, 6, 7, 10],
    &[0, 2, 3, 5, 7, 8, 11],
    &[0, 2, 4, 6, 8, 10],
];

pub fn quantize(pitch: f32, scale: usize, root: i32) -> f32 {
    let semis = pitch * 12.0 - root as f32;
    let steps = SCALE_STEPS[scale.min(SCALE_STEPS.len() - 1)];
    let oct = (semis / 12.0).floor();
    let within = semis - oct * 12.0;
    let mut best = 0.0f32;
    let mut bd = f32::MAX;
    for &s in steps.iter().chain([12].iter()) {
        let d = (within - s as f32).abs();
        if d < bd {
            bd = d;
            best = s as f32;
        }
    }
    (oct * 12.0 + best + root as f32) / 12.0
}

pub static QUANTIZER: ModuleDesc = ModuleDesc {
    kind: "quantizer",
    name: "Quantizer",
    category: Category::Sequencing,
    help: "Snaps a pitch to the nearest note of a scale. Feed it an LFO, random or the Turing machine for melodies that stay in key. Fires a trigger when the note changes.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[port("in", "In", Signal::Pitch)],
    outputs: &[port("out", "Out", Signal::Pitch), port("trig", "Changed", Signal::Gate)],
    knobs: &[
        switch("scale", "Scale", &SCALES, 6.0),
        switch("root", "Root", &["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"], 0.0),
        knob("range", "Range", 0.0, 4.0, 1.0, "oct"),
    ],
    make: |sr| Box::new(Quant { last: [f32::NAN; MAX_VOICES], t: [0; MAX_VOICES], len: (sr * 0.002) as u32 }),
};

struct Quant {
    last: Lane,
    t: [u32; MAX_VOICES],
    len: u32,
}

impl Module for Quant {
    fn process(&mut self, io: &mut Io) {
        for c in 0..io.nch {
            let q = quantize(io.input(0, c) * io.knob(2, c), io.knob(0, c).round() as usize, io.knob(1, c).round() as i32);
            if q != self.last[c] {
                self.last[c] = q;
                self.t[c] = self.len;
            }
            io.set(0, c, q);
            io.set(1, c, if self.t[c] > 0 { 1.0 } else { 0.0 });
            self.t[c] = self.t[c].saturating_sub(1);
        }
    }
}

// ------------------------------------------------------------- Turing machine

pub static TURING: ModuleDesc = ModuleDesc {
    kind: "turing",
    name: "Turing machine",
    category: Category::Sequencing,
    help: "A looping random sequence. With Change at 0 the loop repeats; turn it up and bits flip, so the melody slowly evolves. Run Pitch into the Quantizer to keep it in key.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[port("clock", "Clock", Signal::Gate)],
    outputs: &[port("pitch", "Pitch", Signal::Pitch), port("gate", "Gate", Signal::Gate), port("cv", "CV 0..1", Signal::Cv)],
    knobs: &[
        knob("change", "Change", 0.0, 1.0, 0.1, ""),
        knob("length", "Length", 2.0, 16.0, 8.0, ""),
        knob("range", "Range", 0.0, 4.0, 1.0, "oct"),
        switch("div", "Division (no clock)", &DIVISIONS, 8.0),
    ],
    make: |_| Box::new(Turing { reg: 0xA5A5, e: Edge::default(), rng: Rng::new(1234), last_idx: i64::MIN }),
};

struct Turing {
    reg: u16,
    e: Edge,
    rng: Rng,
    last_idx: i64,
}

impl Module for Turing {
    fn process(&mut self, io: &mut Io) {
        let step = if io.connected[0] {
            self.e.rise(io.input(0, 0))
        } else {
            let (idx, _) = clock_at(io.ctx.beat, division(io.knob(3, 0)), 0.0, 0.5);
            let s = idx != self.last_idx;
            self.last_idx = idx;
            s
        };
        if step {
            let len = io.knob(1, 0).round().clamp(2.0, 16.0) as u32;
            let out_bit = (self.reg >> (len - 1)) & 1;
            let flip = self.rng.unit() < io.knob(0, 0);
            let nb = if flip { out_bit ^ 1 } else { out_bit };
            self.reg = (self.reg << 1) | nb;
        }
        let v = (self.reg & 0xFF) as f32 / 255.0;
        let clk_high = if io.connected[0] { gate(io.input(0, 0)) } else { true };
        io.set(0, 0, v * io.knob(2, 0));
        io.set(1, 0, if self.reg & 1 == 1 && clk_high { 1.0 } else { 0.0 });
        io.set(2, 0, v);
    }
}
