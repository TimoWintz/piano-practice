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
//! the follower waits. After a pause, timing says nothing about which onset
//! a key is: a wrong key is not guessed, and a key with a later onset's
//! pitch moves the follower there only until the next note, which may show
//! it was only tried; meanwhile the take does not end. Two keys in a row
//! may also show the player went back to replay a passage, as after a slip:
//! after a pause, a wrong key, a skip or at the last onset, if the next key
//! does not go on from there but the two are a pair of onsets just before,
//! the follower goes back with the player. Without that, a passage played
//! twice in a row, as in a round, would be taken for its repeat, and the
//! take would end a passage early. A key of the onset reached that was
//! missing from it, played late as when putting right a wrong key, is not
//! taken for the next onset.

use crate::cue::Cue;
use std::collections::VecDeque;
use std::sync::Arc;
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
/// How far back a player may go to replay a passage, in bars before the
/// one they stopped in.
const BACK_BARS: usize = 1;
/// Two pauses in a row this close in ratio are the player slowing down.
const SLOWDOWN_MATCH: f64 = 0.25;
/// A note that matches no pitch is taken for the next onset only if it
/// comes at least this fraction of that onset's interval after the last.
const GUESS_MIN_FRACTION: f64 = 0.5;
/// Slowest and fastest speed, against the set tempo.
const STRETCH_MIN: f64 = 1.0 / 3.0;
const STRETCH_MAX: f64 = 3.0;

/// What the follower knows of the segment, fixed for the take. Shared, so
/// the copies of the follower it keeps to go back to, made as notes come
/// in from the MIDI input's callback, do not copy the whole segment.
#[derive(Debug)]
struct Track {
    /// Onset times in seconds of score time at the set tempo, and their pitches.
    onsets: Vec<(f64, Vec<u8>)>,
    bar_starts: Vec<f64>,
    /// One beat after the last bar.
    end: f64,
    /// Half a beat, in score seconds: how early a note may come before the
    /// first beat after a count-in.
    early: f64,
}

#[derive(Clone, Debug)]
pub struct Follower {
    track: Arc<Track>,
    /// (moment, score time) the position runs on from.
    anchor: Option<(Instant, f64)>,
    /// The onset reached last, when its first note came, and whether it
    /// was reached by timing alone (no pitch matched).
    reached: Option<Reached>,
    /// The onset reached before that, for correcting a guess.
    before: Option<(usize, Instant)>,
    speed: Speed,
    /// The speed before the last onset was reached by a guess, to go back
    /// to if the guess was an extra note.
    undo: Option<Speed>,
    /// The position never goes back, unless the player does.
    floor: f64,
    /// Keys heard at the onset reached last.
    heard: Vec<u8>,
    /// When a key missing from the onset reached last was played late.
    late: Option<Instant>,
    /// The last key tried in a pause that moved nothing: notes are timed
    /// from it rather than from the onset reached last.
    resumed: Option<Instant>,
    /// After a pause, a key with a later onset's pitch moves the follower
    /// there only for now: the onset waited at, and the follower as it was,
    /// to go back to if the next note shows the key was only tried.
    tentative: Option<(usize, Box<Follower>)>,
    /// After a pause, a wrong key, a skip or at the last onset, the chord
    /// played: until the next note shows whether the player went on or went
    /// back.
    restart: Option<Restart>,
}

#[derive(Clone, Debug)]
struct Restart {
    /// The keys of the chord.
    pitches: Vec<u8>,
    at: Instant,
    /// Whether they came after a pause.
    paused: bool,
    /// The follower as it was before them.
    was: Box<Follower>,
    /// The chord after, once begun: each of its keys may show the player
    /// went back, not only the first.
    then: Option<Then>,
}

