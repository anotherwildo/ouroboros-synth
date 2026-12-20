//! Ouroboros Synth as a CLAP/VST3 plugin and a standalone app.
//!
//! The editor owns the patch. Whenever a cable, module or setting changes, it
//! builds a new engine off the audio thread and hands it over; the audio thread
//! swaps it in (taking over oscillator phases, held notes and sequencer steps)
//! and hands the old one back to be dropped. Knob moves go over a small queue
//! with no rebuild.

use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use parking_lot::Mutex;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use synth_core::engine::{Engine, Event, Learned, Transport};
use synth_core::module::MidiOut;
use synth_core::patch::Patch;

mod gui;
mod tutor;
pub mod platform;
mod support;

pub const URL: &str = "https://github.com/anotherwildo/ouroboros-synth";

/// What the editor and the audio thread share.
pub struct Shared {
    pub patch: Mutex<Patch>,
    /// A new engine waiting to be swapped in.
    pending: Mutex<Option<Box<Engine>>>,
    /// The engine it replaced, to be dropped off the audio thread.
    trash: Mutex<Vec<Box<Engine>>>,
    /// Knob moves: (module id, knob index, value).
    knobs: Mutex<Vec<(u32, usize, f32)>>,
    /// Notes from the on-screen keyboard: (note, velocity; 0 = off).
    pub notes: Mutex<Vec<(u8, f32)>>,
    pub displays: Mutex<Vec<(u32, Vec<f32>)>>,
    pub learned: Mutex<Option<Learned>>,
    pub sample_rate: AtomicU32,
    pub peak: AtomicU32,
    pub beat: AtomicU64,
    pub error: Mutex<Option<String>>,
    pub held: Mutex<Vec<u8>>,
    /// Bumped when the host restores a project, so the editor reloads.
    pub generation: AtomicU32,
    pub panic: AtomicBool,
}

impl Shared {
    fn new() -> Self {
        Shared {
            patch: Mutex::new(synth_core::presets::all().into_iter().nth(1).unwrap_or_default()),
            pending: Mutex::new(None),
            trash: Mutex::new(Vec::with_capacity(16)),
            knobs: Mutex::new(Vec::with_capacity(1024)),
            notes: Mutex::new(Vec::with_capacity(256)),
            displays: Mutex::new(vec![]),
            learned: Mutex::new(None),
            sample_rate: AtomicU32::new(48_000f32.to_bits()),
            peak: AtomicU32::new(0),
            beat: AtomicU64::new(0),
            error: Mutex::new(None),
            held: Mutex::new(Vec::with_capacity(128)),
            generation: AtomicU32::new(0),
            panic: AtomicBool::new(false),
        }
    }

    pub fn sr(&self) -> f32 {
        f32::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }

    /// Builds the current patch and queues it for the audio thread.
    pub fn rebuild(&self) {
        let p = self.patch.lock().clone();
        match Engine::build(&p, self.sr()) {
            Ok(e) => {
                *self.pending.lock() = Some(Box::new(e));
                *self.error.lock() = None;
            }
            Err(e) => *self.error.lock() = Some(e),
        }
        self.trash.lock().clear();
    }

    /// Sets a knob in the patch and on the running engine.
    pub fn set_knob(&self, module: u32, knob: usize, id: &str, value: f32) {
        if let Some(m) = self.patch.lock().module_mut(module) {
            m.knobs.insert(id.to_string(), value);
        }
        self.knobs.lock().push((module, knob, value));
    }

    pub fn note(&self, note: u8, vel: f32) {
        self.notes.lock().push((note, vel));
    }
}

/// The patch, saved inside the DAW project (and restored from it).
pub struct PatchField(pub Arc<Shared>);

impl<'a> PersistentField<'a, String> for PatchField {
    fn set(&self, text: String) {
        if let Ok(p) = Patch::from_json(&text) {
            *self.0.patch.lock() = p;
            self.0.generation.fetch_add(1, Ordering::Relaxed);
            self.0.rebuild();
        }
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&String) -> R,
    {
        let text = self.0.patch.lock().to_json();
        f(&text)
    }
}

