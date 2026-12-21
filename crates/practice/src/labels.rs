//! Annotated events, from corpus files or the synthetic sweep, and how they
//! are matched one to one against the evaluator's findings.

use eval::Finding;
use midi_io::{parse_pitch, pitch_name};
use score::Hand;
use serde::{Deserialize, Serialize};

/// An event someone expects at a score position.
///
/// `beat` and `pass` are optional: an annotation that names only the bar
/// matches any beat in it, and a bar that is not repeated needs no pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Annotated {
    /// `wrong_note`, `missed_note`, `extra_note`, `pitch` (any of those
    /// three), `hesitation`, `stop` or `restart`.
    pub kind: String,
    pub bar: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played: Option<String>,
}

/// A finding's hand, written pitch and played pitch, where it has them.
fn note_parts(f: &Finding) -> (Option<Hand>, Option<u8>, Option<u8>) {
    match f {
        Finding::WrongNote {
            hand,
            written,
            played,
            ..
        } => (Some(*hand), Some(*written), Some(*played)),
        Finding::MissedNote { hand, written, .. } => (Some(*hand), Some(*written), None),
        Finding::ExtraNote { played, .. } => (None, None, Some(*played)),
        _ => (None, None, None),
    }
}

fn kind_matches(want: &str, got: &str) -> bool {
    want == got || (want == "pitch" && matches!(got, "wrong_note" | "missed_note" | "extra_note"))
}

impl Annotated {
    /// The finding as an annotation precise enough to match only it: its
    /// kind, position, hand and pitches.
    pub fn from_finding(f: &Finding) -> Annotated {
        let p = f.position();
        let (hand, written, played) = note_parts(f);
        Annotated {
            kind: f.kind().to_string(),
            bar: p.bar.clone(),
            beat: Some(p.beat),
            pass: p.repeated.then_some(p.pass),
            hand: hand.map(|h| h.to_string()),
            written: written.map(pitch_name),
            played: played.map(pitch_name),
        }
    }

    /// `wrong note at bar 3 beat 2 (pass 2)`: its kind and position.
    pub fn describe(&self) -> String {
        let mut s = format!("{} at bar {}", self.kind.replace('_', " "), self.bar);
        if let Some(b) = self.beat {
            s += &format!(" beat {}", score::fmt_beat(b));
        }
        if let Some(p) = self.pass {
            s += &format!(" (pass {p})");
        }
        s
    }

    /// [`Annotated::describe`] with the hand and pitches it names:
    /// `wrong note at bar 3 beat 2 right hand (E4 played as F4)`.
    pub fn describe_in_full(&self) -> String {
        let mut s = self.describe();
        if let Some(h) = &self.hand {
            s += &format!(" {h} hand");
        }
        match (&self.written, &self.played) {
            (Some(w), Some(p)) => s += &format!(" ({w} played as {p})"),
            (Some(w), None) => s += &format!(" ({w})"),
            (None, Some(p)) => s += &format!(" ({p})"),
            _ => {}
        }
        s
    }

    /// Whether `f` is this event. `beat_tolerance` is in beats.
    pub fn matches(&self, f: &Finding, beat_tolerance: f64) -> bool {
        let p = f.position();
        if !kind_matches(&self.kind, f.kind())
            || p.bar != self.bar
            || self
                .beat
                .is_some_and(|b| (p.beat - b).abs() > beat_tolerance)
            || self.pass.is_some_and(|pass| p.pass != pass)
        {
            return false;
        }
        let pitch_ok = |want: &Option<String>, got: Option<u8>| match (want, got) {
            (None, _) => true,
            (Some(w), Some(g)) => parse_pitch(w) == Some(g),
            (Some(_), None) => false,
        };
        let (hand, written, played) = note_parts(f);
        let hand_ok = match (&self.hand, hand) {
            (None, _) => true,
            (Some(w), Some(h)) => {
                w.eq_ignore_ascii_case(&h.to_string()) || w.eq_ignore_ascii_case(h.short())
            }
            (Some(_), None) => false,
        };
        hand_ok && pitch_ok(&self.written, written) && pitch_ok(&self.played, played)
    }
}

/// `wrong note at bar 3 beat 2 (pass 2)`: where a finding is, as
/// [`Annotated::describe`] puts it.
pub fn describe_finding(f: &Finding) -> String {
    Annotated::from_finding(f).describe()
}

/// Match annotations to findings one to one, most specific annotations
/// first. Returns (unmatched annotations, unmatched findings).
pub fn match_events<'a>(
    want: &'a [Annotated],
    got: &'a [Finding],
    beat_tolerance: f64,
) -> (Vec<&'a Annotated>, Vec<&'a Finding>) {
    let mut order: Vec<&Annotated> = want.iter().collect();
    // A bar-only "pitch" note should not take the finding a precise one needs.
    order.sort_by_key(|a| {
        (a.beat.is_none() as u8 + a.pass.is_none() as u8 + (a.kind == "pitch") as u8,)
    });
    let mut used = vec![false; got.len()];
    let mut missing = Vec::new();
    for a in order {
        match (0..got.len()).find(|&i| !used[i] && a.matches(&got[i], beat_tolerance)) {
            Some(i) => used[i] = true,
            None => missing.push(a),
        }
    }
    let extra = got
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(f, _)| f)
        .collect();
    (missing, extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use score::{Hand, NoteId, OccurrenceId, Position};

    fn at(bar: &str, beat: f64, pass: u32, repeated: bool) -> Position {
        Position {
            bar: bar.into(),
            beat,
            pass,
            repeated,
            unfolded_measure: 0,
        }
    }

    fn findings() -> Vec<Finding> {
        let occ = OccurrenceId {
            note: NoteId(1),
            pass: 2,
        };
        vec![
            Finding::WrongNote {
                position: at("3", 2.0, 2, true),
                hand: Hand::Right,
                occurrence: occ,
                written: 64,
                played: 65,
                t_ms: 0.0,
            },
            Finding::MissedNote {
                position: at("3", 2.0, 2, true),
                hand: Hand::Left,
                occurrence: occ,
                written: 48,
            },
            Finding::ExtraNote {
                position: at("4", 1.5, 1, false),
                played: 70,
                t_ms: 0.0,
            },
            Finding::Hesitation {
                position: at("5", 1.0, 1, false),
                gap_ms: 0.0,
                expected_ms: 0.0,
                excess_ms: 0.0,
                excess_quarters: 0.0,
            },
            Finding::Stop {
                position: at("6", 3.0, 1, false),
                gap_ms: None,
            },
            Finding::Restart {
                position: at("1", 1.0, 1, false),
                t_ms: 0.0,
                notes: 3,
            },
        ]
    }

    #[test]
    fn a_finding_as_an_annotation_matches_only_itself() {
        let fs = findings();
        for (i, f) in fs.iter().enumerate() {
            let a = Annotated::from_finding(f);
            for (j, g) in fs.iter().enumerate() {
                assert_eq!(
                    a.matches(g, 0.0),
                    i == j,
                    "{} against {}",
                    a.describe(),
                    describe_finding(g)
                );
            }
            // It survives the trip through the store.
            let back: Annotated =
                serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
            assert_eq!(back, a);
        }
        let all: Vec<Annotated> = fs.iter().map(Annotated::from_finding).collect();
        let (missing, extra) = match_events(&all, &fs, 0.0);
        assert!(missing.is_empty() && extra.is_empty());
    }
}