#[derive(Clone, Debug)]
struct Then {
    at: Instant,
    /// The follower as it was before the chord.
    from: Box<Follower>,
    /// Whether a key of the chord went on from there.
    went_on: bool,
    /// The chord may itself be one after which the player went back.
    next: Option<Box<Restart>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Speed {
    /// Player seconds per score second: 1 is the set tempo, 2 half as fast.
    stretch: f64,
    /// The recent intervals, played against written.
    ratios: VecDeque<f64>,
    /// The last interval taken for a pause.
    pending: Option<f64>,
}

impl Default for Speed {
    fn default() -> Self {
        Speed {
            stretch: 1.0,
            ratios: VecDeque::new(),
            pending: None,
        }
    }
}

impl Speed {
    fn push(&mut self, ratio: f64) {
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

    /// Learn from an interval of `written` score seconds `played` in so
    /// many seconds. A pause (much longer than the speed predicts) is left
    /// out, unless the one before was a pause of the same kind: then the
    /// player has slowed down. Before any interval, the set tempo is only
    /// a guess, so nothing counts as a pause.
    fn learn(&mut self, written: f64, played: f64) {
        if written <= 0.0 || played <= 0.0 {
            return;
        }
        let ratio = played / written;
        let pause = !self.ratios.is_empty()
            && ratio > PAUSE_RATIO * self.stretch
            && played - written * self.stretch > PAUSE_MIN_EXCESS;
        if !pause {
            self.pending = None;
            self.push(ratio);
            return;
        }
        match self.pending.take() {
            Some(prev) if (ratio / prev - 1.0).abs() <= SLOWDOWN_MATCH => {
                self.push(prev);
                self.push(ratio);
            }
            _ => self.pending = Some(ratio),
        }
    }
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
            track: Arc::new(Track {
                onsets: cue
                    .onsets
                    .iter()
                    .map(|o| (o.at.as_secs_f64(), o.pitches.clone()))
                    .collect(),
                bar_starts: cue.bars.iter().map(|b| b.start.as_secs_f64()).collect(),
                end: (cue.length + cue.beat).as_secs_f64(),
                early: cue.beat.as_secs_f64() / 2.0,
            }),
            anchor: None,
            reached: None,
            before: None,
            speed: Speed::default(),
            undo: None,
            floor: 0.0,
            heard: Vec::new(),
            late: None,
            resumed: None,
            tentative: None,
            restart: None,
        }
    }

    /// The segment's first beat falls at `t` (after a count-in). Notes
    /// played before the count-in are forgotten, and so is their speed.
    pub fn start_at(&mut self, t: Instant) {
        self.anchor = Some((t, 0.0));
        self.reached = None;
        self.before = None;
        self.speed = Speed::default();
        self.undo = None;
        self.floor = 0.0;
        self.heard.clear();
        self.late = None;
        self.resumed = None;
        self.tentative = None;
        self.restart = None;
    }

    /// Player seconds per score second at the set tempo.
    pub fn stretch(&self) -> f64 {
        self.speed.stretch
    }

    pub fn note_on(&mut self, t: Instant, pitch: u8) {
        let Some(mut restart) = self.restart.take() else {
            self.restart = self.step_noting(t, pitch);
            self.hear(t, pitch);
            return;
        };
        if secs(t, restart.at) <= CHORD_SPREAD {
            // A key of the chord the restart was noted at.
            restart.pitches.push(pitch);
            self.step(t, pitch);
        } else if let Some(then) = &restart.then {
            if secs(t, then.at) > CHORD_SPREAD {
                // Past the chord after: what that chord noted, if anything,
                // is what the next notes are weighed against.
                self.restart = restart.then.and_then(|then| then.next).map(|r| *r);
                return self.note_on(t, pitch);
            }
            // Another key of the chord after: unless one went on already,
            // it may be the first right one.
            let went_on = then.went_on || then.from.continues(&restart, pitch);
            if !went_on && self.go_back(&restart, pitch, t) {
                self.heard.push(pitch);
                return;
            }
            if let Some(then) = &mut restart.then {
                then.went_on = went_on;
                if let Some(next) = &mut then.next {
                    next.pitches.push(pitch);
                }
            }
            self.step(t, pitch);
        } else {
            // The first key of the chord after.
            let went_on = self.continues(&restart, pitch);
            if !went_on && self.go_back(&restart, pitch, t) {
                self.heard.push(pitch);
                return;
            }
            let from = Box::new(self.clone());
            let next = self.step_noting(t, pitch).map(Box::new);
            restart.then = Some(Then {
                at: t,
                from,
                went_on,
                next,
            });
        }
        self.restart = Some(restart);
        self.hear(t, pitch);
    }

    /// Take in a key, noting it for a restart if it comes after a pause, is
    /// wrong, skips onsets or is the last onset: the next chord may then
    /// show the player went back.
    fn step_noting(&mut self, t: Instant, pitch: u8) -> Option<Restart> {
        let was = self
            .reached
            .is_some_and(|r| secs(t, r.at) > CHORD_SPREAD)
            .then(|| Box::new(self.clone()));
        self.step(t, pitch);
        let was = was?;
        let next = was.reached.map_or(0, |r| r.index + 1);
        let landed = self.reached.map_or(next, |r| r.index.max(next));
        // Late even for the onset it is taken for, if a later one; or after
        // a slip, any pause, even one as long as the onsets skipped.
        let paused = was.paused(landed, t) || (self.tentative.is_some() && was.slipped());
        // At the last onset, nothing else would explain more notes.
        let last = landed + 1 >= self.track.onsets.len();
        (paused || last || !self.went_on_from(&was)).then(|| Restart {
            pitches: vec![pitch],
            at: t,
            paused,
            was,
            then: None,
        })
    }

