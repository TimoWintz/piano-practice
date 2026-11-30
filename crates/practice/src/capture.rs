//! Recording a take from the piano after a count-in.
//!
//! Once the input port is open, a count-in (one bar by default) runs at the
//! target tempo, with clicks sent to the piano over MIDI. A metronome keeps
//! clicking during the take; that is guidance, so such a take is not a cold
//! review. What happens is reported to a sink, which the CLI prints and the
//! desktop app turns into events for the window.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickSound {
    /// A short high piano note (any digital piano plays it)
    #[default]
    Piano,
    /// A woodblock on General MIDI channel 10 (if the piano has drum sounds)
    Drums,
    /// No sound: count on screen only
    Off,
}

impl ClickSound {
    /// (channel, accented note, other note)
    pub fn notes(self) -> Option<(u8, u8, u8)> {
        match self {
            ClickSound::Piano => Some((0, 108, 103)),
            ClickSound::Drums => Some((9, 76, 77)),
            ClickSound::Off => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureSettings {
    /// MIDI input: port index or part of its name; `None` takes the only one.
    pub port: Option<String>,
    /// Stop after this many seconds.
    pub seconds: Option<f64>,
    /// Stop after this many seconds without input, once playing started
    /// (0 to wait for the stop flag).
    pub silence: f64,
    /// Keep clicking while the player plays.
    pub metronome: bool,
    pub click: ClickSound,
    /// MIDI output for the clicks (default: the one named like the input).
    pub click_port: Option<String>,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        CaptureSettings {
            port: None,
            seconds: None,
            silence: 4.0,
            metronome: false,
            click: ClickSound::Piano,
            click_port: None,
        }
    }
}

/// What happens during a take, in order.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CaptureEvent {
    /// The input is open and recording; notes played from now on count.
    Opened {
        input: String,
    },
    /// Clicks go to this output.
    ClickOutput {
        output: String,
    },
    /// No clicks can be sent; the count-in is on screen only.
    NoClickOutput {
        reason: String,
    },
    /// No count-in: play when ready.
    Ready,
    /// Count-in beat `n` (1-based within the bar) of the `i`-th click
    /// (0-based) out of `of`.
    Count {
        n: u32,
        i: u32,
        of: u32,
    },
    /// The count-in is over: the segment starts on this beat.
    Play,
    /// A metronome click during the take.
    Tick {
        n: u32,
    },
    /// A key was pressed (no pitch: a cold attempt gets no guidance).
    Note {
        count: u32,
    },
    /// Clicks the piano echoed back, left out of the take.
    EchoesRemoved {
        count: usize,
    },
    CaptureFailed {
        reason: String,
    },
}

/// Drop our own clicks if the piano echoed them back to its output: note
/// messages on the click's channel and key within 300 ms after a click.
/// Returns how many echoed clicks were removed.
pub fn remove_echoes(raw: &mut midi_io::RawTake, clicks: &[(u64, u8, u8)]) -> usize {
    let echo = |t: u64, b: &[u8]| {
        let kind = b.first().map_or(0, |s| s & 0xF0);
        (kind == 0x90 || kind == 0x80)
            && b.len() >= 2
            && clicks.iter().any(|&(at, ch, note)| {
                b[0] & 0x0F == ch && b[1] == note && t + 20_000 >= at && t <= at + 300_000
            })
    };
    let note_ons =
        |raw: &midi_io::RawTake| raw.messages.iter().filter(|m| is_note_on(&m.bytes)).count();
    let before = note_ons(raw);
    raw.messages.retain(|m| !echo(m.t_us, &m.bytes));
    before - note_ons(raw)
}

fn is_note_on(b: &[u8]) -> bool {
    b.first().is_some_and(|s| s & 0xF0 == 0x90) && b.get(2).is_some_and(|v| *v > 0)
}

#[cfg(feature = "live")]
pub use live::record;

#[cfg(feature = "live")]
mod live {
    use super::{is_note_on, CaptureEvent, CaptureSettings};
    use crate::cue::Cue;
    use anyhow::Result;
    use midi_io::live::{open_output, CaptureOptions};
    use midi_io::RawTake;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    pub type Sink = Arc<dyn Fn(CaptureEvent) + Send + Sync>;

    /// Sleep until `target`, unless asked to stop. Spins for the last
    /// couple of milliseconds, since sleeps are coarse on some systems.
    fn wait_until(target: Instant, stop: &AtomicBool, done: &AtomicBool) -> bool {
        loop {
            if stop.load(Ordering::SeqCst) || done.load(Ordering::SeqCst) {
                return false;
            }
            let now = Instant::now();
            if now >= target {
                return true;
            }
            let left = target - now;
            if left > Duration::from_millis(3) {
                std::thread::sleep(
                    (left - Duration::from_millis(2)).min(Duration::from_millis(50)),
                );
            } else {
                std::hint::spin_loop();
            }
        }
    }

