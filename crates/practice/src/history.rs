//! Which takes were cold reviews, and what credit each take gives the items
//! it did not practise directly, worked out from the log in the order the
//! takes were played.
//!
//! A cold review is the first contact of the day with its material (see
//! docs/DESIGN.md, Two regimes). Material is a written bar in one hand:
//! practising the right hand alone leaves the left hand of those bars cold.
//! The passes of a repeat play the same written bars, so playing pass 1
//! warms pass 2 up. Takes are ordered by when they were recorded, not by
//! when they reached the log, so a take imported late still counts where it
//! was played.
//!
//! Guidance keeps a take from being a cold review, but not from playing its
//! bars: a take with a metronome, or in wait mode, still warms them up.
//!
//! The decisions stored with each evaluation are the ones made when it was
//! saved. [`rebuild`] makes them again from the whole log: that is the
//! history a memory model is fitted on.

use crate::pipeline::{stored_score, stored_score_as};
use anyhow::Result;
use chrono::{DateTime, Utc};
use eval::Passage;
use score::{Hand, Hands, Score, Segment};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use store::{Guidance, SegmentRow, Store, TakeExposure, TakeMode};

/// Written bars (measure indices), each in one hand.
pub type Material = BTreeSet<(usize, Hand)>;

/// Every written bar of a score in each hand that the player has notes in
/// there; an accompaniment part's notes are not the player's.
pub fn playable(score: &Score) -> Material {
    score.played_notes().map(|n| (n.measure, n.hand)).collect()
}

/// The material a take reached: the written bars of its passages, in the
/// hands its segment asks for, where that hand has notes (`playable`). A
/// hand resting through a bar has not played it.
pub fn exposure(passages: &[Passage], hands: Hands, playable: &Material) -> Material {
    let hands: Vec<Hand> = [Hand::Right, Hand::Left]
        .into_iter()
        .filter(|&h| hands.includes(h))
        .collect();
    passages
        .iter()
        .flat_map(|p| p.written_measures.iter())
        .flat_map(|&m| hands.iter().map(move |&h| (m, h)))
        .filter(|bar| playable.contains(bar))
        .collect()
}

/// The material an item asks for: every written bar where its hands have
/// notes.
pub fn material(score: &Score, item: &SegmentRow) -> Material {
    Segment {
        spec: item.spec.clone(),
        start: item.unfolded_start,
        end: item.unfolded_end,
        hands: item.hands,
    }
    .expected_notes(score)
    .iter()
    .map(|n| (n.measure, n.hand))
    .collect()
}

pub use domain::IndirectCredit;

/// Whether a take counts as a cold review, and the credit it gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    pub cold_review: bool,
    /// Why a take meant as cold does not count as the day's cold review.
    pub cold_note: Option<&'static str>,
    pub indirect_credit: Vec<IndirectCredit>,
}

/// When a take was played, for ordering: its recorded time, then its id
/// (a take recorded in the same second as another, or with a time that
/// cannot be read, keeps the order it was saved in).
fn played_at(t: &TakeExposure) -> (Option<DateTime<Utc>>, i64) {
    (
        DateTime::parse_from_rfc3339(&t.recorded_at)
            .ok()
            .map(|d| d.with_timezone(&Utc)),
        t.take_id,
    )
}

