\version "2.24.0"

%% The right hand has the tune, then the left.
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Hot Cross Buns"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  e'4-3 d'-2 c'2-1 | e'4 d' c'2 | c'8 c' c' c' d' d' d' d' | e'4 d' c'2 |
  g'1-5 | e'1-3 | e'2 d'-2 | c'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  c1-5 | e1-3 | c2 g-1 | g2 c |
  e4-3 d-4 c2-5 | e4 d c2 | c8 c c c d d d d | e4 d c2 |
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
