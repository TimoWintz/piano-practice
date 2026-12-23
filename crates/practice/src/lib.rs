//! The practice loop shared by the `piano` CLI and the desktop app: load a
//! segment, cue and record a take, evaluate and save it, and keep the
//! player's own grade of it.

pub mod app;
pub mod capture;
pub mod catalogue;
pub mod cue;
pub mod follower;
pub mod history;
pub mod items;
pub mod labels;
pub mod listening;
pub mod pipeline;
pub mod profiles;
pub mod repertoire;
pub mod report;
pub mod score_facts;
pub mod take_report;
pub mod variants;
pub mod view;
pub mod wait;

use anyhow::Result;
use std::path::Path;

/// Open a player's log for the app: give segments defined before variants
/// existed their variants, whole pieces defined before chains existed
/// their phrases, and bring the repertoire's segments up to date with the
/// library.
pub fn open_log(path: &Path) -> Result<store::Store> {
    let st = store::Store::open(path)?;
    // Variants add no base segments, so the chains can be read from the
    // same rows.
    let all = st.segments()?;
    variants::ensure_variants_among(&st, &all)?;
    repertoire::ensure_chains_among(&st, &all)?;
    repertoire::update_all_settings(&st)?;
    Ok(st)
}

#[cfg(test)]
pub(crate) mod testutil {
    use crate::pipeline::{load_segment, Loaded};

    /// A segment of `xml`, stored in a fresh in-memory log.
    pub fn loaded(xml: &str, bars: &str) -> Loaded {
        let st = store::Store::open_in_memory().unwrap();
        let score = score::parse_musicxml(xml).unwrap();
        st.put_score(&score.revision, &score.title, None, xml, "now")
            .unwrap();
        let seg = score::Segment::resolve(&score, bars).unwrap();
        let (row, _) = st
            .put_segment(
                &store::NewSegment {
                    item_type: store::ItemType::Segment,
                    parent_id: None,
                    score_revision: &score.revision,
                    name: "x",
                    spec: bars,
                    unfolded_start: seg.start,
                    unfolded_end: seg.end,
                    target_bpm: 90.0,
                    hands: score::Hands::Both,
                    tempo_percent: 100,
                    parser_version: score.parser_version,
                    unfolded_bars: Some(&seg.bars_key(&score)),
                },
                "now",
            )
            .unwrap();
        load_segment(&st, row.id).unwrap()
    }
}
