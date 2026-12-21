//! Items (segments, their variants, chains) with their bars and their
//! settings, and the prerequisites that make chains.

use crate::{Hands, ItemType, Store};
use anyhow::{anyhow, bail, Result};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// An item with bars in a score, as it stands now: its definition, and its
/// current settings.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentRow {
    pub id: i64,
    pub item_type: ItemType,
    /// The segment a hand or tempo variant was made from.
    pub parent_id: Option<i64>,
    pub revision: String,
    pub score_revision: String,
    pub spec: String,
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub created_at: String,
    pub hands: Hands,
    /// Tempo as a percentage of the base segment's (100 for the base).
    pub tempo_percent: u32,
    /// The current name: a variant's is its segment's with the variant's
    /// hands and tempo after it.
    pub name: String,
    /// The current target tempo: a variant's is its share of its
    /// segment's.
    pub target_bpm: f64,
    /// Put away by the player (or with its segment, for a variant): kept
    /// with its takes, but no longer offered.
    pub archived: bool,
    /// The score reader version the segment is read with
    /// (`score::PARSER_VERSION` when it was defined; 1 before schema 6).
    pub parser_version: u32,
    /// The bars the segment covered when defined (`Segment::bars_key`);
    /// `None` for segments defined before schema 6.
    pub unfolded_bars: Option<String>,
}

impl SegmentRow {
    /// Not a variant: the item its variants are made from.
    pub fn is_base(&self) -> bool {
        self.parent_id.is_none()
    }
}

pub struct NewSegment<'a> {
    pub item_type: ItemType,
    /// For a hand or tempo variant: its segment.
    pub parent_id: Option<i64>,
    pub score_revision: &'a str,
    pub name: &'a str,
    pub spec: &'a str,
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub target_bpm: f64,
    pub hands: Hands,
    pub tempo_percent: u32,
    /// The score reader version `unfolded_start` and `unfolded_end` were
    /// worked out with; a variant's is its segment's.
    pub parser_version: u32,
    /// `Segment::bars_key` of the segment.
    pub unfolded_bars: Option<&'a str>,
}

/// Who changed a setting: the player, or a later build of the repertoire.
/// A repertoire update never overrides the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingSource {
    Player,
    Repertoire,
}

impl SettingSource {
    pub fn as_str(self) -> &'static str {
        match self {
            SettingSource::Player => "player",
            SettingSource::Repertoire => "repertoire",
        }
    }
}

/// A change to what an item is called, how fast it is meant to go, or
/// whether it is offered.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Name(String),
    TargetBpm(f64),
    Archived(bool),
}

impl Setting {
    pub fn field(&self) -> &'static str {
        match self {
            Setting::Name(_) => "name",
            Setting::TargetBpm(_) => "target_bpm",
            Setting::Archived(_) => "archived",
        }
    }

    fn value(&self) -> String {
        match self {
            Setting::Name(n) => n.clone(),
            Setting::TargetBpm(t) => t.to_string(),
            Setting::Archived(a) => (*a as u8).to_string(),
        }
    }
}

/// `right hand at 60%`, `both hands at 80%`, `left hand`; `None` for both
/// hands at full tempo.
pub fn variant_label(hands: Hands, tempo_percent: u32) -> Option<String> {
    let hand = match hands {
        Hands::Both => "both hands",
        Hands::Right => "right hand",
        Hands::Left => "left hand",
    };
    match (hands, tempo_percent) {
        (Hands::Both, 100) => None,
        (_, 100) => Some(hand.to_string()),
        (_, p) => Some(format!("{hand} at {p}%")),
    }
}

/// A target scaled to a tempo step, to the nearest whole quarter note per
/// minute.
pub fn scaled_bpm(base_bpm: f64, tempo_percent: u32) -> f64 {
    (base_bpm * tempo_percent as f64 / 100.0).round().max(1.0)
}

/// A `segments` row with its item and its latest settings, before a
/// variant takes its name and tempo from its segment.
struct RawSegment {
    row: SegmentRow,
    name: Option<String>,
    target_bpm: Option<String>,
    archived: Option<String>,
}

impl RawSegment {
    /// Settings over the definition, for a row that is not a variant.
    fn own(self) -> rusqlite::Result<SegmentRow> {
        let mut row = self.row;
        if let Some(n) = self.name {
            row.name = n;
        }
        if let Some(t) = self.target_bpm {
            row.target_bpm = parse_setting(&t)?;
        }
        if let Some(a) = self.archived {
            row.archived = a == "1";
        }
        Ok(row)
    }

