use synth_core::engine::{Engine, Event, Transport};
use synth_core::module::MidiOut;
use synth_core::modules;
use synth_core::patch::Patch;
use synth_core::presets;

const SR: f32 = 48_000.0;

fn chord_notes() -> Vec<(f64, f64, u8, f32)> {
    vec![
        (0.0, 3.0, 48, 0.9),
        (0.0, 3.0, 55, 0.8),
        (0.0, 3.0, 60, 0.8),
        (0.0, 3.0, 64, 0.7),
        (4.0, 0.5, 67, 1.0),
        (4.5, 0.5, 69, 0.6),
        (5.0, 1.5, 72, 0.9),
    ]
}

fn stats(s: &[[f32; 2]]) -> (f32, f32) {
    let peak = s.iter().fold(0.0f32, |a, x| a.max(x[0].abs()).max(x[1].abs()));
    let rms = (s.iter().map(|x| x[0] * x[0] + x[1] * x[1]).sum::<f32>() / (2 * s.len()) as f32).sqrt();
    (peak, rms)
}

#[test]
fn every_preset_plays_cleanly() {
    for p in presets::all() {
        let out = synth_core::render(&p, SR, 120.0, 4.0, &chord_notes()).unwrap();
        assert!(out.iter().all(|x| x[0].is_finite() && x[1].is_finite()), "{}: NaN", p.name);
        let (peak, rms) = stats(&out);
        if p.name == "Hardware & Eurorack" {
            assert!(peak < 1e-6, "{}: should be silent", p.name);
            continue;
        }
        assert!(rms > 0.003, "{}: too quiet (rms {rms})", p.name);
        assert!(peak <= 1.0, "{}: too loud (peak {peak})", p.name);
        println!("{:24} peak {peak:.2} rms {rms:.3}", p.name);
    }
}

#[test]
fn presets_round_trip_as_json() {
    for p in presets::all() {
        let j = p.to_json();
        let q = Patch::from_json(&j).unwrap();
        assert_eq!(p, q);
    }
}

#[test]
fn every_module_runs_alone_and_poly() {
    // each module on its own, every input fed a test signal, mono and poly
    for d in modules::ALL {
        for poly in [false, true] {
            let mut p = Patch::default();
            let kb = p.add("keyboard", 0, 0).unwrap();
            let lfo = p.add("lfo", 0, 1).unwrap();
            let id = p.add(d.kind, 3, 0).unwrap();
            if d.poly_switchable {
                p.module_mut(id).unwrap().poly = Some(poly);
            }
            for inp in d.inputs {
                let src = match inp.signal {
                    synth_core::module::Signal::Pitch => (kb, "pitch"),
                    synth_core::module::Signal::Gate => (kb, "gate"),
                    _ => (lfo, "sine"),
                };
                p.connect(src, (id, inp.id), 1.0);
            }
            let out = p.add("output", 8, 0).unwrap();
            if let Some(o) = d.outputs.first() {
                p.connect((id, o.id), (out, "l"), 1.0);
            }
            let notes = [(0.0, 1.0, 60u8, 0.9f32), (0.5, 1.0, 64, 0.7)];
            let s = synth_core::render(&p, SR, 120.0, 1.0, &notes).unwrap();
            assert!(s.iter().all(|x| x[0].is_finite()), "{} ({}) made NaN", d.name, if poly { "poly" } else { "mono" });
        }
        // knob metadata is sane
        for k in d.knobs {
            assert!(k.min < k.max || k.is_switch(), "{}: {}", d.name, k.id);
            assert!(k.default >= k.min && k.default <= k.max, "{}: {} default", d.name, k.id);
            assert!(!k.log || k.min > 0.0, "{}: {} log needs min > 0", d.name, k.id);
        }
        let mut ids: Vec<&str> = d.inputs.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), d.inputs.len(), "{}: duplicate input ids", d.name);
    }
}

#[test]
fn vco_pitch_is_in_tune() {
    let mut p = Patch::default();
    p.mono = true;
    let kb = p.add("keyboard", 0, 0).unwrap();
    let osc = p.add("vco", 3, 0).unwrap();
    let t = p.add("tuner", 6, 0).unwrap();
    let out = p.add("output", 9, 0).unwrap();
    p.connect((kb, "pitch"), (osc, "pitch"), 1.0);
    p.connect((osc, "sine"), (t, "in"), 1.0);
    p.connect((osc, "sine"), (out, "l"), 1.0);
    let mut e = Engine::build(&p, SR).unwrap();
    e.event(Event::NoteOn { channel: 1, note: 69, velocity: 1.0 });
    for _ in 0..(SR as usize / 2) {
        e.tick(&Transport { bpm: 120.0, beat: 0.0, playing: false, restart: false }, [0.0; 2], 0);
    }
    let d = e.displays();
    let hz = d.iter().find(|(id, _)| *id == t).unwrap().1[0];
    assert!((hz - 440.0).abs() < 1.5, "A4 measured {hz} Hz");
}

