//! Recording from the piano, with a cue and a count-in.
//!
//! Before the take, `record` says where the segment starts and which notes
//! come first. Once the input port is open, it counts in one bar (by
//! default) at the target tempo, on screen and with clicks sent to the
//! piano over MIDI. `--metronome` keeps clicking during the take; that is
//! guidance, so such a take is not a cold review.

use crate::pipeline::Loaded;
use score::{pitch_name, Hand, Q};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickSound {
    /// A short high piano note (any digital piano plays it)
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

#[derive(clap::Args)]
pub struct RecordArgs {
    /// MIDI input: port index or part of its name
    #[arg(long)]
    pub port: Option<String>,
    /// Play on the computer keyboard instead of the piano, to try things out
    #[arg(long, conflicts_with = "port")]
    pub keyboard: bool,
    /// Keyboard layout for --keyboard
    #[arg(long, value_enum, default_value = "azerty", requires = "keyboard")]
    pub layout: crate::keyboard::Layout,
    /// Stop after this many seconds
    #[arg(long)]
    pub seconds: Option<f64>,
    /// Stop after this many seconds without input, once playing started
    #[arg(long, default_value_t = 4.0)]
    pub silence: f64,
    /// Bars of count-in before you play (0 for none)
    #[arg(long, default_value_t = 1)]
    pub count_in: u32,
    /// Keep clicking while you play (guidance: the take is then not a cold review)
    #[arg(long)]
    pub metronome: bool,
    /// Click sound sent to the piano
    #[arg(long, value_enum, default_value = "piano")]
    pub click: ClickSound,
    /// MIDI output for the clicks (default: the one named like the input),
    /// and with --keyboard for your notes too
    #[arg(long)]
    pub click_port: Option<String>,
}

/// What to tell the player before a take, and the count-in's rhythm.
pub struct Cue {
    pub lines: Vec<String>,
    pub beat: Duration,
    pub beats_per_bar: u32,
    /// Clicks before the first beat of the segment.
    pub count_in_clicks: u32,
    /// Lowest and highest pitch of the segment.
    pub range: Option<(u8, u8)>,
}

pub fn cue(l: &Loaded, target_bpm: f64, count_in_bars: u32) -> Cue {
    let score = &l.score;
    let first = &score.measures[score.unfolded[l.segment.start].measure];
    let time = first.time;
    let beat_q = time.beat_len();
    let beat = Duration::from_secs_f64(score::q_to_f64(beat_q) * 60.0 / target_bpm);
    // A pickup bar starts late: count the beats before it too.
    let pickup_beats = if first.implicit && first.duration < time.measure_len() {
        score::q_to_f64((time.measure_len() - first.duration) / beat_q).round() as u32
    } else {
        0
    };
    let count_in_clicks = if count_in_bars == 0 {
        0
    } else {
        (count_in_bars * time.beats + pickup_beats).max(1)
    };

    let mut lines = vec![format!(
        "Segment {}: {}, {}",
        l.row.id,
        score.title,
        l.segment.describe(score)
    )];
    lines.push(format!(
        "{}/{} at {} quarter notes per minute{}",
        time.beats,
        time.beat_type,
        target_bpm,
        match count_in_clicks {
            0 => String::from("; no count-in"),
            n if count_in_bars == 1 && pickup_beats == 0 =>
                format!("; count-in: one bar ({n} beats)"),
            n => format!("; count-in: {n} beats"),
        }
    ));
    let expected = l.segment.expected_notes(score);
    if let Some(onset) = expected.first().map(|n| n.onset) {
        let chord: Vec<_> = expected.iter().filter(|n| n.onset == onset).collect();
        let hand = |h: Hand| {
            let ps: Vec<String> = chord
                .iter()
                .filter(|n| n.hand == h)
                .map(|n| pitch_name(n.pitch))
                .collect();
            (!ps.is_empty()).then(|| format!("{} {}", h.short(), ps.join(" ")))
        };
        let hands: Vec<String> = [hand(Hand::Right), hand(Hand::Left)]
            .into_iter()
            .flatten()
            .collect();
        let late = if onset > Q::from_integer(0) {
            " (after a rest)"
        } else {
            ""
        };
        lines.push(format!(
            "First notes at {}{late}: {}",
            chord[0].position,
            hands.join(" · ")
        ));
    }
    lines.push(format!("See the score with `piano score {}`.", l.row.id));
    let pitches = expected.iter().map(|n| n.pitch);
    Cue {
        lines,
        beat,
        beats_per_bar: time.beats.max(1),
        count_in_clicks,
        range: pitches.clone().min().zip(pitches.max()),
    }
}

/// Where clicks (and, for the computer keyboard, played notes) are sent.
/// Returns whether the message went out.
pub type Sink = Box<dyn FnMut(&[u8]) -> bool + Send>;

/// The count-in's rhythm and sound.
pub struct CountIn {
    pub beat: Duration,
    pub per_bar: u32,
    /// Clicks before the first beat of the segment.
    pub count: u32,
    /// Keep clicking after the count-in.
    pub metronome: bool,
    pub sound: ClickSound,
}

impl CountIn {
    pub fn of(cue: &Cue, args: &RecordArgs) -> Self {
        CountIn {
            beat: cue.beat,
            per_bar: cue.beats_per_bar,
            count: cue.count_in_clicks,
            metronome: args.metronome,
            sound: args.click,
        }
    }
}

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
            std::thread::sleep((left - Duration::from_millis(2)).min(Duration::from_millis(50)));
        } else {
            std::hint::spin_loop();
        }
    }
}

