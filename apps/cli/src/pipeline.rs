//! The commands behind the CLI. The shared pipeline (evaluation, saving,
//! replay) lives in the `practice` crate; this module prints.

pub use practice::pipeline::*;

use crate::TakeOpts;
use anyhow::{anyhow, bail, Context, Result};
use midi_io::RawTake;
use practice::report::{self, ReportContext};
use score::{load_file, Score, Segment, Q};
use std::path::Path;
use store::{NewSegment, Setting, SettingSource, Store};

pub fn import(st: &Store, file: &Path) -> Result<()> {
    let (score, xml) = load_file(file)?;
    let name = file.file_name().map(|n| n.to_string_lossy().to_string());
    let new = st.put_score(&score.revision, &score.title, name.as_deref(), &xml, &now())?;
    st.put_piece(&score.revision, &now())?;
    println!(
        "{} \"{}\"",
        if new { "Imported" } else { "Already imported" },
        score.title
    );
    println!("  revision {}", &score.revision[..12]);
    println!(
        "  {} bars, {} when repeats are unfolded; {} notes",
        score.measures.len(),
        score.unfolded.len(),
        score
            .played_notes()
            .filter(|n| !score.continues_tie(n.id))
            .count()
    );
    match score.tempo_bpm {
        Some(t) if score.tempos.len() > 1 => println!(
            "  tempo {t} bpm (quarter notes), with {} later marking{}; a segment's target is the tempo where it starts",
            score.tempos.len() - 1,
            if score.tempos.len() == 2 { "" } else { "s" }
        ),
        Some(t) => println!("  tempo {t} bpm (quarter notes)"),
        None => println!("  no tempo marking; segments default to {DEFAULT_BPM} bpm"),
    }
    if score.parts.iter().any(|p| p.accompaniment) {
        let name = |i: usize, p: &score::PartInfo| {
            if p.name.is_empty() {
                format!("part {}", i + 1)
            } else {
                p.name.clone()
            }
        };
        let (played, other): (Vec<_>, Vec<_>) = score
            .parts
            .iter()
            .enumerate()
            .partition(|(_, p)| !p.accompaniment);
        println!(
            "  you play {}; accompaniment, not expected: {}",
            played
                .iter()
                .map(|(i, p)| name(*i, p))
                .collect::<Vec<_>>()
                .join(", "),
            other
                .iter()
                .map(|(i, p)| name(*i, p))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    print_unsupported(&score, &score.unsupported);
    Ok(())
}

fn print_unsupported(score: &Score, list: &[score::Unsupported]) {
    if list.is_empty() {
        return;
    }
    println!("  Not handled by the evaluator yet:");
    for u in list {
        match u.measure {
            Some(m) => println!("    bar {}: {}", score.measure_label(m), u.what),
            None => println!("    whole score: {}", u.what),
        }
    }
}

pub fn bars(st: &Store, arg: &str) -> Result<()> {
    let score = resolve_score(st, arg)?;
    println!("\"{}\" revision {}", score.title, &score.revision[..12]);
    println!(
        "{:>8}  {:>5}  {:>4}  {:>5}  {:>3}  {:>3}",
        "unfolded", "bar", "pass", "time", "RH", "LH"
    );
    for u in &score.unfolded {
        let m = &score.measures[u.measure];
        let count = |h| {
            score
                .played_notes()
                .filter(|n| {
                    n.measure == u.measure
                        && n.hand == h
                        && score
                            .tied_from(score::OccurrenceId {
                                note: n.id,
                                pass: u.pass,
                            })
                            .is_none()
                })
                .count()
        };
        println!(
            "{:>8}  {:>5}  {:>4}  {:>5}  {:>3}  {:>3}",
            format!("u{}", u.index + 1),
            m.number,
            u.pass,
            format!("{}/{}", m.time.beats, m.time.beat_type),
            count(score::Hand::Right),
            count(score::Hand::Left)
        );
    }
    print_unsupported(&score, &score.unsupported);
    Ok(())
}

pub fn segment_add(
    st: &Store,
    score_arg: &str,
    bars: &str,
    name: Option<&str>,
    tempo: Option<f64>,
    allow_unsupported: bool,
) -> Result<()> {
    let score = resolve_score(st, score_arg)?;
    let seg = Segment::resolve(&score, bars)?;
    let unsupported = seg.unsupported(&score);
    if !unsupported.is_empty() {
        print_unsupported(&score, &unsupported);
        if !allow_unsupported {
            bail!("the segment contains notation the evaluator does not handle; pass --allow-unsupported to define it anyway");
        }
    }
    let n = seg.expected_notes(&score).len();
    if n == 0 {
        bail!("bars {bars} contain no notes to play");
    }
    // A tempo marking inside the piece sets the segments that start after it.
    let target = valid_tempo(
        tempo
            .or(score.tempo_at(seg.start, Q::from_integer(0)))
            .unwrap_or(DEFAULT_BPM),
    )?;
    let default_name = format!("{} {}", score.title, bars);
    st.put_piece(&score.revision, &now())?;
    let (mut row, new) = st.put_segment(
        &NewSegment {
            item_type: store::ItemType::Segment,
            parent_id: None,
            score_revision: &score.revision,
            name: name.unwrap_or(&default_name),
            spec: bars,
            unfolded_start: seg.start,
            unfolded_end: seg.end,
            target_bpm: target,
            hands: score::Hands::Both,
            tempo_percent: 100,
            parser_version: score.parser_version,
            unfolded_bars: Some(&seg.bars_key(&score)),
        },
        &now(),
    )?;
    if !new {
        // A segment is identified by its bars: defining them again brings
        // it back if it was archived and takes the name and tempo given.
        let mut changes = Vec::new();
        if row.archived {
            changes.push(Setting::Archived(false));
        }
        if let Some(n) = name.filter(|n| *n != row.name) {
            changes.push(Setting::Name(n.to_string()));
        }
        if let Some(t) = tempo.filter(|t| *t != row.target_bpm) {
            changes.push(Setting::TargetBpm(t));
        }
        for c in &changes {
            st.set_item(row.id, c, SettingSource::Player, &now())?;
        }
        if !changes.is_empty() {
            row = st.segment(row.id)?;
        }
    }
    println!(
        "{} segment {}: \"{}\" ({}, {n} notes), target {} bpm",
        if new { "Defined" } else { "Already defined:" },
        row.id,
        row.name,
        seg.describe(&score),
        row.target_bpm
    );
    let variants = practice::variants::define_variants(st, &score, &row)?;
    if let (Some(a), Some(b)) = (variants.first(), variants.last()) {
        println!(
            "  with {} hand and tempo variants: segments {}–{}",
            variants.len(),
            a.id,
            b.id
        );
    }
    Ok(())
}

pub fn segment_list(st: &Store, all: bool) -> Result<()> {
    let segs = st.segments()?;
    let archived = segs.iter().filter(|s| s.archived).count();
    if segs.is_empty() || (!all && segs.len() == archived) {
        println!("No segments yet. Define one with `piano segment add <score> <bars>`.");
    }
    for s in segs.iter().filter(|s| all || !s.archived) {
        println!(
            "{:>4}  {:<32}  bars {:<10}  {:<5}  {:>3}%  {:>5} bpm  score {}{}",
            s.id,
            s.name,
            s.spec,
            s.hands,
            s.tempo_percent,
            s.target_bpm,
            &s.score_revision[..12],
            if s.archived { "  (archived)" } else { "" }
        );
    }
    if archived > 0 && !all {
        println!("({archived} archived; `piano segment list --all` shows them.)");
    }
    Ok(())
}

/// Change a segment's name, its target tempo or whether it is offered. Its
/// takes stay as they were; a variant follows its segment's name and tempo.
pub fn segment_set(st: &Store, id: i64, setting: Setting) -> Result<()> {
    println!(
        "{}",
        practice::items::change_item(st, id, setting)?.message()
    );
    Ok(())
}

pub fn save_and_report(
    st: &mut Store,
    segment_id: i64,
    raw: RawTake,
    source: &str,
    opts: &TakeOpts,
) -> Result<()> {
    let saved = save_take(
        st,
        segment_id,
        raw,
        &TakeSettings {
            cold: opts.cold,
            tempo: opts.tempo,
            thresholds: load_thresholds(opts.thresholds.as_deref())?,
            guidance: store::Guidance::None,
            source: source.to_string(),
        },
    )?;
    let e = &saved.evaluation;
    if opts.json {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &serde_json::json!({ "take": saved.take_id, "evaluation": saved.eval_id, "cold_review": saved.cold_review, "result": e })
            )?
        );
        return Ok(());
    }
    let l = load_segment(st, segment_id)?;
    let ctx = ReportContext {
        title: l.score.title.clone(),
        segment: l.label(),
        take: Some(saved.headline()),
    };
    print!("{}", report::render(&ctx, e));
    Ok(())
}

