//! Synthetic takes for the controlled corpus: a segment rendered at a tempo,
//! with injected errors at named score positions.
//!
//! Positions are `BAR:BEAT[@PASS][/R|/L]`, e.g. `3:2`, `2:1@2` (bar 2 beat 1
//! on the second pass) or `2:1/L` (the left hand only).

use anyhow::{anyhow, bail, Context, Result};
use midi_io::{CaptureFailure, RawTake, TimedMessage};
use score::{load_file, parse_pitch, ExpectedNote, Hand, Hands, Segment};
use std::path::PathBuf;

#[derive(clap::Args)]
pub struct SynthArgs {
    score: PathBuf,
    /// Bars, as for `segment add`
    bars: String,
    /// Tempo in quarter notes per minute
    #[arg(long)]
    tempo: f64,
    /// Play one hand only: `right` or `left`
    #[arg(long, default_value = "both")]
    hands: Hands,
    #[arg(short, long)]
    out: PathBuf,
    /// Uniform random onset jitter, ± milliseconds
    #[arg(long, default_value_t = 0.0)]
    jitter_ms: f64,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Fraction of each written value the key is held
    #[arg(long, default_value_t = 0.9)]
    legato: f64,
    /// Play POS with another pitch: `POS=PITCH`
    #[arg(long)]
    wrong: Vec<String>,
    /// Leave out the (top) note at POS
    #[arg(long)]
    miss: Vec<String>,
    /// Add a note near POS: `POS=PITCH`, `POS+MS=PITCH` or `POS-MS=PITCH`
    #[arg(long)]
    extra: Vec<String>,
    /// Delay POS and everything after it: `POS=MS`
    #[arg(long)]
    pause: Vec<String>,
    /// Spread the chord at POS, MS between successive notes: `POS=MS`
    #[arg(long)]
    spread: Vec<String>,
    /// Stop playing at POS
    #[arg(long)]
    stop_at: Option<String>,
    /// Play up to POS, then start again from the beginning
    #[arg(long)]
    restart_at: Option<String>,
    /// With --restart-at: where to start again (default: the segment start)
    #[arg(long, requires = "restart_at")]
    restart_from: Option<String>,
    /// The input disconnects this many ms into the take
    #[arg(long)]
    disconnect_ms: Option<f64>,
}

struct Pos {
    bar: String,
    beat: f64,
    pass: u32,
    hand: Option<Hand>,
}

fn parse_pos(s: &str) -> Result<Pos> {
    let (s, hand) = match s.rsplit_once('/') {
        Some((a, "R")) | Some((a, "r")) => (a, Some(Hand::Right)),
        Some((a, "L")) | Some((a, "l")) => (a, Some(Hand::Left)),
        Some((_, h)) => bail!("hand must be R or L, not {h:?}"),
        None => (s, None),
    };
    let (s, pass) = match s.split_once('@') {
        Some((a, p)) => (a, p.parse().context("bad pass")?),
        None => (s, 1),
    };
    let (bar, beat) = s
        .split_once(':')
        .ok_or_else(|| anyhow!("position {s:?} should be BAR:BEAT"))?;
    Ok(Pos {
        bar: bar.to_string(),
        beat: beat.parse().context("bad beat")?,
        pass,
        hand,
    })
}

fn matches(e: &ExpectedNote, p: &Pos) -> bool {
    e.position.bar == p.bar
        && (e.position.beat - p.beat).abs() < 1e-6
        && e.position.pass == p.pass
        && p.hand.is_none_or(|h| h == e.hand)
}

#[derive(Clone)]
struct SNote {
    q: f64,
    t: f64,
    dur: f64,
    pitch: u8,
    vel: u8,
    exp: Option<usize>,
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn sym(&mut self, a: f64) -> f64 {
        (self.next() * 2.0 - 1.0) * a
    }
}

const LEAD_MS: f64 = 500.0;

