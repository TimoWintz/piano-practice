//! Plain-text report of an evaluation. It opens with what went well and
//! describes the sound, not the fingers.

use eval::{Evaluation, Finding, Metrics, Outcome};
use score::{pitch_name, Hand, Position};
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::Write;
use ts_rs::TS;

pub struct ReportContext {
    pub title: String,
    pub segment: String,
    pub take: Option<String>,
}

/// `0.082` as `8.2%`, `0.06` as `6%`, `0.973` as `97%`.
fn pct(x: f64) -> String {
    let p = x * 100.0;
    if p.abs() < 9.95 {
        let s = format!("{p:.1}");
        format!("{}%", s.strip_suffix(".0").unwrap_or(&s))
    } else {
        format!("{p:.0}%")
    }
}

/// `1.0 quarter note`, `0.6 quarter notes`. The evaluator measures time in
/// quarters whatever the meter, so a "beat" would be wrong in 6/8 or 2/2.
fn quarters(x: f64) -> String {
    let s = format!("{x:.1}");
    let plural = if s == "1.0" { "" } else { "s" };
    format!("{s} quarter note{plural}")
}

fn hand(h: Hand) -> &'static str {
    h.short()
}

pub fn render(ctx: &ReportContext, e: &Evaluation) -> String {
    let m = &e.metrics;
    let mut s = String::new();
    let _ = writeln!(s, "{} — {}", ctx.title, ctx.segment);
    if let Some(t) = &ctx.take {
        let _ = writeln!(s, "{t}");
    }
    let _ = writeln!(s);

    match &e.outcome {
        Outcome::Graded { rating, reasons } => {
            let _ = writeln!(s, "Grade: {rating} — {}", reasons.join("; "));
        }
        Outcome::Ungraded { reason } => {
            let _ = writeln!(s, "Ungraded: {reason}");
        }
    }
    let _ = writeln!(s, "  {}", summary(m));
    if let Some(p) = e.passages.first() {
        let _ = writeln!(s, "  Reached {} to {}.", p.from, p.to);
    } else {
        let _ = writeln!(s, "  No passage of the segment was reached.");
    }

    let pitch: Vec<&Finding> = e
        .findings
        .iter()
        .filter(|f| {
            matches!(
                f,
                Finding::WrongNote { .. } | Finding::MissedNote { .. } | Finding::ExtraNote { .. }
            )
        })
        .collect();
    let flow: Vec<&Finding> = e
        .findings
        .iter()
        .filter(|f| {
            matches!(
                f,
                Finding::Hesitation { .. } | Finding::Stop { .. } | Finding::Restart { .. }
            )
        })
        .collect();

    for (title, list) in [("Notes", pitch), ("Flow", flow)] {
        if list.is_empty() {
            continue;
        }
        let _ = writeln!(s, "\n{title}");
        for f in list {
            let _ = writeln!(
                s,
                "  {:<26} {:<3} {}",
                finding_place(f),
                finding_hand(f).map(hand).unwrap_or(""),
                finding_text(f)
            );
        }
    }

    let _ = writeln!(s, "\nTiming");
    match (m.playing_bpm, m.effective_bpm) {
        (Some(p), Some(eff)) => {
            let _ = write!(
                s,
                "  {:.0} bpm while playing ({} of the {:.0} bpm target)",
                p,
                pct(p / m.target_bpm),
                m.target_bpm
            );
            if (p - eff).abs() >= 0.5 {
                let _ = write!(s, ", {:.0} bpm with pauses", eff);
            }
            let _ = writeln!(s);
        }
        _ => {
            let _ = writeln!(s, "  too few notes to measure tempo");
        }
    }
    if let (Some(rms), Some(max), Some(at)) = (
        m.timing_rms_quarters,
        m.timing_max_quarters,
        &m.timing_max_at,
    ) {
        let _ = writeln!(
            s,
            "  onsets within {} of a quarter note of a steady pulse on average (Easy needs {} or less); largest {} at {}",
            pct(rms),
            pct(e.thresholds.easy_max_timing_rms_quarters),
            pct(max.abs()),
            at
        );
    }
    if let (Some(avg), Some(max), Some(at)) = (
        m.hand_sync_mean_abs_ms,
        m.hand_sync_max_abs_ms,
        &m.hand_sync_max_at,
    ) {
        let _ = writeln!(
            s,
            "  hands together within {:.0} ms on average; widest {:.0} ms at {}",
            avg, max, at
        );
    }
    if let Some(sp) = m.chord_spread_max_ms {
        let _ = writeln!(s, "  chords spread by at most {:.0} ms", sp);
    }

    let mut touch = Vec::new();
    for (name, h) in [("RH", &m.right), ("LH", &m.left)] {
        if let Some(r) = h.duration_ratio_median {
            touch.push(format!(
                "{name} notes held {} of their written length",
                pct(r)
            ));
        }
    }
    for (name, h) in [("RH", &m.right), ("LH", &m.left)] {
        if let (Some(v), Some(sd)) = (h.velocity_mean, h.velocity_sd) {
            touch.push(format!("{name} velocity {:.0} ± {:.0}", v, sd));
        }
    }
    if let Some(d) = m.voicing_velocity_diff {
        if d.abs() >= 1.0 {
            touch.push(format!(
                "right hand {:.0} {} than the left",
                d.abs(),
                if d > 0.0 { "louder" } else { "softer" }
            ));
        }
    }
    for p in &m.staccato_held {
        touch.push(format!("staccato at {p} sounded held"));
    }
    if m.pedal_presses > 0 {
        touch.push(format!(
            "pedal pressed {} times, down {} of the take",
            m.pedal_presses,
            pct(m.pedal_down_fraction)
        ));
    }
    if !touch.is_empty() {
        let _ = writeln!(s, "\nTouch");
        for t in touch {
            let _ = writeln!(s, "  {t}");
        }
    }
    s
}

