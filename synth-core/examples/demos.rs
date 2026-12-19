//! Renders a short demo of each preset voice to WAV files:
//!   cargo run --release -p synth-core --example demos -- out-folder
use synth_core::presets;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "demos".into());
    std::fs::create_dir_all(&dir).unwrap();
    let sr = 48_000.0;
    // a little progression: Am – F – C – G, with a melody on top
    let mut notes = vec![];
    for (bar, root) in [57u8, 53, 48, 55].iter().enumerate() {
        let t = bar as f64 * 4.0;
        for iv in [0u8, 7, 12, 16] {
            let n = if [57, 53].contains(root) && iv == 16 { root + 15 } else { root + iv };
            notes.push((t, 3.8, n, 0.75));
        }
    }
    for (i, n) in [76u8, 74, 72, 74, 72, 69, 67, 69].iter().enumerate() {
        notes.push((i as f64 * 2.0, 1.6, *n, 0.9));
    }
    for p in presets::all() {
        let secs = 9.0;
        let out = synth_core::render(&p, sr, 110.0, secs, &notes).unwrap();
        let spec = hound::WavSpec { channels: 2, sample_rate: sr as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let name: String = p.name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let path = format!("{dir}/{name}.wav");
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        let n = out.len();
        for (i, s) in out.iter().enumerate() {
            let fade = ((n - i) as f32 / (sr * 0.5)).min(1.0);
            for c in s {
                w.write_sample((c * fade * 32000.0).clamp(-32767.0, 32767.0) as i16).unwrap();
            }
        }
        w.finalize().unwrap();
        println!("{path}");
    }
}
