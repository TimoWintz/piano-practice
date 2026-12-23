//! From what the network hears to notes: the moments a note may start, and
//! how sure each is.
//!
//! The network finds nearly every note played, and many more: harmonics of
//! the notes played, and the swell of notes still ringing. A candidate is a
//! peak of a key's onset activity. How sure it is comes from a logistic
//! regression on what is heard around it: whether the key goes on sounding,
//! whether it sounded before, and whether a lower note explains it. Its
//! weights were fitted on takes of the repertoire played with sampled
//! pianos in simulated rooms (`model/fit.py`).

use crate::net::{Activity, KEYS};

/// MIDI pitch of the lowest key.
const LOWEST: u8 = 21;
/// Peaks below this are not looked at.
const MIN_ONSET: f32 = 0.25;
/// A peak is the highest within this many frames on each side.
const PEAK: usize = 4;
/// Frames before a candidate that say whether the key was sounding.
pub const BEFORE: usize = 6;
/// Keys up to the second to eighth harmonics.
const HARMONICS: [usize; 6] = [12, 19, 24, 28, 31, 36];

pub const FEATURES: usize = 11;

/// How a candidate is judged: which frames after it are waited for, and
/// the weight of each feature.
pub struct Judge {
    /// Frames after a candidate that must be known.
    pub after: usize,
    /// Frames right after it, over which the key should sound.
    sounding: usize,
    pub weights: [f32; FEATURES],
    pub bias: f32,
}

/// During the take: soon, on little sound.
pub const LIVE: Judge = Judge {
    after: 6,
    sounding: 5,
    weights: [
        12.54, 10.33, 0.00, -7.41, -3.52, -2.12, -0.19, 2.16, -4.45, -0.00, 2.40,
    ],
    bias: -9.73,
};

/// After the take: on all of its sound.
pub const SETTLED: Judge = Judge {
    after: 13,
    sounding: 7,
    weights: [
        12.80, 4.69, 6.14, -7.39, -3.50, -1.35, 0.33, 2.50, -5.41, -1.28, 3.28,
    ],
    bias: -9.72,
};

#[derive(Clone, Debug)]
pub struct Candidate {
    pub frame: usize,
    pub pitch: u8,
    /// From 0 to 1.
    pub sure: f32,
    pub features: [f32; FEATURES],
}

impl Judge {
    /// The candidates of `heard` that have [`BEFORE`] frames before them
    /// and `after` after them, in order. `Candidate::frame` counts from the
    /// first frame of `heard`.
    pub fn candidates(&self, heard: &Activity) -> Vec<Candidate> {
        let mut out = Vec::new();
        let frames = heard.onset.len();
        for t in BEFORE..frames.saturating_sub(self.after) {
            for k in 0..KEYS {
                let onset = heard.onset[t][k];
                if onset <= MIN_ONSET {
                    continue;
                }
                // Of equal frames, the first is the peak.
                let peak = heard.onset[t - PEAK..t].iter().all(|o| o[k] < onset)
                    && heard.onset[t + 1..=t + PEAK].iter().all(|o| o[k] <= onset);
                if peak {
                    let features = self.features(heard, t, k);
                    out.push(Candidate {
                        frame: t,
                        pitch: LOWEST + k as u8,
                        sure: self.sure(&features),
                        features,
                    });
                }
            }
        }
        out
    }

    fn sure(&self, features: &[f32; FEATURES]) -> f32 {
        let x: f32 = features.iter().zip(&self.weights).map(|(f, w)| f * w).sum();
        1.0 / (1.0 + (-x - self.bias).exp())
    }

    fn features(&self, heard: &Activity, t: usize, k: usize) -> [f32; FEATURES] {
        let mean = |frames: &[[f32; KEYS]], k: usize| {
            frames.iter().map(|n| n[k]).sum::<f32>() / frames.len().max(1) as f32
        };
        let around = &heard.onset[t - 3..t + 4];
        // The strongest onset around, and the note after it, of a key.
        let onset = |k: Option<usize>| match k {
            Some(k) if k < KEYS => around.iter().map(|o| o[k]).fold(0.0, f32::max),
            _ => 0.0,
        };
        let sounding = &heard.note[t + 1..=t + self.sounding];
        let sounds = |k: Option<usize>| match k {
            Some(k) if k < KEYS => mean(sounding, k),
            _ => 0.0,
        };
        let most = |of: &dyn Fn(Option<usize>) -> f32, keys: &[Option<usize>]| {
            keys.iter().map(|&k| of(k)).fold(0.0, f32::max)
        };
        let below = HARMONICS.map(|h| k.checked_sub(h));
        let above = [12, 19, 24].map(|h| Some(k + h));
        let late = &heard.note[t + self.sounding + 1..t + self.after];
        [
            heard.onset[t][k],
            mean(sounding, k),
            mean(late, k),
            mean(&heard.note[t - BEFORE..t - 1], k),
            most(&onset, &below),
            most(&sounds, &below),
            most(&onset, &[k.checked_sub(1), Some(k + 1)]),
            most(&onset, &above),
            most(&sounds, &above),
            around.iter().flatten().fold(0.0f32, |a, &o| a.max(o)),
            k as f32 / KEYS as f32,
        ]
    }
}
