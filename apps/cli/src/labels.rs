//! Annotated events, from corpus files or from the player, and how they are
//! matched one to one against the evaluator's findings.

use anyhow::{bail, Result};
use eval::Finding;
use score::parse_pitch;
use serde::{Deserialize, Serialize};

/// An event someone expects at a score position.
///
/// `beat` and `pass` are optional: a player who only remembers the bar
/// writes the bar, and a bar that is not repeated needs no pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Annotated {
    /// `wrong_note`, `missed_note`, `extra_note`, `pitch` (any of those
    /// three), `hesitation`, `stop` or `restart`.
    pub kind: String,
    pub bar: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played: Option<String>,
}

pub const KINDS: [&str; 7] = [
    "wrong_note",
    "missed_note",
    "extra_note",
    "pitch",
    "hesitation",
    "stop",
    "restart",
];

fn kind_matches(want: &str, got: &str) -> bool {
    want == got || (want == "pitch" && matches!(got, "wrong_note" | "missed_note" | "extra_note"))
}

impl Annotated {
    pub fn describe(&self) -> String {
        let mut s = format!("{} at bar {}", self.kind.replace('_', " "), self.bar);
        if let Some(b) = self.beat {
            s += &format!(" beat {}", score::fmt_beat(b));
        }
        if let Some(p) = self.pass {
            s += &format!(" (pass {p})");
        }
        s
    }

    /// Whether `f` is this event. `beat_tolerance` is in beats.
    pub fn matches(&self, f: &Finding, beat_tolerance: f64) -> bool {
        let p = f.position();
        if !kind_matches(&self.kind, f.kind())
            || p.bar != self.bar
            || self
                .beat
                .is_some_and(|b| (p.beat - b).abs() > beat_tolerance)
            || self.pass.is_some_and(|pass| p.pass != pass)
        {
            return false;
        }
        let pitch_ok = |want: &Option<String>, got: Option<u8>| match (want, got) {
            (None, _) => true,
            (Some(w), Some(g)) => parse_pitch(w) == Some(g),
            (Some(_), None) => false,
        };
        let (hand, written, played) = match f {
            Finding::WrongNote {
                hand,
                written,
                played,
                ..
            } => (Some(*hand), Some(*written), Some(*played)),
            Finding::MissedNote { hand, written, .. } => (Some(*hand), Some(*written), None),
            Finding::ExtraNote { played, .. } => (None, None, Some(*played)),
            _ => (None, None, None),
        };
        let hand_ok = match (&self.hand, hand) {
            (None, _) => true,
            (Some(w), Some(h)) => {
                w.eq_ignore_ascii_case(&h.to_string()) || w.eq_ignore_ascii_case(h.short())
            }
            (Some(_), None) => false,
        };
        hand_ok && pitch_ok(&self.written, written) && pitch_ok(&self.played, played)
    }
}

pub fn describe_finding(f: &Finding) -> String {
    let p = f.position();
    let mut s = format!(
        "{} at bar {} beat {}",
        f.kind().replace('_', " "),
        p.bar,
        score::fmt_beat(p.beat)
    );
    if p.repeated {
        s += &format!(" (pass {})", p.pass);
    }
    s
}

/// Match annotations to findings one to one, most specific annotations
/// first. Returns (unmatched annotations, unmatched findings).
pub fn match_events<'a>(
    want: &'a [Annotated],
    got: &'a [Finding],
    beat_tolerance: f64,
) -> (Vec<&'a Annotated>, Vec<&'a Finding>) {
    let mut order: Vec<&Annotated> = want.iter().collect();
    // A bar-only "pitch" note should not take the finding a precise one needs.
    order.sort_by_key(|a| {
        (a.beat.is_none() as u8 + a.pass.is_none() as u8 + (a.kind == "pitch") as u8,)
    });
    let mut used = vec![false; got.len()];
    let mut missing = Vec::new();
    for a in order {
        match (0..got.len()).find(|&i| !used[i] && a.matches(&got[i], beat_tolerance)) {
            Some(i) => used[i] = true,
            None => missing.push(a),
        }
    }
    let extra = got
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(f, _)| f)
        .collect();
    (missing, extra)
}

/// Parse one line of a player's notes: `BAR[.PASS][:BEAT] WHAT`, for
/// example `5 wrong`, `3:2 missed`, `2.2:1 hes`, `7 stop`.
pub fn parse_player_event(line: &str) -> Result<Annotated> {
    let mut words = line.split_whitespace();
    let (Some(pos), Some(what)) = (words.next(), words.next()) else {
        bail!("write the bar, then what happened, e.g. `5 wrong` or `3:2 hes`");
    };
    if words.next().is_some() {
        bail!("one event per line: the bar, then what happened");
    }
    let kind = match what.to_ascii_lowercase().as_str() {
        "w" | "wrong" | "wrong_note" => "wrong_note",
        "m" | "miss" | "missed" | "missed_note" => "missed_note",
        "x" | "extra" | "extra_note" => "extra_note",
        "p" | "pitch" | "note" | "slip" => "pitch",
        "h" | "hes" | "hesitation" | "pause" => "hesitation",
        "s" | "stop" | "stopped" => "stop",
        "r" | "restart" | "restarted" => "restart",
        other => bail!(
            "unknown event {other:?}: use wrong, missed, extra, pitch, hes(itation), stop or restart"
        ),
    };
    let (bar_pass, beat) = match pos.split_once(':') {
        Some((a, b)) => (
            a,
            Some(
                b.parse::<f64>()
                    .map_err(|_| anyhow::anyhow!("bad beat {b:?}"))?,
            ),
        ),
        None => (pos, None),
    };
    let (bar, pass) = match bar_pass.rsplit_once('.') {
        Some((b, p)) if !b.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            (b.to_string(), Some(p.parse()?))
        }
        _ => (bar_pass.to_string(), None),
    };
    if bar.is_empty() {
        bail!("missing bar");
    }
    Ok(Annotated {
        kind: kind.to_string(),
        bar,
        beat,
        pass,
        hand: None,
        written: None,
        played: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_lines() {
        let a = parse_player_event("5 wrong").unwrap();
        assert_eq!(
            (a.kind.as_str(), a.bar.as_str(), a.beat, a.pass),
            ("wrong_note", "5", None, None)
        );
        let a = parse_player_event("3:2.5 hes").unwrap();
        assert_eq!(
            (a.bar.as_str(), a.beat, a.kind.as_str()),
            ("3", Some(2.5), "hesitation")
        );
        let a = parse_player_event("2.2:1 m").unwrap();
        assert_eq!((a.bar.as_str(), a.pass, a.beat), ("2", Some(2), Some(1.0)));
        assert!(parse_player_event("5").is_err());
        assert!(parse_player_event("5 oops").is_err());
        assert!(KINDS.contains(&parse_player_event("1 p").unwrap().kind.as_str()));
    }
}
