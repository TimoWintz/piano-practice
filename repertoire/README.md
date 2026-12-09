# Starter repertoire

Five sets, with practice segments already defined:

- **Level 1: eight tunes** in five-finger arrangements written for this app:
  folk songs and a few famous melodies. The melody stays in one hand
  position and the other hand holds one note at a time.
- **Level 2: six more tunes** that need a second hand position (Twinkle,
  Twinkle; Alle meine Entchen; Au clair de la lune) or two lines at once
  (Frère Jacques, as a round between the hands).
- **Levels 1–3: six Christmas carols** in arrangements written for this
  app: one more five-finger tune, three that move the hand, and two with
  left-hand chords.
- **Levels 2–4: sixteen pieces from Robert Schumann's *Album for the Young*
  op. 68**: nos. 1–14, 16 and 18, the first part of the album, "for younger
  players". Nos. 15 and 17 are not on Mutopia yet.
- **Levels 2–3: seven pieces from Béla Bartók's *For Children*, book 1**:
  nos. 1–7, folk-song settings, transcribed for this app from the first
  edition of 1909.

```bash
piano repertoire list                       # by level; --sort title, composer, tempo, bars
piano repertoire list --level 1-2 --tag left-hand-melody
piano repertoire show bartok-for-children-4  # its segments, before adding it
piano repertoire add ode-to-joy             # or --all, with the same filters as list
piano segment list
```

The scores and `library.json` are compiled into the `piano` binary, so these
commands work from any directory. The build script of `crates/practice`
reads every score once, when the crate is built: it works out each score's
revision and facts (bars, time signatures, the tags read from the score)
and compresses its MusicXML. Listing the library then reads no score; a
score is decompressed and read only when a piece is shown or added.

| id | Tune | Composer | Hand position | Target tempo (quarters) |
| --- | --- | --- | --- | --- |
| `hot-cross-buns` | Hot Cross Buns | Traditional (English) | C | 80 |
| `mary-had-a-little-lamb` | Mary Had a Little Lamb | Traditional (American) | C | 92 |
| `lightly-row` | Lightly Row (Hänschen klein) | Traditional (German) | C | 92 |
| `go-tell-aunt-rhody` | Go Tell Aunt Rhody | Traditional (American) | G | 84 |
| `ode-to-joy` | Ode to Joy, from Symphony no. 9 | Ludwig van Beethoven | C | 84 |
| `jingle-bells` | Jingle Bells (refrain) | James Lord Pierpont | C | 100 |
| `new-world-largo` | Largo theme, from the New World Symphony | Antonín Dvořák | G | 60 |
| `when-the-saints` | When the Saints Go Marching In | Traditional (American) | C | 92 |

In Hot Cross Buns the left hand takes the tune the second time; in Ode to
Joy it plays the melody's one low G.

| id | Tune | Composer | What is new | Target tempo (quarters) |
| --- | --- | --- | --- | --- |
| `twinkle-twinkle` | Twinkle, Twinkle, Little Star | Traditional (French) | the fifth finger reaches up to A | 92 |
| `frere-jacques` | Frère Jacques, as a round | Traditional (French) | the left hand plays the tune two bars behind | 100 |
| `alle-meine-entchen` | Alle meine Entchen | Traditional (German) | the hand moves up a step and back | 92 |
| `london-bridge` | London Bridge Is Falling Down | Traditional (English) | the thumb moves down to C at the end | 100 |
| `oh-susanna` | Oh! Susanna | Stephen Foster | a pickup; the hand moves up for the refrain | 100 |
| `au-clair-de-la-lune` | Au clair de la lune | Traditional (French) | the thumb moves from C down to G | 92 |

| id | Carol | Composer | Level | What is new | Target tempo (quarters) |
| --- | --- | --- | --- | --- | --- |
| `deck-the-halls` | Deck the Halls (first lines) | Traditional (Welsh) | 1 | five-finger; the left hand plays the one low B | 92 |
| `good-king-wenceslas` | Good King Wenceslas | Traditional (Finnish) | 2 | the hand moves between a D and a G position | 96 |
| `we-wish-you` | We Wish You a Merry Christmas | Traditional (English) | 2 | 3/4 with a pickup; each line starts a step higher | 112 |
| `o-christmas-tree` | O Christmas Tree (O Tannenbaum) | Traditional (German) | 2 | dotted rhythms, B flat | 80 |
| `silent-night` | Silent Night | Franz Xaver Gruber | 3 | 6/8; a bass note and a chord in each bar | 72 |
| `joy-to-the-world` | Joy to the World | Lowell Mason | 3 | a falling scale with the third finger over the thumb; dotted sixteenths; two-note chords | 72 |

Jingle Bells, at level 1 above, and Schumann's Knecht Ruprecht (op. 68
no. 12, level 4) are Christmas pieces too: all eight carry the `christmas`
tag. The Good King Wenceslas tune is the spring carol *Tempus adest
floridum*, first printed in the Finnish collection *Piae Cantiones* (1582).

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

| id | Folk song (book 1 no.) | Level | Target tempo (quarters) |
| --- | --- | --- | --- |
| `bartok-for-children-1` | Süssünk, süssünk valamit (1) | 2 | 112 |
| `bartok-for-children-2` | Süss fel nap (2) | 2 | 76 |
| `bartok-for-children-3` | Elvesztettem páromat (3) | 2 | 72 |
| `bartok-for-children-4` | Elvesztettem zsebkendőmet (4) | 3 | 112 |
| `bartok-for-children-5` | Cickom, cickom (5) | 3 | 96 |
| `bartok-for-children-6` | Hej tulipán, tulipán (6) | 2 | 112 |
| `bartok-for-children-7` | Keresd meg a tűt (7) | 3 | 66 |

