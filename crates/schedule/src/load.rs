//! Gathering the learner's [`Input`] from the event log: the adapter
//! between `store` and `practice`'s history on one side and the pure
//! [`learner`] on the other.

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use eval::Rating;
use learner::{rebuild, At, Bars, Input, ItemDef, ItemKind, Learner, Step, TakeRecord};
use std::collections::{BTreeMap, HashMap};
use store::{ItemType, Store, TakeOutcome};

/// The written measures of unfolded measures `start` to `end`, ascending,
/// each once.
fn written(score: &score::Score, start: usize, end: usize) -> Vec<usize> {
    let measures: std::collections::BTreeSet<usize> = score
        .unfolded
        .iter()
        .skip(start)
        .take((end + 1).saturating_sub(start))
        .map(|u| u.measure)
        .collect();
    measures.into_iter().collect()
}

/// The learning state of the log at `at`.
pub fn load(st: &Store, at: At) -> Result<Learner> {
    Ok(rebuild(&gather(st)?, at))
}

/// Everything [`rebuild`] reads from the log: the items, every piece's
/// status, every take with its cold-review decision and credit made again
/// from the whole log (`practice::history::rebuild`), and the grades the
/// player corrected.
pub fn gather(st: &Store) -> Result<Input> {
    let chains = st.chains()?;
    let rows = st.segments()?;
    let kinds: HashMap<i64, ItemKind> = rows
        .iter()
        .filter(|r| r.is_base())
        .filter_map(|r| {
            let kind = if chains.contains_key(&r.id) {
                ItemKind::Chain
            } else {
                match r.item_type {
                    ItemType::Segment | ItemType::Seam => ItemKind::Segment,
                    ItemType::Chain => ItemKind::Chain,
                    _ => return None,
                }
            };
            Some((r.id, kind))
        })
        .collect();
    // Each score as each reader version read it, for the written bars of
    // the items defined under that version.
    let mut scores: HashMap<(String, u32), Option<score::Score>> = HashMap::new();
    let items = rows
        .iter()
        .filter_map(|r| {
            let kind = *kinds.get(&r.parent_id.unwrap_or(r.id))?;
            let score = scores
                .entry((r.score_revision.clone(), r.parser_version))
                .or_insert_with(|| {
                    practice::pipeline::stored_score_as(st, &r.score_revision, r.parser_version)
                        .ok()
                });
            Some(ItemDef {
                id: r.id,
                kind,
                parent: r.parent_id,
                step: Step::new(r.hands, r.tempo_percent),
                piece: r.score_revision.clone(),
                archived: r.archived,
                prerequisites: chains.get(&r.id).cloned().unwrap_or_default(),
                bars: Bars::new(r.unfolded_start, r.unfolded_end),
                written: score
                    .as_ref()
                    .map(|s| written(s, r.unfolded_start, r.unfolded_end))
                    .unwrap_or_default(),
            })
        })
        .collect();
    let piece_rows = st.pieces()?;
    let piece_order = piece_rows
        .iter()
        .map(|p| p.score_revision.clone())
        .collect();
    let pieces = piece_rows
        .into_iter()
        .map(|p| (p.score_revision, p.status))
        .collect();

    let outcomes: HashMap<i64, TakeOutcome> = st
        .take_outcomes()?
        .into_iter()
        .map(|o| (o.take_id, o))
        .collect();
    let mut takes = Vec::new();
    for h in practice::history::rebuild(st)? {
        let Ok(day) = h.practice_day.parse::<NaiveDate>() else {
            continue;
        };
        // A time that cannot be read sorts first, as `practice::history`
        // orders it, so both rebuilds take the takes in the same order.
        let at = DateTime::parse_from_rfc3339(&h.recorded_at)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(DateTime::<Utc>::MIN_UTC);
        let outcome = outcomes.get(&h.take_id);
        let (right_errors, left_errors) = outcome
            .map(|o| hand_errors(&o.findings))
            .unwrap_or_default();
        takes.push(TakeRecord {
            take_id: h.take_id,
            item_id: h.segment_id,
            at,
            day,
            rating: h.rating.as_deref().and_then(parse_rating),
            guidance: h.guidance,
            reached_end: h.reached_end,
            played: h.played,
            cold_review: h.cold_review,
            credit: h.indirect_credit,
            right_errors,
            left_errors,
            accuracy: outcome
                .filter(|o| o.notes_expected > 0)
                .map(|o| o.notes_correct as f64 / o.notes_expected as f64),
            duration_ms: outcome.map(|o| o.duration_ms).unwrap_or_default(),
        });
    }
    // The player's corrections of the evaluator's grade.
    let corrections = st
        .grade_corrections()?
        .into_iter()
        .filter_map(|(take, r)| Some((take, parse_rating(&r)?)))
        .collect();
    Ok(Input {
        items,
        pieces,
        piece_order,
        takes,
        corrections,
    })
}

fn parse_rating(s: &str) -> Option<Rating> {
    serde_json::from_value(serde_json::Value::String(s.to_ascii_lowercase())).ok()
}

/// Wrong and missed notes in each hand, from an evaluation's findings. Read
/// loosely, so findings saved by an older evaluator still count.
fn hand_errors(findings: &str) -> (u32, u32) {
    let Ok(serde_json::Value::Array(all)) = serde_json::from_str(findings) else {
        return (0, 0);
    };
    let mut by_hand: BTreeMap<&str, u32> = BTreeMap::new();
    for f in &all {
        let kind = f.get("kind").and_then(|k| k.as_str());
        if matches!(kind, Some("wrong_note" | "missed_note")) {
            if let Some(hand) = f.get("hand").and_then(|h| h.as_str()) {
                *by_hand.entry(hand).or_default() += 1;
            }
        }
    }
    (
        by_hand.get("right").copied().unwrap_or(0),
        by_hand.get("left").copied().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_counted_by_hand() {
        let findings = r#"[
            {"kind": "wrong_note", "hand": "left", "written": 60, "played": 61},
            {"kind": "missed_note", "hand": "left"},
            {"kind": "missed_note", "hand": "right"},
            {"kind": "extra_note", "played": 70},
            {"kind": "stop"}
        ]"#;
        assert_eq!(hand_errors(findings), (1, 2));
        assert_eq!(hand_errors("not json"), (0, 0));
    }

    #[test]
    fn ratings_are_read_from_the_log() {
        assert_eq!(parse_rating("good"), Some(Rating::Good));
        assert_eq!(parse_rating("Again"), Some(Rating::Again));
        assert_eq!(parse_rating("meh"), None);
    }
}
