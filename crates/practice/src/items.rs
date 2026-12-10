//! What the player changes about items and pieces, for the CLI and the
//! desktop app alike: archive or restore a segment, give it another target
//! tempo or name, and set a piece's practice status. Each change is
//! appended to the log; the takes stay as they were.
//!
//! Archiving a segment and adjusting its target tempo are the escape
//! hatches for predefined splits that do not suit the player (see
//! docs/DESIGN.md, Hand and tempo variants). A variant follows its
//! segment's name and tempo, and is archived with it.

use crate::pipeline::{now, valid_tempo};
use crate::repertoire;
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use store::{PieceRow, PieceStatus, Setting, SettingSource, Store};
use ts_rs::TS;

/// An item's settings before and after a change.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct ItemChange {
    pub id: i64,
    /// What changed: `name`, `target_bpm` or `archived`.
    pub field: String,
    pub before_name: String,
    pub name: String,
    pub before_target_bpm: f64,
    pub target_bpm: f64,
    pub was_archived: bool,
    pub archived: bool,
    /// How many hand and tempo variants follow it.
    pub variants: usize,
}

impl ItemChange {
    /// `Segment 3 "Minuet, bars 1-4" now has a target of 96 bpm (was 90),
    /// with its 8 variants.`
    pub fn message(&self) -> String {
        let id = self.id;
        let with = if self.variants > 0 {
            format!(", with its {} variants", self.variants)
        } else {
            String::new()
        };
        match (self.field.as_str(), self.archived) {
            ("name", _) => format!(
                "Segment {id} \"{}\" is now \"{}\"{with}.",
                self.before_name, self.name
            ),
            ("target_bpm", _) => format!(
                "Segment {id} \"{}\" now has a target of {} bpm (was {}){with}.",
                self.name, self.target_bpm, self.before_target_bpm
            ),
            (_, true) => format!(
                "Segment {id} \"{}\" is archived{with}: its takes are kept, and `piano segment restore {id}` brings it back.",
                self.name
            ),
            (_, false) => format!("Segment {id} \"{}\" is back{with}.", self.name),
        }
    }
}

/// Change one of a segment's settings, as the player. A variant's name and
/// tempo follow its segment's and cannot be set.
pub fn change_item(st: &Store, id: i64, setting: Setting) -> Result<ItemChange> {
    let before = st.segment(id)?;
    st.set_item(id, &setting, SettingSource::Player, &now())?;
    let after = st.segment(id)?;
    let variants = st
        .segments()?
        .iter()
        .filter(|v| v.parent_id == Some(id))
        .count();
    Ok(ItemChange {
        id,
        field: setting.field().to_string(),
        before_name: before.name,
        name: after.name,
        before_target_bpm: before.target_bpm,
        target_bpm: after.target_bpm,
        was_archived: before.archived,
        archived: after.archived,
        variants,
    })
}

/// Put a segment away, with its variants: its takes are kept, and it is
/// no longer offered or scheduled.
pub fn archive_segment(st: &Store, id: i64) -> Result<ItemChange> {
    change_item(st, id, Setting::Archived(true))
}

/// Bring an archived segment back, with its variants.
pub fn restore_segment(st: &Store, id: i64) -> Result<ItemChange> {
    change_item(st, id, Setting::Archived(false))
}

/// Give a segment another target tempo, in quarter notes per minute. Its
/// variants follow at their share of it.
pub fn set_target_tempo(st: &Store, id: i64, bpm: f64) -> Result<ItemChange> {
    change_item(st, id, Setting::TargetBpm(valid_tempo(bpm)?))
}

/// Give a segment another name.
pub fn rename_segment(st: &Store, id: i64, name: &str) -> Result<ItemChange> {
    change_item(st, id, Setting::Name(name.trim().to_string()))
}

