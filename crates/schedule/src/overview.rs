//! What Auto schedule shows before a session (the desktop's home screen)
//! and `piano status` prints: the repertoire's health, the week's minutes,
//! the pieces it practises, and where each item stands. No streaks and no
//! overdue counts (docs/DESIGN.md, No streaks).

use anyhow::Result;
use learner::{At, HealthSummary, ItemKind, Learner, Regime};
use serde::Serialize;
use std::collections::HashMap;
use store::{PieceStatus, Store};
use ts_rs::TS;

/// The time budgets offered, in minutes.
pub const BUDGETS: [u32; 4] = [10, 15, 20, 30];

/// The budget picked unless the player picks another.
pub const DEFAULT_BUDGET: u32 = 15;

/// A piece of the library, as Auto schedule sees it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct PieceLine {
    pub piece_id: i64,
    pub title: String,
    pub status: PieceStatus,
    /// Its items that are not archived.
    pub health: HealthSummary,
}

/// Why there is nothing for Auto schedule to practise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Empty {
    /// Nothing has been added to the library.
    NoPieces,
    /// Every piece is paused: Free play only.
    AllPaused,
}

/// The Auto-schedule home screen.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct Home {
    /// The items of the pieces that are not paused.
    pub health: HealthSummary,
    /// Minutes played in the seven practice days ending today.
    pub weekly_minutes: f64,
    pub today_minutes: f64,
    /// Every piece of the library: Active, then Maintaining, then Paused,
    /// each in the order they were added.
    pub pieces: Vec<PieceLine>,
    /// Set when there is nothing to schedule: the friendly empty state.
    pub empty: Option<Empty>,
    /// Items skipped for the rest of today (`Next item`).
    pub skipped_today: usize,
    pub budgets: Vec<u32>,
    pub default_budget: u32,
}

/// Each library piece's title: the repertoire's for a repertoire piece,
/// else the one its score gives.
pub fn titles(st: &Store) -> Result<HashMap<String, String>> {
    titles_among(st, &st.pieces()?)
}

/// [`titles`], with the library's pieces already read.
fn titles_among(st: &Store, pieces: &[store::PieceRow]) -> Result<HashMap<String, String>> {
    let mut out = st.score_titles()?;
    for p in pieces {
        if let Some(r) = practice::repertoire::find(&p.score_revision)? {
            out.insert(p.score_revision.clone(), r.title);
        }
    }
    Ok(out)
}

fn order(s: PieceStatus) -> u8 {
    match s {
        PieceStatus::Active => 0,
        PieceStatus::Maintaining => 1,
        PieceStatus::Paused => 2,
    }
}

/// The home screen, from the learner rebuilt at `l.at()`.
pub fn home(st: &Store, l: &Learner) -> Result<Home> {
    let rows = st.pieces()?;
    home_among(st, l, &rows, &titles_among(st, &rows)?)
}

/// [`home`], with the library's pieces and their titles already read.
fn home_among(
    st: &Store,
    l: &Learner,
    rows: &[store::PieceRow],
    titles: &HashMap<String, String>,
) -> Result<Home> {
    let mut pieces: Vec<PieceLine> = rows
        .iter()
        .map(|p| PieceLine {
            piece_id: p.id,
            title: titles.get(&p.score_revision).cloned().unwrap_or_default(),
            status: p.status,
            health: l.piece_health(&p.score_revision),
        })
        .collect();
    pieces.sort_by_key(|p| order(p.status));
    let empty = if pieces.is_empty() {
        Some(Empty::NoPieces)
    } else if pieces.iter().all(|p| p.status == PieceStatus::Paused) {
        Some(Empty::AllPaused)
    } else {
        None
    };
    let today = l.at().today;
    Ok(Home {
        health: l.health(),
        weekly_minutes: round1(l.weekly_minutes()),
        today_minutes: round1(l.minutes_by_day().get(&today).copied().unwrap_or(0.0)),
        pieces,
        empty,
        skipped_today: crate::skips::load(st, today).len(),
        budgets: BUDGETS.to_vec(),
        default_budget: DEFAULT_BUDGET,
    })
}

fn round1(x: f64) -> f64 {
    // An empty sum of floats is -0.0.
    (x * 10.0).round() / 10.0 + 0.0
}

