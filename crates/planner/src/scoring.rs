//! What each item would be worth playing now: the candidates the planner
//! chooses from, with their benefit and the reason it shows.

use crate::step::{take_secs, Kind};
use crate::tuning::*;
use chrono::NaiveDate;
use eval::Rating;
use learner::{share_bars, Bars, ItemKind, ItemState, Learner, Regime, Step};
use score::Hands;

/// A step the planner could offer.
#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub(crate) base: i64,
    pub(crate) piece: String,
    bars: Bars,
    written: Vec<usize>,
    pub(crate) kind: Kind,
    pub(crate) step: Step,
    pub(crate) wait: bool,
    pub(crate) benefit: f64,
    pub(crate) take_secs: f64,
    pub(crate) est_secs: f64,
    pub(crate) retrievability: Option<f64>,
    pub(crate) reason: String,
}

impl Candidate {
    pub(crate) fn cold(&self) -> bool {
        matches!(self.kind, Kind::ColdReview | Kind::Probe)
    }

    pub(crate) fn per_minute(&self) -> f64 {
        self.benefit / (self.est_secs / 60.0).max(1e-6)
    }

    /// Whether it shares bars with `other`, an item of the same piece: the
    /// same written bars, so two passes of a repeat overlap.
    pub(crate) fn overlaps(&self, other: &Candidate) -> bool {
        self.base != other.base
            && self.piece == other.piece
            && share_bars(self.bars, &self.written, other.bars, &other.written)
    }
}

/// Order by score, then by the given ids (so ties break the same way every
/// time).
pub(crate) fn by_score(a: f64, b: f64, ida: i64, idb: i64) -> std::cmp::Ordering {
    a.total_cmp(&b).then(ida.cmp(&idb))
}

/// "today", "yesterday", "3 days ago".
fn ago(today: NaiveDate, day: NaiveDate) -> String {
    match (today - day).num_days() {
        i64::MIN..=0 => "today".into(),
        1 => "yesterday".into(),
        n => format!("{n} days ago"),
    }
}

fn single(item: &ItemState, kind: Kind, benefit: f64, reason: String) -> Candidate {
    let secs = take_secs(item, Step::TOP, false);
    Candidate {
        base: item.id,
        piece: item.piece.clone(),
        bars: item.bars,
        written: item.written.clone(),
        kind,
        step: Step::TOP,
        wait: false,
        benefit,
        take_secs: secs,
        est_secs: secs,
        retrievability: None,
        reason,
    }
}

fn block(item: &ItemState, kind: Kind, step: Step, benefit: f64, reason: String) -> Candidate {
    let wait = item.wait_suggested;
    let secs = take_secs(item, step, wait);
    Candidate {
        base: item.id,
        piece: item.piece.clone(),
        bars: item.bars,
        written: item.written.clone(),
        kind,
        step,
        wait,
        benefit,
        take_secs: secs,
        est_secs: secs * EXPECTED_BLOCK_TAKES as f64,
        retrievability: None,
        reason,
    }
}

/// A cold review, if the item wants one today and can have one.
pub(crate) fn cold_review(l: &Learner, today: NaiveDate, item: &ItemState) -> Option<Candidate> {
    let at = l.at();
    if !item.unlocked || !item.cold_review_available() {
        return None;
    }
    if item.kind == ItemKind::Chain && item.regime == Regime::Unseen {
        return Some(single(
            item,
            Kind::ColdReview,
            FIRST_REVIEW_BENEFIT,
            "First review of the whole piece".into(),
        ));
    }
    if let Some(due) = item.first_review_due() {
        if today < due {
            return None;
        }
        let (benefit, note) = credited(l, today, item, FIRST_REVIEW_BENEFIT);
        return Some(single(
            item,
            Kind::ColdReview,
            benefit,
            format!("First review after graduating{note}"),
        ));
    }
    if item.regime != Regime::Retention {
        return None;
    }
    let (memory, last) = (item.memory?, item.last_review?);
    let r = item.retrievability(at.now)?;
    if r >= REVIEW_BELOW_R {
        return None;
    }
    let s = memory.stability.max(1e-3) as f64;
    let gain = item
        .next_memory(Rating::Good, at)
        .map(|m| (m.stability as f64 / s).ln().max(0.0))
        .unwrap_or(0.0);
    let benefit = FORGET_WEIGHT * (1.0 - r) + GAIN_WEIGHT * r * gain;
    let (benefit, note) = credited(l, today, item, benefit);
    let mut c = single(
        item,
        Kind::ColdReview,
        benefit,
        format!("Cold review · last reviewed {}{note}", ago(today, last.day)),
    );
    c.retrievability = Some(r);
    Some(c)
}