    /// A variant's name and tempo from its segment's, already resolved;
    /// archived when it or its segment is.
    fn variant_of(self, parent: &SegmentRow) -> rusqlite::Result<SegmentRow> {
        let mut row = self.own()?;
        if let Some(what) = variant_label(row.hands, row.tempo_percent) {
            row.name = format!("{}, {what}", parent.name);
        } else {
            row.name = parent.name.clone();
        }
        row.target_bpm = scaled_bpm(parent.target_bpm, row.tempo_percent);
        row.archived |= parent.archived;
        Ok(row)
    }
}

/// Content hash of an item's boundaries within a score revision, with its
/// hands and tempo share. Both hands at 100 % hash as they did before
/// variants existed, and segments as they did before other items, so those
/// keep their revision.
pub fn segment_revision(
    item_type: ItemType,
    score_revision: &str,
    start: usize,
    end: usize,
    hands: Hands,
    tempo_percent: u32,
) -> String {
    let mut key = format!("{score_revision}:{start}:{end}");
    if hands != Hands::Both || tempo_percent != 100 {
        key.push_str(&format!(":{hands}:{tempo_percent}"));
    }
    if item_type != ItemType::Segment {
        key.push_str(&format!(":{item_type}"));
    }
    let mut h = Sha256::new();
    h.update(key.as_bytes());
    h.finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Store {
    /// Define an item with bars in a score, or find it defined already: an
    /// item is identified by its revision, whatever it is called. Returns
    /// whether it was defined now. A row of an earlier score reader version
    /// is kept, with its version, as long as it covers the same bars: its
    /// takes stay where they are.
    pub fn put_segment(&self, s: &NewSegment, now: &str) -> Result<(SegmentRow, bool)> {
        let revision = segment_revision(
            s.item_type,
            s.score_revision,
            s.unfolded_start,
            s.unfolded_end,
            s.hands,
            s.tempo_percent,
        );
        if let Some(existing) = self.segment_by_revision(&revision)? {
            if let (Some(had), Some(asked)) = (&existing.unfolded_bars, s.unfolded_bars) {
                if had != asked {
                    bail!(
                        "segment {} covers bars {had} of its score, not {asked}: the score reader changed how it unfolds the score",
                        existing.id
                    );
                }
            }
            return Ok((existing, false));
        }
        if let Some(parent) = s.parent_id {
            let p = self.segment(parent)?;
            if !p.is_base() {
                bail!("segment {parent} is itself a variant");
            }
            if p.score_revision != s.score_revision {
                bail!("a variant must be in its segment's score");
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO items (item_type, parent_id, created_at) VALUES (?1, ?2, ?3)",
            params![s.item_type.as_str(), s.parent_id, now],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO segments (id, revision, score_revision, name, spec, unfolded_start, unfolded_end, target_bpm, created_at, hands, tempo_percent, parser_version, unfolded_bars)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![id, revision, s.score_revision, s.name, s.spec, s.unfolded_start as i64, s.unfolded_end as i64, s.target_bpm, now, s.hands.as_str(), s.tempo_percent, s.parser_version, s.unfolded_bars],
        )?;
        tx.commit()?;
        Ok((self.segment(id)?, true))
    }

    /// Change one of an item's settings. A variant's name and tempo follow
    /// its segment's and cannot be set.
    pub fn set_item(
        &self,
        item_id: i64,
        setting: &Setting,
        source: SettingSource,
        now: &str,
    ) -> Result<()> {
        let parent: Option<i64> = self
            .conn
            .query_row(
                "SELECT parent_id FROM items WHERE id = ?1",
                [item_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow!("no item with id {item_id}"))?;
        match setting {
            Setting::Name(n) if n.trim().is_empty() => bail!("a name cannot be empty"),
            Setting::TargetBpm(t) if !(t.is_finite() && *t > 0.0) => {
                bail!("tempo must be a positive number of quarter notes per minute, not {t}")
            }
            Setting::Name(_) | Setting::TargetBpm(_) if parent.is_some() => bail!(
                "item {item_id} is a variant of {}: its name and tempo follow that segment's",
                parent.unwrap_or_default()
            ),
            _ => {}
        }
        if let (Setting::Archived(false), Some(p)) = (setting, parent) {
            if self.segment(p)?.archived {
                bail!("item {item_id} is a variant of archived segment {p}: restore that segment first");
            }
        }
        self.conn.execute(
            "INSERT INTO item_settings (item_id, created_at, field, value, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![item_id, now, setting.field(), setting.value(), source.as_str()],
        )?;
        Ok(())
    }

    /// Who last set one of an item's fields (`name`, `target_bpm` or
    /// `archived`), if anyone has since it was defined.
    pub fn setting_source(&self, item_id: i64, field: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT source FROM item_settings WHERE item_id = ?1 AND field = ?2 ORDER BY id DESC LIMIT 1",
                params![item_id, field],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Record that `item_id` builds on `requires_id`. Refuses a cycle.
    pub fn add_prerequisite(&self, item_id: i64, requires_id: i64, now: &str) -> Result<()> {
        if item_id == requires_id {
            bail!("an item cannot require itself");
        }
        // Refuse if `requires_id` already builds on `item_id`.
        let mut todo = vec![requires_id];
        let mut seen = std::collections::HashSet::new();
        while let Some(i) = todo.pop() {
            if i == item_id {
                bail!("item {requires_id} already builds on item {item_id}");
            }
            if seen.insert(i) {
                todo.extend(self.prerequisites(i)?);
            }
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO item_prerequisites (item_id, requires_id, created_at) VALUES (?1, ?2, ?3)",
            params![item_id, requires_id, now],
        )?;
        Ok(())
    }

    /// The items `item_id` builds on directly.
    pub fn prerequisites(&self, item_id: i64) -> Result<Vec<i64>> {
        let mut st = self.conn.prepare(
            "SELECT requires_id FROM item_prerequisites WHERE item_id = ?1 ORDER BY requires_id",
        )?;
        let rows = st.query_map([item_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every item scheduled as a chain, with the items it is made of: each
    /// item of type chain, and each segment that is not a variant but has
    /// prerequisites. That is a whole piece added before chains existed:
    /// its item stays a segment, so its takes stay where they are, and its
    /// parts were added later.
    ///
    /// Like [`Store::segments`], this includes archived chains and archived
    /// parts: a chain unlocks once its parts that are not archived are
    /// learnt, so filter on [`SegmentRow::archived`] where that matters.
    pub fn chains(&self) -> Result<std::collections::BTreeMap<i64, Vec<i64>>> {
        let mut out = std::collections::BTreeMap::new();
        let mut st = self.conn.prepare(
            "SELECT id FROM items WHERE item_type = 'chain'
             UNION
             SELECT i.id FROM items i
             WHERE i.item_type = 'segment' AND i.parent_id IS NULL
               AND EXISTS (SELECT 1 FROM item_prerequisites p WHERE p.item_id = i.id)",
        )?;
        for id in st.query_map([], |r| r.get::<_, i64>(0))? {
            out.insert(id?, Vec::new());
        }
        let mut st = self.conn.prepare(
            "SELECT item_id, requires_id FROM item_prerequisites ORDER BY item_id, requires_id",
        )?;
        for pair in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (item, requires) = pair?;
            if let Some(parts) = out.get_mut(&item) {
                parts.push(requires);
            }
        }
        Ok(out)
    }

    const SEGMENT_QUERY: &'static str =
        "SELECT s.id, i.item_type, i.parent_id, s.revision, s.score_revision, s.name, s.spec,
                s.unfolded_start, s.unfolded_end, s.target_bpm, s.created_at, s.hands, s.tempo_percent,
                (SELECT value FROM item_settings x WHERE x.item_id = s.id AND x.field = 'name' ORDER BY x.id DESC LIMIT 1),
                (SELECT value FROM item_settings x WHERE x.item_id = s.id AND x.field = 'target_bpm' ORDER BY x.id DESC LIMIT 1),
                (SELECT value FROM item_settings x WHERE x.item_id = s.id AND x.field = 'archived' ORDER BY x.id DESC LIMIT 1),
                s.parser_version, s.unfolded_bars
         FROM segments s JOIN items i ON i.id = s.id";

    fn raw_segment(r: &rusqlite::Row) -> rusqlite::Result<RawSegment> {
        let text = |i: usize, e: String| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into())
        };
        Ok(RawSegment {
            row: SegmentRow {
                id: r.get(0)?,
                item_type: r.get::<_, String>(1)?.parse().map_err(|e| text(1, e))?,
                parent_id: r.get(2)?,
                revision: r.get(3)?,
                score_revision: r.get(4)?,
                name: r.get(5)?,
                spec: r.get(6)?,
                unfolded_start: r.get::<_, i64>(7)? as usize,
                unfolded_end: r.get::<_, i64>(8)? as usize,
                target_bpm: r.get(9)?,
                created_at: r.get(10)?,
                hands: r.get::<_, String>(11)?.parse().map_err(|e| text(11, e))?,
                tempo_percent: r.get(12)?,
                archived: false,
                parser_version: r.get(16)?,
                unfolded_bars: r.get(17)?,
            },
            name: r.get(13)?,
            target_bpm: r.get(14)?,
            archived: r.get(15)?,
        })
    }

    fn raw_where(&self, filter: &str, arg: impl rusqlite::ToSql) -> Result<Option<RawSegment>> {
        Ok(self
            .conn
            .query_row(
                &format!("{} WHERE {filter}", Self::SEGMENT_QUERY),
                [arg],
                Self::raw_segment,
            )
            .optional()?)
    }

    /// Resolve a row's settings, and a variant's from its segment's.
    fn resolve(&self, raw: RawSegment) -> Result<SegmentRow> {
        Ok(match raw.row.parent_id {
            None => raw.own()?,
            Some(p) => {
                let parent = self
                    .raw_where("s.id = ?1", p)?
                    .ok_or_else(|| anyhow!("segment {} has no segment {p}", raw.row.id))?
                    .own()?;
                raw.variant_of(&parent)?
            }
        })
    }

    /// The item with this revision (see [`segment_revision`]), if it is
    /// defined.
    pub fn segment_by_revision(&self, revision: &str) -> Result<Option<SegmentRow>> {
        match self.raw_where("s.revision = ?1", revision)? {
            Some(raw) => Ok(Some(self.resolve(raw)?)),
            None => Ok(None),
        }
    }

    pub fn segment(&self, id: i64) -> Result<SegmentRow> {
        let raw = self
            .raw_where("s.id = ?1", id)?
            .ok_or_else(|| anyhow!("no segment with id {id}"))?;
        self.resolve(raw)
    }

    /// Every segment and variant, archived ones included, in the order
    /// they were defined.
    pub fn segments(&self) -> Result<Vec<SegmentRow>> {
        self.segments_where("", [])
    }

    /// The segments and variants of one score, archived ones included, in
    /// the order they were defined. A variant is on its segment's score.
    pub fn segments_of(&self, score_revision: &str) -> Result<Vec<SegmentRow>> {
        self.segments_where("WHERE s.score_revision = ?1", [score_revision])
    }

    /// How many variants a segment has, archived ones included.
    pub fn variant_count(&self, segment: i64) -> Result<usize> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM items i JOIN segments s ON s.id = i.id WHERE i.parent_id = ?1",
            [segment],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    fn segments_where(
        &self,
        filter: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<SegmentRow>> {
        let mut st = self
            .conn
            .prepare_cached(&format!("{} {filter} ORDER BY s.id", Self::SEGMENT_QUERY))?;
        let raws = st
            .query_map(params, Self::raw_segment)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut bases: HashMap<i64, SegmentRow> = HashMap::new();
        let mut variants = Vec::new();
        let mut order = Vec::with_capacity(raws.len());
        for raw in raws {
            order.push(raw.row.id);
            if raw.row.parent_id.is_some() {
                variants.push(raw);
            } else {
                let row = raw.own()?;
                bases.insert(row.id, row);
            }
        }
        let mut resolved: HashMap<i64, SegmentRow> = HashMap::new();
        for raw in variants {
            let p = raw.row.parent_id.unwrap_or_default();
            let parent = bases
                .get(&p)
                .ok_or_else(|| anyhow!("segment {} has no segment {p}", raw.row.id))?;
            let row = raw.variant_of(parent)?;
            resolved.insert(row.id, row);
        }
        resolved.extend(bases);
        Ok(order
            .into_iter()
            .filter_map(|id| resolved.remove(&id))
            .collect())
    }
}

fn parse_setting<T: std::str::FromStr>(v: &str) -> rusqlite::Result<T>
where
    T::Err: std::fmt::Display,
{
    v.parse().map_err(|e: T::Err| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("setting {v:?}: {e}").into(),
        )
    })
}
