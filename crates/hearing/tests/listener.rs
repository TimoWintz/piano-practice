//! What a [`Listener`] makes of simple sounds.

use hearing::{Heard, Listener};
use std::f32::consts::TAU;

const RATE: u32 = 48_000;

/// `seconds` of a quiet room.
fn room(seconds: f32) -> Vec<f32> {
    let mut seed = 1u32;
    (0..(seconds * RATE as f32) as usize)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed as f32 / u32::MAX as f32 - 0.5) * 0.004
        })
        .collect()
}

fn add(sound: &mut [f32], at: f32, f: impl Fn(f32) -> f32) {
    let from = (at * RATE as f32) as usize;
    for (i, s) in sound[from..].iter_mut().enumerate() {
        *s += f(i as f32 / RATE as f32);
    }
}

/// A string struck: a few harmonics, dying away, and damped when the key is
/// let go after `held` seconds.
fn strike(sound: &mut [f32], at: f32, pitch: u8, held: f32) {
    let f = 440.0 * 2f32.powf((pitch as f32 - 69.0) / 12.0);
    add(sound, at, |t| {
        let harmonics = (1..6).map(|h| (TAU * f * h as f32 * t).sin() / (h as f32).powf(1.5));
        let damped = (-(t - held).max(0.0) / 0.03).exp();
        harmonics.sum::<f32>() * (-3.0 * t).exp() * damped * 0.2
    });
}

/// The window's click while it listens (`click` in src/synth.ts).
fn click(sound: &mut [f32], at: f32, hz: f32) {
    add(sound, at, |t| {
        let gain = match t {
            t if t < 0.005 => 0.001 * 500f32.powf(t / 0.005),
            t if t < 0.05 => 0.5 * 0.002f32.powf((t - 0.005) / 0.035),
            _ => 0.0,
        };
        gain * (TAU * hz * t).sin()
    });
}

/// What is heard during the take, given in pieces, and after it.
fn listen(sound: &[f32]) -> [Vec<Heard>; 2] {
    let mut l = Listener::new(RATE);
    let live = sound.chunks(480).flat_map(|s| l.push(s)).collect();
    [live, l.finish()]
}

fn sure(heard: &[Heard], at_least: f32) -> Vec<&Heard> {
    heard.iter().filter(|h| h.sure >= at_least).collect()
}

const NOTES: [(f32, u8); 5] = [(0.6, 60), (1.1, 64), (1.6, 67), (1.6, 48), (2.1, 60)];

/// [`NOTES`], each held for `held` seconds, with the window's clicks.
fn piece(held: f32) -> Vec<f32> {
    let mut sound = room(3.0);
    for (at, pitch) in NOTES {
        strike(&mut sound, at, pitch, held);
    }
    for i in 0..5 {
        let hz = if i == 0 { 8000.0 } else { 6500.0 };
        click(&mut sound, 0.35 + i as f32 * 0.5, hz);
    }
    sound
}

fn all_there(heard: &[&Heard]) {
    assert_eq!(heard.len(), NOTES.len(), "{heard:?}");
    for (at, pitch) in NOTES {
        let is = |h: &&&Heard| h.pitch == pitch && (h.at as f32 - at).abs() < 0.04;
        assert!(heard.iter().any(|h| is(&h)), "{pitch} at {at}: {heard:?}");
    }
}

#[test]
fn notes_are_heard_when_they_are_struck_clicks_or_not() {
    for heard in listen(&piece(0.4)) {
        all_there(&sure(&heard, 0.5));
    }
}

/// A note still sounding under the next one looks struck again, but never as
/// sure as one that is (`OTHER` in practice's listening.rs is 0.9).
#[test]
fn a_note_that_rings_on_is_less_sure_than_one_struck() {
    for heard in listen(&piece(9.0)) {
        all_there(&sure(&heard, 0.9));
    }
}

#[test]
fn a_quiet_room_and_clicks_are_not_notes() {
    let mut sound = room(4.0);
    for heard in listen(&sound) {
        assert!(sure(&heard, 0.1).is_empty(), "{heard:?}");
    }
    for i in 0..7 {
        let hz = if i % 4 == 0 { 8000.0 } else { 6500.0 };
        click(&mut sound, 0.3 + i as f32 * 0.5, hz);
    }
    for heard in listen(&sound) {
        assert!(sure(&heard, 0.1).is_empty(), "{heard:?}");
    }
}

#[test]
fn a_take_may_be_empty_or_very_short() {
    assert!(Listener::new(44_100).finish().is_empty());
    assert!(listen(&room(0.05)).iter().all(Vec::is_empty));
}
