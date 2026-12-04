\version "2.24.0"

%% Go Tell Aunt Rhody.
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Go Tell Aunt Rhody"
  composer = "Traditional (American)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  b'2-3 b'4 a'-2 | g'2-1 g' | a'2-2 a'4 c''-4 | b'2-3 a' |
  d''2-5 d''4 c'' | b'2 b' | a'4-2 g' a' b' | g'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  g,1-5 | b,1-3 | d2-1 c-2 | b,2-3 d-1 |
  g,1-5 | b,1-3 | d1-1 | g,1-5 |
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