/// A take file, or a WAV recording of a piano playing `expected`, heard as
/// the desktop app hears its microphone (see `practice::listening`).
pub fn load_take(path: &Path, expected: &[score::ExpectedNote], target: f64) -> Result<RawTake> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        return RawTake::load(path);
    }
    let mut wav =
        hound::WavReader::open(path).with_context(|| format!("reading {}", path.display()))?;
    let spec = wav.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => wav.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let full = 2f32.powi(spec.bits_per_sample as i32 - 1);
            let samples = wav.samples::<i32>();
            samples
                .map(|s| s.map(|s| s as f32 / full))
                .collect::<Result<_, _>>()?
        }
    };
    let channels = spec.channels.max(1) as usize;
    let mono: Vec<f32> = samples
        .chunks_exact(channels)
        .map(|c| c.iter().sum::<f32>() / channels as f32)
        .collect();
    let mut listener = hearing::Listener::new(spec.sample_rate);
    listener.push(&mono);
    let end_us = mono.len() as u64 * 1_000_000 / spec.sample_rate as u64;
    let name = path.display().to_string();
    let heard = listener.finish();
    Ok(practice::listening::settle(
        expected, &heard, target, &name, end_us,
    ))
}

pub fn check(
    score_path: &Path,
    bars: &str,
    hands: score::Hands,
    take: &Path,
    tempo: Option<f64>,
    th: Option<&Path>,
    json: bool,
) -> Result<()> {
    let (score, _) = load_file(score_path)?;
    let segment = Segment {
        hands,
        ..Segment::resolve(&score, bars)?
    };
    let th = load_thresholds(th)?;
    let target = valid_tempo(
        tempo
            .or(score.tempo_at(segment.start, Q::from_integer(0)))
            .unwrap_or(DEFAULT_BPM),
    )?;
    let expected = segment.expected_notes(&score);
    let raw = load_take(take, &expected, target)?;
    let e = eval::evaluate(&expected, &raw, target, &th);
    if json {
        println!("{}", serde_json::to_string_pretty(&e)?);
    } else {
        let unsupported = segment.unsupported(&score);
        if !unsupported.is_empty() {
            print_unsupported(&score, &unsupported);
        }
        let ctx = ReportContext {
            title: score.title.clone(),
            segment: segment.describe(&score),
            take: None,
        };
        print!("{}", report::render(&ctx, &e));
    }
    Ok(())
}

