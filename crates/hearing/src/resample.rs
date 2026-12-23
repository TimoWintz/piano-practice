//! From the microphone's sample rate to the network's, without what lies
//! above [`CUTOFF`]: a piano's keys are told apart below it, and the
//! metronome's clicks are placed above it, so they are never heard.

use crate::net::SAMPLE_RATE;
use std::f64::consts::PI;

/// In Hz; what is above [`CUTOFF`] + 1500 Hz is gone.
pub const CUTOFF: f64 = 4_500.0;
const STOP: f64 = CUTOFF + 1_500.0;
/// Positions between two input samples the filter is worked out for.
const PHASES: usize = 256;

pub struct Resampler {
    /// Input samples to one output sample.
    step: f64,
    /// Input samples the filter reaches on each side.
    reach: usize,
    /// `PHASES + 1` filters of `2 * reach` taps.
    taps: Vec<f32>,
    /// Input not used up yet, starting at input sample `from`.
    held: Vec<f32>,
    from: i64,
    /// Output samples made.
    made: u64,
}

impl Resampler {
    pub fn new(rate: u32) -> Resampler {
        let rate = rate as f64;
        // A Blackman window's transition is 5.5 / length wide.
        let reach = (5.5 * rate / (STOP - CUTOFF) / 2.0).ceil() as usize;
        let fc = ((CUTOFF + STOP) / 2.0 / rate).min(0.45);
        let mut taps = Vec::with_capacity((PHASES + 1) * 2 * reach);
        for phase in 0..=PHASES {
            let taps_of = (0..2 * reach).map(|i| {
                let x = i as f64 + 1.0 - reach as f64 - phase as f64 / PHASES as f64;
                let sinc = if x.abs() < 1e-9 {
                    2.0 * fc
                } else {
                    (2.0 * PI * fc * x).sin() / (PI * x)
                };
                let a = PI * x / reach as f64;
                let blackman = 0.42 + 0.5 * a.cos() + 0.08 * (2.0 * a).cos();
                (sinc * blackman) as f32
            });
            taps.extend(taps_of);
        }
        Resampler {
            step: rate / SAMPLE_RATE as f64,
            reach,
            taps,
            // Silence before the first sample.
            held: vec![0.0; reach],
            from: -(reach as i64),
            made: 0,
        }
    }

    /// The output the input so far allows, added to `out`: output sample
    /// `k` is the sound at `k / SAMPLE_RATE` seconds.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.held.extend_from_slice(input);
        loop {
            let at = self.made as f64 * self.step;
            let whole = at.floor();
            let first = whole as i64 + 1 - self.reach as i64 - self.from;
            let first = first as usize;
            let Some(x) = self.held.get(first..first + 2 * self.reach) else {
                let done = first.min(self.held.len());
                self.held.drain(..done);
                self.from += done as i64;
                return;
            };
            let phase = ((at - whole) * PHASES as f64).round() as usize;
            let taps = &self.taps[phase * 2 * self.reach..][..2 * self.reach];
            out.push(x.iter().zip(taps).map(|(x, t)| x * t).sum());
            self.made += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine at `f` Hz sampled at `rate`, resampled in uneven pieces.
    fn resampled(rate: u32, f: f64) -> Vec<f32> {
        let x: Vec<f32> = (0..rate)
            .map(|i| (2.0 * PI * f * i as f64 / rate as f64).sin() as f32)
            .collect();
        let mut r = Resampler::new(rate);
        let mut out = Vec::new();
        for piece in x.chunks(441) {
            r.push(piece, &mut out);
        }
        out
    }

    #[test]
    fn sounds_keep_their_time_and_clicks_are_gone() {
        for rate in [16_000, 44_100, 48_000, 96_000] {
            let out = resampled(rate, 440.0);
            assert!(
                out.len() as u32 > SAMPLE_RATE - 500,
                "{rate}: {}",
                out.len()
            );
            for (i, y) in out.iter().enumerate().skip(500) {
                let want = (2.0 * PI * 440.0 * i as f64 / SAMPLE_RATE as f64).sin() as f32;
                assert!(
                    (y - want).abs() < 0.01,
                    "{rate}, sample {i}: {y} not {want}"
                );
            }
            let click = resampled(rate, 6_500.0);
            let peak = click[500..].iter().fold(0.0f32, |a, y| a.max(y.abs()));
            assert!(peak < 0.002, "{rate}: a click is heard at {peak}");
        }
    }
}
