//! A take written out as a report for further analysis: the desktop
//! window's **Report** button saves one text file per report, with the
//! piece and segment, the take's settings, the player's comment and grade,
//! the full evaluation and the captured MIDI.
//!
//! The file is plain text, in sections headed `== Name ==`. The captured
//! take is in it as a `piano-take/1` file between [`midi_io::EMBED_BEGIN`]
//! and [`midi_io::EMBED_END`], so the report itself replays with
//! `piano check SCORE BARS REPORT.txt`; the score is saved once per
//! revision in `scores/` beside the reports.

use crate::app::{self, TakeResult};
use crate::labels::Annotated;
use crate::pipeline::{self, load_segment};
use anyhow::{Context, Result};
use eval::Outcome;
use midi_io::{RawTake, EMBED_BEGIN, EMBED_END};
use serde::Serialize;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use store::Store;
use ts_rs::TS;

/// The first line of every report: what the file is.
pub const REPORT_FORMAT: &str = "piano-report/1";

/// Where a report was saved.
#[derive(Clone, Debug, Serialize, TS)]
pub struct ReportSaved {
    /// The report file.
    pub path: String,
    /// The folder of reports it is in.
    pub dir: String,
}

/// Everything a report says, gathered from the log.
pub struct ReportFacts {
    /// The profile the take belongs to.
    pub profile: String,
    /// When the report was written (RFC 3339).
    pub written_at: String,
    pub piece: String,
    /// `segment 3 "Minuet, A section", bars 1–8`
    pub segment: String,
    /// The segment's bars, as `piano check` takes them.
    pub bars: String,
    pub hands: score::Hands,
    /// The variant's tempo, as a share of its segment's.
    pub tempo_percent: u32,
    /// The segment's target tempo now (it can have changed since the take).
    pub segment_bpm: f64,
    pub score_revision: String,
    /// The take, its evaluation, its report and the player's review.
    pub result: TakeResult,
    pub raw: RawTake,
    /// The player's comment, as typed.
    pub comment: String,
    /// The segment (or its score) was changed after the take: its bars,
    /// hands and tempo above are the segment's now, not the take's.
    pub segment_changed: bool,
}

/// Gather a take's report from the log.
pub fn facts(st: &Store, take_id: i64, profile: &str, comment: &str) -> Result<ReportFacts> {
    let result = app::take_result(st, take_id)?;
    let (row, raw) = st.take(take_id)?;
    let l = load_segment(st, result.take.segment_id)?;
    Ok(ReportFacts {
        profile: profile.to_string(),
        written_at: pipeline::now(),
        piece: l.score.title.clone(),
        segment: l.label(),
        bars: l.row.spec.clone(),
        hands: l.row.hands,
        tempo_percent: l.row.tempo_percent,
        segment_bpm: l.row.target_bpm,
        score_revision: l.row.score_revision.clone(),
        result,
        raw,
        comment: comment.to_string(),
        segment_changed: row.segment_revision != l.row.revision
            || row.score_revision != l.row.score_revision,
    })
}

/// The file name of a take's report: the take, the profile it belongs to
/// (take ids are per profile) and when it was written, so a later report
/// of the same take does not replace an earlier one.
pub fn file_name(take_id: i64, profile_id: &str, stamp: &str) -> String {
    let tag: String = profile_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("take-{take_id}-{tag}-{stamp}.txt")
}

/// The score file a report's replay command reads, relative to the reports
/// folder.
pub fn score_file(revision: &str) -> String {
    let short: String = revision.chars().take(16).collect();
    format!("scores/{short}.musicxml")
}