/// `24 of 26 notes right; 1 wrong, 1 missed, 1 extra.`
pub fn summary(m: &Metrics) -> String {
    let mut parts = vec![format!(
        "{} of {} notes right",
        m.notes_correct, m.notes_expected
    )];
    if m.hesitations == 0 && m.stops == 0 && m.restarts == 0 && m.reached_end {
        parts.push("no hesitations".into());
    }
    let errors = m.wrong + m.missed + m.extra;
    if errors > 0 {
        let mut e = Vec::new();
        if m.wrong > 0 {
            e.push(format!("{} wrong", m.wrong));
        }
        if m.missed > 0 {
            e.push(format!("{} missed", m.missed));
        }
        if m.extra > 0 {
            e.push(format!("{} extra", m.extra));
        }
        parts.push(e.join(", "));
    }
    if m.unplayed > 0 {
        parts.push(format!("{} not reached", m.unplayed));
    }
    format!("{}.", parts.join("; "))
}

// ------------------------------------------------------------------ window
//
// The desktop window shows the same report as a panel and on the score:
// the words come from here, so the CLI's report and the window's agree.

/// One finding in words, without its position.
pub fn finding_text(f: &Finding) -> String {
    match f {
        Finding::WrongNote {
            written, played, ..
        } => format!(
            "played {} instead of {}",
            pitch_name(*played),
            pitch_name(*written)
        ),
        Finding::MissedNote { written, .. } => format!("{} not played", pitch_name(*written)),
        Finding::ExtraNote { played, .. } => format!("extra {}", pitch_name(*played)),
        Finding::Hesitation {
            excess_ms,
            excess_quarters,
            ..
        } => format!(
            "hesitation: {:.0} ms ({}) longer than written",
            excess_ms,
            quarters(*excess_quarters)
        ),
        Finding::Stop {
            gap_ms: Some(g), ..
        } => format!("stopped for {:.1} s, then went on", g / 1000.0),
        Finding::Stop { gap_ms: None, .. } => "stopped here; the rest was not played".into(),
        Finding::Restart { t_ms, notes, .. } => format!(
            "went back here at {:.1} s and started again ({notes} notes played twice)",
            t_ms / 1000.0
        ),
    }
}

/// Where a finding is: `bar 6 beat 2`, or `near bar 6 beat 2` for an extra
/// note, which has no written note of its own.
pub fn finding_place(f: &Finding) -> String {
    match f {
        Finding::ExtraNote { position, .. } => format!("near {position}"),
        f => f.position().to_string(),
    }
}

fn finding_hand(f: &Finding) -> Option<Hand> {
    match f {
        Finding::WrongNote { hand, .. } | Finding::MissedNote { hand, .. } => Some(*hand),
        _ => None,
    }
}

