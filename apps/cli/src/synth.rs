//! Synthetic takes for the controlled corpus and the sweep: a segment
//! rendered at a tempo, with human timing if asked, and errors injected at
//! named score positions.
//!
//! Positions are `BAR:BEAT[@PASS][/R|/L]`, e.g. `3:2`, `2:1@2` (bar 2 beat 1
//! on the second pass) or `2:1/L` (the left hand only).

use anyhow::{anyhow, bail, Context, Result};
use midi_io::parse_pitch;
use midi_io::{CaptureFailure, RawTake, TimedMessage};
use score::{load_file, ExpectedNote, Hand, Hands, Segment};
use std::f64::consts::TAU;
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
    /// Slow tempo drift: the local tempo wanders by up to this fraction
    #[arg(long, default_value_t = 0.0)]
    drift: f64,
    /// The left hand plays this many ms after the right
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    hand_lag_ms: f64,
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

/// A written position, and optionally one hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Pos {
    pub bar: String,
    pub beat: f64,
    pub pass: u32,
    pub hand: Option<Hand>,
}

impl Pos {
    /// The position of a written note, in its own hand.
    pub fn of(e: &ExpectedNote) -> Pos {
        Pos {
            bar: e.position.bar.clone(),
            beat: e.position.beat,
            pass: e.position.pass,
            hand: Some(e.hand),
        }
    }
}

pub fn parse_pos(s: &str) -> Result<Pos> {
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

/// How to play a segment: its tempo and timing, and what goes wrong.
#[derive(Clone, Debug)]
pub struct Plan {
    pub tempo: f64,
    pub jitter_ms: f64,
    pub drift: f64,
    pub hand_lag_ms: f64,
    pub seed: u64,
    pub legato: f64,
    /// The top note at the position, played as another pitch.
    pub wrong: Vec<(Pos, u8)>,
    /// The top note at the position, left out.
    pub miss: Vec<Pos>,
    /// A note added this many ms from the position.
    pub extra: Vec<(Pos, f64, u8)>,
    /// The position and everything after it, this many ms late.
    pub pause: Vec<(Pos, f64)>,
    pub spread: Vec<(Pos, f64)>,
    pub stop_at: Option<Pos>,
    pub restart_at: Option<Pos>,
    pub restart_from: Option<Pos>,
    pub disconnect_ms: Option<f64>,
}

impl Plan {
    pub fn clean(tempo: f64, seed: u64) -> Plan {
        Plan {
            tempo,
            jitter_ms: 0.0,
            drift: 0.0,
            hand_lag_ms: 0.0,
            seed,
            legato: 0.9,
            wrong: vec![],
            miss: vec![],
            extra: vec![],
            pause: vec![],
            spread: vec![],
            stop_at: None,
            restart_at: None,
            restart_from: None,
            disconnect_ms: None,
        }
    }
}

fn split_eq<'a>(s: &'a str, flag: &str, want: &str) -> Result<(&'a str, &'a str)> {
    s.split_once('=')
        .ok_or_else(|| anyhow!("{flag} wants {want}"))
}

fn pitch(s: &str) -> Result<u8> {
    parse_pitch(s).ok_or_else(|| anyhow!("bad pitch {s}"))
}

