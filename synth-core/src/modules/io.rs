//! In and out: the keyboard, the main output, audio in, controllers, macros,
//! MIDI out to hardware synths, CV/gate out to Eurorack, and the loop send.

use crate::dsp::{coef, gate};
use crate::module::*;

// ------------------------------------------------------------- keyboard

pub static KEYBOARD: ModuleDesc = ModuleDesc {
    kind: "keyboard",
    name: "Keyboard",
    category: Category::InOut,
    help: "Notes from any MIDI keyboard, pad or sequencer. Pitch is 1 V/oct (0 = C4) and includes glide and pitch bend. One copy per voice.",
    poly: true,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[],
    outputs: &[
        port("pitch", "Pitch", Signal::Pitch),
        port("gate", "Gate", Signal::Gate),
        port("trig", "Trigger", Signal::Gate),
        port("vel", "Velocity", Signal::Cv),
        port("press", "Pressure", Signal::Cv),
        port("mod", "Mod wheel", Signal::Cv),
        port("bend", "Bend", Signal::Cv),
        port("note", "Note number", Signal::Cv),
    ],
    knobs: &[
        knob_log("glide", "Glide", 0.0005, 2.0, 0.0005, "s"),
        knob("bend", "Bend range", 0.0, 24.0, 2.0, "st"),
        knob("octave", "Octave", -3.0, 3.0, 0.0, "oct"),
    ],
    make: |sr| Box::new(Keyboard { sr, cur: [f32::NAN; MAX_VOICES] }),
};

struct Keyboard {
    sr: f32,
    cur: Lane,
}

impl Module for Keyboard {
    fn process(&mut self, io: &mut Io) {
        let vs = io.ctx.voices;
        for c in 0..io.nch {
            let v = &vs.voices[c];
            let glide = io.knob(0, c);
            let target = v.pitch + io.knob(2, c).round();
            if !self.cur[c].is_finite() || glide <= 0.0006 || v.trig && !vs.mono {
                self.cur[c] = target;
            } else {
                self.cur[c] += (target - self.cur[c]) * coef(glide / 3.0, self.sr);
            }
            let bend = vs.bend * io.knob(1, c) / 12.0;
            io.set(0, c, self.cur[c] + bend);
            io.set(1, c, if v.gate || v.sustained { 1.0 } else { 0.0 });
            io.set(2, c, if v.trig { 1.0 } else { 0.0 });
            io.set(3, c, v.velocity);
            io.set(4, c, v.pressure);
            io.set(5, c, vs.modwheel);
            io.set(6, c, vs.bend);
            io.set(7, c, v.note as f32 / 127.0);
        }
    }
}

// ------------------------------------------------------------- output

pub static OUTPUT: ModuleDesc = ModuleDesc {
    kind: "output",
    name: "Main out",
    category: Category::InOut,
    help: "The synth's stereo output. Voices patched in are summed, then a soft limiter keeps big chords from clipping. Right follows left when only left is patched.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    outputs: &[],
    knobs: &[knob("level", "Level", 0.0, 1.5, 0.5, ""), switch("limit", "Limiter", &["Off", "On"], 1.0)],
    make: |_| Box::new(Output { peak: 0.0 }),
};

/// Untouched below 0.8, then a smooth knee that never passes 1.
#[inline]
fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a < 0.8 {
        x
    } else {
        x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh())
    }
}

struct Output {
    peak: f32,
}

impl Module for Output {
    fn process(&mut self, io: &mut Io) {
        let lv = io.knob(0, 0);
        let mut l = io.input(0, 0) * lv;
        let mut r = io.input_or(1, 0, io.input(0, 0)) * lv;
        if io.knob(1, 0) > 0.5 {
            l = limit(l);
            r = limit(r);
        }
        io.sinks.main[0] += l;
        io.sinks.main[1] += r;
        self.peak = (self.peak * 0.9999).max(l.abs().max(r.abs()));
    }
    fn display(&self, out: &mut Vec<f32>) {
        out.push(self.peak);
    }
}

// ------------------------------------------------------------- audio in

pub static AUDIO_IN: ModuleDesc = ModuleDesc {
    kind: "audio_in",
    name: "Audio in",
    category: Category::InOut,
    help: "The plugin's audio input: run a guitar, mic or drum machine through the rack's filters and effects.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[],
    outputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    knobs: &[knob("gain", "Gain", 0.0, 4.0, 1.0, "")],
    make: |_| Box::new(AudioIn),
};

struct AudioIn;

impl Module for AudioIn {
    fn process(&mut self, io: &mut Io) {
        let g = io.knob(0, 0);
        let [l, r] = io.ctx.audio_in;
        io.set(0, 0, l * g);
        io.set(1, 0, r * g);
    }
}

// ------------------------------------------------------------- CC in

