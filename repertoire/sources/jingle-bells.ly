\version "2.24.0"

%% Jingle Bells (refrain).
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Jingle Bells (refrain)"
  composer = "James Lord Pierpont"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  e'4-3 e' e'2 | e'4 e' e'2 | e'4 g'-5 c'4.-1 d'8-2 | e'1-3 |
  f'4-4 f' f'4. f'8 | f'4 e' e' e'8 e' | e'4 d' d' e' | d'2-2 g'-5 |
  e'4-3 e' e'2 | e'4 e' e'2 | e'4 g'-5 c'4.-1 d'8-2 | e'1-3 |
  f'4-4 f' f'4. f'8 | f'4 e' e' e'8 e' | g'4-5 g' f' d' | c'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  c2-5 g-1 | c g | c g | c1 |
  f1-2 | c1-5 | d1-4 | g1-1 |
  c2-5 g-1 | c g | c g | c1 |
  f1-2 | c1-5 | g1-1 | c1-5 |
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