    /// Note a key as heard at the onset reached, if it is of its chord.
    fn hear(&mut self, t: Instant, pitch: u8) {
        if self
            .reached
            .is_some_and(|r| secs(t, r.at) <= CHORD_SPREAD && !self.heard.contains(&pitch))
        {
            self.heard.push(pitch);
        }
    }

    /// Whether the onset reached last was a slip: guessed, or with a wrong
    /// key.
    fn slipped(&self) -> bool {
        self.reached.is_some_and(|r| {
            r.guessed
                || self
                    .heard
                    .iter()
                    .any(|p| !self.track.onsets[r.index].1.contains(p))
        })
    }

    fn step(&mut self, t: Instant, pitch: u8) {
        let next = match self.reached {
            None => {
                // Noodling before the count-in is over is not the start.
                if self
                    .anchor
                    .is_some_and(|(a, _)| secs(t, a) < -self.track.early * self.stretch())
                {
                    return;
                }
                0
            }
            Some(r) => {
                let since = secs(t, r.at);
                if since <= CHORD_SPREAD {
                    // A key of the chord after a wrong first one confirms it.
                    if r.guessed && self.track.onsets[r.index].1.contains(&pitch) {
                        self.reached = Some(Reached {
                            guessed: false,
                            ..r
                        });
                        self.undo = None;
                    }
                    return;
                }
                if let Some((waited, was)) = self.tentative.take() {
                    if self.track.onsets[waited].1.contains(&pitch)
                        && !self.goes_on(r.index, pitch, t)
                    {
                        // The key tried in the pause was not that onset:
                        // the player takes up again where they stopped.
                        *self = *was;
                        self.advance(waited, t, false);
                        return;
                    }
                }
                if r.guessed
                    && self.track.onsets[r.index].1.contains(&pitch)
                    && !self.goes_on(r.index, pitch, t)
                {
                    // The guess was an extra note: this is the onset itself.
                    self.correct(t);
                    return;
                }
                let missing = self.track.onsets[r.index]
                    .1
                    .iter()
                    .any(|p| !self.heard.contains(p));
                if self.track.onsets[r.index].1.contains(&pitch)
                    && (missing || self.late.is_some_and(|l| secs(t, l) <= CHORD_SPREAD))
                    && !self
                        .track
                        .onsets
                        .get(r.index + 1)
                        .is_some_and(|o| o.1.contains(&pitch))
                    && !self.goes_on(r.index, pitch, t)
                {
                    // While a key of the onset is missing, its keys played
                    // late, as when the player puts right a wrong key, in
                    // whatever order the hands land: not the next onset.
                    if !self.heard.contains(&pitch) {
                        self.heard.push(pitch);
                    }
                    if missing {
                        self.late = Some(t);
                    }
                    return;
                }
                r.index + 1
            }
        };
        if self.paused(next, t) && !self.track.onsets[next].1.contains(&pitch) {
            // A key after a pause is not guessed, and moves the follower on
            // only to a later onset of its pitch, and only for now: it may
            // be a key tried while the player hesitates.
            if let Some(j) = self
                .ahead(next)
                .find(|&j| self.track.onsets[j].1.contains(&pitch))
            {
                let was = Box::new(self.clone());
                self.advance(j, t, false);
                self.tentative = Some((next, was));
            } else {
                self.resumed = Some(t);
            }
            return;
        }
        // Past the next onset, only if enough time has gone by to get there:
        // a wrong note that is a later onset's pitch does not jump ahead.
        if let Some(j) = self
            .ahead(next)
            .find(|&j| self.track.onsets[j].1.contains(&pitch) && (j == next || self.due(j, t)))
        {
            self.advance(j, t, false);
        } else if next < self.track.onsets.len() && self.due(next, t) {
            self.advance(next, t, true);
        }
    }

    /// Whether a note at `t` comes after a pause before onset `next`: so
    /// long after the onset reached last (or the last key tried since) that
    /// timing says nothing about which onset it is. As in [`Speed::learn`],
    /// before any interval the set tempo is only a guess, so nothing counts
    /// as a pause.
    fn paused(&self, next: usize, t: Instant) -> bool {
        let Some(r) = self.reached else { return false };
        if next >= self.track.onsets.len() || self.speed.ratios.is_empty() {
            return false;
        }
        let written = self.track.onsets[next].0 - self.track.onsets[r.index].0;
        let expected = written * self.stretch();
        let played = secs(t, self.resumed.unwrap_or(r.at));
        played > PAUSE_RATIO * expected && played - expected > PAUSE_MIN_EXCESS
    }

    /// Whether the follower moved on from `was` to the next onset, by pitch.
    fn went_on_from(&self, was: &Follower) -> bool {
        let next = was.reached.map_or(0, |r| r.index + 1);
        self.tentative.is_none() && self.reached.is_some_and(|r| r.index == next && !r.guessed)
    }

