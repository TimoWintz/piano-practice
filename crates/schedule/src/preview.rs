//! `piano plan`: what Auto schedule would pick in a session of some
//! minutes, and why, without playing anything.
//!
//! Each step is played as if it went well: a take graded `Good` (a wait-mode
//! pass played to the end) is added to the learner's input, never to the
//! log, and the clock moves on by the take's estimate. So a probe graduates
//! its segment, a ladder climbs, and the caps on new material hold as they
//! would. The session remembers the bars it played and never offers them
//! cold again, so the preview ends. It is a preview, not a commitment: a
//! real session re-plans after every take.

use crate::session::{End, Names, StepView};
use anyhow::Result;
use eval::Rating;
use learner::{At, TakeRecord};
use planner::{Played, Session};
use serde::Serialize;
use store::Guidance;
use store::Store;

/// Never more steps than this, whatever happens.
const MAX_STEPS: usize = 500;

/// A step of the preview: consecutive takes of the same step are one line.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PreviewStep {
    /// Seconds into the session it would start.
    pub at_secs: f64,
    /// Takes of it in a row (a mini-block).
    pub takes: u32,
    #[serde(flatten)]
    pub step: StepView,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Preview {
    pub minutes: f64,
    pub steps: Vec<PreviewStep>,
    pub end: Option<End>,
    /// The estimated seconds the steps take.
    pub planned_secs: f64,
    /// Once it ran dry: the extras the player could pick.
    pub extras: Vec<StepView>,
    /// Items skipped earlier today, left out.
    pub skipped: usize,
}

/// Preview a session of `minutes` starting at `at`, with today's skips.
pub fn preview(st: &Store, at: At, minutes: f64) -> Result<Preview> {
    let mut input = crate::gather(st)?;
    // Ids of the takes imagined, after any in the log.
    let first_id = input.takes.iter().map(|t| t.take_id).max().unwrap_or(0) + 1;
    let names = Names::read(st)?;
    let skipped = crate::skips::load(st, at.today);
    let mut s = Session::new(minutes, at.now).with_skipped(skipped.iter().copied());
    let mut now = at.now;
    let mut steps: Vec<PreviewStep> = Vec::new();
    let mut last = None;
    // The learner after the last imagined take, to be moved on to `now`.
    let mut next: Option<learner::Learner> = None;
    for take_id in (first_id..).take(MAX_STEPS) {
        let here = At::new(now, at.today);
        let l = match next.take() {
            Some(l) => learner::rebuild_later(l, &input, here),
            None => learner::rebuild(&input, here),
        };
        let Some(step) = s.next(&l) else {
            let extras = s
                .extras(&l)
                .iter()
                .map(|e| names.step(&l, e, false))
                .collect();
            let planned_secs = (now - at.now).num_milliseconds() as f64 / 1000.0;
            return Ok(Preview {
                minutes,
                steps,
                end: s.ended(),
                planned_secs,
                extras,
                skipped: skipped.len(),
            });
        };
        let key = (step.item_id, step.kind, step.phase);
        match steps.last_mut() {
            Some(p) if last == Some(key) => p.takes += 1,
            _ => steps.push(PreviewStep {
                at_secs: (now - at.now).num_milliseconds() as f64 / 1000.0,
                takes: 1,
                step: names.step(&l, &step, false),
            }),
        }
        last = Some(key);
        let (rating, guidance) = if step.wait_mode {
            (None, Guidance::Wait)
        } else if step.metronome {
            (Some(Rating::Good), Guidance::Metronome)
        } else {
            (Some(Rating::Good), Guidance::None)
        };
        input.takes.push(TakeRecord {
            take_id,
            item_id: step.item_id,
            at: now,
            day: at.today,
            rating,
            guidance,
            reached_end: true,
            played: true,
            cold_review: step.cold,
            credit: Vec::new(),
            right_errors: 0,
            left_errors: 0,
            accuracy: Some(1.0),
            duration_ms: step.take_secs * 1000.0,
        });
        let after = learner::rebuild(&input, At::new(now, at.today));
        s.record(
            &after,
            Played {
                item_id: step.item_id,
                rating,
                cold_review: step.cold,
            },
        );
        now += chrono::Duration::milliseconds((step.take_secs.max(1.0) * 1000.0) as i64);
        next = Some(after);
    }
    anyhow::bail!("the preview did not end after {MAX_STEPS} steps")
}
