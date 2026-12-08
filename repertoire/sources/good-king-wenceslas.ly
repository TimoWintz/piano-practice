\version "2.24.0"

%% The right hand moves between a D position and a G position.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Good King Wenceslas"
  composer = "Traditional (Finnish)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  g'4-4 g' g' a'-5 | g' g' d'2-1 | e'4-2 d' e' fis'-3 | g'2-4 g' |
  g'4 g' g' a' | g' g' d'2 | e'4 d' e' fis' | g'2 g' |
  d''4-5 c'' b' a'-2 | b'-3 a' g'2-1 | e'4-2 d'-1 e' fis'-3 | g'2-4 g' |
  d'4-1 d' e' fis' | g' g' a'2-5 | d''4-5 c'' b' a'-2 | g'2-1 c''-4 | g'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  g,1-5 | g,2 d-1 | c2-2 d-1 | g,1-5 |
  g,1 | g,2 d | c2 d | g,1 |
  g,1 | d2-1 g,-5 | c2-2 d-1 | g,1-5 |
  d1-1 | g,2-5 d-1 | g,2-5 d-1 | g,2 c-2 | g,1-5 |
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
