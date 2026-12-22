# Starter repertoire

55 pieces across four sets, with practice segments already defined:

- **Level 1: eight tunes** in five-finger arrangements written for this app:
  folk songs and a few famous melodies. The melody stays in one hand
  position and the other hand holds one note at a time.
- **Level 2: six more tunes** that need a second hand position (Twinkle,
  Twinkle; Alle meine Entchen; Au clair de la lune) or two lines at once
  (Frère Jacques, as a round between the hands).
- **Levels 1–4: twenty-three Christmas carols and *Nutcracker* classics**
  in arrangements written for this app (plus Level 1 *Jingle Bells* above,
  for 24 `christmas` pieces in all): easy Level 1–2 carols alongside full
  Level 3–4 piano arrangements with rich left-hand accompaniment, classic
  hymns, minor-key favorites, and three *Nutcracker* reductions.
- **Levels 2–4: eighteen popular classical pieces** spanning Baroque,
  Classical, Romantic, French, and Ragtime repertoire — original urtext
  editions where practical, and idiomatic piano arrangements for non-piano
  works.

```bash
piano repertoire list                       # by level; --sort title, composer, tempo, bars
piano repertoire list --level 1-2 --tag left-hand-melody
piano repertoire show minuet-in-g           # its segments, before adding it
piano repertoire add ode-to-joy             # or --all, with the same filters as list
piano segment list
```

The scores and `library.json` are compiled into the `piano` binary, so these
commands work from any directory. The build script of `crates/practice`
reads every score once, when the crate is built: it works out each score's
revision and facts (bars, time signatures, the tags read from the score)
and compresses its MusicXML. Listing the library then reads no score; a
score is decompressed and read only when a piece is shown or added.

## Level 1–2 Beginner Tunes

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

## Christmas Carols & *The Nutcracker*

All 24 pieces (including Level 1 `jingle-bells` above) carry the `christmas`
tag. Easy Level 1–2 versions are kept alongside the full Level 3–4
arrangements.

| id | Carol / Piece | Composer | Level | Target tempo (quarters) |
| --- | --- | --- | :---: | :---: |
| `deck-the-halls` | Deck the Halls (first lines) | Traditional (Welsh) | 1 | 92 |
| `good-king-wenceslas` | Good King Wenceslas | Traditional (Finnish) | 2 | 96 |
| `we-wish-you` | We Wish You a Merry Christmas | Traditional (English) | 2 | 112 |
| `o-christmas-tree` | O Christmas Tree (O Tannenbaum) | Traditional (German) | 2 | 80 |
| `silent-night` | Silent Night | Franz Xaver Gruber | 3 | 72 |
| `joy-to-the-world` | Joy to the World | Lowell Mason | 3 | 72 |
| `jingle-bells-full` | Jingle Bells (full) | James Lord Pierpont | 3 | 116 |
| `deck-the-halls-full` | Deck the Halls (full) | Traditional (Welsh) | 3 | 112 |
| `we-wish-you-full` | We Wish You a Merry Christmas (full) | Traditional (English) | 3 | 120 |
| `o-christmas-tree-full` | O Christmas Tree (full) | Traditional (German) | 3 | 92 |
| `good-king-wenceslas-full` | Good King Wenceslas (full) | Traditional (Finnish) | 3 | 104 |
| `o-come-all-ye-faithful` | O Come, All Ye Faithful (Adeste Fideles) | John Francis Wade | 3 | 96 |
| `hark-the-herald-angels-sing` | Hark! The Herald Angels Sing | Felix Mendelssohn | 3 | 108 |
| `the-first-noel` | The First Noel | Traditional (English) | 3 | 96 |
| `angels-we-have-heard` | Angels We Have Heard on High | Traditional (French) | 3 | 104 |
| `greensleeves` | Greensleeves (What Child Is This) | Traditional (English) | 3 | 76 |
| `god-rest-ye-merry` | God Rest Ye Merry, Gentlemen | Traditional (English) | 3 | 108 |
| `we-three-kings` | We Three Kings of Orient Are | John Henry Hopkins Jr. | 3 | 108 |
| `carol-of-the-bells` | Carol of the Bells (Shchedryk) | Mykola Leontovych | 3 | 132 |
| `o-holy-night` | O Holy Night (Cantique de Noël) | Adolphe Adam | 4 | 68 |
| `nutcracker-sugar-plum` | Dance of the Sugar Plum Fairy | Pyotr Ilyich Tchaikovsky | 3 | 76 |
| `nutcracker-march` | March, from *The Nutcracker* | Pyotr Ilyich Tchaikovsky | 3 | 120 |
| `nutcracker-waltz-of-the-flowers` | Waltz of the Flowers, from *The Nutcracker* | Pyotr Ilyich Tchaikovsky | 3 | 138 |

