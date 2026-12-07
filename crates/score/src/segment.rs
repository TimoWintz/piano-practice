//! Segments: ranges of the unfolded score, and the notes they expect.

use crate::{Hand, Hands, OccurrenceId, Position, Score, Unsupported, Q};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A range of unfolded measures (inclusive on both ends).
///
/// Resolved from a spec such as `5-8`, `1.2-4.2` or `all`. `A-B` runs from
/// the first visit of bar `A` to the next visit of bar `B`: bars 5–8 inside a
/// repeated section are played once, while a range that runs past a repeat
/// sign includes the repeat. `A.p` names pass `p` of bar `A`
/// explicitly. `uN-uM` gives 1-based unfolded bars. `hands` limits the
/// expected notes to one hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub spec: String,
    pub start: usize,
    pub end: usize,
    #[serde(default)]
    pub hands: Hands,
}

/// A note attack the player is expected to make in a segment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpectedNote {
    pub occurrence: OccurrenceId,
    pub pitch: u8,
    pub hand: Hand,
    /// Onset in quarters from the start of the segment.
    pub onset: Q,
    /// Sounding duration in quarters, including ties.
    pub duration: Q,
    pub staccato: bool,
    /// Written measure index.
    pub measure: usize,
    pub position: Position,
}

fn parse_endpoint(s: &str) -> Result<(String, Option<u32>)> {
    let s = s.trim();
    if s.is_empty() {
        bail!("empty bar in segment");
    }
    match s.rsplit_once('.') {
        Some((bar, pass)) if pass.chars().all(|c| c.is_ascii_digit()) && !pass.is_empty() => {
            Ok((bar.to_string(), Some(pass.parse()?)))
        }
        _ => Ok((s.to_string(), None)),
    }
}

impl Segment {
    pub fn resolve(score: &Score, spec: &str) -> Result<Segment> {
        let n = score.unfolded.len();
        if n == 0 {
            bail!("the score has no measures");
        }
        let spec_t = spec.trim();
        if spec_t.eq_ignore_ascii_case("all") {
            return Ok(Segment {
                spec: spec_t.to_string(),
                start: 0,
                end: n - 1,
                hands: Hands::Both,
            });
        }
        let (a, b) = match spec_t.split_once('-') {
            Some((a, b)) => (a, b),
            None => (spec_t, spec_t),
        };
        if a.starts_with('u') && b.starts_with('u') {
            let s: usize = a[1..].parse()?;
            let e: usize = b[1..].parse()?;
            if s == 0 || e < s || e > n {
                bail!("unfolded bars must be within u1-u{n}");
            }
            return Ok(Segment {
                spec: spec_t.to_string(),
                start: s - 1,
                end: e - 1,
                hands: Hands::Both,
            });
        }
        let (a_bar, a_pass) = parse_endpoint(a)?;
        let (b_bar, b_pass) = parse_endpoint(b)?;
        let label = |u: usize| score.measure_label(score.unfolded[u].measure);
        let start = (0..n)
            .find(|&u| label(u) == a_bar && a_pass.is_none_or(|p| score.unfolded[u].pass == p))
            .ok_or_else(|| anyhow!("bar {a} is not in the score"))?;
        let end = match b_pass {
            Some(p) => (start..n).find(|&u| label(u) == b_bar && score.unfolded[u].pass == p),
            None => (start..n).find(|&u| label(u) == b_bar),
        }
        .ok_or_else(|| anyhow!("bar {b} does not follow bar {a} in the score"))?;
        Ok(Segment {
            spec: spec_t.to_string(),
            start,
            end,
            hands: Hands::Both,
        })
    }

    pub fn unfolded_len(&self) -> usize {
        self.end - self.start + 1
    }

    pub fn written_measures(&self, score: &Score) -> BTreeSet<usize> {
        (self.start..=self.end)
            .map(|u| score.unfolded[u].measure)
            .collect()
    }

    /// Unsupported notation inside the segment, or affecting the whole score.
    pub fn unsupported(&self, score: &Score) -> Vec<Unsupported> {
        let ms = self.written_measures(score);
        score
            .unsupported
            .iter()
            .filter(|u| u.measure.is_none_or(|m| ms.contains(&m)))
            .cloned()
            .collect()
    }

    /// Length of the segment in quarters.
    pub fn length(&self, score: &Score) -> Q {
        (self.start..=self.end)
            .map(|u| score.measures[score.unfolded[u].measure].duration)
            .sum()
    }

