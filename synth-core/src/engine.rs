//! Runs a patch: works out the order modules run in, carries signals along the
//! cables every sample, adds modulation onto knobs, and keeps the voices.
//!
//! Cables that loop back (feedback) read the value from one sample earlier.

use std::collections::HashMap;

use crate::module::{Ctx, Io, Lane, MidiOut, Module, ModuleDesc, Sinks, MAX_VOICES};
use crate::modules;
use crate::patch::{Patch, Target};

// ------------------------------------------------------------------ voices

#[derive(Clone, Copy, Debug, Default)]
pub struct Voice {
    pub note: u8,
    /// 1 V/oct, 0 = C4 (bend not included).
    pub pitch: f32,
    pub gate: bool,
    /// Rises for one sample when a note starts (not on legato changes).
    pub trig: bool,
    pub velocity: f32,
    pub pressure: f32,
    /// Held by the sustain pedal after the key was released.
    pub sustained: bool,
    pub age: u64,
}

pub struct VoiceState {
    pub voices: [Voice; MAX_VOICES],
    pub count: usize,
    pub mono: bool,
    pub legato: bool,
    pub modwheel: f32,
    /// −1..1
    pub bend: f32,
    pub sustain: bool,
    /// Keys held, in the order they were pressed (for mono mode and the arpeggiator).
    pub held: Vec<u8>,
    pub held_vel: [f32; 128],
    clock: u64,
    next: usize,
}

impl VoiceState {
    pub fn new() -> Self {
        VoiceState {
            voices: [Voice::default(); MAX_VOICES],
            count: 8,
            mono: false,
            legato: false,
            modwheel: 0.0,
            bend: 0.0,
            sustain: false,
            held: Vec::with_capacity(128),
            held_vel: [0.0; 128],
            clock: 0,
            next: 0,
        }
    }

    fn pitch(note: u8) -> f32 {
        (note as f32 - 60.0) / 12.0
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        self.clock += 1;
        let note = note.min(127);
        self.held.retain(|&n| n != note);
        if self.held.len() < 128 {
            self.held.push(note);
        }
        self.held_vel[note as usize] = velocity;
        if self.mono {
            let v = &mut self.voices[0];
            let retrig = !(self.legato && v.gate);
            v.note = note;
            v.pitch = Self::pitch(note);
            v.gate = true;
            v.sustained = false;
            if retrig {
                v.trig = true;
                v.velocity = velocity;
            }
            v.age = self.clock;
            return;
        }
        let n = self.count.clamp(1, MAX_VOICES);
        // the same note again re-uses its voice
        let pick = (0..n)
            .find(|&i| self.voices[i].note == note && (self.voices[i].gate || self.voices[i].sustained))
            .or_else(|| {
                // a free voice, round robin from the last one used
                (0..n).map(|k| (self.next + k) % n).find(|&i| !self.voices[i].gate && !self.voices[i].sustained)
            })
            .or_else(|| (0..n).min_by_key(|&i| self.voices[i].age))
            .unwrap_or(0);
        self.next = (pick + 1) % n;
        let v = &mut self.voices[pick];
        v.note = note;
        v.pitch = Self::pitch(note);
        v.gate = true;
        v.trig = true;
        v.velocity = velocity;
        v.sustained = false;
        v.age = self.clock;
    }

    pub fn note_off(&mut self, note: u8) {
        self.held.retain(|&n| n != note);
        if self.mono {
            let v = &mut self.voices[0];
            if v.note != note {
                return;
            }
            if let Some(&last) = self.held.last() {
                // fall back to the key still held, without a new attack
                v.note = last;
                v.pitch = Self::pitch(last);
                if !self.legato {
                    v.trig = true;
                    v.velocity = self.held_vel[last as usize];
                }
            } else if self.sustain {
                v.sustained = true;
            } else {
                v.gate = false;
            }
            return;
        }
        for v in self.voices.iter_mut() {
            if v.gate && v.note == note {
                if self.sustain {
                    v.sustained = true;
                } else {
                    v.gate = false;
                }
            }
        }
    }

    pub fn set_sustain(&mut self, on: bool) {
        self.sustain = on;
        if !on {
            for v in self.voices.iter_mut() {
                if v.sustained {
                    v.sustained = false;
                    v.gate = false;
                }
            }
        }
    }

