//! Hand and tempo variants of a segment: right or left hand alone, and 80 %
//! or 60 % of the target tempo. Each is a segment of its own, with its own
//! takes, made from the base segment (both hands at full tempo).
//!
//! The variants are steps of one acquisition ladder (see docs/DESIGN.md);
//! only the base segment is meant to enter retention.

use crate::pipeline::{now, stored_score};
use anyhow::Result;
use score::{Hands, Score, Segment};
use std::collections::BTreeMap;
use store::{NewSegment, SegmentRow, Store};

/// Tempo steps as a share of the base segment's target, fastest first.
pub const TEMPO_STEPS: [u32; 3] = [100, 80, 60];

/// `right hand at 60%`, `both hands at 80%`, `left hand`; `None` for the
/// base.
pub fn label(hands: Hands, tempo_percent: u32) -> Option<String> {
    let hand = match hands {
        Hands::Both => "both hands",
        Hands::Right => "right hand",
        Hands::Left => "left hand",
    };
    match (hands, tempo_percent) {
        (Hands::Both, 100) => None,
        (_, 100) => Some(hand.to_string()),
        (_, p) => Some(format!("{hand} at {p}%")),
    }
}

/// The base segment's target scaled to a tempo step, to the nearest whole
/// quarter note per minute.
pub fn scaled_bpm(base_bpm: f64, tempo_percent: u32) -> f64 {
    (base_bpm * tempo_percent as f64 / 100.0).round().max(1.0)
}

/// Define every variant of `base` that has notes to play: up to eight rows
/// besides the base. Defining them again returns the rows already there.
pub fn define_variants(st: &Store, score: &Score, base: &SegmentRow) -> Result<Vec<SegmentRow>> {
    let mut out = Vec::new();
    for hands in Hands::ALL {
        let segment = Segment {
            spec: base.spec.clone(),
            start: base.unfolded_start,
            end: base.unfolded_end,
            hands,
        };
        if segment.expected_notes(score).is_empty() {
            continue;
        }
        for pct in TEMPO_STEPS {
            let Some(what) = label(hands, pct) else {
                continue;
            };
            let name = format!("{}, {what}", base.name);
            let (row, _) = st.put_segment(
                &NewSegment {
                    score_revision: &base.score_revision,
                    name: &name,
                    spec: &base.spec,
                    unfolded_start: base.unfolded_start,
                    unfolded_end: base.unfolded_end,
                    target_bpm: scaled_bpm(base.target_bpm, pct),
                    hands,
                    tempo_percent: pct,
                    parser_version: base.parser_version,
                    unfolded_bars: base.unfolded_bars.as_deref(),
                },
                &now(),
            )?;
            out.push(row);
        }
    }
    Ok(out)
}

/// Give every base segment in the log its variants, for logs made before
/// variants existed. Returns how many rows were added.
pub fn ensure_variants(st: &Store) -> Result<usize> {
    let all = st.segments()?;
    let before = all.len();
    let mut scores: BTreeMap<String, Score> = BTreeMap::new();
    for base in all.iter().filter(|s| s.is_base()) {
        if !scores.contains_key(&base.score_revision) {
            let score = stored_score(st, &base.score_revision)?;
            scores.insert(base.score_revision.clone(), score);
        }
        let score = &scores[&base.score_revision];
        if base.unfolded_end >= score.unfolded.len() {
            continue;
        }
        define_variants(st, score, base)?;
    }
    Ok(st.segments()?.len() - before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repertoire;

    #[test]
    fn labels_and_tempos() {
        assert_eq!(label(Hands::Both, 100), None);
        assert_eq!(label(Hands::Right, 100).unwrap(), "right hand");
        assert_eq!(label(Hands::Both, 80).unwrap(), "both hands at 80%");
        assert_eq!(label(Hands::Left, 60).unwrap(), "left hand at 60%");
        assert_eq!(scaled_bpm(92.0, 60), 55.0);
        assert_eq!(scaled_bpm(92.0, 80), 74.0);
    }

    #[test]
    fn ensure_variants_backfills_bases_once() {
        let st = Store::open_in_memory().unwrap();
        let p = &repertoire::pick(&["schumann-op68-18".into()], false).unwrap()[0];
        let (score, xml) = repertoire::score_of(p).unwrap();
        st.put_score(&score.revision, &score.title, None, xml, "now")
            .unwrap();
        // A log from before variants, and before segments kept their score
        // reader version: the base segment alone.
        let seg = Segment::resolve(&score, "5-8").unwrap();
        let (base, _) = st
            .put_segment(
                &NewSegment {
                    score_revision: &score.revision,
                    name: "Reaper's Song, bars 5-8",
                    spec: "5-8",
                    unfolded_start: seg.start,
                    unfolded_end: seg.end,
                    target_bpm: 100.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: 1,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap();
        assert_eq!(ensure_variants(&st).unwrap(), 8);
        assert_eq!(ensure_variants(&st).unwrap(), 0);
        let rows = st.segments().unwrap();
        assert_eq!(rows[0], base);
        let rh60 = rows
            .iter()
            .find(|r| r.hands == Hands::Right && r.tempo_percent == 60)
            .unwrap();
        assert_eq!(rh60.target_bpm, 60.0);
        assert_eq!(rh60.name, "Reaper's Song, bars 5-8, right hand at 60%");
        assert!(rows.iter().all(|r| r.unfolded_start == base.unfolded_start));
        // The variants read the score as their base does.
        assert!(rows
            .iter()
            .all(|r| r.parser_version == 1 && r.unfolded_bars.is_none()));
    }
}
