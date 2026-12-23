//! What each note heard in WAV files is judged by, for `model/fit.py`:
//! `pass file seconds pitch feature...` lines, one per candidate, during
//! the take (`live`) and after it (`settled`).

use hearing::net::{HOP, SAMPLE_RATE};
use hearing::notes::Candidate;
use hearing::Listener;

fn main() {
    for file in std::env::args().skip(1) {
        let mut wav = hound::WavReader::open(&file).expect("a WAV file");
        let channels = wav.spec().channels as usize;
        let samples: Vec<f32> = wav
            .samples::<i16>()
            .map(|s| s.expect("16-bit samples") as f32 / 32768.0)
            .collect();
        let samples: Vec<f32> = samples
            .chunks(channels)
            .map(|c| c.iter().sum::<f32>() / channels as f32)
            .collect();
        let mut listener = Listener::new(wav.spec().sample_rate);
        let show = |pass: &str, found: &[Candidate]| {
            for c in found {
                let at = (c.frame * HOP) as f64 / SAMPLE_RATE as f64;
                let features = c.features.map(|f| format!("{f:.4}")).join(" ");
                println!("{pass} {file} {at:.4} {} {features}", c.pitch);
            }
        };
        for piece in samples.chunks(480) {
            show("live", &listener.live(piece));
        }
        show("settled", &listener.settled());
    }
}