/// Which list of the report a finding goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    /// Wrong, missed and extra notes.
    Notes,
    /// Hesitations, stops and restarts.
    Flow,
}

/// A finding as the report lists it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct FindingLine {
    /// Index into the evaluation's findings: what a review disputes.
    pub index: usize,
    pub kind: String,
    pub section: Section,
    /// `bar 6 beat 2 (pass 2)`
    pub place: String,
    /// `RH` or `LH`, for a written note.
    pub hand: Option<String>,
    pub text: String,
    /// The written note to show on the score; otherwise the finding has a
    /// marker of its own above the bar.
    pub note: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MarkStatus {
    Unplayed,
    Missed,
    Wrong,
}

/// A written note coloured by a take's result.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct NoteMark {
    pub note: u32,
    /// The worst of its visits.
    pub status: MarkStatus,
    /// What happened on each visit, a line each: `pass 2: D4 not played`.
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MarkerKind {
    Extra,
    Hesitation,
    Stop,
    Restart,
}

/// A finding without a written note of its own, drawn above its bar.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct Marker {
    /// Index into the evaluation's findings.
    pub finding: usize,
    pub kind: MarkerKind,
    /// Written measure index.
    pub measure: usize,
    pub beat: f64,
    /// `+C5`, `pause`, `stop`, `restart`
    pub text: String,
    pub title: String,
}

/// The local tempo at an onset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct TempoPoint {
    /// Quarters from the start of the segment.
    pub q: f64,
    pub bpm: f64,
}

/// An onset and how far it fell from the local pulse.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct OffsetPoint {
    pub q: f64,
    /// Quarter notes behind (positive) or ahead (negative) of the pulse.
    pub off: f64,
    pub group: usize,
    /// A note of the chord, to show on the score: a right one if there is
    /// one, else a wrong one, which was timed as well.
    pub note: Option<u32>,
    /// `bar 6 beat 2: 8% of a quarter note late`
    pub text: String,
}

/// Where a bar's first onset falls.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct BarTick {
    pub q: f64,
    pub label: String,
}

/// The tempo along a take and how even it was, ready to draw.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct TempoView {
    /// The local tempo, broken at stops, hesitations and restarts.
    pub runs: Vec<Vec<TempoPoint>>,
    pub offsets: Vec<OffsetPoint>,
    pub bars: Vec<BarTick>,
    pub span: (f64, f64),
    pub target_bpm: f64,
    /// The average offset Easy allows, in quarter notes.
    pub band: f64,
    /// `6%`
    pub band_text: String,
    /// The most uneven onset: an index into `offsets`.
    pub worst: usize,
}

/// A take's report as the window shows it: the findings in words, what to
/// draw on the score, and the tempo along the take.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ReportView {
    /// `24 of 26 notes right; 1 wrong, 1 missed, 1 extra.`
    pub summary: String,
    pub findings: Vec<FindingLine>,
    pub marks: Vec<NoteMark>,
    pub markers: Vec<Marker>,
    /// The tempo while playing, and how even the timing was.
    pub tempo: Vec<String>,
    /// How the hands lined up.
    pub details: Vec<String>,
    /// None without timing to show.
    pub chart: Option<TempoView>,
}

pub fn report_view(score: &score::Score, segment: &score::Segment, e: &Evaluation) -> ReportView {
    ReportView {
        summary: summary(&e.metrics),
        findings: e
            .findings
            .iter()
            .enumerate()
            .map(|(index, f)| FindingLine {
                index,
                kind: f.kind().into(),
                section: match f {
                    Finding::WrongNote { .. }
                    | Finding::MissedNote { .. }
                    | Finding::ExtraNote { .. } => Section::Notes,
                    _ => Section::Flow,
                },
                place: finding_place(f),
                hand: finding_hand(f).map(|h| h.short().into()),
                text: finding_text(f),
                note: match f {
                    Finding::WrongNote { occurrence, .. }
                    | Finding::MissedNote { occurrence, .. } => Some(occurrence.note.0),
                    _ => None,
                },
            })
            .collect(),
        marks: marks(score, segment, e),
        markers: markers(score, e),
        tempo: tempo_lines(e),
        details: detail_lines(e),
        chart: tempo_view(e),
    }
}