    /// Whether a key of the chord after the one `restart` was noted at goes
    /// on from where the follower is (as it was before that chord): the next
    /// onset, a key of the onset reached if the restart's chord moved there,
    /// or the onset waited at while a key tried in a pause moved it on.
    /// After a pause, going back is more likely than having skipped ahead.
    fn continues(&self, restart: &Restart, pitch: u8) -> bool {
        let (Some(r), Some(stopped)) = (self.reached, restart.was.reached.map(|r| r.index + 1))
        else {
            return true;
        };
        let has = |i: usize| {
            self.track
                .onsets
                .get(i)
                .is_some_and(|o| o.1.contains(&pitch))
        };
        self.tentative.as_ref().is_some_and(|&(w, _)| has(w))
            || ((r.index <= stopped || !restart.paused)
                && ((r.index >= stopped && has(r.index)) || has(r.index + 1)))
    }

    /// A key after the chord `restart` was noted at, not going on from
    /// there: if the two make a pair of onsets just before where the player
    /// was, they went back to replay them. The follower then goes back too,
    /// as if those were the onsets played.
    fn go_back(&mut self, restart: &Restart, pitch: u8, t: Instant) -> bool {
        let Some(stopped) = restart.was.reached.map(|r| r.index + 1) else {
            return false;
        };
        // The earliest onset the player may have gone back to.
        let stopped = stopped.min(self.track.onsets.len() - 1);
        let bar = self
            .track
            .bar_starts
            .iter()
            .rposition(|&s| s <= self.track.onsets[stopped].0 + 1e-9)
            .unwrap_or(0);
        let from = self
            .track
            .bar_starts
            .get(bar.saturating_sub(BACK_BARS))
            .copied()
            .unwrap_or(0.0);
        let Some(i) = (0..stopped)
            .rev()
            .take_while(|&i| self.track.onsets[i].0 >= from - 1e-9)
            .find(|&i| {
                restart
                    .pitches
                    .iter()
                    .any(|p| self.track.onsets[i].1.contains(p))
                    && self.track.onsets[i + 1].1.contains(&pitch)
            })
        else {
            return false;
        };
        *self = (*restart.was).clone();
        self.learn(i, restart.at, i + 1, t);
        self.before = Some((i, restart.at));
        self.reached = Some(Reached {
            index: i + 1,
            at: t,
            guessed: false,
        });
        self.anchor = Some((t, self.track.onsets[i + 1].0));
        self.floor = self.floor.min(self.track.onsets[i + 1].0);
        self.heard.clear();
        self.late = None;
        self.undo = None;
        self.resumed = None;
        self.tentative = None;
        self.restart = None;
        true
    }

    /// Whether a note of `pitch` at `t` is one of the onsets after onset `i`,
    /// due by then.
    fn goes_on(&self, i: usize, pitch: u8, t: Instant) -> bool {
        self.ahead(i + 1)
            .any(|j| self.track.onsets[j].1.contains(&pitch) && self.due(j, t))
    }

    /// The onsets looked at for a pitch, from `next`.
    fn ahead(&self, next: usize) -> std::ops::Range<usize> {
        next.min(self.track.onsets.len())..(next + 1 + LOOK_AHEAD).min(self.track.onsets.len())
    }

    /// Whether a note at `t` is late enough to be onset `next`.
    fn due(&self, next: usize, t: Instant) -> bool {
        let (at, from) = match (self.reached, self.anchor) {
            (Some(r), _) => (self.resumed.unwrap_or(r.at), self.track.onsets[r.index].0),
            // The first note, even a wrong one, is the first onset; notes
            // too early for it are left out before this.
            (None, _) if next == 0 => return true,
            (None, Some(a)) => a,
            (None, None) => return true,
        };
        let written = self.track.onsets[next].0 - from;
        secs(t, at) >= GUESS_MIN_FRACTION * written * self.stretch()
    }

    fn advance(&mut self, j: usize, t: Instant, guessed: bool) {
        if let Some(p) = self.position(t) {
            self.floor = self.floor.max(p.as_secs_f64());
        }
        self.undo = guessed.then(|| self.speed.clone());
        self.resumed = None;
        self.heard.clear();
        self.late = None;
        if let Some(r) = self.reached {
            self.learn(r.index, r.at, j, t);
            self.before = Some((r.index, r.at));
        }
        self.reached = Some(Reached {
            index: j,
            at: t,
            guessed,
        });
        self.anchor = Some((t, self.track.onsets[j].0));
    }

