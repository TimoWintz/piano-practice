//! Recording a take from the piano after a count-in.
//!
//! Once the input port is open, a count-in (one bar by default) runs at the
//! target tempo, with clicks sent to the piano over MIDI. A metronome keeps
//! clicking during the take; that is guidance, so such a take is not a cold
//! review. From the segment's first beat the take follows the player bar by
//! bar, at their own speed (see [`crate::follower`]), and ends one beat
//! after the last bar; with the metronome it keeps to the target tempo. What
//! happens is reported to a sink, which the CLI prints and the desktop app
//! turns into events for the window.
//!
//! In wait mode (see [`crate::wait`]) there is no count-in, metronome or
//! silence timeout: the take follows the player onset by onset, telling
//! which notes are expected and which keys were wrong, and ends once the
//! last onset is played and its keys let go (at most [`WAIT_RING`] after).

use crate::cue::Cue;
use crate::follower::Follower;
use crate::listening::{self, Ear};
use crate::wait::{Step, WaitFollower};
use hearing::{Heard, Sound};
use midi_io::{CaptureFailure, RawTake, TimedMessage, MICROPHONE};
use score::NoteId;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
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

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct CaptureSettings {
    /// MIDI input: port index or part of its name; `None` takes the only one.
    pub port: Option<String>,
    /// Stop after this many seconds.
    pub seconds: Option<f64>,
    /// Stop after this many seconds without input, once playing started
    /// (0 to wait for the stop flag).
    pub silence: f64,
    /// End the take one beat after the segment's last bar, at the player's
    /// speed (at the target tempo with the metronome).
    pub stop_at_end: bool,
    /// Keep clicking while the player plays.
    pub metronome: bool,
    pub click: ClickSound,
    /// MIDI output for the clicks (default: the one named like the input).
    pub click_port: Option<String>,
    /// Wait mode: no count-in, metronome or silence timeout; the score
    /// waits for each onset's keys, untimed, and the take is not graded.
    pub wait: bool,
}

impl CaptureSettings {
    /// The guidance a take recorded with these settings is saved with.
    pub fn guidance(&self) -> store::Guidance {
        if self.wait {
            store::Guidance::Wait
        } else if self.metronome {
            store::Guidance::Metronome
        } else {
            store::Guidance::None
        }
    }

    /// Seconds without input that end the take, if any.
    fn silence_timeout(&self) -> Option<f64> {
        (self.silence > 0.0 && !self.wait).then_some(self.silence)
    }
}

impl Default for CaptureSettings {
    fn default() -> Self {
        CaptureSettings {
            port: None,
            seconds: None,
            silence: 4.0,
            stop_at_end: true,
            metronome: false,
            click: ClickSound::Piano,
            click_port: None,
            wait: false,
        }
    }
}

/// What happens during a take, in order.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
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
    /// The count-in is over: the segment starts now. `beat` is the beat of
    /// the bar it starts on (1 is accented), with a metronome click; `None`
    /// when it starts between beats, as after a pickup of an eighth note.
    Play {
        beat: Option<u32>,
    },
    /// A metronome click during the take.
    Tick {
        n: u32,
    },
    /// The player reached the segment's `index`-th bar (0-based, in playing
    /// order): written measure `measure`, visit `pass`. Followed from the
    /// beat after the count-in, or without one from the first note; with
    /// the metronome, timed at the target tempo instead.
    Bar {
        index: u32,
        measure: usize,
        pass: u32,
    },
    /// The segment's last bar is over: the take ends.
    End,
    /// A key was pressed (no pitch: a cold attempt gets no guidance).
    Note {
        count: u32,
    },
    /// Wait mode: the onset expected now, the `index`-th (0-based) of `of`,
    /// in the segment's `bar`-th bar (an index into the cue's bars). Said
    /// when the take starts, after each onset played and after each of its
    /// keys, with those `heard` so far. `notes[i]` is struck with
    /// `pitches[i]`.
    WaitFor {
        index: u32,
        of: u32,
        bar: u32,
        notes: Vec<NoteId>,
        pitches: Vec<u8>,
        heard: Vec<u8>,
    },
    /// Wait mode: a key not of the onset expected, which is still expected.
    WrongKey {
        pitch: u8,
        index: u32,
    },
    /// Wait mode: the last onset is played; with `stop_at_end`, `End`
    /// follows.
    Completed,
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
pub fn remove_echoes(raw: &mut RawTake, clicks: &[(u64, u8, u8)]) -> usize {
    let echo = |t: u64, b: &[u8]| {
        let kind = b.first().map_or(0, |s| s & 0xF0);
        (kind == 0x90 || kind == 0x80)
            && b.len() >= 2
            && clicks.iter().any(|&(at, ch, note)| {
                b[0] & 0x0F == ch && b[1] == note && t + 20_000 >= at && t <= at + 300_000
            })
    };
    let note_ons = |raw: &RawTake| raw.messages.iter().filter(|m| is_note_on(&m.bytes)).count();
    let before = note_ons(raw);
    raw.messages.retain(|m| !echo(m.t_us, &m.bytes));
    before - note_ons(raw)
}

/// Lock, carrying on past a panic elsewhere that poisoned the lock: a
/// take's state is still worth finishing with, and a panic in the MIDI
/// input's callback would abort the program.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_note_on(b: &[u8]) -> bool {
    b.first().is_some_and(|s| s & 0xF0 == 0x90) && b.get(2).is_some_and(|v| *v > 0)
}

fn is_note_off(b: &[u8]) -> bool {
    b.len() >= 2 && (b[0] & 0xF0 == 0x80 || (b[0] & 0xF0 == 0x90 && b.get(2) == Some(&0)))
}

/// Receives what happens during a take.
pub type Sink = Arc<dyn Fn(CaptureEvent) + Send + Sync>;

/// A MIDI output for the clicks (and, with a virtual piano, the notes).
/// Returns whether the message went out.
type Out = Box<dyn FnMut(&[u8]) -> bool + Send>;

/// Open the output `selector` names (index or part of the name), else the
/// one named like `like`, else the only real one.
#[cfg(feature = "live")]
fn open_out(selector: Option<&str>, like: Option<&str>) -> anyhow::Result<Option<(String, Out)>> {
    Ok(midi_io::live::open_output(selector, like)?.map(|mut o| {
        let name = o.name.clone();
        (name, Box::new(move |b: &[u8]| o.send(b).is_ok()) as Out)
    }))
}