    /// For people: `bars 1–4`, `bars 5–8, first time`, or
    /// `bar 1 (first time) to bar 16 (second time), 32 bars`.
    pub fn describe(&self, score: &Score) -> String {
        let s = score.position(self.start, Q::from_integer(0));
        let e = score.position(self.end, Q::from_integer(0));
        let range = |a: &str, b: &str| {
            if a == b {
                format!("bar {a}")
            } else {
                format!("bars {a}–{b}")
            }
        };
        if !s.repeated && !e.repeated {
            let written = self.written_measures(score).len();
            return if written == self.unfolded_len() {
                range(&s.bar, &e.bar)
            } else {
                format!(
                    "{} with repeats, {} bars",
                    range(&s.bar, &e.bar),
                    self.unfolded_len()
                )
            };
        }
        if s.pass == e.pass && self.written_measures(score).len() == self.unfolded_len() {
            return format!("{}, {}", range(&s.bar, &e.bar), time_word(s.pass));
        }
        format!(
            "bar {}{} to bar {}{}, {} bars",
            s.bar,
            pass_suffix(&s),
            e.bar,
            pass_suffix(&e),
            self.unfolded_len()
        )
    }

    pub fn expected_notes(&self, score: &Score) -> Vec<ExpectedNote> {
        let seg_start = score.unfolded_start[self.start];
        let mut out: Vec<ExpectedNote> = Vec::new();
        // Open ties within the segment: (part, staff, pitch) -> (index in `out`, end onset).
        // Tracking ties directly over the segment's unfolded range ensures:
        // - a tie entering `self.start` from outside is played as a single fresh attack
        //   whose duration covers all continuations inside the segment;
        // - a tie leaving `self.end` does not inflate duration with bars outside the segment;
        // - different passes of a repeat never overwrite each other's tie chains.
        let mut open: std::collections::HashMap<(usize, u32, u8), (usize, Q)> =
            std::collections::HashMap::new();
        for u in self.start..=self.end {
            let um = score.unfolded[u];
            let m_start = score.unfolded_start[u];
            let mut m_notes: Vec<&crate::WrittenNote> = score
                .notes
                .iter()
                .filter(|n| {
                    n.measure == um.measure && n.pitch.is_some() && self.hands.includes(n.hand)
                })
                .collect();
            m_notes.sort_by_key(|n| (n.offset, n.id));
            for n in m_notes {
                let pitch = n.pitch.unwrap();
                let onset = m_start - seg_start + n.offset;
                let key = (n.part, n.staff, pitch);
                let mut continued = false;
                if n.tie_stop {
                    if let Some(&(idx, end)) = open.get(&key) {
                        if end == onset {
                            out[idx].duration += n.duration;
                            continued = true;
                            if n.tie_start {
                                open.insert(key, (idx, onset + n.duration));
                            } else {
                                open.remove(&key);
                            }
                        }
                    }
                }
                if !continued {
                    let idx = out.len();
                    out.push(ExpectedNote {
                        occurrence: OccurrenceId {
                            note: n.id,
                            pass: um.pass,
                        },
                        pitch,
                        hand: n.hand,
                        onset,
                        duration: n.duration,
                        staccato: n.staccato,
                        measure: um.measure,
                        position: score.position(u, n.offset),
                    });
                    if n.tie_start {
                        open.insert(key, (idx, onset + n.duration));
                    } else {
                        open.remove(&key);
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            a.onset
                .cmp(&b.onset)
                .then(a.hand.cmp(&b.hand))
                .then(a.pitch.cmp(&b.pitch))
                .then(a.occurrence.cmp(&b.occurrence))
        });
        // Two voices (or hands) striking the same key at once are one key
        // press: keep the first, sounding as long as the longest.
        let mut kept: Vec<ExpectedNote> = Vec::with_capacity(out.len());
        for n in out {
            match kept
                .iter_mut()
                .rev()
                .take_while(|k| k.onset == n.onset)
                .find(|k| k.pitch == n.pitch)
            {
                Some(k) => k.duration = k.duration.max(n.duration),
                None => kept.push(n),
            }
        }
        kept
    }
}

fn time_word(pass: u32) -> String {
    match pass {
        1 => "first time".into(),
        2 => "second time".into(),
        3 => "third time".into(),
        n => format!("time {n}"),
    }
}

fn pass_suffix(p: &Position) -> String {
    if p.repeated {
        format!(" ({})", time_word(p.pass))
    } else {
        String::new()
    }
}
