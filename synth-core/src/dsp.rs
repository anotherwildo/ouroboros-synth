//! Small DSP helpers shared by the modules.

use std::f32::consts::{PI, TAU};

pub const C4: f32 = 261.625_58;

#[inline]
pub fn hz(pitch: f32) -> f32 {
    C4 * pitch.clamp(-10.0, 8.0).exp2()
}

#[inline]
pub fn polyblep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// sin(2π·p) for p in any range, fast and smooth enough for audio.
#[inline]
pub fn sin01(p: f32) -> f32 {
    let x = p - p.floor();
    // Bhaskara-style parabola with a correction step
    let y = if x < 0.5 { 16.0 * x * (0.5 - x) } else { -16.0 * (x - 0.5) * (1.0 - x) };
    0.225 * (y * y.abs() - y) + y
}

#[inline]
pub fn soft_clip(x: f32) -> f32 {
    // tanh-like, cheap
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

#[inline]
pub fn gate(x: f32) -> bool {
    x > 0.5
}

/// One-pole smoothing coefficient for a time constant in seconds.
#[inline]
pub fn coef(seconds: f32, sr: f32) -> f32 {
    if seconds <= 0.0 {
        1.0
    } else {
        1.0 - (-1.0 / (seconds * sr)).exp()
    }
}

#[derive(Clone, Copy, Default)]
pub struct Rng(pub u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.max(1))
    }
    #[inline]
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..1
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
    /// −1..1
    #[inline]
    pub fn bi(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// Simper's state-variable filter (trapezoidal), one channel.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

pub struct SvfOut {
    pub lp: f32,
    pub bp: f32,
    pub hp: f32,
}

impl Svf {
    #[inline]
    pub fn run(&mut self, x: f32, cutoff: f32, q: f32, sr: f32) -> SvfOut {
        let g = (PI * (cutoff / sr).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / q.max(0.05);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !self.ic1.is_finite() || !self.ic2.is_finite() {
            *self = Svf::default();
        }
        SvfOut { lp: v2, bp: v1, hp: x - k * v1 - v2 }
    }
}

/// A delay line with fractional reads.
pub struct Ring {
    pub buf: Vec<f32>,
    pub pos: usize,
}

impl Ring {
    pub fn new(len: usize) -> Self {
        Ring { buf: vec![0.0; len.max(4)], pos: 0 }
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.pos = (self.pos + 1) % self.buf.len();
        self.buf[self.pos] = x;
    }
    /// The sample written `d` samples ago (fractional).
    #[inline]
    pub fn read(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let d = d.clamp(0.0, (n - 2) as f32);
        let i = d.floor();
        let f = d - i;
        let a = self.buf[(self.pos + n - i as usize) % n];
        let b = self.buf[(self.pos + n - i as usize - 1) % n];
        a + (b - a) * f
    }
    pub fn clear(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = 0.0);
    }
}

/// Edge detector for gates and triggers.
#[derive(Clone, Copy, Default)]
pub struct Edge(bool);

impl Edge {
    /// True on the sample the signal goes high.
    #[inline]
    pub fn rise(&mut self, x: f32) -> bool {
        let h = gate(x);
        let r = h && !self.0;
        self.0 = h;
        r
    }
    #[inline]
    pub fn high(&self) -> bool {
        self.0
    }
}

/// Note divisions for tempo-synced knobs, in beats.
pub const DIVISIONS: [&str; 12] =
    ["4 bars", "2 bars", "1 bar", "1/2", "1/4", "1/4T", "1/8", "1/8T", "1/16", "1/16T", "1/32", "1/64"];
pub const DIVISION_BEATS: [f64; 12] =
    [16.0, 8.0, 4.0, 2.0, 1.0, 2.0 / 3.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125, 0.0625];

pub fn division(v: f32) -> f64 {
    DIVISION_BEATS[(v.round() as usize).min(DIVISION_BEATS.len() - 1)]
}

/// Reads a WAV file as mono floats and its sample rate.
pub fn load_wav(path: &str) -> Result<(Vec<f32>, f32), String> {
    let mut r = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = r.spec();
    let ch = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().filter_map(Result::ok).collect(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().filter_map(Result::ok).map(|s| s as f32 * scale).collect()
        }
    };
    let mono = raw.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
    Ok((mono, spec.sample_rate as f32))
}

pub fn hann(x: f32) -> f32 {
    0.5 - 0.5 * (TAU * x.clamp(0.0, 1.0)).cos()
}