fn marks(score: &score::Score, segment: &score::Segment, e: &Evaluation) -> Vec<NoteMark> {
    use eval::NoteStatus;
    use std::collections::BTreeMap;
    // In bars the segment plays more than once, each line says which pass.
    let mut visits: BTreeMap<usize, usize> = BTreeMap::new();
    for u in score
        .unfolded
        .iter()
        .take(segment.end + 1)
        .skip(segment.start)
    {
        *visits.entry(u.measure).or_default() += 1;
    }
    let measure_of: HashMap<u32, usize> = score.notes.iter().map(|n| (n.id.0, n.measure)).collect();
    let mut by_note: BTreeMap<u32, (MarkStatus, Vec<String>)> = BTreeMap::new();
    let mut order = Vec::new();
    for a in &e.alignment.notes {
        let status = match a.status {
            NoteStatus::Correct => continue,
            NoteStatus::Wrong => MarkStatus::Wrong,
            NoteStatus::Missed => MarkStatus::Missed,
            NoteStatus::Unplayed => MarkStatus::Unplayed,
        };
        let note = a.occurrence.note.0;
        let repeated = measure_of
            .get(&note)
            .is_some_and(|m| visits.get(m).is_some_and(|&v| v > 1));
        let pass = if repeated {
            format!("pass {}: ", a.occurrence.pass)
        } else {
            String::new()
        };
        let line = match status {
            MarkStatus::Wrong => format!(
                "{pass}played {} instead of {}",
                pitch_name(a.played_pitch.unwrap_or(0)),
                pitch_name(a.written)
            ),
            MarkStatus::Missed => format!("{pass}{} not played", pitch_name(a.written)),
            MarkStatus::Unplayed => format!("{pass}not reached"),
        };
        let entry = by_note.entry(note).or_insert_with(|| {
            order.push(note);
            (status, Vec::new())
        });
        entry.0 = entry.0.max(status);
        entry.1.push(line);
    }
    order
        .into_iter()
        .map(|note| {
            let (status, lines) = by_note.remove(&note).unwrap();
            NoteMark {
                note,
                status,
                title: lines.join("\n"),
            }
        })
        .collect()
}

fn markers(score: &score::Score, e: &Evaluation) -> Vec<Marker> {
    e.findings
        .iter()
        .enumerate()
        .filter_map(|(finding, f)| {
            let (kind, text) = match f {
                Finding::ExtraNote { played, .. } => {
                    (MarkerKind::Extra, format!("+{}", pitch_name(*played)))
                }
                Finding::Hesitation { .. } => (MarkerKind::Hesitation, "pause".into()),
                Finding::Stop { .. } => (MarkerKind::Stop, "stop".into()),
                Finding::Restart { .. } => (MarkerKind::Restart, "restart".into()),
                Finding::WrongNote { .. } | Finding::MissedNote { .. } => return None,
            };
            let p = f.position();
            Some(Marker {
                finding,
                kind,
                measure: score.unfolded.get(p.unfolded_measure)?.measure,
                beat: p.beat,
                text,
                title: finding_text(f),
            })
        })
        .collect()
}

/// The tempo while playing, and how even the timing was against what Easy
/// needs.
pub fn tempo_lines(e: &Evaluation) -> Vec<String> {
    let m = &e.metrics;
    let mut out = Vec::new();
    match (m.playing_bpm, m.effective_bpm) {
        (Some(p), Some(eff)) => {
            let mut s = format!(
                "{p:.0} bpm while playing, {} of the {:.0} bpm target",
                pct(p / m.target_bpm),
                m.target_bpm
            );
            if (p - eff).abs() >= 0.5 {
                let _ = write!(s, "; {eff:.0} bpm with pauses");
            }
            out.push(s);
        }
        _ => out.push("Too few notes to measure the tempo.".into()),
    }
    if let Some(rms) = m.timing_rms_quarters {
        let limit = e.thresholds.easy_max_timing_rms_quarters;
        let within = if rms <= limit {
            format!(", within the {} Easy allows", pct(limit))
        } else {
            format!("; Easy needs {} or less", pct(limit))
        };
        out.push(format!(
            "Onsets {} of a quarter note off a steady pulse on average{within}",
            pct(rms)
        ));
    }
    out
}

