//! Following the player through the segment during a take, so the bar
//! marked on the score and the end of the take keep to the player's speed
//! rather than to the set tempo.
//!
//! Each note played is matched to one of the segment's onsets: by pitch,
//! looking a few onsets ahead to allow for skipped notes, or, for a wrong
//! note, by being the next onset due. A wrong note therefore still moves
//! the follower on, and nothing it shows tells the player which notes were
//! wrong. The speed is estimated as the evaluator does after the take: the
//! median of the recent intervals between onsets, played against written,
//! leaving out pauses. Between notes the position moves on at that speed,
//! but never past the next onset not yet played: while the player pauses,
//! the follower waits.

use crate::cue::Cue;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Notes this close after an onset's first note are part of its chord.
const CHORD_SPREAD: f64 = 0.08;
/// Onsets looked ahead for a played pitch, past the next one.
const LOOK_AHEAD: usize = 4;
/// Intervals the speed is the median of.
const WINDOW: usize = 4;
/// An interval this many times longer than the speed predicts, and longer
/// by `PAUSE_MIN_EXCESS`, is a pause, not a change of speed.
const PAUSE_RATIO: f64 = 1.8;
const PAUSE_MIN_EXCESS: f64 = 0.25;
/// A note that matches no pitch is taken for the next onset only if it
/// comes at least this fraction of that onset's interval after the last.
const GUESS_MIN_FRACTION: f64 = 0.5;
/// Slowest and fastest speed, against the set tempo.
const STRETCH_MIN: f64 = 1.0 / 3.0;
const STRETCH_MAX: f64 = 3.0;

#[derive(Clone, Debug)]
pub struct Follower {
    /// Onset times in seconds of score time at the set tempo, and their pitches.
    onsets: Vec<(f64, Vec<u8>)>,
    bar_starts: Vec<f64>,
    /// One beat after the last bar.
    end: f64,
    /// Half a beat, in score seconds: how early a note may come before the
    /// first beat after a count-in.
    early: f64,
    /// (moment, score time) the position runs on from.
    anchor: Option<(Instant, f64)>,
    /// The onset reached last, when its first note came, and whether it
    /// was reached by timing alone (no pitch matched).
    reached: Option<Reached>,
    /// The onset reached before that, for correcting a guess.
    before: Option<(usize, Instant)>,
    /// Player seconds per score second: 1 is the set tempo, 2 half as fast.
    stretch: f64,
    ratios: VecDeque<f64>,
    /// The position never goes back.
    floor: f64,
}

#[derive(Clone, Copy, Debug)]
struct Reached {
    index: usize,
    at: Instant,
    guessed: bool,
}

fn secs(t: Instant, since: Instant) -> f64 {
    if t >= since {
        (t - since).as_secs_f64()
    } else {
        -(since - t).as_secs_f64()
    }
}

impl Follower {
    pub fn new(cue: &Cue) -> Self {
        Follower {
            onsets: cue
                .onsets
                .iter()
                .map(|o| (o.at.as_secs_f64(), o.pitches.clone()))
                .collect(),
            bar_starts: cue.bars.iter().map(|b| b.start.as_secs_f64()).collect(),
            end: (cue.length + cue.beat).as_secs_f64(),
            early: cue.beat.as_secs_f64() / 2.0,
            anchor: None,
            reached: None,
            before: None,
            stretch: 1.0,
            ratios: VecDeque::new(),
            floor: 0.0,
        }
    }

    /// The segment's first beat falls at `t` (after a count-in). Notes
    /// played before the count-in are forgotten.
    pub fn start_at(&mut self, t: Instant) {
        self.anchor = Some((t, 0.0));
        self.reached = None;
        self.before = None;
        self.floor = 0.0;
    }

    /// Player seconds per score second at the set tempo.
    pub fn stretch(&self) -> f64 {
        self.stretch
    }

