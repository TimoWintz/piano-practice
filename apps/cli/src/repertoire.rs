//! `piano repertoire`: the starter pieces that come with the app (see
//! `practice::repertoire`), found by level, tag or name (see
//! `practice::catalogue`).

use anyhow::{anyhow, bail, Result};
use practice::catalogue::{catalogue, parse_levels, Entry, Query, Sort, TAGS};
use practice::repertoire::{add_pieces, is_added, pick, Piece};
use practice::view::piece_view;
use std::path::Path;
use store::Store;

/// Which pieces: every condition must hold.
#[derive(clap::Args, Default)]
pub struct Filter {
    /// A level or a range of levels: `2` or `2-3`
    #[arg(long, value_name = "LEVELS")]
    pub level: Option<String>,
    /// A tag the piece must carry (repeat for several); see `piano
    /// repertoire tags`
    #[arg(long = "tag", value_name = "TAG")]
    pub tags: Vec<String>,
    /// Words to find in the title, composer, collection, id or tags (case
    /// and accents do not matter)
    #[arg(long, value_name = "TEXT")]
    pub search: Option<String>,
}

impl Filter {
    fn is_empty(&self) -> bool {
        self.level.is_none() && self.tags.is_empty() && self.search.is_none()
    }

    fn query(&self, sort: Sort) -> Result<Query> {
        let q = Query {
            levels: self
                .level
                .as_deref()
                .map(parse_levels)
                .transpose()?
                .unwrap_or_default(),
            tags: self.tags.clone(),
            text: self.search.clone(),
            // The repertoire does not know the log: `list` filters by it.
            added: None,
            sort,
        };
        q.validate()?;
        Ok(q)
    }
}

pub fn list(
    st: &Store,
    filter: &Filter,
    added: Option<bool>,
    sort: &str,
    json: bool,
) -> Result<()> {
    let all = catalogue()?;
    let total = all.len();
    let mut shown = Vec::new();
    for e in filter.query(Sort::parse(sort)?)?.select(all) {
        let is = is_added(st, &e.piece)?;
        if added.is_none_or(|want| want == is) {
            shown.push((e, is));
        }
    }
    if json {
        let rows: Vec<_> = shown
            .iter()
            .map(|(e, is)| {
                serde_json::json!({
                    "piece": e.piece,
                    "bars": e.facts.bars,
                    "time": e.facts.time,
                    "tags": e.facts.tags,
                    "added": is,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    if shown.is_empty() {
        println!("No piece matches; `piano repertoire list` shows them all.");
        return Ok(());
    }
    println!(
        "{:<24} {:>5}  {:>4}  {:<5} piece",
        "id", "level", "bars", "time"
    );
    for (e, is) in &shown {
        println!(
            "{:<24} {:>5}  {:>4}  {:<5} {}{}",
            e.piece.id,
            e.piece.level,
            e.facts.bars,
            e.facts.time,
            describe(&e.piece),
            if *is { "  (added)" } else { "" }
        );
        println!(
            "{:<24} {:>5}  {:>4}  {:<5} {}",
            "",
            "",
            "",
            "",
            e.facts.tags.join(", ")
        );
    }
    if shown.len() < total {
        println!("\n{} of {total} pieces.", shown.len());
    }
    println!("\nAdd a piece and its segments with `piano repertoire add ID`, or all of these with `--all` and the same filters.");
    Ok(())
}

fn describe(p: &Piece) -> String {
    format!("{} — {}", p.title, p.composer)
}

pub fn tags() -> Result<()> {
    let all = catalogue()?;
    let count = |name: &str| {
        all.iter()
            .filter(|e| e.facts.tags.iter().any(|t| t == name))
            .count()
    };
    println!("{:<18} {:>6}  meaning", "tag", "pieces");
    for t in TAGS {
        println!(
            "{:<18} {:>6}  {}{}",
            t.name,
            count(t.name),
            t.about,
            if t.derived {
                " (read from the score)"
            } else {
                ""
            }
        );
    }
    println!("\nFilter with `piano repertoire list --tag NAME`; repeat `--tag` to need several.");
    Ok(())
}

pub fn show(st: &Store, id: &str, musicxml: Option<&Path>) -> Result<()> {
    let v = piece_view(id).map_err(|e| anyhow!("{e}; see `piano repertoire list`"))?;
    if let Some(path) = musicxml {
        if path == Path::new("-") {
            print!("{}", v.xml);
        } else {
            std::fs::write(path, &v.xml)?;
            eprintln!("Wrote {}", path.display());
        }
        return Ok(());
    }
    let added = pick(&[id.to_string()], false)?
        .first()
        .map(|p| is_added(st, p))
        .transpose()?
        .unwrap_or(false);
    println!("{} — {}", v.title, v.composer);
    let mut facts = vec![format!("level {}", v.level)];
    facts.extend(v.collection.clone());
    facts.push(format!("{} bars", v.score_bars.len()));
    facts.push(v.time.clone());
    facts.push(format!("target {} quarter notes per minute", v.tempo));
    println!("{}", facts.join(" · "));
    println!("tags: {}", v.tags.join(", "));
    println!("\nSegments{}:", if added { "" } else { " it would define" });
    for s in &v.segments {
        println!("  {:<12} {:>4} notes  {}", s.spec, s.notes, s.description);
    }
    println!("\n{}", v.credit);
    if let Some(url) = &v.pdf_url {
        println!("Source edition (PDF): {url}");
    }
    if added {
        println!("\nAdded: `piano segment list` shows its segments.");
    } else {
        println!("\nAdd it with `piano repertoire add {id}`.");
    }
    println!("See the score with `--musicxml FILE` and a notation program, or with Preview in the desktop app.");
    Ok(())
}

pub fn add(st: &Store, ids: &[String], all: bool, filter: &Filter) -> Result<()> {
    let pieces = if filter.is_empty() {
        pick(ids, all).map_err(|e| anyhow!("{e}; see `piano repertoire list`"))?
    } else {
        if !ids.is_empty() || !all {
            bail!("filters choose among all the pieces: pass `--all` with them, and no ids");
        }
        let found: Vec<Piece> = filter
            .query(Sort::Library)?
            .select(catalogue()?)
            .into_iter()
            .map(|e: Entry| e.piece)
            .collect();
        if found.is_empty() {
            bail!("no piece matches; see `piano repertoire list` with the same filters");
        }
        found
    };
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