    /// Record a take: open the input, count in, capture until `stop` is set,
    /// the silence timeout or the time limit, then leave out echoed clicks.
    pub fn record(
        cue: &Cue,
        args: &CaptureSettings,
        stop: Arc<AtomicBool>,
        sink: Sink,
    ) -> Result<RawTake> {
        let done = Arc::new(AtomicBool::new(false));
        // The count-in starts once the input is open, so an early start is
        // still recorded. Clicks are logged on the take's clock.
        let (tx, rx) = mpsc::channel::<(Instant, String)>();
        let clicker = {
            let (stop, done, sink) = (stop.clone(), done.clone(), sink.clone());
            let (beat, per_bar, count) = (cue.beat, cue.beats_per_bar, cue.count_in_clicks);
            let (metronome, sound, port) = (args.metronome, args.click, args.click_port.clone());
            std::thread::spawn(move || -> Vec<(u64, u8, u8)> {
                let mut log = Vec::new();
                let Ok((start, input_name)) = rx.recv() else {
                    return log;
                };
                sink(CaptureEvent::Opened {
                    input: input_name.clone(),
                });
                if count == 0 && !metronome {
                    sink(CaptureEvent::Ready);
                    return log;
                }
                let notes = sound.notes();
                let mut out = match notes {
                    None => None,
                    Some(_) => match open_output(port.as_deref(), Some(&input_name)) {
                        Ok(Some(o)) => {
                            sink(CaptureEvent::ClickOutput {
                                output: o.name.clone(),
                            });
                            Some(o)
                        }
                        Ok(None) => {
                            sink(CaptureEvent::NoClickOutput {
                                reason: "no MIDI output to the piano found".into(),
                            });
                            None
                        }
                        Err(e) => {
                            sink(CaptureEvent::NoClickOutput {
                                reason: format!("{e:#}"),
                            });
                            None
                        }
                    },
                };
                let t0 = Instant::now() + Duration::from_millis(400);
                for i in 0u32.. {
                    if !wait_until(t0 + beat * i, &stop, &done) {
                        break;
                    }
                    let n = i % per_bar + 1;
                    if i == count {
                        sink(CaptureEvent::Play);
                        if !metronome {
                            break;
                        }
                    } else if i < count {
                        sink(CaptureEvent::Count { n, i, of: count });
                    } else {
                        sink(CaptureEvent::Tick { n });
                    }
                    if let (Some(o), Some((ch, accent, other))) = (out.as_mut(), notes) {
                        let note = if n == 1 { accent } else { other };
                        let vel = if n == 1 { 100 } else { 70 };
                        let at = Instant::now().saturating_duration_since(start).as_micros() as u64;
                        if o.send(&[0x90 | ch, note, vel]).is_ok() {
                            log.push((at, ch, note));
                            std::thread::sleep(Duration::from_millis(40));
                            let _ = o.send(&[0x80 | ch, note, 0]);
                        }
                    }
                }
                log
            })
        };

        let played = Arc::new(AtomicU32::new(0));
        let on_message: midi_io::live::OnMessage = {
            let (sink, played) = (sink.clone(), played.clone());
            Arc::new(move |bytes: &[u8]| {
                if is_note_on(bytes) {
                    let count = played.fetch_add(1, Ordering::SeqCst) + 1;
                    sink(CaptureEvent::Note { count });
                }
            })
        };
        let raw = midi_io::live::capture(&CaptureOptions {
            port: args.port.clone(),
            max_seconds: args.seconds,
            stop_after_silence: (args.silence > 0.0).then_some(args.silence),
            stop,
            started: Some(tx),
            on_message: Some(on_message),
        });
        done.store(true, Ordering::SeqCst);
        let clicks = clicker.join().unwrap_or_default();
        let mut raw = raw?;
        let removed = super::remove_echoes(&mut raw, &clicks);
        if removed > 0 {
            sink(CaptureEvent::EchoesRemoved { count: removed });
        }
        if let Some(f) = &raw.capture_failure {
            sink(CaptureEvent::CaptureFailed {
                reason: f.reason.clone(),
            });
        }
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use midi_io::{RawTake, TimedMessage};

    #[test]
    fn echoed_clicks_are_removed_and_playing_is_kept() {
        let m = |t, b: &[u8]| TimedMessage {
            t_us: t,
            bytes: b.to_vec(),
        };
        let mut raw = RawTake {
            messages: vec![
                m(400_000, &[0x90, 108, 100]), // echo of the click at 395 ms
                m(440_000, &[0x80, 108, 0]),
                m(1_000_000, &[0x90, 60, 70]),  // the player
                m(1_400_000, &[0x90, 108, 60]), // the player's own top C, no click near
            ],
            ..RawTake::default()
        };
        assert_eq!(remove_echoes(&mut raw, &[(395_000, 0, 108)]), 1);
        assert_eq!(raw.messages.len(), 2);
        assert_eq!(raw.messages[0].bytes[1], 60);
    }

    #[test]
    fn events_serialise_with_a_tag() {
        let v = serde_json::to_value(CaptureEvent::Count { n: 2, i: 1, of: 3 }).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"event": "count", "n": 2, "i": 1, "of": 3})
        );
        let s: CaptureSettings = serde_json::from_str(r#"{"click": "drums"}"#).unwrap();
        assert_eq!((s.click, s.silence), (ClickSound::Drums, 4.0));
    }
}
