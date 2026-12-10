//! What to tell the player before a take: where the segment starts, which
//! notes come first, and the count-in's rhythm.

use crate::pipeline::Loaded;
use score::{pitch_name, Hand, NoteId, Q};
use serde::Serialize;
use std::time::Duration;
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, TS)]
pub struct FirstNotes {
    /// `bar 5 beat 1 (pass 1)`
    pub position: String,
    /// The first note comes after a rest.
    pub after_rest: bool,
    /// `RH C5`, `LH A3`, right hand first.
    pub hands: Vec<String>,
}

/// A bar of the segment in playing order, and when it starts.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct CueBar {
    /// Written measure index.
    pub measure: usize,
    /// The bar's number as printed.
    pub bar: String,
    /// 1-based visit of the bar.
    pub pass: u32,
    /// The bar's own time signature.
    pub beats: u32,
    pub beat_type: u32,
    /// After the segment's first beat, at the target tempo.
    #[ts(type = "number")]
    #[serde(with = "secs")]
    pub start: Duration,
}

/// A metronome click during the segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    /// After the segment's first beat, at the target tempo.
    pub at: Duration,
    /// 1-based beat in its bar: 1 is accented.
    pub n: u32,
}

/// A moment of the segment where notes start, and the pitches struck then.
#[derive(Clone, Debug, PartialEq)]
pub struct CueOnset {
    /// After the segment's first beat, at the target tempo.
    pub at: Duration,
    pub pitches: Vec<u8>,
    /// The written notes struck, `notes[i]` with `pitches[i]`: what the
    /// score highlights in wait mode.
    pub notes: Vec<NoteId>,
    /// The bar it is in: an index into the cue's bars.
    pub bar: usize,
}

/// Times in a segment at its target tempo, which holds at the segment's
/// first beat; a tempo marking inside the segment changes it in proportion
/// (a marking of 120 after one of 80 plays 1.5 times as fast).
struct TimeMap {
    /// From each point, in quarters after the first beat: seconds per quarter.
    pieces: Vec<(f64, f64)>,
}

impl TimeMap {
    fn new(score: &score::Score, start: usize, end: usize, target_bpm: f64) -> TimeMap {
        let spq = |bpm: f64| 60.0 / bpm;
        let mut pieces = vec![(0.0, spq(target_bpm))];
        if let Some(base) = score.tempo_at(start, Q::from_integer(0)) {
            for (q, bpm) in score.tempo_changes(start, end) {
                pieces.push((score::q_to_f64(q), spq(target_bpm * bpm / base)));
            }
        }
        TimeMap { pieces }
    }

    fn at(&self, q: Q) -> Duration {
        let q = score::q_to_f64(q).max(0.0);
        let mut t = 0.0;
        for (i, &(from, spq)) in self.pieces.iter().enumerate() {
            if q <= from {
                break;
            }
            let to = self.pieces.get(i + 1).map_or(f64::INFINITY, |p| p.0);
            t += (q.min(to) - from) * spq;
        }
        Duration::from_secs_f64(t)
    }

