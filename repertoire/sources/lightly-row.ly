\version "2.24.0"

%% Lightly Row (Hänschen klein).
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Lightly Row (Hänschen klein)"
  composer = "Traditional (German)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  g'4-5 e'-3 e'2 | f'4-4 d'-2 d'2 | c'4-1 d' e' f' | g' g' g'2 |
  g'4 e' e'2 | f'4 d' d'2 | c'4 e' g' g' | c'1-1 |
  d'4-2 d' d' d' | d' e' f'2 | e'4 e' e' e' | e' f' g'2 |
  g'4-5 e' e'2 | f'4 d' d'2 | c'4 e' g' g' | c'1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  c1-5 | g1-1 | e1-3 | c1 |
  c1 | g1 | e2 g | c1 |
  g1 | f1-2 | c1-5 | e1-3 |
  c1 | g1 | e2 g | c1 |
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
