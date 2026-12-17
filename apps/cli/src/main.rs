//! `piano`: the milestone 1 command-line loop.
//!
//! Load a MusicXML piece, pick a segment, capture or replay a take, print a
//! report that locates errors by bar, beat and repeat pass, and keep the take
//! and its evaluation in the SQLite event log. From milestone 2, inspect
//! Auto schedule: `piano status`, `piano plan` and `piano piece status`.

mod auto;
mod corpus;
mod grade_rules;
mod input;
mod keyboard;
mod live;
mod pipeline;
mod repertoire;
mod sweep;
mod synth;
mod validate;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use practice::profiles;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "piano",
    version,
    about = "Piano practice: grade MIDI takes against a score"
)]
struct Cli {
    /// SQLite event log (default: the profile's, or $PIANO_DB)
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    /// Whose pieces, segments and takes: a profile's name (default: the
    /// first profile, or $PIANO_PROFILE). See `piano profile list`
    #[arg(long, global = true, conflicts_with = "db")]
    profile: Option<String>,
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
    /// List MIDI input and output ports
    Ports,
    /// Capture a take from the piano after a count-in, save it and print the report
    Record {
        segment: i64,
        #[command(flatten)]
        rec: live::RecordArgs,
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
        /// The hands the segment asks for: both, right or left
        #[arg(long, default_value = "both")]
        hands: score::Hands,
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
    /// Grade random slips injected into every repertoire segment, under
    /// steady and human timing, and measure what is found
    Sweep(sweep::SweepArgs),
    /// Run every milestone 1 check: corpus, replay of stored takes, and
    /// agreement with your labelled takes
    Validate(validate::ValidateArgs),
    /// Players on this computer, each with the pieces and segments they
    /// added and their own takes
    #[command(subcommand)]
    Profile(ProfileCmd),
    /// Auto schedule: repertoire health, minutes this week, the pieces it
    /// practises and where each item stands
    Status {
        /// The items of paused pieces too
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// What an Auto-schedule session would pick next, and why, without
    /// playing anything
    Plan {
        /// The session's time budget
        #[arg(long, default_value_t = 15.0)]
        minutes: f64,
        #[arg(long)]
        json: bool,
    },
    /// Pieces of the library
    #[command(subcommand)]
    Piece(PieceCmd),
}

#[derive(Subcommand)]
enum PieceCmd {
    /// Show or set whether Auto schedule practises a piece:
    /// `piano piece status schumann-op68-18 active`
    Status {
        /// A repertoire id, or the start of a score revision
        piece: String,
        /// active (new segments and reviews), maintaining (reviews only) or
        /// paused (Free play only)
        status: Option<store::PieceStatus>,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// List the profiles; `*` marks the one used
    List,
    /// Make a profile with nothing added yet: `piano profile add Anna`
    Add { name: String },
    /// Give a profile another name: `piano profile rename Default Tim`
    Rename { name: String, new_name: String },
}

#[derive(Subcommand)]
enum RepertoireCmd {
    /// List the pieces: `piano repertoire list --level 2 --tag folk-song`
    List {
        #[command(flatten)]
        filter: repertoire::Filter,
        /// Only pieces already added
        #[arg(long, conflicts_with = "new")]
        added: bool,
        /// Only pieces not added yet
        #[arg(long)]
        new: bool,
        /// Order: level (the default), library, title, composer, tempo or bars
        #[arg(long, default_value = "level")]
        sort: String,
        /// Print JSON, with every field of the library and the facts read
        /// from each score
        #[arg(long)]
        json: bool,
    },
    /// List the tags, with how many pieces carry each
    Tags,
    /// Show a piece before adding it: its facts and the segments adding it
    /// defines
    Show {
        id: String,
        /// Write the piece's MusicXML here, to open in a notation program
        /// (`-` for standard output)
        #[arg(long, value_name = "PATH")]
        musicxml: Option<PathBuf>,
    },
    /// Add pieces and their segments: `piano repertoire add schumann-op68-1`,
    /// or `piano repertoire add --all --level 1`
    Add {
        ids: Vec<String>,
        /// Add every piece, or every piece the filters match
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        filter: repertoire::Filter,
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
    /// List segments, with their hand and tempo variants
    List {
        /// Archived segments too
        #[arg(long)]
        all: bool,
    },
    /// Give a segment another name; its variants follow
    Rename { id: i64, name: String },
    /// Set a segment's target tempo, in quarter notes per minute; its
    /// variants keep their share of it
    Tempo { id: i64, bpm: f64 },
    /// Stop offering a segment (and its variants), keeping its takes
    Archive { id: i64 },
    /// Offer an archived segment again
    Restore { id: i64 },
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

/// The log to use: `--db`, else `--profile`'s, else `$PIANO_DB`, else
/// `$PIANO_PROFILE`'s, else the first profile's.
fn db_path(db: &Option<PathBuf>, profile: &Option<String>) -> Result<PathBuf> {
    if let Some(p) = db {
        return Ok(p.clone());
    }
    if let Some(name) = profile {
        return Ok(profiles::find(&profiles::data_dir()?, name)?.path);
    }
    if let Some(p) = std::env::var_os("PIANO_DB").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    let dir = profiles::data_dir().context("pass --db")?;
    match std::env::var("PIANO_PROFILE") {
        Ok(name) if !name.trim().is_empty() => Ok(profiles::find(&dir, &name)?.path),
        _ => Ok(profiles::get(&dir, profiles::DEFAULT_ID)?.path),
    }
}

fn profile_cmd(cmd: &ProfileCmd, db: &Option<PathBuf>, profile: &Option<String>) -> Result<()> {
    let dir = profiles::data_dir()?;
    match cmd {
        ProfileCmd::List => {
            let used = db_path(db, profile)?;
            let all = profiles::list(&dir)?;
            for p in &all {
                let mark = if used == p.path { "*" } else { " " };
                println!("{mark} {}  ({})", p.name, p.path.display());
            }
            if !all.iter().any(|p| p.path == used) {
                println!("* {} (from --db or PIANO_DB)", used.display());
            }
        }
        ProfileCmd::Add { name } => {
            let p = profiles::create(&dir, name)?;
            println!("Profile {:?} made, with nothing added yet.", p.name);
            println!("Use it with --profile {:?}, or PIANO_PROFILE.", p.name);
        }
        ProfileCmd::Rename { name, new_name } => {
            let old = profiles::find(&dir, name)?;
            let p = profiles::rename(&dir, &old.id, new_name)?;
            println!("Profile {:?} is now called {:?}.", old.name, p.name);
        }
    }
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let open = || -> Result<store::Store> {
        let st = store::Store::open(&db_path(&cli.db, &cli.profile)?)?;
        // Whole pieces added before chains existed get their phrases as
        // prerequisites; no score is read.
        practice::repertoire::ensure_chains(&st)?;
        Ok(st)
    };
    match cli.command {
        Command::Profile(ref cmd) => profile_cmd(cmd, &cli.db, &cli.profile),
        Command::Status { all, json } => auto::status(&open()?, all, json),
        Command::Plan { minutes, json } => auto::plan(&open()?, minutes, json),
        Command::Piece(PieceCmd::Status { ref piece, status }) => {
            auto::piece_status(&open()?, piece, status)
        }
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
        Command::Segment(SegmentCmd::List { all }) => pipeline::segment_list(&open()?, all),
        Command::Segment(SegmentCmd::Rename { id, ref name }) => {
            pipeline::segment_set(&open()?, id, store::Setting::Name(name.clone()))
        }
        Command::Segment(SegmentCmd::Tempo { id, bpm }) => {
            pipeline::segment_set(&open()?, id, store::Setting::TargetBpm(bpm))
        }
        Command::Segment(SegmentCmd::Archive { id }) => {
            pipeline::segment_set(&open()?, id, store::Setting::Archived(true))
        }
        Command::Segment(SegmentCmd::Restore { id }) => {
            pipeline::segment_set(&open()?, id, store::Setting::Archived(false))
        }
        Command::Repertoire(RepertoireCmd::List {
            ref filter,
            added,
            new,
            ref sort,
            json,
        }) => repertoire::list(
            &open()?,
            filter,
            (added || new).then_some(added),
            sort,
            json,
        ),
        Command::Repertoire(RepertoireCmd::Tags) => repertoire::tags(),
        Command::Repertoire(RepertoireCmd::Show {
            ref id,
            ref musicxml,
        }) => repertoire::show(&open()?, id, musicxml.as_deref()),
        Command::Repertoire(RepertoireCmd::Add {
            ref ids,
            all,
            ref filter,
        }) => repertoire::add(&open()?, ids, all, filter),
        Command::Ports => ports(),
        Command::Record {
            segment,
            ref rec,
            ref opts,
        } => {
            let mut st = open()?;
            let l = pipeline::load_segment(&st, segment)?;
            // Check the tempo before playing, not after.
            let target = pipeline::valid_tempo(opts.tempo.unwrap_or(l.row.target_bpm))?;
            let cue = practice::cue::cue(&l, target, rec.count_in());
            let (raw, source) = if rec.keyboard {
                (keyboard::record(&cue, rec)?, "keyboard")
            } else {
                (record(&cue, rec)?, "live")
            };
            let guidance = rec.settings().guidance();
            pipeline::save_and_report(&mut st, segment, raw, source, guidance, opts)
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
                store::Guidance::None,
                opts,
            )
        }
        Command::Check {
            ref score,
            ref bars,
            ref take,
            tempo,
            hands,
            ref thresholds,
            json,
        } => pipeline::check(score, bars, hands, take, tempo, thresholds.as_deref(), json),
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
        Command::Sweep(ref args) => {
            if !sweep::run(args)? {
                std::process::exit(1);
            }
            Ok(())
        }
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
    } else {
        println!("Inputs (--port):");
    }
    for (i, n) in names.iter().enumerate() {
        println!("  {i}: {n}");
    }
    let outs = midi_io::live::list_outputs()?;
    if !outs.is_empty() {
        println!("Outputs, for the count-in clicks (--click-port):");
    }
    for (i, n) in outs.iter().enumerate() {
        println!("  {i}: {n}");
    }
    Ok(())
}

#[cfg(not(feature = "live"))]
fn ports() -> Result<()> {
    anyhow::bail!("this build has no live MIDI support (built without the `live` feature)")
}

#[cfg(feature = "live")]
fn record(cue: &practice::cue::Cue, args: &live::RecordArgs) -> Result<midi_io::RawTake> {
    live::record(cue, args)
}

#[cfg(not(feature = "live"))]
fn record(_: &practice::cue::Cue, _: &live::RecordArgs) -> Result<midi_io::RawTake> {
    anyhow::bail!("this build has no live MIDI support (built without the `live` feature); `--keyboard` still works")
}