    /// Seconds per quarter at the end of the segment.
    fn last_spq(&self) -> f64 {
        self.pieces.last().map_or(0.5, |p| p.1)
    }
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct Cue {
    /// `Segment 2: The Reaper's Song, Album for the Young op. 68 no. 18, bars 5–8, first time`
    pub heading: String,
    pub beats: u32,
    pub beat_type: u32,
    pub target_bpm: f64,
    pub first: Option<FirstNotes>,
    #[ts(type = "number")]
    #[serde(with = "secs")]
    pub beat: Duration,
    pub beats_per_bar: u32,
    /// Clicks before the first beat of the segment.
    pub count_in_clicks: u32,
    /// From the first count-in click to the segment's start. A whole number
    /// of beats, unless the segment opens with a pickup shorter than a beat
    /// or starting between beats: then it starts off the last click.
    #[ts(type = "number")]
    #[serde(with = "secs")]
    pub lead_in: Duration,
    count_in_bars: u32,
    pickup_beats: u32,
    /// Lowest and highest pitch of the segment, for a virtual piano.
    pub range: Option<(u8, u8)>,
    /// The segment's bars in playing order, repeats unfolded.
    pub bars: Vec<CueBar>,
    /// From the segment's first beat to the end of its last bar.
    #[ts(type = "number")]
    #[serde(with = "secs")]
    pub length: Duration,
    /// When the first note is due after the segment's first beat (later
    /// than the beat if the segment opens with a rest).
    #[ts(type = "number")]
    #[serde(with = "secs")]
    pub first_onset: Duration,
    /// The segment's onsets in order, for following the player.
    #[serde(skip)]
    pub onsets: Vec<CueOnset>,
    /// The grace notes written in the segment's bars, which are never
    /// expected (see [`score::Score::grace_notes`]).
    #[serde(skip)]
    pub grace_notes: Vec<score::GraceNote>,
    /// The metronome's clicks from the segment's first beat to the end of
    /// its last bar, each bar in its own time signature.
    #[serde(skip)]
    pub clicks: Vec<Click>,
    /// Beat length and beats per bar of the last bar, for clicks after it.
    #[serde(skip)]
    after: (Duration, u32),
    /// Changes of time signature or tempo inside the segment, for people.
    #[serde(skip)]
    changes: Vec<String>,
}

mod secs {
    use serde::Serializer;
    use std::time::Duration;
    pub fn serialize<S: Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(d.as_secs_f64())
    }
}

impl Cue {
    /// `3/4 at 104 quarter notes per minute; count-in: one bar (3 beats)`
    pub fn tempo_line(&self) -> String {
        format!(
            "{}/{} at {} quarter notes per minute{}",
            self.beats,
            self.beat_type,
            self.target_bpm,
            match self.count_in_clicks {
                0 => String::from("; no count-in"),
                n if self.count_in_bars == 1 && self.pickup_beats == 0 =>
                    format!("; count-in: one bar ({n} beats)"),
                n => format!("; count-in: {n} beats"),
            }
        )
    }

    /// The cue as the CLI prints it, one line each.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.heading.clone(), self.tempo_line()];
        if let Some(f) = &self.first {
            lines.push(format!(
                "First notes at {}{}: {}",
                f.position,
                if f.after_rest { " (after a rest)" } else { "" },
                f.hands.join(" · ")
            ));
        }
        if !self.changes.is_empty() {
            lines.push(format!("Changes: {}", self.changes.join("; ")));
        }
        lines
    }

    /// The `i`-th metronome click from the segment's first beat (0-based):
    /// when it comes and its beat in the bar. Past the last bar, the clicks
    /// go on in its time signature.
    pub fn click(&self, i: usize) -> Click {
        if let Some(c) = self.clicks.get(i) {
            return *c;
        }
        let k = (i - self.clicks.len()) as u32;
        let (beat, per_bar) = self.after;
        Click {
            at: self.length + beat * k,
            n: k % per_bar.max(1) + 1,
        }
    }
}

