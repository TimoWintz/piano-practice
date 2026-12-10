\version "2.24.0"

%% When the Saints Go Marching In.
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "When the Saints Go Marching In"
  composer = "Traditional (American)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  r4 c'-1 e'-3 f'-4 | g'1-5 | r4 c' e' f' | g'1 |
  r4 c' e' f' | g'2 e' | c'2 e' | d'1-2 |
  r4 e'-3 e' d'-2 | c'2.-1 c'4 | e'2-3 g'4-5 g' | g'4 f'2.-4 |
  r2 e'4-3 f' | g'2-5 e' | c'2-1 d' | c'1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  c1-5 | c1 | c1 | e1-3 |
  c1-5 | e1-3 | c1-5 | g1-1 |
  c1-5 | e1-3 | c1-5 | f1-2 |
  c1-5 | e1-3 | c2-5 g-1 | c1-5 |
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