pub fn replay(st: &Store, take_id: i64, append: bool, json: bool) -> Result<bool> {
    let Reproduced {
        row,
        loaded: l,
        stored,
        evaluation: e,
        record: rec,
        diff,
    } = reproduce(st, take_id)?;
    let latest = &stored;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &serde_json::json!({ "take": take_id, "compared_with": latest.id, "identical": diff.is_empty(), "differences": diff, "result": e })
            )?
        );
    } else if diff.is_empty() {
        println!(
            "Replay of take {take_id}: identical to stored evaluation {} (alignment, metrics and grade; evaluator {}).",
            latest.id, e.evaluator_version
        );
    } else {
        println!(
            "Replay of take {take_id} differs from stored evaluation {} (evaluator {} then, {} now) in: {}.",
            latest.id,
            latest.record.evaluator_version,
            e.evaluator_version,
            diff.join(", ")
        );
    }
    if !diff.is_empty() && append {
        let id = st.insert_evaluation(take_id, &rec)?;
        println!("Appended evaluation {id}, which replaces {}.", latest.id);
    }
    if !json {
        let ctx = ReportContext {
            title: l.score.title.clone(),
            segment: l.label(),
            take: Some(format!(
                "Take {take_id} · {} · {} (replayed)",
                row.practice_day, row.mode
            )),
        };
        print!("{}", report::render(&ctx, &e));
    }
    Ok(diff.is_empty())
}

pub fn show(st: &Store, take_id: i64, json: bool) -> Result<()> {
    let row = st.take_row(take_id)?;
    let evals = st.evaluations(take_id)?;
    let latest = evals
        .last()
        .ok_or_else(|| anyhow!("take {take_id} has no evaluation"))?;
    let e = from_record(&latest.record)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&e)?);
        return Ok(());
    }
    let l = load_segment(st, row.segment_id)?;
    let ctx = ReportContext {
        title: l.score.title.clone(),
        segment: l.label(),
        take: Some(format!(
            "Take {take_id} · {} · {}{} · evaluation {}",
            row.practice_day,
            row.mode,
            if latest.record.cold_review {
                " (cold review)"
            } else {
                ""
            },
            latest.id
        )),
    };
    print!("{}", report::render(&ctx, &e));
    Ok(())
}

pub fn takes(st: &Store, segment: Option<i64>) -> Result<()> {
    let rows = st.takes(segment)?;
    if rows.is_empty() {
        println!("No takes yet.");
    }
    for t in rows {
        let evals = st.evaluations(t.id)?;
        let grade = evals
            .last()
            .map(|e| e.record.rating.clone().unwrap_or_else(|| "ungraded".into()))
            .unwrap_or_else(|| "-".into());
        println!(
            "{:>5}  segment {:>3}  {}  {:<8}  {:>5} bpm  {:<8}  {}",
            t.id, t.segment_id, t.practice_day, t.mode, t.target_bpm, grade, t.source
        );
    }
    Ok(())
}
