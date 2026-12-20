//! Choosing the next step: which items may be scheduled, which new segment
//! comes next, how the candidates rank, and the closer.

use crate::scoring::{acquisition, by_score, cold_review, play_through, probe, repair, Candidate};
use crate::session::{Block, Session};
use crate::step::{label, max_takes, Kind, Phase, PlanStep};
use crate::tuning::*;
use domain::PieceStatus;
use learner::{ItemKind, ItemState, Ladder, Learner, Regime, Step};
use score::Hands;
use std::collections::BTreeSet;

impl Session {
    /// The block's next step, if it goes on.
    pub(crate) fn continue_block(
        &self,
        l: &Learner,
        b: &Block,
        remaining: f64,
    ) -> Option<Candidate> {
        let item = l.item(b.base)?;
        if !self.schedulable(l, item) {
            return None;
        }
        if b.takes >= max_takes(b.kind) || b.agains_in_row >= MAX_AGAINS_IN_ROW {
            return None;
        }
        let today = self.today(l);
        let mut c = match b.kind {
            Kind::Acquisition if item.regime == Regime::Acquisition => {
                acquisition(l, today, item, b.chosen)
            }
            Kind::Acquisition if item.regime == Regime::Unseen && b.takes == 0 => {
                acquisition(l, today, item, b.chosen)
            }
            Kind::Repair => repair(item, b.chosen),
            _ if b.takes > 0 => None,
            Kind::ColdReview | Kind::Probe if self.exposed(item) => None,
            Kind::ColdReview => cold_review(l, today, item),
            Kind::Probe => probe(item),
            Kind::PlayThrough => Some(play_through(item)),
            Kind::Acquisition => None,
        }?;
        if b.takes > 0 {
            // A clean take of the segment itself today is all graduation
            // wants of today.
            if b.kind == Kind::Acquisition && item.clean_days.contains(&today) {
                return None;
            }
            // One ladder step gained ends the block.
            let current = match b.kind {
                Kind::Acquisition => item.step,
                _ => item.repair.map(|r| r.step),
            }?;
            if Ladder::rank(current) > Ladder::rank(b.start) {
                return None;
            }
        }
        let room = if matches!(b.phase, Phase::Closer | Phase::Extra) {
            remaining
        } else {
            remaining - self.closer_reserve(l, remaining)
        };
        if c.take_secs > room {
            return None;
        }
        if matches!(b.kind, Kind::Acquisition | Kind::Repair) {
            let left = EXPECTED_BLOCK_TAKES.saturating_sub(b.takes).max(1);
            c.est_secs = c.take_secs * left as f64;
        }
        Some(c)
    }

    pub(crate) fn schedulable(&self, l: &Learner, item: &ItemState) -> bool {
        !item.archived
            && !self.skipped.contains(&item.id)
            && matches!(
                l.piece_status(&item.piece),
                PieceStatus::Active | PieceStatus::Maintaining
            )
    }