#[derive(Enum, Debug, PartialEq, Clone, Copy)]
pub enum ClockMode {
    #[name = "Host (runs on when stopped)"]
    Host,
    #[name = "Internal"]
    Internal,
}

#[derive(Params)]
pub struct SynthParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
    #[persist = "patch"]
    pub patch: PatchField,

    #[id = "m1"]
    pub m1: FloatParam,
    #[id = "m2"]
    pub m2: FloatParam,
    #[id = "m3"]
    pub m3: FloatParam,
    #[id = "m4"]
    pub m4: FloatParam,
    #[id = "m5"]
    pub m5: FloatParam,
    #[id = "m6"]
    pub m6: FloatParam,
    #[id = "m7"]
    pub m7: FloatParam,
    #[id = "m8"]
    pub m8: FloatParam,
    #[id = "volume"]
    pub volume: FloatParam,
    #[id = "clock"]
    pub clock: EnumParam<ClockMode>,
    #[id = "bpm"]
    pub bpm: FloatParam,
}

impl SynthParams {
    pub fn macros(&self) -> [&FloatParam; 8] {
        [&self.m1, &self.m2, &self.m3, &self.m4, &self.m5, &self.m6, &self.m7, &self.m8]
    }
}

fn macro_param(n: usize) -> FloatParam {
    FloatParam::new(format!("Macro {n}"), 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(20.0))
}

pub struct OuroborosSynth {
    params: Arc<SynthParams>,
    shared: Arc<Shared>,
    engine: Option<Box<Engine>>,
    sr: f32,
    beat: f64,
    last_macros: [f32; 8],
    last_volume: f32,
    display_ctr: u32,
    was_playing: bool,
}

pub static STANDALONE: AtomicBool = AtomicBool::new(false);

impl Default for OuroborosSynth {
    fn default() -> Self {
        let shared = Arc::new(Shared::new());
        let params = Arc::new(SynthParams {
            editor_state: EguiState::from_size(gui::WIDTH, gui::HEIGHT),
            patch: PatchField(shared.clone()),
            m1: macro_param(1),
            m2: macro_param(2),
            m3: macro_param(3),
            m4: macro_param(4),
            m5: macro_param(5),
            m6: macro_param(6),
            m7: macro_param(7),
            m8: macro_param(8),
            volume: FloatParam::new("Volume", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 }).with_smoother(SmoothingStyle::Linear(20.0)),
            clock: EnumParam::new("Clock", ClockMode::Host),
            bpm: FloatParam::new("Internal tempo", 120.0, FloatRange::Linear { min: 30.0, max: 300.0 }).with_step_size(0.1).with_unit(" BPM"),
        });
        OuroborosSynth { params, shared, engine: None, sr: 48_000.0, beat: 0.0, last_macros: [-1.0; 8], last_volume: -1.0, display_ctr: 0, was_playing: false }
    }
}

impl Plugin for OuroborosSynth {
    const NAME: &'static str = "Ouroboros Synth";
    const VENDOR: &'static str = "William Maitland";
    const URL: &'static str = URL;
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_output_ports: &[new_nonzero_u32(8), new_nonzero_u32(2)],
            names: PortNames { layout: Some("Stereo + CV + loop send"), main_input: Some("Audio in"), main_output: Some("Main"), aux_inputs: &[], aux_outputs: &["CV 1-8", "Loop send"] },
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout { main_input_channels: None, main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        gui::create(self.shared.clone(), self.params.clone())
    }

