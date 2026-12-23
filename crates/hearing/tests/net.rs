//! The network against onnxruntime's run of the original model
//! (`model/convert.py` writes both).

use hearing::net::{Net, FRAMES, KEYS, SAMPLE_RATE, WINDOW};
use std::f64::consts::TAU;

/// The test signal of `model/convert.py`: a few plucked notes.
fn signal() -> Vec<f32> {
    let notes = [
        (0.2, 261.63),
        (0.5, 329.63),
        (0.5, 110.0),
        (1.1, 440.0),
        (1.5, 82.41),
    ];
    (0..WINDOW)
        .map(|i| {
            let t = i as f64 / SAMPLE_RATE as f64;
            let sound = |&(start, f): &(f64, f64)| {
                let s = t - start;
                if s < 0.0 {
                    return 0.0;
                }
                (1..6)
                    .map(|h| (TAU * f * h as f64 * s).sin() / (h as f64).powf(1.5))
                    .sum::<f64>()
                    * (-3.0 * s).exp()
                    * 0.2
            };
            notes.iter().map(sound).sum::<f64>() as f32
        })
        .collect()
}

#[test]
fn it_hears_what_the_original_model_hears() {
    let golden: Vec<f32> = include_bytes!("../model/golden.bin")
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let frames = [5, 40, 41, 42, 90, 130, 131, 168];
    let (onsets, notes) = golden.split_at(frames.len() * KEYS);
    let x = signal();
    let (all, _) = Net::get().hear(&x, 0..FRAMES, f32::MIN);
    for (i, &t) in frames.iter().enumerate() {
        for k in 0..KEYS {
            let (o, n) = (all.onset[t][k], all.note[t][k]);
            let (go, gn) = (onsets[i * KEYS + k], notes[i * KEYS + k]);
            assert!(
                (o - go).abs() < 2e-3,
                "onset, frame {t} key {k}: {o} not {go}"
            );
            assert!(
                (n - gn).abs() < 2e-3,
                "note, frame {t} key {k}: {n} not {gn}"
            );
        }
    }
    // A few frames alone are the same as within the whole window.
    let (some, _) = Net::get().hear(&x, 150..162, f32::MIN);
    for (i, t) in some.frames.clone().enumerate() {
        for k in 0..KEYS {
            assert!((some.onset[i][k] - all.onset[t][k]).abs() < 1e-4);
            assert!((some.note[i][k] - all.note[t][k]).abs() < 1e-4);
        }
    }
}