pub fn run(a: &SynthArgs) -> Result<()> {
    let (score, _) = load_file(&a.score)?;
    let seg = Segment {
        hands: a.hands,
        ..Segment::resolve(&score, &a.bars)?
    };
    let expected = seg.expected_notes(&score);
    let q_ms = 60000.0 / crate::pipeline::valid_tempo(a.tempo)?;
    let mut rng = Lcg(a.seed);
    let find = |spec: &str| -> Result<(f64, Vec<usize>)> {
        let p = parse_pos(spec)?;
        let idx: Vec<usize> = (0..expected.len())
            .filter(|&i| matches(&expected[i], &p))
            .collect();
        if idx.is_empty() {
            bail!("no written note at {spec}");
        }
        Ok((score::q_to_f64(expected[idx[0]].onset), idx))
    };

    let mut notes: Vec<SNote> = expected
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let q = score::q_to_f64(e.onset);
            SNote {
                q,
                t: LEAD_MS + q * q_ms,
                dur: score::q_to_f64(e.duration) * q_ms * if e.staccato { 0.4 } else { a.legato },
                pitch: e.pitch,
                vel: if e.hand == Hand::Right { 66 } else { 58 },
                exp: Some(i),
            }
        })
        .collect();

    for p in &a.pause {
        let (pos, ms) = p
            .split_once('=')
            .ok_or_else(|| anyhow!("--pause wants POS=MS"))?;
        let (q0, _) = find(pos)?;
        let ms: f64 = ms.parse()?;
        for n in notes.iter_mut().filter(|n| n.q >= q0 - 1e-9) {
            n.t += ms;
        }
    }
    for p in &a.spread {
        let (pos, ms) = p
            .split_once('=')
            .ok_or_else(|| anyhow!("--spread wants POS=MS"))?;
        let (_, idx) = find(pos)?;
        let ms: f64 = ms.parse()?;
        let mut chord: Vec<usize> = (0..notes.len())
            .filter(|&k| notes[k].exp.is_some_and(|e| idx.contains(&e)))
            .collect();
        chord.sort_by_key(|&k| notes[k].pitch);
        for (i, k) in chord.into_iter().enumerate() {
            notes[k].t += i as f64 * ms;
        }
    }
    for w in &a.wrong {
        let (pos, pitch) = w
            .split_once('=')
            .ok_or_else(|| anyhow!("--wrong wants POS=PITCH"))?;
        let (_, idx) = find(pos)?;
        let target = *idx.iter().max_by_key(|&&i| expected[i].pitch).unwrap();
        let pitch = parse_pitch(pitch).ok_or_else(|| anyhow!("bad pitch {pitch}"))?;
        for n in notes.iter_mut().filter(|n| n.exp == Some(target)) {
            n.pitch = pitch;
        }
    }
    for m in &a.miss {
        let (_, idx) = find(m)?;
        let target = *idx.iter().max_by_key(|&&i| expected[i].pitch).unwrap();
        notes.retain(|n| n.exp != Some(target));
    }
    for x in &a.extra {
        let (left, pitch) = x
            .split_once('=')
            .ok_or_else(|| anyhow!("--extra wants POS[+-MS]=PITCH"))?;
        let (pos, offset) = match left.rfind(['+', '-']) {
            Some(i) => (&left[..i], left[i..].parse::<f64>()?),
            None => (left, 0.0),
        };
        let (_, idx) = find(pos)?;
        let base = notes
            .iter()
            .filter(|n| n.exp.is_some_and(|e| idx.contains(&e)))
            .map(|n| n.t)
            .fold(f64::MAX, f64::min);
        let base = if base == f64::MAX {
            LEAD_MS + score::q_to_f64(expected[idx[0]].onset) * q_ms
        } else {
            base
        };
        notes.push(SNote {
            q: f64::NAN,
            t: base + offset,
            dur: 0.4 * q_ms,
            pitch: parse_pitch(pitch).ok_or_else(|| anyhow!("bad pitch {pitch}"))?,
            vel: 60,
            exp: None,
        });
    }
    if let Some(pos) = &a.stop_at {
        let (q0, _) = find(pos)?;
        let cut = notes
            .iter()
            .filter(|n| n.q >= q0 - 1e-9)
            .map(|n| n.t)
            .fold(f64::MAX, f64::min);
        notes.retain(|n| n.t < cut);
    }
    if let Some(pos) = &a.restart_at {
        let (q0, _) = find(pos)?;
        let cut = notes
            .iter()
            .filter(|n| n.q >= q0 - 1e-9)
            .map(|n| n.t)
            .fold(f64::MAX, f64::min);
        let prefix: Vec<SNote> = notes.iter().filter(|n| n.t < cut).cloned().collect();
        let restart = prefix.iter().map(|n| n.t + n.dur).fold(0.0, f64::max) + 800.0;
        let from_q = match &a.restart_from {
            Some(p) => find(p)?.0,
            None => f64::NEG_INFINITY,
        };
        let mut again: Vec<SNote> = notes
            .iter()
            .filter(|n| n.q.is_nan() || n.q >= from_q - 1e-9) // extra notes have no score time
            .cloned()
            .collect();
        let from_t = again.iter().map(|n| n.t).fold(f64::MAX, f64::min);
        for n in again.iter_mut() {
            n.t += restart - from_t;
        }
        notes = prefix;
        notes.extend(again);
    }
    if a.jitter_ms > 0.0 {
        for n in notes.iter_mut() {
            n.t += rng.sym(a.jitter_ms);
            n.vel = (n.vel as f64 + rng.sym(4.0)).round().clamp(1.0, 127.0) as u8;
        }
    }

    let mut messages: Vec<(u64, bool, Vec<u8>)> = Vec::new();
    let mut end = 0.0f64;
    let cut = a.disconnect_ms.unwrap_or(f64::INFINITY);
    for n in &notes {
        let on = n.t.max(0.0);
        if on >= cut {
            continue;
        }
        messages.push((
            (on * 1000.0).round() as u64,
            true,
            vec![0x90, n.pitch, n.vel],
        ));
        let off = on + n.dur.max(10.0);
        if off < cut {
            messages.push(((off * 1000.0).round() as u64, false, vec![0x80, n.pitch, 0]));
        }
        end = end.max(off);
    }
    messages.sort_by_key(|m| (m.0, m.1));
    let (end_us, failure) = match a.disconnect_ms {
        Some(ms) => (
            (ms * 1000.0) as u64,
            Some(CaptureFailure {
                at_us: (ms * 1000.0) as u64,
                reason: "MIDI input disconnected (synthetic)".into(),
            }),
        ),
        None => (((end + 500.0) * 1000.0).round() as u64, None),
    };
    let take = RawTake {
        device: Some("synthetic".into()),
        messages: messages
            .into_iter()
            .map(|(t_us, _, bytes)| TimedMessage { t_us, bytes })
            .collect(),
        end_us,
        capture_failure: failure,
    };
    std::fs::write(&a.out, take.to_json())
        .with_context(|| format!("writing {}", a.out.display()))?;
    eprintln!(
        "wrote {} ({} messages)",
        a.out.display(),
        take.messages.len()
    );
    Ok(())
}
