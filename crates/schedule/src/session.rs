//! One Auto-schedule session as the desktop app runs it: a
//! [`planner::Session`] fed from the log, and the escape hatches of
//! docs/DESIGN.md (Transparent choices and escape hatches).
//!
//! Every call takes the [`At`] to rebuild the learner at, so the caller
//! reads the clock once per call and tests pin it. After each take the
//! learner is rebuilt from the whole log and the take recorded
//! ([`AutoSession::act`] with [`Action::Record`]); then the planner picks
//! again. `Next item` skips an item for the rest of the practice day: the
//! skips are kept in the profile ([`crate::skips`]) and handed to every
//! session started that day.

use crate::overview::titles;
use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, NaiveDate, Utc};
use eval::Rating;
use learner::{At, ItemKind, Learner, Step};
use planner::{End, Kind, Phase, PlanStep, Played, Session};
use score::Hands;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use store::{PieceStatus, Store};
use ts_rs::TS;

/// What a step asks the player to do (`planner::Kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    ColdReview,
    Probe,
    Acquisition,
    Repair,
    PlayThrough,
}

impl From<Kind> for StepKind {
    fn from(k: Kind) -> StepKind {
        match k {
            Kind::ColdReview => StepKind::ColdReview,
            Kind::Probe => StepKind::Probe,
            Kind::Acquisition => StepKind::Acquisition,
            Kind::Repair => StepKind::Repair,
            Kind::PlayThrough => StepKind::PlayThrough,
        }
    }
}

impl From<StepKind> for Kind {
    fn from(k: StepKind) -> Kind {
        match k {
            StepKind::ColdReview => Kind::ColdReview,
            StepKind::Probe => Kind::Probe,
            StepKind::Acquisition => Kind::Acquisition,
            StepKind::Repair => Kind::Repair,
            StepKind::PlayThrough => Kind::PlayThrough,
        }
    }
}

/// Where a step sits in the session arc (`planner::Phase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum StepPhase {
    Opener,
    Core,
    Closer,
    Extra,
}

impl From<Phase> for StepPhase {
    fn from(p: Phase) -> StepPhase {
        match p {
            Phase::Opener => StepPhase::Opener,
            Phase::Core => StepPhase::Core,
            Phase::Closer => StepPhase::Closer,
            Phase::Extra => StepPhase::Extra,
        }
    }
}

/// Why a session ended (`planner::End`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SessionEnd {
    BudgetSpent,
    Closed,
    NothingToOffer,
}

impl From<End> for SessionEnd {
    fn from(e: End) -> SessionEnd {
        match e {
            End::BudgetSpent => SessionEnd::BudgetSpent,
            End::Closed => SessionEnd::Closed,
            End::NothingToOffer => SessionEnd::NothingToOffer,
        }
    }
}

/// A step of a segment's ladder the player can pick.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct LadderStep {
    pub hands: Hands,
    pub tempo_percent: u32,
    /// `Both 80%`, `RH 60%`.
    pub label: String,
    /// The step offered now.
    pub current: bool,
}

/// The step to play, as the window shows it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct StepView {
    /// The item to play: the segment, a hand or tempo variant of it, or a
    /// whole piece.
    pub item_id: i64,
    /// The segment or whole piece it belongs to.
    pub base_id: i64,
    pub piece_title: String,
    /// The base item's name and bars (`all` for a whole piece).
    pub name: String,
    pub spec: String,
    pub kind: StepKind,
    pub phase: StepPhase,
    pub hands: Hands,
    pub tempo_percent: u32,
    /// Play it as a cold review: unguided, keep-going, feedback after.
    pub cold: bool,
    /// Whether the metronome starts on (always toggleable).
    pub metronome: bool,
    /// Wait mode is suggested: switched on for the take, unless the player
    /// switches it off.
    pub wait_mode: bool,
    /// Seconds one take is expected to last, and the step (its mini-block).
    pub take_secs: f64,
    pub est_secs: f64,
    /// Why it was chosen now.
    pub reason: String,
    /// The base item's target tempo, which `−`/`+` change, and the step's
    /// own share of it.
    pub target_bpm: f64,
    pub tempo_bpm: f64,
    /// During acquisition or repair (or a probe, to jump onto the ladder):
    /// the steps the player may pick. Empty otherwise.
    pub ladder: Vec<LadderStep>,
    pub can_step_up: bool,
    pub can_step_down: bool,
    /// A segment can be archived; a whole piece cannot.
    pub can_archive: bool,
}