    pub fn note_on(&mut self, t: Instant, pitch: u8) {
        let next = match self.reached {
            None => {
                // Noodling before the count-in is over is not the start.
                if self
                    .anchor
                    .is_some_and(|(a, _)| secs(t, a) < -self.early * self.stretch)
                {
                    return;
                }
                0
            }
            Some(r) => {
                let since = secs(t, r.at);
                if since <= CHORD_SPREAD {
                    return;
                }
                if r.guessed
                    && self.onsets[r.index].1.contains(&pitch)
                    && !self
                        .ahead(r.index + 1)
                        .any(|j| self.onsets[j].1.contains(&pitch))
                {
                    // The guess was an extra note: this is the onset itself.
                    self.correct(t);
                    return;
                }
                r.index + 1
            }
        };
        // Past the next onset, only if enough time has gone by to get there:
        // a wrong note that is a later onset's pitch does not jump ahead.
        if let Some(j) = self
            .ahead(next)
            .find(|&j| self.onsets[j].1.contains(&pitch) && (j == next || self.due(j, t)))
        {
            self.advance(j, t, false);
        } else if next < self.onsets.len() && self.due(next, t) {
            self.advance(next, t, true);
        }
    }

    /// The onsets looked at for a pitch, from `next`.
    fn ahead(&self, next: usize) -> std::ops::Range<usize> {
        next.min(self.onsets.len())..(next + 1 + LOOK_AHEAD).min(self.onsets.len())
    }

    /// Whether a note at `t` is late enough to be onset `next`.
    fn due(&self, next: usize, t: Instant) -> bool {
        let (at, from) = match (self.reached, self.anchor) {
            (Some(r), _) => (r.at, self.onsets[r.index].0),
            (None, Some(a)) => a,
            (None, None) => return true,
        };
        let written = self.onsets[next].0 - from;
        secs(t, at) >= GUESS_MIN_FRACTION * written * self.stretch
    }

    fn advance(&mut self, j: usize, t: Instant, guessed: bool) {
        if let Some(p) = self.position(t) {
            self.floor = self.floor.max(p.as_secs_f64());
        }
        if let Some(r) = self.reached {
            self.learn(r.index, r.at, j, t);
            self.before = Some((r.index, r.at));
        }
        self.reached = Some(Reached {
            index: j,
            at: t,
            guessed,
        });
        self.anchor = Some((t, self.onsets[j].0));
    }

    /// The onset reached by a guess is played after all, at `t`.
    fn correct(&mut self, t: Instant) {
        let Some(r) = self.reached else { return };
        if let Some((i, at)) = self.before {
            self.ratios.pop_back();
            self.learn(i, at, r.index, t);
        }
        self.reached = Some(Reached {
            index: r.index,
            at: t,
            guessed: false,
        });
        self.anchor = Some((t, self.onsets[r.index].0));
    }