    pub fn all_off(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = false;
            v.sustained = false;
        }
        self.held.clear();
    }

    pub fn pressure(&mut self, note: Option<u8>, p: f32) {
        for v in self.voices.iter_mut() {
            if note.map_or(v.gate, |n| v.note == n && v.gate) {
                v.pressure = p;
            }
        }
    }

    fn end_sample(&mut self) {
        for v in self.voices.iter_mut() {
            v.trig = false;
        }
    }
}

impl Default for VoiceState {
    fn default() -> Self {
        Self::new()
    }
}

// ------------------------------------------------------------------ engine

#[derive(Clone, Copy)]
struct Feed {
    port: usize,
    src: usize,
    src_port: usize,
    amount: f32,
}

#[derive(Clone, Copy)]
struct KnobMod {
    knob: usize,
    src: usize,
    src_port: usize,
    amount: f32,
}

struct Slot {
    id: u32,
    desc: &'static ModuleDesc,
    module: Box<dyn Module>,
    /// Hash of the module's data, so state is kept only if it didn't change.
    data_key: u64,
    nch: usize,
    feeds: Vec<Feed>,
    mods: Vec<KnobMod>,
    ins: Vec<Lane>,
    connected: Vec<bool>,
    base: Vec<f32>,
    knobs: Vec<Lane>,
    outs: Vec<Lane>,
}

/// Events coming in from MIDI, applied at the start of a sample.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    NoteOn { channel: u8, note: u8, velocity: f32 },
    NoteOff { channel: u8, note: u8 },
    Cc { channel: u8, cc: u8, value: f32 },
    PitchBend { channel: u8, value: f32 },
    Pressure { channel: u8, note: Option<u8>, value: f32 },
    AllNotesOff,
}

/// What a controller just moved, for MIDI learn in the UI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Learned {
    pub channel: u8,
    pub cc: u8,
}

pub struct Transport {
    pub bpm: f32,
    pub beat: f64,
    pub playing: bool,
    /// The host's transport just started (sequencers go back to step 1).
    pub restart: bool,
}

pub struct Engine {
    sr: f32,
    slots: Vec<Slot>,
    /// Order to run the slots in.
    order: Vec<usize>,
    index: HashMap<u32, usize>,
    pub voices: VoiceState,
    pub sinks: Sinks,
    pub macros: [f32; 8],
    pub volume: f32,
    ccs: Box<[[f32; 128]; 16]>,
    mappings: Vec<(u8, u8, MapTo)>,
    pub last_cc: Option<Learned>,
    was_playing: bool,
    /// Module displays (scopes, tuner), refreshed by `displays()`.
    disp: Vec<f32>,
}

#[derive(Clone, Copy)]
enum MapTo {
    Knob(usize, usize),
    Macro(usize),
    Volume,
}

fn hash_value(v: &serde_json::Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.to_string().hash(&mut h);
    h.finish()
}

impl Engine {
    /// Builds a patch. Allocates, so it runs off the audio thread.
    pub fn build(patch: &Patch, sr: f32) -> Result<Engine, String> {
        let errs = patch.check();
        if !errs.is_empty() {
            return Err(errs.join("; "));
        }
        let voices = patch.voices.clamp(1, MAX_VOICES);
        let mut slots = Vec::with_capacity(patch.modules.len());
        let mut index = HashMap::new();
        for m in &patch.modules {
            let d = modules::find(&m.kind).unwrap();
            let poly = patch.is_poly(m) && !patch.mono;
            let nch = if poly { voices } else { 1 };
            let mut module = (d.make)(sr);
            module.load(&m.data);
            let base: Vec<f32> = d
                .knobs
                .iter()
                .map(|k| m.knobs.get(k.id).copied().unwrap_or(k.default).clamp(k.min, k.max))
                .collect();
            index.insert(m.id, slots.len());
            slots.push(Slot {
                id: m.id,
                desc: d,
                module,
                data_key: hash_value(&m.data),
                nch,
                feeds: vec![],
                mods: vec![],
                ins: vec![[0.0; MAX_VOICES]; d.inputs.len()],
                connected: vec![false; d.inputs.len()],
                knobs: base.iter().map(|&v| [v; MAX_VOICES]).collect(),
                base,
                outs: vec![[0.0; MAX_VOICES]; d.outputs.len()],
            });
        }
        for c in &patch.cables {
            let (s, d) = (index[&c.from.0], index[&c.to.0]);
            let src_port = slots[s].desc.output(&c.from.1).unwrap();
            let port = slots[d].desc.input(&c.to.1).unwrap();
            slots[d].connected[port] = true;
            slots[d].feeds.push(Feed { port, src: s, src_port, amount: c.amount });
        }
        for c in &patch.mods {
            let (s, d) = (index[&c.from.0], index[&c.to.0]);
            let src_port = slots[s].desc.output(&c.from.1).unwrap();
            let knob = slots[d].desc.knob(&c.to.1).unwrap();
            slots[d].mods.push(KnobMod { knob, src: s, src_port, amount: c.amount });
        }
        let order = Self::sort(&slots);
        let mut e = Engine {
            sr,
            slots,
            order,
            index,
            voices: VoiceState::new(),
            sinks: Sinks::default(),
            macros: [0.0; 8],
            volume: 1.0,
            ccs: Box::new([[0.0; 128]; 16]),
            mappings: vec![],
            last_cc: None,
            was_playing: false,
            disp: Vec::with_capacity(4096),
        };
        e.voices.count = voices;
        e.voices.mono = patch.mono;
        e.voices.legato = patch.legato;
        e.set_mappings(patch);
        Ok(e)
    }