The Good King Wenceslas tune is the spring carol *Tempus adest floridum*,
first printed in the Finnish collection *Piae Cantiones* (1582). The three
*Nutcracker* pieces also carry the `classical-theme` tag.

## Popular Classical Pieces

| id | Piece | Composer | Level | Target tempo (quarters) | Licence |
| --- | --- | --- | :---: | :---: | --- |
| `minuet-in-g` | Minuet in G major, BWV Anh. 114 | Christian Petzold (attr. J. S. Bach) | 2 | 104 | CC0 1.0 |
| `minuet-in-g-minor` | Minuet in G minor, BWV Anh. 115 | Christian Petzold (attr. J. S. Bach) | 2 | 100 | CC0 1.0 |
| `brahms-lullaby` | Lullaby (Wiegenlied), op. 49 no. 4 | Johannes Brahms | 2 | 88 | CC0 1.0 |
| `bach-prelude-in-c` | Prelude in C major, BWV 846 | Johann Sebastian Bach | 3 | 72 | CC0 1.0 |
| `pachelbel-canon-in-d` | Canon in D | Johann Pachelbel | 3 | 72 | CC0 1.0 |
| `clementi-sonatina-op36-1` | Sonatina in C major, op. 36 no. 1 (1st mvt) | Muzio Clementi | 3 | 112 | CC0 1.0 |
| `satie-gymnopedie-1` | Gymnopédie No. 1 | Erik Satie | 3 | 72 | CC0 1.0 |
| `satie-gnossienne-1` | Gnossienne No. 1 | Erik Satie | 3 | 76 | CC BY-SA 4.0 |
| `chopin-prelude-op28-7` | Prelude in A major, op. 28 no. 7 | Frédéric Chopin | 3 | 72 | CC0 1.0 |
| `chopin-prelude-op28-4` | Prelude in E minor, op. 28 no. 4 | Frédéric Chopin | 3 | 66 | CC0 1.0 |
| `burgmuller-arabesque` | Arabesque, op. 100 no. 2 | Friedrich Burgmüller | 3 | 126 | CC0 1.0 |
| `swan-lake-theme` | Swan Lake (Main Theme) | Pyotr Ilyich Tchaikovsky | 3 | 84 | CC0 1.0 |
| `fur-elise` | Für Elise, WoO 59 | Ludwig van Beethoven | 4 | 72 | CC0 1.0 |
| `moonlight-sonata-1` | Moonlight Sonata, op. 27 no. 2 (1st mvt) | Ludwig van Beethoven | 4 | 54 | CC BY-SA 2.5 |
| `mozart-sonata-k545-1` | Piano Sonata No. 16 in C major, K. 545 (1st mvt) | Wolfgang Amadeus Mozart | 4 | 126 | CC BY-SA 4.0 |
| `mozart-alla-turca` | Rondo Alla Turca, from Sonata K. 331 | Wolfgang Amadeus Mozart | 4 | 120 | CC0 1.0 |
| `chopin-waltz-a-minor` | Waltz in A minor, B. 150 | Frédéric Chopin | 4 | 126 | CC0 1.0 |
| `joplin-the-entertainer` | The Entertainer | Scott Joplin | 4 | 80 | CC0 1.0 |