    fn initialize(&mut self, _layout: &AudioIOLayout, cfg: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        self.sr = cfg.sample_rate;
        self.shared.sample_rate.store(cfg.sample_rate.to_bits(), Ordering::Relaxed);
        let p = self.shared.patch.lock().clone();
        match Engine::build(&p, self.sr) {
            Ok(e) => self.engine = Some(Box::new(e)),
            Err(e) => {
                *self.shared.error.lock() = Some(e);
                self.engine = Engine::build(&synth_core::presets::init(), self.sr).ok().map(Box::new);
            }
        }
        *self.shared.pending.lock() = None;
        self.last_macros = [-1.0; 8];
        self.last_volume = -1.0;
        true
    }

    fn reset(&mut self) {
        if let Some(e) = self.engine.as_mut() {
            e.event(Event::AllNotesOff);
        }
    }

    fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers, ctx: &mut impl ProcessContext<Self>) -> ProcessStatus {
        // a new patch from the editor?
        if let Some(mut slot) = self.shared.pending.try_lock() {
            if let Some(mut new) = slot.take() {
                if let Some(mut old) = self.engine.take() {
                    new.take_state(&mut old);
                    // hand the old engine back to be freed off the audio thread
                    // (the list keeps spare room, so pushing doesn't allocate)
                    match self.shared.trash.try_lock() {
                        Some(mut t) if t.len() < t.capacity() => t.push(old),
                        _ => drop(old),
                    }
                }
                self.engine = Some(new);
                self.last_macros = [-1.0; 8];
                self.last_volume = -1.0;
            }
        }
        let Some(engine) = self.engine.as_mut() else {
            for ch in buffer.as_slice() {
                ch.fill(0.0);
            }
            return ProcessStatus::Normal;
        };
        if let Some(mut q) = self.shared.knobs.try_lock() {
            for &(m, k, v) in q.iter() {
                engine.set_knob_index(m, k, v);
            }
            q.clear();
        }
        if let Some(mut q) = self.shared.notes.try_lock() {
            for &(n, v) in q.iter() {
                engine.event(if v > 0.0 { Event::NoteOn { channel: 1, note: n, velocity: v } } else { Event::NoteOff { channel: 1, note: n } });
            }
            q.clear();
        }
        if self.shared.panic.swap(false, Ordering::Relaxed) {
            engine.event(Event::AllNotesOff);
        }
        // macros and volume: a parameter that moved wins; otherwise a controller can move them
        let macros = self.params.macros();
        for i in 0..8 {
            let v = macros[i].value();
            if v != self.last_macros[i] {
                engine.macros[i] = v;
                self.last_macros[i] = v;
            }
        }
        let vol = self.params.volume.value();
        if vol != self.last_volume {
            engine.volume = vol;
            self.last_volume = vol;
        }

        // the clock: the host's while it plays, the internal one otherwise
        let t = ctx.transport();
        let host_bpm = t.tempo.unwrap_or(self.params.bpm.value() as f64) as f32;
        let internal = self.params.clock.value() == ClockMode::Internal;
        let (bpm, host_pos) = if internal { (self.params.bpm.value(), None) } else { (host_bpm, if t.playing { t.pos_beats() } else { None }) };
        if let Some(p) = host_pos {
            self.beat = p;
        }
        let host_started = t.playing && !self.was_playing;
        self.was_playing = t.playing;
        let bps = bpm as f64 / 60.0 / self.sr as f64;

        let n = buffer.samples();
        let mut next = ctx.next_event();
        let (main, _) = (buffer.as_slice(), ());
        let (cv_buf, loop_buf) = match aux.outputs {
            [cv, lp, ..] => (Some(cv), Some(lp)),
            _ => (None, None),
        };
        let mut cv_buf = cv_buf;
        let mut loop_buf = loop_buf;
        let mut peak = 0.0f32;
        for i in 0..n {
            while let Some(ev) = next {
                if ev.timing() as usize > i {
                    break;
                }
                match ev {
                    NoteEvent::NoteOn { channel, note, velocity, .. } => engine.event(Event::NoteOn { channel: channel + 1, note, velocity }),
                    NoteEvent::NoteOff { channel, note, .. } => engine.event(Event::NoteOff { channel: channel + 1, note }),
                    NoteEvent::MidiCC { channel, cc, value, .. } => engine.event(Event::Cc { channel: channel + 1, cc, value }),
                    NoteEvent::MidiPitchBend { channel, value, .. } => engine.event(Event::PitchBend { channel: channel + 1, value: value * 2.0 - 1.0 }),
                    NoteEvent::MidiChannelPressure { channel, pressure, .. } => engine.event(Event::Pressure { channel: channel + 1, note: None, value: pressure }),
                    NoteEvent::PolyPressure { channel, note, pressure, .. } => engine.event(Event::Pressure { channel: channel + 1, note: Some(note), value: pressure }),
                    _ => {}
                }
                next = ctx.next_event();
            }
            let inp = if main.len() >= 2 { [main[0][i], main[1][i]] } else { [0.0; 2] };
            // sequencers restart when the host starts playing
            let tr = Transport { bpm, beat: self.beat, playing: true, restart: i == 0 && host_started };
            let out = engine.tick(&tr, inp, i as u32);
            self.beat += bps;
            if main.len() >= 2 {
                main[0][i] = out[0];
                main[1][i] = out[1];
            }
            peak = peak.max(out[0].abs()).max(out[1].abs());
            if let Some(cv) = cv_buf.as_deref_mut() {
                let ch = cv.as_slice();
                for (k, c) in ch.iter_mut().enumerate().take(8) {
                    c[i] = engine.sinks.cv[k];
                }
            }
            if let Some(lp) = loop_buf.as_deref_mut() {
                let ch = lp.as_slice();
                for (k, c) in ch.iter_mut().enumerate().take(2) {
                    c[i] = engine.sinks.loop_send[k];
                }
            }
        }
        // MIDI out to hardware synths
        for m in engine.take_midi_out() {
            let ev = match m {
                MidiOut::NoteOn { channel, note, velocity, offset } => NoteEvent::NoteOn { timing: offset, voice_id: None, channel: channel - 1, note, velocity },
                MidiOut::NoteOff { channel, note, offset } => NoteEvent::NoteOff { timing: offset, voice_id: None, channel: channel - 1, note, velocity: 0.0 },
                MidiOut::Cc { channel, cc, value, offset } => NoteEvent::MidiCC { timing: offset, channel: channel - 1, cc, value },
                MidiOut::PitchBend { channel, value, offset } => NoteEvent::MidiPitchBend { timing: offset, channel: channel - 1, value: value * 0.5 + 0.5 },
            };
            ctx.send_event(ev);
        }
        // what the editor shows
        let old = f32::from_bits(self.shared.peak.load(Ordering::Relaxed));
        self.shared.peak.store(peak.max(old * 0.9).to_bits(), Ordering::Relaxed);
        self.shared.beat.store(self.beat.to_bits(), Ordering::Relaxed);
        if let Some(l) = engine.last_cc.take() {
            if let Some(mut s) = self.shared.learned.try_lock() {
                *s = Some(l);
            }
        }
        self.display_ctr += n as u32;
        if self.display_ctr as f32 > self.sr / 30.0 {
            self.display_ctr = 0;
            if let Some(mut d) = self.shared.displays.try_lock() {
                engine.fill_displays(&mut d);
            }
            if let Some(mut h) = self.shared.held.try_lock() {
                h.clear();
                h.extend_from_slice(&engine.voices.held);
            }
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for OuroborosSynth {
    const CLAP_ID: &'static str = "net.williammaitland.ouroboros-synth";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A modular, repatchable synth room: oscillators, wavetable, FM, physical models, granular, sequencers, effects and CV out");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(URL);
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Synthesizer, ClapFeature::Stereo];
}

impl Vst3Plugin for OuroborosSynth {
    const VST3_CLASS_ID: [u8; 16] = *b"OuroborosSynth01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nih_export_clap!(OuroborosSynth);
nih_export_vst3!(OuroborosSynth);
