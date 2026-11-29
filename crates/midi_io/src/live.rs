//! Live capture from a MIDI input port with `midir`.
//!
//! Message times come from the callback's timestamps, not the system clock.
//! The system clock is read once, at the first message, to place the
//! callback's time base relative to the start of the take; every interval
//! between messages is the driver's.

use crate::{CaptureFailure, RawTake, TimedMessage};
use anyhow::{anyhow, bail, Result};
use midir::{Ignore, MidiInput};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CLIENT: &str = "piano-practice";

pub fn list_inputs() -> Result<Vec<String>> {
    let input = MidiInput::new(CLIENT)?;
    let names = input
        .ports()
        .iter()
        .map(|p| input.port_name(p).unwrap_or_else(|_| "<unnamed>".into()))
        .collect();
    Ok(names)
}

pub struct CaptureOptions {
    /// Port index or a case-insensitive part of its name; `None` picks the
    /// only port, or fails if there are several.
    pub port: Option<String>,
    pub max_seconds: Option<f64>,
    /// End the take after this many seconds without input, once playing started.
    pub stop_after_silence: Option<f64>,
    /// Set by the caller (for example when Enter is pressed) to end the take.
    pub stop: Arc<AtomicBool>,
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
    let shared = Arc::new(Mutex::new(Shared {
        start: Instant::now(),
        offset_us: None,
        messages: Vec::new(),
        last_input: None,
    }));
    let cb_shared = shared.clone();
    let conn = input
        .connect(
            &ports[idx],
            "piano-practice-input",
            move |stamp, message, _| {
                let now = Instant::now();
                let mut s = cb_shared.lock().unwrap();
                let elapsed = now.duration_since(s.start).as_micros() as i128;
                let offset = *s.offset_us.get_or_insert(stamp as i128 - elapsed);
                let t_us = (stamp as i128 - offset).max(0) as u64;
                s.messages.push(TimedMessage {
                    t_us,
                    bytes: message.to_vec(),
                });
                s.last_input = Some(now);
            },
            (),
        )
        .map_err(|e| anyhow!("could not open MIDI input {port_name:?}: {e}"))?;
    {
        // Count the take from the moment the port is open.
        let mut s = shared.lock().unwrap();
        s.start = Instant::now();
    }

    let start = shared.lock().unwrap().start;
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
            if let Some(last) = shared.lock().unwrap().last_input {
                if now.duration_since(last).as_secs_f64() >= silence {
                    break;
                }
            }
        }
        if now.duration_since(last_port_check) >= Duration::from_millis(500) {
            last_port_check = now;
            if !port_present(&port_name) {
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
    let s = shared.lock().unwrap();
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

fn port_present(name: &str) -> bool {
    match MidiInput::new(CLIENT) {
        Ok(input) => input
            .ports()
            .iter()
            .any(|p| input.port_name(p).is_ok_and(|n| n == name)),
        // If we cannot even query, do not invent a disconnect.
        Err(_) => true,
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
