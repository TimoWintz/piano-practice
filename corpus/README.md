# Replay corpus

The milestone 1 acceptance checks. `piano corpus corpus` evaluates every case,
compares the result with its annotations, and also saves each take to a fresh
event log, reopens it and re-evaluates it from the log. The replay must
reproduce the same alignment, metrics and grade.

- `scores/`: small CC0 test pieces. `five_finger_c` has a written rest in
  both hands, block chords in each hand, repeated sixteenths and a staccato.
  `repeat_endings` has a repeat with first and second endings and a tie
  across the barline. It unfolds as 1 2 3 1 2 4 5.
- `takes/`: timestamped takes in the `piano-take/1` format.
- `cases/`: one JSON file per case.
- `generate.sh`: regenerates the synthetic takes with `piano synth`.

## Controlled cases

| Case | Checks |
| --- | --- |
| 01, 02 | clean reference at the target (Good) and above it (Easy) |
| 03–06 | substituted, missed and extra notes, and a wrong note inside a chord, at the annotated position |
| 07 | one added pause gives one hesitation at the annotated beat; the written rest of the same length passes |
| 08 | uniformly slower: lower tempo, no hesitation |
| 09, 10 | stop before the end, and a long stop mid-passage |
| 11 | restart from the beginning |
| 24 | restart inside the second pass of a repeat, reported on pass 2 |
| 12 | slightly spread block chords stay one chord |
| 13 | repeated sixteenths 107 ms apart stay two attacks |
| 14 | three pitch errors fall below the passing standard |
| 15, 23 | a disconnected input mid-take is ungraded, and the passage reached is kept |
| 21, 22 | repeats; an error on the second pass is reported on pass 2 |
| 31, 32 | the segment's edges: its first note substituted, the top of its final chord missed (not a stop) |
| 33, 34 | slips next to each other, and a substituted note that is the next written pitch |
| 35, 36 | one hand alone (`"hands": "left"`), and the 60% variant played at its own target |
| 37, 38 | a pause just under and just over the hesitation threshold |
| 39, 40 | two hesitations fail the passing standard; two pitch errors still pass it |
| 41–43 | tempo around Good's 97% and the passing 60% |
| 44 | a missed note among repeated pitches is placed on the right one, with no false hesitation |

Every case also checks that its grade follows the grading rules from the
evaluation's own findings and metrics.

## The sweep

`piano sweep` complements the cases: it plays every repertoire segment
(both hands or one, at 100%, 80% or 60%) several times with up to three
random slips whose truth is known, under two timing profiles: `steady`
(onsets ±8 ms) and `human` (±25 ms, tempo drifting ±4%, the left hand
15 ms late). It reports, per profile, the share of slips found with their
kind and position, false alarms per take, and that every grade follows the
rules. Slips stay away from the segment's first onset and last three, and
at least four onsets apart: the cases above cover the edges and
neighbouring slips. Every failing take is printed with the `piano synth`
and `piano check` commands that reproduce it. By default it plays 4 takes
per segment and profile; it must find 98% of the slips with at most 0.05
false alarms per take.

## Case format

```json
{
  "description": "substituted note",
  "score": "../scores/five_finger_c.musicxml",
  "segment": "all",
  "target_bpm": 100,
  "take": "../takes/wrong_note.json",
  "kind": "controlled",
  "expect": {
    "outcome": "hard",
    "findings": [
      { "kind": "wrong_note", "bar": "3", "beat": 2, "pass": 1,
        "hand": "right", "written": "E4", "played": "F4" }
    ],
    "exhaustive": true,
    "playing_bpm": [98, 102],
    "reached_to": "5"
  }
}
```

- `outcome` is one of `again`, `hard`, `good`, `easy` or `ungraded`.
- `kind` in a finding is `wrong_note`, `missed_note`, `extra_note`,
  `pitch` (any of the three), `hesitation`, `stop` or `restart`. `beat`
  must match exactly when given. Without `pass`, any pass matches. `hand`,
  `written` and `played` are optional.
- An extra note is placed at the nearest written onset.
- With `exhaustive` (the default), any finding without an annotation counts
  as a false alarm.

## Real takes

Real takes are not kept here. They live in the event log, where the
desktop app keeps your corrections to their reports, and `piano replay
TAKE` re-evaluates one; see the main README.