pub fn cue(l: &Loaded, target_bpm: f64, count_in_bars: u32) -> Cue {
    let score = &l.score;
    let first = &score.measures[score.unfolded[l.segment.start].measure];
    let time = first.time;
    let beat_q = time.beat_len();
    let map = TimeMap::new(score, l.segment.start, l.segment.end, target_bpm);
    let at = |q: Q| map.at(q);
    // The count-in is at the target tempo, whatever comes in the first bar.
    let beat = Duration::from_secs_f64(score::q_to_f64(beat_q) * 60.0 / target_bpm);
    let seg_start = score.unfolded_start[l.segment.start];
    let mut clicks = Vec::new();
    let mut changes = Vec::new();
    let mut meter = time;
    let bars = (l.segment.start..=l.segment.end)
        .map(|u| {
            let um = score.unfolded[u];
            let m = &score.measures[um.measure];
            let bar_q = score.unfolded_start[u] - seg_start;
            if m.time != meter {
                meter = m.time;
                changes.push(format!(
                    "{}/{} from bar {}{}",
                    m.time.beats,
                    m.time.beat_type,
                    m.number,
                    if score.visits(um.measure) > 1 {
                        format!(" (pass {})", um.pass)
                    } else {
                        String::new()
                    }
                ));
            }
            // Clicks fall on the bar's beats. A short opening bar holds the
            // end of its time signature, so its beats are counted from where
            // a full bar would have started, and it may start between them.
            let missing = pickup(m);
            let beat_len = m.time.beat_len();
            let mut j = (missing / beat_len).ceil().to_integer();
            while beat_len * Q::from_integer(j) < missing + m.duration {
                clicks.push(Click {
                    at: at(bar_q + beat_len * Q::from_integer(j) - missing),
                    n: j as u32 + 1,
                });
                j += 1;
            }
            CueBar {
                measure: um.measure,
                bar: score.measure_label(um.measure).to_string(),
                pass: um.pass,
                beats: m.time.beats,
                beat_type: m.time.beat_type,
                start: at(bar_q),
            }
        })
        .collect();
    for (q, bpm) in score.tempo_changes(l.segment.start, l.segment.end) {
        // Where the marking falls, by unfolded measure.
        let u = (l.segment.start..=l.segment.end)
            .rev()
            .find(|&u| score.unfolded_start[u] - seg_start <= q)
            .unwrap_or(l.segment.start);
        let pos = score.position(u, q - (score.unfolded_start[u] - seg_start));
        changes.push(format!("tempo marking {bpm} at {pos}"));
    }
    let last = l.segment.end;
    let length = at(score.unfolded_start[last]
        + score.measures[score.unfolded[last].measure].duration
        - seg_start);
    // A pickup bar starts late: count the beats before it too, and start
    // where it does, which may be between two clicks.
    let lead_beats = pickup(first) / beat_q;
    let pickup_beats = lead_beats.ceil().to_integer() as u32;
    let (count_in_clicks, lead_in) = if count_in_bars == 0 {
        (0, Duration::ZERO)
    } else {
        let whole = count_in_bars * time.beats;
        (
            (whole + pickup_beats).max(1),
            beat.mul_f64(whole as f64 + score::q_to_f64(lead_beats)),
        )
    };

    let expected = l.segment.expected_notes(score);
    let first_notes = expected.first().map(|n| n.onset).map(|onset| {
        let chord: Vec<_> = expected.iter().filter(|n| n.onset == onset).collect();
        let hand = |h: Hand| {
            let ps: Vec<String> = chord
                .iter()
                .filter(|n| n.hand == h)
                .map(|n| pitch_name(n.pitch))
                .collect();
            (!ps.is_empty()).then(|| format!("{} {}", h.short(), ps.join(" ")))
        };
        FirstNotes {
            position: chord[0].position.to_string(),
            after_rest: onset > Q::from_integer(0),
            hands: [hand(Hand::Right), hand(Hand::Left)]
                .into_iter()
                .flatten()
                .collect(),
        }
    });
    Cue {
        heading: format!(
            "Segment {}: {}, {}{}",
            l.row.id,
            score.title,
            l.segment.describe(score),
            match l.segment.hands.only() {
                Some(h) => format!(", {h} hand"),
                None => String::new(),
            }
        ),
        beats: time.beats,
        beat_type: time.beat_type,
        target_bpm,
        first: first_notes,
        beat,
        beats_per_bar: time.beats.max(1),
        count_in_clicks,
        lead_in,
        count_in_bars,
        pickup_beats,
        range: expected
            .iter()
            .map(|n| n.pitch)
            .min()
            .zip(expected.iter().map(|n| n.pitch).max()),
        bars,
        length,
        first_onset: expected.first().map_or(Duration::ZERO, |n| at(n.onset)),
        onsets: onsets(&expected, l.segment.start, at),
        grace_notes: score
            .grace_notes
            .iter()
            .filter(|g| {
                (l.segment.start..=l.segment.end).any(|u| score.unfolded[u].measure == g.measure)
            })
            .copied()
            .collect(),
        clicks,
        after: (
            Duration::from_secs_f64(map.last_spq() * score::q_to_f64(meter.beat_len())),
            meter.beats.max(1),
        ),
        changes,
    }
}

/// How much of a full bar a short opening bar leaves out before it.
fn pickup(m: &score::Measure) -> Q {
    if m.implicit && m.duration < m.time.measure_len() {
        m.time.measure_len() - m.duration
    } else {
        Q::from_integer(0)
    }
}

