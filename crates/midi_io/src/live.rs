//! Live capture from a MIDI input port with `midir`.
//!
//! Message times come from the callback's timestamps, not the system clock.
//! The system clock is read once, at the first message, to place the
//! callback's time base relative to the start of the take; every interval
//! between messages is the driver's.

use crate::{CaptureFailure, RawTake, TimedMessage};
use anyhow::{anyhow, bail, Result};
use midir::{Ignore, MidiInput, MidiOutput, MidiOutputConnection};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const CLIENT: &str = "piano-practice";
/// The client that watches for the input being unplugged during a take.
const WATCH_CLIENT: &str = "piano-practice-watch";

pub fn list_inputs() -> Result<Vec<String>> {
    let input = MidiInput::new(CLIENT)?;
    let names = input
        .ports()
        .iter()
        .map(|p| input.port_name(p).unwrap_or_else(|_| "<unnamed>".into()))
        .collect();
    Ok(names)
}

/// Called from the MIDI thread with every message as it arrives.
pub type OnMessage = Arc<dyn Fn(&[u8]) + Send + Sync>;

pub struct CaptureOptions {
    /// Port index or a case-insensitive part of its name; `None` picks the
    /// only port, or fails if there are several.
    pub port: Option<String>,
    pub max_seconds: Option<f64>,
    /// End the take after this many seconds without input, once playing started.
    pub stop_after_silence: Option<f64>,
    /// Set by the caller (for example when Enter is pressed) to end the take.
    pub stop: Arc<AtomicBool>,
    /// Told the take's start and the input port's name once the port is
    /// open, so a count-in can begin while notes are already recorded.
    pub started: Option<std::sync::mpsc::Sender<(Instant, String)>>,
    /// Told of every message as it arrives, for a live display.
    pub on_message: Option<OnMessage>,
}

struct Shared {
    start: Instant,
    offset_us: Option<i128>,
    messages: Vec<TimedMessage>,
    last_input: Option<Instant>,
}

pub fn capture(opts: &CaptureOptions) -> Result<RawTake> {
    let mut input = MidiInput::new(CLIENT)?;
    // Keep sysex, drop clock and active sensing.
    input.ignore(Ignore::TimeAndActiveSense);
    let ports = input.ports();
    if ports.is_empty() {
        bail!("no MIDI input ports found; is the piano connected over USB?");
    }
    let names: Vec<String> = ports
        .iter()
        .map(|p| input.port_name(p).unwrap_or_default())
        .collect();
    let idx = match &opts.port {
        None if ports.len() == 1 => 0,
        None => bail!(
            "several MIDI inputs found; choose one with --port:\n  {}",
            numbered(&names)
        ),
        Some(sel) => match sel.parse::<usize>() {
            Ok(i) if i < ports.len() => i,
            _ => names
                .iter()
                .position(|n| n.to_lowercase().contains(&sel.to_lowercase()))
                .ok_or_else(|| anyhow!("no MIDI input matches {sel:?}:\n  {}", numbered(&names)))?,
        },
    };
    let port_name = names[idx].clone();
    let start = Instant::now();
    let shared = Arc::new(Mutex::new(Shared {
        start,
        offset_us: None,
        messages: Vec::new(),
        last_input: None,
    }));
    let cb_shared = shared.clone();
    let on_message = opts.on_message.clone();
    let conn = input
        .connect(
            &ports[idx],
            "piano-practice-input",
            move |stamp, message, _| {
                let now = Instant::now();
                let mut s = cb_shared.lock().unwrap_or_else(PoisonError::into_inner);
                let elapsed = now.saturating_duration_since(s.start).as_micros() as i128;
                let offset = *s.offset_us.get_or_insert(stamp as i128 - elapsed);
                let t_us = (stamp as i128 - offset).max(0) as u64;
                s.messages.push(TimedMessage {
                    t_us,
                    bytes: message.to_vec(),
                });
                s.last_input = Some(now);
                drop(s);
                // A panic must not unwind into the MIDI backend; the message
                // is recorded all the same.
                if let Some(f) = &on_message {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(message)));
                }
            },
            (),
        )
        .map_err(|e| anyhow!("could not open MIDI input {port_name:?}: {e}"))?;

    if let Some(tx) = &opts.started {
        let _ = tx.send((start, port_name.clone()));
    }
    let watch = PortWatch::new(&port_name);
    let mut failure = None;
    let mut last_port_check = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(20));
        let now = Instant::now();
        if opts.stop.load(Ordering::SeqCst) {
            break;
        }
        if let Some(max) = opts.max_seconds {
            if now.duration_since(start).as_secs_f64() >= max {
                break;
            }
        }
        if let Some(silence) = opts.stop_after_silence {
            if let Some(last) = shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .last_input
            {
                if now.duration_since(last).as_secs_f64() >= silence {
                    break;
                }
            }
        }
        if now.duration_since(last_port_check) >= Duration::from_millis(500) {
            last_port_check = now;
            if !watch.present() {
                failure = Some(CaptureFailure {
                    at_us: now.duration_since(start).as_micros() as u64,
                    reason: format!("MIDI input {port_name:?} disconnected"),
                });
                break;
            }
        }
    }
    let end_us = Instant::now().duration_since(start).as_micros() as u64;
    conn.close();
    let s = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let mut messages = s.messages.clone();
    messages.sort_by_key(|m| m.t_us);
    let last = messages.last().map_or(0, |m| m.t_us);
    Ok(RawTake {
        device: Some(port_name),
        messages,
        end_us: end_us.max(last),
        capture_failure: failure,
    })
}

