//! Hearing which notes are played on an acoustic piano, from the sound a
//! microphone picks up.
//!
//! A [`Listener`] is given the sound as it comes. It tells each note about
//! 0.2 s after it is played ([`Listener::push`]), which is soon enough to
//! follow the player, and listens to the whole take again once it is over
//! ([`Listener::finish`]), which is more reliable. Every note comes with how
//! sure it is, not as a decision: whoever asks knows the score, and what to
//! make of a doubtful note depends on whether it is written there.
//!
//! Only when notes start is told. How long a key is held cannot be heard
//! (the pedal, and the room, sound on), nor reliably how hard it is struck.

#[cfg(feature = "live")]
pub mod live;
pub mod net;
pub mod notes;
pub mod resample;

use net::{Activity, Net, FRAMES, FULL_SCALE, HOP, KEYS, SAMPLE_RATE, WINDOW};
use notes::{Candidate, BEFORE, LIVE, SETTLED};
use resample::Resampler;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Frames decided at a time during a take (93 ms).
const STEP: usize = 8;
/// Frames of sound a live decision needs after those it looks at: with
/// fewer, the network misses low notes.
const AHEAD: usize = 6;
/// Two onsets of a key are at least this many frames apart.
const APART: usize = 6;
/// Frames at each end of a window left to the windows beside it.
const MARGIN: usize = 30;
/// A window is heard as if it held a sound of this loudness, in dB below
/// full scale, and of [`BELOW_LOUDEST`] below the take's loudest.
const FLOOR: f32 = 55.0;
const BELOW_LOUDEST: f32 = 30.0;

/// What a microphone sends.
pub enum Sound {
    /// Samples of one channel, and when the first was picked up.
    Samples(Instant, Vec<f32>),
    /// The microphone stopped working (unplugged, say), and why.
    Lost(String),
}

/// A note that may have been played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// Seconds from the first sample.
    pub at: f64,
    pub pitch: u8,
    /// How sure it is, from 0 to 1.
    pub sure: f32,
}

pub struct Listener {
    resampler: Resampler,
    /// The whole take, at [`SAMPLE_RATE`] (5 MB a minute).
    sound: Vec<f32>,
    /// Frames before this one are decided.
    decided: usize,
    /// When each key was last heard.
    last: [Option<usize>; KEYS],
    loudest: f32,
}

impl Listener {
    /// For sound of one channel at `rate` samples a second.
    pub fn new(rate: u32) -> Listener {
        // Loaded now, not while the player plays.
        Net::get();
        Listener {
            resampler: Resampler::new(rate),
            sound: Vec::new(),
            decided: 0,
            last: [None; KEYS],
            loudest: f32::MIN,
        }
    }

    /// More sound: the notes now heard in it, in order.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Heard> {
        self.live(samples).iter().map(heard).collect()
    }

    /// [`Listener::push`], with what each note was judged by.
    pub fn live(&mut self, samples: &[f32]) -> Vec<Candidate> {
        self.resampler.push(samples, &mut self.sound);
        let mut out = Vec::new();
        loop {
            // The window ends where the sound does, or as soon as there is
            // enough of it.
            let last = self.decided + STEP + LIVE.after + AHEAD;
            if self.sound.len() < last * HOP {
                return out;
            }
            let end = FRAMES;
            let frames = end - AHEAD - LIVE.after - STEP - BEFORE..end - AHEAD;
            // The first frame of the window, before the take at its start.
            let first = last as isize - end as isize;
            let window = window(&self.sound, first);
            let (heard, loudest) = Net::get().hear(&window, frames.clone(), self.floor());
            self.loudest = self.loudest.max(loudest);
            for mut c in LIVE.candidates(&heard) {
                let frame = first + (frames.start + c.frame) as isize;
                let Ok(frame) = usize::try_from(frame) else {
                    continue;
                };
                // A peak between two steps may show up in both.
                let last = &mut self.last[(c.pitch - 21) as usize];
                if last.is_none_or(|l| frame >= l + APART) {
                    *last = Some(frame);
                    c.frame = frame;
                    out.push(c);
                }
            }
            self.decided += STEP;
        }
    }

    fn floor(&self) -> f32 {
        (FULL_SCALE - FLOOR).max(self.loudest - BELOW_LOUDEST)
    }

    /// The take is over: every note that may have been played in it, in
    /// order.
    pub fn finish(self) -> Vec<Heard> {
        self.settled().iter().map(heard).collect()
    }

    /// [`Listener::finish`], with what each note was judged by.
    pub fn settled(self) -> Vec<Candidate> {
        let step = FRAMES - 2 * MARGIN;
        let windows = (self.sound.len() / HOP + 1).div_ceil(step);
        let next = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let work = || {
            let mut done = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= windows {
                    return done;
                }
                let window = window(&self.sound, (i * step) as isize - MARGIN as isize);
                let frames = MARGIN..FRAMES - MARGIN;
                done.push((i, Net::get().hear(&window, frames, self.floor()).0));
            }
        };
        let mut parts: Vec<(usize, Activity)> = std::thread::scope(|s| {
            let workers: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
            let parts = workers.into_iter().flat_map(|w| w.join().unwrap());
            parts.collect()
        });
        parts.sort_by_key(|(i, _)| *i);
        // Silence around the take, so that its first and last notes are
        // looked at too.
        let quiet = |n: usize| vec![[0.0; KEYS]; n];
        let mut all = Activity {
            onset: quiet(BEFORE),
            note: quiet(BEFORE),
            ..Activity::default()
        };
        for (_, part) in parts {
            all.onset.extend(part.onset);
            all.note.extend(part.note);
        }
        all.onset.extend(quiet(SETTLED.after));
        all.note.extend(quiet(SETTLED.after));
        let mut found = SETTLED.candidates(&all);
        for c in &mut found {
            c.frame -= BEFORE;
        }
        found
    }
}

fn heard(c: &Candidate) -> Heard {
    Heard {
        at: (c.frame * HOP) as f64 / SAMPLE_RATE as f64,
        pitch: c.pitch,
        sure: c.sure,
    }
}

/// The window of `sound` from frame `first` on, silent where there is no
/// sound.
fn window(sound: &[f32], first: isize) -> Vec<f32> {
    let mut out = vec![0.0; WINDOW];
    let start = first * HOP as isize;
    let from = start.max(0) as usize;
    let to = ((start + WINDOW as isize).max(0) as usize).min(sound.len());
    if from < to {
        let at = (from as isize - start) as usize;
        out[at..at + to - from].copy_from_slice(&sound[from..to]);
    }
    out
}
