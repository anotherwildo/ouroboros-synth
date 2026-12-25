//! The preset voices: complete patches built from the rack's modules, so every
//! one can be opened up and repatched. Most route the eight macros onto their
//! main knobs, so a controller (or the DAW) plays them straight away.

use crate::patch::{Mapping, Patch, Target};

struct B {
    p: Patch,
}

impl B {
    fn new(name: &str, category: &str, notes: &str) -> B {
        B { p: Patch { name: name.into(), category: category.into(), notes: notes.into(), ..Patch::default() } }
    }
    fn m(&mut self, kind: &str, x: i32, y: i32, knobs: &[(&str, f32)]) -> u32 {
        let id = self.p.add(kind, x, y).unwrap_or_else(|| panic!("no module {kind}"));
        let m = self.p.module_mut(id).unwrap();
        for (k, v) in knobs {
            assert!(m.knobs.contains_key(*k), "{kind} has no knob {k}");
            m.knobs.insert(k.to_string(), *v);
        }
        id
    }
    fn c(&mut self, a: u32, out: &str, b: u32, inp: &str) {
        self.p.connect((a, out), (b, inp), 1.0);
    }
    fn ca(&mut self, a: u32, out: &str, b: u32, inp: &str, amt: f32) {
        self.p.connect((a, out), (b, inp), amt);
    }
    fn k(&mut self, a: u32, out: &str, b: u32, knob: &str, amt: f32) {
        self.p.modulate((a, out), (b, knob), amt);
    }
    fn data(&mut self, id: u32, v: serde_json::Value) {
        self.p.module_mut(id).unwrap().data = v;
    }
    fn macros(&mut self, names: &[&str]) -> u32 {
        self.p.macro_names = names.iter().map(|s| s.to_string()).collect();
        self.m("macros", 0, 2, &[])
    }
    fn done(self) -> Patch {
        let e = self.p.check();
        assert!(e.is_empty(), "{}: {e:?}", self.p.name);
        self.p
    }
}

