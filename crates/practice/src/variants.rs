//! Hand and tempo variants of a segment: right or left hand alone, and 80 %
//! or 60 % of the target tempo. Each is an item of its own, with its own
//! takes, that points at the segment it was made from (both hands at full
//! tempo) and takes its name and target tempo from it.
//!
//! The variants are steps of one acquisition ladder (see docs/DESIGN.md);
//! only the base segment is meant to enter retention. A whole piece (a
//! chain) has them too, to be picked by hand in Free play; they are
//! segments, so they hash as they did when the whole piece was one.

use crate::pipeline::{now, stored_score};
use anyhow::Result;
use score::{Hands, Score, Segment};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use store::{ItemType, NewSegment, SegmentRow, Store};

/// Tempo steps as a share of the base segment's target, fastest first.
pub const TEMPO_STEPS: [u32; 3] = [100, 80, 60];

/// How many variants a segment with notes in both hands has: every hand
/// at every tempo step, but for the segment itself.
const ALL_VARIANTS: usize = Hands::ALL.len() * TEMPO_STEPS.len() - 1;

pub use store::{scaled_bpm, variant_label as label};

/// Whether an item gets hand and tempo variants: a segment or a chain
/// that is not itself a variant.
pub fn has_variants(item: &SegmentRow) -> bool {
    item.is_base() && matches!(item.item_type, ItemType::Segment | ItemType::Chain)
}

/// Define every variant of `base` that has notes to play: up to eight rows
/// besides the base. Defining them again returns the rows already there.
pub fn define_variants(st: &Store, score: &Score, base: &SegmentRow) -> Result<Vec<SegmentRow>> {
    let mut out = Vec::new();
    if !has_variants(base) {
        return Ok(out);
    }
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
                    item_type: ItemType::Segment,
                    parent_id: Some(base.id),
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
    ensure_variants_among(st, &st.segments()?)
}

/// [`ensure_variants`], with every segment in the log already read.
pub fn ensure_variants_among(st: &Store, all: &[SegmentRow]) -> Result<usize> {
    let before = all.len();
    // A base with every variant has nothing to add: only the others need
    // their score read to see which hands have notes.
    let mut defined: HashMap<i64, HashSet<(Hands, u32)>> = HashMap::new();
    for v in all {
        if let Some(base) = v.parent_id {
            defined
                .entry(base)
                .or_default()
                .insert((v.hands, v.tempo_percent));
        }
    }
    let complete =
        |base: &SegmentRow| defined.get(&base.id).map_or(0, HashSet::len) >= ALL_VARIANTS;
    let mut scores: BTreeMap<String, Arc<Score>> = BTreeMap::new();
    let mut looked = false;
    for base in all.iter().filter(|s| has_variants(s) && !complete(s)) {
        looked = true;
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
    if !looked {
        return Ok(0);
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
        st.put_score(&score.revision, &score.title, None, &xml, "now")
            .unwrap();
        // A log from before variants, and before segments kept their score
        // reader version: the base segment alone.
        let seg = Segment::resolve(&score, "5-8").unwrap();
        let (base, _) = st
            .put_segment(
                &NewSegment {
                    item_type: ItemType::Segment,
                    parent_id: None,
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
        assert!(rows[1..].iter().all(|r| r.parent_id == Some(base.id)));
    }
}
