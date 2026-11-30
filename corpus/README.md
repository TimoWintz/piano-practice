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
  `hesitation`, `stop` or `restart`. `pass` defaults to 1. `hand`,
  `written` and `played` are optional.
- An extra note is placed at the nearest written onset.
- With `exhaustive` (the default), any finding without an annotation counts
  as a false alarm.

## Real takes

Record a take with `piano record`, then copy it out with `piano export <id>
corpus/takes/real_<name>.json`. Write down your own grade and the events you
noticed **before** you look at the report, then add a case:

```json
{
  "description": "Minuet in G, bars 1-8, morning cold attempt",
  "score": "../scores/minuet_g.musicxml",
  "segment": "1-8",
  "target_bpm": 96,
  "take": "../takes/real_minuet_01.json",
  "kind": "real",
  "held_out": false,
  "player_grade": "hard",
  "player_events": [ { "kind": "hesitation", "bar": "5", "beat": 1 } ]
}
```

The runner reports grade agreement, events missed and false alarms,
separately for tuning takes and held-out ones. Mark several takes
`"held_out": true` and leave them out of tuning: they run only with
`piano corpus corpus --held-out`. Set the acceptance thresholds before you
open them.