pub fn list_outputs() -> Result<Vec<String>> {
    let output = MidiOutput::new(CLIENT)?;
    let names = output
        .ports()
        .iter()
        .map(|p| output.port_name(p).unwrap_or_else(|_| "<unnamed>".into()))
        .collect();
    Ok(names)
}

/// A MIDI output, for clicks sent to the piano.
pub struct Output {
    conn: MidiOutputConnection,
    pub name: String,
}

impl Output {
    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.conn
            .send(bytes)
            .map_err(|e| anyhow!("sending to {:?}: {e}", self.name))
    }
}

/// Open an output: the one `selector` names (index or part of the name),
/// else the one named like the input `like`, else the only real one.
/// `None` when no output fits.
pub fn open_output(selector: Option<&str>, like: Option<&str>) -> Result<Option<Output>> {
    let output = MidiOutput::new(CLIENT)?;
    let ports = output.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|p| output.port_name(p).unwrap_or_default())
        .collect();
    let real = |n: &String| !n.to_lowercase().contains("through");
    let idx = match selector {
        Some(sel) => match sel.parse::<usize>() {
            Ok(i) if i < ports.len() => Some(i),
            _ => names
                .iter()
                .position(|n| n.to_lowercase().contains(&sel.to_lowercase())),
        },
        None => like
            .and_then(|l| {
                let stem = |s: &str| {
                    s.split([':', '('])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_lowercase()
                };
                names
                    .iter()
                    .position(|n| n == l)
                    .or_else(|| names.iter().position(|n| real(n) && stem(n) == stem(l)))
            })
            .or_else(|| {
                let candidates: Vec<usize> =
                    (0..names.len()).filter(|&i| real(&names[i])).collect();
                (candidates.len() == 1).then(|| candidates[0])
            }),
    };
    let Some(i) = idx else { return Ok(None) };
    let name = names[i].clone();
    let conn = output
        .connect(&ports[i], "piano-practice-output")
        .map_err(|e| anyhow!("could not open MIDI output {name:?}: {e}"))?;
    Ok(Some(Output { conn, name }))
}

/// Tells whether the input being recorded is still there. It keeps one
/// client, made when the take starts, and only lists its ports when asked:
/// opening and closing an OS MIDI client twice a second during a take can
/// make some drivers stall or add jitter. ALSA and WinMM list the ports
/// afresh each time. CoreMIDI may refresh its list only on a run loop, so a
/// program without one (the CLI) may not see an unplug, as before.
struct PortWatch {
    input: Option<MidiInput>,
    name: String,
}

impl PortWatch {
    fn new(name: &str) -> PortWatch {
        PortWatch {
            input: MidiInput::new(WATCH_CLIENT).ok(),
            name: name.to_string(),
        }
    }

    fn present(&self) -> bool {
        match &self.input {
            Some(input) => input
                .ports()
                .iter()
                .any(|p| input.port_name(p).is_ok_and(|n| n == self.name)),
            // If we cannot even query, do not invent a disconnect.
            None => true,
        }
    }
}

fn numbered(names: &[String]) -> String {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{i}: {n}"))
        .collect::<Vec<_>>()
        .join("\n  ")
}