impl SynthArgs {
    fn plan(&self) -> Result<Plan> {
        let mut p = Plan::clean(crate::pipeline::valid_tempo(self.tempo)?, self.seed);
        p.jitter_ms = self.jitter_ms;
        p.drift = self.drift;
        p.hand_lag_ms = self.hand_lag_ms;
        p.legato = self.legato;
        for w in &self.wrong {
            let (pos, x) = split_eq(w, "--wrong", "POS=PITCH")?;
            p.wrong.push((parse_pos(pos)?, pitch(x)?));
        }
        for m in &self.miss {
            p.miss.push(parse_pos(m)?);
        }
        for x in &self.extra {
            let (left, x) = split_eq(x, "--extra", "POS[+-MS]=PITCH")?;
            let (pos, offset) = match left.rfind(['+', '-']) {
                Some(i) => (&left[..i], left[i..].parse::<f64>()?),
                None => (left, 0.0),
            };
            p.extra.push((parse_pos(pos)?, offset, pitch(x)?));
        }
        for x in &self.pause {
            let (pos, ms) = split_eq(x, "--pause", "POS=MS")?;
            p.pause.push((parse_pos(pos)?, ms.parse()?));
        }
        for x in &self.spread {
            let (pos, ms) = split_eq(x, "--spread", "POS=MS")?;
            p.spread.push((parse_pos(pos)?, ms.parse()?));
        }
        p.stop_at = self.stop_at.as_deref().map(parse_pos).transpose()?;
        p.restart_at = self.restart_at.as_deref().map(parse_pos).transpose()?;
        p.restart_from = self.restart_from.as_deref().map(parse_pos).transpose()?;
        p.disconnect_ms = self.disconnect_ms;
        Ok(p)
    }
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

pub struct Lcg(pub u64);
impl Lcg {
    pub fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    pub fn sym(&mut self, a: f64) -> f64 {
        (self.next() * 2.0 - 1.0) * a
    }
    /// An index below `n` (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

pub const LEAD_MS: f64 = 500.0;

/// Time in ms of score time `q` (quarters), with a slow drift of the
/// local tempo: two waves of 16 and 5 quarters, from the seed's phases.
struct Clock {
    q_ms: f64,
    drift: f64,
    phases: [f64; 2],
}

const DRIFT_WAVES: [(f64, f64); 2] = [(16.0, 0.6), (5.0, 0.4)];

impl Clock {
    fn new(q_ms: f64, drift: f64, seed: u64) -> Clock {
        // Its own generator: without drift the jitter is what it always was.
        let mut rng = Lcg(seed ^ 0x9e37_79b9_7f4a_7c15);
        Clock {
            q_ms,
            drift,
            phases: [rng.next() * TAU, rng.next() * TAU],
        }
    }
    fn at(&self, q: f64) -> f64 {
        if self.drift == 0.0 {
            return LEAD_MS + q * self.q_ms;
        }
        // A tempo factor 1 + d·Σ w·sin(2πq/P + φ): faster where it is above 1,
        // so a quarter takes q_ms / factor. To first order, the time is the
        // integral of 1 − d·Σ w·sin(...).
        let wander: f64 = DRIFT_WAVES
            .iter()
            .zip(self.phases)
            .map(|(&(period, w), phi)| {
                w * period / TAU * ((TAU * q / period + phi).cos() - phi.cos())
            })
            .sum();
        LEAD_MS + self.q_ms * (q + self.drift * wander)
    }
}

/// Render a take of `expected` as `plan` says.
pub fn render(expected: &[ExpectedNote], plan: &Plan) -> Result<RawTake> {
    let q_ms = 60000.0 / plan.tempo;
    let clock = Clock::new(q_ms, plan.drift, plan.seed);
    let mut rng = Lcg(plan.seed);
    let find = |p: &Pos| -> Result<(f64, Vec<usize>)> {
        let idx: Vec<usize> = (0..expected.len())
            .filter(|&i| matches(&expected[i], p))
            .collect();
        if idx.is_empty() {
            bail!(
                "no written note at {}:{}@{}{}",
                p.bar,
                p.beat,
                p.pass,
                p.hand
                    .map(|h| format!("/{}", h.short()))
                    .unwrap_or_default()
            );
        }
        Ok((score::q_to_f64(expected[idx[0]].onset), idx))
    };

    let mut notes: Vec<SNote> = expected
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let q = score::q_to_f64(e.onset);
            let lag = if e.hand == Hand::Left {
                plan.hand_lag_ms
            } else {
                0.0
            };
            SNote {
                q,
                t: clock.at(q) + lag,
                dur: score::q_to_f64(e.duration)
                    * q_ms
                    * if e.staccato { 0.4 } else { plan.legato },
                pitch: e.pitch,
                vel: if e.hand == Hand::Right { 66 } else { 58 },
                exp: Some(i),
            }
        })
        .collect();