pub static CC_IN: ModuleDesc = ModuleDesc {
    kind: "cc",
    name: "MIDI CC",
    category: Category::InOut,
    help: "A controller knob, fader or pedal as a modulation source (0..1). Set the channel and CC number, or use MIDI learn on any knob instead.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[],
    outputs: &[port("out", "Out", Signal::Cv)],
    knobs: &[
        knob("channel", "Channel", 1.0, 16.0, 1.0, ""),
        knob("cc", "CC", 0.0, 127.0, 1.0, ""),
        knob_log("smooth", "Smooth", 0.0005, 0.5, 0.01, "s"),
    ],
    make: |sr| Box::new(CcIn { sr, v: 0.0 }),
};

struct CcIn {
    sr: f32,
    v: f32,
}

impl Module for CcIn {
    fn process(&mut self, io: &mut Io) {
        let ch = (io.knob(0, 0).round() as usize).clamp(1, 16) - 1;
        let cc = (io.knob(1, 0).round() as usize).min(127);
        let target = io.ctx.ccs[ch][cc];
        self.v += (target - self.v) * coef(io.knob(2, 0), self.sr);
        io.set(0, 0, self.v);
    }
}

// ------------------------------------------------------------- macros

pub static MACROS: ModuleDesc = ModuleDesc {
    kind: "macros",
    name: "Macros",
    category: Category::InOut,
    help: "The eight macro knobs. They show in your DAW as automatable parameters, and controller faders and knobs map onto them.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[],
    outputs: &[
        port("m1", "Macro 1", Signal::Cv),
        port("m2", "Macro 2", Signal::Cv),
        port("m3", "Macro 3", Signal::Cv),
        port("m4", "Macro 4", Signal::Cv),
        port("m5", "Macro 5", Signal::Cv),
        port("m6", "Macro 6", Signal::Cv),
        port("m7", "Macro 7", Signal::Cv),
        port("m8", "Macro 8", Signal::Cv),
    ],
    knobs: &[],
    make: |_| Box::new(Macros),
};

struct Macros;

impl Module for Macros {
    fn process(&mut self, io: &mut Io) {
        for i in 0..8 {
            let v = io.ctx.macros[i];
            io.set(i, 0, v);
        }
    }
}

// ------------------------------------------------------------- MIDI out

pub static MIDI_OUT: ModuleDesc = ModuleDesc {
    kind: "midi_out",
    name: "MIDI out (hardware synth)",
    category: Category::InOut,
    help: "Plays a hardware or software synth over MIDI: one note per voice from Pitch and Gate, plus two CCs. In your DAW, route the plugin's MIDI out to the synth; in the app, connect it in qpwgraph or MIDI Bridge.",
    poly: true,
    poly_switchable: true,
    voice_inputs: false,
    width: 3,
    inputs: &[
        port("pitch", "Pitch", Signal::Pitch),
        port("gate", "Gate", Signal::Gate),
        port("vel", "Velocity", Signal::Cv),
        port("cc1", "CC A", Signal::Cv),
        port("cc2", "CC B", Signal::Cv),
    ],
    outputs: &[],
    knobs: &[
        knob("channel", "Channel", 1.0, 16.0, 1.0, ""),
        knob("cca", "CC A number", 0.0, 127.0, 74.0, ""),
        knob("ccb", "CC B number", 0.0, 127.0, 71.0, ""),
        knob("transpose", "Transpose", -24.0, 24.0, 0.0, "st"),
    ],
    make: |sr| Box::new(MidiOutMod { on: [None; MAX_VOICES], cc_last: [-1.0; 2], ctr: 0, every: (sr / 500.0) as u32 }),
};

struct MidiOutMod {
    on: [Option<u8>; MAX_VOICES],
    cc_last: [f32; 2],
    ctr: u32,
    every: u32,
}

impl Module for MidiOutMod {
    fn process(&mut self, io: &mut Io) {
        let channel = (io.knob(0, 0).round() as u8).clamp(1, 16);
        let offset = io.ctx.offset;
        for c in 0..io.nch {
            let g = gate(io.input(1, c));
            let note = (60.0 + io.input(0, c) * 12.0 + io.knob(3, c)).round().clamp(0.0, 127.0) as u8;
            match (g, self.on[c]) {
                (true, None) => {
                    let vel = io.input_or(2, c, 0.8).clamp(0.01, 1.0);
                    io.sinks.midi_out.push(MidiOut::NoteOn { channel, note, velocity: vel, offset });
                    self.on[c] = Some(note);
                }
                (true, Some(n)) if n != note => {
                    // pitch moved while held: legato into the new note
                    let vel = io.input_or(2, c, 0.8).clamp(0.01, 1.0);
                    io.sinks.midi_out.push(MidiOut::NoteOn { channel, note, velocity: vel, offset });
                    io.sinks.midi_out.push(MidiOut::NoteOff { channel, note: n, offset });
                    self.on[c] = Some(note);
                }
                (false, Some(n)) => {
                    io.sinks.midi_out.push(MidiOut::NoteOff { channel, note: n, offset });
                    self.on[c] = None;
                }
                _ => {}
            }
        }
        // CCs at about 500 Hz, only when they change
        self.ctr += 1;
        if self.ctr >= self.every.max(1) {
            self.ctr = 0;
            for k in 0..2 {
                if !io.connected[3 + k] {
                    continue;
                }
                let v = io.input(3 + k, 0).clamp(0.0, 1.0);
                if (v * 127.0).round() != (self.cc_last[k] * 127.0).round() {
                    self.cc_last[k] = v;
                    let cc = io.knob(1 + k, 0).round().clamp(0.0, 127.0) as u8;
                    io.sinks.midi_out.push(MidiOut::Cc { channel, cc, value: v, offset });
                }
            }
        }
    }
}