    pub fn set_mappings(&mut self, patch: &Patch) {
        self.mappings.clear();
        for m in &patch.mappings {
            let to = match &m.target {
                Target::Knob { module, knob } => {
                    let Some(&s) = self.index.get(module) else { continue };
                    let Some(k) = self.slots[s].desc.knob(knob) else { continue };
                    MapTo::Knob(s, k)
                }
                Target::Macro { index } if *index < 8 => MapTo::Macro(*index),
                Target::Macro { .. } => continue,
                Target::Volume => MapTo::Volume,
            };
            self.mappings.push((m.channel, m.cc, to));
        }
    }

    /// Kahn's sort along the cables; modules caught in a loop run in rack order.
    fn sort(slots: &[Slot]) -> Vec<usize> {
        let n = slots.len();
        let mut indeg = vec![0usize; n];
        let mut next: Vec<Vec<usize>> = vec![vec![]; n];
        for (d, s) in slots.iter().enumerate() {
            let mut srcs: Vec<usize> = s.feeds.iter().map(|f| f.src).chain(s.mods.iter().map(|m| m.src)).collect();
            srcs.sort_unstable();
            srcs.dedup();
            for src in srcs {
                if src != d {
                    indeg[d] += 1;
                    next[src].push(d);
                }
            }
        }
        let mut order = Vec::with_capacity(n);
        let mut done = vec![false; n];
        while order.len() < n {
            // the first ready module in rack order; if none is ready (a loop), the first not done
            let pick = (0..n).find(|&i| !done[i] && indeg[i] == 0).or_else(|| (0..n).find(|&i| !done[i])).unwrap();
            done[pick] = true;
            order.push(pick);
            for &d in &next[pick] {
                indeg[d] = indeg[d].saturating_sub(1);
            }
        }
        order
    }

    /// Takes over the running state (oscillator phases, sequencer steps, held
    /// notes…) of the engine it replaces, for modules that are still there and
    /// whose settings data didn't change. Swaps pointers only: safe on the audio thread.
    pub fn take_state(&mut self, old: &mut Engine) {
        std::mem::swap(&mut self.voices.voices, &mut old.voices.voices);
        std::mem::swap(&mut self.voices.held, &mut old.voices.held);
        self.voices.held_vel = old.voices.held_vel;
        self.voices.modwheel = old.voices.modwheel;
        self.voices.bend = old.voices.bend;
        self.voices.sustain = old.voices.sustain;
        if self.voices.mono != old.voices.mono {
            self.voices.all_off();
        }
        self.macros = old.macros;
        self.volume = old.volume;
        std::mem::swap(&mut self.ccs, &mut old.ccs);
        self.was_playing = old.was_playing;
        for s in self.slots.iter_mut() {
            let Some(&o) = old.index.get(&s.id) else { continue };
            let os = &mut old.slots[o];
            if std::ptr::eq(os.desc, s.desc) && os.data_key == s.data_key && os.nch == s.nch {
                std::mem::swap(&mut s.module, &mut os.module);
                std::mem::swap(&mut s.outs, &mut os.outs);
            }
        }
    }

    /// Sets a knob from the UI or a controller (no rebuild).
    pub fn set_knob(&mut self, module: u32, knob: &str, value: f32) {
        let Some(&s) = self.index.get(&module) else { return };
        let Some(k) = self.slots[s].desc.knob(knob) else { return };
        self.set_knob_at(s, k, value);
    }

    fn set_knob_at(&mut self, s: usize, k: usize, value: f32) {
        let slot = &mut self.slots[s];
        let d = &slot.desc.knobs[k];
        let v = value.clamp(d.min, d.max);
        slot.base[k] = v;
        slot.knobs[k] = [v; MAX_VOICES];
    }

