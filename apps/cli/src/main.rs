//! `piano`: the milestone 1 command-line loop.
//!
//! Load a MusicXML piece, pick a segment, capture or replay a take, print a
//! report that locates errors by bar, beat and repeat pass, and keep the take
//! and its evaluation in the SQLite event log.

mod corpus;
mod input;
mod labels;
mod pipeline;
mod repertoire;
mod report;
mod synth;
mod validate;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "piano",
    version,
    about = "Piano practice: grade MIDI takes against a score"
)]
struct Cli {
    /// SQLite event log (default: the platform data directory, or $PIANO_DB)
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Import a MusicXML (.musicxml, .xml or .mxl) score
    Import { file: PathBuf },
    /// Show a score's bars, repeat order and unsupported notation
    Bars {
        /// A MusicXML file or a stored revision prefix
        score: String,
    },
    /// Define and list segments
    #[command(subcommand)]
    Segment(SegmentCmd),
    /// Pieces that come with the app, with segments already defined
    #[command(subcommand)]
    Repertoire(RepertoireCmd),
    /// List MIDI input ports
    Ports,
    /// Capture a take from the piano, save it and print the report
    Record {
        segment: i64,
        /// Port index or part of its name
        #[arg(long)]
        port: Option<String>,
        /// Stop after this many seconds
        #[arg(long)]
        seconds: Option<f64>,
        /// Stop after this many seconds without input, once playing started
        #[arg(long, default_value_t = 4.0)]
        silence: f64,
        #[command(flatten)]
        opts: TakeOpts,
    },
    /// Save a take from a file through the same pipeline and print the report
    Grade {
        segment: i64,
        take: PathBuf,
        #[command(flatten)]
        opts: TakeOpts,
    },
    /// Evaluate a take file against a score without saving anything
    Check {
        score: PathBuf,
        /// Bars, e.g. `5-8`, `1.2-4.2` (bar.pass) or `all`
        bars: String,
        take: PathBuf,
        /// Target tempo in quarter notes per minute (default: the score's)
        #[arg(long)]
        tempo: Option<f64>,
        #[arg(long)]
        thresholds: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Re-evaluate a saved take and compare with its stored evaluation
    Replay {
        take: i64,
        /// Store the new evaluation if it differs (after a scoring change)
        #[arg(long)]
        append: bool,
        #[arg(long)]
        json: bool,
    },
    /// Print the stored report of a take
    Show {
        take: i64,
        #[arg(long)]
        json: bool,
    },
    /// List saved takes
    Takes {
        #[arg(long)]
        segment: Option<i64>,
    },
    /// Write a saved take to a take file
    Export { take: i64, out: PathBuf },
    /// Make a synthetic take of a segment, for the test corpus
    Synth(synth::SynthArgs),
    /// Run the controlled replay corpus and check every annotation
    Corpus {
        /// Corpus directory (with cases/*.json)
        #[arg(default_value = "corpus")]
        dir: PathBuf,
    },
    /// Run every milestone 1 check: corpus, replay of stored takes, and
    /// agreement with your labelled takes
    Validate(validate::ValidateArgs),
}

#[derive(Subcommand)]
enum RepertoireCmd {
    /// List the pieces
    List,
    /// Add pieces and their segments: `piano repertoire add bach-anh114`
    Add {
        ids: Vec<String>,
        /// Add every piece
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum SegmentCmd {
    /// Define a segment: `piano segment add score.musicxml 5-8`
    Add {
        /// A MusicXML file or a stored revision prefix
        score: String,
        /// Bars, e.g. `5-8`, `1.2-4.2` (bar.pass), `u3-u6` (unfolded) or `all`
        bars: String,
        #[arg(long)]
        name: Option<String>,
        /// Target tempo in quarter notes per minute (default: the score's, else 80)
        #[arg(long)]
        tempo: Option<f64>,
        /// Define it even if it contains notation the evaluator does not handle
        #[arg(long)]
        allow_unsupported: bool,
    },
    /// List segments
    List,
}

#[derive(clap::Args)]
pub struct TakeOpts {
    /// Mark this take as a cold review attempt
    #[arg(long)]
    cold: bool,
    /// Target tempo for this take (default: the segment's)
    #[arg(long)]
    tempo: Option<f64>,
    /// Grading thresholds as JSON (default: built in)
    #[arg(long)]
    thresholds: Option<PathBuf>,
    /// Before the report, give your own grade and the slips you noticed, to
    /// validate the evaluator (see `piano validate`)
    #[arg(long)]
    label: bool,
    #[arg(long)]
    json: bool,
}

fn db_path(cli: &Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = cli {
        return Ok(p.clone());
    }
    if let Ok(p) = std::env::var("PIANO_DB") {
        return Ok(PathBuf::from(p));
    }
    let dir = dirs::data_dir().context("no data directory on this platform; pass --db")?;
    Ok(dir.join("piano-practice").join("piano.sqlite3"))
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let open = || -> Result<store::Store> { store::Store::open(&db_path(&cli.db)?) };
    match cli.command {
        Command::Import { ref file } => pipeline::import(&open()?, file),
        Command::Bars { ref score } => pipeline::bars(&open()?, score),
        Command::Segment(SegmentCmd::Add {
            ref score,
            ref bars,
            ref name,
            tempo,
            allow_unsupported,
        }) => pipeline::segment_add(
            &open()?,
            score,
            bars,
            name.as_deref(),
            tempo,
            allow_unsupported,
        ),
        Command::Segment(SegmentCmd::List) => pipeline::segment_list(&open()?),
        Command::Repertoire(RepertoireCmd::List) => repertoire::list(&open()?),
        Command::Repertoire(RepertoireCmd::Add { ref ids, all }) => {
            repertoire::add(&open()?, ids, all)
        }
        Command::Ports => ports(),
        Command::Record {
            segment,
            ref port,
            seconds,
            silence,
            ref opts,
        } => {
            let mut st = open()?;
            // Check the tempo before playing, not after.
            pipeline::valid_tempo(opts.tempo.unwrap_or(st.segment(segment)?.target_bpm))?;
            let raw = record(&st, segment, port.clone(), seconds, silence)?;
            pipeline::save_and_report(&mut st, segment, raw, "live", opts)
        }
        Command::Grade {
            segment,
            ref take,
            ref opts,
        } => {
            let raw = midi_io::RawTake::load(take)?;
            pipeline::save_and_report(
                &mut open()?,
                segment,
                raw,
                &take.display().to_string(),
                opts,
            )
        }
        Command::Check {
            ref score,
            ref bars,
            ref take,
            tempo,
            ref thresholds,
            json,
        } => pipeline::check(score, bars, take, tempo, thresholds.as_deref(), json),
        Command::Replay { take, append, json } => {
            let same = pipeline::replay(&open()?, take, append, json)?;
            if !same && !append {
                std::process::exit(2);
            }
            Ok(())
        }
        Command::Show { take, json } => pipeline::show(&open()?, take, json),
        Command::Takes { segment } => pipeline::takes(&open()?, segment),
        Command::Export { take, ref out } => {
            let (_, raw) = open()?.take(take)?;
            std::fs::write(out, raw.to_json())?;
            println!("wrote take {take} to {}", out.display());
            Ok(())
        }
        Command::Synth(ref args) => synth::run(args),
        Command::Corpus { ref dir } => {
            if !corpus::run(dir, false)?.failed.is_empty() {
                std::process::exit(1);
            }
            Ok(())
        }
        Command::Validate(ref args) => {
            if !validate::run(&open()?, args)? {
                std::process::exit(1);
            }
            Ok(())
        }
    }
}

#[cfg(feature = "live")]
fn ports() -> Result<()> {
    let names = midi_io::live::list_inputs()?;
    if names.is_empty() {
        println!("No MIDI inputs found. Connect the piano over USB and try again.");
    }
    for (i, n) in names.iter().enumerate() {
        println!("{i}: {n}");
    }
    Ok(())
}

#[cfg(not(feature = "live"))]
fn ports() -> Result<()> {
    anyhow::bail!("this build has no live MIDI support (built without the `live` feature)")
}

#[cfg(feature = "live")]
fn record(
    st: &store::Store,
    segment: i64,
    port: Option<String>,
    seconds: Option<f64>,
    silence: f64,
) -> Result<midi_io::RawTake> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let seg = st.segment(segment)?;
    let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin());
    if !interactive && seconds.is_none() && silence <= 0.0 {
        anyhow::bail!(
            "stdin is not a terminal, so Enter cannot end the take; pass --seconds or --silence"
        );
    }
    eprintln!(
        "Recording segment {} \"{}\" ({}). Play when ready; press Enter to finish{}.",
        seg.id,
        seg.name,
        seg.spec,
        if silence > 0.0 {
            format!(" (or stop playing for {silence} s)")
        } else {
            String::new()
        }
    );
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    // Only an entered line ends the take. At end of input (stdin closed or
    // not a terminal) keep recording until --seconds or the silence timeout.
    // The watcher gives up stdin when the take ends, for `--label`.
    let watcher = {
        let (stop, done) = (stop.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                match input::line_within(std::time::Duration::from_millis(100)) {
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
    let raw = midi_io::live::capture(&midi_io::live::CaptureOptions {
        port,
        max_seconds: seconds,
        stop_after_silence: (silence > 0.0).then_some(silence),
        stop,
    });
    done.store(true, Ordering::SeqCst);
    let _ = watcher.join();
    let raw = raw?;
    if let Some(f) = &raw.capture_failure {
        eprintln!("Capture failed: {}", f.reason);
    }
    Ok(raw)
}

#[cfg(not(feature = "live"))]
fn record(
    _: &store::Store,
    _: i64,
    _: Option<String>,
    _: Option<f64>,
    _: f64,
) -> Result<midi_io::RawTake> {
    anyhow::bail!("this build has no live MIDI support (built without the `live` feature)")
}
