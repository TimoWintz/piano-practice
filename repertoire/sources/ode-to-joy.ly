\version "2.24.0"

%% The theme of the finale of the Ninth Symphony; the left hand plays its low G.
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Ode to Joy"
  composer = "Ludwig van Beethoven"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  e'4-3 e' f' g' | g' f' e' d' | c' c' d' e' | e'4. d'8 d'2 |
  e'4-3 e' f' g' | g' f' e' d' | c' c' d' e' | d'4. c'8 c'2 |
  d'4-2 d' e' c' | d' e'8 f' e'4 c' | d' e'8 f' e'4 d' | c' d' r2 |
  e'4-3 e' f' g' | g' f' e' d' | c' c' d' e' | d'4. c'8 c'2 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  c1-5 | g1-1 | c1 | g1 |
  c1 | g1 | c1 | g2 c |
  g2 c | g2 c | g1 | r2 g2-1 |
  c1-5 | g1-1 | c1 | g2 c |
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
