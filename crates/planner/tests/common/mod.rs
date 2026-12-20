//! A synthetic library and a player who practises what the planner offers.

#![allow(dead_code)]

use chrono::{DateTime, Duration, NaiveDate, Utc};
use eval::Rating;
use learner::{rebuild, At, Bars, Input, ItemDef, ItemKind, Learner, Step, TakeRecord};
use planner::{Kind, PlanStep, Played, Session};
use practice::history::IndirectCredit;
use score::Hands;
use std::collections::BTreeMap;
use store::{Guidance, PieceStatus};

/// Every variant step, below the top.
pub const VARIANTS: [Step; 8] = [
    Step::new(Hands::Right, 60),
    Step::new(Hands::Left, 60),
    Step::new(Hands::Right, 80),
    Step::new(Hands::Left, 80),
    Step::new(Hands::Both, 60),
    Step::new(Hands::Both, 80),
    Step::new(Hands::Right, 100),
    Step::new(Hands::Left, 100),
];

pub fn day(d: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 1).unwrap() + Duration::days(d - 1)
}

/// 10 a.m. on day `d`.
pub fn morning(d: i64) -> DateTime<Utc> {
    day(d).and_hms_opt(10, 0, 0).unwrap().and_utc()
}

pub struct Piece {
    pub name: String,
    /// Its segments, in score order.
    pub segments: Vec<i64>,
    pub chain: Option<i64>,
}

/// A library and its log, and a clock.
pub struct Sim {
    pub input: Input,
    pub now: DateTime<Utc>,
    pub pieces: Vec<Piece>,
    next_id: i64,
    next_take: i64,
    /// Every take played through [`Sim::play`], with the step it played.
    pub log: Vec<(NaiveDate, PlanStep, TakeRecord)>,
}

impl Default for Sim {
    fn default() -> Self {
        Sim::new()
    }
}

impl Sim {
    pub fn new() -> Sim {
        Sim {
            input: Input::default(),
            now: morning(1),
            pieces: Vec::new(),
            next_id: 1,
            next_take: 1,
            log: Vec::new(),
        }
    }

    fn id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// A piece of `n` segments of 4 measures each (every variant), and its
    /// whole-piece chain if `chain`. Segment ids are handed out in reverse
    /// score order, so score order is not id order.
    pub fn piece(&mut self, name: &str, status: PieceStatus, n: usize, chain: bool) -> usize {
        self.input.pieces.insert(name.into(), status);
        self.input.piece_order.push(name.into());
        let mut segments = Vec::new();
        for i in (0..n).rev() {
            let id = self.id();
            let bars = Bars::new(4 * i, 4 * i + 3);
            self.input
                .items
                .push(def(id, ItemKind::Segment, None, Step::TOP, name, bars));
            for step in VARIANTS {
                let v = self.id();
                self.input
                    .items
                    .push(def(v, ItemKind::Segment, Some(id), step, name, bars));
            }
            segments.push(id);
        }
        segments.reverse();
        let chain = chain.then(|| {
            let id = self.id();
            let mut d = def(
                id,
                ItemKind::Chain,
                None,
                Step::TOP,
                name,
                Bars::new(0, 4 * n - 1),
            );
            d.prerequisites = segments.clone();
            self.input.items.push(d);
            id
        });
        self.pieces.push(Piece {
            name: name.into(),
            segments,
            chain,
        });
        self.pieces.len() - 1
    }

    pub fn status(&mut self, piece: usize, status: PieceStatus) {
        let name = self.pieces[piece].name.clone();
        self.input.pieces.insert(name, status);
    }

    pub fn archive(&mut self, item: i64) {
        for d in &mut self.input.items {
            if d.id == item || d.parent == Some(item) {
                d.archived = true;
            }
        }
    }

    pub fn at(&self) -> At {
        At::new(self.now, (self.now - Duration::hours(4)).date_naive())
    }

    pub fn learner(&self) -> Learner {
        rebuild(&self.input, self.at())
    }

    pub fn go_to_day(&mut self, d: i64) {
        self.now = morning(d);
    }