/// Count in on screen, with clicks sent to `out`, until the count-in ends
/// (or, with the metronome, until the take ends). `eol` ends the line: a
/// terminal in raw mode needs "\r\n". Returns the clicks sent, as
/// (time on the take's clock, channel, note).
pub fn count_in(
    c: &CountIn,
    mut out: Option<Sink>,
    start: Instant,
    stop: &AtomicBool,
    done: &AtomicBool,
    eol: &str,
) -> Vec<(u64, u8, u8)> {
    let mut log = Vec::new();
    let notes = c.sound.notes();
    let t0 = Instant::now() + Duration::from_millis(400);
    eprint!("  ");
    for i in 0u32.. {
        if !wait_until(t0 + c.beat * i, stop, done) {
            break;
        }
        if i == c.count {
            eprint!(" play!{eol}");
            if !c.metronome {
                break;
            }
        } else if i < c.count {
            eprint!("{} ", i % c.per_bar + 1);
            let _ = std::io::stderr().flush();
        }
        if let (Some(o), Some((ch, accent, other))) = (out.as_mut(), notes) {
            let note = if i % c.per_bar == 0 { accent } else { other };
            let vel = if i % c.per_bar == 0 { 100 } else { 70 };
            let at = Instant::now().saturating_duration_since(start).as_micros() as u64;
            if o(&[0x90 | ch, note, vel]) {
                log.push((at, ch, note));
                std::thread::sleep(Duration::from_millis(40));
                o(&[0x80 | ch, note, 0]);
            }
        }
    }
    log
}

#[cfg(feature = "live")]
pub use capture::record;

#[cfg(feature = "live")]
mod capture {
    use super::{Cue, RecordArgs};
    use crate::input;
    use anyhow::{bail, Result};
    use midi_io::live::{open_output, CaptureOptions};
    use midi_io::RawTake;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    pub fn record(cue: &Cue, args: &RecordArgs) -> Result<RawTake> {
        let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin());
        if !interactive && args.seconds.is_none() && args.silence <= 0.0 {
            bail!("stdin is not a terminal, so Enter cannot end the take; pass --seconds or --silence");
        }
        for l in &cue.lines {
            eprintln!("{l}");
        }
        eprintln!(
            "Recording starts now. Press Enter when you have finished{}.",
            if args.silence > 0.0 {
                format!(", or stop playing for {} s", args.silence)
            } else {
                String::new()
            }
        );

        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        // Only an entered line ends the take. At end of input (stdin closed or
        // not a terminal) keep recording until --seconds or the silence
        // timeout. The watcher gives up stdin when the take ends, for --label.
        let watcher = {
            let (stop, done) = (stop.clone(), done.clone());
            std::thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    match input::line_within(Duration::from_millis(100)) {
                        input::Wait::Line => {
                            stop.store(true, Ordering::SeqCst);
                            break;
                        }
                        input::Wait::Timeout => {}
                        input::Wait::Closed => break,
                    }
                }
            })
        };

        // The count-in starts once the input is open, so an early start is
        // still recorded. Clicks are logged on the take's clock.
        let (tx, rx) = mpsc::channel::<(Instant, String)>();
        let clicker = {
            let (stop, done) = (stop.clone(), done.clone());
            let c = super::CountIn::of(cue, args);
            let port = args.click_port.clone();
            std::thread::spawn(move || -> Vec<(u64, u8, u8)> {
                let Ok((start, input_name)) = rx.recv() else {
                    return Vec::new();
                };
                if c.count == 0 && !c.metronome {
                    eprintln!("Play when ready.");
                    return Vec::new();
                }
                let out = match c.sound.notes() {
                    None => None,
                    Some(_) => match open_output(port.as_deref(), Some(&input_name)) {
                        Ok(Some(mut o)) => {
                            Some(Box::new(move |b: &[u8]| o.send(b).is_ok()) as super::Sink)
                        }
                        Ok(None) => {
                            eprintln!("(No MIDI output to the piano found: counting on screen only. See `piano ports`.)");
                            None
                        }
                        Err(e) => {
                            eprintln!("({e:#}: counting on screen only.)");
                            None
                        }
                    },
                };
                super::count_in(&c, out, start, &stop, &done, "\n")
            })
        };

        let raw = midi_io::live::capture(&CaptureOptions {
            port: args.port.clone(),
            max_seconds: args.seconds,
            stop_after_silence: (args.silence > 0.0).then_some(args.silence),
            stop,
            started: Some(tx),
        });
        done.store(true, Ordering::SeqCst);
        let _ = watcher.join();
        let clicks = clicker.join().unwrap_or_default();
        let mut raw = raw?;
        let removed = super::remove_echoes(&mut raw, &clicks);
        if removed > 0 {
            eprintln!("({removed} clicks echoed back by the piano were left out of the take.)");
        }
        if let Some(f) = &raw.capture_failure {
            eprintln!("Capture failed: {}", f.reason);
        }
        Ok(raw)
    }
}

