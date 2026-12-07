//! The practice loop shared by the `piano` CLI and the desktop app: load a
//! segment, cue and record a take, evaluate and save it, and label it with
//! the player's own judgement.

pub mod capture;
pub mod catalogue;
pub mod cue;
pub mod follower;
pub mod labels;
pub mod pipeline;
pub mod profiles;
pub mod repertoire;
pub mod report;
pub mod variants;
pub mod view;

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