/// A review's benefit lowered by fresh indirect credit since its last
/// review, and a note saying so.
fn credited(l: &Learner, today: NaiveDate, item: &ItemState, benefit: f64) -> (f64, String) {
    let Some(c) = item.last_credit else {
        return (benefit, String::new());
    };
    // Only credit since the last review, or (in practice days) since it
    // graduated, counts.
    let old = item.last_review.is_some_and(|r| c.at <= r.at)
        || item.graduated_on.is_some_and(|d| c.day <= d);
    let days = (today - c.day).num_days();
    let clean = matches!(c.rating, Some(Rating::Hard | Rating::Good | Rating::Easy));
    if !clean || days >= CREDIT_DAYS || old {
        return (benefit, String::new());
    }
    let fade = 1.0 - days.max(0) as f64 / CREDIT_DAYS as f64;
    let factor = 1.0 - CREDIT_DISCOUNT * c.share.clamp(0.0, 1.0) * fade;
    let via = match l.base_of(c.via).and_then(|(b, _)| l.item(b)) {
        Some(i) if i.kind == ItemKind::Chain => "in the whole piece",
        _ => "as part of a segment",
    };
    (
        benefit * factor,
        format!(" · played {via} {}", ago(today, c.day)),
    )
}

/// The probe of a new segment, if it can still be played cold today.
pub(crate) fn probe(item: &ItemState) -> Option<Candidate> {
    if !item.probe_pending() || !item.cold_review_available() {
        return None;
    }
    Some(single(
        item,
        Kind::Probe,
        NEW_SEGMENT_BENEFIT,
        "New segment · cold probe".into(),
    ))
}

/// An acquisition mini-block at the item's ladder step (or `chosen`).
pub(crate) fn acquisition(
    l: &Learner,
    today: NaiveDate,
    item: &ItemState,
    chosen: Option<Step>,
) -> Option<Candidate> {
    if item.kind != ItemKind::Segment {
        return None;
    }
    let (step, benefit, reason) = match item.regime {
        Regime::Acquisition => {
            let step = chosen.or(item.step)?;
            let days = item
                .last_day
                .map(|d| (today - d).num_days().clamp(0, STALE_BOOST_MAX_DAYS))
                .unwrap_or(0);
            let mut benefit = ACQUISITION_BENEFIT * (1.0 + STALE_BOOST_PER_DAY * days as f64);
            if item.clean_days.contains(&today) {
                benefit *= CLEAN_TODAY;
            }
            let wait = if item.wait_suggested {
                " · wait mode suggested"
            } else {
                ""
            };
            (step, benefit, format!("Acquisition · {step}{wait}"))
        }
        // A new segment already played today: onto the ladder, warm.
        Regime::Unseen => {
            let step = chosen.unwrap_or(l.ladder(item.id)?.bottom());
            (
                step,
                NEW_SEGMENT_BENEFIT,
                format!("New segment · onto the ladder at {step}"),
            )
        }
        Regime::Retention => return None,
    };
    Some(block(item, Kind::Acquisition, step, benefit, reason))
}

/// Today's repair mini-block after a lapse.
pub(crate) fn repair(item: &ItemState, chosen: Option<Step>) -> Option<Candidate> {
    let step = chosen.or(item.repair.map(|r| r.step))?;
    let reason = match step.hands {
        Hands::Left => "Repair · left-hand slips".to_string(),
        Hands::Right => "Repair · right-hand slips".to_string(),
        Hands::Both => format!("Repair · {step} after a lapse"),
    };
    Some(block(item, Kind::Repair, step, REPAIR_BENEFIT, reason))
}

pub(crate) fn play_through(item: &ItemState) -> Candidate {
    let what = match item.kind {
        ItemKind::Chain => "whole piece",
        ItemKind::Segment => "graduated segment",
    };
    single(
        item,
        Kind::PlayThrough,
        0.0,
        format!("Play-through · {what}"),
    )
}