/// For one take: whether it is a cold review, why not if it was meant as
/// one, and the material it reached.
type Decision = (bool, Option<&'static str>, Material);

/// The cold-review decision for each take of one score on one day, given
/// the score's [`playable`] bars.
fn decide_day(day: &[&TakeExposure], playable: &Material) -> Result<HashMap<i64, Decision>> {
    let mut order: Vec<&TakeExposure> = day.to_vec();
    order.sort_by_key(|t| played_at(t));
    let mut seen = Material::new();
    let mut out = HashMap::new();
    for t in order {
        let passages: Vec<Passage> = serde_json::from_str(&t.passages)?;
        let mine = exposure(&passages, t.hands, playable);
        let first_contact = mine.is_disjoint(&seen);
        let cold = t.mode == TakeMode::Cold;
        let graded = t.rating.is_some();
        // A cold review is unguided, graded, and the first contact of the day.
        let cold_review = cold && t.guidance == Guidance::None && graded && first_contact;
        let note = match (cold && !cold_review, t.guidance) {
            (false, _) => None,
            (true, Guidance::Wait) => Some("played in wait mode"),
            (true, _) if !graded => Some("the take is ungraded"),
            (true, Guidance::Metronome) => Some("played with a metronome"),
            (true, Guidance::None) => Some("these bars were already played today"),
        };
        seen.extend(mine.iter().copied());
        out.insert(t.take_id, (cold_review, note, mine));
    }
    Ok(out)
}

/// The material of each item on a score that can receive credit: every
/// item that is not a variant. Worked out once per score. Each item's bars
/// are read as the score reader it was defined under read them.
pub fn item_materials(
    st: &Store,
    score: &Score,
    items: &[SegmentRow],
) -> Result<Vec<(i64, Material)>> {
    let mut earlier: HashMap<u32, std::sync::Arc<Score>> = HashMap::new();
    let mut out = Vec::new();
    for i in items
        .iter()
        .filter(|i| i.is_base() && i.score_revision == score.revision)
    {
        let read = if i.parser_version == score.parser_version {
            score
        } else {
            match earlier.entry(i.parser_version) {
                std::collections::hash_map::Entry::Occupied(e) => &*e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    &*e.insert(stored_score_as(st, &score.revision, i.parser_version)?)
                }
            }
        };
        out.push((i.id, material(read, i)));
    }
    Ok(out)
}

/// Credit for the items of `materials` other than the one played, for each
/// whose material the take reached. A variant's take credits its segment.
pub fn credit(materials: &[(i64, Material)], played: i64, mine: &Material) -> Vec<IndirectCredit> {
    materials
        .iter()
        .filter(|(id, theirs)| *id != played && !theirs.is_empty())
        .filter_map(|(id, theirs)| {
            let shared = theirs.intersection(mine).count();
            (shared > 0).then(|| IndirectCredit {
                item_id: *id,
                share: (shared as f64 / theirs.len() as f64 * 1000.0).round() / 1000.0,
            })
        })
        .collect()
}

/// Assess the take `which` among the takes of its score and day, `day`
/// (which must include it).
pub fn assess(st: &Store, score: &Score, day: &[TakeExposure], which: i64) -> Result<Assessment> {
    let refs: Vec<&TakeExposure> = day.iter().collect();
    let decided = decide_day(&refs, &playable(score))?;
    let (cold_review, cold_note, mine) = decided
        .get(&which)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("take {which} is not among the day's takes"))?;
    let played = day
        .iter()
        .find(|t| t.take_id == which)
        .map(|t| t.segment_id)
        .unwrap_or_default();
    let materials = item_materials(st, score, &st.segments_of(&score.revision)?)?;
    Ok(Assessment {
        cold_review,
        cold_note,
        indirect_credit: credit(&materials, played, &mine),
    })
}

/// A take in the rebuilt history.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub take_id: i64,
    /// The item played.
    pub segment_id: i64,
    pub recorded_at: String,
    pub practice_day: String,
    /// The latest evaluation's grade.
    pub rating: Option<String>,
    pub guidance: Guidance,
    /// Whether the take was played to the end of its item: how an
    /// ungraded wait-mode take counts as completed.
    pub reached_end: bool,
    /// Whether it reached any of the player's material: a take abandoned
    /// before its first note did not.
    pub played: bool,
    pub cold_review: bool,
    pub indirect_credit: Vec<IndirectCredit>,
}

/// Every take in the order it was played, with its cold-review decision
/// and its credit made again from the whole log.
pub fn rebuild(st: &Store) -> Result<Vec<HistoryEntry>> {
    rebuild_among(st, &st.segments()?)
}

