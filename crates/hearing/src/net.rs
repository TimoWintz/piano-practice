//! Basic Pitch, Spotify's small network for hearing notes (Apache 2.0, see
//! `model/`), run by hand: a constant-Q transform and six convolutions are
//! all it has, so no machine-learning runtime is needed.
//!
//! It reads two seconds of sound at 22.05 kHz and says, for each frame of
//! 256 samples and each piano key, how likely a note starts there
//! (`onset`) and how likely one sounds (`note`). `model/convert.py` writes
//! its weights, and `tests/net.rs` checks it against onnxruntime.

use std::ops::Range;
use std::sync::OnceLock;

pub const SAMPLE_RATE: u32 = 22_050;
/// Samples from one frame to the next (11.6 ms).
pub const HOP: usize = 256;
/// Samples the network reads at once.
pub const WINDOW: usize = 43_844;
/// Frames in a window; frame `i` is centred on sample `i * HOP`.
pub const FRAMES: usize = 172;
/// Piano keys, from A0 (MIDI pitch 21).
pub const KEYS: usize = 88;

/// How loud a full-scale sine is, on the scale of [`Net::hear`].
pub const FULL_SCALE: f32 = 28.7;

const OCTAVES: usize = 9;
const PER_OCTAVE: usize = 36;
const KERNEL: usize = 256;
/// Bins of the transform, three to a semitone.
const BINS: usize = 309;
/// Bins the network looks at, three to a key.
const CONTOUR: usize = 264;
/// Where the half, first to seventh harmonics of a bin lie, in bins.
const HARMONICS: [isize; 8] = [-36, 0, 36, 57, 72, 84, 93, 101];

/// One value per frame and key.
#[derive(Clone, Debug, Default)]
pub struct Activity {
    /// The window's frames this holds, in order.
    pub frames: Range<usize>,
    pub onset: Vec<[f32; KEYS]>,
    pub note: Vec<[f32; KEYS]>,
}

struct Conv {
    weights: Vec<f32>,
    bias: Vec<f32>,
    /// Channels in, and the kernel's frames and bins.
    from: usize,
    time: usize,
    freq: usize,
    /// Every how many bins there is an output.
    stride: usize,
    pad: usize,
}

/// Channels × frames × bins; the frames start at the window's `first`.
struct Maps {
    data: Vec<f32>,
    frames: Range<isize>,
    bins: usize,
}

impl Maps {
    fn new(channels: usize, frames: Range<isize>, bins: usize) -> Maps {
        let n = channels * frames.len() * bins;
        Maps {
            data: vec![0.0; n],
            frames,
            bins,
        }
    }

    fn at(&self, channel: usize, frame: isize) -> usize {
        (channel * self.frames.len() + (frame - self.frames.start) as usize) * self.bins
    }

    fn row(&self, channel: usize, frame: isize) -> &[f32] {
        let at = self.at(channel, frame);
        &self.data[at..at + self.bins]
    }

    fn row_mut(&mut self, channel: usize, frame: isize) -> &mut [f32] {
        let at = self.at(channel, frame);
        &mut self.data[at..at + self.bins]
    }
}

pub struct Net {
    cqt: [Vec<f32>; 2],
    lowpass: Vec<f32>,
    sqrt_lengths: Vec<f32>,
    scale: f32,
    offset: f32,
    contour_in: Conv,
    contour_out: Conv,
    note_in: Conv,
    note_out: Conv,
    onset_in: Conv,
    onset_out: Conv,
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 8];
    let (ac, bc) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = ac
        .remainder()
        .iter()
        .zip(bc.remainder())
        .map(|(x, y)| x * y)
        .sum();
    for (x, y) in ac.zip(bc) {
        for i in 0..8 {
            sums[i] += x[i] * y[i];
        }
    }
    sums.iter().sum::<f32>() + rest
}