// ------------------------------------------------------------- CV out

pub static CV_OUT: ModuleDesc = ModuleDesc {
    kind: "cv_out",
    name: "CV/gate out (Eurorack)",
    category: Category::InOut,
    help: "Eight DC outputs for real modular gear, sent on the plugin's CV outputs (aux 1–8). Use a DC-coupled interface (Expert Sleepers ES-8/ES-9, MOTU, RME). Scale sets how many interface units make 1 V; calibrate with the tuner.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 3,
    inputs: &[
        port("c1", "CV 1", Signal::Cv),
        port("c2", "CV 2", Signal::Cv),
        port("c3", "CV 3", Signal::Cv),
        port("c4", "CV 4", Signal::Cv),
        port("c5", "CV 5", Signal::Cv),
        port("c6", "CV 6", Signal::Cv),
        port("c7", "CV 7", Signal::Cv),
        port("c8", "CV 8", Signal::Cv),
    ],
    outputs: &[],
    knobs: &[
        knob("scale", "Scale (per volt)", 0.05, 0.5, 0.1, ""),
        knob("offset", "Offset", -1.0, 1.0, 0.0, "V"),
    ],
    make: |_| Box::new(CvOut),
};

struct CvOut;

impl Module for CvOut {
    fn process(&mut self, io: &mut Io) {
        let scale = io.knob(0, 0);
        let off = io.knob(1, 0);
        for i in 0..8 {
            io.sinks.cv[i] = ((io.input(i, 0) + off) * scale).clamp(-1.0, 1.0);
        }
    }
}

// ------------------------------------------------------------- loop send

pub static LOOP_SEND: ModuleDesc = ModuleDesc {
    kind: "loop_send",
    name: "To Ouroboros loop",
    category: Category::InOut,
    help: "Sends audio to the plugin's loop output (aux 9–10), so an Ouroboros track can record it while the main out keeps its own mix.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[port("l", "Left", Signal::Audio), port("r", "Right", Signal::Audio)],
    outputs: &[],
    knobs: &[knob("level", "Level", 0.0, 1.5, 1.0, "")],
    make: |_| Box::new(LoopSend),
};

struct LoopSend;

impl Module for LoopSend {
    fn process(&mut self, io: &mut Io) {
        let lv = io.knob(0, 0);
        let l = io.input(0, 0);
        let r = io.input_or(1, 0, l);
        io.sinks.loop_send[0] += l * lv;
        io.sinks.loop_send[1] += r * lv;
    }
}

// ------------------------------------------------------------- gate from keys (any note held)

pub static TRANSPORT: ModuleDesc = ModuleDesc {
    kind: "transport",
    name: "Transport",
    category: Category::InOut,
    help: "The host's tempo and position: Run is high while playing, Reset fires on start, Bar and Beat are ramps 0..1.",
    poly: false,
    poly_switchable: false,
    voice_inputs: false,
    width: 2,
    inputs: &[],
    outputs: &[
        port("run", "Run", Signal::Gate),
        port("reset", "Reset", Signal::Gate),
        port("beat", "Beat ramp", Signal::Cv),
        port("bar", "Bar ramp", Signal::Cv),
        port("bpm", "Tempo/300", Signal::Cv),
    ],
    knobs: &[],
    make: |_| Box::new(TransportMod),
};

struct TransportMod;

impl Module for TransportMod {
    fn process(&mut self, io: &mut Io) {
        let b = io.ctx.beat;
        io.set(0, 0, if io.ctx.playing { 1.0 } else { 0.0 });
        io.set(1, 0, if io.ctx.started { 1.0 } else { 0.0 });
        io.set(2, 0, b.fract() as f32);
        io.set(3, 0, (b / 4.0).fract() as f32);
        io.set(4, 0, io.ctx.bpm / 300.0);
    }
}