    pub fn knob_value(&self, module: u32, knob: &str) -> Option<f32> {
        let &s = self.index.get(&module)?;
        let k = self.slots[s].desc.knob(knob)?;
        Some(self.slots[s].base[k])
    }

    pub fn event(&mut self, e: Event) {
        match e {
            Event::NoteOn { note, velocity, .. } => {
                if velocity <= 0.0 {
                    self.voices.note_off(note)
                } else {
                    self.voices.note_on(note, velocity)
                }
            }
            Event::NoteOff { note, .. } => self.voices.note_off(note),
            Event::PitchBend { value, .. } => self.voices.bend = value.clamp(-1.0, 1.0),
            Event::Pressure { note, value, .. } => self.voices.pressure(note, value),
            Event::AllNotesOff => self.voices.all_off(),
            Event::Cc { channel, cc, value } => {
                let ch = (channel.clamp(1, 16) - 1) as usize;
                let cc = cc.min(127);
                self.ccs[ch][cc as usize] = value;
                self.last_cc = Some(Learned { channel, cc });
                match cc {
                    1 => self.voices.modwheel = value,
                    64 => self.voices.set_sustain(value >= 0.5),
                    120 | 123 => self.voices.all_off(),
                    _ => {}
                }
                for i in 0..self.mappings.len() {
                    let (mch, mcc, to) = self.mappings[i];
                    if mcc != cc || (mch != 0 && mch != channel) {
                        continue;
                    }
                    match to {
                        MapTo::Knob(s, k) => {
                            let d = &self.slots[s].desc.knobs[k];
                            let v = d.from_norm(value);
                            self.set_knob_at(s, k, v);
                        }
                        MapTo::Macro(m) => self.macros[m] = value,
                        MapTo::Volume => self.volume = value,
                    }
                }
            }
        }
    }

    /// Runs one sample. `audio_in` is the plugin's input (for audio-in modules).
    pub fn tick(&mut self, t: &Transport, audio_in: [f32; 2], offset: u32) -> [f32; 2] {
        self.sinks.main = [0.0; 2];
        self.sinks.loop_send = [0.0; 2];
        let started = t.restart || (t.playing && !self.was_playing);
        self.was_playing = t.playing;
        let ctx = Ctx {
            sr: self.sr,
            dt: 1.0 / self.sr,
            bpm: t.bpm,
            beat: t.beat,
            playing: t.playing,
            started,
            voices: &self.voices,
            audio_in,
            offset,
            macros: &self.macros,
            ccs: &self.ccs,
        };
        let nvoices = self.voices.count;
        for oi in 0..self.order.len() {
            let i = self.order[oi];
            // gather: inputs from cables, then modulation onto knobs
            let nch = self.slots[i].nch;
            let raw = self.slots[i].desc.voice_inputs;
            {
                let ninp = self.slots[i].ins.len();
                for p in 0..ninp {
                    self.slots[i].ins[p] = [0.0; MAX_VOICES];
                }
            }
            for f in 0..self.slots[i].feeds.len() {
                let feed = self.slots[i].feeds[f];
                let src = &self.slots[feed.src];
                let lane = src.outs[feed.src_port];
                let snch = src.nch;
                let dst = &mut self.slots[i].ins[feed.port];
                if snch == nch || raw {
                    let n = if raw { snch } else { nch };
                    for c in 0..n {
                        dst[c] += lane[c] * feed.amount;
                    }
                } else if snch == 1 {
                    for c in 0..nch {
                        dst[c] += lane[0] * feed.amount;
                    }
                } else {
                    // poly into mono: the voices are summed
                    let mut sum = 0.0;
                    for c in 0..snch.min(nvoices) {
                        sum += lane[c];
                    }
                    dst[0] += sum * feed.amount;
                }
            }
            if !self.slots[i].mods.is_empty() {
                // start from the base value, then add each modulation
                for k in 0..self.slots[i].base.len() {
                    let b = self.slots[i].base[k];
                    self.slots[i].knobs[k] = [b; MAX_VOICES];
                }
                for m in 0..self.slots[i].mods.len() {
                    let km = self.slots[i].mods[m];
                    let src = &self.slots[km.src];
                    let lane = src.outs[km.src_port];
                    let snch = src.nch;
                    let d = &self.slots[i].desc.knobs[km.knob];
                    let base = self.slots[i].base[km.knob];
                    for c in 0..nch {
                        let x = if snch == 1 { lane[0] } else if snch == nch { lane[c] } else { lane[0] };
                        let cur = self.slots[i].knobs[km.knob][c];
                        let v = if d.log && d.min > 0.0 {
                            cur * (d.max / d.min).powf(km.amount * x)
                        } else {
                            cur + km.amount * x * d.range()
                        };
                        let _ = base;
                        self.slots[i].knobs[km.knob][c] = v.clamp(d.min, d.max);
                    }
                }
            }
            let slot = &mut self.slots[i];
            let mut io = Io {
                nch,
                ins: &slot.ins,
                connected: &slot.connected,
                knobs: &slot.knobs,
                outs: &mut slot.outs,
                ctx: &ctx,
                sinks: &mut self.sinks,
            };
            slot.module.process(&mut io);
        }
        self.voices.end_sample();
        let v = self.volume;
        let mut out = self.sinks.main;
        for o in out.iter_mut() {
            *o = (*o * v).clamp(-4.0, 4.0);
            if !o.is_finite() {
                *o = 0.0;
            }
        }
        out
    }