/// The session as the window shows it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct SessionView {
    pub budget_secs: f64,
    pub remaining_secs: f64,
    /// Takes recorded in the session, and the items they played.
    pub takes: usize,
    pub items: usize,
    /// What to play now; `None` once the session is over (`end` says why).
    pub step: Option<StepView>,
    pub end: Option<SessionEnd>,
    /// A line for the player about the end: "All caught up for today".
    pub message: Option<String>,
    /// Once the session ran dry with time left: what the player may still
    /// pick. Never started on their own.
    pub extras: Vec<StepView>,
    /// Every piece is paused (or none was added): suggest making one
    /// Active. A library of Maintaining pieces is just caught up.
    pub suggest_activate: bool,
    /// A quiet line, with no button: once a session ran dry in a library
    /// with nothing Active (only Maintaining pieces), that marking a piece
    /// Active would bring new material.
    pub hint: Option<String>,
    /// Items skipped for the rest of today.
    pub skipped: usize,
}

/// What the player does in a session.
#[derive(Clone, Debug, PartialEq, Deserialize, TS)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// A take was saved, of the step or of anything else; sent once its
    /// report is left, so a grade the player corrected there counts.
    Record {
        take_id: i64,
    },
    /// `Next item`: skip the step's item for the rest of the day.
    Skip,
    StepUp,
    StepDown,
    /// Pick a step of the ladder for the rest of the block (a probe: start
    /// on the ladder there).
    Choose {
        hands: Hands,
        tempo_percent: u32,
    },
    /// Give the step's segment (or whole piece) another target tempo, and
    /// re-plan.
    Tempo {
        bpm: f64,
    },
    /// Archive the step's segment, and re-plan.
    Archive,
    /// Start an extra offered once the session ran dry.
    Extra {
        base_id: i64,
        kind: StepKind,
    },
}

/// The `meta` key a session under way is kept under.
const SESSION_KEY: &str = "auto_schedule_session";

/// One Auto-schedule session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoSession {
    session: Session,
    /// The practice day it started on: whose skips it keeps.
    day: NaiveDate,
    started: DateTime<Utc>,
    /// Takes recorded, by id, and the base items they played.
    takes: Vec<i64>,
    items: BTreeSet<i64>,
}

impl AutoSession {
    /// A session of `minutes` starting at `at`, with the day's earlier
    /// skips.
    pub fn start(st: &Store, at: At, minutes: f64) -> Result<AutoSession> {
        if !(minutes.is_finite() && (1.0..=240.0).contains(&minutes)) {
            bail!("a session lasts between a minute and four hours, not {minutes} minutes");
        }
        let skipped = crate::skips::load(st, at.today);
        Ok(AutoSession {
            session: Session::new(minutes, at.now).with_skipped(skipped),
            day: at.today,
            started: at.now,
            takes: Vec::new(),
            items: BTreeSet::new(),
        })
    }

    pub fn started(&self) -> DateTime<Utc> {
        self.started
    }

    /// Keep the session in the profile's state, so quitting the app does not
    /// lose it: its block, its closer and its counts.
    pub fn save(&self, st: &Store) -> Result<()> {
        st.set_meta_value(SESSION_KEY, &serde_json::to_string(self)?)
    }

    /// The session kept with [`AutoSession::save`], if it started on the
    /// practice day of `at` and has not been forgotten.
    pub fn resume(st: &Store, at: At) -> Option<AutoSession> {
        let s: AutoSession = serde_json::from_str(&st.meta_value(SESSION_KEY).ok()??).ok()?;
        (s.day == at.today).then_some(s)
    }

    /// The session is over: nothing to resume.
    pub fn forget(st: &Store) -> Result<()> {
        st.set_meta_value(SESSION_KEY, "")
    }

