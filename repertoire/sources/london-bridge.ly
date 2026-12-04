\version "2.24.0"

%% The right hand plays from D to A, with the thumb moving down to C for the last note.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "London Bridge Is Falling Down"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  
  g'4.-4 a'8-5 g'4 f' | e'-2 f' g'2 | d'4-1 e' f'2 | e'4 f' g'2 |
  g'4.-4 a'8-5 g'4 f' | e'-2 f' g'2 | d'2-1 g'-4 | e'4-2 c'2.-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  
  c2-5 g-1 | c1-5 | g1-1 | c1-5 |
  c2-5 g-1 | c1-5 | g1-1 | c1-5 |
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