/// How the hands lined up, for the details.
pub fn detail_lines(e: &Evaluation) -> Vec<String> {
    e.metrics
        .hand_sync_mean_abs_ms
        .map(|ms| format!("Hands together within {ms:.0} ms on average"))
        .into_iter()
        .collect()
}

/// `bar 6 beat 2: 8% of a quarter note late`
fn offset_text(p: &Position, off: f64) -> String {
    if off == 0.0 {
        format!("{p}: on the pulse")
    } else {
        format!(
            "{p}: {} of a quarter note {}",
            pct(off.abs()),
            if off > 0.0 { "late" } else { "early" }
        )
    }
}

/// The tempo and evenness of a take, ready to draw; None without timing to
/// show (no onset was timed, or the evaluation predates the local tempo).
pub fn tempo_view(e: &Evaluation) -> Option<TempoView> {
    use eval::NoteStatus;
    let groups = &e.alignment.groups;
    let timed: Vec<_> = groups
        .iter()
        .filter(|g| g.t_ms.is_some() && g.residual_quarters.is_some() && g.local_bpm.is_some())
        .collect();
    if timed.is_empty() {
        return None;
    }
    let mut note_of: HashMap<usize, u32> = HashMap::new();
    for want in [NoteStatus::Correct, NoteStatus::Wrong] {
        for n in e.alignment.notes.iter().filter(|n| n.status == want) {
            note_of.entry(n.group).or_insert(n.occurrence.note.0);
        }
    }
    let mut runs: Vec<Vec<TempoPoint>> = Vec::new();
    let mut run: Vec<TempoPoint> = Vec::new();
    for g in groups.iter().filter(|g| g.t_ms.is_some()) {
        if !run.is_empty() && g.run_start {
            runs.push(std::mem::take(&mut run));
        }
        if let Some(bpm) = g.local_bpm {
            run.push(TempoPoint { q: g.onset_q, bpm });
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    let offsets: Vec<OffsetPoint> = timed
        .iter()
        .map(|g| {
            let off = g.residual_quarters.unwrap_or(0.0);
            OffsetPoint {
                q: g.onset_q,
                off,
                group: g.group,
                note: note_of.get(&g.group).copied(),
                text: offset_text(&g.position, off),
            }
        })
        .collect();
    // The first of the largest.
    let mut worst = 0;
    for (i, p) in offsets.iter().enumerate() {
        if p.off.abs() > offsets[worst].off.abs() {
            worst = i;
        }
    }
    let mut bars = Vec::new();
    let mut measure = None;
    for g in groups {
        if measure != Some(g.position.unfolded_measure) {
            measure = Some(g.position.unfolded_measure);
            bars.push(BarTick {
                q: g.onset_q,
                label: g.position.bar.clone(),
            });
        }
    }
    let band = e.thresholds.easy_max_timing_rms_quarters;
    Some(TempoView {
        runs,
        offsets,
        bars,
        span: (groups[0].onset_q, groups[groups.len() - 1].onset_q),
        target_bpm: e.metrics.target_bpm,
        band,
        band_text: pct(band),
        worst,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{evaluate_take, Loaded};

    fn root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A corpus take evaluated against its score.
    fn evaluated(score: &str, bars: &str, take: &str, bpm: f64) -> (Loaded, Evaluation) {
        let xml = std::fs::read_to_string(root().join(score)).unwrap();
        let l = crate::testutil::loaded(&xml, bars);
        let raw = midi_io::RawTake::load(&root().join(take)).unwrap();
        let e = evaluate_take(&l, &raw, bpm, &eval::Thresholds::default());
        (l, e)
    }

    fn wrong_note() -> (Loaded, Evaluation) {
        evaluated(
            "corpus/scores/five_finger_c.musicxml",
            "all",
            "corpus/takes/wrong_note.json",
            100.0,
        )
    }

    #[test]
    fn findings_are_told_with_their_place_and_shown_on_the_score() {
        let (l, e) = wrong_note();
        let v = report_view(&l.score, &l.segment, &e);
        let wrong = v.findings.iter().find(|f| f.kind == "wrong_note").unwrap();
        assert_eq!(wrong.section, Section::Notes);
        assert!(wrong.text.starts_with("played ") && wrong.text.contains(" instead of "));
        assert!(wrong.place.starts_with("bar ") && wrong.hand.is_some());
        let mark = v.marks.iter().find(|m| Some(m.note) == wrong.note).unwrap();
        assert_eq!(mark.status, MarkStatus::Wrong);
        assert_eq!(mark.title, wrong.text);
        // Every finding without a written note has a marker above its bar.
        for f in v.findings.iter().filter(|f| f.note.is_none()) {
            assert!(v.markers.iter().any(|m| m.finding == f.index), "{f:?}");
        }
        assert!(v.summary.ends_with('.'));
    }

    #[test]
    fn a_repeated_bar_says_which_pass_went_wrong() {
        let (l, e) = evaluated(
            "corpus/scores/repeat_endings.musicxml",
            "all",
            "corpus/takes/repeat_second_pass.json",
            90.0,
        );
        let v = report_view(&l.score, &l.segment, &e);
        let titles: Vec<&str> = v.marks.iter().map(|m| m.title.as_str()).collect();
        assert!(
            titles.contains(&"pass 2: played G4 instead of F4"),
            "{titles:?}"
        );
    }

    #[test]
    fn the_chart_has_every_timed_onset_and_finds_the_most_uneven() {
        let (_, e) = wrong_note();
        let v = tempo_view(&e).unwrap();
        let timed = e
            .alignment
            .groups
            .iter()
            .filter(|g| g.residual_quarters.is_some())
            .count();
        assert_eq!(v.offsets.len(), timed);
        assert_eq!(v.runs.iter().map(Vec::len).sum::<usize>(), timed);
        let worst = &v.offsets[v.worst];
        let at = e.metrics.timing_max_at.as_ref().unwrap();
        assert!(
            worst.text.starts_with(&format!("{at}: ")),
            "{} at {at}",
            worst.text
        );
        assert_eq!((v.band, v.band_text.as_str()), (0.06, "6%"));
        assert_eq!(v.bars[0].q, v.span.0);
    }

    #[test]
    fn the_tempo_line_breaks_where_the_tempo_was_fitted_afresh() {
        // After a stop, a hesitation or a restart: a restart reports no gap
        // of its own, so only the evaluator's mark says where it breaks.
        let (_, mut e) = wrong_note();
        e.alignment.groups[8].run_start = true;
        let v = tempo_view(&e).unwrap();
        assert_eq!(v.runs.len(), 2);
        assert_eq!(v.runs[1][0].q, e.alignment.groups[8].onset_q);
    }

    #[test]
    fn an_onset_played_wrong_is_still_shown_on_the_score() {
        let (_, mut e) = wrong_note();
        let g = tempo_view(&e).unwrap();
        let group = g.offsets[g.worst].group;
        for n in e.alignment.notes.iter_mut().filter(|n| n.group == group) {
            n.status = eval::NoteStatus::Wrong;
        }
        let v = tempo_view(&e).unwrap();
        let worst = &v.offsets[v.worst];
        assert_eq!(worst.group, group);
        let first = e.alignment.notes.iter().find(|n| n.group == group).unwrap();
        assert_eq!(worst.note, Some(first.occurrence.note.0));
    }

    #[test]
    fn no_chart_for_an_evaluation_from_before_the_local_tempo() {
        let (_, mut e) = wrong_note();
        for g in &mut e.alignment.groups {
            g.residual_quarters = None;
            g.local_bpm = None;
        }
        assert!(tempo_view(&e).is_none());
    }

    #[test]
    fn evenness_is_told_against_what_easy_allows() {
        let p = Position {
            bar: "1".into(),
            beat: 1.0,
            pass: 1,
            repeated: false,
            unfolded_measure: 0,
        };
        assert_eq!(offset_text(&p, 0.0), "bar 1 beat 1: on the pulse");
        assert_eq!(
            offset_text(&p, -0.12),
            "bar 1 beat 1: 12% of a quarter note early"
        );
        let (_, mut e) = wrong_note();
        e.metrics.timing_rms_quarters = Some(0.008);
        assert_eq!(
            tempo_lines(&e)[1],
            "Onsets 0.8% of a quarter note off a steady pulse on average, within the 6% Easy allows"
        );
        e.metrics.timing_rms_quarters = Some(0.082);
        assert_eq!(
            tempo_lines(&e)[1],
            "Onsets 8.2% of a quarter note off a steady pulse on average; Easy needs 6% or less"
        );
    }
}