/// [`rebuild`], with every segment in the log already read.
pub fn rebuild_among(st: &Store, items: &[SegmentRow]) -> Result<Vec<HistoryEntry>> {
    let all = st.take_exposures(None)?;
    let mut days: BTreeMap<(&str, &str), Vec<&TakeExposure>> = BTreeMap::new();
    for t in &all {
        days.entry((t.score_revision.as_str(), t.practice_day.as_str()))
            .or_default()
            .push(t);
    }
    // Each score's playable bars and its items' material, worked out once.
    type PerScore = (Material, Vec<(i64, Material)>);
    let mut scores: HashMap<&str, PerScore> = HashMap::new();
    let mut out = Vec::with_capacity(all.len());
    for ((rev, _), day) in days {
        if !scores.contains_key(rev) {
            let score = stored_score(st, rev)?;
            let materials = item_materials(st, &score, items)?;
            scores.insert(rev, (playable(&score), materials));
        }
        let (bars, materials) = &scores[rev];
        let decided = decide_day(&day, bars)?;
        for t in day {
            let (cold_review, _, mine) = &decided[&t.take_id];
            out.push((
                played_at(t),
                HistoryEntry {
                    take_id: t.take_id,
                    segment_id: t.segment_id,
                    recorded_at: t.recorded_at.clone(),
                    practice_day: t.practice_day.clone(),
                    rating: t.rating.clone(),
                    guidance: t.guidance,
                    reached_end: t.reached_end,
                    played: !mine.is_empty(),
                    cold_review: *cold_review,
                    indirect_credit: credit(materials, t.segment_id, mine),
                },
            ));
        }
    }
    out.sort_by_key(|(at, _)| *at);
    Ok(out.into_iter().map(|(_, e)| e).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use score::Position;

    fn passage(measures: &[usize]) -> String {
        let pos = |m: usize| Position {
            unfolded_measure: m,
            bar: (m + 1).to_string(),
            pass: 1,
            repeated: false,
            beat: 1.0,
        };
        serde_json::to_string(&[Passage {
            from: pos(measures[0]),
            to: pos(*measures.last().unwrap()),
            unfolded_from: measures[0],
            unfolded_to: *measures.last().unwrap(),
            written_measures: measures.to_vec(),
        }])
        .unwrap()
    }

    fn take(id: i64, at: &str, mode: TakeMode, hands: Hands, measures: &[usize]) -> TakeExposure {
        TakeExposure {
            take_id: id,
            segment_id: 1,
            score_revision: "abc".into(),
            practice_day: "2026-12-07".into(),
            recorded_at: at.into(),
            mode,
            guidance: Guidance::None,
            hands,
            passages: passage(measures),
            rating: Some("good".into()),
            reached_end: true,
        }
    }

    /// Both hands have notes in every bar.
    fn everywhere() -> Material {
        (0..20)
            .flat_map(|m| [(m, Hand::Right), (m, Hand::Left)])
            .collect()
    }

    fn cold_with(day: &[TakeExposure], playable: &Material) -> Vec<(i64, bool)> {
        let refs: Vec<_> = day.iter().collect();
        let d = decide_day(&refs, playable).unwrap();
        let mut out: Vec<_> = d.iter().map(|(&id, v)| (id, v.0)).collect();
        out.sort();
        out
    }

    fn cold(day: &[TakeExposure]) -> Vec<(i64, bool)> {
        cold_with(day, &everywhere())
    }

    #[test]
    fn an_accompaniment_part_is_not_the_players_material() {
        // A duet: the primo rests through bar 2 while the secondo plays on.
        let note = |step: &str, octave: u8, staff: u8| {
            format!(
                r#"<note><pitch><step>{step}</step><octave>{octave}</octave></pitch><duration>4</duration><staff>{staff}</staff></note>"#
            )
        };
        let rest = |staff: u8| {
            format!(r#"<note><rest/><duration>4</duration><staff>{staff}</staff></note>"#)
        };
        let back = "<backup><duration>4</duration></backup>";
        let attrs = "<attributes><divisions>1</divisions><staves>2</staves></attributes>";
        let primo = format!(
            r#"<measure number="1">{attrs}{}{back}{}</measure><measure number="2">{}{back}{}</measure>"#,
            note("C", 5, 1),
            note("C", 4, 2),
            rest(1),
            rest(2)
        );
        let secondo = format!(
            r#"<measure number="1">{attrs}{}{back}{}</measure><measure number="2">{}{back}{}</measure>"#,
            note("C", 3, 1),
            note("C", 2, 2),
            note("D", 3, 1),
            note("D", 2, 2)
        );
        let xml = format!(
            r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"><part-name>Primo</part-name></score-part><score-part id="P2"><part-name>Secondo</part-name></score-part></part-list><part id="P1">{primo}</part><part id="P2">{secondo}</part></score-partwise>"#
        );
        let score = score::parse_musicxml(&xml).unwrap();
        let got: Vec<_> = playable(&score).into_iter().collect();
        assert_eq!(got, [(0, Hand::Right), (0, Hand::Left)]);
    }

    #[test]
    fn a_hand_resting_through_a_bar_has_not_played_it() {
        // The left hand rests in bar 5.
        let mut bars = everywhere();
        bars.remove(&(5, Hand::Left));
        let day = [
            take(
                1,
                "2026-12-07T10:00:00Z",
                TakeMode::Practice,
                Hands::Both,
                &[4, 5],
            ),
            take(
                2,
                "2026-12-07T10:05:00Z",
                TakeMode::Cold,
                Hands::Left,
                &[5, 6],
            ),
        ];
        assert_eq!(cold_with(&day, &bars), [(1, false), (2, true)]);
        // Had it notes there, bar 5 would be warm.
        assert_eq!(cold(&day), [(1, false), (2, false)]);
    }

    #[test]
    fn one_hand_leaves_the_other_cold() {
        let day = [
            take(
                1,
                "2026-12-07T10:00:00+01:00",
                TakeMode::Practice,
                Hands::Right,
                &[4, 5],
            ),
            take(
                2,
                "2026-12-07T10:05:00+01:00",
                TakeMode::Cold,
                Hands::Left,
                &[4, 5],
            ),
            take(
                3,
                "2026-12-07T10:10:00+01:00",
                TakeMode::Cold,
                Hands::Both,
                &[5, 6],
            ),
        ];
        // The left hand had not played bars 5-6; both hands of bar 6 had,
        // but not bar 5's right hand.
        assert_eq!(cold(&day), [(1, false), (2, true), (3, false)]);
    }

    #[test]
    fn takes_are_ordered_by_when_they_were_played() {
        // Take 2 was played first and reached the log later (an import
        // from another device): it is the cold review, and take 1 is not.
        let day = [
            take(
                1,
                "2026-12-07T11:00:00+01:00",
                TakeMode::Cold,
                Hands::Both,
                &[0, 1],
            ),
            take(
                2,
                "2026-12-07T10:00:00+01:00",
                TakeMode::Cold,
                Hands::Both,
                &[1, 2],
            ),
        ];
        assert_eq!(cold(&day), [(1, false), (2, true)]);
        // Times are compared as instants, whatever their offset.
        let day = [
            take(
                1,
                "2026-12-07T10:30:00+01:00",
                TakeMode::Cold,
                Hands::Both,
                &[0],
            ),
            take(
                2,
                "2026-12-07T10:00:00+00:00",
                TakeMode::Cold,
                Hands::Both,
                &[0],
            ),
        ];
        assert_eq!(cold(&day), [(1, true), (2, false)]);
    }

    #[test]
    fn guided_and_ungraded_takes_still_warm_bars_up() {
        let mut metronome = take(1, "2026-12-07T10:00:00Z", TakeMode::Cold, Hands::Both, &[0]);
        metronome.guidance = Guidance::Metronome;
        let mut failed = take(2, "2026-12-07T10:01:00Z", TakeMode::Cold, Hands::Both, &[1]);
        failed.rating = None;
        let day = [
            metronome,
            failed,
            take(
                3,
                "2026-12-07T10:02:00Z",
                TakeMode::Cold,
                Hands::Both,
                &[0, 1],
            ),
            take(4, "2026-12-07T10:03:00Z", TakeMode::Cold, Hands::Both, &[2]),
        ];
        assert_eq!(cold(&day), [(1, false), (2, false), (3, false), (4, true)]);
        let refs: Vec<_> = day.iter().collect();
        let d = decide_day(&refs, &everywhere()).unwrap();
        assert_eq!(d[&1].1, Some("played with a metronome"));
        assert_eq!(d[&2].1, Some("the take is ungraded"));
        assert_eq!(d[&3].1, Some("these bars were already played today"));
    }

    #[test]
    fn a_wait_mode_take_is_never_a_cold_review_but_plays_its_bars() {
        // Ungraded, as wait mode is, or graded by mistake: never cold.
        let mut ungraded = take(
            1,
            "2026-12-07T10:00:00Z",
            TakeMode::Cold,
            Hands::Both,
            &[0, 1],
        );
        ungraded.guidance = Guidance::Wait;
        ungraded.rating = None;
        let mut graded = take(
            2,
            "2026-12-07T10:01:00Z",
            TakeMode::Cold,
            Hands::Right,
            &[2],
        );
        graded.guidance = Guidance::Wait;
        let day = [
            ungraded,
            graded,
            take(3, "2026-12-07T10:02:00Z", TakeMode::Cold, Hands::Both, &[1]),
            take(4, "2026-12-07T10:03:00Z", TakeMode::Cold, Hands::Left, &[2]),
        ];
        // Bar 1 was warmed up by the wait-mode take; bar 2's left hand was
        // not, since only the right hand played it.
        assert_eq!(cold(&day), [(1, false), (2, false), (3, false), (4, true)]);
        let refs: Vec<_> = day.iter().collect();
        let d = decide_day(&refs, &everywhere()).unwrap();
        assert_eq!(d[&1].1, Some("played in wait mode"));
        assert_eq!(d[&2].1, Some("played in wait mode"));
        assert_eq!(d[&1].2.len(), 4, "both hands of bars 0 and 1");
    }

    #[test]
    fn exposure_is_by_bar_and_hand() {
        let p: Vec<Passage> = serde_json::from_str(&passage(&[2, 3])).unwrap();
        assert_eq!(
            exposure(&p, Hands::Left, &everywhere()),
            [(2, Hand::Left), (3, Hand::Left)].into_iter().collect()
        );
        assert_eq!(exposure(&p, Hands::Both, &everywhere()).len(), 4);
    }
}

#[cfg(test)]
mod log_tests {
    use super::*;
    use crate::pipeline::{save_take, TakeSettings};
    use crate::repertoire;
    use std::path::Path;

    fn take_file() -> midi_io::RawTake {
        midi_io::RawTake::load(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/desktop/test/takes/schumann-op68-18-5-8.json"),
        )
        .unwrap()
    }

    #[test]
    fn saved_takes_are_assessed_by_hand_and_rebuilt_in_order() {
        let mut st = Store::open_in_memory().unwrap();
        let p = &repertoire::pick(&["schumann-op68-18".into()], false).unwrap()[0];
        let added = repertoire::add_piece(&st, p).unwrap();
        let base = st
            .segment(added.iter().find(|a| a.bars == "5-8").unwrap().id)
            .unwrap();
        let variant = |hands| {
            st.segments()
                .unwrap()
                .into_iter()
                .find(|r| {
                    r.parent_id == Some(base.id) && r.hands == hands && r.tempo_percent == 100
                })
                .unwrap()
        };
        let (rh, lh) = (variant(Hands::Right), variant(Hands::Left));
        let settings = |cold| TakeSettings {
            cold,
            guidance: Guidance::None,
            source: "test".into(),
            ..Default::default()
        };

        let first = save_take(&mut st, rh.id, take_file(), &settings(false)).unwrap();
        assert!(!first.cold_review);
        let credit: Vec<IndirectCredit> = serde_json::from_str(
            &st.evaluations(first.take_id).unwrap()[0]
                .record
                .indirect_credit,
        )
        .unwrap();
        // The right hand alone is part of bars 5-8, the segment itself.
        let to_base = credit.iter().find(|c| c.item_id == base.id).unwrap();
        assert!(to_base.share > 0.0 && to_base.share < 1.0, "{credit:?}");
        assert!(credit.iter().all(|c| c.item_id != rh.id));

        // The left hand of those bars is still cold; both hands are not.
        let second = save_take(&mut st, lh.id, take_file(), &settings(true)).unwrap();
        assert!(second.evaluation.outcome.rating().is_some());
        assert!(second.cold_review, "{:?}", second.cold_note);
        let third = save_take(&mut st, base.id, take_file(), &settings(true)).unwrap();
        assert!(!third.cold_review);
        assert_eq!(
            third.cold_note,
            Some("these bars were already played today")
        );

        let history = rebuild(&st).unwrap();
        assert_eq!(
            history
                .iter()
                .map(|h| (h.take_id, h.cold_review))
                .collect::<Vec<_>>(),
            [
                (first.take_id, false),
                (second.take_id, true),
                (third.take_id, false)
            ]
        );
        assert_eq!(history[0].indirect_credit, credit);
        // A take on the segment itself credits the whole piece, which
        // holds its bars, and no other segment.
        let whole = added.iter().find(|a| a.bars == "all").unwrap().id;
        assert_eq!(
            history[2]
                .indirect_credit
                .iter()
                .map(|c| c.item_id)
                .collect::<Vec<_>>(),
            [whole]
        );
        // Replaying a take works the decision out again, the same way.
        let again = crate::pipeline::reproduce(&st, second.take_id).unwrap();
        assert!(again.record.cold_review);
    }

    #[test]
    fn a_wait_mode_take_is_saved_ungraded_and_warms_its_bars_up() {
        let mut st = Store::open_in_memory().unwrap();
        let p = &repertoire::pick(&["schumann-op68-18".into()], false).unwrap()[0];
        let added = repertoire::add_piece(&st, p).unwrap();
        let base = st
            .segment(added.iter().find(|a| a.bars == "5-8").unwrap().id)
            .unwrap();
        let settings = |cold, guidance| TakeSettings {
            cold,
            guidance,
            source: "test".into(),
            ..Default::default()
        };
        let wait = save_take(
            &mut st,
            base.id,
            take_file(),
            &settings(true, Guidance::Wait),
        )
        .unwrap();
        assert_eq!(
            wait.evaluation.outcome,
            eval::Outcome::Ungraded {
                reason: crate::pipeline::WAIT_UNGRADED.into()
            }
        );
        assert!(!wait.cold_review);
        assert_eq!(wait.cold_note, Some("played in wait mode"));
        // A timed take with slips: in wait mode it stops at an onset whose
        // keys never all came, so it reached bars without completing them.
        assert!(!wait.evaluation.passages.is_empty());
        assert!(!wait.evaluation.metrics.reached_end);
        assert_eq!(st.take_row(wait.take_id).unwrap().guidance, Guidance::Wait);

        // The bars it played are warm: an unguided cold take is not the
        // day's cold review.
        let after = save_take(
            &mut st,
            base.id,
            take_file(),
            &settings(true, Guidance::None),
        )
        .unwrap();
        assert!(after.evaluation.outcome.rating().is_some());
        assert!(!after.cold_review);

        // Its replay reproduces it, ungraded.
        let again = crate::pipeline::reproduce(&st, wait.take_id).unwrap();
        assert!(again.diff.is_empty(), "{:?}", again.diff);
        let history = rebuild(&st).unwrap();
        assert!(history.iter().all(|h| !h.cold_review));
        assert_eq!(
            (history[0].guidance, history[0].reached_end),
            (Guidance::Wait, false)
        );
    }

    /// Every expected note of an item, played at its target tempo, up to
    /// (not including) the first onset at `stop_at` quarters, if given.
    fn played(st: &Store, id: i64, stop_at: Option<f64>) -> midi_io::RawTake {
        let l = crate::pipeline::load_segment(st, id).unwrap();
        let ms_per_quarter = 60_000.0 / l.row.target_bpm;
        let mut messages = Vec::new();
        for n in l.segment.expected_notes(&l.score) {
            let q = *n.onset.numer() as f64 / *n.onset.denom() as f64;
            if stop_at.is_some_and(|s| q >= s) {
                continue;
            }
            let on = (1000.0 + q * ms_per_quarter) * 1000.0;
            messages.push(midi_io::TimedMessage {
                t_us: on as u64,
                bytes: vec![0x90, n.pitch, 64],
            });
            messages.push(midi_io::TimedMessage {
                t_us: (on + 0.8 * ms_per_quarter * 1000.0) as u64,
                bytes: vec![0x80, n.pitch, 0],
            });
        }
        messages.sort_by_key(|m| (m.t_us, m.bytes[0] == 0x90));
        let end_us = messages.last().unwrap().t_us + 1_000_000;
        midi_io::RawTake {
            device: None,
            messages,
            end_us,
            capture_failure: None,
        }
    }

    #[test]
    fn a_wait_mode_take_is_complete_when_it_reaches_its_last_notes() {
        let mut st = Store::open_in_memory().unwrap();
        let p = &repertoire::pick(&["frere-jacques".into()], false).unwrap()[0];
        let added = repertoire::add_piece(&st, p).unwrap();
        let base = st
            .segment(added.iter().find(|a| a.bars == "1-4").unwrap().id)
            .unwrap();
        let wait = |st: &mut Store, id, stop_at| {
            let raw = played(st, id, stop_at);
            let settings = TakeSettings {
                guidance: Guidance::Wait,
                source: "test".into(),
                ..Default::default()
            };
            save_take(st, id, raw, &settings).unwrap()
        };
        // The left hand rests at the start of these bars: played through,
        // its variant is complete all the same.
        let left = st
            .segments()
            .unwrap()
            .into_iter()
            .find(|r| {
                r.parent_id == Some(base.id) && r.hands == Hands::Left && r.tempo_percent == 60
            })
            .unwrap();
        let l = crate::pipeline::load_segment(&st, left.id).unwrap();
        let first = l.segment.expected_notes(&l.score)[0].measure;
        assert!(
            first > l.score.unfolded[left.unfolded_start].measure,
            "no rest to test"
        );
        let done = wait(&mut st, left.id, None);
        assert!(done.evaluation.metrics.reached_end);

        // Stopped after the first beat of the last bar: not complete.
        let both = crate::pipeline::load_segment(&st, base.id).unwrap();
        let last_bar = both
            .segment
            .expected_notes(&both.score)
            .last()
            .unwrap()
            .measure;
        let bar_start = both
            .segment
            .expected_notes(&both.score)
            .iter()
            .filter(|n| n.measure == last_bar)
            .map(|n| *n.onset.numer() as f64 / *n.onset.denom() as f64)
            .fold(f64::INFINITY, f64::min);
        let partial = wait(&mut st, base.id, Some(bar_start + 0.5));
        assert!(!partial.evaluation.metrics.reached_end);

        let history = rebuild(&st).unwrap();
        assert_eq!(
            history
                .iter()
                .map(|h| (h.segment_id, h.reached_end))
                .collect::<Vec<_>>(),
            [(left.id, true), (base.id, false)]
        );
    }

    /// A wait-mode take of frère-jacques bars 1–4 playing its first
    /// `upto` onsets (all for `None`), seconds apart and unevenly, a
    /// chord's keys from the top, with a wrong key now and then: nothing
    /// like the tempo. The segment and the take saved.
    fn slow_wait_take(
        upto: Option<usize>,
    ) -> (Store, crate::pipeline::Loaded, crate::pipeline::SavedTake) {
        let mut st = Store::open_in_memory().unwrap();
        let p = &repertoire::pick(&["frere-jacques".into()], false).unwrap()[0];
        let added = repertoire::add_piece(&st, p).unwrap();
        let id = added.iter().find(|a| a.bars == "1-4").unwrap().id;
        let l = crate::pipeline::load_segment(&st, id).unwrap();
        let cue = crate::cue::cue(&l, l.row.target_bpm, 0);
        let mut messages = Vec::new();
        let mut t = 1_000_000u64;
        let mut press = |t: u64, p: u8| {
            messages.push(midi_io::TimedMessage {
                t_us: t,
                bytes: vec![0x90, p, 64],
            });
            messages.push(midi_io::TimedMessage {
                t_us: t + 200_000,
                bytes: vec![0x80, p, 0],
            });
        };
        let n = upto.unwrap_or(cue.onsets.len());
        for (i, o) in cue.onsets.iter().take(n).enumerate() {
            if i % 3 == 1 {
                press(t, o.pitches[0] + 1);
                t += 700_000;
            }
            for &p in o.pitches.iter().rev() {
                press(t, p);
                t += 300_000;
            }
            t += 1_500_000 + (i as u64 % 4) * 900_000;
        }
        messages.sort_by_key(|m| (m.t_us, m.bytes[0] == 0x90));
        let raw = midi_io::RawTake {
            device: None,
            end_us: t,
            messages,
            capture_failure: None,
        };
        let settings = TakeSettings {
            guidance: Guidance::Wait,
            source: "test".into(),
            ..Default::default()
        };
        let saved = save_take(&mut st, id, raw, &settings).unwrap();
        (st, l, saved)
    }

    #[test]
    fn a_wait_mode_take_played_through_slowly_plays_every_bar() {
        let (st, l, saved) = slow_wait_take(None);
        let e = &saved.evaluation;
        assert!(e.outcome.rating().is_none());
        assert!(e.metrics.reached_end);
        let expected = l.segment.expected_notes(&l.score);
        let mut measures: Vec<usize> = expected.iter().map(|n| n.measure).collect();
        measures.dedup();
        assert_eq!(e.passages.len(), 1);
        assert_eq!(e.passages[0].written_measures, measures);
        assert_eq!(e.passages[0].from, expected[0].position);
        assert_eq!(e.passages[0].to, expected.last().unwrap().position);
        assert!(rebuild(&st).unwrap()[0].reached_end, "the log keeps it");
    }

    #[test]
    fn a_wait_mode_take_stopped_early_plays_only_the_bars_it_reached() {
        let (st, l, saved) = slow_wait_take(Some(7));
        let e = &saved.evaluation;
        assert!(e.outcome.rating().is_none());
        assert!(!e.metrics.reached_end);
        // The passage ends at the seventh onset played.
        let expected = l.segment.expected_notes(&l.score);
        let mut onsets: Vec<_> = expected.iter().map(|n| n.onset).collect();
        onsets.dedup();
        let seventh = expected.iter().rfind(|n| n.onset == onsets[6]).unwrap();
        assert_eq!(e.passages.len(), 1);
        assert_eq!(e.passages[0].from, expected[0].position);
        assert_eq!(e.passages[0].to, seventh.position);
        let mut measures: Vec<usize> = expected
            .iter()
            .filter(|n| n.onset <= onsets[6])
            .map(|n| n.measure)
            .collect();
        measures.dedup();
        assert_eq!(e.passages[0].written_measures, measures);
        assert!(measures.len() < 4, "{measures:?}");
        let history = rebuild(&st).unwrap();
        assert!(!history[0].reached_end);

        // Stopped before the first onset: nothing reached.
        let (_, _, none) = slow_wait_take(Some(0));
        assert!(none.evaluation.passages.is_empty());
        assert!(!none.evaluation.metrics.reached_end);
    }
}