    /// The new segment to start, if any: in score order from an already-open
    /// Active piece first (fewest unseen segments left, then library order),
    /// opening a brand-new Active piece in library order only once no open
    /// piece still has unseen segments or unfinished acquisition work for
    /// today. With `caps`, within the daily cap on segments entering
    /// acquisition (clean `Good`/`Easy` cold probes do not count) and the
    /// concurrent acquisition cap; without, one more beyond them (an extra).
    pub(crate) fn next_new(&self, l: &Learner, caps: bool) -> Option<i64> {
        let today = self.today(l);
        let acquiring = l
            .items()
            .filter(|i| {
                i.regime == Regime::Acquisition
                    && !i.archived
                    && l.piece_status(&i.piece) == PieceStatus::Active
            })
            .count();
        let new_today = |piece: Option<&str>| {
            l.items()
                .filter(|i| {
                    i.kind == ItemKind::Segment
                        && !i.archived
                        && i.acquired_on == Some(today)
                        && l.piece_status(&i.piece) == PieceStatus::Active
                        && piece.is_none_or(|p| i.piece == p)
                })
                .count()
        };
        if caps && (acquiring >= MAX_ACQUIRING || new_today(None) >= NEW_PER_DAY) {
            return None;
        }
        let pieces: BTreeSet<&str> = l
            .items()
            .filter(|i| l.piece_status(&i.piece) == PieceStatus::Active)
            .map(|i| i.piece.as_str())
            .collect();
        let is_started = |piece: &str| {
            l.items().any(|i| {
                i.kind == ItemKind::Segment
                    && !i.archived
                    && i.piece == piece
                    && i.regime != Regime::Unseen
            })
        };
        let unseen_count = |piece: &str| {
            l.items()
                .filter(|i| i.piece == piece && i.probe_pending() && self.schedulable(l, i))
                .count()
        };
        let has_unfinished_today = |piece: &str| {
            l.items().any(|i| {
                i.kind == ItemKind::Segment
                    && i.piece == piece
                    && self.schedulable(l, i)
                    && i.regime == Regime::Acquisition
                    && !i.clean_days.contains(&today)
            })
        };

        // 1. Continue already-open pieces that still have unseen segments.
        let from_open = pieces
            .iter()
            .copied()
            .filter(|p| is_started(p))
            .filter(|p| !caps || new_today(Some(p)) < NEW_PER_PIECE_PER_DAY)
            .filter_map(|p| Some((p, self.first_new_of_piece(l, p)?)))
            .min_by_key(|(p, _)| (unseen_count(p), l.piece_order(p), *p))
            .map(|(_, id)| id);
        if from_open.is_some() {
            return from_open;
        }

        // 2. Do not open a brand-new piece while an open piece still has
        //    unseen segments (e.g. capped per piece) or unfinished
        //    acquisition work today.
        if caps
            && pieces.iter().any(|p| {
                is_started(p)
                    && (has_unfinished_today(p) || self.first_new_of_piece(l, p).is_some())
            })
        {
            return None;
        }

        // 3. Open the next unstarted Active piece in library order.
        pieces
            .into_iter()
            .filter(|p| !is_started(p))
            .filter_map(|p| Some((p, self.first_new_of_piece(l, p)?)))
            .min_by_key(|(p, _)| (l.piece_order(p), *p))
            .map(|(_, id)| id)
    }

    /// Every step the planner could offer now.
    pub(crate) fn candidates(&self, l: &Learner) -> Vec<Candidate> {
        let today = self.today(l);
        let new = self.next_new(l, true);

        let mut out = Vec::new();
        for item in l.items().filter(|i| self.schedulable(l, i)) {
            let active = l.piece_status(&item.piece) == PieceStatus::Active;
            let cold = !self.exposed(item);
            if item.repair.is_some() {
                out.extend(repair(item, None));
            }
            if cold {
                out.extend(cold_review(l, today, item));
            }
            if active && item.regime == Regime::Acquisition {
                out.extend(acquisition(l, today, item, None));
            }
            if new == Some(item.id) {
                let p = if cold { probe(item) } else { None };
                out.extend(p.or_else(|| acquisition(l, today, item, None)));
            }
        }

        // A whole piece's review covers the segments due with it (through
        // indirect credit): it is worth their benefit as well as its own.
        let segments: Vec<Candidate> = out
            .iter()
            .filter(|c| c.kind == Kind::ColdReview)
            .filter(|c| l.item(c.base).is_some_and(|i| i.kind == ItemKind::Segment))
            .cloned()
            .collect();
        for c in out.iter_mut().filter(|c| c.kind == Kind::ColdReview) {
            if l.item(c.base).is_some_and(|i| i.kind == ItemKind::Chain) {
                let covered: Vec<f64> = segments
                    .iter()
                    .filter(|s| s.overlaps(c))
                    .map(|s| s.benefit)
                    .collect();
                if !covered.is_empty() {
                    c.benefit += covered.iter().sum::<f64>();
                    c.reason = format!("{} · covers {} due segments", c.reason, covered.len());
                }
            }
        }
        out
    }

