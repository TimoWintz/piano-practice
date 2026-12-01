//! `piano record`: the cue and count-in from `practice`, printed, with
//! Enter to end the take.

use practice::capture::{CaptureSettings, ClickSound};

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// A short high piano note (any digital piano plays it)
    Piano,
    /// A woodblock on General MIDI channel 10 (if the piano has drum sounds)
    Drums,
    /// No sound: count on screen only
    Off,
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
    pub click: Click,
    /// MIDI output for the clicks (default: the one named like the input),
    /// and with --keyboard for your notes too
    #[arg(long)]
    pub click_port: Option<String>,
}

impl RecordArgs {
    pub fn settings(&self) -> CaptureSettings {
        CaptureSettings {
            port: self.port.clone(),
            seconds: self.seconds,
            silence: self.silence,
            metronome: self.metronome,
            click: match self.click {
                Click::Piano => ClickSound::Piano,
                Click::Drums => ClickSound::Drums,
                Click::Off => ClickSound::Off,
            },
            click_port: self.click_port.clone(),
        }
    }
}

#[cfg(feature = "live")]
pub use capture::record;

#[cfg(feature = "live")]
mod capture {
    use super::RecordArgs;
    use crate::input;
    use anyhow::{bail, Result};
    use midi_io::RawTake;
    use practice::capture::CaptureEvent;
    use practice::cue::Cue;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn print(e: CaptureEvent) {
        match e {
            CaptureEvent::Opened { .. }
            | CaptureEvent::ClickOutput { .. }
            | CaptureEvent::Tick { .. }
            | CaptureEvent::Note { .. } => {}
            CaptureEvent::NoClickOutput { reason } => {
                eprintln!("({reason}: counting on screen only. See `piano ports`.)")
            }
            CaptureEvent::Ready => eprintln!("Play when ready."),
            CaptureEvent::Count { n, i, .. } => {
                eprint!("{}{n} ", if i == 0 { "  " } else { "" });
                let _ = std::io::stderr().flush();
            }
            CaptureEvent::Play => eprintln!(" play!"),
            CaptureEvent::EchoesRemoved { count } => {
                eprintln!("({count} clicks echoed back by the piano were left out of the take.)")
            }
            CaptureEvent::CaptureFailed { reason } => eprintln!("Capture failed: {reason}"),
        }
    }

    pub fn record(cue: &Cue, args: &RecordArgs) -> Result<RawTake> {
        let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin());
        if !interactive && args.seconds.is_none() && args.silence <= 0.0 {
            bail!("stdin is not a terminal, so Enter cannot end the take; pass --seconds or --silence");
        }
        for l in cue.lines() {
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
        let raw = practice::capture::record(cue, &args.settings(), stop, Arc::new(print));
        done.store(true, Ordering::SeqCst);
        let _ = watcher.join();
        raw
    }
}