    /// Learn the speed from the interval from onset `i` at `ti` to `j` at `tj`.
    fn learn(&mut self, i: usize, ti: Instant, j: usize, tj: Instant) {
        let written = self.onsets[j].0 - self.onsets[i].0;
        let played = secs(tj, ti);
        if written <= 0.0 || played <= 0.0 {
            return;
        }
        let ratio = played / written;
        let pause = ratio > PAUSE_RATIO * self.stretch
            && played - written * self.stretch > PAUSE_MIN_EXCESS;
        if pause {
            return;
        }
        self.ratios.push_back(ratio);
        if self.ratios.len() > WINDOW {
            self.ratios.pop_front();
        }
        let mut sorted: Vec<f64> = self.ratios.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let n = sorted.len();
        let median = if n % 2 == 1 {
            sorted[n / 2]
        } else {
            (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
        };
        self.stretch = median.clamp(STRETCH_MIN, STRETCH_MAX);
    }

    /// Where the player is in the segment, in score time at the set tempo:
    /// `None` before the first beat (or, without a count-in, the first note).
    pub fn position(&self, now: Instant) -> Option<Duration> {
        let (at, score) = self.anchor?;
        if self.reached.is_none() && now < at {
            return None;
        }
        let mut p = score + secs(now, at).max(0.0) / self.stretch;
        let next = self.reached.map_or(0, |r| r.index + 1);
        if let Some((cap, _)) = self.onsets.get(next) {
            p = p.min(*cap);
        }
        Some(Duration::from_secs_f64(p.max(self.floor).max(0.0)))
    }

    /// The bar the player is in: an index into the cue's bars.
    pub fn bar(&self, now: Instant) -> Option<usize> {
        let p = self.position(now)?.as_secs_f64() + 1e-9;
        self.bar_starts.iter().rposition(|&s| s <= p)
    }

    /// The last onset is played and one beat has passed after the last
    /// bar, at the player's speed.
    pub fn ended(&self, now: Instant) -> bool {
        let last = self.onsets.len().checked_sub(1);
        let done = match (last, self.reached) {
            (None, _) => true,
            (Some(l), Some(r)) => r.index == l,
            (Some(_), None) => false,
        };
        done && self
            .position(now)
            .is_some_and(|p| p.as_secs_f64() + 1e-9 >= self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::{cue, Cue};

    fn schumann(target: f64) -> Cue {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../repertoire/scores/schumann-op68-18.musicxml"
        ))
        .unwrap();
        cue(&crate::testutil::loaded(&xml, "5-8"), target, 1)
    }

    /// Every onset's pitches at `stretch` times the written timing, with
    /// `edit` changing the pitch played or leaving it out; a chord's notes
    /// 10 ms apart.
    fn notes(
        c: &Cue,
        stretch: f64,
        mut edit: impl FnMut(usize, u8) -> Option<u8>,
    ) -> Vec<(Duration, u8)> {
        let mut out = Vec::new();
        for (i, o) in c.onsets.iter().enumerate() {
            for (k, &p) in o.pitches.iter().enumerate() {
                if let Some(p) = edit(i, p) {
                    out.push((
                        o.at.mul_f64(stretch) + Duration::from_millis(10 * k as u64),
                        p,
                    ));
                }
            }
        }
        out
    }

    /// Play `notes` from `t0` in 5 ms steps until `until`, as the capture
    /// thread polls: when each bar starts according to the follower, and
    /// when it ended.
    fn run(
        f: &mut Follower,
        t0: Instant,
        notes: &[(Duration, u8)],
        until: Duration,
    ) -> (Vec<(usize, Duration)>, Option<Duration>) {
        let mut bars: Vec<(usize, Duration)> = Vec::new();
        let mut ended = None;
        let mut next = 0;
        let mut t = Duration::ZERO;
        while t <= until {
            while next < notes.len() && notes[next].0 <= t {
                f.note_on(t0 + notes[next].0, notes[next].1);
                next += 1;
            }
            if let Some(b) = f.bar(t0 + t) {
                if bars.last().is_none_or(|l| l.0 < b) {
                    bars.push((b, t));
                }
            }
            if ended.is_none() && f.ended(t0 + t) {
                ended = Some(t);
            }
            t += Duration::from_millis(5);
        }
        (bars, ended)
    }

    fn close(a: Duration, b: Duration, ms: u64) -> bool {
        a.abs_diff(b) <= Duration::from_millis(ms)
    }

    #[test]
    fn at_the_set_tempo_it_keeps_the_clock() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let (bars, ended) = run(&mut f, t0, &notes(&c, 1.0, |_, p| Some(p)), c.length * 2);
        assert_eq!(bars.len(), c.bars.len(), "{bars:?}");
        for ((i, t), b) in bars.iter().zip(&c.bars) {
            assert!(
                close(*t, b.start, 10),
                "bar {i} at {t:?}, due {:?}",
                b.start
            );
        }
        assert!((f.stretch() - 1.0).abs() < 0.02, "{}", f.stretch());
        assert!(close(ended.unwrap(), c.length + c.beat, 10), "{ended:?}");
    }

