\version "2.24.0"

%% In the third line the right hand moves down: the thumb goes from C to G.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Au clair de la lune"
  composer = "Traditional (French)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  
  c'4-1 c' c' d' | e'2-3 d' | c'4-1 e' d' d' | c'1 |
  c'4 c' c' d' | e'2 d' | c'4 e' d' d' | c'1 |
  d'4-5 d' d' d' | a2-2 a | d'4-5 c' b-3 a | g1-1 |
  c'4-1 c' c' d' | e'2-3 d' | c'4-1 e' d' d' | c'1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  
  c1-5 | c2 g-1 | c2-5 g-1 | c1-5 |
  c1 | c2 g | c2 g | c1 |
  g1-1 | d1-4 | g1-1 | c1-5 |
  c1 | c2 g | c2 g | c1 |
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
