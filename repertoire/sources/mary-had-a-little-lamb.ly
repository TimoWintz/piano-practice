\version "2.24.0"

%% Mary Had a Little Lamb.
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Mary Had a Little Lamb"
  composer = "Traditional (American)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  e'4-3 d'-2 c'-1 d' | e' e' e'2 | d'4-2 d' d'2 | e'4 g'-5 g'2 |
  e'4-3 d' c' d' | e' e' e' e' | d' d' e' d' | c'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  c2-5 g-1 | c g | g f-2 | e-3 c |
  c2 g | c g | g f | c1 |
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