    /// A take of `item` now: cold if asked and its material is cold today.
    /// Credit goes to the chains a segment is part of, and to the segments
    /// of a chain. The clock moves on by the take and its report.
    pub fn take(
        &mut self,
        item: i64,
        rating: Option<Rating>,
        cold: bool,
        guidance: Guidance,
    ) -> TakeRecord {
        let l = self.learner();
        let (base, step) = l.base_of(item).expect("a known item");
        let base_item = l.item(base).unwrap();
        let measures = base_item.bars.measures() as f64;
        let mut credit = Vec::new();
        for d in &self.input.items {
            if d.kind == ItemKind::Chain && d.parent.is_none() {
                if d.id == base {
                    for &p in &d.prerequisites {
                        credit.push(IndirectCredit {
                            item_id: p,
                            share: 1.0,
                        });
                    }
                } else if d.prerequisites.contains(&base) {
                    credit.push(IndirectCredit {
                        item_id: d.id,
                        share: measures / d.bars.measures() as f64,
                    });
                }
            }
        }
        let secs = measures * 4.0 * 100.0 / step.tempo_percent as f64;
        let t = TakeRecord {
            take_id: self.next_take,
            item_id: item,
            at: self.now,
            day: self.at().today,
            rating,
            guidance,
            reached_end: true,
            played: true,
            cold_review: cold
                && step == Step::TOP
                && guidance == Guidance::None
                && rating.is_some()
                && base_item.cold_review_available(),
            credit,
            right_errors: 0,
            left_errors: 0,
            accuracy: Some(if rating == Some(Rating::Again) {
                0.7
            } else {
                1.0
            }),
            duration_ms: secs * 1000.0,
        };
        self.next_take += 1;
        self.input.takes.push(t.clone());
        self.now +=
            Duration::milliseconds(((secs + planner::tuning::TAKE_OVERHEAD_SECS) * 1000.0) as i64);
        t
    }

    /// Play `step` as offered, graded `rating`, and record it in `session`.
    pub fn play(&mut self, session: &mut Session, step: &PlanStep, rating: Option<Rating>) {
        let (rating, guidance) = if step.wait_mode {
            (None, Guidance::Wait)
        } else if step.metronome {
            (rating, Guidance::Metronome)
        } else {
            (rating, Guidance::None)
        };
        let t = self.take(step.item_id, rating, step.cold, guidance);
        let cold_review = t.cold_review;
        self.log.push((t.day, step.clone(), t));
        session.record(
            &self.learner(),
            Played {
                item_id: step.item_id,
                rating,
                cold_review,
            },
        );
    }

    /// A whole session of `minutes` starting now, each step graded by
    /// `grade`. Returns the steps played.
    pub fn session(
        &mut self,
        minutes: f64,
        mut grade: impl FnMut(&Learner, &PlanStep) -> Option<Rating>,
    ) -> Vec<PlanStep> {
        let mut s = Session::new(minutes, self.now);
        let mut out = Vec::new();
        for _ in 0..500 {
            let l = self.learner();
            let Some(step) = s.next(&l) else {
                return out;
            };
            let rating = grade(&l, &step);
            self.play(&mut s, &step, rating);
            out.push(step);
        }
        panic!("the session never ended");
    }

    /// The piece an item belongs to.
    pub fn piece_of(&self, base: i64) -> usize {
        self.pieces
            .iter()
            .position(|p| p.segments.contains(&base) || p.chain == Some(base))
            .unwrap()
    }
}

pub fn def(
    id: i64,
    kind: ItemKind,
    parent: Option<i64>,
    step: Step,
    piece: &str,
    bars: Bars,
) -> ItemDef {
    ItemDef {
        id,
        kind,
        parent,
        step,
        piece: piece.into(),
        archived: false,
        prerequisites: Vec::new(),
        bars,
        written: Vec::new(),
    }
}

/// A plausible player: cold reviews mostly clean, a probe usually not, the
/// first take at a new step `Hard` and then clean, and a slip now and then.
pub fn player() -> impl FnMut(&Learner, &PlanStep) -> Option<Rating> {
    let mut at_step: BTreeMap<(i64, Step), u32> = BTreeMap::new();
    let mut n = 0u32;
    move |_, step| {
        n += 1;
        let tries = at_step.entry((step.base_id, step.step)).or_default();
        *tries += 1;
        Some(match step.kind {
            Kind::ColdReview if n % 9 == 4 => Rating::Again,
            Kind::ColdReview | Kind::PlayThrough | Kind::Repair => Rating::Good,
            Kind::Probe if step.base_id % 3 == 0 => Rating::Good,
            Kind::Probe => Rating::Hard,
            Kind::Acquisition if n % 11 == 5 => Rating::Again,
            Kind::Acquisition if *tries == 1 => Rating::Hard,
            Kind::Acquisition => Rating::Good,
        })
    }
}

/// Count the steps of each kind.
pub fn kinds(steps: &[PlanStep]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for s in steps {
        *out.entry(format!("{:?}", s.kind)).or_default() += 1;
    }
    out
}