#[cfg_attr(not(feature = "live"), allow(dead_code))]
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
    let before = raw
        .messages
        .iter()
        .filter(|m| {
            m.bytes.first().is_some_and(|s| s & 0xF0 == 0x90)
                && m.bytes.get(2).is_some_and(|v| *v > 0)
        })
        .count();
    raw.messages.retain(|m| !echo(m.t_us, &m.bytes));
    let after = raw
        .messages
        .iter()
        .filter(|m| {
            m.bytes.first().is_some_and(|s| s & 0xF0 == 0x90)
                && m.bytes.get(2).is_some_and(|v| *v > 0)
        })
        .count();
    before - after
}

#[cfg(test)]
mod tests {
    use super::*;
    use midi_io::{RawTake, TimedMessage};

    fn loaded(xml: &str, bars: &str) -> Loaded {
        let st = store::Store::open_in_memory().unwrap();
        let score = score::parse_musicxml(xml).unwrap();
        st.put_score(&score.revision, &score.title, None, xml, "now")
            .unwrap();
        let seg = score::Segment::resolve(&score, bars).unwrap();
        let (row, _) = st
            .put_segment(
                &store::NewSegment {
                    score_revision: &score.revision,
                    name: "x",
                    spec: bars,
                    unfolded_start: seg.start,
                    unfolded_end: seg.end,
                    target_bpm: 90.0,
                },
                "now",
            )
            .unwrap();
        crate::pipeline::load_segment(&st, row.id).unwrap()
    }

    #[test]
    fn cue_names_the_first_notes_and_counts_one_bar() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../repertoire/scores/bach-anh114.musicxml"
        ))
        .unwrap();
        let l = loaded(&xml, "5-8");
        let c = cue(&l, 120.0, 1);
        assert_eq!(c.count_in_clicks, 3);
        assert_eq!(c.beats_per_bar, 3);
        assert_eq!(c.beat, Duration::from_millis(500));
        assert!(
            c.lines[0].ends_with("bars 5–8, first time"),
            "{:?}",
            c.lines
        );
        assert!(
            c.lines
                .iter()
                .any(|l| l == "First notes at bar 5 beat 1 (pass 1): RH C5 · LH A3"),
            "{:?}",
            c.lines
        );
        assert_eq!(cue(&l, 120.0, 0).count_in_clicks, 0);
        assert_eq!(cue(&l, 120.0, 2).count_in_clicks, 6);
    }

    #[test]
    fn pickup_bar_counts_in_the_missing_beats() {
        // 3/4 with a one-beat pickup: count 1 2 3 1 2, then play on beat 3.
        let xml = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="0" implicit="yes"><attributes><divisions>1</divisions><time><beats>3</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>1</duration></note></measure>
<measure number="1"><note><pitch><step>G</step><octave>4</octave></pitch><duration>3</duration></note></measure>
</part></score-partwise>"#;
        let c = cue(&loaded(xml, "0-1"), 90.0, 1);
        assert_eq!(c.count_in_clicks, 5);
    }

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
}