#[test]
fn voices_allocate_and_steal() {
    let mut v = synth_core::engine::VoiceState::new();
    v.count = 2;
    v.note_on(60, 1.0);
    v.note_on(64, 1.0);
    v.note_on(67, 1.0); // steals the oldest (60)
    let notes: Vec<u8> = v.voices[..2].iter().map(|x| x.note).collect();
    assert!(notes.contains(&64) && notes.contains(&67));
    v.note_off(64);
    assert!(v.voices[..2].iter().any(|x| x.note == 67 && x.gate));
    // mono: last-note priority and fall back to the held key
    let mut m = synth_core::engine::VoiceState::new();
    m.mono = true;
    m.note_on(60, 1.0);
    m.note_on(62, 1.0);
    assert_eq!(m.voices[0].note, 62);
    m.note_off(62);
    assert_eq!(m.voices[0].note, 60);
    assert!(m.voices[0].gate);
}

#[test]
fn feedback_loops_are_allowed() {
    let mut p = Patch::default();
    let a = p.add("vco", 0, 0).unwrap();
    let b = p.add("vco", 3, 0).unwrap();
    let out = p.add("output", 6, 0).unwrap();
    p.connect((a, "sine"), (b, "fm"), 0.5);
    p.connect((b, "sine"), (a, "fm"), 0.5);
    p.connect((b, "saw"), (out, "l"), 1.0);
    let s = synth_core::render(&p, SR, 120.0, 0.5, &[]).unwrap();
    assert!(s.iter().all(|x| x[0].is_finite()));
}

#[test]
fn quantizer_and_euclid() {
    use synth_core::modules::sequencing::{euclid_hit, quantize};
    // C minor pentatonic: E (4 semis) snaps to E♭ (3) or F (5)
    let q = quantize(4.0 / 12.0, 6, 0) * 12.0;
    assert!((q - 3.0).abs() < 1e-4 || (q - 5.0).abs() < 1e-4);
    let tresillo: Vec<bool> = (0..8).map(|i| euclid_hit(8, 3, i)).collect();
    assert_eq!(tresillo.iter().filter(|&&x| x).count(), 3);
}

#[test]
fn midi_out_sends_notes() {
    let mut p = Patch::default();
    let kb = p.add("keyboard", 0, 0).unwrap();
    let mo = p.add("midi_out", 3, 0).unwrap();
    p.connect((kb, "pitch"), (mo, "pitch"), 1.0);
    p.connect((kb, "gate"), (mo, "gate"), 1.0);
    let mut e = Engine::build(&p, SR).unwrap();
    e.event(Event::NoteOn { channel: 1, note: 64, velocity: 0.5 });
    let t = Transport { bpm: 120.0, beat: 0.0, playing: false, restart: false };
    e.tick(&t, [0.0; 2], 0);
    let got: Vec<MidiOut> = e.take_midi_out().collect();
    assert!(got.iter().any(|m| matches!(m, MidiOut::NoteOn { note: 64, .. })), "{got:?}");
    e.event(Event::NoteOff { channel: 1, note: 64 });
    e.tick(&t, [0.0; 2], 0);
    let got: Vec<MidiOut> = e.take_midi_out().collect();
    assert!(got.iter().any(|m| matches!(m, MidiOut::NoteOff { note: 64, .. })));
}

#[test]
fn mappings_move_knobs_and_macros() {
    let mut p = presets::all().into_iter().find(|p| p.name == "Classic poly").unwrap();
    presets::apply_controller(&mut p, presets::Controller::Midimix);
    let mut e = Engine::build(&p, SR).unwrap();
    e.event(Event::Cc { channel: 1, cc: 19, value: 0.75 }); // fader 1
    assert_eq!(e.macros[0], 0.75);
    // knob 1 of strip 1 moves the first non-I/O module's first knob
    let first = p.modules.iter().filter(|m| !["keyboard", "output", "macros", "audio_in"].contains(&m.kind.as_str())).min_by_key(|m| (m.y, m.x)).unwrap();
    e.event(Event::Cc { channel: 1, cc: 16, value: 1.0 });
    let d = modules::find(&first.kind).unwrap();
    assert_eq!(e.knob_value(first.id, d.knobs[0].id), Some(d.knobs[0].max));
}

#[test]
fn rebuilding_keeps_running_state() {
    let p = presets::all().into_iter().find(|p| p.name == "Classic poly").unwrap();
    let mut a = Engine::build(&p, SR).unwrap();
    a.event(Event::NoteOn { channel: 1, note: 60, velocity: 1.0 });
    let t = Transport { bpm: 120.0, beat: 0.0, playing: false, restart: false };
    for _ in 0..4800 {
        a.tick(&t, [0.0; 2], 0);
    }
    let mut b = Engine::build(&p, SR).unwrap();
    b.take_state(&mut a);
    let s = b.tick(&t, [0.0; 2], 0);
    assert!(s[0].abs() > 1e-4, "the held note kept sounding");
}

#[test]
fn runs_in_real_time() {
    // the heaviest presets, 8 voices held, must run well under real time
    for name in ["Classic poly", "Wavetable pad", "Additive organ", "FM electric piano"] {
        let p = presets::all().into_iter().find(|p| p.name == name).unwrap();
        let notes: Vec<_> = (0..8).map(|i| (0.0, 20.0, 48 + i * 3, 0.8)).collect();
        let t0 = std::time::Instant::now();
        synth_core::render(&p, SR, 120.0, 5.0, &notes).unwrap();
        let x = t0.elapsed().as_secs_f32() / 5.0;
        println!("{name}: {:.1}% of one core", x * 100.0);
        assert!(x < if cfg!(debug_assertions) { 3.0 } else { 0.5 }, "{name} too slow: {x}");
    }
}
