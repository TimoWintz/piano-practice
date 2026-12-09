\version "2.24.0"

%% The first two lines. The left hand plays the melody's one low B.
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Deck the Halls (first lines)"
  composer = "Traditional (Welsh)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  g'4.-5 f'8-4 e'4-3 d'-2 | c'-1 d' e' c' | d'8-2 e' f'-4 d' e'4.-3 d'8 | c'4-1 r c'2 |
  g'4.-5 f'8-4 e'4 d' | c' d' e' c' | d'8 e' f' d' e'4. d'8 | c'4 r c'2 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  e2-5 g-3 | e2 g | f2-4 g-3 | r4 b-1 e2-5 |
  g2-3 e-5 | a2-2 g-3 | f2-4 g-3 | r4 b-1 e2-5 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 90 }
}
