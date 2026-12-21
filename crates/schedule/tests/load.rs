//! The learner rebuilt from a real event log, written by the practice
//! pipeline.

use learner::{At, ItemKind, Regime, Step};
use practice::pipeline::{save_take, TakeSettings};
use practice::repertoire;
use std::path::Path;
use store::{Guidance, PieceStatus, SettingSource, Store};

fn take_file() -> midi_io::RawTake {
    midi_io::RawTake::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/test/takes/schumann-op68-18-5-8.json"),
    )
    .unwrap()
}

#[test]
fn a_log_is_rebuilt_into_learning_state() {
    let mut st = Store::open_in_memory().unwrap();
    let p = &repertoire::pick(&["schumann-op68-18".into()], false).unwrap()[0];
    let added = repertoire::add_piece(&st, p).unwrap();
    let seg = added.iter().find(|a| a.bars == "5-8").unwrap().id;
    let whole = added.iter().find(|a| a.bars == "all").unwrap().id;
    let piece = st.segment(seg).unwrap().score_revision;

    let at = At::local(chrono::Local::now() + chrono::Duration::minutes(1));
    let l = schedule::load(&st, at).unwrap();
    assert_eq!(l.item(seg).unwrap().regime, Regime::Unseen);
    assert_eq!(l.item(whole).unwrap().kind, ItemKind::Chain);
    assert!(!l.item(whole).unwrap().unlocked);
    // A new piece is paused: nothing in the repertoire's health yet.
    assert_eq!(l.health(), Default::default());
    assert!(l.piece_health(&piece).not_started > 0);

    // A take in wait mode on a variant (as in Free play) puts the segment
    // on the ladder; it is not a cold review.
    let rh60 = l.variant(seg, Step::new(score::Hands::Right, 60)).unwrap();
    let settings = |cold, guidance| TakeSettings {
        cold,
        guidance,
        source: "test".into(),
        ..Default::default()
    };
    save_take(&mut st, rh60, take_file(), &settings(false, Guidance::Wait)).unwrap();
    // A cold take of the segment afterwards is warm.
    let saved = save_take(&mut st, seg, take_file(), &settings(true, Guidance::None)).unwrap();
    assert!(!saved.cold_review);
    assert_eq!(saved.evaluation.outcome.rating(), Some(eval::Rating::Again));

    let pieces = st.pieces().unwrap();
    let id = pieces
        .iter()
        .find(|p| p.score_revision == piece)
        .unwrap()
        .id;
    st.set_piece_status(id, PieceStatus::Active, SettingSource::Player, "now")
        .unwrap();

    let at = At::local(chrono::Local::now() + chrono::Duration::minutes(1));
    let l = schedule::load(&st, at).unwrap();
    let s = l.item(seg).unwrap();
    assert_eq!(s.regime, Regime::Acquisition);
    assert_eq!(s.takes, 2);
    assert!(!s.cold_review_available());
    assert!(s.step.is_some());
    assert_eq!(l.health().learning, 1);
    assert!(l.weekly_minutes() > 0.0);
    // Its takes played some of the whole piece, which holds its bars, but
    // neither passed at full tempo, so neither stands in for a review of it.
    let chain = l.item(whole).unwrap();
    assert_eq!(chain.last_credit, None);
    assert!(!chain.cold_review_available());
    assert_eq!(chain.regime, Regime::Unseen);

    // Rebuilt twice, the same.
    assert_eq!(l, schedule::load(&st, at).unwrap());
}
