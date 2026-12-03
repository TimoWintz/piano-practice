# Starter repertoire

Sixteen pieces from Robert Schumann's *Album for the Young* op. 68: nos. 1–14,
16 and 18, the first part of the album, "for younger players". Nos. 15 and 17
are not on Mutopia yet. Each comes with practice segments already defined:

```bash
piano repertoire list
piano repertoire add schumann-op68-1        # or --all
piano segment list
```

The scores and `library.json` are compiled into the `piano` binary, so these
commands work from any directory.

| id | Piece, op. 68 no. | Level | Target tempo (quarters) | Licence |
| --- | --- | --- | --- | --- |
| `schumann-op68-1` | Melody | 2 | 84 | CC BY-SA 2.5 |
| `schumann-op68-2` | Soldiers' March | 2 | 100 | CC BY-SA 2.5 |
| `schumann-op68-3` | Humming Song | 2 | 66 | CC BY-SA 3.0 |
| `schumann-op68-4` | Chorale | 3 | 72 | CC BY-SA 2.5 |
| `schumann-op68-5` | Little Piece | 2 | 66 | CC BY-SA 2.5 |
| `schumann-op68-6` | Poor Orphan Child | 3 | 50 | CC BY-SA 2.5 |
| `schumann-op68-7` | Hunting Song | 3 | 108 | CC BY-SA 3.0 |
| `schumann-op68-8` | The Wild Horseman | 2 | 120 | CC BY-SA 2.5 |
| `schumann-op68-9` | Folk Song | 3 | 60 | CC BY-SA 2.5 |
| `schumann-op68-10` | The Happy Farmer | 3 | 84 | CC BY-SA 2.5 |
| `schumann-op68-11` | Sicilienne | 3 | 92 | CC BY-SA 2.5 |
| `schumann-op68-12` | Knecht Ruprecht | 4 | 96 | CC BY-SA 2.5 |
| `schumann-op68-13` | May, Dear May | 4 | 50 | CC BY-SA 2.5 |
| `schumann-op68-14` | Little Study | 3 | 120 | CC BY-SA 2.5 |
| `schumann-op68-16` | First Loss | 3 | 60 | CC BY-SA 2.5 |
| `schumann-op68-18` | The Reaper's Song | 3 | 100 | CC BY-SA 2.5 |

Levels follow the ladder in [docs/DESIGN.md](../docs/DESIGN.md): 2 for
melody and accompaniment with position shifts, 3 for chords, articulation and
faster tempos, 4 where one hand holds two voices. They are a starting guess.

## Segments

Phrase segments are played once, even inside a repeated section: bars 5–8
of a repeated section are bars 5–8, not the rest of the section and the
repeat. A pickup is bar 0, so a piece that starts with one has `0-4` as its
first phrase. Where a repeat sign falls inside a bar, after a pickup, the
part after the sign is labelled with a letter: in no. 7, bar 8 ends the
first section and bar 8a is the pickup to the second, so its phrases are
`5-8` and `8a-12`. The whole-piece segment (`all`) includes every repeat. Target tempos are set
for practice, below concert speed. Pass `--tempo` to `record` or `grade` to
use another one.

## The practice editions

These are plain practice editions, made for grading from MIDI:

- **Grace notes are left out** (nos. 7, 9, 11, 13 and 18). Play them, or
  not; the evaluator does not handle ornaments yet.
- **One voice per hand.** Where a hand has two voices, the notes are written
  as chords with ties, so every key press and its length stay exact. A
  unison of two voices is one key press, and so is a key both hands strike
  at once (once, in no. 9); the right hand keeps it.
- **Cross-staff notes go to the staff they are written on.** In no. 14 the
  arpeggios move between the staves, and each note belongs to the hand of
  its staff.
- **Kept:** pitches, rhythms, repeats and endings, ties, staccato and the
  source's fingering. Dynamics, slurs, clef changes and text are not
  carried over.

`piano score SEGMENT` shows these practice editions, with the segment's bars
highlighted, and links the full Mutopia PDF of the same source. Read from
the PDF when you want the slurs, dynamics and ornaments.

## How they are made

`sources/` holds the Mutopia LilyPond files and the MIDI files Mutopia
rendered from them, unchanged. `build.py` reads the LilyPond text with a
small reader for the subset these pieces use, and writes `scores/`. It does
not run LilyPond or any code in the sources. It needs only the Python
standard library:

```bash
python3 repertoire/build.py                              # rebuild scores/
python3 repertoire/build.py --check --piano target/debug/piano
```

Every piece is checked twice:

1. **Against Mutopia's MIDI.** Each note read from the source must match a
   note in the MIDI that LilyPond rendered from the same file, in pitch,
   onset and duration. Repeats are unfolded where the MIDI is unfolded.
   Grace notes are the only allowed difference: LilyPond renders them as
   very short notes that take time from the note before, and in nos. 9 and
   13 it also ends one note of the other voice a grace note's length early.
2. **Against the app's importer** (with `--piano`). `piano synth` renders
   every expected note of the generated MusicXML. The notes must equal the
   ones read from the source, staccato included.

`cargo test` also adds every segment, synthesises a clean take of it and
grades it. Each must come out Good, with no findings.

## Licences and credits

All sixteen are from the Peters edition, typeset by Philippe Hézaine for the
[Mutopia Project](https://www.mutopiaproject.org). Nos. 3 and 7 are licensed
under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), the
others under [CC BY-SA 2.5](https://creativecommons.org/licenses/by-sa/2.5/).
The MusicXML here is a derivative and is licensed under the same licence as
its source.

Each score carries its licence and credit in `<rights>`, and its source URL
in `<source>`.