/// The piece of the library a player names: a repertoire id
/// (`schumann-op68-18`), or the start of a score revision.
pub fn find_piece(st: &Store, name: &str) -> Result<PieceRow> {
    if let Ok(found) = repertoire::pick(&[name.to_string()], false) {
        return match repertoire::added_revision(st, &found[0])? {
            Some(rev) => st
                .piece(&rev)?
                .ok_or_else(|| anyhow!("{name} is not in the library")),
            None => bail!("{name} is not in the library: add it first"),
        };
    }
    let mut pieces: Vec<PieceRow> = st
        .pieces()?
        .into_iter()
        .filter(|p| !name.is_empty() && p.score_revision.starts_with(name))
        .collect();
    if pieces.len() > 1 {
        bail!("{name:?} names more than one piece of the library");
    }
    pieces
        .pop()
        .ok_or_else(|| anyhow!("no piece {name:?} in the library"))
}

/// A piece's practice status before and after a change.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct PieceStatusChange {
    pub piece_id: i64,
    #[ts(type = "\"active\" | \"maintaining\" | \"paused\"")]
    pub before: PieceStatus,
    #[ts(type = "\"active\" | \"maintaining\" | \"paused\"")]
    pub status: PieceStatus,
}

/// Set whether Auto schedule practises a piece of the library, as the
/// player.
pub fn set_piece_status(
    st: &Store,
    piece_id: i64,
    status: PieceStatus,
) -> Result<PieceStatusChange> {
    let before = st
        .pieces()?
        .into_iter()
        .find(|p| p.id == piece_id)
        .ok_or_else(|| anyhow!("no piece with id {piece_id} in the library"))?
        .status;
    st.set_piece_status(piece_id, status, SettingSource::Player, &now())?;
    Ok(PieceStatusChange {
        piece_id,
        before,
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn added() -> (Store, repertoire::Piece, Vec<repertoire::AddedSegment>) {
        let st = Store::open_in_memory().unwrap();
        let p = repertoire::pick(&["schumann-op68-18".into()], false)
            .unwrap()
            .remove(0);
        let added = repertoire::add_piece(&st, &p).unwrap();
        (st, p, added)
    }

    #[test]
    fn segments_are_archived_restored_and_retimed_with_their_variants() {
        let (st, p, added) = added();
        let id = added[0].id;
        let c = archive_segment(&st, id).unwrap();
        assert!(c.archived && !c.was_archived);
        assert_eq!(c.variants, 8);
        assert!(c.message().contains("is archived, with its 8 variants"));
        assert!(added[0]
            .variants
            .iter()
            .all(|&v| st.segment(v).unwrap().archived));
        let c = restore_segment(&st, id).unwrap();
        assert!(!c.archived && c.was_archived);
        assert!(c.message().ends_with("is back, with its 8 variants."));

        let c = set_target_tempo(&st, id, 96.0).unwrap();
        assert_eq!((c.before_target_bpm, c.target_bpm), (p.tempo, 96.0));
        assert!(c.message().contains("target of 96 bpm"), "{}", c.message());
        assert!(set_target_tempo(&st, id, -1.0).is_err());
        // A variant's tempo follows its segment's.
        assert!(set_target_tempo(&st, added[0].variants[0], 50.0).is_err());

        let c = rename_segment(&st, id, " Opening ").unwrap();
        assert_eq!(c.name, "Opening");
        // The library's updates no longer reach what the player set.
        assert_eq!(repertoire::update_settings(&st, &p).unwrap(), 0);
        assert_eq!(st.segment(id).unwrap().target_bpm, 96.0);
    }

    #[test]
    fn pieces_are_found_by_id_or_revision_and_given_a_status() {
        let (st, p, _) = added();
        let piece = find_piece(&st, &p.id).unwrap();
        assert_eq!(piece.status, PieceStatus::Paused);
        assert_eq!(find_piece(&st, &piece.score_revision[..10]).unwrap(), piece);
        assert!(find_piece(&st, "hot-cross-buns")
            .unwrap_err()
            .to_string()
            .contains("add it first"));
        assert!(find_piece(&st, "zzz").is_err());
        assert!(find_piece(&st, "").is_err());

        let c = set_piece_status(&st, piece.id, PieceStatus::Active).unwrap();
        assert_eq!(
            (c.before, c.status),
            (PieceStatus::Paused, PieceStatus::Active)
        );
        assert_eq!(find_piece(&st, &p.id).unwrap().status, PieceStatus::Active);
        assert!(set_piece_status(&st, 99, PieceStatus::Active).is_err());
    }
}