/// Add to `y` the rows of `xs` (each as long as `y`), scaled by `ws`; four
/// at a time, since this is where the network spends its time.
fn add_scaled(y: &mut [f32], ws: &[f32], xs: &[f32]) {
    let n = y.len();
    let mut rows = xs.chunks_exact(n);
    let mut fours = ws.chunks_exact(4);
    for w in fours.by_ref() {
        let mut row = || &rows.next().unwrap()[..n];
        let (a, b, c, d) = (row(), row(), row(), row());
        for i in 0..n {
            y[i] += w[0] * a[i] + w[1] * b[i] + w[2] * c[i] + w[3] * d[i];
        }
    }
    for (w, x) in fours.remainder().iter().zip(rows) {
        for (y, x) in y.iter_mut().zip(x) {
            *y += w * x;
        }
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Frames the window has among `r` widened by `by` on each side.
fn widen(r: &Range<isize>, by: isize) -> Range<isize> {
    (r.start - by).max(0)..(r.end + by).min(FRAMES as isize)
}

impl Conv {
    /// The frames `out` of this convolution over `input`, whose frames
    /// outside the window count as zeros.
    fn run(&self, input: &Maps, out: Range<isize>, act: fn(f32) -> f32) -> Maps {
        let bins = input.bins / self.stride;
        let to = self.bias.len();
        let mut maps = Maps::new(to, out.clone(), bins);
        for (c, &b) in self.bias.iter().enumerate() {
            for t in out.clone() {
                maps.row_mut(c, t).fill(b);
            }
        }
        // Each input row, as each bin of the kernel sees it: padded, and
        // thinned by the stride.
        let mut seen = vec![0.0f32; self.freq * bins];
        for i in 0..self.from {
            for t in input.frames.clone() {
                let row = input.row(i, t);
                for (kf, seen) in seen.chunks_exact_mut(bins).enumerate() {
                    for (f, s) in seen.iter_mut().enumerate() {
                        let at = (f * self.stride + kf).wrapping_sub(self.pad);
                        *s = row.get(at).copied().unwrap_or(0.0);
                    }
                }
                for c in 0..to {
                    let kernel = &self.weights[(c * self.from + i) * self.time * self.freq..];
                    for (kt, w) in kernel.chunks_exact(self.freq).take(self.time).enumerate() {
                        let o = t + (self.time / 2) as isize - kt as isize;
                        if out.contains(&o) {
                            add_scaled(maps.row_mut(c, o), w, &seen);
                        }
                    }
                }
            }
        }
        for y in maps.data.iter_mut() {
            *y = act(*y);
        }
        maps
    }
}

impl Net {
    pub fn get() -> &'static Net {
        static NET: OnceLock<Net> = OnceLock::new();
        NET.get_or_init(Net::load)
    }

    fn load() -> Net {
        let mut rest = include_bytes!("../model/basic-pitch.bin").chunks_exact(4);
        let mut take = |n: usize| -> Vec<f32> {
            rest.by_ref()
                .take(n)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                .collect()
        };
        let cqt = [take(PER_OCTAVE * KERNEL), take(PER_OCTAVE * KERNEL)];
        let lowpass = take(KERNEL);
        let sqrt_lengths = take(BINS);
        let norm = take(2);
        let mut conv = |to: usize, from: usize, time: usize, freq: usize, stride: usize| Conv {
            weights: take(to * from * time * freq),
            bias: take(to),
            from,
            time,
            freq,
            stride,
            pad: (freq - stride) / 2,
        };
        let net = Net {
            cqt,
            lowpass,
            sqrt_lengths,
            scale: norm[0],
            offset: norm[1],
            contour_in: conv(8, 8, 3, 39, 1),
            contour_out: conv(1, 8, 5, 5, 1),
            note_in: conv(32, 1, 7, 7, 3),
            note_out: conv(1, 32, 7, 3, 1),
            onset_in: conv(32, 8, 5, 5, 3),
            onset_out: conv(1, 33, 3, 3, 1),
        };
        assert_eq!(rest.len(), 0, "the weights fit the network");
        net
    }

    /// How loud each bin is in each frame, in dB: a full-scale sine is at
    /// [`FULL_SCALE`], and nothing is below -100 dB.
    fn transform(&self, window: &[f32]) -> Vec<[f32; BINS]> {
        assert_eq!(window.len(), WINDOW);
        let mut out = vec![[0.0f32; BINS]; FRAMES];
        let mut x = window.to_vec();
        for octave in 0..OCTAVES {
            // Mirrored at both ends, without the end samples twice.
            let half = KERNEL / 2;
            let n = x.len();
            let mut padded = Vec::with_capacity(n + KERNEL);
            padded.extend((1..=half).rev().map(|i| x[i]));
            padded.extend_from_slice(&x);
            padded.extend((0..half).map(|i| x[n - 2 - i]));
            let hop = HOP >> octave;
            for (t, bins) in out.iter_mut().enumerate() {
                let at = &padded[t * hop..t * hop + KERNEL];
                for k in 0..PER_OCTAVE {
                    let bin = (OCTAVES - 1 - octave) * PER_OCTAVE + k;
                    let Some(bin) = bin.checked_sub(OCTAVES * PER_OCTAVE - BINS) else {
                        continue;
                    };
                    let kernel = k * KERNEL..(k + 1) * KERNEL;
                    let re = dot(at, &self.cqt[0][kernel.clone()]);
                    let im = dot(at, &self.cqt[1][kernel]);
                    let s = self.sqrt_lengths[bin];
                    bins[bin] = 10.0 * ((re * re + im * im) * s * s + 1e-10).log10();
                }
            }
            // Half the sample rate, for the octave below.
            let pad = (KERNEL - 1) / 2;
            let mut padded = vec![0.0; n + 2 * pad];
            padded[pad..pad + n].copy_from_slice(&x);
            x = padded
                .windows(KERNEL)
                .step_by(2)
                .map(|w| dot(w, &self.lowpass))
                .collect();
        }
        out
    }

    /// What is heard at `frames` of the window. The network goes by how
    /// loud each sound is beside the window's loudest; `floor` (in dB)
    /// stands for that when the window holds nothing louder, so that a
    /// silent room's noise is not taken for music. Also gives the loudest.
    pub fn hear(&self, window: &[f32], frames: Range<usize>, floor: f32) -> (Activity, f32) {
        let db = self.transform(window);
        let (mut min, mut loudest) = (f32::MAX, f32::MIN);
        for &v in db.iter().flatten() {
            min = min.min(v);
            loudest = loudest.max(v);
        }
        let range = loudest.max(floor) - min;
        let to_input = |v: f32| (v - min) / range * self.scale + self.offset;

        let want = frames.start as isize..frames.end as isize;
        let mut stacked = Maps::new(HARMONICS.len(), widen(&want, 10), CONTOUR);
        for (c, shift) in HARMONICS.iter().enumerate() {
            for t in stacked.frames.clone() {
                let bins = &db[t as usize];
                for (f, y) in stacked.row_mut(c, t).iter_mut().enumerate() {
                    let at = (f as isize + shift) as usize;
                    *y = bins.get(at).map_or(0.0, |&v| to_input(v));
                }
            }
        }
        let relu = |x: f32| x.max(0.0);
        let contour = self.contour_in.run(&stacked, widen(&want, 9), relu);
        let contour = self.contour_out.run(&contour, widen(&want, 7), sigmoid);
        let note = self.note_in.run(&contour, widen(&want, 4), relu);
        let note = self.note_out.run(&note, widen(&want, 1), sigmoid);
        let onset = self.onset_in.run(&stacked, widen(&want, 1), relu);
        // The notes heard, then what the onsets' own layer makes of it.
        let both = Maps {
            data: [&note.data[..], &onset.data[..]].concat(),
            frames: note.frames.clone(),
            bins: KEYS,
        };
        let onset = self.onset_out.run(&both, want.clone(), sigmoid);
        let rows = |m: &Maps| -> Vec<[f32; KEYS]> {
            want.clone()
                .map(|t| m.row(0, t).try_into().unwrap())
                .collect()
        };
        let activity = Activity {
            onset: rows(&onset),
            note: rows(&note),
            frames,
        };
        (activity, loudest)
    }
}
