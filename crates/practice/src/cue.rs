//! What to tell the player before a take: where the segment starts, which
//! notes come first, and the count-in's rhythm.

use crate::pipeline::Loaded;
use score::{pitch_name, Hand, Q};
use serde::Serialize;
use std::time::Duration;

#[derive(Clone, Debug, Serialize)]
pub struct FirstNotes {
    /// `bar 5 beat 1 (pass 1)`
    pub position: String,
    /// The first note comes after a rest.
    pub after_rest: bool,
    /// `RH C5`, `LH A3`, right hand first.
    pub hands: Vec<String>,
}

/// A bar of the segment in playing order, and when it starts.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CueBar {
    /// Written measure index.
    pub measure: usize,
    /// The bar's number as printed.
    pub bar: String,
    /// 1-based visit of the bar.
    pub pass: u32,
    /// After the segment's first beat, at the target tempo.
    #[serde(with = "secs")]
    pub start: Duration,
}

/// A moment of the segment where notes start, and the pitches struck then.
#[derive(Clone, Debug, PartialEq)]
pub struct CueOnset {
    /// After the segment's first beat, at the target tempo.
    pub at: Duration,
    pub pitches: Vec<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Cue {
    /// `Segment 2: The Reaper's Song, Album for the Young op. 68 no. 18, bars 5–8, first time`
    pub heading: String,
    pub beats: u32,
    pub beat_type: u32,
    pub target_bpm: f64,
    pub first: Option<FirstNotes>,
    #[serde(with = "secs")]
    pub beat: Duration,
    pub beats_per_bar: u32,
    /// Clicks before the first beat of the segment.
    pub count_in_clicks: u32,
    count_in_bars: u32,
    pickup_beats: u32,
    /// Lowest and highest pitch of the segment, for a virtual piano.
    pub range: Option<(u8, u8)>,
    /// The segment's bars in playing order, repeats unfolded.
    pub bars: Vec<CueBar>,
    /// From the segment's first beat to the end of its last bar.
    #[serde(with = "secs")]
    pub length: Duration,
    /// When the first note is due after the segment's first beat (later
    /// than the beat if the segment opens with a rest).
    #[serde(with = "secs")]
    pub first_onset: Duration,
    /// The segment's onsets in order, for following the player.
    #[serde(skip)]
    pub onsets: Vec<CueOnset>,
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
        lines
    }
}

pub fn cue(l: &Loaded, target_bpm: f64, count_in_bars: u32) -> Cue {
    let score = &l.score;
    let first = &score.measures[score.unfolded[l.segment.start].measure];
    let time = first.time;
    let beat_q = time.beat_len();
    let at = |q: Q| Duration::from_secs_f64(score::q_to_f64(q).max(0.0) * 60.0 / target_bpm);
    let beat = at(beat_q);
    let seg_start = score.unfolded_start[l.segment.start];
    let bars = (l.segment.start..=l.segment.end)
        .map(|u| {
            let um = score.unfolded[u];
            CueBar {
                measure: um.measure,
                bar: score.measure_label(um.measure).to_string(),
                pass: um.pass,
                start: at(score.unfolded_start[u] - seg_start),
            }
        })
        .collect();
    let last = l.segment.end;
    let length = at(score.unfolded_start[last]
        + score.measures[score.unfolded[last].measure].duration
        - seg_start);
    // A pickup bar starts late: count the beats before it too.
    let pickup_beats = if first.implicit && first.duration < time.measure_len() {
        score::q_to_f64((time.measure_len() - first.duration) / beat_q).round() as u32
    } else {
        0
    };
    let count_in_clicks = if count_in_bars == 0 {
        0
    } else {
        (count_in_bars * time.beats + pickup_beats).max(1)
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
        onsets: onsets(&expected, at),
    }
}

/// The expected notes grouped by onset, in order.
fn onsets(expected: &[score::ExpectedNote], at: impl Fn(Q) -> Duration) -> Vec<CueOnset> {
    let mut out: Vec<(Q, CueOnset)> = Vec::new();
    for n in expected {
        match out.last_mut() {
            Some((q, o)) if *q == n.onset => o.pitches.push(n.pitch),
            _ => out.push((
                n.onset,
                CueOnset {
                    at: at(n.onset),
                    pitches: vec![n.pitch],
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
}