    /// The onset reached by a guess is played after all, at `t`.
    fn correct(&mut self, t: Instant) {
        let Some(r) = self.reached else { return };
        if let Some(p) = self.position(t) {
            self.floor = self.floor.max(p.as_secs_f64());
        }
        // Forget what the guess taught, then learn from the real note.
        if let Some(speed) = self.undo.take() {
            self.speed = speed;
        }
        if let Some((i, at)) = self.before {
            self.learn(i, at, r.index, t);
        }
        self.reached = Some(Reached {
            index: r.index,
            at: t,
            guessed: false,
        });
        self.anchor = Some((t, self.track.onsets[r.index].0));
        self.resumed = None;
        self.heard.clear();
        self.late = None;
    }

    /// Learn the speed from the interval from onset `i` at `ti` to `j` at `tj`.
    fn learn(&mut self, i: usize, ti: Instant, j: usize, tj: Instant) {
        self.speed.learn(
            self.track.onsets[j].0 - self.track.onsets[i].0,
            secs(tj, ti),
        );
    }

    /// Where the player is in the segment, in score time at the set tempo:
    /// `None` before the first beat (or, without a count-in, the first note).
    pub fn position(&self, now: Instant) -> Option<Duration> {
        let (at, score) = self.anchor?;
        if self.reached.is_none() && now < at {
            return None;
        }
        let mut p = score + secs(now, at).max(0.0) / self.stretch();
        let next = self.reached.map_or(0, |r| r.index + 1);
        if let Some((cap, _)) = self.track.onsets.get(next) {
            p = p.min(*cap);
        }
        Some(Duration::from_secs_f64(p.max(self.floor).max(0.0)))
    }

    /// The bar the player is in: an index into the cue's bars.
    /// While the position waits at the next onset, not yet played, the bar
    /// stays the one before it, even when that onset opens the next bar.
    pub fn bar(&self, now: Instant) -> Option<usize> {
        let p = self.position(now)?.as_secs_f64();
        let next = self.reached.map_or(0, |r| r.index + 1);
        let waiting = next > 0
            && self
                .track
                .onsets
                .get(next)
                .is_some_and(|&(cap, _)| p >= cap - 1e-9);
        let p = if waiting { p - 1e-6 } else { p + 1e-9 };
        self.track.bar_starts.iter().rposition(|&s| s <= p)
    }

    /// The last onset is played and one beat has passed after the last
    /// bar, at the player's speed.
    pub fn ended(&self, now: Instant) -> bool {
        let last = self.track.onsets.len().checked_sub(1);
        let done = match (last, self.reached) {
            (None, _) => true,
            // Not while the last onset may be a key tried in a pause.
            (Some(l), Some(r)) => r.index == l && self.tentative.is_none(),
            (Some(_), None) => false,
        };
        done && self
            .position(now)
            .is_some_and(|p| p.as_secs_f64() + 1e-9 >= self.track.end)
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
        assert!(close(bars[1].1, c.onsets[stop].at + pause, 10), "{bars:?}");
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
    fn steady_playing_far_below_the_set_tempo_is_learnt() {
        for slow in [2.0, 2.5] {
            let c = schumann(120.0);
            let mut f = Follower::new(&c);
            let t0 = Instant::now();
            f.start_at(t0);
            let (bars, ended) = run(&mut f, t0, &notes(&c, slow, |_, p| Some(p)), c.length * 4);
            assert!((f.stretch() - slow).abs() < 0.05, "{slow}: {}", f.stretch());
            assert_eq!(bars.len(), c.bars.len(), "{slow}: {bars:?}");
            for ((i, t), b) in bars.iter().zip(&c.bars).skip(1) {
                assert!(
                    close(*t, b.start.mul_f64(slow), 30),
                    "{slow}: bar {i} at {t:?}"
                );
            }
            let end = (c.length + c.beat).mul_f64(slow);
            assert!(
                close(ended.unwrap(), end, 30),
                "{slow}: {ended:?}, due {end:?}"
            );
        }
    }

    #[test]
    fn slowing_down_mid_segment_is_learnt() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // At the set tempo through the first bar, then 2.2 times slower.
        let from = c.bars[1].start;
        let played: Vec<_> = notes(&c, 1.0, |_, p| Some(p))
            .into_iter()
            .map(|(t, p)| {
                (
                    if t > from {
                        from + (t - from).mul_f64(2.2)
                    } else {
                        t
                    },
                    p,
                )
            })
            .collect();
        let (_, ended) = run(&mut f, t0, &played, c.length * 4);
        assert!((f.stretch() - 2.2).abs() < 0.05, "{}", f.stretch());
        let end = from + (c.length + c.beat - from).mul_f64(2.2);
        assert!(close(ended.unwrap(), end, 30), "{ended:?}, due {end:?}");
    }

