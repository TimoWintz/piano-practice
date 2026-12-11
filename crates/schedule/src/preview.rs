//! `piano plan`: what Auto schedule would pick in a session of some
//! minutes, and why, without playing anything.
//!
//! Each step is recorded as if played (no take reaches the log) and the
//! clock moves on by its take's estimate. The session remembers the bars
//! it played and never offers them cold again, so the preview ends. It is a
//! preview, not a commitment: a real session re-plans after every take.

use crate::session::{Names, SessionEnd, StepView};
use anyhow::Result;
use eval::Rating;
use learner::At;
use planner::{Played, Session};
use serde::Serialize;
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
    pub end: Option<SessionEnd>,
    /// The estimated seconds the steps take.
    pub planned_secs: f64,
    /// Once it ran dry: the extras the player could pick.
    pub extras: Vec<StepView>,
    /// Items skipped earlier today, left out.
    pub skipped: usize,
}

/// Preview a session of `minutes` starting at `at`, with today's skips.
pub fn preview(st: &Store, at: At, minutes: f64) -> Result<Preview> {
    let input = learner::gather(st)?;
    let names = Names::read(st)?;
    let skipped = crate::skips::load(st, at.today);
    let mut s = Session::new(minutes, at.now).with_skipped(skipped.iter().copied());
    let mut now = at.now;
    let mut steps: Vec<PreviewStep> = Vec::new();
    let mut last = None;
    for _ in 0..MAX_STEPS {
        let l = learner::rebuild(&input, At::new(now, at.today));
        let Some(step) = s.next(&l) else {
            let extras = s.extras(&l).iter().map(|e| names.step(&l, e, false)).collect();
            let planned_secs = (now - at.now).num_milliseconds() as f64 / 1000.0;
            return Ok(Preview {
                minutes,
                steps,
                end: s.ended().map(Into::into),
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
        s.record(
            &l,
            Played {
                item_id: step.item_id,
                rating: if step.wait_mode {
                    None
                } else {
                    Some(Rating::Good)
                },
            },
        );
        now += chrono::Duration::milliseconds((step.take_secs.max(1.0) * 1000.0) as i64);
    }
    anyhow::bail!("the preview did not end after {MAX_STEPS} steps")
}