fn classic_poly() -> Patch {
    let mut b = B::new("Classic poly", "Poly", "Two VCOs into a ladder filter, an envelope on the filter and one on the amp, and an LFO on the pulse width. Macros: cutoff, resonance, envelope amount, release.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let v1 = b.m("vco", 3, 0, &[("drift", 0.2)]);
    let v2 = b.m("vco", 7, 0, &[("fine", 7.0), ("drift", 0.2)]);
    let lfo = b.m("lfo", 11, 0, &[("rate", 0.6)]);
    let mix = b.m("mixer", 14, 0, &[("l1", 0.6), ("l2", 0.5)]);
    let fenv = b.m("adsr", 3, 1, &[("a", 0.002), ("d", 0.6), ("s", 0.2), ("r", 0.5)]);
    let aenv = b.m("adsr", 7, 1, &[("a", 0.004), ("d", 0.4), ("s", 0.7), ("r", 0.6), ("vel", 0.6)]);
    let flt = b.m("ladder", 11, 1, &[("cutoff", 600.0), ("res", 0.35), ("mod", 4.0)]);
    let vca = b.m("vca", 15, 1, &[]);
    let pan = b.m("pan", 17, 1, &[("spread", 0.6)]);
    let fx = b.m("looper_fx", 19, 1, &[("type", 6.0), ("a", 0.3), ("b", 0.5), ("mix", 0.35)]);
    let out = b.m("output", 22, 1, &[]);
    b.c(kb, "pitch", v1, "pitch");
    b.c(kb, "pitch", v2, "pitch");
    b.c(lfo, "tri", v2, "pwm");
    b.ca(lfo, "tri", v1, "pwm", 0.5);
    b.c(v1, "saw", mix, "in1");
    b.c(v2, "pulse", mix, "in2");
    b.c(kb, "gate", fenv, "gate");
    b.c(kb, "gate", aenv, "gate");
    b.c(kb, "vel", aenv, "vel");
    b.c(mix, "out", flt, "in");
    b.c(kb, "pitch", flt, "cutoff");
    b.ca(fenv, "env", flt, "mod", 1.0);
    b.c(flt, "out", vca, "in");
    b.c(aenv, "env", vca, "cv");
    b.c(vca, "out", pan, "in");
    b.c(pan, "l", fx, "l");
    b.c(pan, "r", fx, "r");
    b.c(fx, "l", out, "l");
    b.c(fx, "r", out, "r");
    let m = b.macros(&["Cutoff", "Resonance", "Env amount", "Release"]);
    b.k(m, "m1", flt, "cutoff", 0.7);
    b.k(m, "m2", flt, "res", 0.6);
    b.k(m, "m3", flt, "mod", 0.3);
    b.k(m, "m4", aenv, "r", 0.6);
    b.done()
}

fn acid_bass() -> Patch {
    let mut b = B::new("Acid bass line", "Bass", "A 303-style line: the step sequencer plays a mono saw through a resonant ladder, with accents opening the filter. It follows the host's tempo; hold a key to transpose. Macros: cutoff, resonance, decay, accent.");
    b.p.mono = true;
    let kb = b.m("keyboard", 0, 0, &[]);
    let seq = b.m("stepseq", 3, 0, &[("gate", 0.55), ("transpose", -12.0)]);
    let tr = b.m("atten", 11, 0, &[("amount", 1.0), ("offset", 0.0)]);
    let osc = b.m("vco", 13, 0, &[("octave", -1.0)]);
    let env = b.m("adsr", 0, 1, &[("a", 0.001), ("d", 0.25), ("s", 0.0), ("r", 0.05), ("vel", 0.0)]);
    let acc = b.m("vca", 4, 1, &[("gain", 1.0)]);
    let mix = b.m("mixer", 6, 1, &[("l1", 1.0), ("l2", 0.6)]);
    let flt = b.m("ladder", 9, 1, &[("cutoff", 300.0), ("res", 0.75), ("drive", 2.0), ("mod", 4.5)]);
    let amp = b.m("adsr", 13, 1, &[("a", 0.001), ("d", 0.3), ("s", 0.8), ("r", 0.03), ("vel", 0.0)]);
    let vca = b.m("vca", 17, 1, &[]);
    let fx = b.m("delay", 19, 1, &[("div", 7.0), ("fb", 0.35), ("mix", 0.2)]);
    let out = b.m("output", 23, 1, &[]);
    let _ = kb;
    b.c(seq, "pitch", tr, "in");
    b.c(tr, "out", osc, "pitch");
    b.c(seq, "gate", env, "gate");
    b.c(seq, "gate", amp, "gate");
    b.c(seq, "accent", acc, "cv");
    b.c(env, "env", acc, "in");
    b.c(acc, "out", mix, "in1");
    b.c(osc, "saw", flt, "in");
    b.c(mix, "out", flt, "mod");
    b.c(flt, "out", vca, "in");
    b.c(amp, "env", vca, "cv");
    b.c(vca, "out", fx, "l");
    b.c(fx, "l", out, "l");
    b.c(fx, "r", out, "r");
    // the keyboard transposes the sequence
    b.c(kb, "pitch", seq, "transpose");
    let m = b.macros(&["Cutoff", "Resonance", "Decay", "Accent"]);
    b.k(m, "m1", flt, "cutoff", 0.8);
    b.k(m, "m2", flt, "res", 0.25);
    b.k(m, "m3", env, "d", 0.5);
    b.k(m, "m4", mix, "l2", 0.5);
    b.done()
}

fn supersaw_lead() -> Patch {
    let mut b = B::new("Supersaw lead", "Lead", "A mono, legato supersaw with glide, a state-variable filter and a ping-pong delay. Macros: brightness, detune, glide, delay.");
    b.p.mono = true;
    b.p.legato = true;
    let kb = b.m("keyboard", 0, 0, &[("glide", 0.06)]);
    let ss = b.m("supersaw", 3, 0, &[("detune", 0.4)]);
    let env = b.m("adsr", 6, 0, &[("a", 0.01), ("d", 0.8), ("s", 0.5), ("r", 0.3)]);
    let fl = b.m("svf", 10, 0, &[("cutoff", 2500.0), ("res", 0.2), ("mod", 2.0)]);
    let fr = b.m("svf", 14, 0, &[("cutoff", 2500.0), ("res", 0.2), ("mod", 2.0)]);
    let amp = b.m("adsr", 0, 1, &[("a", 0.005), ("d", 0.2), ("s", 0.9), ("r", 0.25)]);
    let vl = b.m("vca", 4, 1, &[]);
    let vr = b.m("vca", 6, 1, &[]);
    let dl = b.m("delay", 8, 1, &[("div", 7.0), ("fb", 0.4), ("mix", 0.25)]);
    let out = b.m("output", 12, 1, &[]);
    b.c(kb, "pitch", ss, "pitch");
    b.c(kb, "gate", env, "gate");
    b.c(kb, "gate", amp, "gate");
    b.c(ss, "l", fl, "in");
    b.c(ss, "r", fr, "in");
    b.c(env, "env", fl, "mod");
    b.c(env, "env", fr, "mod");
    b.c(fl, "lp", vl, "in");
    b.c(fr, "lp", vr, "in");
    b.c(amp, "env", vl, "cv");
    b.c(amp, "env", vr, "cv");
    b.c(vl, "out", dl, "l");
    b.c(vr, "out", dl, "r");
    b.c(dl, "l", out, "l");
    b.c(dl, "r", out, "r");
    let m = b.macros(&["Brightness", "Detune", "Glide", "Delay"]);
    b.k(m, "m1", fl, "cutoff", 0.6);
    b.k(m, "m1", fr, "cutoff", 0.6);
    b.k(m, "m2", ss, "detune", 0.6);
    b.k(m, "m3", kb, "glide", 0.5);
    b.k(m, "m4", dl, "mix", 0.6);
    b.done()
}

fn fm_keys() -> Patch {
    let mut b = B::new("FM electric piano", "Keys", "The classic tine piano: two FM pairs (algorithm 4) with a fast-decaying index, a soft amp envelope and chorus. Macros: bark (index), bell (ratio 3), tremolo, chorus.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let fm = b.m("fm4", 3, 0, &[("alg", 3.0), ("r1", 1.0), ("r2", 1.0), ("r3", 1.0), ("r4", 14.0), ("l1", 1.0), ("l2", 0.55), ("l3", 0.6), ("l4", 0.35), ("index", 1.4), ("decay", 0.9), ("sustain", 0.1), ("fb", 0.0)]);
    let amp = b.m("adsr", 9, 0, &[("a", 0.001), ("d", 2.5), ("s", 0.0), ("r", 0.4), ("vel", 0.8)]);
    let vca = b.m("vca", 13, 0, &[]);
    let lfo = b.m("lfo", 0, 1, &[("rate", 4.5)]);
    let trem = b.m("pan", 3, 1, &[("spread", 0.3)]);
    let fx = b.m("looper_fx", 5, 1, &[("type", 6.0), ("a", 0.25), ("b", 0.6), ("mix", 0.4)]);
    let out = b.m("output", 8, 1, &[]);
    b.c(kb, "pitch", fm, "pitch");
    b.c(kb, "gate", fm, "gate");
    b.c(kb, "vel", fm, "index");
    b.c(kb, "gate", amp, "gate");
    b.c(kb, "vel", amp, "vel");
    b.c(fm, "out", vca, "in");
    b.c(amp, "env", vca, "cv");
    b.c(vca, "out", trem, "in");
    b.c(trem, "l", fx, "l");
    b.c(trem, "r", fx, "r");
    b.c(fx, "l", out, "l");
    b.c(fx, "r", out, "r");
    let m = b.macros(&["Bark", "Bell", "Tremolo", "Chorus"]);
    b.k(m, "m1", fm, "index", 0.4);
    b.k(m, "m2", fm, "l4", 0.6);
    b.k(m, "m4", fx, "mix", 0.6);
    // tremolo depth: the macro scales the LFO onto pan
    let att = b.m("vca", 10, 1, &[]);
    b.c(lfo, "sine", att, "in");
    b.c(m, "m3", att, "cv");
    b.c(att, "out", trem, "pan");
    b.done()
}

fn wavetable_pad() -> Patch {
    let mut b = B::new("Wavetable pad", "Pad", "Slow pads that morph through the wavetable, one LFO per voice so every note moves differently, into Ouroboros's reverb. Macros: position, motion, attack, space.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let wt = b.m("wavetable", 3, 0, &[("pos", 0.35)]);
    let wt2 = b.m("wavetable", 6, 0, &[("pos", 0.55), ("tune", 0.08)]);
    let lfo = b.m("lfo", 9, 0, &[("rate", 0.15), ("polarity", 1.0), ("keyreset", 1.0)]);
    let mix = b.m("mixer", 12, 0, &[("l1", 0.6), ("l2", 0.6)]);
    b.p.module_mut(lfo).unwrap().poly = Some(true);
    let amp = b.m("adsr", 0, 1, &[("a", 1.2), ("d", 1.0), ("s", 0.8), ("r", 2.5), ("vel", 0.3)]);
    let flt = b.m("svf", 4, 1, &[("cutoff", 3000.0), ("res", 0.1)]);
    let vca = b.m("vca", 8, 1, &[]);
    let pan = b.m("pan", 10, 1, &[("spread", 0.8)]);
    let rv = b.m("looper_fx", 12, 1, &[("type", 11.0), ("a", 0.85), ("b", 0.5), ("mix", 0.45)]);
    let out = b.m("output", 15, 1, &[]);
    b.c(kb, "pitch", wt, "pitch");
    b.c(kb, "pitch", wt2, "pitch");
    b.ca(lfo, "tri", wt, "pos", 0.5);
    b.ca(lfo, "sine", wt2, "pos", -0.4);
    b.c(wt, "out", mix, "in1");
    b.c(wt2, "out", mix, "in2");
    b.c(mix, "out", flt, "in");
    b.c(kb, "gate", amp, "gate");
    b.c(kb, "vel", amp, "vel");
    b.c(flt, "lp", vca, "in");
    b.c(amp, "env", vca, "cv");
    b.c(vca, "out", pan, "in");
    b.c(pan, "l", rv, "l");
    b.c(pan, "r", rv, "r");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Position", "Motion", "Attack", "Space"]);
    b.k(m, "m1", wt, "pos", 0.6);
    b.k(m, "m1", wt2, "pos", 0.6);
    b.k(m, "m2", lfo, "rate", 0.6);
    b.k(m, "m3", amp, "a", 0.5);
    b.k(m, "m4", rv, "mix", 0.5);
    b.done()
}

fn plucked() -> Patch {
    let mut b = B::new("Plucked strings", "Plucked", "Physical-model strings, plucked by each note, into reverb. Patch your guitar into the Excite input of the string to make it ring sympathetically. Macros: sustain, damping, brightness, space.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let st = b.m("string", 3, 0, &[("sustain", 0.75), ("damp", 0.35), ("bright", 0.75)]);
    let pan = b.m("pan", 6, 0, &[("spread", 0.7)]);
    let rv = b.m("looper_fx", 8, 0, &[("type", 11.0), ("a", 0.6), ("b", 0.6), ("mix", 0.3)]);
    let out = b.m("output", 11, 0, &[]);
    b.c(kb, "pitch", st, "pitch");
    b.c(kb, "gate", st, "gate");
    b.c(st, "out", pan, "in");
    b.c(pan, "l", rv, "l");
    b.c(pan, "r", rv, "r");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Sustain", "Damping", "Brightness", "Space"]);
    b.k(m, "m1", st, "sustain", 0.3);
    b.k(m, "m2", st, "damp", 0.5);
    b.k(m, "m3", st, "bright", 0.4);
    b.k(m, "m4", rv, "mix", 0.5);
    b.done()
}

fn marimba() -> Patch {
    let mut b = B::new("Marimba & bells", "Percussion", "The modal model as tuned percussion: bars for marimba. Turn Material to Bell or Plate for chimes. Macros: material, decay, tone, space.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let md = b.m("modal", 3, 0, &[("material", 1.0), ("tune", 0.0), ("decay", 0.9), ("tone", 0.3), ("sweep", 0.0), ("snap", 0.1)]);
    let pan = b.m("pan", 7, 0, &[("spread", 0.6)]);
    let rv = b.m("looper_fx", 9, 0, &[("type", 11.0), ("a", 0.5), ("b", 0.5), ("mix", 0.25)]);
    let out = b.m("output", 12, 0, &[]);
    b.c(kb, "pitch", md, "pitch");
    b.c(kb, "trig", md, "trig");
    b.c(kb, "vel", md, "vel");
    b.c(md, "out", pan, "in");
    b.c(pan, "l", rv, "l");
    b.c(pan, "r", rv, "r");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Material", "Decay", "Tone", "Space"]);
    b.k(m, "m1", md, "material", 1.0);
    b.k(m, "m2", md, "decay", 0.4);
    b.k(m, "m3", md, "tone", 0.6);
    b.k(m, "m4", rv, "mix", 0.5);
    b.done()
}

fn generative() -> Patch {
    let mut b = B::new("Generative ambient", "Generative", "Plays itself: a Turing machine wanders through a pentatonic scale, a coin toss thins the notes, and plucked strings and a wavetable drone answer in reverb. Start the host's transport. Macros: change, density, drone, space.");
    let tm = b.m("turing", 0, 0, &[("change", 0.08), ("length", 8.0), ("range", 2.0), ("div", 8.0)]);
    let q = b.m("quantizer", 3, 0, &[("scale", 5.0), ("root", 2.0), ("range", 1.0)]);
    let clk = b.m("clock", 6, 0, &[("div", 8.0), ("swing", 0.2)]);
    let coin = b.m("bernoulli", 9, 0, &[("prob", 0.55)]);
    let st = b.m("string", 11, 0, &[("sustain", 0.85), ("damp", 0.3), ("bright", 0.6)]);
    b.p.module_mut(st).unwrap().poly = Some(false);
    b.p.module_mut(q).unwrap().poly = Some(false);
    let off = b.m("atten", 14, 0, &[("amount", 1.0), ("offset", -1.0)]);
    let wt = b.m("wavetable", 0, 1, &[("pos", 0.15), ("octave", -2.0)]);
    b.p.module_mut(wt).unwrap().poly = Some(false);
    let lfo = b.m("lfo", 3, 1, &[("rate", 0.05), ("polarity", 1.0)]);
    let mix = b.m("mixer", 6, 1, &[("l1", 0.8), ("l2", 0.25)]);
    let dl = b.m("delay", 9, 1, &[("div", 5.0), ("fb", 0.5), ("mix", 0.3)]);
    let rv = b.m("looper_fx", 13, 1, &[("type", 11.0), ("a", 0.9), ("b", 0.4), ("mix", 0.5)]);
    let out = b.m("output", 16, 1, &[("level", 0.3)]);
    b.c(clk, "clock", tm, "clock");
    b.c(tm, "pitch", q, "in");
    b.c(q, "out", st, "pitch");
    b.c(clk, "clock", coin, "in");
    b.c(coin, "a", st, "gate");
    b.c(q, "out", off, "in");
    b.c(off, "out", wt, "pitch");
    b.ca(lfo, "tri", wt, "pos", 0.6);
    b.c(st, "out", mix, "in1");
    b.c(wt, "out", mix, "in2");
    b.c(mix, "out", dl, "l");
    b.c(dl, "l", rv, "l");
    b.c(dl, "r", rv, "r");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Change", "Density", "Drone", "Space"]);
    b.k(m, "m1", tm, "change", 0.5);
    b.k(m, "m2", coin, "prob", -0.5);
    b.k(m, "m3", mix, "l2", 0.6);
    b.k(m, "m4", rv, "mix", 0.4);
    b.done()
}

fn granular_cloud() -> Patch {
    let mut b = B::new("Granular cloud", "Texture", "Records the audio input (your guitar, a loop from Ouroboros) and turns it into a cloud of grains; with no input it uses its built-in pad. Freeze it with the mod wheel. Macros: position, size, density, pitch.");
    let ain = b.m("audio_in", 0, 0, &[]);
    let kb = b.m("keyboard", 2, 0, &[]);
    b.p.voices = 1;
    let cmp = b.m("comparator", 5, 0, &[("thresh", 0.5)]);
    let gr = b.m("granular", 7, 0, &[("density", 25.0), ("size", 0.15), ("spread", 0.3), ("stereo", 0.8)]);
    let rv = b.m("looper_fx", 12, 0, &[("type", 11.0), ("a", 0.85), ("b", 0.5), ("mix", 0.4)]);
    let out = b.m("output", 15, 0, &[]);
    b.c(ain, "l", gr, "in");
    b.c(kb, "mod", cmp, "in");
    b.c(cmp, "gate", gr, "freeze");
    b.c(gr, "l", rv, "l");
    b.c(gr, "r", rv, "r");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Position", "Size", "Density", "Pitch"]);
    b.k(m, "m1", gr, "pos", 0.8);
    b.k(m, "m2", gr, "size", 0.5);
    b.k(m, "m3", gr, "density", 0.5);
    b.k(m, "m4", gr, "pitch", 0.25);
    b.done()
}

fn arp_lead() -> Patch {
    let mut b = B::new("Arpeggio", "Sequence", "Hold a chord: the arpeggiator plays it up and down over two octaves into a pulse wave, ladder filter and delay. Turn Latch on in the arpeggiator to keep it going hands-free. Macros: cutoff, octaves, gate, delay.");
    let arp = b.m("arp", 0, 0, &[("mode", 2.0), ("octaves", 2.0), ("div", 8.0), ("gate", 0.4)]);
    let osc = b.m("vco", 4, 0, &[("pw", 0.3)]);
    b.p.module_mut(osc).unwrap().poly = Some(false);
    let env = b.m("adsr", 8, 0, &[("a", 0.001), ("d", 0.18), ("s", 0.2), ("r", 0.1)]);
    b.p.module_mut(env).unwrap().poly = Some(false);
    let flt = b.m("ladder", 12, 0, &[("cutoff", 700.0), ("res", 0.5), ("mod", 4.0)]);
    b.p.module_mut(flt).unwrap().poly = Some(false);
    let vca = b.m("vca", 16, 0, &[]);
    b.p.module_mut(vca).unwrap().poly = Some(false);
    let dl = b.m("delay", 0, 1, &[("div", 7.0), ("fb", 0.45), ("mix", 0.3), ("pp", 1.0)]);
    let out = b.m("output", 4, 1, &[]);
    b.c(arp, "pitch", osc, "pitch");
    b.c(arp, "gate", env, "gate");
    b.c(arp, "vel", env, "vel");
    b.c(osc, "pulse", flt, "in");
    b.c(arp, "pitch", flt, "cutoff");
    b.c(env, "env", flt, "mod");
    b.c(flt, "out", vca, "in");
    b.c(env, "env", vca, "cv");
    b.c(vca, "out", dl, "l");
    b.c(dl, "l", out, "l");
    b.c(dl, "r", out, "r");
    let m = b.macros(&["Cutoff", "Octaves", "Gate", "Delay"]);
    b.k(m, "m1", flt, "cutoff", 0.7);
    b.k(m, "m2", arp, "octaves", 1.0);
    b.k(m, "m3", arp, "gate", 0.5);
    b.k(m, "m4", dl, "mix", 0.5);
    b.done()
}

fn drum_machine() -> Patch {
    let mut b = B::new("Euclidean drums", "Drums", "BeatPad's 808 kit played by Euclidean rhythms off one clock: kick 4 in 16, snare 2 in 16 rotated, hats 11 in 16 with coin-toss ghost notes. Start the host's transport. Macros: kick hits, hat hits, hat ghosting, level.");
    let clk = b.m("clock", 0, 0, &[("div", 8.0), ("swing", 0.1), ("gate", 0.3)]);
    let k = b.m("euclid", 3, 0, &[("steps", 16.0), ("hits", 4.0)]);
    let s = b.m("euclid", 6, 0, &[("steps", 16.0), ("hits", 2.0), ("rotate", 4.0)]);
    let h = b.m("euclid", 9, 0, &[("steps", 16.0), ("hits", 11.0)]);
    let coin = b.m("bernoulli", 12, 0, &[("prob", 0.25)]);
    let dr = b.m("beatpad", 0, 1, &[]);
    b.data(dr, serde_json::json!({"kit": "TR-808 style"}));
    let out = b.m("output", 4, 1, &[]);
    b.c(clk, "clock", k, "clock");
    b.c(clk, "clock", s, "clock");
    b.c(clk, "clock", h, "clock");
    b.c(clk, "reset", k, "reset");
    b.c(clk, "reset", s, "reset");
    b.c(clk, "reset", h, "reset");
    b.c(k, "gate", dr, "kick");
    b.c(s, "gate", dr, "snare");
    b.c(h, "gate", coin, "in");
    b.c(coin, "a", dr, "ch");
    b.c(coin, "b", dr, "oh");
    b.c(dr, "l", out, "l");
    b.c(dr, "r", out, "r");
    let m = b.macros(&["Kick hits", "Hat hits", "Open hats", "Level"]);
    b.k(m, "m1", k, "hits", 0.15);
    b.k(m, "m2", h, "hits", 0.2);
    b.k(m, "m3", coin, "prob", 0.6);
    b.k(m, "m4", dr, "level", 0.4);
    b.done()
}

fn hardware() -> Patch {
    let mut b = B::new("Hardware & Eurorack", "Outside gear", "Plays outside gear with no sound of its own: MIDI notes (and the mod wheel as CC 74) to a hardware synth, and pitch, gate, velocity, an envelope and an LFO as CV for Eurorack through a DC-coupled interface. Voice 1 goes to CV.");
    b.p.voices = 4;
    let kb = b.m("keyboard", 0, 0, &[]);
    let mo = b.m("midi_out", 3, 0, &[("channel", 1.0), ("cca", 74.0)]);
    let env = b.m("adsr", 6, 0, &[]);
    let lfo = b.m("lfo", 10, 0, &[("rate", 2.0)]);
    let sp = b.m("split", 0, 1, &[]);
    let sp2 = b.m("split", 2, 1, &[]);
    let sp3 = b.m("split", 4, 1, &[]);
    let sp4 = b.m("split", 6, 1, &[]);
    let cv = b.m("cv_out", 8, 1, &[]);
    b.c(kb, "pitch", mo, "pitch");
    b.c(kb, "gate", mo, "gate");
    b.c(kb, "vel", mo, "vel");
    b.c(kb, "mod", mo, "cc1");
    b.c(kb, "gate", env, "gate");
    b.c(kb, "pitch", sp, "in");
    b.c(kb, "gate", sp2, "in");
    b.c(kb, "vel", sp3, "in");
    b.c(env, "env", sp4, "in");
    b.c(sp, "v1", cv, "c1");
    b.c(sp2, "v1", cv, "c2");
    b.c(sp3, "v1", cv, "c3");
    b.c(sp4, "v1", cv, "c4");
    b.c(lfo, "tri", cv, "c5");
    b.done()
}

fn guitar_synth() -> Patch {
    let mut b = B::new("Guitar synth filter", "Audio in", "For your guitar or bass on the plugin's input: an envelope follower opens a resonant ladder filter as you pick harder (auto-wah), with an octave-down sub from Ouroboros FX and a vowel filter blended in. Macros: sensitivity, resonance, vowel, mix.");
    let ain = b.m("audio_in", 0, 0, &[("gain", 1.5)]);
    let fol = b.m("follower", 2, 0, &[("gain", 4.0), ("release", 0.2)]);
    let oct = b.m("looper_fx", 5, 0, &[("type", 14.0), ("a", 0.0), ("b", 0.6), ("mix", 0.5)]);
    let flt = b.m("ladder", 8, 0, &[("cutoff", 300.0), ("res", 0.6), ("mod", 5.0), ("drive", 1.5)]);
    let vow = b.m("formant", 12, 0, &[("vowel", 1.0)]);
    let xf = b.m("xfade", 15, 0, &[("mix", 0.3)]);
    let out = b.m("output", 17, 0, &[("level", 0.35)]);
    b.c(ain, "l", fol, "in");
    b.c(ain, "l", oct, "l");
    b.c(oct, "l", flt, "in");
    b.c(fol, "env", flt, "mod");
    b.c(flt, "out", xf, "a");
    b.c(flt, "out", vow, "in");
    b.c(fol, "env", vow, "vowel");
    b.c(vow, "out", xf, "b");
    b.c(xf, "out", out, "l");
    let m = b.macros(&["Sensitivity", "Resonance", "Vowel", "Vowel mix"]);
    b.k(m, "m1", fol, "gain", 0.5);
    b.k(m, "m2", flt, "res", 0.4);
    b.k(m, "m3", vow, "vowel", 1.0);
    b.k(m, "m4", xf, "mix", 0.7);
    b.done()
}

fn west_coast() -> Patch {
    let mut b = B::new("West coast bongo", "Percussion", "Buchla-style: a sine through a wavefolder, struck by a looping function generator acting as a low-pass gate. Each note is a woody 'bongo'. Macros: fold, decay, timbre, ring.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let osc = b.m("vco", 3, 0, &[]);
    let fn_ = b.m("function", 7, 0, &[("rise", 0.001), ("fall", 0.25), ("shape", 0.6)]);
    let fold = b.m("folder", 10, 0, &[("fold", 2.5), ("bias", 0.1)]);
    let lpg = b.m("svf", 13, 0, &[("cutoff", 150.0), ("res", 0.15), ("mod", 6.0)]);
    let vca = b.m("vca", 17, 0, &[("resp", 1.0)]);
    let rm = b.m("ringmod", 0, 1, &[("freq", 523.0), ("mix", 0.0)]);
    let pan = b.m("pan", 3, 1, &[("spread", 0.5)]);
    let rv = b.m("looper_fx", 5, 1, &[("type", 11.0), ("a", 0.4), ("b", 0.5), ("mix", 0.2)]);
    let out = b.m("output", 8, 1, &[]);
    b.c(kb, "pitch", osc, "pitch");
    b.c(kb, "trig", fn_, "trig");
    b.c(osc, "sine", fold, "in");
    b.c(fn_, "out", fold, "fold");
    b.c(fold, "out", rm, "in");
    b.c(rm, "out", lpg, "in");
    b.c(fn_, "out", lpg, "mod");
    b.c(lpg, "lp", vca, "in");
    b.c(fn_, "out", vca, "cv");
    b.c(vca, "out", pan, "in");
    b.c(pan, "l", rv, "l");
    b.c(pan, "r", rv, "r");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Fold", "Decay", "Timbre", "Ring"]);
    b.k(m, "m1", fold, "fold", 0.5);
    b.k(m, "m2", fn_, "fall", 0.5);
    b.k(m, "m3", fold, "bias", 0.5);
    b.k(m, "m4", rm, "mix", 0.6);
    b.done()
}

fn organ() -> Patch {
    let mut b = B::new("Additive organ", "Keys", "An additive drawbar-style organ, with the odd/even balance on the mod wheel and Ouroboros's chorus as a rotary-ish shimmer. Macros: brightness, hollow / full, partials, chorus.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let add = b.m("additive", 3, 0, &[("partials", 12.0), ("bright", 0.6)]);
    let amp = b.m("adsr", 7, 0, &[("a", 0.003), ("d", 0.05), ("s", 1.0), ("r", 0.06), ("vel", 0.0)]);
    let vca = b.m("vca", 11, 0, &[]);
    let fx = b.m("looper_fx", 13, 0, &[("type", 6.0), ("a", 0.6), ("b", 0.4), ("mix", 0.5)]);
    let out = b.m("output", 16, 0, &[]);
    b.c(kb, "pitch", add, "pitch");
    b.c(kb, "gate", amp, "gate");
    b.c(add, "out", vca, "in");
    b.c(amp, "env", vca, "cv");
    b.c(vca, "out", fx, "l");
    b.c(fx, "l", out, "l");
    b.c(fx, "r", out, "r");
    b.k(kb, "mod", add, "oddeven", -0.5);
    let m = b.macros(&["Brightness", "Hollow/full", "Partials", "Chorus"]);
    b.k(m, "m1", add, "bright", 0.4);
    b.k(m, "m2", add, "oddeven", 1.0);
    b.k(m, "m3", add, "partials", 0.6);
    b.k(m, "m4", fx, "mix", 0.5);
    b.done()
}

fn sampler_keys() -> Patch {
    let mut b = B::new("Sampler keys", "Keys", "The sampler with its built-in electric piano tone. Load your own WAV from the sampler's menu and set Root to its note. Macros: cutoff, release, start, space.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let sm = b.m("sampler", 3, 0, &[]);
    let amp = b.m("adsr", 7, 0, &[("a", 0.001), ("d", 0.5), ("s", 1.0), ("r", 0.5), ("vel", 0.7)]);
    let flt = b.m("svf", 11, 0, &[("cutoff", 8000.0), ("res", 0.1)]);
    let vca = b.m("vca", 15, 0, &[]);
    let rv = b.m("looper_fx", 17, 0, &[("type", 11.0), ("a", 0.5), ("b", 0.5), ("mix", 0.2)]);
    let out = b.m("output", 20, 0, &[]);
    b.c(kb, "pitch", sm, "pitch");
    b.c(kb, "gate", sm, "gate");
    b.c(kb, "gate", amp, "gate");
    b.c(kb, "vel", amp, "vel");
    b.c(sm, "out", flt, "in");
    b.c(flt, "lp", vca, "in");
    b.c(amp, "env", vca, "cv");
    b.c(vca, "out", rv, "l");
    b.c(rv, "l", out, "l");
    b.c(rv, "r", out, "r");
    let m = b.macros(&["Cutoff", "Release", "Start", "Space"]);
    b.k(m, "m1", flt, "cutoff", -0.6);
    b.k(m, "m2", amp, "r", 0.5);
    b.k(m, "m3", sm, "start", 0.5);
    b.k(m, "m4", rv, "mix", 0.5);
    b.done()
}

pub fn init() -> Patch {
    let mut b = B::new("Init", "Init", "The simplest voice: keyboard, VCO, ADSR, VCA, out. Start here and build.");
    let kb = b.m("keyboard", 0, 0, &[]);
    let osc = b.m("vco", 3, 0, &[]);
    let env = b.m("adsr", 7, 0, &[]);
    let vca = b.m("vca", 11, 0, &[]);
    let out = b.m("output", 13, 0, &[]);
    b.c(kb, "pitch", osc, "pitch");
    b.c(kb, "gate", env, "gate");
    b.c(osc, "saw", vca, "in");
    b.c(env, "env", vca, "cv");
    b.c(vca, "out", out, "l");
    b.done()
}

/// Every preset voice, in browser order.
pub fn all() -> Vec<Patch> {
    vec![
        init(),
        classic_poly(),
        acid_bass(),
        supersaw_lead(),
        fm_keys(),
        wavetable_pad(),
        plucked(),
        marimba(),
        organ(),
        sampler_keys(),
        west_coast(),
        arp_lead(),
        generative(),
        granular_cloud(),
        drum_machine(),
        guitar_synth(),
        hardware(),
    ]
}

// ------------------------------------------------------------- controller maps

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    Midimix,
    Mpd218,
    Keystation49,
}

impl Controller {
    pub const ALL: [Controller; 3] = [Controller::Midimix, Controller::Mpd218, Controller::Keystation49];
    pub fn name(self) -> &'static str {
        match self {
            Controller::Midimix => "Akai MIDImix",
            Controller::Mpd218 => "Akai MPD218",
            Controller::Keystation49 => "M-Audio Keystation 49",
        }
    }
    pub fn describe(self) -> &'static str {
        match self {
            Controller::Midimix => "Faders 1–8 -> macros 1–8, master -> volume. The three knobs above each fader -> the first three knobs of rack modules 1–8 (in rack order, skipping in/out modules). Factory preset, channel 1 (Ouroboros Controllers' default).",
            Controller::Mpd218 => "Pads play notes (bank A = C2 up, channel 10), so they play any patch or the drum inputs. Dials 1–6 (bank A, CC 3, 9, 12, 13, 14, 15) -> macros 1–6.",
            Controller::Keystation49 => "Keys and the pitch and mod wheels play straight in. The volume fader (CC 7) -> volume, sustain pedal works as usual.",
        }
    }
}

const MIDIMIX_KNOBS: [[u8; 3]; 8] = [[16, 17, 18], [20, 21, 22], [24, 25, 26], [28, 29, 30], [46, 47, 48], [50, 51, 52], [54, 55, 56], [58, 59, 60]];
const MIDIMIX_FADERS: [u8; 9] = [19, 23, 27, 31, 49, 53, 57, 61, 62];
const MPD218_DIALS: [u8; 6] = [3, 9, 12, 13, 14, 15];

/// The mappings a controller gets on this patch (replacing that controller's
/// earlier ones; other mappings stay).
pub fn controller_mappings(p: &Patch, c: Controller) -> Vec<Mapping> {
    let mut v = vec![];
    match c {
        Controller::Midimix => {
            for (i, &cc) in MIDIMIX_FADERS.iter().take(8).enumerate() {
                v.push(Mapping { channel: 1, cc, target: Target::Macro { index: i } });
            }
            v.push(Mapping { channel: 1, cc: MIDIMIX_FADERS[8], target: Target::Volume });
            let mut mods: Vec<_> = p
                .modules
                .iter()
                .filter(|m| {
                    crate::modules::find(&m.kind).map_or(false, |d| d.category != crate::module::Category::InOut && !d.knobs.is_empty())
                })
                .collect();
            mods.sort_by_key(|m| (m.y, m.x));
            for (s, m) in mods.iter().take(8).enumerate() {
                let d = crate::modules::find(&m.kind).unwrap();
                for (r, k) in d.knobs.iter().take(3).enumerate() {
                    v.push(Mapping { channel: 1, cc: MIDIMIX_KNOBS[s][r], target: Target::Knob { module: m.id, knob: k.id.into() } });
                }
            }
        }
        Controller::Mpd218 => {
            for (i, &cc) in MPD218_DIALS.iter().enumerate() {
                v.push(Mapping { channel: 0, cc, target: Target::Macro { index: i } });
            }
        }
        Controller::Keystation49 => {
            v.push(Mapping { channel: 0, cc: 7, target: Target::Volume });
        }
    }
    v
}

/// The CCs a controller's map uses, so applying it again replaces them.
pub fn controller_ccs(c: Controller) -> Vec<u8> {
    match c {
        Controller::Midimix => MIDIMIX_FADERS.iter().copied().chain(MIDIMIX_KNOBS.iter().flatten().copied()).collect(),
        Controller::Mpd218 => MPD218_DIALS.to_vec(),
        Controller::Keystation49 => vec![7],
    }
}

pub fn apply_controller(p: &mut Patch, c: Controller) {
    let ccs = controller_ccs(c);
    p.mappings.retain(|m| !ccs.contains(&m.cc));
    let new = controller_mappings(p, c);
    p.mappings.extend(new);
}