    /// The piece's next segment to start, in score order.
    fn first_new_of_piece(&self, l: &Learner, piece: &str) -> Option<i64> {
        l.items()
            .filter(|i| i.piece == piece && i.probe_pending() && self.schedulable(l, i))
            .min_by_key(|i| (i.bars.start, i.bars.end, i.id))
            .map(|i| i.id)
    }

    /// The next block to start, its phase, and whether the core has run
    /// dry (a closer offered for want of anything else).
    pub(crate) fn choose(&self, l: &Learner, remaining: f64) -> Option<(Candidate, Phase, bool)> {
        let all = self.candidates(l);

        // The cold reviews wanted today: never two sharing bars. A whole
        // piece's first review, once it is unlocked, comes before its
        // segments'; otherwise the best per minute wins.
        let first_of_chain = |c: &Candidate| {
            l.item(c.base)
                .is_some_and(|i| i.kind == ItemKind::Chain && i.regime == Regime::Unseen)
        };
        let mut cold: Vec<&Candidate> = all.iter().filter(|c| c.cold()).collect();
        cold.sort_by(|a, b| {
            first_of_chain(b).cmp(&first_of_chain(a)).then(by_score(
                b.per_minute(),
                a.per_minute(),
                a.base,
                b.base,
            ))
        });
        let mut wanted: Vec<&Candidate> = Vec::new();
        for c in cold {
            if !wanted.iter().any(|w| w.overlaps(c)) {
                wanted.push(c);
            }
        }

        // Opener: the best-known item due a review (one with a memory
        // state, by retrievability; else a first review).
        if self.done.is_empty() {
            let opener = wanted
                .iter()
                .filter(|c| c.kind == Kind::ColdReview && c.est_secs <= remaining)
                .map(|c| (c.retrievability.unwrap_or(-1.0), *c))
                .max_by(|(ra, a), (rb, b)| by_score(*ra, *rb, b.base, a.base));
            if let Some((_, c)) = opener {
                return Some(((*c).clone(), Phase::Opener, false));
            }
        }

        // Closer: once the time left is the closing window, or just what
        // the preferred play-through needs, whichever is more. The core
        // leaves that time free.
        let reserve = self.closer_reserve(l, remaining);
        if remaining <= CLOSER_WINDOW_SECS.max(reserve) {
            if let Some(c) = self.closer(l, remaining, &wanted) {
                return Some((c, Phase::Closer, false));
            }
        }
        let room = remaining - reserve;

        // Core.
        let warm = all
            .iter()
            .filter(|c| !c.cold() && c.take_secs * MIN_BLOCK_TAKES_ROOM as f64 <= room);
        let mut pool: Vec<&Candidate> = wanted
            .iter()
            .copied()
            .filter(|c| c.est_secs <= room)
            .chain(warm)
            .collect();
        let reviews_in_a_row = self
            .done
            .iter()
            .rev()
            .take_while(|d| d.kind == Kind::ColdReview)
            .count();
        if reviews_in_a_row >= MAX_REVIEWS_IN_A_ROW
            && pool
                .iter()
                .any(|c| matches!(c.kind, Kind::Acquisition | Kind::Probe))
        {
            pool.retain(|c| c.kind != Kind::ColdReview);
        }
        let scored = |c: &Candidate| c.per_minute() * self.rotation(c);
        let best = pool
            .iter()
            .copied()
            .max_by(|a, b| by_score(scored(a), scored(b), b.base, a.base));
        let Some(best) = best else {
            return self
                .closer(l, remaining, &wanted)
                .map(|c| (c, Phase::Closer, true));
        };
        // Cold reviews before any warm-up of their bars.
        let first = if best.cold() {
            best
        } else {
            wanted
                .iter()
                .copied()
                .find(|w| w.overlaps(best) && w.est_secs <= room)
                .unwrap_or(best)
        };
        Some((first.clone(), Phase::Core, false))
    }