    for (pos, ms) in &plan.pause {
        let (q0, _) = find(pos)?;
        for n in notes.iter_mut().filter(|n| n.q >= q0 - 1e-9) {
            n.t += ms;
        }
    }
    for (pos, ms) in &plan.spread {
        let (_, idx) = find(pos)?;
        let mut chord: Vec<usize> = (0..notes.len())
            .filter(|&k| notes[k].exp.is_some_and(|e| idx.contains(&e)))
            .collect();
        chord.sort_by_key(|&k| notes[k].pitch);
        for (i, k) in chord.into_iter().enumerate() {
            notes[k].t += i as f64 * ms;
        }
    }
    for (pos, pitch) in &plan.wrong {
        let (_, idx) = find(pos)?;
        let target = *idx.iter().max_by_key(|&&i| expected[i].pitch).unwrap();
        for n in notes.iter_mut().filter(|n| n.exp == Some(target)) {
            n.pitch = *pitch;
        }
    }
    for pos in &plan.miss {
        let (_, idx) = find(pos)?;
        let target = *idx.iter().max_by_key(|&&i| expected[i].pitch).unwrap();
        notes.retain(|n| n.exp != Some(target));
    }
    for (pos, offset, pitch) in &plan.extra {
        let (_, idx) = find(pos)?;
        let base = notes
            .iter()
            .filter(|n| n.exp.is_some_and(|e| idx.contains(&e)))
            .map(|n| n.t)
            .fold(f64::MAX, f64::min);
        let base = if base == f64::MAX {
            clock.at(score::q_to_f64(expected[idx[0]].onset))
        } else {
            base
        };
        notes.push(SNote {
            q: f64::NAN,
            t: base + offset,
            dur: 0.4 * q_ms,
            pitch: *pitch,
            vel: 60,
            exp: None,
        });
    }
    if let Some(pos) = &plan.stop_at {
        let (q0, _) = find(pos)?;
        let cut = notes
            .iter()
            .filter(|n| n.q >= q0 - 1e-9)
            .map(|n| n.t)
            .fold(f64::MAX, f64::min);
        notes.retain(|n| n.t < cut);
    }
    if let Some(pos) = &plan.restart_at {
        let (q0, _) = find(pos)?;
        let cut = notes
            .iter()
            .filter(|n| n.q >= q0 - 1e-9)
            .map(|n| n.t)
            .fold(f64::MAX, f64::min);
        let prefix: Vec<SNote> = notes.iter().filter(|n| n.t < cut).cloned().collect();
        let restart = prefix.iter().map(|n| n.t + n.dur).fold(0.0, f64::max) + 800.0;
        let from_q = match &plan.restart_from {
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
    if plan.jitter_ms > 0.0 {
        for n in notes.iter_mut() {
            n.t += rng.sym(plan.jitter_ms);
            n.vel = (n.vel as f64 + rng.sym(4.0)).round().clamp(1.0, 127.0) as u8;
        }
    }

    let mut messages: Vec<(u64, bool, Vec<u8>)> = Vec::new();
    let mut end = 0.0f64;
    let cut = plan.disconnect_ms.unwrap_or(f64::INFINITY);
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
    let (end_us, failure) = match plan.disconnect_ms {
        Some(ms) => (
            (ms * 1000.0) as u64,
            Some(CaptureFailure {
                at_us: (ms * 1000.0) as u64,
                reason: "MIDI input disconnected (synthetic)".into(),
            }),
        ),
        None => (((end + 500.0) * 1000.0).round() as u64, None),
    };
    Ok(RawTake {
        device: Some("synthetic".into()),
        messages: messages
            .into_iter()
            .map(|(t_us, _, bytes)| TimedMessage { t_us, bytes })
            .collect(),
        end_us,
        capture_failure: failure,
    })
}

pub fn run(a: &SynthArgs) -> Result<()> {
    let (score, _) = load_file(&a.score)?;
    let seg = Segment {
        hands: a.hands,
        ..Segment::resolve(&score, &a.bars)?
    };
    let take = render(&seg.expected_notes(&score), &a.plan()?)?;
    std::fs::write(&a.out, take.to_json())
        .with_context(|| format!("writing {}", a.out.display()))?;
    eprintln!(
        "wrote {} ({} messages)",
        a.out.display(),
        take.messages.len()
    );
    Ok(())
}
