# Starter repertoire

Eight pieces at levels 1 and 2, with practice segments already defined:

```bash
piano repertoire list
piano repertoire add bach-anh114        # or --all
piano segment list
```

The scores and `library.json` are compiled into the `piano` binary, so these
commands work from any directory.

| id | Piece | Level | Segments | Licence |
| --- | --- | --- | --- | --- |
| `diabelli-op149-1` | Diabelli, Melodious Exercises op. 149 no. 1, primo | 1 | 4-bar phrases, whole piece | CC BY-SA 3.0 |
| `diabelli-op149-2` | Diabelli, op. 149 no. 2, primo | 1 | 4-bar phrases, whole piece | CC BY-SA 3.0 |
| `diabelli-op149-3` | Diabelli, op. 149 no. 3, primo | 1 | 8-bar phrases (2/4), whole piece | CC BY-SA 3.0 |
| `bach-anh114` | Petzold, Minuet in G major, BWV Anh. 114 | 2 | 4-bar phrases, whole piece | Public domain |
| `bach-anh115` | Petzold, Minuet in G minor, BWV Anh. 115 | 2 | 4-bar phrases, whole piece | Public domain |
| `bach-anh116` | Anonymous, Minuet in G major, BWV Anh. 116 | 2 | 4-bar phrases, whole piece | Public domain |
| `schumann-op68-1` | Schumann, Album for the Young op. 68 no. 1, Melody | 2 | 4-bar phrases, whole piece | CC BY-SA 2.5 |
| `schumann-op68-2` | Schumann, op. 68 no. 2, Soldiers' March | 2 | 8-bar phrases (2/4), whole piece | CC BY-SA 2.5 |

The three minuets come from the Notebook for Anna Magdalena Bach. Mutopia
credits them to J. S. Bach. Anh. 114 and 115 are now attributed to Christian
Petzold, and Anh. 116 is anonymous.

## Segments

Phrase segments are played once, even inside a repeated section: bars 5–8
of a minuet are bars 5–8, not the rest of the section and the repeat. The
whole-piece segment (`all`) includes every repeat. Target tempos are set
for practice, below concert speed. Pass `--tempo` to `record` or `grade` to
use another one.

## The practice editions

These are plain practice editions, made for grading from MIDI:

- **Grace notes and ornaments are left out.** Play the mordents in the
  minuets, and the grace notes in Diabelli no. 3, as plain notes, or not at
  all. The evaluator does not handle ornaments yet.
- **One voice per hand.** Where a hand has two voices, the notes are written
  as chords with ties, so every key press and its length stay exact. A
  unison of two voices is one key press.
- **Diabelli: primo only.** These are duets; only the primo part is here.
  The app does not play the secondo yet.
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
   onset and duration. Repeats are unfolded where the MIDI is unfolded. For
   the duets, the secondo is read too and the union must equal the MIDI.
   Grace notes are the only allowed difference: LilyPond renders them as
   very short notes that take time from the note before.
2. **Against the app's importer** (with `--piano`). `piano synth` renders
   every expected note of the generated MusicXML. The notes must equal the
   ones read from the source, staccato included.

`cargo test` also adds every segment, synthesises a clean take of it and
grades it. Each must come out Good, with no findings.

## Licences and credits

- **BWV Anh. 114, 115, 116:** Bach-Gesellschaft edition, typeset by Allen
  Garvin for the [Mutopia Project](https://www.mutopiaproject.org) and placed
  in the public domain. The MusicXML here is public domain too.
- **Diabelli op. 149 nos. 1–3:** typeset by Alberto Simões for the Mutopia
  Project, licensed under
  [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). The
  MusicXML here is a derivative and is licensed under CC BY-SA 3.0 too.
- **Schumann op. 68 nos. 1–2:** Peters edition, typeset by Philippe Hézaine
  for the Mutopia Project, licensed under
  [CC BY-SA 2.5](https://creativecommons.org/licenses/by-sa/2.5/). The
  MusicXML here is licensed under CC BY-SA 2.5 too.

Each score carries its licence and credit in `<rights>`, and its source URL
in `<source>`.
