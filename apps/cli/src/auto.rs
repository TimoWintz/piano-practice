//! Auto schedule from the command line: `piano status` (the repertoire's
//! health, the week's minutes, the pieces and where each item stands),
//! `piano plan` (what a session would pick, and why) and `piano piece
//! status` (whether Auto schedule practises a piece).

use anyhow::Result;
use learner::{At, Health, ItemKind};
use schedule::overview::{Empty, PieceLine, Status};
use schedule::session::{SessionEnd, StepKind, StepView};
use store::{PieceStatus, Store};

/// Now, and its practice day: the one place the CLI reads the clock for
/// Auto schedule.
fn at_now() -> At {
    At::local(chrono::Local::now())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn health_line(h: &schedule::overview::Health) -> String {
    format!(
        "{} learning · {} solid · {} needs refresh · {} not started",
        h.learning, h.solid, h.needs_refresh, h.not_started
    )
}

fn minutes(m: f64) -> String {
    if m < 1.0 && m > 0.0 {
        "under a minute".into()
    } else {
        format!("{} min", m.round())
    }
}

/// `bars 5-8`, or `whole piece`.
fn bars(spec: &str) -> String {
    if spec == "all" {
        "whole piece".into()
    } else {
        format!("bars {spec}")
    }
}

pub fn status(st: &Store, all: bool, json: bool) -> Result<()> {
    let s: Status = schedule::status(st, at_now(), all)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&s)?);
        return Ok(());
    }
    let h = &s.home;
    println!(
        "Practice day {} · {} this week ({} today)",
        s.practice_day,
        minutes(h.weekly_minutes),
        minutes(h.today_minutes)
    );
    match h.empty {
        Some(Empty::NoPieces) => {
            println!("\nNothing in the library yet: add a piece with `piano repertoire add <id>`.");
            return Ok(());
        }
        Some(Empty::AllPaused) => println!(
            "\nEvery piece is paused, so Auto schedule has nothing to practise.\n\
             Mark one active with `piano piece status <piece> active` (or maintaining, to review only)."
        ),
        None => println!("Repertoire health: {}", health_line(&h.health)),
    }
    let group = |status: PieceStatus| -> Vec<&PieceLine> {
        h.pieces.iter().filter(|p| p.status == status).collect()
    };
    for (status, title) in [
        (PieceStatus::Active, "Active (new segments and reviews)"),
        (PieceStatus::Maintaining, "Maintaining (reviews only)"),
    ] {
        let pieces = group(status);
        if pieces.is_empty() {
            continue;
        }
        println!("\n{title}");
        for p in pieces {
            println!("  {}\n      {}", p.title, health_line(&p.health));
        }
    }
    let paused = group(PieceStatus::Paused);
    if !paused.is_empty() {
        println!(
            "\nPaused: {} (Free play only){}",
            plural(paused.len(), "piece", "pieces"),
            if all { "" } else { "; --all lists their items" }
        );
    }
    if h.skipped_today > 0 {
        println!(
            "Skipped for today: {}",
            plural(h.skipped_today, "item", "items")
        );
    }
    if s.items.is_empty() {
        return Ok(());
    }
    println!("\nItems");
    let mut piece = "";
    for i in &s.items {
        if i.piece != piece {
            piece = &i.piece;
            println!("  {piece}");
        }
        let what = if i.kind == ItemKind::Chain {
            "whole piece".to_string()
        } else {
            bars(&i.spec)
        };
        let state = match i.health {
            Health::NotStarted => "not started",
            Health::Learning => "learning",
            Health::Solid => "solid",
            Health::NeedsRefresh => "needs refresh",
        };
        let mut notes: Vec<String> = Vec::new();
        match i.health {
            Health::NotStarted if i.kind == ItemKind::Chain && !i.unlocked => {
                notes.push("unlocks once its segments graduate".into())
            }
            Health::NotStarted => notes.push("waits for its first cold pass".into()),
            Health::Learning => {
                if let Some(step) = &i.step {
                    notes.push(format!("ladder at {step}"));
                }
                notes.push(format!(
                    "{} of {} clean days",
                    i.clean_days,
                    learner::GRADUATION_DAYS
                ));
            }
            Health::Solid | Health::NeedsRefresh => {
                if let Some(r) = i.retrievability {
                    notes.push(format!("recall {:.0}%", r * 100.0));
                }
                if let Some(s) = i.stability_days {
                    notes.push(format!("stability {s} days"));
                }
                if let Some(d) = i.first_review_due {
                    notes.push(format!("first cold review from {d}"));
                }
                notes.push(format!(
                    "{}, {}",
                    plural(i.reviews as usize, "review", "reviews"),
                    plural(i.lapses as usize, "lapse", "lapses")
                ));
            }
        }
        if let Some(r) = &i.repair {
            notes.push(format!("repair at {r} today"));
        }
        if i.wait_suggested {
            notes.push("wait mode suggested".into());
        }
        if i.played_today {
            notes.push("played today".into());
        }
        if i.skipped_today {
            notes.push("skipped today".into());
        }
        println!(
            "    {:>4}  {:<14} {:<14} {}",
            i.id,
            what,
            state,
            notes.join(" · ")
        );
    }
    Ok(())
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn step_line(s: &StepView) -> String {
    let how = if s.cold {
        "cold"
    } else if s.wait_mode {
        "wait mode"
    } else if s.metronome {
        "metronome"
    } else {
        "warm"
    };
    let hands = match (s.hands, s.tempo_percent) {
        (score::Hands::Both, 100) => "both hands".to_string(),
        (h, t) => format!(
            "{} {t}%",
            match h {
                score::Hands::Both => "both hands",
                score::Hands::Right => "right hand",
                score::Hands::Left => "left hand",
            }
        ),
    };
    format!(
        "{}, {} · {hands} at {} bpm · {how}",
        s.piece_title,
        bars(&s.spec),
        s.tempo_bpm
    )
}