    /// The session now: the step to play, or why it is over.
    pub fn view(&mut self, st: &Store, at: At) -> Result<SessionView> {
        let l = learner::load(st, at)?;
        self.view_with(st, &l)
    }

    /// Do what the player asked, then show the session. A tempo change and
    /// an archive are written to `st`, as is a skip (to the profile's
    /// state), so `st` must be writable.
    pub fn act(&mut self, st: &Store, at: At, action: Action) -> Result<SessionView> {
        let l = learner::load(st, at)?;
        // The step on offer: what the escape hatches act on. Not asked for
        // before a take is recorded: the take is in the log already, and
        // the block it belongs to must not end before it is counted.
        let mut session = self.session.clone();
        let mut base = || {
            session
                .next(&l)
                .map(|s| s.base_id)
                .ok_or_else(|| anyhow!("no step is on offer"))
        };
        match action {
            Action::Record { take_id } => {
                if !self.takes.contains(&take_id) {
                    let row = st.take_row(take_id)?;
                    // The player's corrected grade, if they gave one in
                    // the report, else the evaluator's.
                    let corrected = st.grade_corrections()?.remove(&take_id);
                    let latest = st.evaluations(take_id)?.pop();
                    let rating = corrected
                        .as_deref()
                        .or(latest.as_ref().and_then(|e| e.record.rating.as_deref()))
                        .and_then(parse_rating);
                    self.session.record(
                        &l,
                        Played {
                            item_id: row.segment_id,
                            rating,
                            cold_review: latest.is_some_and(|e| e.record.cold_review),
                        },
                    );
                    self.takes.push(take_id);
                    if let Some((b, _)) = l.base_of(row.segment_id) {
                        self.items.insert(b);
                    }
                }
            }
            Action::Skip => {
                let b = base()?;
                self.session.skip(&l, b);
                // For the practice day it was made in, even in a session
                // that started the day before.
                crate::skips::save(st, at.today, &[b].into())?;
            }
            Action::StepUp => {
                self.session
                    .step_up(&l)
                    .ok_or_else(|| anyhow!("there is no step up from here"))?;
            }
            Action::StepDown => {
                self.session
                    .step_down(&l)
                    .ok_or_else(|| anyhow!("there is no step down from here"))?;
            }
            Action::Choose {
                hands,
                tempo_percent,
            } => {
                self.session
                    .choose_step(&l, Step::new(hands, tempo_percent))
                    .ok_or_else(|| anyhow!("that step is not on this segment's ladder"))?;
            }
            Action::Tempo { bpm } => {
                practice::items::set_target_tempo(st, base()?, bpm)?;
                self.session.replan();
            }
            Action::Archive => {
                let b = base()?;
                if l.item(b).is_some_and(|i| i.kind == ItemKind::Chain) {
                    bail!("a whole piece cannot be archived; pause the piece instead");
                }
                practice::items::archive_segment(st, b)?;
                self.session.replan();
            }
            Action::Extra { base_id, kind } => {
                let kind = Kind::from(kind);
                let extra = self
                    .session
                    .extras(&l)
                    .into_iter()
                    .find(|e| e.base_id == base_id && e.kind == kind)
                    .ok_or_else(|| anyhow!("that extra is no longer on offer"))?;
                self.session
                    .pick(&l, &extra)
                    .ok_or_else(|| anyhow!("that extra is no longer on offer"))?;
            }
        }
        // The log changed (a take, a tempo, an archive): look again.
        let l = learner::load(st, at)?;
        self.view_with(st, &l)
    }

