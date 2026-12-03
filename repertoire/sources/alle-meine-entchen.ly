\version "2.24.0"

%% All my little ducklings. The hand moves up a step for the A and back down for the end.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Alle meine Entchen"
  composer = "Traditional (German)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  
  c'4-1 d' e' f' | g'2-5 g' | a'4-5 a' a' a' | g'1-4 |
  a'4 a' a' a' | g'1 | f'4-3 f' f' f' | e'2-2 e' |
  d'4-2 d' d' d' | c'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  
  c1-5 | c1 | f1-2 | c1-5 |
  f1-2 | c1-5 | g1-1 | c1-5 |
  g1-1 | c1-5 |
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