/// The expected notes grouped by onset, in order.
/// `first` is the segment's first unfolded measure.
fn onsets(
    expected: &[score::ExpectedNote],
    first: usize,
    at: impl Fn(Q) -> Duration,
) -> Vec<CueOnset> {
    let mut out: Vec<(Q, CueOnset)> = Vec::new();
    for n in expected {
        match out.last_mut() {
            Some((q, o)) if *q == n.onset => {
                o.pitches.push(n.pitch);
                o.notes.push(n.occurrence.note);
            }
            _ => out.push((
                n.onset,
                CueOnset {
                    at: at(n.onset),
                    pitches: vec![n.pitch],
                    notes: vec![n.occurrence.note],
                    bar: n.position.unfolded_measure.saturating_sub(first),
                },
            )),
        }
    }
    out.into_iter().map(|(_, o)| o).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::loaded;

    #[test]
    fn cue_names_the_first_notes_and_counts_one_bar() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../repertoire/scores/schumann-op68-18.musicxml"
        ))
        .unwrap();
        let l = loaded(&xml, "5-8");
        let c = cue(&l, 120.0, 1);
        let lines = c.lines();
        // 6/8 counts in eighths: one bar is six clicks.
        assert_eq!(c.count_in_clicks, 6);
        assert_eq!(c.beats_per_bar, 6);
        assert_eq!(c.beat, Duration::from_millis(250));
        assert!(lines[0].ends_with("bars 5–8, first time"), "{lines:?}");
        assert!(
            lines
                .iter()
                .any(|l| l == "First notes at bar 5 beat 1 (pass 1): RH D4 B4 · LH G3"),
            "{lines:?}"
        );
        assert_eq!(cue(&l, 120.0, 0).count_in_clicks, 0);
        // Four 6/8 bars at 120 quarters: a bar every 1.5 s, 6 s in all.
        let bars: Vec<_> = c
            .bars
            .iter()
            .map(|b| (b.bar.as_str(), b.pass, b.start.as_millis()))
            .collect();
        assert_eq!(
            bars,
            [("5", 1, 0), ("6", 1, 1500), ("7", 1, 3000), ("8", 1, 4500)]
        );
        assert_eq!(c.length, Duration::from_secs(6));
        assert_eq!(c.first_onset, Duration::ZERO);
        assert_eq!(cue(&l, 120.0, 2).count_in_clicks, 12);

        // The left hand alone: only its notes are named and ranged.
        let mut left = l;
        left.segment.hands = score::Hands::Left;
        let c = cue(&left, 72.0, 1);
        let lines = c.lines();
        assert!(
            lines[0].ends_with("bars 5–8, first time, left hand"),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l == "First notes at bar 5 beat 1 (pass 1): LH G3"),
            "{lines:?}"
        );
        assert!(c.range.unwrap().1 < 72, "{:?}", c.range);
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
        // The pickup's one beat, then a full bar.
        assert_eq!(c.bars[1].start, Duration::from_secs_f64(60.0 / 90.0));
        assert_eq!(c.length, Duration::from_secs_f64(4.0 * 60.0 / 90.0));
        assert_eq!(
            c.tempo_line(),
            "3/4 at 90 quarter notes per minute; count-in: 5 beats"
        );
    }

    #[test]
    fn clicks_follow_each_bars_time_signature() {
        // 4/4, then 3/4 from bar 2, at 60 quarters a minute.
        let xml = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration></note></measure>
<measure number="2"><attributes><time><beats>3</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>3</duration></note></measure>
</part></score-partwise>"#;
        let c = cue(&loaded(xml, "1-2"), 60.0, 1);
        assert_eq!(c.count_in_clicks, 4);
        let n: Vec<u32> = c.clicks.iter().map(|k| k.n).collect();
        assert_eq!(n, [1, 2, 3, 4, 1, 2, 3]);
        assert_eq!(c.clicks[6].at, Duration::from_secs(6));
        let meters: Vec<_> = c.bars.iter().map(|b| (b.beats, b.beat_type)).collect();
        assert_eq!(meters, [(4, 4), (3, 4)]);
        assert_eq!(c.length, Duration::from_secs(7));
        // After the last bar the clicks go on in 3/4.
        assert_eq!(
            c.click(7),
            Click {
                at: Duration::from_secs(7),
                n: 1
            }
        );
        assert_eq!(c.click(9).n, 3);
        assert_eq!(c.click(10).n, 1);
        assert!(c.lines().iter().any(|l| l == "Changes: 3/4 from bar 2"));
    }

    #[test]
    fn a_tempo_marking_inside_the_segment_changes_its_timing() {
        // Marked 60, then 120 from bar 2; played at a target of 90.
        let tempo = |bpm: u32| {
            format!(
                r#"<direction><direction-type><words>T</words></direction-type><sound tempo="{bpm}"/></direction>"#
            )
        };
        let xml = format!(
            r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>{}
<note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration></note></measure>
<measure number="2">{}<note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration></note></measure>
<measure number="3"><note><pitch><step>E</step><octave>4</octave></pitch><duration>2</duration></note></measure>
</part></score-partwise>"#,
            tempo(60),
            tempo(120)
        );
        let close = |a: Duration, secs: f64| (a.as_secs_f64() - secs).abs() < 1e-9;
        let l = loaded(&xml, "1-3");
        let c = cue(&l, 90.0, 1);
        // Bar 1 at 90 (two thirds of a second a beat), then twice as fast.
        let beat = 60.0 / 90.0;
        assert!(close(c.beat, beat));
        assert!(close(c.bars[1].start, 2.0 * beat));
        assert!(close(c.bars[2].start, 3.0 * beat), "{:?}", c.bars);
        assert!(close(c.length, 4.0 * beat));
        assert!(close(c.onsets[2].at, 3.0 * beat));
        assert!(close(c.clicks[3].at, 2.5 * beat));
        assert!(c
            .lines()
            .iter()
            .any(|l| l == "Changes: tempo marking 120 at bar 2 beat 1"));
        // A segment that starts after the change takes its target as is.
        let c = cue(&loaded(&xml, "2-3"), 90.0, 1);
        assert!(close(c.bars[1].start, beat * 2.0));
    }

    #[test]
    fn a_pickup_shorter_than_a_beat_starts_between_clicks() {
        // 4/4 with an eighth-note pickup, at 60 quarters a minute.
        let xml = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="0" implicit="yes"><attributes><divisions>2</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>B</step><octave>3</octave></pitch><duration>1</duration></note></measure>
<measure number="1"><note><pitch><step>C</step><octave>4</octave></pitch><duration>8</duration></note></measure>
</part></score-partwise>"#;
        let c = cue(&loaded(xml, "0-1"), 60.0, 1);
        // A bar, then the pickup bar's four beats; the segment starts on
        // the "and" of the last.
        assert_eq!(c.count_in_clicks, 8);
        assert_eq!(c.lead_in, Duration::from_millis(7500));
        assert_eq!(
            c.tempo_line(),
            "4/4 at 60 quarter notes per minute; count-in: 8 beats"
        );
        // No click in the pickup; bar 1's beats from half a beat in.
        let clicks: Vec<_> = c.clicks.iter().map(|k| (k.at.as_millis(), k.n)).collect();
        assert_eq!(clicks, [(500, 1), (1500, 2), (2500, 3), (3500, 4)]);
        assert_eq!(c.click(0).n, 1);

        // A quarter-note pickup keeps a whole number of beats.
        let quarter = xml.replace("<duration>1</duration>", "<duration>2</duration>");
        let c = cue(&loaded(&quarter, "0-1"), 60.0, 1);
        assert_eq!((c.count_in_clicks, c.lead_in), (7, Duration::from_secs(7)));
        assert_eq!((c.clicks[0].at, c.clicks[0].n), (Duration::ZERO, 4));
    }

    #[test]
    fn the_count_in_keeps_the_target_tempo_through_an_early_tempo_marking() {
        // 2/2: a beat is a half note, and the tempo changes a quarter in.
        let xml = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>2</beats><beat-type>2</beat-type></time></attributes>
<direction><sound tempo="60"/></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration></note>
<direction><sound tempo="120"/></direction>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>3</duration></note></measure>
</part></score-partwise>"#;
        let c = cue(&loaded(xml, "1"), 60.0, 1);
        assert_eq!(c.beat, Duration::from_secs(2));
        assert_eq!(c.lead_in, Duration::from_secs(4));
    }
}
