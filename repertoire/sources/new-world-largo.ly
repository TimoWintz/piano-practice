\version "2.24.0"

%% The cor anglais melody of the second movement of the Symphony no. 9, sung as "Goin' Home".
%% A five-finger arrangement for piano-practice, level 1: the melody stays in
%% one hand position and the other hand holds one note at a time. The melody
%% is in the public domain; this arrangement is dedicated to the public domain
%% under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Largo theme from the New World Symphony"
  composer = "Antonín Dvořák"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  b'4.-3 d''8-5 d''2 | b'4.-3 a'8 g'2-1 | a'4.-2 b'8 d''4. b'8 | a'1-2 |
  %% The closing bars are at twice Dvorak's values: he writes bes8 c bes8. aes16
  %% aes2 in one bar, so the A and B are even, as quarters here.
  b'4.-3 d''8-5 d''2 | b'4.-3 a'8 g'2-1 | a'4-2 b' a'4. g'8 | g'1-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  g,1-5 | b,1-3 | d1-1 | d1 |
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