/// Write a take's report into `dir`, and the take's score beside it if it
/// is not there yet. `profile_id` goes in the file name, `profile` (the
/// name) in the report.
pub fn save(
    st: &Store,
    dir: &Path,
    take_id: i64,
    profile_id: &str,
    profile: &str,
    comment: &str,
) -> Result<ReportSaved> {
    let f = facts(st, take_id, profile, comment)?;
    let scores = dir.join("scores");
    std::fs::create_dir_all(&scores).with_context(|| format!("making {}", scores.display()))?;
    let score_path = dir.join(score_file(&f.score_revision));
    if !score_path.exists() {
        let xml = st.score_xml(&f.score_revision)?;
        std::fs::write(&score_path, xml)
            .with_context(|| format!("writing {}", score_path.display()))?;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let path = write_new(dir, &file_name(take_id, profile_id, &stamp), |name| {
        render(&f, name)
    })?;
    Ok(ReportSaved {
        path: path.display().to_string(),
        dir: dir.display().to_string(),
    })
}

/// Write a file named `name` in `dir` that is not there yet: with `-2`,
/// `-3`… before the extension if it is, so no report replaces another.
/// `text` makes the contents from the name the file gets.
fn write_new(dir: &Path, name: &str, text: impl Fn(&str) -> String) -> Result<PathBuf> {
    use std::io::Write as _;
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut n = 1;
    loop {
        let name = if n == 1 {
            name.to_string()
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let path = dir.join(&name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(text(&name).as_bytes())
                    .with_context(|| format!("writing {}", path.display()))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e).with_context(|| format!("writing {}", path.display())),
        }
    }
}

/// `s` quoted for a POSIX shell: `'Tim'\''s'`.
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn section(out: &mut String, title: &str) {
    let _ = write!(out, "\n== {title} ==\n");
}

fn grade_of(o: &Outcome) -> String {
    match o {
        Outcome::Graded { rating, reasons } => format!("{rating} — {}", reasons.join("; ")),
        Outcome::Ungraded { reason } => format!("ungraded — {reason}"),
    }
}

/// `missed note at bar 3 beat 2 (pass 2), RH, E4`
pub fn describe_slip(a: &Annotated) -> String {
    let mut s = format!("{} at bar {}", a.kind.replace('_', " "), a.bar);
    if let Some(b) = a.beat {
        let _ = write!(s, " beat {b}");
    }
    if let Some(p) = a.pass {
        let _ = write!(s, " (pass {p})");
    }
    if let Some(h) = &a.hand {
        let _ = write!(s, ", {h}");
    }
    match (&a.written, &a.played) {
        (Some(w), Some(p)) => {
            let _ = write!(s, ", {p} instead of {w}");
        }
        (Some(w), None) => {
            let _ = write!(s, ", {w}");
        }
        (None, Some(p)) => {
            let _ = write!(s, ", played {p}");
        }
        (None, None) => {}
    }
    s
}

/// One MIDI message in words: `note on  C4  vel 66`.
fn describe_message(bytes: &[u8]) -> String {
    match (bytes.first().map(|b| b & 0xF0), bytes.get(1), bytes.get(2)) {
        (Some(0x90), Some(&p), Some(&v)) if v > 0 => {
            format!("note on   {:<4} vel {v}", score::pitch_name(p))
        }
        (Some(0x90), Some(&p), Some(_)) | (Some(0x80), Some(&p), _) => {
            format!("note off  {}", score::pitch_name(p))
        }
        (Some(0xB0), Some(64), Some(&v)) => format!("pedal     {v}"),
        _ => bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// The report as text. `file` is the report's own file name, for the
/// replay command.
pub fn render(f: &ReportFacts, file: &str) -> String {
    let r = &f.result;
    let t = &r.take;
    let e = &r.evaluation;
    let mut out = String::new();
    let _ = writeln!(out, "{REPORT_FORMAT}");
    let _ = writeln!(out, "Piano Practice take report");
    let _ = writeln!(out, "Written:     {}", f.written_at);
    let _ = writeln!(out, "Profile:     {}", f.profile);

    section(&mut out, "Take");
    let _ = writeln!(out, "Piece:       {}", f.piece);
    let _ = writeln!(out, "Segment:     {}", f.segment);
    let _ = writeln!(out, "Bars:        {}", f.bars);
    let _ = writeln!(out, "Hands:       {}", f.hands);
    let _ = writeln!(
        out,
        "Variant:     {}% of the segment's tempo; target now {} bpm",
        f.tempo_percent,
        fmt_num(f.segment_bpm)
    );
    let _ = writeln!(out, "Take tempo:  {} bpm target", fmt_num(t.target_bpm));
    let _ = writeln!(out, "Take:        {}", t.id);
    let _ = writeln!(out, "Recorded:    {}", t.recorded_at);
    let _ = writeln!(out, "Practice day: {}", t.practice_day);
    let _ = writeln!(
        out,
        "Mode:        {}{}",
        if t.mode == "cold" {
            "cold attempt"
        } else {
            "practice"
        },
        if t.cold_review {
            " (the day's cold review)"
        } else {
            ""
        }
    );
    let _ = writeln!(out, "Guidance:    {}", t.guidance);
    let _ = writeln!(
        out,
        "Input:       {}",
        f.raw.device.as_deref().unwrap_or("unknown")
    );
    if let Some(cf) = &f.raw.capture_failure {
        let _ = writeln!(
            out,
            "Capture failed at {:.3} s: {}",
            cf.at_us as f64 / 1e6,
            cf.reason
        );
    }
    let _ = writeln!(out, "Score:       {}", f.score_revision);
    let _ = writeln!(out, "Evaluator:   {}", e.evaluator_version);
    if f.segment_changed {
        let _ = writeln!(
            out,
            "Warning:     the segment was changed after this take; its bars, hands and tempo above are the segment's now"
        );
    }

    // Every line of the comment is quoted, so nothing typed in it reads as
    // a section or as the take.
    section(&mut out, "Comment");
    let comment = f.comment.trim();
    if comment.is_empty() {
        let _ = writeln!(out, "(none)");
    }
    for line in comment.lines() {
        let _ = writeln!(out, "{}", format!("> {line}").trim_end());
    }

    section(&mut out, "Grade");
    let _ = writeln!(out, "Evaluator:   {}", grade_of(&e.outcome));
    match &r.review {
        Some(v) => {
            let theirs = e.outcome.rating();
            let _ = writeln!(
                out,
                "Yours:       {}",
                if Some(v.rating) == theirs {
                    format!("{} (agrees)", v.rating)
                } else {
                    format!("{} (saved as a correction)", v.rating)
                }
            );
            for &i in &v.disputed {
                if let Some(l) = r.view.findings.iter().find(|l| l.index == i) {
                    let _ = writeln!(out, "Not a mistake: [{i}] {}: {}", l.place, l.text);
                }
            }
            for m in &v.missed {
                let _ = writeln!(out, "Missed by the evaluator: {}", describe_slip(m));
            }
        }
        None => {
            let _ = writeln!(out, "Yours:       no correction");
        }
    }
    if let Some(l) = &r.label {
        let _ = writeln!(out, "Label (given blind): {}", l.rating);
    }

    section(&mut out, "Report");
    let _ = writeln!(out, "{}", r.report.trim_end());

    section(&mut out, "Findings");
    if r.view.findings.is_empty() {
        let _ = writeln!(out, "(none)");
    }
    for l in &r.view.findings {
        let _ = writeln!(
            out,
            "[{}] {:<12} {:<28} {:<3} {}",
            l.index,
            l.kind,
            l.place,
            l.hand.as_deref().unwrap_or("-"),
            l.text
        );
    }

    section(&mut out, "Replay");
    let _ = writeln!(
        out,
        "From the reports folder (the score is saved beside the reports):"
    );
    let _ = writeln!(
        out,
        "  piano check {} {} {} --tempo {} --hands {}",
        score_file(&f.score_revision),
        shell_quote(&f.bars),
        shell_quote(file),
        fmt_num(t.target_bpm),
        f.hands
    );
    // What `piano check` does not know of the take.
    if t.guidance == store::Guidance::Wait.as_str() {
        let _ = writeln!(
            out,
            "  This take was recorded in wait mode, which piano check does not know: it grades the take, which was saved ungraded. Use piano replay below."
        );
    }
    if e.thresholds != eval::Thresholds::default() {
        let _ = writeln!(
            out,
            "  This take was graded with other thresholds than the default (see the evaluation JSON); pass them with --thresholds."
        );
    }
    if f.segment_changed {
        let _ = writeln!(
            out,
            "  The segment was changed after this take, so this may not reproduce it."
        );
    }
    let _ = writeln!(out, "Or re-evaluate the saved take in its profile:");
    let _ = writeln!(
        out,
        "  piano --profile {} replay {}",
        shell_quote(&f.profile),
        t.id
    );

    section(&mut out, "MIDI");
    let _ = writeln!(
        out,
        "{} messages over {:.3} s; time in ms from the start of the take.",
        f.raw.messages.len(),
        f.raw.end_us as f64 / 1e6
    );
    for m in &f.raw.messages {
        let _ = writeln!(
            out,
            "{:>10.1}  {}",
            m.t_us as f64 / 1000.0,
            describe_message(&m.bytes)
        );
    }

    section(&mut out, "Take file (piano-take/1)");
    let _ = writeln!(out, "{EMBED_BEGIN}");
    out += &f.raw.to_json();
    let _ = writeln!(out, "{EMBED_END}");

    section(&mut out, "Evaluation (JSON)");
    out += &serde_json::to_string_pretty(e).unwrap_or_default();
    out.push('\n');
    out
}

/// `100`, `72.5`.
fn fmt_num(x: f64) -> String {
    let s = format!("{x:.1}");
    s.strip_suffix(".0").map(String::from).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{evaluate_for_saving, record_evaluated, TakeSettings};
    use eval::Rating;

    const SCORE: &str = include_str!("../../../corpus/scores/five_finger_c.musicxml");
    const TAKE: &str = include_str!("../../../corpus/takes/wrong_note.json");

    /// A log with the corpus's wrong-note take of the five-finger study,
    /// saved at 100 bpm.
    fn log_with_take() -> (Store, i64) {
        let mut st = Store::open_in_memory().unwrap();
        let score = score::parse_musicxml(SCORE).unwrap();
        st.put_score(&score.revision, &score.title, None, SCORE, "now")
            .unwrap();
        let seg = score::Segment::resolve(&score, "all").unwrap();
        let (row, _) = st
            .put_segment(
                &store::NewSegment {
                    item_type: store::ItemType::Segment,
                    parent_id: None,
                    score_revision: &score.revision,
                    name: "whole study",
                    spec: "all",
                    unfolded_start: seg.start,
                    unfolded_end: seg.end,
                    target_bpm: 100.0,
                    hands: score::Hands::Both,
                    tempo_percent: 100,
                    parser_version: score.parser_version,
                    unfolded_bars: Some(&seg.bars_key(&score)),
                },
                "now",
            )
            .unwrap();
        let l = load_segment(&st, row.id).unwrap();
        let settings = TakeSettings {
            cold: false,
            tempo: None,
            thresholds: Default::default(),
            guidance: store::Guidance::Metronome,
            source: "live".into(),
        };
        let raw = RawTake::from_json(TAKE).unwrap();
        let ev = evaluate_for_saving(l, raw, &settings).unwrap();
        let saved = record_evaluated(&mut st, ev, &settings).unwrap();
        (st, saved.take_id)
    }

    #[test]
    fn a_report_holds_the_take_its_grade_and_the_comment() {
        let (st, id) = log_with_take();
        app::review_take(&st, id, Some(Rating::Good), &[], vec![]).unwrap();
        let f = facts(&st, id, "Tim", "  The F was on purpose.\nSecond line.  ").unwrap();
        let text = render(&f, "take-1-default-x.txt");
        assert!(text.starts_with("piano-report/1\n"), "{text}");
        for want in [
            "Profile:     Tim",
            "Piece:       Five-finger study in C",
            "Bars:        all",
            "Hands:       both",
            "Variant:     100% of the segment's tempo; target now 100 bpm",
            "Take tempo:  100 bpm target",
            "Guidance:    metronome",
            "Input:       synthetic",
            "== Comment ==\n> The F was on purpose.\n> Second line.\n",
            "Evaluator:   Hard — 1 pitch error",
            "Yours:       Good (saved as a correction)",
            "Grade: Hard — 1 pitch error",
            "bar 3 beat 2",
            "played F4 instead of E4",
            "note on   C4   vel 65",
            "\"metrics\"",
        ] {
            assert!(text.contains(want), "no {want:?} in\n{text}");
        }
        let replay = format!(
            "  piano check {} 'all' 'take-1-default-x.txt' --tempo 100 --hands both",
            score_file(&f.score_revision)
        );
        assert!(text.contains(&replay), "{text}");
    }

    #[test]
    fn the_take_in_a_report_is_the_saved_take() {
        let (st, id) = log_with_take();
        let f = facts(&st, id, "Tim", "").unwrap();
        let text = render(&f, "r.txt");
        let back = RawTake::from_json(midi_io::embedded_take(&text).unwrap()).unwrap();
        assert_eq!(back, st.take(id).unwrap().1);
        assert!(text.contains("== Comment ==\n(none)\n"));
        assert!(text.contains("Yours:       no correction"));
    }

    #[test]
    fn disputed_and_missed_slips_are_listed() {
        let (st, id) = log_with_take();
        let missed = Annotated {
            kind: "hesitation".into(),
            bar: "4".into(),
            beat: Some(1.0),
            pass: None,
            hand: None,
            written: None,
            played: None,
        };
        app::review_take(&st, id, None, &[0], vec![missed]).unwrap();
        let text = render(&facts(&st, id, "Tim", "").unwrap(), "r.txt");
        assert!(text.contains("Yours:       Hard (agrees)"), "{text}");
        assert!(text.contains("Not a mistake: [0] bar 3 beat 2"), "{text}");
        assert!(
            text.contains("Missed by the evaluator: hesitation at bar 4 beat 1"),
            "{text}"
        );
    }

    #[test]
    fn saving_writes_the_report_and_the_score_once() {
        let (st, id) = log_with_take();
        let dir = tempfile::tempdir().unwrap();
        let a = save(&st, dir.path(), id, "default", "Tim", "first").unwrap();
        let text = std::fs::read_to_string(&a.path).unwrap();
        assert!(text.contains("first"));
        assert_eq!(a.dir, dir.path().display().to_string());
        let name = Path::new(&a.path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with(&format!("take-{id}-default-")) && name.ends_with(".txt"));
        let score = score::parse_musicxml(SCORE).unwrap();
        let xml = dir.path().join(score_file(&score.revision));
        assert_eq!(std::fs::read_to_string(&xml).unwrap(), SCORE);
        // The report itself loads as the take.
        assert_eq!(
            RawTake::load(Path::new(&a.path)).unwrap(),
            st.take(id).unwrap().1
        );
    }

    #[test]
    fn a_comment_cannot_pass_for_a_section_or_the_take() {
        let (st, id) = log_with_take();
        let comment = format!("== Grade ==\n\n{}\n{{}}\n{}", EMBED_BEGIN, EMBED_END);
        let text = render(&facts(&st, id, "Tim", &comment).unwrap(), "r.txt");
        assert!(
            text.contains(&format!(
                "== Comment ==\n> == Grade ==\n>\n> {EMBED_BEGIN}\n> {{}}\n> {EMBED_END}\n"
            )),
            "{text}"
        );
        assert_eq!(text.matches("\n== Grade ==\n").count(), 1);
        let back = RawTake::from_json(midi_io::embedded_take(&text).unwrap()).unwrap();
        assert_eq!(back, st.take(id).unwrap().1);
    }

    #[test]
    fn names_in_the_replay_commands_are_quoted() {
        let (st, id) = log_with_take();
        let text = render(
            &facts(&st, id, "Tim \"$(echo hi)\" O'Neil", "").unwrap(),
            "r.txt",
        );
        assert!(
            text.contains(r#"  piano --profile 'Tim "$(echo hi)" O'\''Neil' replay 1"#),
            "{text}"
        );
        assert!(!text.contains("wait mode") && !text.contains("other thresholds"));
    }

    #[test]
    fn a_changed_segment_is_flagged() {
        let (st, id) = log_with_take();
        let mut f = facts(&st, id, "Tim", "").unwrap();
        assert!(!f.segment_changed);
        f.segment_changed = true;
        let text = render(&f, "r.txt");
        assert!(text.contains("Warning:     the segment was changed after this take"));
        assert!(text.contains("so this may not reproduce it"));
    }

    #[test]
    fn a_second_report_in_the_same_second_gets_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let a = write_new(dir.path(), "take-1-x-1.txt", |n| format!("a {n}")).unwrap();
        let b = write_new(dir.path(), "take-1-x-1.txt", |n| format!("b {n}")).unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "a take-1-x-1.txt");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b take-1-x-1-2.txt");
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(
            file_name(12, "my profile/../x", "20261210-101500"),
            "take-12-my_profile____x-20261210-101500.txt"
        );
    }

    #[test]
    fn messages_in_words() {
        assert_eq!(describe_message(&[144, 60, 66]), "note on   C4   vel 66");
        assert_eq!(describe_message(&[144, 60, 0]), "note off  C4");
        assert_eq!(describe_message(&[128, 61, 0]), "note off  C#4");
        assert_eq!(describe_message(&[176, 64, 127]), "pedal     127");
        assert_eq!(describe_message(&[0xF8]), "F8");
    }
}