    #[test]
    fn slower_playing_moves_the_bars_and_the_end_later() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let slow = 1.0 / 0.6;
        let (bars, ended) = run(&mut f, t0, &notes(&c, slow, |_, p| Some(p)), c.length * 3);
        assert_eq!(bars.len(), c.bars.len(), "{bars:?}");
        // From the second bar on, the speed is learnt.
        for ((i, t), b) in bars.iter().zip(&c.bars).skip(1) {
            assert!(close(*t, b.start.mul_f64(slow), 30), "bar {i} at {t:?}");
        }
        assert!((f.stretch() - slow).abs() < 0.05, "{}", f.stretch());
        // A clock at the set tempo would have ended long before.
        let end = (c.length + c.beat).mul_f64(slow);
        assert!(close(ended.unwrap(), end, 30), "{ended:?}, due {end:?}");
    }

    #[test]
    fn a_wrong_note_does_not_stall_it() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // Every pitch of one onset in the second bar is a semitone off.
        let wrong = c
            .onsets
            .iter()
            .position(|o| o.at > c.bars[1].start)
            .unwrap();
        let played = notes(&c, 1.0, |i, p| Some(if i == wrong { p + 1 } else { p }));
        let (bars, ended) = run(&mut f, t0, &played, c.length * 2);
        assert_eq!(bars.len(), c.bars.len(), "{bars:?}");
        for ((i, t), b) in bars.iter().zip(&c.bars) {
            assert!(close(*t, b.start, 10), "bar {i} at {t:?}");
        }
        assert!(close(ended.unwrap(), c.length + c.beat, 10), "{ended:?}");
    }

    #[test]
    fn a_skipped_onset_is_found_by_looking_ahead() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let played = notes(&c, 1.0, |i, p| (i != 3 && i != 4).then_some(p));
        let (_, ended) = run(&mut f, t0, &played, c.length * 2);
        assert!((f.stretch() - 1.0).abs() < 0.02, "{}", f.stretch());
        assert!(close(ended.unwrap(), c.length + c.beat, 10), "{ended:?}");
    }

    #[test]
    fn a_pause_holds_the_marker_and_keeps_the_speed() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // Stop for 2 s before the second bar's first onset.
        let pause = Duration::from_secs(2);
        let stop = c
            .onsets
            .iter()
            .position(|o| o.at >= c.bars[1].start)
            .unwrap();
        let played: Vec<_> = notes(&c, 1.0, |_, p| Some(p))
            .into_iter()
            .map(|(t, p)| (if t >= c.onsets[stop].at { t + pause } else { t }, p))
            .collect();
        let (bars, ended) = run(&mut f, t0, &played, c.length * 2 + pause);
        assert_eq!(bars.len(), c.bars.len(), "{bars:?}");
        // The marker waits in the first bar until the player goes on.
        assert!(close(bars[1].1, c.onsets[stop].at, 10), "{bars:?}");
        assert!(close(bars[2].1, c.bars[2].start + pause, 10), "{bars:?}");
        assert!((f.stretch() - 1.0).abs() < 0.02, "{}", f.stretch());
        assert!(
            close(ended.unwrap(), c.length + c.beat + pause, 10),
            "{ended:?}"
        );
    }

    #[test]
    fn an_extra_note_between_onsets_does_not_push_it_ahead() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // A stray low note late in an interval of the second bar, where it is
        // taken for the next onset until that onset is played.
        let k = c
            .onsets
            .iter()
            .position(|o| o.at >= c.bars[1].start)
            .unwrap();
        let stray = c.onsets[k].at + (c.onsets[k + 1].at - c.onsets[k].at).mul_f64(0.6);
        let mut played = notes(&c, 1.0, |_, p| Some(p));
        played.push((stray, 20));
        played.sort_by_key(|n| n.0);
        let (bars, ended) = run(&mut f, t0, &played, c.length * 2);
        assert_eq!(bars.len(), c.bars.len(), "{bars:?}");
        for ((i, t), b) in bars.iter().zip(&c.bars) {
            assert!(close(*t, b.start, 10), "bar {i} at {t:?}");
        }
        assert!((f.stretch() - 1.0).abs() < 0.02, "{}", f.stretch());
        assert!(close(ended.unwrap(), c.length + c.beat, 10), "{ended:?}");
    }

    #[test]
    fn a_spread_chord_is_one_onset() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let chord = &c.onsets[0].pitches;
        assert!(chord.len() > 1, "{chord:?}");
        for (k, &p) in chord.iter().enumerate() {
            f.note_on(t0 + Duration::from_millis(30 * k as u64), p);
        }
        assert_eq!(f.reached.unwrap().index, 0);
    }

    #[test]
    fn notes_before_the_count_in_ends_are_ignored_and_without_it_the_first_note_starts() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0 + Duration::from_secs(3));
        f.note_on(t0, c.onsets[0].pitches[0]);
        assert!(f.reached.is_none());
        assert_eq!(f.bar(t0 + Duration::from_secs(1)), None);

        let mut f = Follower::new(&c);
        assert_eq!(f.bar(t0 + Duration::from_secs(5)), None);
        f.note_on(t0 + Duration::from_secs(5), c.onsets[0].pitches[0]);
        assert_eq!(f.bar(t0 + Duration::from_secs(5)), Some(0));
    }
}