pub fn plan(st: &Store, minutes: f64, json: bool) -> Result<()> {
    anyhow::ensure!(
        minutes.is_finite() && (1.0..=240.0).contains(&minutes),
        "--minutes must be between 1 and 240"
    );
    let p = schedule::preview(st, at_now(), minutes)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&p)?);
        return Ok(());
    }
    if p.steps.is_empty() {
        println!("A {minutes}-minute session would have nothing to play.");
    } else {
        println!("A {minutes}-minute session would play, if every take went well:");
    }
    for s in &p.steps {
        let times = if s.takes > 1 {
            format!(" (×{})", s.takes)
        } else {
            String::new()
        };
        println!("  {}  {}{times}", clock(s.at_secs), step_line(&s.step));
        println!("        {}", s.step.reason);
    }
    let left = minutes * 60.0 - p.planned_secs;
    match p.end {
        Some(SessionEnd::Closed) => println!("It ends with the play-through."),
        Some(SessionEnd::BudgetSpent) => println!("Then the time is up."),
        Some(SessionEnd::NothingToOffer) => {
            if st.pieces()?.iter().any(|p| p.status != PieceStatus::Paused) {
                println!(
                    "Then it is all caught up for today, with {} left.",
                    clock(left)
                );
            } else {
                println!(
                    "Then there is nothing more: every piece is paused. \
                     `piano piece status <piece> active` starts new segments."
                );
            }
        }
        None => {}
    }
    if !p.extras.is_empty() {
        println!("Extras the player could pick then:");
        for e in &p.extras {
            let what = match e.kind {
                StepKind::PlayThrough => "a play-through",
                StepKind::Probe => "one more new segment",
                _ => "more practice",
            };
            println!("  {what}: {}", step_line(e));
        }
    }
    if p.skipped > 0 {
        println!(
            "{} skipped earlier today left out.",
            plural(p.skipped, "item", "items")
        );
    }
    println!("A preview, not a commitment: a session re-plans after every take.");
    Ok(())
}

/// `piano piece status <piece> [<status>]`: show or set whether Auto
/// schedule practises a piece.
pub fn piece_status(st: &Store, piece: &str, status: Option<PieceStatus>) -> Result<()> {
    let row = practice::items::find_piece(st, piece)?;
    let title = schedule::overview::titles(st)?
        .get(&row.score_revision)
        .cloned()
        .unwrap_or_else(|| piece.to_string());
    let Some(status) = status else {
        println!("{title}: {}", row.status);
        return Ok(());
    };
    let c = practice::items::set_piece_status(st, row.id, status)?;
    let what = match c.status {
        PieceStatus::Active => "Auto schedule starts its new segments and reviews the learnt ones",
        PieceStatus::Maintaining => {
            "Auto schedule reviews its learnt segments, and starts no new ones"
        }
        PieceStatus::Paused => "Free play only: Auto schedule leaves it alone",
    };
    if c.before == c.status {
        println!("{title} is already {}: {what}.", c.status);
    } else {
        println!("{title} is now {} (was {}): {what}.", c.status, c.before);
    }
    Ok(())
}