    /// The seconds the core leaves free for the closer: the length of the
    /// play-through it would offer in the `remaining` seconds, if there is
    /// one and it has not been offered yet. A play-through too long for
    /// what is left reserves nothing, so it cannot crowd out takes that
    /// still fit.
    fn closer_reserve(&self, l: &Learner, remaining: f64) -> f64 {
        if self.closed {
            return 0.0;
        }
        self.closer(l, remaining, &[])
            .map(|c| c.take_secs)
            .unwrap_or(0.0)
    }

    /// How rotation and interleaving scale a candidate's benefit.
    fn rotation(&self, c: &Candidate) -> f64 {
        let mut f = 1.0;
        if matches!(c.kind, Kind::Acquisition | Kind::Repair) {
            let blocks = self
                .done
                .iter()
                .filter(|d| d.base == c.base && matches!(d.kind, Kind::Acquisition | Kind::Repair))
                .count();
            f *= ROTATION_DECAY.powi(blocks as i32);
        }
        if let Some(last) = self.done.last() {
            if last.base == c.base && matches!(last.kind, Kind::Acquisition | Kind::Repair) {
                f *= SAME_ITEM_AGAIN;
            }
            if last.piece == c.piece {
                f *= SAME_PIECE;
            }
        }
        f
    }

    /// The play-through closer: a graduated segment, or a whole piece once
    /// unlocked, taking at most [`CLOSER_MAX_SHARE`] of the budget;
    /// preferring one that warms no bars still wanted for a cold review,
    /// then a whole piece over a segment, then a piece played this session,
    /// then the one played longest ago.
    pub(crate) fn closer(
        &self,
        l: &Learner,
        remaining: f64,
        wanted: &[&Candidate],
    ) -> Option<Candidate> {
        let played: BTreeSet<&str> = self.done.iter().map(|d| d.piece.as_str()).collect();
        l.items()
            .filter(|i| self.schedulable(l, i) && i.unlocked)
            .filter(|i| i.graduated() || i.kind == ItemKind::Chain)
            .map(play_through)
            .filter(|c| {
                c.take_secs <= remaining && c.take_secs <= CLOSER_MAX_SHARE * self.budget_secs
            })
            .min_by_key(|c| {
                let item = l.item(c.base).expect("candidates are items");
                (
                    wanted.iter().any(|w| w.overlaps(c) || w.base == c.base),
                    item.kind != ItemKind::Chain,
                    !played.contains(c.piece.as_str()),
                    item.last_played,
                    c.base,
                )
            })
    }

    pub(crate) fn offer(&self, l: &Learner, c: &Candidate, phase: Phase) -> PlanStep {
        let b = self.block.as_ref().filter(|b| b.base == c.base);
        let chosen = b.and_then(|b| b.chosen);
        let (step, kind, reason) = match chosen {
            Some(s) => {
                let kind = b.map(|b| b.kind).unwrap_or(c.kind);
                (s, kind, format!("{} · {s} (chosen)", label(kind)))
            }
            None if phase == Phase::Opener => (c.step, c.kind, format!("Opener · {}", c.reason)),
            None if phase == Phase::Extra => (c.step, c.kind, format!("Extra · {}", c.reason)),
            None => (c.step, c.kind, c.reason.clone()),
        };
        // The variant to play: the step's, or the nearest the segment has;
        // the step said is always the one played.
        let (step, item_id) = match l.variant(c.base, step) {
            Some(id) => (step, id),
            None => {
                let resolved = l.ladder(c.base).map(|ld| ld.resolve(step));
                match resolved.and_then(|s| Some((s, l.variant(c.base, s)?))) {
                    Some(found) => found,
                    None => (Step::TOP, c.base),
                }
            }
        };
        let cold = matches!(kind, Kind::ColdReview | Kind::Probe);
        let wait_mode = c.wait && !cold;
        PlanStep {
            item_id,
            base_id: c.base,
            piece: c.piece.clone(),
            step,
            kind,
            phase,
            cold,
            metronome: !cold
                && kind != Kind::PlayThrough
                && !wait_mode
                && (step.tempo_percent < 100 || step.hands != Hands::Both),
            wait_mode,
            take_secs: c.take_secs,
            est_secs: c.est_secs,
            reason,
        }
    }
}