    #[test]
    fn a_stray_note_after_a_pause_leaves_the_speed_as_it_was() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let k = c
            .onsets
            .iter()
            .position(|o| o.at >= c.bars[1].start)
            .unwrap();
        for (t, p) in notes(&c, 1.0, |i, p| (i < k).then_some(p)) {
            f.note_on(t0 + t, p);
        }
        let speed = f.speed.clone();
        // A 2 s pause, a stray note (not taken for onset k after a pause),
        // then onset k itself.
        let late = c.onsets[k].at + Duration::from_secs(2);
        f.note_on(t0 + late, 20);
        let before = f.position(t0 + late + Duration::from_millis(200)).unwrap();
        for &p in &c.onsets[k].pitches {
            f.note_on(t0 + late + Duration::from_millis(200), p);
        }
        assert_eq!(f.speed.ratios, speed.ratios);
        assert!(
            (f.stretch() - speed.stretch).abs() < 1e-9,
            "{}",
            f.stretch()
        );
        let after = f.position(t0 + late + Duration::from_millis(200)).unwrap();
        assert!(after >= before, "{before:?} then {after:?}");
    }

    #[test]
    fn the_count_in_forgets_the_speed_of_earlier_notes() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        for (t, p) in notes(&c, 2.5, |_, p| Some(p)) {
            f.note_on(t0 + t, p);
        }
        assert!(f.stretch() > 2.0, "{}", f.stretch());
        f.start_at(t0 + Duration::from_secs(60));
        assert_eq!(f.stretch(), 1.0);
        assert!(f.speed.ratios.is_empty());
    }

    #[test]
    fn a_chord_with_a_wrong_first_key_is_confirmed_by_the_next() {
        let c = schumann(60.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // A chord well before the next onset.
        let k = (1..c.onsets.len() - 1)
            .find(|&i| {
                c.onsets[i].pitches.len() > 1
                    && c.onsets[i + 1].at - c.onsets[i].at >= Duration::from_millis(400)
            })
            .unwrap();
        for (t, p) in notes(&c, 1.0, |i, p| (i < k).then_some(p)) {
            f.note_on(t0 + t, p);
        }
        let at = t0 + c.onsets[k].at;
        f.note_on(at, 20);
        assert!(f.reached.unwrap().guessed);
        f.note_on(at + Duration::from_millis(20), c.onsets[k].pitches[1]);
        let r = f.reached.unwrap();
        assert_eq!((r.index, r.guessed), (k, false));
        // A stray note with the chord's pitch later does not move it back.
        f.note_on(at + Duration::from_millis(120), c.onsets[k].pitches[0]);
        assert_eq!(f.reached.unwrap().at, at);
    }

    #[test]
    fn a_slightly_early_wrong_first_note_starts_the_segment() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0 + Duration::from_secs(1));
        f.note_on(t0 + Duration::from_millis(950), 20);
        assert_eq!(f.reached.unwrap().index, 0);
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

    #[test]
    fn keys_tried_in_a_pause_near_the_end_do_not_end_it() {
        let c = schumann(120.0);
        let n = c.onsets.len();
        let pause = Duration::from_secs(2);
        for back in 1..=4 {
            // The player stops before onset k, near the end, then plays on.
            let k = n - back;
            let stall = c.onsets[k].at;
            // Keys tried in the pause, in ms after it starts.
            let again: Vec<_> = c.onsets[k - 1].pitches.iter().map(|&p| (1500, p)).collect();
            let tried = [
                // A wrong key.
                vec![(1200, 20)],
                // Two.
                vec![(800, 20), (1400, 21)],
                // The onset before, played again.
                again,
            ];
            for (v, keys) in tried.iter().enumerate() {
                let mut played: Vec<_> = notes(&c, 1.0, |_, p| Some(p))
                    .into_iter()
                    .map(|(t, p)| (if t >= stall { t + pause } else { t }, p))
                    .collect();
                for &(ms, p) in keys {
                    played.push((stall + Duration::from_millis(ms), p));
                }
                played.sort_by_key(|x| x.0);
                let mut f = Follower::new(&c);
                let t0 = Instant::now();
                f.start_at(t0);
                let (_, ended) = run(&mut f, t0, &played, c.length * 2 + pause);
                let due = c.length + c.beat + pause;
                assert!(
                    close(ended.unwrap(), due, 10),
                    "{back} from the end, case {v}: ended {ended:?}, due {due:?}"
                );
            }
        }
    }

    #[test]
    fn a_wrong_last_note_in_tempo_still_ends_it() {
        let c = schumann(120.0);
        let last = c.onsets.len() - 1;
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // Every key of the last onset a semitone off, nothing late.
        let played = notes(&c, 1.0, |i, p| Some(if i == last { p + 1 } else { p }));
        let (_, ended) = run(&mut f, t0, &played, c.length * 2);
        assert!(close(ended.unwrap(), c.length + c.beat, 10), "{ended:?}");
    }

    #[test]
    fn a_key_of_the_last_onset_tried_in_a_pause_does_not_end_it() {
        let c = schumann(120.0);
        let n = c.onsets.len();
        let pause = Duration::from_secs(2);
        let key = c.onsets[n - 1].pitches[0];
        for back in 2..=4 {
            let k = n - back;
            assert!(!c.onsets[k].pitches.contains(&key));
            let stall = c.onsets[k].at;
            let mut played: Vec<_> = notes(&c, 1.0, |_, p| Some(p))
                .into_iter()
                .map(|(t, p)| (if t >= stall { t + pause } else { t }, p))
                .collect();
            played.push((stall + Duration::from_millis(1200), key));
            played.sort_by_key(|x| x.0);
            let mut f = Follower::new(&c);
            let t0 = Instant::now();
            f.start_at(t0);
            let (_, ended) = run(&mut f, t0, &played, c.length * 2 + pause);
            let due = c.length + c.beat + pause;
            assert!(
                close(ended.unwrap(), due, 10),
                "{back} from the end: ended {ended:?}, due {due:?}"
            );
        }
    }

    #[test]
    fn after_a_pause_it_follows_past_a_skipped_onset() {
        let c = schumann(120.0);
        let pause = Duration::from_secs(2);
        // Stop before an onset of the second bar, then go on without it.
        let k = c
            .onsets
            .iter()
            .position(|o| o.at >= c.bars[1].start)
            .unwrap();
        let played: Vec<_> = notes(&c, 1.0, |i, p| (i != k).then_some(p))
            .into_iter()
            .map(|(t, p)| (if t >= c.onsets[k].at { t + pause } else { t }, p))
            .collect();
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let (bars, ended) = run(&mut f, t0, &played, c.length * 2 + pause);
        assert_eq!(bars.len(), c.bars.len(), "{bars:?}");
        let due = c.length + c.beat + pause;
        assert!(close(ended.unwrap(), due, 10), "{ended:?}, due {due:?}");
    }

    #[test]
    fn a_wrong_second_note_far_below_the_set_tempo_is_not_a_pause() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        // No interval yet to learn the speed from: the late second note is
        // the player's speed, not a pause.
        let slow = 2.5;
        for &p in &c.onsets[0].pitches {
            f.note_on(t0, p);
        }
        f.note_on(t0 + c.onsets[1].at.mul_f64(slow), 20);
        let r = f.reached.unwrap();
        assert_eq!((r.index, r.guessed), (1, true));
    }

    fn frere_jacques(bars: &str) -> Cue {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../repertoire/scores/frere-jacques.musicxml"
        ))
        .unwrap();
        cue(&crate::testutil::loaded(&xml, bars), 100.0, 1)
    }

    /// Chords played at so many beats after the first, a chord's keys
    /// 10 ms apart: when the take ended, in beats.
    fn ended_at(c: &Cue, chords: &[(f64, Vec<u8>)]) -> Option<f64> {
        let beat = c.beat.as_secs_f64();
        let played: Vec<_> = chords
            .iter()
            .flat_map(|(b, ps)| {
                ps.iter()
                    .enumerate()
                    .map(move |(k, &p)| (Duration::from_secs_f64(b * beat + 0.01 * k as f64), p))
            })
            .collect();
        let mut f = Follower::new(c);
        let t0 = Instant::now();
        f.start_at(t0);
        let (_, ended) = run(&mut f, t0, &played, Duration::from_secs(60));
        ended.map(|e| e.as_secs_f64() / beat)
    }

    /// The segment's onsets as chords at their beats.
    fn chords(c: &Cue) -> Vec<(f64, Vec<u8>)> {
        let beat = c.beat.as_secs_f64();
        c.onsets
            .iter()
            .map(|o| (o.at.as_secs_f64() / beat, o.pitches.clone()))
            .collect()
    }

    #[test]
    fn a_bar_replayed_after_a_slip_and_a_pause_is_not_taken_for_its_repeat() {
        // Bars 9-10 are the same bar twice: a wrong second chord, a pause,
        // then both bars from the start.
        let c = frere_jacques("9-10");
        let on = chords(&c);
        let mut played = vec![on[0].clone(), (1.0, vec![69, 43])];
        played.extend(on.iter().map(|(b, p)| (b + 4.0, p.clone())));
        let end = ended_at(&c, &played).unwrap();
        assert!((end - 13.0).abs() < 0.1, "ended at beat {end}, due 13");
    }

    #[test]
    fn a_wrong_key_put_right_late_is_not_the_next_onset() {
        // A chord with one wrong key, played again right half a beat later.
        let c = frere_jacques("9-10");
        let on = chords(&c);
        // Either hand may land first.
        for again in [vec![67, 43], vec![43, 67]] {
            let mut played = vec![on[0].clone(), (1.0, vec![69, 43]), (1.5, again.clone())];
            played.extend(on[2..].iter().map(|(b, p)| (b + 0.5, p.clone())));
            let end = ended_at(&c, &played).unwrap();
            assert!(
                (end - 9.5).abs() < 0.1,
                "{again:?}: ended at beat {end}, due 9.5"
            );
        }
    }

    #[test]
    fn a_replay_after_a_slip_and_a_pause_that_fits_a_skip_is_still_a_replay() {
        // Bars 3-4 are the same bar twice. A slip on the third chord, held,
        // a pause of two beats, then bar 3 again, soon enough after the slip
        // to be bar 4 had the player skipped the fourth chord; a breath,
        // then bar 4.
        let c = frere_jacques("3-4");
        let on = chords(&c);
        let wrong = on[2].1.iter().map(|p| p + 1).collect();
        let mut played = vec![on[0].clone(), on[1].clone(), (2.0, wrong)];
        played.extend(on[..4].iter().map(|(b, p)| (b + 5.0, p.clone())));
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let beat = c.beat.as_secs_f64();
        for (b, ps) in &played {
            for (k, &p) in ps.iter().enumerate() {
                f.note_on(t0 + Duration::from_secs_f64(b * beat + 0.01 * k as f64), p);
            }
        }
        let r = f.reached.unwrap();
        assert_eq!((r.index, r.guessed), (3, false));
        played.extend(on[4..].iter().map(|(b, p)| (b + 5.1, p.clone())));
        let end = ended_at(&c, &played).unwrap();
        assert!((end - 14.1).abs() < 0.1, "ended at beat {end}, due 14.1");
    }

    #[test]
    fn after_a_pause_the_onset_before_can_be_replayed() {
        let c = schumann(120.0);
        let mut f = Follower::new(&c);
        let t0 = Instant::now();
        f.start_at(t0);
        let play = |f: &mut Follower, i: usize, t: Instant| {
            for (k, &p) in c.onsets[i].pitches.iter().enumerate() {
                f.note_on(t + Duration::from_millis(10 * k as u64), p);
            }
        };
        play(&mut f, 0, t0);
        play(&mut f, 1, t0 + c.onsets[1].at);
        let again = t0 + c.onsets[1].at + Duration::from_secs(2);
        play(&mut f, 0, again);
        play(&mut f, 1, again + c.onsets[1].at);
        let r = f.reached.unwrap();
        assert_eq!((r.index, r.guessed), (1, false));
    }

    #[test]
    fn a_replay_is_seen_when_its_second_chord_starts_with_a_wrong_key() {
        // As above, but the replay's second chord has a wrong key first.
        let c = frere_jacques("9-10");
        let on = chords(&c);
        let mut played = vec![on[0].clone(), (1.0, vec![69, 43])];
        played.extend(on.iter().map(|(b, p)| (b + 4.0, p.clone())));
        played[3].1 = vec![68, 67, 43];
        let end = ended_at(&c, &played).unwrap();
        assert!((end - 13.0).abs() < 0.1, "ended at beat {end}, due 13");
    }

    #[test]
    fn replaying_a_bar_after_a_slip_does_not_end_the_take_early() {
        // In a round every bar comes twice. In each bar, a wrong second
        // chord, then the bar again from its start, at once or after a
        // pause, and on to the end.
        for bars in ["1-4", "5-8", "9-10", "all"] {
            let c = frere_jacques(bars);
            let on = chords(&c);
            let beat = c.beat.as_secs_f64();
            let length = c.length.as_secs_f64() / beat;
            for (bar, b) in c.bars.iter().enumerate() {
                let start = b.start.as_secs_f64() / beat;
                let k = on.iter().position(|o| o.0 > start + 1e-6).unwrap();
                if k + 1 >= on.len() {
                    continue;
                }
                for pause in [0.0, 1.6] {
                    let back = on[k].0 - start + 1.0 + pause;
                    let mut played = on[..k].to_vec();
                    played.push((on[k].0, on[k].1.iter().map(|p| p + 1).collect()));
                    played.extend(
                        on.iter()
                            .filter(|o| o.0 >= start - 1e-6)
                            .map(|(b, p)| (b + back, p.clone())),
                    );
                    let due = length + 1.0 + back;
                    let end = ended_at(&c, &played);
                    assert!(
                        end.is_some_and(|e| (e - due).abs() < 0.1),
                        "bars {bars}, slip in bar {bar}, pause {pause}: \
                         ended at beat {end:?}, due {due}"
                    );
                }
            }
        }
    }
}