The first edition prints numbers only; the titles are the first lines of the
songs, from its notes. Bartók revised the set in 1945. The revision is still
under copyright, so these follow the 1909 text, which differs from it in
places.

Levels follow the ladder in [docs/DESIGN.md](../docs/DESIGN.md): 2 for
melody and accompaniment with position shifts, 3 for chords, articulation and
faster tempos, 4 where one hand holds two voices. They are a starting guess.

## Tags

Each piece in `library.json` has a `collection` (where it has one) and
`tags` from a fixed list in `crates/practice/src/catalogue.rs`, shown with
their meaning by `piano repertoire tags`:

- **What it is:** `folk-song`, `classical-theme`, `song`,
  `character-piece`. Every piece has one.
- **When it is played:** `christmas`.
- **What it asks of the hands:** `five-finger`, `position-shifts`,
  `left-hand-melody`, `canon`, `ostinato`, `two-voices`.
- **Read from the score**, never written in `library.json`: `chords` (a hand
  strikes two keys at once), `staccato`, `repeats`, `pickup`.

A test checks that every written tag is on the list and that none of the
tags read from the score is written by hand.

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

The Schumann pieces are plain practice editions, made for grading from MIDI:

- **Grace notes are left out** (nos. 7, 9, 11, 13 and 18). Play them, or
  not; the evaluator does not handle ornaments yet.
- **One voice per hand.** Where a hand has two voices, the notes are written
  as chords with ties, so every key press and its length stay exact. A
  unison of two voices is one key press, and so is a key both hands strike
  at once (once, in no. 9); the right hand keeps it.
- **Cross-staff notes go to the staff they are written on.** In no. 14 the
  arpeggios move between the staves, and each note belongs to the hand of
  its staff.
- **Kept:** pitches, rhythms, beams, repeats and endings, ties, staccato and
  the source's fingering. Dynamics, slurs, clef changes and text are not
  carried over.

The Bartók transcriptions keep the first edition's notes, fingering, slurs,
dynamics and clefs in the LilyPond source; the same rules apply to what
reaches the app. In book 1 no. 7, bar 12, the edition prints an optional E4
in brackets on top of the left hand's chord; it is left out.

The desktop app shows these practice editions, with the segment's bars
shaded; Preview shows a piece's score and segments before it is added.
`piano repertoire show ID` prints the segments, the link to the full
Mutopia PDF of the same source, and with `--musicxml FILE` writes the
practice edition out for a notation program. Read from the PDF when you
want the slurs, dynamics and ornaments.

## How they are made

`sources/` holds the Mutopia LilyPond files and the MIDI files Mutopia
rendered from them, unchanged, and the LilyPond files of the level 1 and
2 arrangements, the carols and the Bartók transcriptions, with the MIDI files LilyPond
2.24 rendered from them. `build.py` reads the LilyPond text with a
small reader for the subset these pieces use, and writes `scores/`. It does
not run LilyPond or any code in the sources. It needs only the Python
standard library:

```bash
python3 repertoire/build.py                              # rebuild scores/
python3 repertoire/build.py --check --piano target/debug/piano
```

Notes keep the spelling the source gives them: a B flat stays a B flat.

A score that changes when it is rebuilt gets a new revision (the SHA-256 of
its text), while players who added the piece keep the score they added, with
its segments and takes. `build.py` records the revision it replaces in
`revisions.json`, so the app still knows such a piece as added, and draws it
from the new score when the notes are the same.

Every piece is checked twice:

1. **Against the source's MIDI.** Each note read from the source must match a
   note in the MIDI that LilyPond rendered from the same file, in pitch,
   onset and duration. Repeats are unfolded where the MIDI is unfolded.
   Grace notes and staccato are the only allowed differences: LilyPond
   renders grace notes as very short notes that take time from the note
   before, and in nos. 9 and 13 it also ends one note of the other voice a
   grace note's length early. LilyPond 2.24 also shortens staccato notes in
   the MIDI, so a staccato note may end early there.
2. **Against the app's importer** (with `--piano`). `piano synth` renders
   every expected note of the generated MusicXML. The notes must equal the
   ones read from the source, staccato included.

`cargo test` also adds every segment, synthesises a clean take of it and
grades it. Each must come out Good, with no findings.

## Licences and credits

The level 1 and 2 tunes and the carols are in the public domain, and their arrangements are
dedicated to the public domain under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

All sixteen Schumann pieces are from the Peters edition, typeset by Philippe Hézaine for the
[Mutopia Project](https://www.mutopiaproject.org). Nos. 3 and 7 are licensed
under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), the
others under [CC BY-SA 2.5](https://creativecommons.org/licenses/by-sa/2.5/).
The MusicXML here is a derivative and is licensed under the same licence as
its source.

Bartók's *For Children* was first published by Rozsnyai Károly, Budapest,
in 1909 (plates R.K. 376–378); that edition is in the public domain. The
transcriptions of book 1 nos. 1–7 were made from a scan of it (IMSLP #893790)
and are dedicated to the public domain under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The revised
edition of 1945 was not used.

Each score carries its licence and credit in `<rights>`, and its source URL
in `<source>`.
