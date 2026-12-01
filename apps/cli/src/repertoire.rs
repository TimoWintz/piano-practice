//! `piano repertoire`: the starter pieces that come with the app (see
//! `practice::repertoire`).

use anyhow::{anyhow, Result};
use practice::repertoire::{add_pieces, is_added, library, pick, score_of};
use store::Store;

pub fn list(st: &Store) -> Result<()> {
    println!(
        "{:<18} {:>5}  {:>4}  {:>8}  {:<14} piece",
        "id", "level", "bars", "segments", "licence"
    );
    for p in library()? {
        let (score, _) = score_of(&p)?;
        println!(
            "{:<18} {:>5}  {:>4}  {:>8}  {:<14} {} — {}{}",
            p.id,
            p.level,
            score.measures.len(),
            p.segments.len(),
            p.licence,
            p.title,
            p.composer,
            if is_added(st, &p)? { "  (added)" } else { "" }
        );
    }
    println!("\nAdd a piece and its segments with `piano repertoire add ID`, or all of them with `--all`.");
    Ok(())
}

pub fn add(st: &Store, ids: &[String], all: bool) -> Result<()> {
    let pieces = pick(ids, all).map_err(|e| anyhow!("{e}; see `piano repertoire list`"))?;
    for (p, added) in pieces.iter().zip(add_pieces(st, &pieces)?) {
        println!("{} — {} (target {} bpm)", p.title, p.composer, p.tempo);
        for s in added {
            print!("  segment {:>4}  {:<12} {:>3} notes", s.id, s.bars, s.notes);
            match (s.variants.first(), s.variants.last()) {
                (Some(a), Some(b)) => println!("  (hand and tempo variants: {a}–{b})"),
                _ => println!(),
            }
        }
    }
    println!("\nRecord a segment with `piano record SEGMENT --cold --label`, or open the desktop app to see it on the score.");
    Ok(())
}