/// One item of `piano status`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemLine {
    pub id: i64,
    pub piece: String,
    #[serde(serialize_with = "status_str")]
    pub piece_status: PieceStatus,
    pub name: String,
    pub spec: String,
    pub kind: ItemKind,
    pub health: learner::Health,
    pub regime: Regime,
    /// In acquisition, the ladder step (`Both 80%`).
    pub step: Option<String>,
    /// Today's repair step after a lapse.
    pub repair: Option<String>,
    pub wait_suggested: bool,
    /// In retention: the chance of recalling it now.
    pub retrievability: Option<f64>,
    pub stability_days: Option<f32>,
    pub reviews: u32,
    pub lapses: u32,
    /// Practice days with a clean take, towards graduating.
    pub clean_days: usize,
    /// For a segment that graduated on a warm take: when its first cold
    /// review falls due.
    pub first_review_due: Option<chrono::NaiveDate>,
    /// For a whole piece: whether Auto schedule may offer it yet.
    pub unlocked: bool,
    pub played_today: bool,
    pub skipped_today: bool,
}

fn status_str<S: serde::Serializer>(s: &PieceStatus, ser: S) -> Result<S::Ok, S::Error> {
    ser.serialize_str(s.as_str())
}

/// What `piano status` prints.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    pub now: chrono::DateTime<chrono::Utc>,
    pub practice_day: chrono::NaiveDate,
    #[serde(flatten)]
    pub home: Home,
    /// The items of the pieces Auto schedule practises (with `all`, of
    /// every piece), archived ones left out, in score order.
    pub items: Vec<ItemLine>,
}

/// The repertoire's state for `piano status`, at `at`.
pub fn status(st: &Store, at: At, all: bool) -> Result<Status> {
    // The log's segments and pieces, read once for the learner and the
    // lines below.
    let segments = st.segments()?;
    let piece_rows = st.pieces()?;
    let l = learner::rebuild(&crate::gather_among(st, &segments, &piece_rows)?, at);
    let titles = titles_among(st, &piece_rows)?;
    let home = home_among(st, &l, &piece_rows, &titles)?;
    let rows: HashMap<i64, store::SegmentRow> = segments.into_iter().map(|r| (r.id, r)).collect();
    let skipped = crate::skips::load(st, at.today);
    let mut items: Vec<ItemLine> = l
        .items()
        .filter(|i| !i.archived)
        .filter(|i| all || l.piece_status(&i.piece) != PieceStatus::Paused)
        .map(|i| {
            let row = rows.get(&i.id);
            ItemLine {
                id: i.id,
                piece: titles.get(&i.piece).cloned().unwrap_or_default(),
                piece_status: l.piece_status(&i.piece),
                name: row.map(|r| r.name.clone()).unwrap_or_default(),
                spec: row.map(|r| r.spec.clone()).unwrap_or_default(),
                kind: i.kind,
                health: i.health(at),
                regime: i.regime,
                step: i.step.map(|s| s.to_string()),
                repair: i.repair.map(|r| r.step.to_string()),
                wait_suggested: i.wait_suggested,
                retrievability: i
                    .retrievability(at.now)
                    .map(|r| (r * 1000.0).round() / 1000.0),
                stability_days: i.memory.map(|m| (m.stability * 10.0).round() / 10.0),
                reviews: i.reviews,
                lapses: i.lapses,
                clean_days: i.clean_days.len(),
                first_review_due: i.first_review_due(),
                unlocked: i.unlocked,
                played_today: i.played_today,
                skipped_today: skipped.contains(&i.id),
            }
        })
        .collect();
    // Pieces as the home screen lists them; items in score order.
    let mut revs: Vec<(u8, i64, String)> = piece_rows
        .into_iter()
        .map(|p| (order(p.status), p.id, p.score_revision))
        .collect();
    revs.sort();
    let piece_order: HashMap<String, usize> = revs
        .into_iter()
        .enumerate()
        .map(|(n, (_, _, rev))| (rev, n))
        .collect();
    let place: HashMap<i64, (usize, usize, usize)> = l
        .items()
        .map(|i| {
            let p = piece_order.get(&i.piece).copied().unwrap_or(usize::MAX);
            (i.id, (p, i.bars.start, i.bars.end))
        })
        .collect();
    items.sort_by_key(|i| {
        let (piece, start, end) = place.get(&i.id).copied().unwrap_or_default();
        (piece, i.kind == ItemKind::Chain, start, end, i.id)
    });
    Ok(Status {
        now: at.now,
        practice_day: at.today,
        home,
        items,
    })
}