    fn view_with(&mut self, st: &Store, l: &Learner) -> Result<SessionView> {
        let names = Names::read(st)?;
        let step = self.session.next(l);
        let end = if step.is_none() {
            self.session.ended()
        } else {
            None
        };
        let extras = if end == Some(End::NothingToOffer) {
            self.session.extras(l)
        } else {
            Vec::new()
        };
        let pieces = st.pieces()?;
        let suggest_activate = pieces.iter().all(|p| p.status == PieceStatus::Paused);
        let hint = (end == Some(End::NothingToOffer)
            && !suggest_activate
            && !pieces.iter().any(|p| p.status == PieceStatus::Active))
        .then(|| "Mark a piece Active to learn something new.".to_string());
        let message = end.map(|e| {
            match e {
                End::Closed => "That's the session. Well played.",
                End::BudgetSpent => "Time's up for this session.",
                End::NothingToOffer if suggest_activate => {
                    "Nothing to practise: every piece is paused."
                }
                End::NothingToOffer => "All caught up for today.",
            }
            .to_string()
        });
        Ok(SessionView {
            budget_secs: self.session.remaining_secs(self.started),
            remaining_secs: self.session.remaining_secs(l.at().now),
            takes: self.takes.len(),
            items: self.items.len(),
            step: step.map(|s| names.step(l, &s, true)),
            end: end.map(Into::into),
            message,
            extras: extras.iter().map(|s| names.step(l, s, false)).collect(),
            suggest_activate,
            hint,
            skipped: self.session.skipped().len(),
        })
    }
}

fn parse_rating(s: &str) -> Option<Rating> {
    serde_json::from_value(serde_json::Value::String(s.to_ascii_lowercase())).ok()
}

/// The names the window shows, read once per view.
pub(crate) struct Names {
    rows: HashMap<i64, store::SegmentRow>,
    titles: HashMap<String, String>,
}

impl Names {
    pub(crate) fn read(st: &Store) -> Result<Names> {
        Ok(Names {
            rows: st.segments()?.into_iter().map(|r| (r.id, r)).collect(),
            titles: titles(st)?,
        })
    }

    /// A planner step as the window shows it; with `controls`, the ladder
    /// to pick from.
    pub(crate) fn step(&self, l: &Learner, s: &PlanStep, controls: bool) -> StepView {
        let base = self.rows.get(&s.base_id);
        let target_bpm = base.map(|r| r.target_bpm).unwrap_or_default();
        let on_ladder = matches!(s.kind, Kind::Acquisition | Kind::Repair | Kind::Probe);
        let ladder = match l.ladder(s.base_id) {
            Some(ladder) if controls && on_ladder => {
                let mut steps: Vec<Step> = ladder.steps().collect();
                // Hands alone at full tempo repair a hand that keeps
                // failing: offered when the segment has them.
                for h in [Hands::Right, Hands::Left] {
                    let r = Step::new(h, 100);
                    if ladder.has(r) {
                        steps.insert(steps.len().saturating_sub(1), r);
                    }
                }
                steps
            }
            _ => Vec::new(),
        };
        let at_top = s.step == Step::TOP;
        let bottom = ladder.first().copied();
        StepView {
            item_id: s.item_id,
            base_id: s.base_id,
            piece_title: self.titles.get(&s.piece).cloned().unwrap_or_default(),
            name: base.map(|r| r.name.clone()).unwrap_or_default(),
            spec: base.map(|r| r.spec.clone()).unwrap_or_default(),
            kind: s.kind.into(),
            phase: s.phase.into(),
            hands: s.step.hands,
            tempo_percent: s.step.tempo_percent,
            cold: s.cold,
            metronome: s.metronome,
            wait_mode: s.wait_mode,
            take_secs: s.take_secs.round(),
            est_secs: s.est_secs.round(),
            reason: s.reason.clone(),
            target_bpm,
            tempo_bpm: store::scaled_bpm(target_bpm, s.step.tempo_percent),
            can_step_up: controls && matches!(s.kind, Kind::Acquisition | Kind::Repair) && !at_top,
            can_step_down: controls
                && (s.kind == Kind::Probe
                    || (matches!(s.kind, Kind::Acquisition | Kind::Repair)
                        && bottom.is_some_and(|b| b != s.step))),
            can_archive: l
                .item(s.base_id)
                .is_some_and(|i| i.kind == ItemKind::Segment),
            ladder: ladder
                .into_iter()
                .map(|st| LadderStep {
                    hands: st.hands,
                    tempo_percent: st.tempo_percent,
                    label: st.to_string(),
                    current: st == s.step,
                })
                .collect(),
        }
    }
}
