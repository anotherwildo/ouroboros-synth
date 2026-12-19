//! What every module is: a description (ports and knobs) and a processor that
//! runs once per sample for each of its channels (one per voice when it is
//! polyphonic, one when it is mono).

use crate::engine::VoiceState;

/// The most voices a patch can have.
pub const MAX_VOICES: usize = 16;
/// One value per voice.
pub type Lane = [f32; MAX_VOICES];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Sound, about ±1.
    Audio,
    /// 1 V/oct pitch: 0 is C4, +1 is an octave up.
    Pitch,
    /// Gates and triggers: high above 0.5.
    Gate,
    /// Modulation, usually 0..1 or ±1.
    Cv,
}

#[derive(Clone, Copy, Debug)]
pub struct Port {
    pub id: &'static str,
    pub name: &'static str,
    pub signal: Signal,
}

pub const fn port(id: &'static str, name: &'static str, signal: Signal) -> Port {
    Port { id, name, signal }
}

#[derive(Clone, Copy, Debug)]
pub struct Knob {
    pub id: &'static str,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
    /// Named steps, for switches (the value is the index).
    pub choices: &'static [&'static str],
    /// Turned on a logarithmic scale (frequencies and times).
    pub log: bool,
}

pub const fn knob(id: &'static str, name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> Knob {
    Knob { id, name, min, max, default, unit, choices: &[], log: false }
}

pub const fn knob_log(id: &'static str, name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> Knob {
    Knob { id, name, min, max, default, unit, choices: &[], log: true }
}

pub const fn switch(id: &'static str, name: &'static str, choices: &'static [&'static str], default: f32) -> Knob {
    Knob { id, name, min: 0.0, max: (choices.len() - 1) as f32, default, unit: "", choices, log: false }
}

impl Knob {
    pub fn range(&self) -> f32 {
        self.max - self.min
    }
    /// Knob position 0..1 for a value, and back.
    pub fn to_norm(&self, v: f32) -> f32 {
        if self.log && self.min > 0.0 {
            ((v / self.min).ln() / (self.max / self.min).ln()).clamp(0.0, 1.0)
        } else {
            ((v - self.min) / self.range()).clamp(0.0, 1.0)
        }
    }
    pub fn from_norm(&self, n: f32) -> f32 {
        let n = n.clamp(0.0, 1.0);
        let v = if self.log && self.min > 0.0 {
            self.min * (self.max / self.min).powf(n)
        } else {
            self.min + n * self.range()
        };
        if self.is_switch() { v.round() } else { v }
    }
    pub fn is_switch(&self) -> bool {
        !self.choices.is_empty()
    }
    pub fn format(&self, v: f32) -> String {
        if self.is_switch() {
            let i = (v.round() as usize).min(self.choices.len() - 1);
            return self.choices[i].to_string();
        }
        let a = v.abs();
        let s = if a >= 1000.0 {
            format!("{:.0}", v)
        } else if a >= 100.0 {
            format!("{:.0}", v)
        } else if a >= 10.0 {
            format!("{:.1}", v)
        } else {
            format!("{:.2}", v)
        };
        if self.unit.is_empty() { s } else { format!("{s} {}", self.unit) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Sources,
    Voices,
    Filters,
    Modulation,
    Sequencing,
    Logic,
    Effects,
    Utilities,
    InOut,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::InOut,
        Category::Sources,
        Category::Voices,
        Category::Filters,
        Category::Modulation,
        Category::Sequencing,
        Category::Logic,
        Category::Effects,
        Category::Utilities,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Category::Sources => "Oscillators & noise",
            Category::Voices => "Advanced voices",
            Category::Filters => "Filters",
            Category::Modulation => "Envelopes & modulation",
            Category::Sequencing => "Sequencers & clocks",
            Category::Logic => "Logic & random",
            Category::Effects => "Effects",
            Category::Utilities => "Utilities",
            Category::InOut => "In & out",
        }
    }
}