#[cfg(not(feature = "live"))]
fn open_out(_: Option<&str>, _: Option<&str>) -> anyhow::Result<Option<(String, Out)>> {
    anyhow::bail!("this build has no MIDI output")
}

/// Open the output and say so; `None` (with the reason told) if there is none.
fn open_told(selector: Option<&str>, like: Option<&str>, none: &str, sink: &Sink) -> Option<Out> {
    match open_out(selector, like) {
        Ok(Some((output, o))) => {
            sink(CaptureEvent::ClickOutput { output });
            Some(o)
        }
        Ok(None) => {
            sink(CaptureEvent::NoClickOutput {
                reason: none.into(),
            });
            None
        }
        Err(e) => {
            sink(CaptureEvent::NoClickOutput {
                reason: format!("{e:#}"),
            });
            None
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

/// End the take: say so, then stop it, under `gate`. A click checks the
/// stop flag under the same gate before it is sent, so none comes after
/// `End`.
fn end(gate: &Mutex<()>, stop: &AtomicBool, sink: &Sink) {
    let _g = lock(gate);
    sink(CaptureEvent::End);
    stop.store(true, Ordering::SeqCst);
}

/// The count-in, and with the metronome the clicks during the take, sent to
/// `out`. Returns the clicks sent, as (time on the take's clock, channel,
/// note).
#[allow(clippy::too_many_arguments)]
fn count_in(
    cue: &Cue,
    args: &CaptureSettings,
    t0: Instant,
    start: Instant,
    out: &Mutex<Option<Out>>,
    gate: &Mutex<()>,
    stop: &AtomicBool,
    done: &AtomicBool,
    sink: &Sink,
) -> Vec<(u64, u8, u8)> {
    let mut log = Vec::new();
    let (beat, per_bar, count) = (cue.beat, cue.beats_per_bar, cue.count_in_clicks);
    if count == 0 && !args.metronome {
        sink(CaptureEvent::Ready);
        return log;
    }
    let notes = args.click.notes();
    let send = |b: &[u8]| lock(out).as_mut().is_some_and(|o| o(b));
    // The count-in keeps to the first bar; the metronome then follows each
    // bar's own time signature and the segment's tempo markings. The
    // segment may start between two clicks, after a short pickup.
    let play_at = t0 + cue.lead_in;
    let on_beat = cue.click(0).at.is_zero();
    for i in 0u32.. {
        // Count-in clicks, then the start, then the metronome's clicks; the
        // click on the start, if there is one, goes with it.
        let tick = |k: u32| cue.click((k + on_beat as u32) as usize);
        let at = match i.cmp(&count) {
            std::cmp::Ordering::Less => t0 + beat * i,
            std::cmp::Ordering::Equal => play_at,
            std::cmp::Ordering::Greater => play_at + tick(i - count - 1).at,
        };
        if !wait_until(at, stop, done) {
            break;
        }
        // The take may have ended since the wait: the click is said and
        // sounded only if it has not, so it never follows `End`.
        let sounding = {
            let _g = lock(gate);
            if stop.load(Ordering::SeqCst) || done.load(Ordering::SeqCst) {
                break;
            }
            let n = match i.cmp(&count) {
                std::cmp::Ordering::Less => {
                    let n = i % per_bar + 1;
                    sink(CaptureEvent::Count { n, i, of: count });
                    Some(n)
                }
                std::cmp::Ordering::Equal => {
                    let n = on_beat.then(|| cue.click(0).n);
                    sink(CaptureEvent::Play {
                        beat: n.filter(|_| args.metronome),
                    });
                    // Without the metronome the count-in ends here, unheard.
                    if !args.metronome {
                        break;
                    }
                    n
                }
                std::cmp::Ordering::Greater => {
                    let n = tick(i - count - 1).n;
                    sink(CaptureEvent::Tick { n });
                    Some(n)
                }
            };
            n.zip(notes).and_then(|(n, (ch, accent, other))| {
                let note = if n == 1 { accent } else { other };
                let vel = if n == 1 { 100 } else { 70 };
                let at = Instant::now().saturating_duration_since(start).as_micros() as u64;
                send(&[0x90 | ch, note, vel]).then(|| {
                    log.push((at, ch, note));
                    (ch, note)
                })
            })
        };
        // Held outside the gate, so the end of the take is not kept waiting.
        if let Some((ch, note)) = sounding {
            std::thread::sleep(Duration::from_millis(40));
            send(&[0x80 | ch, note, 0]);
        }
    }
    log
}

/// Follow the segment bar by bar from its first beat, `play_at` (without
/// a count-in, the follower starts from the first note). With the
/// metronome the bars keep to the target tempo; otherwise to the player,
/// as `follower` hears them. With `stop_at_end`, set `stop` one beat after
/// the last bar.
#[allow(clippy::too_many_arguments)]
fn follow(
    cue: &Cue,
    args: &CaptureSettings,
    play_at: Option<Instant>,
    follower: &Mutex<Follower>,
    gate: &Mutex<()>,
    stop: &AtomicBool,
    done: &AtomicBool,
    sink: &Sink,
) {
    let bar = |index: usize| {
        let b = &cue.bars[index];
        sink(CaptureEvent::Bar {
            index: index as u32,
            measure: b.measure,
            pass: b.pass,
        });
    };
    if let (true, Some(start)) = (args.metronome, play_at) {
        for (index, b) in cue.bars.iter().enumerate() {
            if !wait_until(start + b.start, stop, done) {
                return;
            }
            bar(index);
        }
        if args.stop_at_end && wait_until(start + cue.length + cue.beat, stop, done) {
            end(gate, stop, sink);
        }
        return;
    }
    let mut shown: Option<usize> = None;
    loop {
        if stop.load(Ordering::SeqCst) || done.load(Ordering::SeqCst) {
            return;
        }
        let now = Instant::now();
        let (at, ended) = {
            let f = lock(follower);
            (f.bar(now), f.ended(now))
        };
        // Say each bar reached, also going back with a replay.
        if let Some(b) = at.filter(|&b| shown != Some(b)) {
            bar(b);
            shown = Some(b);
        }
        if args.stop_at_end && ended {
            end(gate, stop, sink);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The count-in (and metronome) and the bar-by-bar follower, from now
/// until the take is done. Returns the clicks sent, as [`count_in`] does.
#[allow(clippy::too_many_arguments)]
fn guide(
    cue: &Cue,
    args: &CaptureSettings,
    start: Instant,
    out: &Mutex<Option<Out>>,
    follower: &Mutex<Follower>,
    stop: &AtomicBool,
    done: &AtomicBool,
    sink: &Sink,
    waiter: Option<&Mutex<Waiter>>,
) -> Vec<(u64, u8, u8)> {
    if let Some(w) = waiter {
        lock(w).start(sink);
        wait_out(args, w, stop, done, sink);
        return Vec::new();
    }
    let t0 = Instant::now() + Duration::from_millis(400);
    let play_at = (cue.count_in_clicks > 0 || args.metronome).then(|| t0 + cue.lead_in);
    if let Some(t) = play_at {
        lock(follower).start_at(t);
    }
    // Taken by the end of the take and by each click, so that no click
    // comes after `End`.
    let gate = Mutex::new(());
    std::thread::scope(|s| {
        s.spawn(|| follow(cue, args, play_at, follower, &gate, stop, done, sink));
        count_in(cue, args, t0, start, out, &gate, stop, done, sink)
    })
}

/// How long a wait-mode take goes on after its last onset while its keys
/// are held: they ring, and their release is recorded.
pub const WAIT_RING: Duration = Duration::from_secs(2);

/// In wait mode, end the take (with `stop_at_end`) once the last onset is
/// played and has rung out.
fn wait_out(
    args: &CaptureSettings,
    w: &Mutex<Waiter>,
    stop: &AtomicBool,
    done: &AtomicBool,
    sink: &Sink,
) {
    while !stop.load(Ordering::SeqCst) && !done.load(Ordering::SeqCst) {
        if args.stop_at_end && lock(w).rung_out(Instant::now()) {
            sink(CaptureEvent::End);
            stop.store(true, Ordering::SeqCst);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The wait-mode follower during a take, and the bar it last told.
pub(crate) struct Waiter {
    f: WaitFollower,
    cue_bars: Vec<(usize, u32)>,
    bar: Option<usize>,
    started: bool,
    /// Keys held down now.
    down: Vec<u8>,
    /// Once played through: when, and the last onset's keys.
    finished: Option<(Instant, Vec<u8>)>,
}

impl Waiter {
    fn new(cue: &Cue) -> Waiter {
        Waiter {
            f: WaitFollower::new(cue),
            cue_bars: cue.bars.iter().map(|b| (b.measure, b.pass)).collect(),
            bar: None,
            started: false,
            down: Vec::new(),
            finished: None,
        }
    }

    /// The waiter for a take with these settings, if in wait mode.
    fn of(cue: &Cue, args: &CaptureSettings) -> Option<Arc<Mutex<Waiter>>> {
        args.wait.then(|| Arc::new(Mutex::new(Waiter::new(cue))))
    }

    /// Say the take is ready and tell the onset expected first, once: from
    /// the guide, or from the first key if it comes sooner. A segment with
    /// nothing to play is played through at once.
    fn start(&mut self, sink: &Sink) {
        if self.started {
            return;
        }
        self.started = true;
        sink(CaptureEvent::Ready);
        if self.f.completed() {
            self.finish(Vec::new(), sink);
        } else {
            self.tell(sink);
        }
    }

    fn finish(&mut self, last: Vec<u8>, sink: &Sink) {
        sink(CaptureEvent::Completed);
        self.finished = Some((Instant::now(), last));
    }

    /// Played through, and the last onset's keys let go or held long
    /// enough.
    fn rung_out(&self, now: Instant) -> bool {
        self.finished.as_ref().is_some_and(|(at, last)| {
            last.iter().all(|k| !self.down.contains(k)) || now.duration_since(*at) >= WAIT_RING
        })
    }

    /// Tell the onset expected, and its bar if the player is now in
    /// another.
    fn tell(&mut self, sink: &Sink) {
        let Some(e) = self.f.expected() else { return };
        if self.bar != Some(e.bar) {
            if let Some(&(measure, pass)) = self.cue_bars.get(e.bar) {
                sink(CaptureEvent::Bar {
                    index: e.bar as u32,
                    measure,
                    pass,
                });
            }
            self.bar = Some(e.bar);
        }
        let e = self.f.expected().unwrap();
        sink(CaptureEvent::WaitFor {
            index: e.index as u32,
            of: e.of as u32,
            bar: e.bar as u32,
            notes: e.notes.to_vec(),
            pitches: e.pitches.to_vec(),
            heard: e.heard.to_vec(),
        });
    }

    /// A key pressed. Once the last onset is played, the take is played
    /// through, and ends when it has rung out (see [`wait_out`]).
    fn key(&mut self, pitch: u8, sink: &Sink) {
        self.start(sink);
        if !self.down.contains(&pitch) {
            self.down.push(pitch);
        }
        let index = self.f.played() as u32;
        let last = self
            .f
            .expected()
            .map(|e| e.pitches.to_vec())
            .unwrap_or_default();
        match self.f.note_on(pitch) {
            Step::Heard | Step::Advanced => self.tell(sink),
            Step::Wrong => sink(CaptureEvent::WrongKey { pitch, index }),
            Step::Completed => self.finish(last, sink),
            Step::Grace | Step::After => {}
        }
    }

    /// A key let go.
    fn key_up(&mut self, pitch: u8) {
        self.down.retain(|&k| k != pitch);
    }
}

/// What both captures do with the player's messages: follow the score (in
/// wait mode the waiter alone follows the player), count the notes, and
/// tell the window.
#[derive(Clone)]
struct Listener {
    follower: Arc<Mutex<Follower>>,
    waiter: Option<Arc<Mutex<Waiter>>>,
    played: Arc<AtomicU32>,
    sink: Sink,
}

impl Listener {
    fn new(cue: &Cue, args: &CaptureSettings, sink: Sink) -> Listener {
        Listener {
            follower: Arc::new(Mutex::new(Follower::new(cue))),
            waiter: Waiter::of(cue, args),
            played: Arc::new(AtomicU32::new(0)),
            sink,
        }
    }

    /// A message the player sent at `at`. Runs in the MIDI input's
    /// callback: no panics.
    fn hear(&self, at: Instant, bytes: &[u8]) {
        if is_note_on(bytes) {
            if self.waiter.is_none() {
                lock(&self.follower).note_on(at, bytes[1]);
            }
            let count = self.played.fetch_add(1, Ordering::SeqCst) + 1;
            (self.sink)(CaptureEvent::Note { count });
            if let Some(w) = &self.waiter {
                lock(w).key(bytes[1], &self.sink);
            }
        } else if is_note_off(bytes) {
            if let Some(w) = &self.waiter {
                lock(w).key_up(bytes[1]);
            }
        }
    }

    /// Guide the take from `start` until it is over ([`guide`]); the clicks
    /// sent, for [`remove_echoes`].
    fn guide(
        &self,
        cue: &Cue,
        args: &CaptureSettings,
        start: Instant,
        out: &Mutex<Option<Out>>,
        stop: &AtomicBool,
        done: &AtomicBool,
    ) -> Vec<(u64, u8, u8)> {
        guide(
            cue,
            args,
            start,
            out,
            &self.follower,
            stop,
            done,
            &self.sink,
            self.waiter.as_deref(),
        )
    }
}

#[cfg(feature = "live")]
pub use live::record;

#[cfg(feature = "live")]
mod live {
    use super::{open_told, CaptureEvent, CaptureSettings, Listener, Sink};
    use crate::cue::Cue;
    use anyhow::Result;
    use midi_io::live::CaptureOptions;
    use midi_io::RawTake;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Instant;

    /// Record a take: open the input, count in, capture until `stop` is set,
    /// the segment is over, the silence timeout or the time limit, then
    /// leave out echoed clicks.
    pub fn record(
        cue: &Cue,
        args: &CaptureSettings,
        stop: Arc<AtomicBool>,
        sink: Sink,
    ) -> Result<RawTake> {
        let done = Arc::new(AtomicBool::new(false));
        let listener = Listener::new(cue, args, sink.clone());
        // The count-in starts once the input is open, so an early start is
        // still recorded. Clicks are logged on the take's clock.
        let (tx, rx) = mpsc::channel::<(Instant, String)>();
        let clicker = {
            let (stop, done, sink) = (stop.clone(), done.clone(), sink.clone());
            let listener = listener.clone();
            let (cue, args) = (cue.clone(), args.clone());
            std::thread::spawn(move || -> Vec<(u64, u8, u8)> {
                let Ok((start, input_name)) = rx.recv() else {
                    return Vec::new();
                };
                sink(CaptureEvent::Opened {
                    input: input_name.clone(),
                });
                let clicks = args.click.notes().is_some()
                    && !args.wait
                    && (cue.count_in_clicks > 0 || args.metronome);
                let out = clicks
                    .then(|| {
                        open_told(
                            args.click_port.as_deref(),
                            Some(&input_name),
                            "no MIDI output to the piano found",
                            &sink,
                        )
                    })
                    .flatten();
                listener.guide(&cue, &args, start, &Mutex::new(out), &stop, &done)
            })
        };

        let on_message: midi_io::live::OnMessage =
            Arc::new(move |bytes: &[u8]| listener.hear(Instant::now(), bytes));
        let raw = midi_io::live::capture(&CaptureOptions {
            port: args.port.clone(),
            max_seconds: args.seconds,
            stop_after_silence: args.silence_timeout(),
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

/// MIDI messages from a virtual piano (the computer keyboard), each with
/// the moment it was played.
pub type Keys = mpsc::Receiver<(Instant, Vec<u8>)>;

/// Record a take from a virtual piano instead of a MIDI input, to try the
/// loop without a piano. Same count-in, bars, stop flag, silence timeout
/// and time limit as [`record`]. The played notes and the clicks go to the MIDI
/// output `click_port` names, so they are heard. Without one, `pick_output`
/// takes the only MIDI output there is; a caller that plays the notes itself
/// (the desktop window) passes false, and then no output is used.
/// The take ends early if the sender is dropped.
pub fn record_virtual(
    cue: &Cue,
    args: &CaptureSettings,
    device: &str,
    pick_output: bool,
    keys: Keys,
    stop: Arc<AtomicBool>,
    sink: Sink,
) -> anyhow::Result<RawTake> {
    let out = if args.click_port.is_some() || pick_output {
        Some((
            args.click_port.as_deref(),
            "no MIDI output picked, so nothing is heard",
        ))
    } else {
        None
    };
    Ok(record_keys(
        cue,
        args,
        device,
        out,
        Instant::now(),
        keys,
        stop,
        sink,
    ))
}

/// The capture of [`record_virtual`] and [`record_heard`]: keys pressed, by
/// whatever tells of them, on a take whose clock starts at `start`. `out`
/// names the MIDI output to open, if any, and what to say without one.
#[allow(clippy::too_many_arguments)]
fn record_keys(
    cue: &Cue,
    args: &CaptureSettings,
    device: &str,
    out: Option<(Option<&str>, &str)>,
    start: Instant,
    keys: Keys,
    stop: Arc<AtomicBool>,
    sink: Sink,
) -> RawTake {
    sink(CaptureEvent::Opened {
        input: device.into(),
    });
    let out = out.and_then(|(selector, none)| open_told(selector, None, none, &sink));
    let out = Arc::new(Mutex::new(out));
    let done = Arc::new(AtomicBool::new(false));
    let listener = Listener::new(cue, args, sink);
    let clicker = {
        let (cue, args) = (cue.clone(), args.clone());
        let (out, stop, done) = (out.clone(), stop.clone(), done.clone());
        let listener = listener.clone();
        std::thread::spawn(move || listener.guide(&cue, &args, start, &out, &stop, &done))
    };

    let mut messages = Vec::new();
    let mut last_input: Option<Instant> = None;
    loop {
        let now = Instant::now();
        if stop.load(Ordering::SeqCst)
            || args
                .seconds
                .is_some_and(|s| now.duration_since(start).as_secs_f64() >= s)
            || args.silence_timeout().is_some_and(|s| {
                last_input.is_some_and(|l| now.duration_since(l).as_secs_f64() >= s)
            })
        {
            break;
        }
        match keys.recv_timeout(Duration::from_millis(10)) {
            Ok((at, bytes)) => {
                if let Some(o) = lock(&out).as_mut() {
                    o(&bytes);
                }
                listener.hear(at, &bytes);
                last_input = Some(Instant::now());
                messages.push(TimedMessage {
                    t_us: at.saturating_duration_since(start).as_micros() as u64,
                    bytes,
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let end_us = start.elapsed().as_micros() as u64;
    done.store(true, Ordering::SeqCst);
    let _ = clicker.join();
    // Silence whatever is still sounding: all notes off, pedal up.
    if let Some(o) = lock(&out).as_mut() {
        for ch in 0..16u8 {
            o(&[0xB0 | ch, 64, 0]);
            o(&[0xB0 | ch, 123, 0]);
        }
    }
    messages.sort_by_key(|m| m.t_us);
    let last = messages.last().map_or(0, |m| m.t_us);
    RawTake {
        device: Some(device.into()),
        messages,
        end_us: end_us.max(last),
        capture_failure: None,
    }
}

/// Sound still listened to after a take: the network needs what follows a
/// note to hear it.
const RING_OUT: Duration = Duration::from_millis(350);
/// Sound missing for longer than this (the computer was too busy) is filled
/// with silence, so that what follows keeps its time.
const GAP: Duration = Duration::from_millis(60);

/// Record a take from a microphone called `name`, which sends `rate`
/// samples a second to `sound` (see [`crate::listening`]). Same count-in,
/// bars, stop flag, silence timeout and time limit as [`record_virtual`],
/// about 0.2 s behind the player. No clicks are sent: the caller sounds
/// them, above [`hearing::resample::CUTOFF`] so that they are not heard as
/// notes.
#[allow(clippy::too_many_arguments)]
pub fn record_heard(
    l: &crate::pipeline::Loaded,
    cue: &Cue,
    args: &CaptureSettings,
    name: &str,
    rate: u32,
    sound: mpsc::Receiver<Sound>,
    stop: Arc<AtomicBool>,
    sink: Sink,
) -> anyhow::Result<RawTake> {
    let start = Instant::now();
    let (tx, keys) = mpsc::channel();
    let done = Arc::new(AtomicBool::new(false));
    let ears = {
        let (done, mut ear) = (done.clone(), Ear::new(cue, args.wait));
        std::thread::spawn(move || {
            let mut hearing = Hearing::new(rate);
            let mut until: Option<Instant> = None;
            loop {
                match sound.recv_timeout(Duration::from_millis(20)) {
                    Ok(Sound::Samples(at, samples)) => {
                        for (at, h) in hearing.hear(at, &samples) {
                            if ear.hears(&h) {
                                let _ = tx.send((at, listening::key(h.pitch)));
                            }
                        }
                    }
                    Ok(Sound::Lost(reason)) => {
                        hearing.lost = Some((Instant::now(), reason));
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if done.load(Ordering::SeqCst)
                    && Instant::now() >= *until.get_or_insert_with(|| Instant::now() + RING_OUT)
                {
                    break;
                }
            }
            hearing
        })
    };
    // Without clicks sent over MIDI.
    let mut raw = record_keys(cue, args, name, None, start, keys, stop, sink.clone());
    done.store(true, Ordering::SeqCst);
    let hearing = ears
        .join()
        .map_err(|_| anyhow::anyhow!("listening to the microphone failed"))?;
    raw.device = Some(format!("{MICROPHONE}{name}"));
    raw.capture_failure = hearing.failure(start);
    if let Some(f) = &raw.capture_failure {
        sink(CaptureEvent::CaptureFailed {
            reason: f.reason.clone(),
        });
    }
    // In wait mode the score moved on with the notes as they were heard:
    // they are the take.
    if !args.wait {
        let heard = hearing.finish(start, raw.end_us);
        let expected = l.segment.expected_notes(&l.score);
        raw.messages =
            listening::settle(&expected, &heard, cue.target_bpm, name, raw.end_us).messages;
    }
    Ok(raw)
}

/// Open the microphone `microphone` names, or the system's own choice, and
/// record a take from it.
#[cfg(feature = "live")]
pub fn record_microphone(
    l: &crate::pipeline::Loaded,
    cue: &Cue,
    args: &CaptureSettings,
    microphone: Option<&str>,
    stop: Arc<AtomicBool>,
    sink: Sink,
) -> anyhow::Result<RawTake> {
    let (tx, sound) = mpsc::channel();
    let m = hearing::live::Microphone::open(microphone, tx)?;
    record_heard(l, cue, args, &m.name, m.rate, sound, stop, sink)
}

/// The sound of a take, on the clock of its microphone.
struct Hearing {
    listener: hearing::Listener,
    rate: u32,
    /// When the first sample was picked up, and how many came since.
    from: Option<Instant>,
    samples: u64,
    /// Whether anything but digital silence came.
    sounded: bool,
    lost: Option<(Instant, String)>,
}

impl Hearing {
    fn new(rate: u32) -> Hearing {
        Hearing {
            listener: hearing::Listener::new(rate),
            rate,
            from: None,
            samples: 0,
            sounded: false,
            lost: None,
        }
    }

    /// Samples picked up from `at` on: the notes heard now, and when they
    /// were played.
    fn hear(&mut self, at: Instant, samples: &[f32]) -> Vec<(Instant, Heard)> {
        let from = *self.from.get_or_insert(at);
        let due = from + Duration::from_secs_f64(self.samples as f64 / self.rate as f64);
        let mut heard = Vec::new();
        let gap = at.saturating_duration_since(due);
        if gap > GAP {
            let silence = vec![0.0; (gap.as_secs_f64() * self.rate as f64) as usize];
            self.samples += silence.len() as u64;
            heard = self.listener.push(&silence);
        }
        self.samples += samples.len() as u64;
        self.sounded |= samples.iter().any(|&s| s != 0.0);
        heard.extend(self.listener.push(samples));
        let when = |h: Heard| (from + Duration::from_secs_f64(h.at), h);
        heard.into_iter().map(when).collect()
    }

    /// Why the take cannot be graded, if the microphone did not do its part.
    fn failure(&self, start: Instant) -> Option<CaptureFailure> {
        if let Some((at, reason)) = &self.lost {
            return Some(CaptureFailure {
                at_us: at.saturating_duration_since(start).as_micros() as u64,
                reason: format!("the microphone stopped: {reason}"),
            });
        }
        (!self.sounded).then(|| CaptureFailure {
            at_us: 0,
            reason: "no sound came from the microphone; is it muted, or not allowed for this app?"
                .into(),
        })
    }

    /// Every note that may have been played in a take from `start` until
    /// `end_us`, on its clock.
    fn finish(self, start: Instant, end_us: u64) -> Vec<Heard> {
        let Some(from) = self.from else {
            return Vec::new();
        };
        let before = start.saturating_duration_since(from).as_secs_f64();
        let after = from.saturating_duration_since(start).as_secs_f64();
        let mut heard = self.listener.finish();
        for h in &mut heard {
            h.at += after - before;
        }
        heard.retain(|h| h.at >= 0.0 && h.at * 1e6 <= end_us as f64);
        heard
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

    /// Play `notes`, as (seconds, pitch), to a microphone in real time, on
    /// bars 1–2 of the five-finger piece at 240; what the capture makes of
    /// it. The microphone is lost at `lost` seconds, if at all.
    fn heard(
        notes: &[(f64, u8)],
        seconds: f64,
        lost: Option<f64>,
        wait: bool,
    ) -> (RawTake, Vec<CaptureEvent>) {
        const RATE: u32 = 24_000;
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        let l = crate::testutil::loaded(&xml, "1-2");
        let cue = crate::cue::cue(&l, 240.0, 0);
        let (tx, sound) = mpsc::channel();
        let notes = notes.to_vec();
        std::thread::spawn(move || {
            let from = Instant::now();
            let size = RATE / 50;
            for k in 0..(seconds * 50.0) as u32 {
                let at = from + Duration::from_millis(20) * k;
                std::thread::sleep(at.saturating_duration_since(Instant::now()));
                if lost.is_some_and(|s| k as f64 / 50.0 >= s) {
                    let _ = tx.send(Sound::Lost("unplugged".into()));
                    return;
                }
                let sample = |i: u32| {
                    let t = (k * size + i) as f64 / RATE as f64;
                    let strike = |&(on, pitch): &(f64, u8)| {
                        let (s, f) = (t - on, 440.0 * 2f64.powf((pitch as f64 - 69.0) / 12.0));
                        let wave = |h: i32| {
                            (std::f64::consts::TAU * f * h as f64 * s).sin() / (h as f64).powf(1.5)
                        };
                        if s < 0.0 {
                            return 0.0;
                        }
                        (1..6).map(wave).sum::<f64>() * (-5.0 * s).exp() * 0.2
                    };
                    notes.iter().map(strike).sum::<f64>() as f32
                };
                if tx
                    .send(Sound::Samples(at, (0..size).map(sample).collect()))
                    .is_err()
                {
                    return;
                }
            }
        });
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            wait,
            silence: 1.0,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let raw = record_heard(&l, &cue, &args, "test", RATE, sound, stop, sink).unwrap();
        let events = events.lock().unwrap().clone();
        (raw, events)
    }

    /// The segment's notes, played a quarter of a second to the quarter.
    fn five_finger() -> Vec<(f64, u8)> {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        let l = crate::testutil::loaded(&xml, "1-2");
        let expected = l.segment.expected_notes(&l.score);
        let note = |n: &score::ExpectedNote| (0.5 + score::q_to_f64(n.onset) / 4.0, n.pitch);
        expected.iter().map(note).collect()
    }

    #[test]
    fn a_microphone_hears_a_take_and_its_end() {
        let notes = five_finger();
        let (raw, events) = heard(&notes, 6.0, None, false);
        assert_eq!(raw.device.as_deref(), Some("Microphone: test"));
        assert_eq!(raw.capture_failure, None);
        let mut played: Vec<u8> = raw.messages.iter().map(|m| m.bytes[1]).collect();
        let mut written: Vec<u8> = notes.iter().map(|n| n.1).collect();
        played.sort();
        written.sort();
        assert_eq!(played, written);
        assert!(events.contains(&CaptureEvent::End), "{events:?}");
        assert!(events
            .iter()
            .any(|e| matches!(e, CaptureEvent::Bar { index: 1, .. })));
    }

    #[test]
    fn wait_mode_moves_on_with_what_a_microphone_hears() {
        let (raw, events) = heard(&five_finger(), 7.0, None, true);
        assert!(events.contains(&CaptureEvent::Completed), "{events:?}");
        assert!(!raw.messages.is_empty());
    }

    #[test]
    fn a_microphone_lost_or_silent_is_a_capture_failure() {
        let (raw, _) = heard(&five_finger(), 3.0, Some(1.2), false);
        assert!(raw.capture_failure.unwrap().reason.contains("unplugged"));
        // Nothing but digital silence: muted, or not allowed.
        let (raw, _) = heard(&[], 0.5, None, false);
        assert!(raw.capture_failure.unwrap().reason.contains("muted"));
    }

    #[test]
    fn a_virtual_piano_records_what_it_is_sent() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        let l = crate::testutil::loaded(&xml, "1-2");
        let cue = crate::cue::cue(&l, 600.0, 1);
        let (tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn({
            let stop = stop.clone();
            move || record_virtual(&cue, &args, "keys", false, rx, stop, sink)
        });
        let wait_for = |e: CaptureEvent| {
            let until = Instant::now() + Duration::from_secs(10);
            while !events.lock().unwrap().contains(&e) {
                assert!(Instant::now() < until, "no {e:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        // Messages are stamped on the take's clock, which starts with Opened.
        wait_for(CaptureEvent::Opened {
            input: "keys".into(),
        });
        let t0 = Instant::now();
        tx.send((t0, vec![0x90, 60, 80])).unwrap();
        tx.send((t0 + Duration::from_millis(100), vec![0x80, 60, 0]))
            .unwrap();
        wait_for(CaptureEvent::Play { beat: None });
        stop.store(true, Ordering::SeqCst);
        let raw = t.join().unwrap().unwrap();
        assert_eq!(raw.device.as_deref(), Some("keys"));
        let (notes, _) = raw.notes_and_pedal();
        assert_eq!(notes.len(), 1);
        let held = notes[0].off_us.unwrap() - notes[0].on_us;
        assert!((99_000..=101_000).contains(&held), "{held}");
        let events = events.lock().unwrap();
        assert_eq!(
            events[0],
            CaptureEvent::Opened {
                input: "keys".into()
            }
        );
        assert!(events.contains(&CaptureEvent::Note { count: 1 }));
        // Without pick_output nor click_port, no MIDI output is looked for.
        assert!(!events.iter().any(|e| matches!(
            e,
            CaptureEvent::ClickOutput { .. } | CaptureEvent::NoClickOutput { .. }
        )));
    }

    #[test]
    fn a_take_follows_the_bars_and_ends_after_the_last() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        // No count-in: the bars are timed from the first note.
        let cue = crate::cue::cue(&crate::testutil::loaded(&xml, "1-2"), 600.0, 0);
        let (tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn({
            let (cue, stop) = (cue.clone(), stop.clone());
            move || record_virtual(&cue, &args, "keys", false, rx, stop, sink)
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(!events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, CaptureEvent::Bar { .. })));
        // Play the segment through, at the set tempo.
        let played = Instant::now();
        for o in &cue.onsets {
            std::thread::sleep((played + o.at).saturating_duration_since(Instant::now()));
            for &p in &o.pitches {
                tx.send((played + o.at, vec![0x90, p, 80])).unwrap();
            }
        }
        // Nobody presses Stop and the silence timeout is longer: the end of
        // the segment ends the take.
        let raw = t.join().unwrap().unwrap();
        let took = played.elapsed();
        assert!(stop.load(Ordering::SeqCst));
        assert!(
            took >= cue.length + cue.beat && took < cue.length + Duration::from_secs(2),
            "{took:?} for a segment of {:?}",
            cue.length
        );
        assert_eq!(
            raw.notes_and_pedal().0.len(),
            cue.onsets.iter().map(|o| o.pitches.len()).sum::<usize>()
        );
        let events = events.lock().unwrap();
        let bars: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                CaptureEvent::Bar { index, pass, .. } => Some((*index, *pass)),
                _ => None,
            })
            .collect();
        assert_eq!(bars, [(0, 1), (1, 1)]);
        assert_ends_once(&events);
    }

    /// `End` is the last event, and comes once.
    fn assert_ends_once(events: &[CaptureEvent]) {
        assert_eq!(events.last(), Some(&CaptureEvent::End), "{events:?}");
        assert_eq!(
            events.iter().filter(|e| **e == CaptureEvent::End).count(),
            1,
            "{events:?}"
        );
    }

    /// Record a take of bars 1-2 of the five-finger piece at 600 quarters a
    /// minute, playing each onset `stretch` times later than written from
    /// the first; returns the events, how long after the first note the
    /// take ended, and the cue.
    fn take(metronome: bool, stretch: Option<f64>) -> (Vec<CaptureEvent>, Duration, Cue) {
        take_played(metronome, |cue| {
            stretch.map_or_else(Vec::new, |stretch| {
                cue.onsets
                    .iter()
                    .map(|o| (o.at.mul_f64(stretch), o.pitches.clone()))
                    .collect()
            })
        })
    }

    /// Record such a take, playing the chords `play` gives for the cue, at
    /// their times after the first.
    fn take_played(
        metronome: bool,
        play: impl FnOnce(&Cue) -> Vec<(Duration, Vec<u8>)>,
    ) -> (Vec<CaptureEvent>, Duration, Cue) {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        let cue = crate::cue::cue(&crate::testutil::loaded(&xml, "1-2"), 600.0, 0);
        let (tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            metronome,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn({
            let (cue, stop) = (cue.clone(), stop.clone());
            move || record_virtual(&cue, &args, "keys", false, rx, stop, sink)
        });
        let played = Instant::now();
        for (at, pitches) in play(&cue) {
            let at = played + at;
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            for p in pitches {
                tx.send((at, vec![0x90, p, 80])).unwrap();
            }
        }
        t.join().unwrap().unwrap();
        let took = played.elapsed();
        assert!(stop.load(Ordering::SeqCst));
        let events = events.lock().unwrap().clone();
        (events, took, cue)
    }

    fn bars(events: &[CaptureEvent]) -> Vec<u32> {
        events
            .iter()
            .filter_map(|e| match e {
                CaptureEvent::Bar { index, .. } => Some(*index),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_bar_marked_goes_back_with_a_replay() {
        // The first bar, a slip on the second's first chord, a pause, then
        // both bars again from the start.
        let (events, _, _) = take_played(false, |cue| {
            let on = |i: usize| (cue.onsets[i].at, cue.onsets[i].pitches.clone());
            let mut played: Vec<_> = (0..4).map(on).collect();
            played.push((cue.onsets[4].at, vec![70]));
            let back = cue.onsets[4].at + Duration::from_millis(800);
            played.extend(cue.onsets.iter().map(|o| (back + o.at, o.pitches.clone())));
            played
        });
        assert_eq!(bars(&events), [0, 1, 0, 1]);
        assert_ends_once(&events);
    }

    #[test]
    fn a_slow_take_ends_after_the_last_bar_at_the_players_speed() {
        let (events, took, cue) = take(false, Some(2.0));
        let end = (cue.length + cue.beat) * 2;
        assert!(
            took >= end - Duration::from_millis(50) && took < end + Duration::from_secs(1),
            "{took:?}, due {end:?}"
        );
        assert_eq!(bars(&events), [0, 1]);
        assert_ends_once(&events);
    }

    #[test]
    fn with_the_metronome_the_bars_keep_the_set_tempo() {
        // Nothing is played: the bars and the end still come on the clock,
        // after the 400 ms before the first beat.
        let (events, took, cue) = take(true, None);
        let end = cue.length + cue.beat + Duration::from_millis(400);
        assert!(
            took >= end - Duration::from_millis(50) && took < end + Duration::from_secs(1),
            "{took:?}, due {end:?}"
        );
        assert_eq!(bars(&events), [0, 1]);
        assert_ends_once(&events);
    }

    #[test]
    fn after_an_eighth_note_pickup_the_take_starts_between_clicks() {
        // 4/4 with an eighth-note pickup: count 1 2 3 4 1 2 3 4, start on
        // the "and" of 4, then click bar 1 from its first beat.
        let xml = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="0" implicit="yes"><attributes><divisions>2</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>B</step><octave>3</octave></pitch><duration>1</duration></note></measure>
<measure number="1"><note><pitch><step>C</step><octave>4</octave></pitch><duration>8</duration></note></measure>
</part></score-partwise>"#;
        let cue = crate::cue::cue(&crate::testutil::loaded(xml, "0-1"), 600.0, 1);
        assert_eq!(cue.count_in_clicks, 8);
        assert_eq!(cue.lead_in, Duration::from_millis(750));
        let (_tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            metronome: true,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        record_virtual(&cue, &args, "keys", false, rx, stop, sink).unwrap();
        let said: Vec<String> = events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                CaptureEvent::Count { n, .. } => Some(format!("c{n}")),
                CaptureEvent::Play { beat } => Some(format!("play{beat:?}")),
                CaptureEvent::Tick { n } => Some(format!("t{n}")),
                _ => None,
            })
            .collect();
        assert_eq!(
            said[..13],
            ["c1", "c2", "c3", "c4", "c1", "c2", "c3", "c4", "playNone", "t1", "t2", "t3", "t4"]
        );
    }

    #[test]
    fn in_wait_mode_the_take_waits_for_each_onset_and_ends_after_the_last() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        // A count-in and the metronome are asked for, and a short silence
        // timeout: wait mode has none of them.
        let cue = crate::cue::cue(&crate::testutil::loaded(&xml, "1-2"), 600.0, 1);
        let (tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            metronome: true,
            silence: 0.1,
            wait: true,
            ..CaptureSettings::default()
        };
        assert_eq!(args.guidance(), store::Guidance::Wait);
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn({
            let (cue, stop) = (cue.clone(), stop.clone());
            move || record_virtual(&cue, &args, "keys", false, rx, stop, sink)
        });
        let key = |p: u8| {
            tx.send((Instant::now(), vec![0x90, p, 80])).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            tx.send((Instant::now(), vec![0x80, p, 0])).unwrap();
        };
        std::thread::sleep(Duration::from_millis(300));
        // A wrong key first, then each onset, slowly, with a pause longer
        // than the silence timeout.
        key(cue.onsets[0].pitches[0] + 1);
        let played = Instant::now();
        for (i, o) in cue.onsets.iter().enumerate() {
            if i == 2 {
                std::thread::sleep(Duration::from_millis(300));
            }
            for &p in &o.pitches {
                key(p);
            }
        }
        let raw = t.join().unwrap().unwrap();
        // The last key let go, the take ends, well before WAIT_RING.
        assert!(played.elapsed() < Duration::from_millis(300) + WAIT_RING);
        assert!(stop.load(Ordering::SeqCst));
        let notes: usize = cue.onsets.iter().map(|o| o.pitches.len()).sum();
        let (heard, _) = raw.notes_and_pedal();
        assert_eq!(heard.len(), notes + 1);
        // The last onset's release is in the take.
        assert!(heard.iter().all(|n| n.off_us.is_some()), "{heard:?}");
        let events = events.lock().unwrap();
        assert!(!events.iter().any(|e| matches!(
            e,
            CaptureEvent::Count { .. } | CaptureEvent::Tick { .. } | CaptureEvent::Play { .. }
        )));
        assert!(events.contains(&CaptureEvent::Ready));
        let first = &cue.onsets[0];
        assert_eq!(
            events
                .iter()
                .find(|e| matches!(e, CaptureEvent::WaitFor { .. })),
            Some(&CaptureEvent::WaitFor {
                index: 0,
                of: cue.onsets.len() as u32,
                bar: 0,
                notes: first.notes.clone(),
                pitches: first.pitches.clone(),
                heard: vec![],
            })
        );
        assert!(events.contains(&CaptureEvent::WrongKey {
            pitch: first.pitches[0] + 1,
            index: 0
        }));
        let expected: Vec<u32> = events
            .iter()
            .filter_map(|e| match e {
                CaptureEvent::WaitFor { index, heard, .. } if heard.is_empty() => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(expected, (0..cue.onsets.len() as u32).collect::<Vec<_>>());
        assert_eq!(bars(&events), [0, 1]);
        assert_eq!(events[events.len() - 2], CaptureEvent::Completed);
        assert_ends_once(&events);
    }

    /// A wait-mode take of `bars` of `xml`, playing each onset's keys and
    /// holding the last; the events, and how long after the last key the
    /// take ended.
    fn wait_take(xml: &str, bars: &str, hands: score::Hands) -> (Vec<CaptureEvent>, Duration) {
        let mut l = crate::testutil::loaded(xml, bars);
        l.segment.hands = hands;
        let cue = crate::cue::cue(&l, 600.0, 0);
        let (tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            wait: true,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn({
            let (cue, stop) = (cue.clone(), stop.clone());
            move || record_virtual(&cue, &args, "keys", false, rx, stop, sink)
        });
        for o in &cue.onsets {
            for &p in &o.pitches {
                tx.send((Instant::now(), vec![0x90, p, 80])).unwrap();
            }
        }
        let last = Instant::now();
        t.join().unwrap().unwrap();
        let events = events.lock().unwrap().clone();
        (events, last.elapsed())
    }

    #[test]
    fn in_wait_mode_a_last_chord_held_rings_before_the_take_ends() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        let (events, took) = wait_take(&xml, "1", score::Hands::Both);
        assert!(
            took >= WAIT_RING && took < WAIT_RING + Duration::from_secs(1),
            "{took:?}"
        );
        assert_eq!(events[events.len() - 2], CaptureEvent::Completed);
        assert_ends_once(&events);
    }

    #[test]
    fn in_wait_mode_a_segment_with_nothing_to_play_ends_at_once() {
        // One treble staff: the left hand has nothing to play.
        let xml = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration></note></measure>
</part></score-partwise>"#;
        let (events, took) = wait_take(xml, "1", score::Hands::Left);
        assert!(took < Duration::from_secs(1), "{took:?}");
        assert!(!events
            .iter()
            .any(|e| matches!(e, CaptureEvent::WaitFor { .. })));
        assert_eq!(events[events.len() - 2], CaptureEvent::Completed);
        assert_ends_once(&events);
    }

    #[test]
    fn in_wait_mode_without_stop_at_end_the_take_goes_on() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/five_finger_c.musicxml"
        ))
        .unwrap();
        let cue = crate::cue::cue(&crate::testutil::loaded(&xml, "1"), 600.0, 0);
        let (tx, rx) = mpsc::channel();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |e| events.lock().unwrap().push(e))
        };
        let args = CaptureSettings {
            click: ClickSound::Off,
            wait: true,
            stop_at_end: false,
            ..CaptureSettings::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let t = std::thread::spawn({
            let (cue, stop) = (cue.clone(), stop.clone());
            move || record_virtual(&cue, &args, "keys", false, rx, stop, sink)
        });
        for o in &cue.onsets {
            for &p in &o.pitches {
                tx.send((Instant::now(), vec![0x90, p, 80])).unwrap();
            }
        }
        let until = Instant::now() + Duration::from_secs(10);
        while !events.lock().unwrap().contains(&CaptureEvent::Completed) {
            assert!(Instant::now() < until, "not completed");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(!stop.load(Ordering::SeqCst));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap().unwrap();
        assert!(!events.lock().unwrap().contains(&CaptureEvent::End));
    }

    #[test]
    fn events_serialise_with_a_tag() {
        let v = serde_json::to_value(CaptureEvent::Count { n: 2, i: 1, of: 3 }).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"event": "count", "n": 2, "i": 1, "of": 3})
        );
        let v = serde_json::to_value(CaptureEvent::Play { beat: Some(1) }).unwrap();
        assert_eq!(v, serde_json::json!({"event": "play", "beat": 1}));
        let s: CaptureSettings = serde_json::from_str(r#"{"click": "drums"}"#).unwrap();
        assert_eq!((s.click, s.silence), (ClickSound::Drums, 4.0));
    }
}