Levels follow the ladder in [docs/DESIGN.md](../docs/DESIGN.md): 1 for
five-finger tunes, 2 for melody and accompaniment with position shifts, 3 for
chords, articulation and faster tempos, and 4 for extended classical works
with two voices, ornaments, or rapid passages. They are a starting guess.

## Tags

Each piece in `library.json` has an optional `collection` and `tags` from a
fixed list in `crates/practice/src/catalogue.rs`, shown with their meaning by
`piano repertoire tags`:

- **What it is:** `folk-song`, `classical`, `classical-theme`, `song`,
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
repeat. A pickup is bar 0, so a piece that starts with one has `0-4` (or
`0-7`) as its first phrase. Where a repeat sign falls inside a bar, after a
pickup, the part after the sign is labelled with a letter (such as `8a` in
*Rondo Alla Turca*). The whole-piece segment (`all`) includes every repeat.
Target tempos are set for practice, below concert speed. Pass `--tempo` to
`record` or `grade` to use another one.

## The practice editions

The classical scores are clean practice editions, made for grading from MIDI:

- **Grace notes and ornaments are left out** where they appear in the source.
  Play them, or not; the evaluator does not grade ornaments yet.
- **One voice per hand.** Where a hand has two voices, the notes are written
  as chords with ties, so every key press and its length stay exact. A unison
  of two voices is one key press, and so is a key both hands strike at once;
  the right hand keeps it.
- **Hand separation.** Accompaniment chords and arpeggios stay on their own
  hand's staff (for instance in *Gymnopédie No. 1*, *Gnossienne No. 1*, and
  *Moonlight Sonata*) so one-hand practice variants remain playable.
- **Kept:** pitches, rhythms, tuplets (including triplets and quintuplets),
  beams, repeats and endings, mid-piece clef and key signature changes, ties,
  staccato, and the source's fingering. Dynamics, slurs, and text are not
  carried over.

The desktop app shows these practice editions, with the segment's bars
shaded; Preview shows a piece's score and segments before it is added.
`piano repertoire show ID` prints the segments, the source URL, and with
`--musicxml FILE` writes the practice edition out for a notation program.

## How they are made

`sources/` holds the LilyPond 2.24 files and the MIDI files rendered from
them. `build.py` reads the LilyPond text with a small reader for the subset
these pieces use, and writes `scores/`. It does not run LilyPond or any code
in the sources. It needs only the Python standard library:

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
   before, and LilyPond 2.24 shortens staccato notes in the MIDI.
2. **Against the app's importer** (with `--piano`). `piano synth` renders
   every expected note of the generated MusicXML. The notes must equal the
   ones read from the source, staccato included.

`cargo test` also adds every segment, synthesises a clean take of it and
grades it. Each must come out Good, with no findings.

## Licences and credits

The beginner tunes, all Christmas arrangements, *Brahms Lullaby*, *Canon in D*,
*Swan Lake*, and *Chopin Waltz in A minor, B. 150* are public-domain works
whose arrangements/transcriptions for this app are dedicated to the public
domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

The remaining original classical scores are adapted from the
[Mutopia Project](https://www.mutopiaproject.org):

- **CC0 1.0 (public domain):** *Minuet in G major* and *Minuet in G minor*
  (Petzold), *Prelude in C major* (Bach), *Sonatina op. 36 no. 1* (Clementi),
  *Gymnopédie No. 1* (Satie), *Preludes op. 28 nos. 4 & 7* (Chopin),
  *Arabesque op. 100 no. 2* (Burgmüller), *Für Elise* (Beethoven), *Rondo
  Alla Turca* (Mozart), and *The Entertainer* (Joplin).
- **CC BY-SA 2.5:** *Moonlight Sonata, op. 27 no. 2 (1st mvt)* (Beethoven),
  adapted from Stewart Holmes's Mutopia edition.
- **CC BY-SA 4.0:** *Gnossienne No. 1* (Satie) and *Piano Sonata No. 16 in
  C major, K. 545 (1st mvt)* (Mozart), adapted from Mutopia editions.

Each score carries its full licence and credit in `<rights>` and in
`library.json`, and its source URL in `<source>`.