    /// MIDI to send since the last call.
    pub fn take_midi_out(&mut self) -> impl Iterator<Item = MidiOut> + '_ {
        self.sinks.midi_out.drain(..)
    }

    /// Sets a knob by its index (no lookup by name, no allocation).
    pub fn set_knob_index(&mut self, module: u32, knob: usize, value: f32) {
        let Some(&s) = self.index.get(&module) else { return };
        if knob < self.slots[s].base.len() {
            self.set_knob_at(s, knob, value);
        }
    }

    /// Fills `out` with each module's display values, reusing its buffers
    /// (allocates only when the set of displays grows).
    pub fn fill_displays(&mut self, out: &mut Vec<(u32, Vec<f32>)>) {
        let mut n = 0;
        for s in &self.slots {
            self.disp.clear();
            s.module.display(&mut self.disp);
            if self.disp.is_empty() {
                continue;
            }
            if n == out.len() {
                out.push((s.id, Vec::with_capacity(self.disp.len())));
            }
            out[n].0 = s.id;
            out[n].1.clear();
            out[n].1.extend_from_slice(&self.disp);
            n += 1;
        }
        out.truncate(n);
    }

    /// Values for each module's display, keyed by module id.
    pub fn displays(&mut self) -> Vec<(u32, Vec<f32>)> {
        let mut out = vec![];
        for s in &self.slots {
            self.disp.clear();
            s.module.display(&mut self.disp);
            if !self.disp.is_empty() {
                out.push((s.id, self.disp.clone()));
            }
        }
        out
    }

    /// The current value at an output, voice 0 (for jack lights in the UI).
    pub fn output_value(&self, module: u32, port: usize) -> f32 {
        self.index.get(&module).map(|&s| self.slots[s].outs.get(port).map_or(0.0, |l| l[0])).unwrap_or(0.0)
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    pub fn module_count(&self) -> usize {
        self.slots.len()
    }
}

/// Renders a patch offline: plays `notes` (start beat, length in beats, note,
/// velocity) and returns stereo samples. Used by the tests and the demo renderer.
pub fn render(patch: &Patch, sr: f32, bpm: f32, seconds: f32, notes: &[(f64, f64, u8, f32)]) -> Result<Vec<[f32; 2]>, String> {
    let mut e = Engine::build(patch, sr)?;
    let n = (seconds * sr) as usize;
    let mut out = Vec::with_capacity(n);
    let beats_per_sample = bpm as f64 / 60.0 / sr as f64;
    let mut ons: Vec<(f64, bool, u8, f32)> = vec![];
    for &(start, len, note, vel) in notes {
        ons.push((start, true, note, vel));
        ons.push((start + len, false, note, vel));
    }
    ons.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
    let mut next = 0;
    for i in 0..n {
        let beat = i as f64 * beats_per_sample;
        while next < ons.len() && ons[next].0 <= beat {
            let (_, on, note, vel) = ons[next];
            if on {
                e.event(Event::NoteOn { channel: 1, note, velocity: vel });
            } else {
                e.event(Event::NoteOff { channel: 1, note });
            }
            next += 1;
        }
        // a little input signal so audio-in patches make sound offline
        let x = 0.2 * ((i as f32 * 220.0 * std::f32::consts::TAU / sr).sin());
        let s = e.tick(&Transport { bpm, beat, playing: true, restart: false }, [x, x], 0);
        out.push(s);
        e.sinks.midi_out.clear();
    }
    Ok(out)
}