pub struct ModuleDesc {
    pub kind: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub help: &'static str,
    /// Polyphonic by default (one copy per voice).
    pub poly: bool,
    /// Whether the user may switch it between poly and mono.
    pub poly_switchable: bool,
    /// Poly inputs arrive voice by voice even though the module is mono
    /// (for the poly splitter), instead of being summed.
    pub voice_inputs: bool,
    /// Width on the rack, in units (1 unit ≈ one knob column).
    pub width: u8,
    pub inputs: &'static [Port],
    pub outputs: &'static [Port],
    pub knobs: &'static [Knob],
    pub make: fn(sr: f32) -> Box<dyn Module>,
}

impl ModuleDesc {
    pub fn input(&self, id: &str) -> Option<usize> {
        self.inputs.iter().position(|p| p.id == id)
    }
    pub fn output(&self, id: &str) -> Option<usize> {
        self.outputs.iter().position(|p| p.id == id)
    }
    pub fn knob(&self, id: &str) -> Option<usize> {
        self.knobs.iter().position(|p| p.id == id)
    }
}

/// Where a module's signals leave the synth (main out, CV jacks, MIDI out…).
pub struct Sinks {
    pub main: [f32; 2],
    pub cv: [f32; 8],
    pub loop_send: [f32; 2],
    pub midi_out: Vec<MidiOut>,
}

impl Default for Sinks {
    fn default() -> Self {
        Sinks { main: [0.0; 2], cv: [0.0; 8], loop_send: [0.0; 2], midi_out: Vec::with_capacity(256) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MidiOut {
    NoteOn { channel: u8, note: u8, velocity: f32, offset: u32 },
    NoteOff { channel: u8, note: u8, offset: u32 },
    Cc { channel: u8, cc: u8, value: f32, offset: u32 },
    PitchBend { channel: u8, value: f32, offset: u32 },
}

/// Things every module can read: time, tempo, the keyboard and the host.
pub struct Ctx<'a> {
    pub sr: f32,
    pub dt: f32,
    pub bpm: f32,
    /// Position in beats (quarter notes), advancing every sample while playing.
    pub beat: f64,
    pub playing: bool,
    /// The transport just started (one sample).
    pub started: bool,
    pub voices: &'a VoiceState,
    pub audio_in: [f32; 2],
    /// Sample index inside the current block (for MIDI out timing).
    pub offset: u32,
    pub macros: &'a [f32; 8],
    /// Last value (0..1) of every CC, per MIDI channel.
    pub ccs: &'a [[f32; 128]; 16],
}

pub struct Io<'a, 'b> {
    pub nch: usize,
    pub ins: &'a [Lane],
    pub connected: &'a [bool],
    pub knobs: &'a [Lane],
    pub outs: &'a mut [Lane],
    pub ctx: &'a Ctx<'b>,
    pub sinks: &'a mut Sinks,
}

impl Io<'_, '_> {
    #[inline]
    pub fn input(&self, port: usize, ch: usize) -> f32 {
        self.ins[port][ch]
    }
    /// The input, or `default` when nothing is patched into it.
    #[inline]
    pub fn input_or(&self, port: usize, ch: usize, default: f32) -> f32 {
        if self.connected[port] { self.ins[port][ch] } else { default }
    }
    #[inline]
    pub fn knob(&self, k: usize, ch: usize) -> f32 {
        self.knobs[k][ch]
    }
    #[inline]
    pub fn set(&mut self, port: usize, ch: usize, v: f32) {
        self.outs[port][ch] = v;
    }
}

pub trait Module: Send {
    fn process(&mut self, io: &mut Io);
    /// Module-specific data from the patch (a sample's path, a sequence…).
    /// Called while the patch is built, never on the audio thread.
    fn load(&mut self, _data: &serde_json::Value) {}
    /// Data to save with the patch (for state the module learns while running).
    fn save(&self) -> Option<serde_json::Value> {
        None
    }
    /// Values for the module's display (scope trace, tuner note…).
    fn display(&self, _out: &mut Vec<f32>) {}
}
